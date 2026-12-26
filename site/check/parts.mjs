// Tests parts of the page that need no browser: node site/check/parts.mjs

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { score, sought } from '../find.js';
import { reach } from '../run/editor.js';
import { pack, unpack } from '../run/link.js';
import { digits, range, short, ticks } from '../run/plot.js';

test('a curve that differs only by rounding has an axis with an end', () => {
  // Numbers beside 1 are 2.2e-16 apart, so counting in smaller steps goes nowhere.
  for (const [low, high] of [[1 - 2 ** -53, 1 + 2 ** -52], [1e17, 1e17 + 16], [-5, -5], [0, 0], [Infinity, -Infinity]]) {
    const [from, to] = range(low, high), marks = ticks(from, to, 4);
    assert(marks.length > 1 && marks.length < 7, `${low} to ${high}: ${marks}`);
    assert.equal(new Set(marks).size, marks.length);
  }
  assert(ticks(1, 1 + 2 ** -52, 4).length < 7);
});

test('numbers at an axis can be told apart', () => {
  const [from, to] = range(293.15, 293.151), marks = ticks(from, to, 4);
  const texts = marks.map((own) => short(own, digits(from, to)));
  assert.equal(new Set(texts).size, texts.length, texts.join());
  assert.deepEqual(ticks(0, 1, 4), [0, 0.5, 1]);
});

test('both signs of a small number look the same', () => {
  assert.equal(short(-1.5e-6), '\u22121.5e\u22126');
});

test('columns count characters, of which some take two places', () => {
  assert.equal(reach('ab', 2), 1);
  assert.equal(reach("'\u{1f600}'; zz", 6), 6);
});

test('a link gives back what was packed, and nothing too long is packed', async () => {
  const plan = { text: 'component a % \u03a9 \u{1f600}\nend', stop: '1 s', rtol: '1e-6', every: '', set: '', show: ['a.b'] };
  assert.deepEqual(await unpack(await pack(plan)), plan);
  await assert.rejects(pack({ ...plan, text: 'a'.repeat(1 << 20) }));
});

test('a search looks for the subject of a question, also in the singular', () => {
  assert.deepEqual(sought('  How do I install '), ['install']);
  assert.deepEqual(sought('capacitors batteries valves gases'), ['capacitor', 'batter', 'valve', 'gas']);
  assert.deepEqual(sought('series mass radius --stops der'), ['series', 'mass', 'radius', '--stops', 'der']);
  assert.deepEqual(sought('for'), ['for']);
  assert.deepEqual(sought(' '), []);
});

test('a part is worth more for its name than for a word in its text', () => {
  const part = (heading, text) => ({ small: [heading, 'parts', text] });
  const [name, word] = [part('elements.capacitor', 'stores charge'), part('elements.resistor', 'no capacitor')];
  assert(score(name, ['capacitor']) > score(word, ['capacitor']));
  assert(score(word, ['capacitor']) > 0);
  assert.equal(score(word, ['capacitor', 'charge']), 0);
});
