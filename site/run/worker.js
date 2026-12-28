// Runs the engine beside the page, so that the page can always be used.

import { Engine, needed } from './engine.js';

/** How long the engine works before it looks whether it should stop. */
const PART = 40;

/** The engine, or the larger one with analyses, for which the model editor starts a worker of this name. */
const FILE = self.name === 'analyses' ? 'analyses.wasm' : 'engine.wasm';

let engine, known;
const loaded = new Set();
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
    const [found, file] = await Promise.all([fetched('examples.json'), fetched(FILE)]);
    known = (await found.json()).packages;
    engine = await Engine.load(file);
  }
  const names = text === undefined ? Object.keys(known) : needed(text, known);
  await Promise.all(names.filter((name) => !loaded.has(name)).map(async (name) => {
    const files = await (await fetched(`packages/${name}.json`)).json();
    engine.ask({ do: 'package', name, files });
    loaded.add(name);
  }));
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
  [stopped, wishes] = [false, []];
  // Own files of the model editor can use other packages than its text.
  await prepare([plan.text, ...Object.values(plan.files ?? {})].join('\n'));
  postMessage({ kind: 'begun' });
  await breathe();
  const begin = performance.now();
  const started = engine.ask({ do: 'start', ...plan });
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
    postMessage({ kind: 'checking' });
    return { kind: 'checked', ...engine.ask({ do: 'check', text }) };
  },
  /** A CAD file of the model editor, which has no answer. */
  file: async ({ path, bytes }) => {
    await prepare('');
    engine.file(path, bytes);
  },
  /** A question of the model editor about a text, in JSON as its answer. */
  ask: async ({ request, packages }) => {
    await prepare(packages ? undefined : '');
    return { kind: 'answer', text: engine.words(request) };
  },
  column: ({ index }) => ({ kind: 'column', index, values: engine.column(index) }),
  diagram: () => ({ kind: 'diagram', ...engine.ask({ do: 'diagram' }) }),
  motion: () => ({ kind: 'motion', ...engine.ask({ do: 'motion' }) }),
  scene: () => ({ kind: 'scene', ...engine.ask({ do: 'scene' }) }),
  table: () => ({ kind: 'table', bytes: engine.table() }),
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
      const text = ended && engine?.problem();
      // Without memory the engine ends and has no words left.
      postMessage({ kind: 'broken', ended, deep, full: ended && !deep && !text, text: text || error.message });
    }
  });
};
