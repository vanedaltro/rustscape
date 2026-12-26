// Which words the search looks for, and how well a part of a page answers them.

// Words of a question that say nothing about its subject.
const EMPTY = new Set('a an and are can do does for how i in is it my of on or the to what where with'.split(' '));

/** The words to look for. One in the plural also finds the singular, which it contains. */
export function sought(text) {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  const kept = words.filter((word) => !EMPTY.has(word));
  return (kept.length ? kept : words).map((word) => {
    if (!/^\p{L}{3,}s$/u.test(word) || /(ss|us|is)$/.test(word)) return word;
    // `batteries`, but not `series`.
    if (word.endsWith('ies')) return word.length > 7 ? word.slice(0, -3) : word;
    return word.replace(/((?<=[sxz]|ch|sh)e)?s$/, '');
  });
}

/** How well a part answers the words, or 0 if one of them is missing. */
export function score({ small: [heading, title, text] }, words) {
  let sum = 0;
  for (const word of words) {
    const place = text.indexOf(word);
    let own = place < 0 ? 0 : 1;
    // The beginning of a word is worth more than the middle.
    if (place === 0 || (place > 0 && !/[\p{L}\p{N}]/u.test(text[place - 1]))) own += 1;
    if (title.includes(word)) own += 3;
    if (heading.includes(word)) own += 8;
    if (heading.split(/[^\p{L}\p{N}_]+/u).includes(word)) own += 8;
    if (heading === word) own += 20;
    if (!own) return 0;
    sum += own;
  }
  // All words side by side.
  const phrase = words.join(' ');
  if (words.length > 1) sum += (heading.includes(phrase) ? 20 : 0) + (text.includes(phrase) ? 6 : 0);
  return sum;
}
