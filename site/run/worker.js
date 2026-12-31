// Runs the engine beside the page, so that the page can always be used.

import { Engine, lacks, needed } from './engine.js';

/** How long the engine works before it looks whether it should stop. */
const PART = 40;

/** The larger engine, which also has the parts for water. */
const LARGER = 'analyses.wasm';
/** The engines that the model editor asks for with the name of the worker: for its analyses, for radio circuits, for why a run did what it did, for fits to measurements, and for tests, which are in the same file as why. */
const NAMED = { analyses: LARGER, radio: 'radio.wasm', why: 'why.wasm', fit: 'fit.wasm', tests: 'why.wasm' };
/** Whether the engine now is one of these. All of them have the parts for water. */
let larger = Object.hasOwn(NAMED, self.name);

let engine, known;
/** The engine that has the last run. Another one may have taken its place for a new text. */
let ran;
/** The files of the packages that the engine has, and CAD files, for another one that may take its place. */
const loaded = new Map(), given = new Map();
let stopped = false;
/** What somebody who watches a run wants, and how to end a pause for it. */
let wishes = [], wake = () => {};

/** Milliseconds between two looks at the curves of a run that goes on. */
const CURVES = 100;

const fetched = async (path) => {
  const answer = await fetch(new URL(path, import.meta.url)).catch(() => ({ ok: false, status: 'no connection' }));
  if (!answer.ok) throw new Error(`${path} could not be loaded (${answer.status}).`);
  return answer;
};

/** Loads the engine once, and the packages that a text uses, or all without a text. */
async function prepare(text) {
  if (!engine) {
    const [found, file] = await Promise.all([fetched('examples.json'), fetched(NAMED[self.name] ?? 'engine.wasm')]);
    known = (await found.json()).packages;
    engine = await Engine.load(file);
  }
  const names = text === undefined ? Object.keys(known) : needed(text, known);
  await Promise.all(names.filter((name) => !loaded.has(name)).map(async (name) => {
    const files = await (await fetched(`packages/${name}.json`)).json();
    engine.ask({ do: 'package', name, files });
    loaded.set(name, files);
  }));
}

/** Goes on with another engine, which gets all that the last one was given. */
function change(next) {
  engine = next;
  for (const [name, files] of loaded) engine.ask({ do: 'package', name, files });
  for (const [path, bytes] of given) engine.file(path, bytes);
}

/** Puts the larger engine in the place of the usual one. */
async function enlarge() {
  postMessage({ kind: 'larger', text: 'Loading a larger engine, which has the parts for water' });
  let next;
  try {
    next = await Engine.load(await fetched(LARGER));
  } catch (error) {
    // One that lacked something says so for every text from then on.
    change(await engine.anew());
    throw new Error(`Bodies in water need a larger engine: ${error.message}`);
  }
  larger = true;
  change(next);
  given.clear();
}

/** The answer to a request in JSON, from the larger engine if the usual one
 * lacks something for it. `again` is called when that engine begins. */
async function answered(request, again = () => {}) {
  const text = engine.words(request);
  if (larger || !lacks(text)) return text;
  await enlarge();
  again();
  await breathe();
  return engine.words(request);
}

/** Lets messages of the page arrive. */
const breathe = () => new Promise((go) => { const { port1, port2 } = new MessageChannel(); port1.onmessage = () => { port1.close(); go(); }; port2.postMessage(0); });

/** Waits for so many seconds, or until somebody wants something. */
const rest = (seconds) => new Promise((go) => {
  const timer = setTimeout(go, 1000 * seconds);
  wake = () => { clearTimeout(timer); go(); };
  if (stopped || wishes.length) wake();
});

/** Shows a run to the model editor while it goes on. */
class Show {
  constructor(started) {
    this.started = started;
    this.open = false;
    /** Whether the window has drawn the last picture. The run never waits for it. */
    this.free = true;
    /** For each column that has a curve, how many of its values are sent. */
    this.sent = new Map([[0, 0]]);
    this.last = -Infinity;
    /** Whether there are curves that a paused run has to show too. */
    this.asked = false;
  }

  hear() {
    for (const { curves, seen, ...wish } of wishes.splice(0)) {
      if (seen) this.free = true;
      if (curves) this.asked = true;
      if (curves) this.sent = new Map([0, ...curves].map((index) => [index, this.sent.get(index) ?? 0]));
      if (!Object.keys(wish).length) continue;
      const answer = engine.ask({ do: 'steer', ...wish });
      if (!answer.ok) postMessage({ kind: 'refused', messages: answer.messages });
    }
  }

