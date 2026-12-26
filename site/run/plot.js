// Curves over the time, one chart for each unit, with one cursor through all.

const DASHES = ['', '9 4', '2 4', '12 4 2 4', '5 3', '14 3 5 3'];
const LEFT = 64, RIGHT = 12, TOP = 10, HEIGHT = 190, BOTTOM = 24;
export const MOST = DASHES.length;

const TIMES = [[3600, 'hr'], [60, 'min'], [1, 's'], [1e-3, 'ms'], [1e-6, 'us'], [1e-9, 'ns']];

/** A unit of time in which numbers up to `end` are easy to read. */
export function timeUnit(end) {
  const [size, name] = TIMES.find(([size]) => end >= 2 * size && !(size === 60 && end < 600) && !(size === 3600 && end < 7200)) ?? TIMES.at(-1);
  return { size, name };
}

/** A number with five digits at most, or as many as are asked for. */
export function short(value, digits = 5) {
  if (value === null || value === undefined || Number.isNaN(value)) return '–';
  const size = Math.abs(value);
  const text = size !== 0 && (size >= 1e6 || size < 1e-3) ? value.toExponential(digits - 2).replace(/\.?0+e/, 'e').replace('e+', 'e') : String(Number(value.toPrecision(digits)));
  return text.replaceAll('-', '−');
}

/** The least part of its largest value that a chart shows as its height, which is
 * the usual tolerance of a run. Below it there are mostly errors of the solver. */
const LEAST = 1e-6;

/** The lowest and the highest value of a chart whose curves lie between two. */
export function range(low, high) {
  if (low > high) return [0, 1];
  const size = Math.max(Math.abs(low), Math.abs(high));
  const least = size * LEAST, middle = low / 2 + high / 2;
  if (high - low < least && size > 0) return [middle - 0.05 * size, middle + 0.05 * size];
  const pad = (high - low) * 0.05 || 1;
  // A curve that touches zero shows it as its edge.
  return [low - (low === 0 && high > 0 ? 0 : pad), high + (high === 0 && low < 0 ? 0 : pad)];
}

/** How many digits tell round numbers between two values apart. */
export const digits = (low, high) => Math.min(15, Math.max(5, 2 + Math.ceil(Math.log10(Math.max(Math.abs(low), Math.abs(high)) / (high - low)))));

/** Round numbers between two values. */
export function ticks(low, high, count) {
  const raw = (high - low) / count, power = 10 ** Math.floor(Math.log10(raw));
  const step = power * [1, 2, 5, 10].find((own) => own * power >= raw * 0.999);
  const list = [];
  // Not more than fit, also where the next number is the same because of rounding.
  for (let k = Math.ceil(low / step - 1e-9); k * step <= high + 1e-9 * step && list.length <= count; k++) list.push(Number((k * step).toPrecision(15)));
  return list;
}

/** The last place in `times` that is not after `time`. */
function place(times, time) {
  let low = 0, high = times.length - 1;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (times[middle] <= time) low = middle; else high = middle - 1;
  }
  return low;
}

/** The value at a time, on a line between the recorded ones. */
function between(times, values, time) {
  const k = place(times, time);
  if (k + 1 >= times.length || times[k + 1] === times[k]) return values[k];
  return values[k] + (values[k + 1] - values[k]) * (time - times[k]) / (times[k + 1] - times[k]);
}

/** A path with the first, the lowest, the highest and the last value of each pixel. */
function path(times, values, x, y) {
  let text = '', pixel = null, group = [], open = false;
  const flush = () => {
    if (!group.length) return;
    const by = (better) => group.reduce((a, b) => (better(values[b], values[a]) ? b : a));
    const chosen = new Set([group[0], by((a, b) => a < b), by((a, b) => a > b), group.at(-1)]);
    for (const k of [...chosen].sort((a, b) => a - b)) {
      text += `${open ? 'L' : 'M'}${x(times[k]).toFixed(1)} ${y(values[k]).toFixed(1)}`;
      open = true;
    }
    group = [];
  };
  for (let k = 0; k < times.length; k++) {
    const own = Math.floor(x(times[k]));
    if (own !== pixel || !Number.isFinite(values[k])) flush();
    pixel = own;
    if (Number.isFinite(values[k])) group.push(k); else open = false;
  }
  flush();
  return text;
}

/** What a curve looks like: its colour, and dashes for who sees none. */
const look = (slot) => `stroke="var(--s${slot + 1})" stroke-dasharray="${DASHES[slot]}"`;

export class Plot {
  /** `moved` hears the time under the pointer. */
  constructor(box, moved) {
    Object.assign(this, { box, moved, curves: [], times: [], now: null });
    box.addEventListener('pointermove', (event) => this.point(event));
    box.addEventListener('pointerdown', (event) => this.point(event));
    box.addEventListener('keydown', (event) => this.key(event));
    new ResizeObserver(() => { if (box.clientWidth !== this.width) this.draw(); }).observe(box);
  }

