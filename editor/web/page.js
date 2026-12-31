// What the editor asks of the page: files of the site, files of the visitor,
// links, and the storage of the browser. `src/page.rs` calls these functions.
// None of them sends anything: a model goes to a file, to the storage, or into
// the part of an address after `#`, which browsers never send.

import { pack, unpack } from '../run/link.js';
import { clean, get, put } from './shapes.js';

/** Each work that is kept has its text under a name that begins so. */
const PLACE = 'rustscape-work-';
/** How many of them are kept, without the present one. */
const MOST = 20;
/** The most bytes of all files that are read at once. The program takes less for a model. */
const LARGEST = 48 << 20;
/** A longer address is cut or refused by some programs that pass it on. */
const LONGEST = 32000;

/** The storage, which a browser can refuse to give. */
const storage = (() => {
  try {
    localStorage.setItem(`${PLACE}trial`, '');
    localStorage.removeItem(`${PLACE}trial`);
    return localStorage;
  } catch {
    return null;
  }
})();

const read = (id) => {
  try {
    return JSON.parse(storage.getItem(PLACE + id));
  } catch {
    return null;
  }
};

/** Everything that is kept, the newest first. */
const all = () => (storage ? Object.keys(storage) : [])
  .filter((name) => name.startsWith(PLACE))
  .map((name) => ({ id: name.slice(PLACE.length), ...read(name.slice(PLACE.length)) }))
  .filter((own) => own.work)
  .sort((a, b) => b.time - a.time);

/** The work of this tab. No other tab writes under the same name. */
let own;
let free = () => {};

/** Writes under this name from now on, also after a reload. */
function use(id) {
  own = id;
  try {
    sessionStorage.setItem(PLACE, id);
  } catch { /* A reload then finds the newest work. */ }
}

/** Whether no other tab has a name. Then this one has it as long as `wanted` says so. */
async function lock(id, wanted) {
  if (!navigator.locks) return true;
  return new Promise((go) => {
    navigator.locks.request(PLACE + id, { ifAvailable: true }, (got) => {
      go(Boolean(got));
      return got && wanted() ? new Promise((end) => { free = end; }) : undefined;
    }).catch(() => go(false));
  });
}

/** Takes a name for this tab, unless another tab has it. */
async function hold(id) {
  if (!await lock(id, () => true)) return false;
  use(id);
  return true;
}

const name = () => crypto.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;

/** Finds the work that this tab goes on with. */
async function begin() {
  let id = null;
  try {
    id = sessionStorage.getItem(PLACE);
  } catch { /* As in a new tab. */ }
  if (id && await hold(id)) return;
  if (id && read(id)) {
    // This tab is a copy of another one, and has its work under another name.
    const old = storage.getItem(PLACE + id);
    await hold(name());
    write(old);
    return;
  }
  // A new tab goes on with the newest work that no other tab has.
  for (const { id } of all()) if (await hold(id)) return;
  await hold(name());
}

/** Whether the storage has the work as it is now, and not an older state of it. */
let current = true;

/** Other works than the present one. Those that make room first are at the end:
 * copies of a newer one, then what is in a file or never was changed, then the oldest. */
function others() {
  const seen = new Set();
  const worth = ({ work }) => {
    if (seen.has(work)) return 0;
    seen.add(work);
    try {
      return JSON.parse(work).saved ? 1 : 2;
    } catch {
      return 0;
    }
  };
  return all().filter((one) => one.id !== own).map((one) => ({ ...one, worth: worth(one) }))
    .sort((a, b) => b.worth - a.worth || b.time - a.time);
}

function write(text) {
  const rest = others(), gone = [];
  rest.splice(MOST).forEach((one) => storage.removeItem(PLACE + one.id));
  for (;;) {
    try {
      storage.setItem(PLACE + own, text);
      current = true;
      return true;
    } catch {
      const last = rest.pop();
      if (!last) break;
      gone.push([PLACE + last.id, storage.getItem(PLACE + last.id)]);
      storage.removeItem(PLACE + last.id);
    }
  }
  // No room was enough, so nobody has to give up anything for this.
  gone.reverse().forEach(([name, old]) => storage.setItem(name, old));
  current = false;
  return false;
}

/** The names that a work has for its CAD files in the database, by their paths. */
function shapes(id) {
  try {
    return JSON.parse(read(id)?.work).shapes ?? {};
  } catch {
    return {};
  }
}

/** Whether any work that is kept has a CAD file with this name. */
const used = (id) => all().some((one) => Object.values(shapes(one.id)).includes(id));

/** The CAD files of the work that this tab goes on with, by their names in the
 * database. The program asks for them when it begins and cannot wait then. */
const loaded = new Map();
/** Those of which the database is known to have the content. */
const there = new Set();

async function load() {
  if (!own || !storage) return;
  for (const id of Object.values(shapes(own))) {
    const bytes = await get(id);
    if (bytes) loaded.set(id, bytes);
    if (bytes) there.add(id);
  }
  clean(used).catch(() => {});
}

const strip = () => { if (location.hash) history.replaceState(null, '', location.pathname + location.search); };

/** Reads files that somebody has given, as pairs of a name and bytes. */
async function contents(files) {
  const list = [...files];
  if (list.reduce((sum, one) => sum + one.size, 0) > LARGEST) throw new Error(`These files have ${Math.ceil(list.reduce((sum, one) => sum + one.size, 0) / 2 ** 20)} MB, and the editor reads ${LARGEST >> 20} MB at once`);
  return Promise.all(list.map(async (one) => [one.name, new Uint8Array(await one.arrayBuffer())]));
}