  take({ picture }) {
    if (!picture && !(this.open && this.asked)) return;
    if (!this.open) {
      const { stop, moves } = this.started;
      postMessage({ ...engine.ask({ do: 'open' }), kind: 'opened', stop, moves });
      this.open = true;
    }
    const now = performance.now(), columns = [];
    if (this.asked || now - this.last >= CURVES || !picture.includes('"running"')) {
      [this.last, this.asked] = [now, false];
      for (const [index, from] of this.sent) {
        const values = engine.tail(index, from);
        this.sent.set(index, from + values.length);
        columns.push({ index, from, values });
      }
    }
    postMessage({ kind: 'picture', picture, columns });
    if (picture) this.free = false;
  }
}

async function run({ plan, memory }) {
  // The memory of the last run is needed for the new one.
  [stopped, wishes, ran] = [false, [], null];
  // Own files of the model editor can use other packages than its text.
  await prepare([plan.text, ...Object.values(plan.files ?? {})].join('\n'));
  postMessage({ kind: 'begun' });
  await breathe();
  let begin = performance.now();
  const started = JSON.parse(await answered(JSON.stringify({ do: 'start', ...plan }), () => {
    postMessage({ kind: 'begun' });
    begin = performance.now();
  }));
  ran = engine;
  if (!started.ok) return { kind: 'failed', messages: started.messages };
  const show = plan.watch ? new Show(started) : null;
  let steps = 10, part, why = null;
  const said = [];
  do {
    show?.hear();
    const before = performance.now();
    part = engine.ask({ do: 'advance', steps, ...(show && { now: before / 1000, look: show.free }) });
    const took = performance.now() - before;
    // A part that ended early says nothing about the time for its steps.
    if (typeof part.wait !== 'number') steps = Math.max(1, Math.min(1e6, Math.round(steps * Math.min(4, PART / Math.max(took, 1)))));
    if (part.said) said.push(...part.said);
    if (part.ok) postMessage({ kind: 'progress', time: part.time, stop: started.stop });
    // The last picture comes with the results.
    if (!part.done) show?.take(part);
    if (part.wait > 0) await rest(part.wait);
    await breathe();
    if (stopped) why = 'asked';
    else if (engine.memory > memory) why = 'memory';
  } while (part.ok && !part.done && !why);
  const took = (performance.now() - begin) / 1000;
  const results = engine.ask({ do: 'results' });
  const messages = [...started.messages];
  const add = (list) => list.forEach((own) => { if (!messages.some((other) => other.full === own.full)) messages.push(own); });
  if (!part.ok) add(part.messages);
  add(results.messages ?? []);
  return { kind: 'results', ...results, messages, name: started.name, moves: started.moves, failed: !part.ok, why: part.done ? null : why, said, took, memory: engine.memory };
}

const TASKS = {
  run,
  check: async ({ text }) => {
    await prepare(text);
    const begun = () => postMessage({ kind: 'checking' });
    begun();
    return { kind: 'checked', ...JSON.parse(await answered(JSON.stringify({ do: 'check', text }), begun)) };
  },
  /** A CAD file of the model editor, which has no answer. */
  file: async ({ path, bytes }) => {
    await prepare('');
    engine.file(path, bytes);
    if (larger) return;
    if (bytes) given.set(path, bytes);
    else given.delete(path);
  },
  /** A question of the model editor about a text, in JSON as its answer. */
  ask: async ({ request, packages }) => {
    await prepare(packages ? undefined : '');
    return { kind: 'answer', text: await answered(request) };
  },
  column: ({ index }) => ({ kind: 'column', index, values: (ran ?? engine).column(index) }),
  diagram: () => ({ kind: 'diagram', ...(ran ?? engine).ask({ do: 'diagram' }) }),
  motion: () => ({ kind: 'motion', ...(ran ?? engine).ask({ do: 'motion' }) }),
  scene: () => ({ kind: 'scene', ...(ran ?? engine).ask({ do: 'scene' }) }),
  table: () => ({ kind: 'table', bytes: (ran ?? engine).table() }),
};

// One task after the other, except for what is about the run that goes on.
let queue = Promise.resolve();
onmessage = ({ data }) => {
  if (data.do === 'stop' || data.do === 'wish') {
    if (data.do === 'stop') stopped = true;
    else wishes.push(data.wish);
    wake();
    return;
  }
  queue = queue.then(async () => {
    try {
      const answer = await TASKS[data.do](data);
      if (answer) postMessage({ ...answer, id: data.id });
    } catch (error) {
      // After this, the page begins with a new worker.
      // Firefox has a name of its own for a stack that is used up.
      const deep = error instanceof RangeError || error.name === 'InternalError';
      const ended = deep || error instanceof WebAssembly.RuntimeError;
      const text = ended && (engine?.problem() || ran?.problem());
      // Without memory the engine ends and has no words left.
      postMessage({ kind: 'broken', ended, deep, full: ended && !deep && !text, text: text || error.message });
    }
  });
};
