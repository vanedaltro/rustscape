// The live view of a run in a notebook, for the widget of `_live.py`.
//
// It loads nothing, and every text of a model becomes a text node. The bodies
// of a mechanism are drawn by the page of `Simulation::stage_within`, in a frame
// that can reach neither the notebook nor the network.
//
// Python keeps the run. It sends the state `whole` now and then, and in between
// messages with what is new; the view only sends wishes.

const STYLE = `
.rustscape-live {
  color-scheme: light; --page: #f4f4f1; --panel: #fcfcfb; --ink: #1a1a19; --soft: #5c5b57; --line: #dcdbd6; --mark: #257de0; --bad: #c22f2f;
  box-sizing: border-box; padding: 8px 12px; border: 1px solid var(--line); border-radius: 6px;
  background: var(--panel); color: var(--ink); font: 13px/1.4 system-ui, sans-serif;
}
.rustscape-live.dark {
  color-scheme: dark; --page: #111110; --panel: #1a1a19; --ink: #f2f1ed; --soft: #a9a8a2; --line: #3a3936; --mark: #338ced; --bad: #f07b7b;
}
.rustscape-live [hidden] { display: none !important; }
.rustscape-live .title { font-weight: 600; overflow-wrap: anywhere; }
.rustscape-live iframe { display: block; width: 100%; height: 340px; margin: 6px 0; border: 0; border-radius: 4px; background: var(--page); }
.rustscape-live .curves { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(300px, 100%), 1fr)); gap: 4px 20px; }
.rustscape-live figure { margin: 6px 0; min-width: 0; }
.rustscape-live figcaption, .rustscape-live .slider { display: flex; justify-content: space-between; gap: 8px; }
.rustscape-live figcaption span, .rustscape-live .slider span { overflow-wrap: anywhere; }
.rustscape-live output { font-variant-numeric: tabular-nums; white-space: nowrap; color: var(--soft); }
.rustscape-live svg { display: block; width: 100%; }
.rustscape-live text { fill: var(--soft); font: 11px system-ui, sans-serif; }
.rustscape-live .grid { stroke: var(--line); }
.rustscape-live .curve { fill: none; stroke: var(--mark); stroke-width: 1.6; stroke-linejoin: round; stroke-linecap: round; }
.rustscape-live .sliders { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(300px, 100%), 1fr)); gap: 4px 20px; margin: 6px 0; }
.rustscape-live .slider { align-items: center; }
.rustscape-live .slider input { flex: 1; min-width: 90px; accent-color: var(--mark); }
.rustscape-live .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 12px; padding-top: 6px; border-top: 1px solid var(--line); }
.rustscape-live button, .rustscape-live select {
  font: inherit; color: inherit; background: var(--page); border: 1px solid var(--line); border-radius: 5px; padding: 3px 10px;
}
.rustscape-live button:disabled, .rustscape-live select:disabled { opacity: 0.5; }
.rustscape-live .state { flex: 1; min-width: 140px; color: var(--soft); }
.rustscape-live pre { margin: 6px 0; color: var(--bad); font: 12px/1.4 ui-monospace, monospace; white-space: pre-wrap; overflow-wrap: anywhere; background: none; }
`;

const PACES = [0.01, 0.1, 0.5, 1, 2, 5, 10, 100, 1000];
/** The most points of a curve. */
const MOST = 3000;

/** Numbers from the bytes that a widget gets. */
const bytes = (own) => own.buffer.slice(own.byteOffset, own.byteOffset + own.byteLength);
const doubles = (own) => new Float64Array(bytes(own));

const short = (x, digits = 4) => (Number.isFinite(x) ? String(Number(x.toPrecision(digits))).replace("-", "\u2212") : "\u2014");
const measured = (x, unit) => `${short(x)}${unit === "" || unit === "1" ? "" : ` ${unit}`}`;

/** An element with a class and a text. */
function make(kind, name, text) {
  const own = document.createElement(kind);
  if (name) own.className = name;
  if (text !== undefined) own.textContent = text;
  return own;
}

const SVG = "http://www.w3.org/2000/svg";
function add(parent, kind, attributes, text) {
  const own = document.createElementNS(SVG, kind);
  for (const [name, value] of Object.entries(attributes)) own.setAttribute(name, value);
  if (text !== undefined) own.textContent = text;
  parent.append(own);
  return own;
}

