// Opens a page of `Simulation::save_view` in a browser without a window and
// uses it like a person would. Needs only Node:
//
//     node browser.mjs BROWSER PAGE [PICTURE.png]
//
// BROWSER is a program of the Chromium family. The page must be the one that
// the test `a_browser_shows_the_page` writes, with a shorter one beside it, or
// `sea.html` of the test `a_browser_shows_the_sea`. That test compares the heights of the
// water that this prints.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { inflateSync } from "node:zlib";

const [browser, page, picture] = process.argv.slice(2);
const profile = mkdtempSync(join(tmpdir(), "rustscape-view-"));
const child = spawn(browser, [
  "--headless", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run",
  "--no-default-browser-check", "--disable-background-networking", "--use-angle=swiftshader",
  "--enable-unsafe-swiftshader", "--window-size=1000,700", "about:blank",
], { stdio: ["ignore", "ignore", "pipe"] });
const wait = (time) => new Promise((done) => setTimeout(done, time));

try {
  await (page.endsWith("sea.html") ? sea() : test());
  console.log("the page works");
} finally {
  const gone = new Promise((done) => child.once("exit", done));
  child.kill();
  await Promise.race([gone, wait(5000)]);
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
}

async function connect() {
  const address = await new Promise((done, fail) => {
    let text = "";
    child.stderr.on("data", (part) => {
      text += part;
      const found = text.match(/DevTools listening on ws:\/\/([^/]+)\//);
      if (found) done(found[1]);
    });
    child.once("exit", () => fail(new Error(`the browser ended: ${text}`)));
    setTimeout(() => fail(new Error("the browser does not answer")), 30000).unref();
  });
  const targets = await (await fetch(`http://${address}/json/list`)).json();
  const socket = new WebSocket(targets.find((own) => own.type === "page").webSocketDebuggerUrl);
  await new Promise((done) => socket.addEventListener("open", done));
  const waiting = new Map(), events = [];
  let count = 0;
  socket.addEventListener("message", ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) waiting.get(message.id)(message); else events.push(message);
  });
  const send = async (method, params = {}) => {
    const answer = new Promise((done) => waiting.set(++count, done));
    socket.send(JSON.stringify({ id: count, method, params }));
    const { error, result } = await answer;
    if (error) throw new Error(`${method}: ${error.message}`);
    return result;
  };
  return { send, events };
}

/** The pixels of a picture in PNG with 8 bits for red, green, blue and maybe alpha. */
function pixels(png) {
  const width = png.readUInt32BE(16), height = png.readUInt32BE(20);
  const depth = png[25] === 6 ? 4 : 3;
  const parts = [];
  for (let at = 8; at < png.length;) {
    const size = png.readUInt32BE(at);
    if (png.toString("latin1", at + 4, at + 8) === "IDAT") parts.push(png.subarray(at + 8, at + 8 + size));
    at += size + 12;
  }
  const raw = inflateSync(Buffer.concat(parts)), row = width * depth;
  const own = new Uint8Array(row * height);
  for (let y = 0; y < height; y++) {
    const kind = raw[y * (row + 1)];
    for (let x = 0; x < row; x++) {
      const a = x < depth ? 0 : own[y * row + x - depth], b = y ? own[(y - 1) * row + x] : 0;
      const c = x < depth || !y ? 0 : own[(y - 1) * row + x - depth], p = a + b - c;
      const [pa, pb, pc] = [Math.abs(p - a), Math.abs(p - b), Math.abs(p - c)];
      const guess = [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][kind];
      own[y * row + x] = raw[y * (row + 1) + 1 + x] + guess;
    }
  }
  return { width, height, at: (x, y) => own.subarray(y * row + x * depth, y * row + x * depth + 3) };
}