  /** Shows curves, each with a name, a unit, values and a slot of the colours. */
  show(times, curves) {
    Object.assign(this, { times, curves });
    if (!times.length) return;
    [this.first, this.last] = [times[0], times.at(-1)];
    this.unit = timeUnit(this.last);
    this.draw();
    this.move(Math.min(Math.max(this.now ?? this.last, this.first), this.last));
  }

  x(time) {
    return LEFT + (this.width - LEFT - RIGHT) * (time - this.first) / (this.last - this.first || 1);
  }

  draw() {
    this.width = this.box.clientWidth;
    if (!this.width || !this.times.length) return;
    const units = [...new Set(this.curves.map((own) => own.unit))];
    this.box.replaceChildren(...units.map((unit) => this.chart(unit, this.curves.filter((own) => own.unit === unit))));
    if (this.now !== null) this.move(this.now);
  }

  chart(unit, curves) {
    let low = Infinity, high = -Infinity;
    for (const { values } of curves) for (const value of values) if (Number.isFinite(value)) { if (value < low) low = value; if (value > high) high = value; }
    [low, high] = range(low, high);
    const precise = digits(low, high);
    const base = TOP + HEIGHT, y = (value) => base - HEIGHT * (value - low) / (high - low);
    const right = this.width - RIGHT;
    const row = (value) => `<path class="grid" d="M${LEFT} ${y(value)}H${right}"/><text x="${LEFT - 8}" y="${y(value) + 4}" text-anchor="end">${short(value, precise)}</text>`;
    const column = (value, k, all) => {
      const at = this.x(value * this.unit.size);
      const side = at > right - 24 ? 'end' : 'middle';
      return `<path class="grid" d="M${at} ${base}v5"/><text x="${side === 'end' ? right : at}" y="${base + 19}" text-anchor="${side}">${short(value)}${k === all.length - 1 ? ` ${this.unit.name}` : ''}</text>`;
    };
    const figure = document.createElement('figure');
    figure.className = 'chart';
    figure.innerHTML = `<ul></ul><svg viewBox="0 0 ${this.width} ${base + BOTTOM}" height="${base + BOTTOM}" aria-hidden="true">`
      + ticks(low, high, 4).map(row).join('')
      + ticks(this.first / this.unit.size, this.last / this.unit.size, this.width < 500 ? 4 : 6).map(column).join('')
      + curves.map((own) => `<path class="curve" ${look(own.slot)} d="${path(this.times, own.values, (time) => this.x(time), y)}"/>`).join('')
      + `<path class="now" d="M0 ${TOP}V${base}"/></svg>`;
    figure.firstChild.append(...curves.map((own) => {
      const item = document.createElement('li');
      item.innerHTML = `<svg viewBox="0 0 30 12" aria-hidden="true"><path d="M0 6H30" stroke-width="3" ${look(own.slot)}/></svg><span></span><b></b>`;
      item.children[1].textContent = own.name;
      own.label = item.lastChild;
      return item;
    }));
    return figure;
  }

  move(time) {
    this.now = time;
    const at = this.x(time);
    for (const line of this.box.querySelectorAll('.now')) line.setAttribute('transform', `translate(${at})`);
    const texts = this.curves.map((own) => {
      const text = `${short(between(this.times, own.values, time))} ${own.unit === '1' ? '' : own.unit}`.trim();
      if (own.label) own.label.textContent = text;
      return `${own.name}: ${text}`;
    });
    const shown = `${short(time / this.unit.size)} ${this.unit.name}`;
    this.moved(shown);
    const about = { valuemin: this.first, valuemax: this.last, valuenow: time, valuetext: [shown, ...texts].join(', ') };
    for (const [name, value] of Object.entries(about)) this.box.setAttribute(`aria-${name}`, value);
  }

  point(event) {
    const svg = event.target.closest('.chart > svg');
    if (!svg) return;
    const share = (event.clientX - svg.getBoundingClientRect().left - LEFT) / (this.width - LEFT - RIGHT);
    this.move(this.first + Math.min(Math.max(share, 0), 1) * (this.last - this.first));
  }

  key(event) {
    const part = (this.last - this.first) / (event.shiftKey ? 10 : 100);
    const to = { ArrowRight: this.now + part, ArrowUp: this.now + part, ArrowLeft: this.now - part, ArrowDown: this.now - part, Home: this.first, End: this.last }[event.key];
    if (to === undefined || !this.times.length) return;
    event.preventDefault();
    this.move(Math.min(Math.max(to, this.first), this.last));
  }
}
