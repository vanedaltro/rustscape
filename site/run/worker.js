// Runs the engine beside the page, so that the page can always be used.

import { Engine, needed } from './engine.js';

/** How long the engine works before it looks whether it should stop. */
const PART = 40;

let engine, known;
const loaded = new Set();
let stopped = false;

const fetched = async (path) => {
  const answer = await fetch(new URL(path, import.meta.url)).catch(() => ({ ok: false, status: 'no connection' }));
  if (!answer.ok) throw new Error(`${path} could not be loaded (${answer.status}).`);
  return answer;
};

/** Loads the engine once, and the packages that a text uses, or all without a text. */
async function prepare(text) {
  if (!engine) {
    const [found, file] = await Promise.all([fetched('examples.json'), fetched('engine.wasm')]);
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

async function run({ plan, memory }) {
  stopped = false;
  // Own files of the model editor can use other packages than its text.
  await prepare([plan.text, ...Object.values(plan.files ?? {})].join('\n'));
  postMessage({ kind: 'begun' });
  await breathe();
  const begin = performance.now();
  const started = engine.ask({ do: 'start', ...plan });
  if (!started.ok) return { kind: 'failed', messages: started.messages };
  let steps = 10, part, why = null;
  const said = [];
  do {
    const before = performance.now();
    part = engine.ask({ do: 'advance', steps });
    const took = performance.now() - before;
    steps = Math.max(1, Math.min(1e6, Math.round(steps * Math.min(4, PART / Math.max(took, 1)))));
    if (part.said) said.push(...part.said);
    if (part.ok) postMessage({ kind: 'progress', time: part.time, stop: started.stop });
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

// One task after the other, except for the wish to stop.
let queue = Promise.resolve();
onmessage = ({ data }) => {
  if (data.do === 'stop') {
    stopped = true;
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