/** The corners of the drawn surface at some times, and how the picture changes. */
async function sea() {
  const { send, events } = await connect();
  for (const domain of ["Page", "Runtime", "Log"]) await send(`${domain}.enable`);
  await send("Page.navigate", { url: pathToFileURL(page).href });
  const ask = async (expression) => {
    const { result, exceptionDetails } = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    assert.equal(exceptionDetails, undefined, JSON.stringify(exceptionDetails));
    return result.value;
  };
  for (let tries = 0; !await ask("!!document.getElementById('clock')?.textContent"); tries++) {
    assert(tries < 100, "the page does not load");
    await wait(100);
  }
  const drawn = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done())))";
  const shot = async () => {
    await ask(drawn);
    return (await send("Page.captureScreenshot", { format: "png" })).data;
  };
  const choose = (time) => ask(`(() => { const own = document.getElementById("time"); own.value = ${time}; own.dispatchEvent(new Event("input")); })()`);
  // The sea is drawn last, so its points are still bound.
  const corners = `(() => {
    const gl = document.getElementById("scene").getContext("webgl2");
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.getVertexAttrib(0, gl.VERTEX_ATTRIB_ARRAY_BUFFER_BINDING));
    const all = new Float32Array(gl.getBufferParameter(gl.ARRAY_BUFFER, gl.BUFFER_SIZE) / 4);
    gl.getBufferSubData(gl.ARRAY_BUFFER, 0, all);
    return Array.from(all);
  })()`;
  const seen = new Set();
  for (const time of [0, 0.7, 1.95, 2.6, 4]) {
    await choose(time);
    seen.add(await shot());
    const all = await ask(corners), count = all.length / 3;
    assert(count > 1000, `the surface has ${count} corners`);
    for (let k = 0; k < 20; k++) console.log("sea", time, ...all.slice(3 * Math.floor(k * count / 20)).slice(0, 3));
  }
  assert.equal(seen.size, 5, "the picture changes with the time");
  if (picture) writeFileSync(picture, Buffer.from(await shot(), "base64"));
  assert.equal(await ask("document.getElementById('water').hidden"), false);
  await ask("document.getElementById('sea').click()");
  const without = await shot();
  assert(!seen.has(without), "the sea can be switched off");
  await ask("document.getElementById('sea').click()");
  assert(seen.has(await shot()), "and on again");
  const wrong = events.filter(({ method, params }) => method === "Runtime.exceptionThrown"
    || method === "Log.entryAdded" && params.entry.level === "error");
  assert.deepEqual(wrong, []);
}