const page = {
  ready: begin().then(load).catch((error) => console.error(error)),
  /** Whether a model is safe when the program ends. */
  get safe() { return Boolean(storage && own && current && read(own)); },

  /** Whether that is so for the CAD files of the model too. */
  get whole() { return Object.values(shapes(own)).every((id) => there.has(id)); },

  /** A CAD file of the work that this tab goes on with, once. */
  loaded(id) {
    const bytes = loaded.get(id);
    loaded.delete(id);
    return bytes;
  },
  /** Any CAD file that the browser has. */
  stored: get,
  /** Keeps a CAD file. Whether that was possible. */
  async store(id, bytes) {
    const kept = await put(id, bytes, used);
    if (kept) there.add(id);
    return kept;
  },

  /** A file of the site, as a text. */
  async load(path) {
    const answer = await fetch(new URL(path, import.meta.url));
    if (!answer.ok) throw new Error(`${path} could not be loaded (${answer.status}).`);
    return answer.text();
  },

  /** The work that this tab had last, if there is one. */
  kept() { return own && storage ? read(own)?.work : undefined; },
  /** Keeps the work. Whether that was possible. */
  keep(title, work) {
    strip();
    return Boolean(storage && own) && write(JSON.stringify({ time: Date.now(), title, work }));
  },
  /** What other tabs and earlier models have left: names, titles and times. */
  earlier() {
    const time = (own) => new Date(own.time).toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' });
    return JSON.stringify(all().filter((one) => one.id !== own).map((one) => ({ id: one.id, title: one.title, time: time(one) })));
  },
  take: (id) => read(id)?.work,
  /** The next work has another name, so that the present one stays. */
  fresh() {
    free();
    const id = name();
    use(id);
    // The answer can come after somebody has opened yet another model.
    lock(id, () => own === id);
  },
  /** Forgets which work this tab had, so that a reload begins without it. */
  leave() {
    const id = name();
    free();
    try { sessionStorage.setItem(PLACE, id); } catch { /* It has no work then either. */ }
  },

  /** Lets somebody choose files. */
  choose() {
    const field = document.createElement('input');
    Object.assign(field, { type: 'file', multiple: true, accept: '.scape,.zip,.json,.step,.stp,.stl,.obj,.gltf,.glb,.bin,.csv,.tsv,.txt,.dat,.asc,.toml', hidden: true });
    document.body.append(field);
    return new Promise((go, fail) => {
      field.onchange = () => contents(field.files).then(go, fail);
      field.oncancel = () => go([]);
      field.click();
    }).finally(() => field.remove());
  },
  /** Calls `take` with files that are dropped anywhere, or with a trouble. */
  dropped(take) {
    const has = (event) => event.dataTransfer?.types.includes('Files');
    addEventListener('dragover', (event) => { if (has(event)) { event.preventDefault(); event.dataTransfer.dropEffect = 'copy'; } }, true);
    addEventListener('drop', (event) => {
      if (!has(event)) return;
      event.preventDefault();
      event.stopPropagation();
      contents(event.dataTransfer.files).then((files) => take(files, null), (error) => take([], error.message));
    }, true);
  },

  /** Puts a model into the address of the page. Whether it was copied too. */
  async share(plan) {
    const text = await pack(JSON.parse(plan)).catch(() => null);
    const place = new URL(location.href);
    place.hash = `m=${text}`;
    if (!text || place.href.length > LONGEST) throw new Error('The model is too large for a link. Save it as a file instead');
    history.replaceState(null, '', place);
    return navigator.clipboard ? navigator.clipboard.writeText(place.href).then(() => true, () => false) : false;
  },
  /** Calls `take` with the model of the address, now and whenever it gets one, or with a trouble. */
  linked(take) {
    const look = async () => {
      // The page that runs models makes and reads the same links.
      if (!location.hash.startsWith('#m=')) return;
      const text = location.hash.slice(3);
      strip();
      const plan = await unpack(text).catch(() => null);
      if (plan) take(JSON.stringify(plan), null);
      else take(null, 'This link has no model that can be read');
    };
    addEventListener('hashchange', look);
    return look();
  },

  /** Downloads the files of the work without the program, after it has ended. */
  async rescue() {
    const files = JSON.parse(this.kept()).files.map(({ path, text }) => [path, text, 'text/plain']);
    for (const [path, id] of Object.entries(shapes(own))) files.push([path, await get(id), 'application/octet-stream']);
    for (const [path, content, type] of files.filter((one) => one[1] !== undefined)) {
      const link = document.createElement('a');
      link.href = URL.createObjectURL(new Blob([content], { type }));
      link.download = path.split('/').pop();
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 60000);
    }
  },
};

/** Some text comes without a key: from a keyboard on the screen, from dictation, or from a
 * list of signs. The browser writes it into a hidden field, and the library of the window
 * compares that with what was there. If it takes the place of selected text that begins with
 * the same letters, the library takes these for old ones and leaves them out. So the
 * selected text goes first and the new one comes then, and no comparison can be mistaken. */
addEventListener('beforeinput', (event) => {
  const { target, inputType, isComposing, cancelable } = event;
  if (isComposing || !cancelable || !(target instanceof HTMLTextAreaElement)) return;
  // The text has a history of its own, and that of the hidden field knows nothing of it.
  if (inputType.startsWith('history')) event.preventDefault();
  if (!['insertText', 'insertReplacementText'].includes(inputType)) return;
  const text = event.data ?? event.dataTransfer?.getData('text/plain');
  const { value, selectionStart: from, selectionEnd: to } = target;
  if (!text || from === to || text[0] !== value[from]) return;
  event.preventDefault();
  for (const own of ['', text]) {
    target.setRangeText(own, target.selectionStart, target.selectionEnd, 'end');
    target.dispatchEvent(new InputEvent('input', { inputType, data: own }));
  }
}, true);

globalThis.editorPage = page;
export default page;
