// The page that runs models. The engine works in `worker.js`.

import { Editor } from './editor.js';
import { pack, unpack } from './link.js';
import { MOST, Plot, short } from './plot.js';

/** A run may take so many seconds and so many megabytes; the page names both. */
const SECONDS = Number(document.getElementById('seconds').textContent);
const MEGABYTES = Number(document.getElementById('megabytes').textContent);
/** The part of the memory at which a run stops with its results. Lists double
 * when they grow, so much of the rest is needed at once. */
const SHARE = 0.5;
/** Milliseconds for the engine to stop by itself. */
const PATIENCE = 1500;

const $ = (id) => document.getElementById(id);
const made = (name, text = '', set = {}) => Object.assign(document.createElement(name), { textContent: text }, set);

let worker, count = 0, timer, checking;
const waiting = new Map();
/** What is going on: `idle`, `loading`, `running` or `stopping`. */
let mode = 'idle';
/** The results of the last run, and the variables that are shown. */
let run = null, wanted = [];
/** Whether the engine keeps much memory, which never becomes less. */
let heavy = false;
/** When the engine began to check the text, or null if it does not. */
let since = null, late;
const slots = new Map(), values = new Map();

const plot = new Plot($('charts'), (time) => { $('moment').textContent = `At ${time}`; });
const editor = new Editor({ text: $('text'), shown: $('shown'), lines: $('lines') }, () => {
  $('found').replaceChildren();
  clearTimeout(checking);
  checking = setTimeout(check, 600);
});

// The worker

function begin() {
  worker = new Worker(new URL('worker.js', import.meta.url), { type: 'module' });
  worker.onmessage = ({ data }) => (waiting.get(data.id) ?? HEARD[data.kind])?.(data);
  worker.onerror = (event) => { event.preventDefault(); broken(event.message ? { ended: true, text: event.message } : { lost: true, text: 'The engine could not be loaded.' }); };
}

function ask(request) {
  if (!worker) begin();
  const id = ++count;
  return new Promise((done) => {
    waiting.set(id, (data) => { waiting.delete(id); done(data); });
    worker.postMessage({ ...request, id });
  });
}

/** Ends the engine at once. The next request loads it again, from the cache of the browser. */
function end() {
  worker?.terminate();
  worker = null;
  heavy = false;
  checked();
  waiting.clear();
}

function checked() {
  since = null;
  clearTimeout(late);
}

function enter(next, text) {
  mode = next;
  $('run').disabled = next !== 'idle';
  $('halt').disabled = next === 'idle' || next === 'stopping';
  if (text !== undefined) $('state').textContent = text;
  if (next === 'idle') clearTimeout(timer);
}

const HEARD = {
  checking() {
    since = performance.now();
    // A check that takes this long will hardly end.
    late = setTimeout(() => {
      end();
      forget();
      enter('idle', `The check of the model was stopped after ${SECONDS} seconds.`);
    }, SECONDS * 1000);
  },
  begun() {
    if (mode !== 'loading') return;
    enter('running', 'Preparing the model');
    timer = setTimeout(() => stop(`The run was stopped after ${SECONDS} seconds.`), SECONDS * 1000);
  },
  /** The engine lacks something for the model, and another one is loaded in its
   * place. That can take long and does not count as a part of the run. */
  larger({ text }) {
    checked();
    // It can also be for a check, for which a run that was asked for waits.
    if (mode !== 'running' && mode !== 'loading') return;
    clearTimeout(timer);
    enter('loading', text);
  },
  progress({ time, stop: until }) {
    if (mode === 'running') $('state').textContent = `Running: ${Math.floor(100 * time / until)}%`;
  },
  broken,
};

/** The engine has ended, or something could not be loaded. */
function broken({ text, ended, deep, full, lost }) {
  const was = mode;
  if (ended || lost) end();
  checked();
  waiting.clear();
  const why = full ? `The model needs more than ${MEGABYTES} MB of memory, so the engine was stopped.`
    : deep ? 'The model is nested too deeply for a browser. The command line can run it.'
      : ended ? `The engine has ended: ${text}` : text;
  enter('idle', was === 'idle' ? why : `${why} You can go on.`);
  forget();
}

/** Asks the engine to stop, and ends it if it does not. */
function stop(why) {
  if (mode === 'loading') {
    end();
    enter('idle', 'Stopped before the run began.');
    return;
  }
  if (mode !== 'running') return;
  enter('stopping', 'Stopping');
  stop.why = why;
  worker.postMessage({ do: 'stop' });
  clearTimeout(timer);
  timer = setTimeout(() => {
    end();
    forget();
    enter('idle', `${why} There are no results, because the engine did not answer.`);
  }, PATIENCE);
}

// Messages

