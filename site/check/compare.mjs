// Runs all examples of the page with the engine for the browser and with the
// command line, at the same tolerance, and compares every recorded variable.
// `cargo xtask site compare` builds both and calls this.

import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { Engine, lacks, needed } from '../run/engine.js';

const RUN = new URL('../../target/site/run/', import.meta.url);
const COMMAND = new URL('../../target/debug/rustscape' + (process.platform === 'win32' ? '.exe' : ''), import.meta.url).pathname;
const RTOL = 1e-6, ATOL = 1e-9;
/** Moments at which both record. */
const MOMENTS = 50;

const known = JSON.parse(readFileSync(new URL('examples.json', RUN)));
const bytes = readFileSync(new URL('engine.wasm', RUN));
const larger = readFileSync(new URL('analyses.wasm', RUN));
const place = mkdtempSync(join(tmpdir(), 'compare-'));

const seconds = (text) => {
  const [, number, unit] = /^([\d.]+) *(\w*)$/.exec(text);
  return number * { '': 1, s: 1, ms: 1e-3, us: 1e-6, ns: 1e-9, min: 60, hr: 3600 }[unit];
};

function inBrowser(engine, { text, files: others = {} }, stop, interval) {
  const texts = {};
  for (const [name, own] of Object.entries(others)) {
    if (name.endsWith('.scape')) texts[name] = own;
    else engine.file(name, new TextEncoder().encode(own));
  }
  for (const name of needed([text, ...Object.values(texts)].join('\n'), known.packages)) {
    const files = JSON.parse(readFileSync(new URL(`packages/${name}.json`, RUN)));
    engine.ask({ do: 'package', name, files });
  }
  const begin = performance.now();
  let answer = engine.ask({ do: 'start', text, files: texts, stop, interval, rtol: RTOL, atol: ATOL });
  while (answer.ok && !answer.done) answer = engine.ask({ do: 'advance', steps: 1000 });
  const took = performance.now() - begin;
  // The page then goes on with the engine that has everything.
  if (lacks(JSON.stringify(answer))) return null;
  if (!answer.ok) throw new Error(answer.messages.map((own) => own.full).join('\n'));
  return { table: new TextDecoder().decode(engine.table()), took };
}

function onCommandLine({ path, files }, stop, interval, share = 1) {
  const file = join(place, 'run.csv');
  const options = ['--stop', stop, '--interval', interval, '--rtol', `${RTOL * share}`, '--atol', `${ATOL * share}`, '-o', file];
  // The other files of a model are beside it.
  const model = files ? [dirname(path), basename(path, '.scape')] : [path];
  const ended = spawnSync(COMMAND, ['run', ...model, ...options], { encoding: 'utf8' });
  if (ended.status !== 0) throw new Error(ended.stderr || String(ended.error));
  return readFileSync(file, 'utf8');
}

const columns = (table) => {
  const [names, ...rows] = table.trimEnd().split(/\r?\n/).map((line) => line.split(','));
  return new Map(names.map((name, k) => [name, rows.map((row) => row[k])]));
};

/** The largest difference of two columns, in parts of what the tolerance allows. */
function distance(ours, theirs) {
  // The modes of a chart have names.
  if (theirs.some((value) => Number.isNaN(Number(value)))) return ours.join() === theirs.join() ? 0 : Infinity;
  [ours, theirs] = [ours.map(Number), theirs.map(Number)];
  const size = Math.max(...theirs.map(Math.abs));
  const most = Math.max(...theirs.map((value, k) => Math.abs(value - ours[k])));
  return ours.length === theirs.length ? most / (RTOL * size + ATOL) : Infinity;
}

let failed = 0;
for (const example of known.groups.flatMap((group) => group.examples)) {
  const stop = example.stop || /% Run: (.*)/.exec(example.text)[1].trim();
  const interval = `${seconds(stop) / MOMENTS}`;
  try {
    const small = inBrowser(await Engine.load(bytes), example, stop, interval);
    // A model needs the larger engine if and only if it has bodies in water.
    if (!small !== /\b(added_mass|buoyancy|memory)\(/.test(example.text)) throw new Error(small ? 'the usual engine should lack its water' : 'the usual engine lacks something');
    const { table, took } = small ?? inBrowser(await Engine.load(larger), example, stop, interval);
    const [ours, theirs] = [columns(table), columns(onCommandLine(example, stop, interval))];
    if ([...ours.keys()].join() !== [...theirs.keys()].join()) throw new Error('other columns');
    const all = [...theirs].map(([name, values]) => [distance(ours.get(name), values), name]);
    const [worst, name] = all.reduce((a, b) => (b[0] > a[0] ? b : a));
    const good = worst <= 1;
    failed += !good;
    console.log(`${good ? 'same ' : 'OTHER'} ${worst.toExponential(1).padStart(8)} of the tolerance, ${ours.size} columns, ${took.toFixed(0).padStart(5)} ms, ${example.path}${good ? '' : `: ${name}`}`);
  } catch (error) {
    failed += 1;
    console.log(`FAILED ${example.path}: ${error.message}`);
  }
}
rmSync(place, { recursive: true });
console.log(failed ? `${failed} examples differ` : 'all examples agree');
process.exitCode = failed ? 1 : 0;
