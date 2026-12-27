// Loads the editor and says how far that is, or why it does not work.

import page from './page.js';

/** Bytes of the program, which the build writes here. A server may compress it,
 * and what it says about the size then does not help. */
const SIZE = Number('__SIZE__') || 0;

const $ = (id) => document.getElementById(id);
const reload = () => location.reload();

/** Shows a text in place of the editor, and buttons if there is something to do. */
function say(title, text, ...acts) {
  $('title').textContent = title;
  $('said').textContent = text;
  $('bar').hidden = true;
  $('actions').replaceChildren(...acts.map(([label, act]) => {
    const button = document.createElement('button');
    Object.assign(button, { type: 'button', textContent: label, onclick: act });
    return button;
  }));
  $('actions').hidden = !acts.length;
  $('cover').hidden = false;
}

/** The program calls this when its window is drawn, or with the reason why there is none. */
globalThis.editorOpened = (trouble) => {
  if (!trouble) {
    $('cover').hidden = true;
    performance.mark('opened');
    return;
  }
  console.error(trouble);
  say('The editor cannot draw here', 'Your browser did not provide the graphics that it needs, WebGPU or WebGL 2.');
};

/** Says that the program is gone, and what can be done with the model. */
function over(why) {
  const again = ['Start again', reload];
  if (!page.safe) return say('The editor has ended', `${why} The browser does not keep the model, so changes of it are lost.`, again);
  const kept = page.whole ? 'your model' : 'the text of your model, and not all of its CAD files';
  return say('The editor has ended', `${why} The browser has kept ${kept}.`, again,
    ['Save it as a file', () => page.rescue()],
    ['Start without it', () => { page.leave(); reload(); }]);
}

// After such a failure the program answers no more, and the page would look frozen.
const ended = (reason) => {
  const own = reason instanceof WebAssembly.RuntimeError;
  if (own) over('Something went wrong inside it.');
  return own;
};
addEventListener('error', (event) => ended(event.error));
addEventListener('unhandledrejection', (event) => ended(event.reason));
// A browser can take WebGL away, such as after a fault of its driver. The program cannot draw again then.
const lost = () => over('Your browser took the graphics away from it.');
document.addEventListener('webglcontextlost', lost, true);
// WebGPU says the same through its device, which only the program has.
if (globalThis.GPUAdapter) {
  const own = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = async function requestDevice(...all) {
    const device = await own.apply(this, all);
    device.lost.then(({ reason }) => { if (reason !== 'destroyed') lost(); });
    return device;
  };
}

/** Whether there is something to draw with. A browser may know WebGPU and have no device for it. */
async function draws() {
  if (document.createElement('canvas').getContext('webgl2')) return true;
  return Boolean(await navigator.gpu?.requestAdapter().catch(() => null));
}

/** Passes a file on and shows how much of it has arrived. */
function counted(file) {
  let got = 0;
  const body = file.body.pipeThrough(new TransformStream({
    transform(part, out) {
      got += part.length;
      if (SIZE) $('bar').value = Math.min(got / SIZE, 1);
      if (SIZE && got >= SIZE) $('said').textContent = 'Starting the editor.';
      out.enqueue(part);
    },
  }));
  return new Response(body, { headers: { 'Content-Type': 'application/wasm' } });
}

async function start() {
  $('title').textContent = 'Model editor';
  $('said').textContent = SIZE ? `Loading the editor, ${(SIZE / 1e6).toFixed(0)} MB.` : 'Loading the editor.';
  $('bar').hidden = false;
  $('actions').hidden = true;
  try {
    const file = fetch(new URL('editor_bg.wasm', import.meta.url));
    const program = await import('./editor.js');
    await page.ready;
    const answer = await file;
    if (!answer.ok) throw new Error(`The server answered ${answer.status}.`);
    await program.default({ module_or_path: counted(answer) });
  } catch (error) {
    console.error(error);
    if (!ended(error)) say('The editor did not load', 'Check your connection, then try again.', ['Try again', reload]);
  }
}

/** Whether this is a phone, also one that lies on its side, or a narrow window. */
const small = () => innerWidth < 700 || Math.min(screen.width, screen.height) < 600;

if (!('WebAssembly' in globalThis) || !(await draws())) {
  say('The editor cannot run here', 'It needs a browser with WebGPU or WebGL 2, and this one has neither. Models can be written and run without it:');
} else if (small()) {
  say('The editor needs more room', 'It shows a text, a diagram and curves beside each other, and is made for a computer.', ['Open it anyway', start]);
} else {
  start();
}