/** Round numbers that divide a range. */
function ticks(low, high, count) {
  const rough = (high - low) / count, power = 10 ** Math.floor(Math.log10(rough));
  const step = [1, 2, 5, 10].map((x) => x * power).find((x) => x >= rough) || rough;
  const list = [];
  for (let k = Math.ceil(low / step - 1e-9); k * step <= high + 1e-9 * step && list.length < 20; k++) list.push(k * step);
  return list;
}

/** Leaves out points and keeps the smallest and the largest of each few. */
function thin(curve) {
  const kept = [];
  for (let k = 0; k < curve.t.length; k += 4) {
    let [low, high] = [k, k];
    for (let own = k; own < Math.min(k + 4, curve.t.length); own++) {
      if (!(curve.v[own] >= curve.v[low])) low = own;
      if (!(curve.v[own] <= curve.v[high])) high = own;
    }
    kept.push(...new Set([Math.min(low, high), Math.max(low, high)]));
  }
  [curve.t, curve.v] = [kept.map((k) => curve.t[k]), kept.map((k) => curve.v[k])];
}

const HEIGHT = 130, LEFT = 52, TOP = 8, BOTTOM = 110;
/** A number with as many digits as tell the marks of an axis apart. */
function mark(x, step) {
  const digits = Math.ceil(Math.log10(Math.abs(x) / step || 1) - 1e-9) + 1;
  return short(x, Math.min(Math.max(digits, 4), 12));
}

/** A curve that grows, with its name, its last value and its axes. */
function plot(parent, { name, unit }, clock) {
  const figure = make("figure"), caption = make("figcaption"), value = make("output");
  caption.append(make("span", "", unit === "" || unit === "1" ? name : `${name} in ${unit}`), value);
  figure.append(caption);
  const svg = add(figure, "svg", { height: HEIGHT, role: "img", "aria-label": `${name} over the time` });
  const grid = add(svg, "g", {}), line = add(svg, "path", { class: "curve" });
  parent.append(figure);
  const own = { t: [], v: [] };
  own.draw = (first, last) => {
    // Texts keep their size in a wide page.
    const right = Math.max(svg.clientWidth, 200) - 10;
    let [low, high] = [Infinity, -Infinity];
    for (const x of own.v) if (Number.isFinite(x)) { low = Math.min(low, x); high = Math.max(high, x); }
    if (low > high) [low, high] = [0, 0];
    // What differs less is the same for the solver.
    const isFlat = high - low <= 1e-9 * Math.max(Math.abs(low), Math.abs(high));
    const pad = isFlat ? Math.abs(low) || 1 : (high - low) * 0.06, from = low - pad, to = high + pad;
    const across = (time) => LEFT + (right - LEFT) * (last > first ? (time - first) / (last - first) : 0);
    const upward = (x) => BOTTOM - (BOTTOM - TOP) * (x - from) / (to - from);
    grid.replaceChildren();
    const upwards = isFlat ? [low] : ticks(from, to, 3);
    for (const tick of upwards) {
      add(grid, "line", { class: "grid", x1: LEFT, x2: right, y1: upward(tick), y2: upward(tick) });
      add(grid, "text", { x: LEFT - 5, y: upward(tick) + 4, "text-anchor": "end" }, mark(tick, upwards[1] - upwards[0]));
    }
    const along = last > first ? ticks(first / clock.seconds, last / clock.seconds, 4) : [];
    for (const tick of along) {
      // The last one would leave the picture.
      const x = across(tick * clock.seconds), end = x > right - 20;
      const text = `${mark(tick, along[1] - along[0])} ${clock.unit}`;
      add(grid, "text", { x: end ? right + 10 : x, y: HEIGHT - 5, "text-anchor": end ? "end" : "middle" }, text);
    }
    let path = "", pen = "M";
    own.t.forEach((time, k) => {
      if (!Number.isFinite(own.v[k])) { pen = "M"; return; }
      path += `${pen}${across(time).toFixed(1)} ${upward(own.v[k]).toFixed(1)}`;
      pen = "L";
    });
    line.setAttribute("d", path);
    value.textContent = own.v.length ? measured(own.v[own.v.length - 1], unit) : "";
  };
  return own;
}