function tell(messages, said = []) {
  const items = messages.map((own) => {
    const item = made('li', '', { className: own.severity });
    const place = own.places[0], line = made('p');
    const kind = { error: 'Error', warning: 'Warning', note: 'Note' }[own.severity];
    // The text of the visitor has the name of its component.
    const here = place && !place.file.includes('/') && place.line <= editor.value.split('\n').length;
    if (here) {
      line.append(made('button', `${kind} in line ${place.line}`, { type: 'button', onclick: () => editor.go(place) }), `: ${own.text}`);
    } else {
      line.textContent = `${kind}${place ? ` in ${place.file}, line ${place.line}` : ''}: ${own.text}`;
    }
    item.append(line);
    if (own.help) item.append(made('p', `Help: ${own.help}`));
    return { item, place: here && own.severity === 'error' ? place : null };
  });
  $('found').replaceChildren(...items.map((own) => own.item), ...said.map((text) => made('li', text)));
  editor.mark(items.flatMap((own) => own.place ?? []));
}

async function check() {
  if (mode !== 'idle') return;
  const text = editor.value;
  const answer = await ask({ do: 'check', text });
  checked();
  if (text === editor.value && mode === 'idle') tell(answer.messages);
}

// A run

/** Names in lines such as `% Expect: meter.V = 3.30 V`. */
const expected = (text) => [...text.matchAll(/^\s*%\s*Expect:\s*(.+?)\s*=/gm)].map((found) => found[1]);

const changes = () => $('set').value.split('\n').filter((line) => line.trim()).map((line) => {
  const at = line.indexOf('=');
  if (at < 1 || !line.slice(at + 1).trim()) throw new Error(`Write changed parameters as NAME = VALUE, not “${line.trim()}”.`);
  return [line.slice(0, at).trim(), line.slice(at + 1).trim()];
});

async function start() {
  if (mode !== 'idle') return;
  clearTimeout(checking);
  let plan;
  try {
    const rtol = Number($('rtol').value);
    if (!(rtol > 0 && rtol < 1)) throw new Error('The relative tolerance is a number between 0 and 1, such as 1e-6.');
    plan = { text: editor.value, stop: $('stop').value, rtol, energy: $('energy').checked, parameters: changes() };
    if ($('every').value.trim()) plan.interval = $('every').value;
  } catch (problem) {
    $('state').textContent = problem.message;
    return;
  }
  // A new engine is quicker than waiting for a long check.
  if (heavy || (since !== null && performance.now() - since > 1000)) end();
  // Old curves stay until there are new ones, but can no longer be changed.
  run = null;
  $('results').inert = true;
  enter('loading', worker ? 'Preparing the model' : 'Loading the engine');
  const answer = await ask({ do: 'run', plan, memory: SHARE * MEGABYTES * 2 ** 20 });
  heavy = answer.memory > MEGABYTES * 2 ** 20 / 8;
  enter('idle');
  if (editor.value === plan.text) {
    tell(answer.messages, answer.said);
  } else {
    // The messages are about lines that are no longer there.
    checking = setTimeout(check, 600);
  }
  if (answer.kind === 'failed') {
    forget();
    // A mistake outside the text, such as in the time, has no place.
    $('state').textContent = answer.messages.some((own) => own.places.length)
      ? 'The model has mistakes, so it did not run.' : 'The model did not run. The message below the text says why.';
    return;
  }
  const why = answer.failed ? 'The run failed; the results reach up to there.'
    : answer.why === 'memory' ? `The run was stopped before it used up its ${MEGABYTES} MB of memory. Recording less often needs less.`
      : answer.why ? stop.why : 'Done:';
  $('state').textContent = `${why} ${answer.rows.toLocaleString('en')} ${answer.rows === 1 ? 'moment' : 'moments'} up to ${short(answer.time)} s, computed in ${answer.took.toFixed(2)} s.`;
  await show(answer);
}

/** The results no longer belong to an engine that runs. */
function forget() {
  run = null;
  $('results').hidden = true;
}

async function show(answer) {
  run = answer;
  slots.clear();
  values.clear();
  // Pointers to the old pages go too.
  for (const id of ['diagram', 'motion']) $(id).replaceChildren();
  const names = answer.columns.map((own) => own.name);
  let shown = wanted.filter((name) => names.includes(name));
  if (!shown.length) shown = expected(editor.value).filter((name) => names.includes(name));
  if (!shown.length) shown = names.slice(0, 2);
  shown = [...new Set(shown)].slice(0, MOST);
  shown.forEach((name, k) => slots.set(name, k));
  $('results').hidden = $('results').inert = false;
  accounts(answer.energy);
  $('tab-accounts').hidden = !answer.energy;
  $('tab-motion').hidden = !answer.moves;
  choose(tabs.find((id) => id === chosen && !$(`tab-${id}`).hidden) ?? 'curves');
  list();
  const { values: times } = await ask({ do: 'column', index: 0 });
  // Another example may have been opened meanwhile.
  if (run !== answer) return;
  values.set(0, times);
  await curves();
}

