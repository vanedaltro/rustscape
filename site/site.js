// What the pages of the documentation and the gallery do: they find words, open
// models in the page that runs them, and let a keyboard scroll what is wide.

import { pack } from './run/link.js';

/** Where the site begins, seen from the page. */
const ROOT = new URL('./', import.meta.url);
/** The most parts of pages that the search shows. */
const MOST = 30;

// Models

/** The text of a model beside the link, or of the element that it names. */
const model = (link) => (document.getElementById(link.dataset.model) ?? link.previousElementSibling).textContent;

/** Writes the model into the address of its link, where the other page finds it. */
async function complete(link) {
  const { stop, show = '', every = '' } = link.dataset;
  const packed = await pack({ text: model(link), stop, every, show: show.split('\n').filter(Boolean) });
  link.hash = `m=${packed}`;
}

// Few visitors follow a link, and a page can have many: they are completed when
// they come near.
const near = new IntersectionObserver((list) => {
  for (const { isIntersecting, target } of list) {
    if (!isIntersecting) continue;
    near.unobserve(target);
    // Without its text, the link still opens the page.
    complete(target).catch(() => {});
  }
}, { rootMargin: '600px' });
document.querySelectorAll('a[data-stop]').forEach((link) => near.observe(link));

// What is wider than the page

const wide = document.querySelectorAll('pre, .wide, .picture');
const widths = new ResizeObserver((list) => {
  for (const { target } of list) {
    const more = target.scrollWidth > target.clientWidth + 1 || target.scrollHeight > target.clientHeight + 1;
    // Only what scrolls should stop the Tab key.
    if (more) target.tabIndex = 0; else target.removeAttribute('tabindex');
  }
});
wide.forEach((own) => widths.observe(own));

// The list of pages: open beside the text, and closed above it on a telephone

const contents = document.getElementById('site-contents');
if (contents) {
  const beside = matchMedia('(min-width:981px)');
  const adapt = () => { contents.open = beside.matches; };
  beside.addEventListener('change', adapt);
  adapt();
  const own = contents.querySelector('[aria-current]');
  const box = contents.parentElement;
  if (own && beside.matches) box.scrollTop = own.offsetTop - box.clientHeight / 3;
}

// Search

const field = document.getElementById('site-find');
const found = document.getElementById('site-found');
let index;

/** Loads the index, which has all words, when somebody begins to search. */
function load() {
  index ??= fetch(new URL('docs/index.json', ROOT)).then((answer) => {
    if (!answer.ok) throw new Error('no index');
    return answer.json();
  }).then((pages) => pages.flatMap(([title, address, above, parts]) => parts.map(([id, heading, text]) => {
    const own = { title, address, above, id, heading: heading || title, text };
    own.small = [own.heading, title, text].map((part) => part.toLowerCase());
    return own;
  })));
  index.catch(() => { index = undefined; });
  return index;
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

/** The text around the first word, with all words marked. */
function around({ text, small }, words) {
  const places = words.map((word) => small[2].indexOf(word)).filter((place) => place >= 0);
  const middle = places.length ? Math.min(...places) : 0;
  const start = Math.max(0, middle - 50);
  const line = document.createElement('span');
  line.append(start ? '…' : '', ...marked(text.slice(start, start + 170), words), start + 170 < text.length ? '…' : '');
  return line;
}

function marked(text, words) {
  const sign = (word) => word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  // Every second part is one of the words.
  return text.split(new RegExp(`(${words.map(sign).join('|')})`, 'gi')).map((part, k) => {
    if (k % 2 === 0) return part;
    const mark = document.createElement('mark');
    mark.textContent = part;
    return mark;
  });
}

function say(text) {
  const line = document.createElement('p');
  line.setAttribute('role', 'status');
  line.textContent = text;
  return line;
}

async function search() {
  const words = field.value.toLowerCase().split(/\s+/).filter(Boolean);
  found.hidden = !words.length;
  if (!words.length) return;
  if (!found.firstChild) found.replaceChildren(say('One moment'));
  let parts;
  try {
    parts = await load();
  } catch {
    found.replaceChildren(say('The index could not be loaded.'));
    return;
  }
  // Somebody may have gone on writing meanwhile.
  if (words.join(' ') !== field.value.toLowerCase().split(/\s+/).filter(Boolean).join(' ')) return;
  const good = parts.map((own) => [score(own, words), own]).filter(([own]) => own > 0);
  good.sort(([a], [b]) => b - a);
  const links = good.slice(0, MOST).map(([, own]) => {
    const link = document.createElement('a');
    link.href = new URL(own.address + (own.id && `#${own.id}`), ROOT);
    const name = document.createElement('b');
    name.append(...marked(own.heading, words));
    const place = document.createElement('small');
    place.textContent = ` ${own.above}${own.heading === own.title ? '' : `, ${own.title}`}`;
    link.append(name, place, around(own, words));
    return link;
  });
  const count = good.length > MOST ? `The best ${MOST} of ${good.length} places` : good.length === 1 ? 'One place' : `${good.length} places`;
  found.replaceChildren(say(good.length ? count : 'Nothing has all of these words.'), ...links);
  found.scrollTop = 0;
}

if (field) {
  field.addEventListener('focus', () => { load().catch(() => {}); if (field.value) search(); }, { passive: true });
  field.addEventListener('input', search);
  const box = field.parentElement;
  const step = (event) => {
    const links = [...found.querySelectorAll('a')], place = links.indexOf(document.activeElement);
    if (event.key === 'Escape') {
      found.hidden = true;
      field.focus();
      found.hidden = true;
    } else if (event.key === 'ArrowDown') {
      links[Math.min(place + 1, links.length - 1)]?.focus();
    } else if (event.key === 'ArrowUp') {
      (links[place - 1] ?? field).focus();
    } else if (event.key === 'Enter' && document.activeElement === field) {
      links[0]?.click();
    } else {
      return;
    }
    event.preventDefault();
  };
  box.addEventListener('keydown', step);
  box.addEventListener('focusout', (event) => { if (!box.contains(event.relatedTarget)) found.hidden = true; });
  // A link to a heading of the same page does not load it again.
  found.addEventListener('click', (event) => { if (event.target.closest('a')) found.hidden = true; });
  addEventListener('keydown', (event) => {
    if (event.key === '/' && !event.target.closest('input, textarea, select') && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      field.focus();
    }
  });
}
