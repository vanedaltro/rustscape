// The compiled engine as an object. The worker of the page uses it, and so does
// the comparison with the command line, `site/check/compare.mjs`.

export class Engine {
  /** Takes the bytes of the engine, or an answer to `fetch`. */
  static async load(source) {
    const made = source instanceof Response
      ? await WebAssembly.instantiateStreaming(source)
      : await WebAssembly.instantiate(source);
    return new Engine(made.instance.exports, made.module);
  }

  /** The same engine from its beginning, without loading anything. */
  async anew() {
    return new Engine((await WebAssembly.instantiate(this.module)).exports, this.module);
  }

  constructor(calls, module) {
    this.calls = calls;
    this.module = module;
    calls.prepare();
  }

  /** Bytes of memory in use. */
  get memory() {
    return this.calls.memory.buffer.byteLength;
  }

  bytes(place, length) {
    return new Uint8Array(this.calls.memory.buffer, place, length);
  }

  /** Sends a request in JSON and returns the bytes of its answer. */
  send(request) {
    const text = new TextEncoder().encode(request);
    const place = this.calls.request(text.length);
    this.bytes(place, text.length).set(text);
    const length = this.calls.answer();
    return this.bytes(this.calls.text(), length);
  }

  /** Gives the engine a file that texts name by this path, or takes it away without bytes. */
  file(path, bytes) {
    const name = new TextEncoder().encode(path);
    const size = bytes?.length ?? 0;
    const place = this.calls.request(size + name.length);
    if (bytes) this.bytes(place, size).set(bytes);
    this.bytes(place + size, name.length).set(name);
    this.calls.file(name.length, bytes ? 1 : 0);
  }

  /** Sends a request in JSON and returns its answer in JSON. */
  words(request) {
    return new TextDecoder().decode(this.send(request));
  }

  ask(request) {
    return JSON.parse(this.words(JSON.stringify(request)));
  }

  /** The results as a file of comma-separated values. */
  table() {
    return this.send(JSON.stringify({ do: 'table' })).slice();
  }

  /** The values of a column; column 0 has the times. */
  column(index) {
    const count = this.calls.column(index);
    return new Float64Array(this.calls.memory.buffer, this.calls.numbers(), count).slice();
  }

  /** The values of a column from a row on, as far as they can be shown while the run goes on. */
  tail(index, from) {
    const count = this.calls.tail(index, from);
    return new Float64Array(this.calls.memory.buffer, this.calls.numbers(), count).slice();
  }

  /** What the engine said when it gave up. */
  problem() {
    return new TextDecoder().decode(this.bytes(this.calls.problem(), this.calls.problem_length()));
  }
}

/** Whether an answer in JSON says that the engine lacks something for the
 * request. In a text of somebody, a quote has a backslash before it. */
export const lacks = (answer) => answer.includes('"lacks":');

/** The names of the packages that a text uses, with those that they need. */
export function needed(text, packages) {
  const code = text.replace(/%.*$/gm, '');
  const found = new Set();
  const add = (name) => {
    if (found.has(name)) return;
    found.add(name);
    packages[name].needs.forEach(add);
  };
  for (const [name, { parts }] of Object.entries(packages)) {
    if (new RegExp(`(?<![\\w.])${name}\\.(\\*|(${parts.join('|')})\\b)`).test(code)) add(name);
  }
  return [...found];
}