/** Loads the chosen columns and draws them. */
async function curves() {
  const own = run;
  const chosen = [...slots].map(([name, slot]) => ({ name, slot, index: 1 + own.columns.findIndex((column) => column.name === name) }));
  for (const { index } of chosen) {
    if (!values.has(index)) {
      const answer = await ask({ do: 'column', index });
      if (run !== own) return;
      values.set(index, answer.values);
    }
  }
  const still = chosen.filter(({ name }) => slots.has(name));
  plot.show(values.get(0), still.map(({ name, slot, index }) => ({ name, slot, unit: own.columns[index - 1].unit, values: values.get(index) })));
}

function list() {
  const find = $('find').value.trim().toLowerCase();
  const first = (own) => (slots.has(own.name) ? 0 : 1);
  const found = run.columns.filter((own) => own.name.toLowerCase().includes(find)).sort((a, b) => first(a) - first(b));
  const full = slots.size >= MOST;
  $('variables').replaceChildren(...found.map((own) => {
    const row = made('tr'), head = made('th', '', { scope: 'row' }), label = made('label', '', { className: 'tick' });
    const box = made('input', '', { type: 'checkbox', checked: slots.has(own.name), disabled: full && !slots.has(own.name) });
    box.onchange = () => pick(own.name, box.checked);
    label.append(box, made('span', own.name));
    head.append(label);
    row.append(head, made('td', short(own.last)), made('td', own.unit === '1' ? '' : own.unit, { className: 'u' }));
    return row;
  }));
  $('count').textContent = `${find ? `${found.length} of ` : ''}${run.columns.length} variables, ${slots.size} shown${full ? `; more than ${MOST} are not possible` : ''}`;
}

/** Shows or hides a curve. The others keep their colours. */
function pick(name, on) {
  if (on) slots.set(name, [...Array(MOST).keys()].find((slot) => ![...slots.values()].includes(slot)));
  else slots.delete(name);
  wanted = [...slots.keys()];
  const boxes = [...$('variables').querySelectorAll('input')], full = slots.size >= MOST;
  boxes.forEach((box) => { box.disabled = full && !box.checked; });
  $('count').textContent = `${run.columns.length} variables, ${slots.size} shown${full ? `; more than ${MOST} are not possible` : ''}`;
  curves();
}

function accounts(energy) {
  if (!energy) return;
  const heat = energy.accounts.some((own) => own.heat !== null);
  const kinds = [['supplied', 'Supplied'], ['stored', 'Stored'], ['dissipated', 'Lost'], ['unresolved', 'Not known'], ...(heat ? [['heat', 'Heat passed on']] : [])];
  const box = made('div', '', { className: 'list', tabIndex: 0 });
  const table = made('table'), head = made('thead'), body = made('tbody'), row = made('tr');
  row.append(made('th', 'Component', { scope: 'col' }), ...kinds.map(([, name]) => made('th', name, { scope: 'col' })));
  head.append(row);
  // The small numbers are rounding errors beside the largest one.
  const largest = Math.max(...energy.accounts.flatMap((own) => kinds.map(([kind]) => Math.abs(own[kind] ?? 0))));
  const number = (value) => (value === null ? '' : Math.abs(value) < 1e-9 * largest ? '0' : short(value));
  body.append(...energy.accounts.map((own, k, all) => {
    const line = made('tr');
    line.append(made('th', k === all.length - 1 ? 'Sum' : own.name, { scope: 'row' }), ...kinds.map(([kind]) => made('td', number(own[kind]))));
    return line;
  }));
  table.append(head, body);
  box.append(table);
  $('accounts').replaceChildren(made('p', 'Energy of each part during the run, in joules.'), box, ...energy.left_out.map((text) => made('p', `Left out: ${text}`)));
}

// Tabs

const tabs = ['curves', 'accounts', 'diagram', 'motion'];
const NAMES = { curves: 'Curves', accounts: 'Energy', diagram: 'Diagram', motion: 'Motion' };
let chosen = 'curves';

const LATER = {
  async diagram(box) {
    const answer = await ask({ do: 'diagram' });
    if (!answer.ok) return box.replaceChildren(made('p', answer.messages[0].text));
    const address = URL.createObjectURL(new Blob([answer.picture], { type: 'image/svg+xml' }));
    const frame = made('div', '', { className: 'picture', tabIndex: 0 });
    frame.setAttribute('role', 'region');
    frame.setAttribute('aria-label', 'Diagram');
    const picture = made('img', '', { src: address, alt: `The parts of ${run?.name} and their connections` });
    picture.onload = () => URL.revokeObjectURL(address);
    frame.append(picture);
    box.replaceChildren(frame);
  },
  async motion(box) {
    const answer = await ask({ do: 'motion' });
    if (!answer.ok) return box.replaceChildren(made('p', answer.messages[0].text));
    const frame = made('iframe', '', { title: `Motion of ${run?.name}`, srcdoc: answer.page });
    // Its script may run, but reaches nothing of this page.
    frame.setAttribute('sandbox', 'allow-scripts');
    box.replaceChildren(frame);
  },
};