async function test() {
  const { send, events } = await connect();
  for (const domain of ["Page", "Runtime", "Network", "Log"]) await send(`${domain}.enable`);
  // As on a computer without any network.
  await send("Network.emulateNetworkConditions", { offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0 });
  const url = pathToFileURL(page).href;
  await send("Page.navigate", { url });
  const ask = async (expression) => {
    const { result, exceptionDetails } = await send("Runtime.evaluate", { expression, returnByValue: true });
    assert.equal(exceptionDetails, undefined, JSON.stringify(exceptionDetails));
    return result.value;
  };
  for (let tries = 0; await ask("document.readyState") !== "complete" || !await ask("!!document.getElementById('clock')?.textContent"); tries++) {
    assert(tries < 100, "the page does not load");
    await wait(100);
  }
  const box = await ask("(({ x, y, width, height }) => ({ x, y, width, height }))(document.getElementById('scene').getBoundingClientRect())");
  assert(box.width > 300 && box.height > 300, "there is no room for the scene");
  assert.equal(await ask("document.getElementById('problem').hidden"), true, await ask("document.getElementById('problem').textContent"));

  /** Where the red ball is, relative to the middle of the scene in pixels. */
  const ball = async () => {
    await wait(300);
    const { data } = await send("Page.captureScreenshot", { format: "png", clip: { ...box, scale: 1 } });
    const { width, height, at } = pixels(Buffer.from(data, "base64"));
    let [count, sumX, sumY] = [0, 0, 0];
    for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
      const [r, g, b] = at(x, y);
      if (r > 60 && r > 3 * g && r > 3 * b) { count++; sumX += x + 0.5; sumY += y + 0.5; }
    }
    assert(count > 100, `the ball covers ${count} pixels`);
    return { x: sumX / count - width / 2, y: height / 2 - sumY / count };
  };
  const near = (own, expected, tolerance) => assert(
    Math.hypot(own.x - expected.x, own.y - expected.y) <= tolerance,
    `${JSON.stringify(own)} is not ${JSON.stringify(expected)}`,
  );
  // The ball with a radius of 0.1 m rolls nowhere: it slides from x = 0 to 2 m
  // in 2 s. The view shows a box around this from a distance of 1.6 times its
  // diagonal, 60 degrees to the side and 0.35 rad from above, 0.7 rad wide.
  const distance = 1.6 * Math.hypot(2.2, 0.2, 0.2);
  const half = Math.min(box.width, box.height) / 2;
  const expected = (time, yaw = -Math.PI / 3, pitch = 0.35) => {
    const x = time - 1, depth = distance - x * Math.cos(pitch) * Math.cos(yaw);
    const by = half / Math.tan(0.35) / depth;
    return { x: -x * Math.sin(yaw) * by, y: -x * Math.sin(pitch) * Math.cos(yaw) * by };
  };
  const choose = (time) => ask(`(() => { const own = document.getElementById("time"); own.value = ${time}; own.dispatchEvent(new Event("input")); })()`);
  const shown = () => ask("document.querySelector('figcaption output').textContent");
  near(await ball(), expected(0), 2);
  assert.equal(await shown(), "0 m at 0 s");
  await choose(1.5);
  near(await ball(), expected(1.5), 2);
  assert.equal(await shown(), "1.5 m at 1.5 s");
  if (picture) {
    const { data } = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(picture, Buffer.from(data, "base64"));
  }

  const mouse = (type, x, y, more = {}) => send("Input.dispatchMouseEvent", { type, x, y, ...more });
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await mouse("mousePressed", x, y, { button: "left", buttons: 1, clickCount: 1 });
  await mouse("mouseMoved", x + 60, y + 30, { button: "left", buttons: 1 });
  await mouse("mouseReleased", x + 60, y + 30, { button: "left", clickCount: 1 });
  near(await ball(), expected(1.5, -Math.PI / 3 - 0.4, 0.55), 2);
  const before = await ball();
  await mouse("mouseWheel", x, y, { deltaX: 0, deltaY: -200 });
  const after = await ball();
  assert(Math.hypot(after.x, after.y) > 1.3 * Math.hypot(before.x, before.y), "it does not zoom");
  await ask("document.getElementById('reset').click()");
  near(await ball(), expected(1.5), 2);

  await choose(0);
  const time = () => ask("Number(document.getElementById('time').value)");
  await ask("document.getElementById('play').click()");
  await wait(700);
  const middle = await time();
  assert(middle > 0.2 && middle < 2, `it plays until ${middle} s`);
  assert.equal(await ask("document.getElementById('play').textContent"), "Pause");
  await wait(2500);
  assert.equal(await time(), 2);
  assert.equal(await ask("document.getElementById('play').textContent"), "Play");
  near(await ball(), expected(2), 2);

  // Pressing in a plot goes to that time.
  const plot = await ask("(({ x, y, width, height }) => ({ x, y, width, height }))(document.querySelector('figure svg').getBoundingClientRect())");
  await mouse("mousePressed", plot.x + plot.width / 2, plot.y + 50, { button: "left", buttons: 1, clickCount: 1 });
  await mouse("mouseReleased", plot.x + plot.width / 2, plot.y + 50, { button: "left", clickCount: 1 });
  const chosen = await time();
  assert(chosen > 0.7 && chosen < 1.1, `the plot goes to ${chosen} s`);

  const opened = events.filter((own) => own.method === "Network.requestWillBeSent").map((own) => own.params.request.url);
  assert.deepEqual(opened.filter((own) => !own.startsWith("data:")), [url]);
  const wrong = events.filter(({ method, params }) => method === "Runtime.exceptionThrown"
    || method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(params.type)
    || method === "Log.entryAdded" && params.entry.level === "error");
  assert.deepEqual(wrong, []);

  // Nothing is cut off at the side of a plot, which is 352 units wide. A run
  // of 1.5 s has a longer text at the end of the axis.
  await send("Page.navigate", { url: url.replace(/\.html$/, "-short.html") });
  for (let tries = 0; await ask("document.getElementById('time')?.max") !== "1.5"; tries++) {
    assert(tries < 100, "the second page does not load");
    await wait(100);
  }
  const ends = await ask("[...document.querySelectorAll('figure text')].map((own) => own.getBBox()).map((own) => own.x + own.width)");
  assert(ends.length > 5 && ends.every((own) => own <= 352.1), `texts end at ${ends}`);
}
