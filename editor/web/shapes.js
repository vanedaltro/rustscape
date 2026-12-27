// CAD files of the works that the browser keeps, in its database: they can be
// larger than all that `localStorage` takes. A work has their names, and the
// same content is there once for all works. Nothing here sends anything.

const NAME = 'rustscape-shapes';
/** How long a file stays that no work has, in milliseconds. Another tab may have
 * stored it a moment before the work that needs it, or bring it back with undo. */
const PATIENCE = 24 * 3600 * 1000;

const done = (request) => new Promise((go, fail) => {
  request.onsuccess = () => go(request.result);
  request.onerror = () => fail(request.error);
});

let opened;
/** The database, which a browser can refuse to open. */
function base() {
  opened ??= new Promise((go, fail) => {
    const request = indexedDB.open(NAME, 1);
    request.onupgradeneeded = () => request.result.createObjectStore('shapes');
    request.onblocked = () => fail(new Error('blocked'));
    done(request).then(go, fail);
  });
  return opened;
}

/** Does something with the files, and waits until the database has it. */
async function use(mode, act) {
  const work = (await base()).transaction('shapes', mode);
  const ended = new Promise((go, fail) => {
    work.oncomplete = go;
    work.onabort = () => fail(work.error);
    work.onerror = () => fail(work.error);
  });
  const answer = done(act(work.objectStore('shapes')));
  answer.catch(() => {});
  await ended;
  return answer;
}

/** The content of a file, or nothing. */
export async function get(id) {
  return (await use('readonly', (all) => all.get(id)).catch(() => undefined))?.bytes;
}

/** Keeps a file. Whether that was possible. */
export async function put(id, bytes, used) {
  const own = { bytes, time: Date.now() };
  const write = () => use('readwrite', (all) => all.put(own, id));
  try {
    await write();
    return true;
  } catch {
    // Perhaps there is room without the files that nobody needs. Those of the
    // last minute may belong to a work that another tab is about to keep.
    try {
      await clean(used, 60_000);
      await write();
      return true;
    } catch {
      return false;
    }
  }
}

/** Removes files that no work has. `used` says it of a name. */
export async function clean(used, patience = PATIENCE) {
  const names = await use('readonly', (all) => all.getAllKeys());
  for (const id of names.filter((one) => !used(one))) {
    const own = await use('readonly', (all) => all.get(id));
    if (own && Date.now() - own.time >= patience) await use('readwrite', (all) => all.delete(id));
  }
}