function choose(id) {
  chosen = id;
  for (const own of tabs) {
    const tab = $(`tab-${own}`);
    tab.setAttribute('aria-selected', own === id);
    tab.tabIndex = own === id ? 0 : -1;
    $(own).hidden = own !== id;
  }
  if (LATER[id] && !$(id).firstChild) {
    $(id).replaceChildren(made('p', 'One moment'));
    LATER[id]($(id));
  }
  if (id === 'curves') plot.draw();
}

const tablist = document.querySelector('[role=tablist]');
tablist.append(...tabs.map((id) => {
  const tab = made('button', NAMES[id], { type: 'button', id: `tab-${id}`, onclick: () => choose(id) });
  tab.setAttribute('role', 'tab');
  tab.setAttribute('aria-controls', id);
  return tab;
}));
tablist.onkeydown = (event) => {
  const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
  if (!step) return;
  const open = tabs.filter((id) => !$(`tab-${id}`).hidden);
  const next = open[(open.indexOf(chosen) + step + open.length) % open.length];
  choose(next);
  $(`tab-${next}`).focus();
};

// Examples, links and files

function open({ text, stop: until, rtol = '1e-6', every = '', set = '', show: names = [] }) {
  if (mode !== 'idle') end();
  enter('idle', '');
  editor.replace(text);
  $('stop').value = until || (/^\s*% Run: (.+)$/m.exec(text)?.[1].trim() ?? '10 s');
  $('rtol').value = rtol;
  $('every').value = every;
  $('set').value = set;
  wanted = names;
  clearTimeout(checking);
  $('found').replaceChildren();
  forget();
}

async function examples() {
  const answer = await fetch('examples.json');
  const found = await answer.json();
  // Models with files of CAD programs are for the model editor.
  const groups = found.groups.map((group) => ({ ...group, examples: group.examples.filter((own) => !own.files) }));
  const all = groups.flatMap((group) => group.examples);
  let k = 0;
  $('examples').append(...groups.map((group) => {
    const box = made('optgroup', '', { label: group.name });
    box.append(...group.examples.map((own) => made('option', own.title, { value: k++ })));
    return box;
  }));
  $('examples').onchange = () => {
    open(all[$('examples').value]);
    if (location.hash) history.replaceState(null, '', location.pathname);
  };
  return all;
}

async function linked() {
  const packed = /^#m=(.+)$/.exec(location.hash)?.[1];
  if (!packed) return false;
  try {
    const { files, more = {}, ...plan } = await unpack(packed);
    open(plan);
    // Accounts of energy do not change what a run gives.
    const whole = !files && Object.keys(more).every((name) => name === 'energy');
    $('state').textContent = whole ? 'This model came with the link.'
      : `This link is from the model editor. This page leaves out its ${files ? 'other files' : `settings ${Object.keys(more).join(', ')}`}, so open it there.`;
    $('examples').selectedIndex = -1;
    return true;
  } catch {
    $('state').textContent = 'The link has no complete model.';
    return false;
  }
}

$('link').onclick = async () => {
  const show = run ? [...slots.keys()] : wanted;
  const plan = { text: editor.value, stop: $('stop').value, rtol: $('rtol').value, every: $('every').value, set: $('set').value, show };
  try {
    history.replaceState(null, '', `#m=${await pack(plan)}`);
  } catch {
    $('state').textContent = 'The model is too long for a link.';
    return;
  }
  try {
    await navigator.clipboard.writeText(location.href);
    $('state').textContent = 'The link is copied. It holds the whole model.';
  } catch {
    $('state').textContent = 'The address of this page now holds the whole model.';
  }
};
$('csv').onclick = async () => {
  const name = run.name;
  const { bytes } = await ask({ do: 'table' });
  const address = URL.createObjectURL(new Blob([bytes], { type: 'text/csv' }));
  made('a', '', { href: address, download: `${name}.csv` }).click();
  setTimeout(() => URL.revokeObjectURL(address), 60_000);
};
$('run').onclick = start;
$('halt').onclick = () => stop('You stopped the run.');
$('find').oninput = list;
addEventListener('keydown', (event) => {
  if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
    event.preventDefault();
    start();
  }
});
addEventListener('hashchange', linked);

try {
  const all = await examples();
  if (!(await linked())) {
    const was = $('state').textContent;
    open(all[0]);
    $('state').textContent = was;
  }
} catch {
  $('state').textContent = 'The examples could not be loaded. This page has to come from a server.';
}