/** Whether the page behind an element is dark. */
function isDark(element) {
  // Outputs in VS Code have no background, but their page names the theme.
  const kind = document.body.dataset.vscodeThemeKind;
  if (kind) return kind === "vscode-dark" || kind === "vscode-high-contrast";
  for (let own = element; own; own = own.parentElement) {
    const [r, g, b, a = 1] = (getComputedStyle(own).backgroundColor.match(/[\d.]+/g) ?? [0, 0, 0, 0]).map(Number);
    if (a > 0.5) return 0.3 * r + 0.6 * g + 0.1 * b < 128;
  }
  return matchMedia("(prefers-color-scheme: dark)").matches;
}

function render({ model, el }) {
  const about = model.get("about"), { clock } = about;
  const root = make("div", "rustscape-live"), curves = make("div", "curves");
  root.append(make("style", "", STYLE), make("div", "title", about.title));

  // The mechanism has a frame without an origin, which draws and nothing else.
  let frame = null, isReady = false, places = null, time = 0;
  const page = model.get("stage");
  if (page) {
    frame = make("iframe");
    frame.setAttribute("sandbox", "allow-scripts");
    frame.title = "The mechanism";
    frame.srcdoc = page;
    root.append(frame);
  }
  const tell = (own) => { if (isReady) frame.contentWindow.postMessage(own, "*"); };
  const place = () => { if (places) tell({ places, time }); };
  const listen = ({ source, data }) => {
    if (!frame || source !== frame.contentWindow || data !== "ready") return;
    isReady = true;
    tell({ dark: root.classList.contains("dark") });
    place();
  };
  window.addEventListener("message", listen);

  root.append(curves);
  const plots = about.curves.map((own) => plot(curves, own, clock));

  // --- Wishes

  const key = crypto.getRandomValues(new Uint32Array(2)).join("-");
  let asked = 0, heard = 0, isLost = false, lost = 0, head = null, hint = 0;
  const say = (wish) => {
    asked++;
    model.send({ ...wish, key, count: asked });
    clearTimeout(hint);
    hint = setTimeout(show, 1200);
  };

  const sliders = make("div", "sliders");
  const inputs = about.inputs.map(({ name, unit, low, high }, index) => {
    const row = make("label", "slider"), field = make("input"), value = make("output");
    Object.assign(field, { type: "range", min: low, max: high, step: (high - low) / 200 });
    row.append(make("span", "", name), field, value);
    sliders.append(row);
    // A hand on the slider gives many values, of which a few are enough.
    let timer = 0, own = { field, sent: 0 };
    const send = () => {
      timer = 0;
      say({ kind: "set", index, value: Number(field.value) });
      own.sent = asked;
    };
    field.addEventListener("input", () => {
      value.textContent = measured(Number(field.value), unit);
      own.sent = Infinity;
      if (!timer) timer = setTimeout(send, 100);
    });
    own.show = (now) => {
      // What Python has not heard yet is newer than what it says.
      if (own.sent > heard) return;
      field.value = now;
      value.textContent = measured(now, unit);
    };
    return own;
  });
  if (inputs.length) root.append(sliders);

  const bar = make("div", "bar"), state = make("output", "state"), problem = make("pre");
  const pause = make("button", "", "Pause"), stop = make("button", "", "Stop"), pace = make("select"), pacing = make("label", "", "Pace ");
  pause.type = stop.type = "button";
  pace.add(new Option("as fast as possible", ""));
  for (const own of [...new Set([...PACES, about.pace].filter(Boolean))].sort((a, b) => a - b)) pace.add(new Option(`${own} x`, own));
  pacing.append(pace);
  pause.addEventListener("click", () => say({ kind: head?.paused ? "resume" : "pause" }));
  stop.addEventListener("click", () => say({ kind: "stop" }));
  pace.addEventListener("change", () => say({ kind: "pace", value: Number(pace.value) || null }));
  bar.append(pause, stop, pacing, state);
  problem.setAttribute("role", "alert");
  problem.hidden = true;
  root.append(bar, problem);
  // JupyterLab would take the arrow keys away from what has the focus.
  for (const own of root.querySelectorAll("input, select, button")) own.setAttribute("data-lm-suppress-shortcuts", "true");

  // --- What Python says

  const time = (own) => `${short(own / clock.seconds)} ${clock.unit}`;
  function show() {
    if (!head) return;
    const { end } = head, isWaiting = asked > heard;
    pause.hidden = stop.hidden = pacing.hidden = Boolean(end);
    for (const own of [pause, stop, pace, ...inputs.map((one) => one.field)]) own.disabled = isLost || Boolean(end);
    pause.textContent = head.paused ? "Go on" : "Pause";
    if (!isWaiting && document.activeElement !== pace) pace.value = head.pace ?? "";
    inputs.forEach((own, k) => own.show(head.inputs[k]));
    const at = `${time(head.time)} of ${time(about.stop)}`;
    let text = head.paused ? "paused" : head.behind > 0.1 ? `${short(head.behind)} s behind its pace` : "running";
    if (end) text = end.text;
    else if (isLost) text = "the connection to Python is gone, so this view stands still";
    else if (isWaiting) text += "; Python is busy with a cell and answers after it";
    state.textContent = `${at}, ${text}`;
    problem.hidden = !end?.problem;
    problem.textContent = end?.problem ?? "";
  }

  let isDue = false;
  function draw() {
    if (isDue) return;
    isDue = true;
    requestAnimationFrame(() => {
      isDue = false;
      let [first, last] = [Infinity, -Infinity];
      for (const { t } of plots) if (t.length) { first = Math.min(first, t[0]); last = Math.max(last, t[t.length - 1]); }
      plots.forEach((own) => own.draw(first, last));
    });
  }

  /** Takes over how the run goes. */
  function take(own) {
    head = own;
    // What was still on its way when the kernel ended is no sign of life.
    if (Date.now() > lost + 2000) isLost = false;
    if (own.heard[0] === key) {
      heard = Math.max(heard, own.heard[1]);
      if (heard >= asked) clearTimeout(hint);
    }
    show();
  }
  let number = 0;
  function whole() {
    const own = model.get("whole");
    if (own.number < number) return;
    number = own.number;
    own.curves.forEach(([t, v], k) => { [plots[k].t, plots[k].v] = [Array.from(doubles(t)), Array.from(doubles(v))]; });
    time = own.head.time;
    if (own.places.byteLength) { places = bytes(own.places); place(); }
    take(own.head);
    draw();
  }
  function more(own, buffers) {
    if (own.kind !== "more" || own.number <= number) return;
    const isGap = own.after !== number;
    number = own.number;
    const t = doubles(buffers[0]), v = doubles(buffers[1]);
    plots.forEach((one, k) => {
      t.forEach((at, row) => {
        while (one.t.length && one.t[one.t.length - 1] >= at) { one.t.pop(); one.v.pop(); }
        one.t.push(at);
        one.v.push(v[row * plots.length + k]);
      });
      if (one.t.length > MOST) thin(one);
    });
    time = own.head.time;
    if (buffers[2].byteLength) { places = bytes(buffers[2]); place(); }
    take(own.head);
    draw();
    // Something came before this view was there. Nobody waits for this wish.
    if (isGap) model.send({ kind: "whole", key, count: asked });
  }
  const lose = () => { isLost = true; lost = Date.now(); show(); };
  model.on("change:whole", whole);
  model.on("msg:custom", more);
  model.on("comm_live_update", lose);

  // --- Colours

  const colour = () => {
    if (!root.isConnected) return;
    const dark = isDark(root.parentElement);
    root.classList.toggle("dark", dark);
    tell({ dark });
  };
  const themes = new MutationObserver(colour);
  const sizes = new ResizeObserver(() => { colour(); draw(); });
  themes.observe(document.body, { attributes: true });
  sizes.observe(root);

  el.append(root);
  whole();
  return () => {
    window.removeEventListener("message", listen);
    themes.disconnect();
    sizes.disconnect();
    clearTimeout(hint);
    model.off("change:whole", whole);
    model.off("msg:custom", more);
    model.off("comm_live_update", lose);
  };
}

export default { render };
