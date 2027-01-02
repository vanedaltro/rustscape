// The stage behind the tour. Everything that moves here follows data.json, which rustscape computed.
import * as T from './three.js';
import { number, word } from '../words.js';

const { MathUtils: { clamp, lerp, smoothstep }, Vector3: V } = T;
const BLUE = 0x4a78ff, WARM = 0xee8238, COPPER = 0xd9793b, STEEL = 0xb9c4de, DARK = 0x16265e, NIGHT = 0x0b1a4a, WHITE = 0xffffff;
const calm = matchMedia('(prefers-reduced-motion:reduce)').matches;
const byId = (id) => document.getElementById(id);

// Small helpers for shapes.
const solid = (color, more) => new T.MeshStandardMaterial({ color, roughness: 0.42, metalness: 0.25, ...more });
const metal = (color, more) => solid(color, { metalness: 0.9, roughness: 0.32, ...more });
const glow = (color, strength = 1) => new T.MeshStandardMaterial({ color, emissive: color, emissiveIntensity: strength * 0.7, roughness: 0.5 });
function mesh(shape, material, at = [0, 0, 0], turn = [0, 0, 0]) {
  const own = new T.Mesh(shape, material);
  own.position.set(...at);
  own.rotation.set(...turn);
  own.castShadow = own.receiveShadow = true;
  return own;
}
const box = (x, y, z, r = 0.06) => new T.RoundedBoxGeometry(x, y, z, 3, Math.min(r, x / 2.01, y / 2.01, z / 2.01));
const tube = (r, length, parts = 32) => new T.CylinderGeometry(r, r, length, parts);
const group = (...all) => { const own = new T.Group(); if (all.length) own.add(...all); return own; };
const curve = (...points) => new T.CatmullRomCurve3(points.map((own) => new V(...own)), false, 'catmullrom', 0.08);
const wire = (way, r, material) => mesh(new T.TubeGeometry(way, 90, r, 10), material);

function label(text, size = 0.5, color = '#ffffff') {
  const canvas = document.createElement('canvas'), pen = canvas.getContext('2d'), font = '600 56px Archivo, system-ui, sans-serif';
  pen.font = font;
  canvas.width = Math.ceil(pen.measureText(text).width) + 24;
  canvas.height = 76;
  pen.font = font;
  pen.fillStyle = color;
  pen.textBaseline = 'middle';
  pen.fillText(text, 12, 40);
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  const own = new T.Sprite(new T.SpriteMaterial({ map, transparent: true, depthWrite: false, fog: false }));
  own.scale.set(size * canvas.width / canvas.height, size, 1);
  own.userData.size = own.scale.clone();
  return own;
}

let spot;
function dots(count, color, size) {
  if (!spot) {
    const canvas = document.createElement('canvas'), pen = canvas.getContext('2d');
    canvas.width = canvas.height = 64;
    const light = pen.createRadialGradient(32, 32, 0, 32, 32, 32);
    light.addColorStop(0, '#fff');
    light.addColorStop(0.3, '#ffffffc0');
    light.addColorStop(1, '#fff0');
    pen.fillStyle = light;
    pen.fillRect(0, 0, 64, 64);
    spot = new T.CanvasTexture(canvas);
  }
  const shape = new T.BufferGeometry();
  shape.setAttribute('position', new T.BufferAttribute(new Float32Array(count * 3), 3));
  const own = new T.Points(shape, new T.PointsMaterial({ color, size, map: spot, transparent: true, depthWrite: false, blending: T.AdditiveBlending }));
  own.frustumCulled = false;
  return own;
}

/** Lights that run along a way. */
function flow(way, count, color, size = 0.3) {
  const own = dots(count, color, size), at = own.geometry.attributes.position, point = new V();
  own.go = (shift) => {
    for (let k = 0; k < count; k++) {
      way.getPoint(((k / count + shift) % 1 + 1) % 1, point);
      at.setXYZ(k, point.x, point.y, point.z);
    }
    at.needsUpdate = true;
  };
  own.go(0);
  return own;
}

/** A value between two records. */
function at(data, name, time) {
  const t = data.t, row = data[name];
  let low = 0, high = t.length - 1;
  if (time >= t[high]) return row[high];
  while (high - low > 1) {
    const middle = (low + high) >> 1;
    if (t[middle] <= time) low = middle; else high = middle;
  }
  return lerp(row[low], row[high], clamp((time - t[low]) / (t[high] - t[low] || 1), 0, 1));
}
const ease = (value) => smoothstep(value, 0, 1);
/** How far something is that begins at one moment and takes some time. */
const since = (value, begin, length) => ease((value - begin) / length);
const said = {};
function say(id, text) {
  if (said[id] !== text) byId(id).textContent = said[id] = text;
}
/** Angles of something that turns with a recorded speed, at each record. */
function angles(data, name, scale = 1) {
  const own = [0];
  for (let k = 1; k < data.t.length; k++) own.push(own[k - 1] + (data[name][k] + data[name][k - 1]) / 2 * (data.t[k] - data.t[k - 1]) * scale);
  return own;
}
function seeded(seed) {
  return () => (seed = (seed * 16807) % 2147483647) / 2147483647;
}

// ---------------------------------------------------------------- the motor

function blades(count, r, material) {
  const own = new T.Group(), shape = new T.Shape();
  shape.moveTo(-0.1, 0.1);
  shape.bezierCurveTo(-0.4, r * 0.5, -0.5, r * 0.9, -0.05, r);
  shape.bezierCurveTo(0.35, r * 0.95, 0.3, r * 0.4, 0.1, 0.1);
  const blade = new T.ExtrudeGeometry(shape, { depth: 0.05, bevelEnabled: true, bevelSize: 0.015, bevelThickness: 0.015, bevelSegments: 2 });
  for (let k = 0; k < count; k++) {
    const arm = new T.Group(), one = mesh(blade, material);
    one.rotation.y = 0.55;
    arm.rotation.z = k * 2 * Math.PI / count;
    arm.add(one);
    own.add(arm);
  }
  own.add(mesh(tube(0.3, 0.42), metal(STEEL), [0, 0, 0], [Math.PI / 2, 0, 0]));
  return own;
}

/** A direct-current motor along z, which can be pulled apart. */
function motor() {
  const own = new T.Group(), flat = [Math.PI / 2, 0, 0];
  const shell = new T.LatheGeometry([[1.72, -1.5], [1.85, -1.5], [1.85, 1.5], [1.72, 1.5], [1.72, -1.5]].map((p) => new T.Vector2(...p)), 72, 0.75, Math.PI * 1.5);
  const case_ = mesh(shell, metal(0x8fa3d8, { side: T.DoubleSide, roughness: 0.28 }), [0, 0, 0], flat);
  const magnets = new T.Group();
  for (const [turn, color] of [[0, 0xd6483a], [Math.PI, 0xe9edf8]]) {
    const arc = new T.Shape();
    arc.absarc(0, 0, 1.68, -0.95, 0.95, false);
    arc.absarc(0, 0, 1.38, 0.95, -0.95, true);
    magnets.add(mesh(new T.ExtrudeGeometry(arc, { depth: 2.3, bevelEnabled: false, curveSegments: 24 }), solid(color), [0, 0, -1.15], [0, 0, turn]));
  }
  const turning = new T.Group(), iron = new T.Shape(), teeth = 8;
  for (let k = 0; k < teeth; k++) {
    const middle = k * 2 * Math.PI / teeth, wide = Math.PI / teeth;
    iron.absarc(0, 0, 1.28, middle - wide * 0.82, middle + wide * 0.82, false);
    iron.absarc(0, 0, 1.14, middle + wide * 0.82, middle + wide * 0.35, true);
    iron.absarc(0, 0, 0.62, middle + wide * 0.35, middle + wide * 1.65, false);
    iron.absarc(0, 0, 1.14, middle + wide * 1.65, middle + wide * 1.18, true);
  }
  turning.add(mesh(new T.ExtrudeGeometry(iron, { depth: 2, bevelEnabled: false, curveSegments: 10 }), metal(0x6d7ca8, { roughness: 0.45 }), [0, 0, -1]));
  const coil = new T.Shape(), hole = new T.Path();
  coil.moveTo(-0.3, -1.22); coil.lineTo(0.3, -1.22); coil.lineTo(0.3, 1.22); coil.lineTo(-0.3, 1.22);
  hole.moveTo(-0.17, -1.03); hole.lineTo(-0.17, 1.03); hole.lineTo(0.17, 1.03); hole.lineTo(0.17, -1.03);
  coil.holes.push(hole);
  const copper = metal(COPPER, { roughness: 0.25 }), turns = new T.ExtrudeGeometry(coil, { depth: 0.34, bevelEnabled: true, bevelSize: 0.05, bevelThickness: 0.05, bevelSegments: 4 });
  for (let k = 0; k < teeth; k++) {
    const arm = new T.Group();
    arm.rotation.z = k * 2 * Math.PI / teeth;
    arm.add(mesh(turns, copper, [0.68, 0, 0], [0, Math.PI / 2, Math.PI / 2]));
    turning.add(arm);
  }
  turning.add(mesh(tube(0.16, 5.6), metal(0xdfe6f7), [0, 0, 0.3], flat));
  const comm = mesh(tube(0.42, 0.55, 16), metal(WARM), [0, 0, -1.65], flat);
  turning.add(comm);
  const front = group(mesh(new T.CylinderGeometry(1.85, 1.7, 0.28, 72), metal(0x8fa3d8), [0, 0, 1.66], flat), mesh(tube(0.45, 0.3), metal(STEEL), [0, 0, 1.85], flat));
  const back = group(mesh(new T.CylinderGeometry(1.7, 1.85, 0.28, 72), metal(0x8fa3d8), [0, 0, -2.2], flat), mesh(box(0.3, 0.5, 0.3), solid(0x2a2f45), [0, 0.68, -1.65]), mesh(box(0.3, 0.5, 0.3), solid(0x2a2f45), [0, -0.68, -1.65]));
  const fan = blades(5, 2.1, solid(WHITE, { metalness: 0.1, side: T.DoubleSide }));
  own.add(case_, magnets, turning, front, back, fan);
  own.spin = (angle) => { turning.rotation.z = fan.rotation.z = angle; };
  own.apart = (far) => {
    case_.position.z = -far * 3.1;
    magnets.position.z = -far * 1.1;
    turning.position.z = far * 1.9;
    comm.position.z = -1.65;
    front.position.z = far * 3.5;
    back.position.z = -far * 4.1;
    fan.position.z = 2.9 + far * 3.4;
  };
  own.apart(0);
  return own;
}

// ---------------------------------------------------------------- scenes
// Each has a group, a camera, and a function that shows a time of the clock and a place in its chapter.

function titleScene(data) {
  const own = motor(), turn = angles(data.motor, 'w', 1 / 12);
  own.rotation.y = -0.85;
  const whole = group(own);
  return {
    group: whole, eye: [0, 2.6, 17], room: 4.3, look: [-0.9, 0, 0], floor: false,
    show(time, part) {
      const far = ease(part * 1.25);
      own.apart(far * 0.95);
      own.scale.setScalar(1 - far * 0.38);
      own.rotation.y = -0.85 - far * 0.3 + Math.sin(time * 0.25) * 0.08;
      own.rotation.x = 0.16;
      const t = Math.min(time / 12, 0.5);
      own.spin(at({ t: data.motor.t, a: turn }, 'a', t) * 1 + Math.max(time / 12 - 0.5, 0) * 235.3 / 12);
    },
    still: 2,
  };
}

function benchScene(data) {
  const own = new T.Group(), parts = [], dark = solid(DARK, { roughness: 0.6 });
  const add = (name, where, height, ...shapes) => {
    const part = group(...shapes), plate = mesh(box(2.3, 0.14, 2, 0.07), dark, [0, 0.07, 0]), word = label(name, 0.46);
    word.position.set(0, height, 0);
    part.add(plate, word);
    part.position.set(...where);
    parts.push(part);
    own.add(part);
    return part;
  };
  const upright = [0, 0, Math.PI / 2], copper = metal(COPPER), steel = metal(STEEL);
  add(word('Battery'), [-5, 0, 1.9], 2.5, mesh(box(1.5, 1.15, 1, 0.12), solid(0x2f55cc), [0, 0.78, 0]), mesh(box(1.52, 0.28, 1.02, 0.1), solid(WARM), [0, 1.2, 0]),
    mesh(tube(0.11, 0.2), steel, [-0.42, 1.43, 0]), mesh(tube(0.11, 0.2), steel, [0.42, 1.43, 0]));
  const bands = [0xa63a2e, 0x2a2f45, 0xe9b44c, 0xe9edf8].map((color, k) => mesh(tube(0.365, 0.12), solid(color), [-0.38 + k * 0.25, 0.62, 0], upright));
  add(word('Winding'), [-4.2, 0, -2.3], 1.75, mesh(new T.CapsuleGeometry(0.35, 0.95, 8, 32), solid(0xdcc9a3), [0, 0.62, 0], upright), mesh(tube(0.05, 2.2), steel, [0, 0.62, 0], upright), ...bands);
  const turns = [];
  for (let k = 0; k <= 160; k++) turns.push(new V(-0.75 + k / 160 * 1.5, 0.72 + Math.cos(k / 160 * 18 * Math.PI) * 0.44, Math.sin(k / 160 * 18 * Math.PI) * 0.44));
  add(word('Coil'), [-0.9, 0, -2.3], 1.85, mesh(new T.TubeGeometry(new T.CatmullRomCurve3(turns), 420, 0.065, 8), copper), mesh(tube(0.25, 1.7), solid(0x3b4468), [0, 0.72, 0], upright));
  const small = motor();
  small.scale.setScalar(0.42);
  small.rotation.y = Math.PI / 2;
  small.position.set(-0.1, 0.95, 0);
  small.children.at(-1).visible = false;
  add(word('Machine'), [1.7, 0, 0.5], 2.45, small, mesh(box(1, 0.35, 0.9), solid(0x3b4468), [-0.1, 0.25, 0]));
  const disc = group(mesh(tube(0.95, 0.42, 64), metal(0x9aa8cf), [0, 0, 0], upright), mesh(new T.TorusGeometry(0.72, 0.05, 12, 48), copper, [0.22, 0, 0], [0, Math.PI / 2, 0]));
  for (let k = 0; k < 6; k++) disc.add(mesh(tube(0.13, 0.46), dark, [0, Math.cos(k * Math.PI / 3) * 0.55, Math.sin(k * Math.PI / 3) * 0.55], upright));
  disc.position.y = 0.95;
  add(word('Rotor'), [4.4, 0, 0.5], 2.45, disc, mesh(box(0.5, 0.5, 0.25), dark, [0, 0.3, -0.85]));
  const fan = blades(5, 1, solid(WHITE, { side: T.DoubleSide })), holder = group(fan);
  holder.rotation.y = Math.PI / 2;
  holder.position.y = 0.95;
  fan.scale.setScalar(0.9);
  add(word('Fan'), [7, 0, 0.5], 2.45, holder);
  const line = glow(BLUE, 0.35), shaft = mesh(tube(0.11, 6.4), glow(COPPER, 0.25), [4.5, 0.95, 0.5], upright);
  const ways = [
    curve([-5.42, 1.5, 1.9], [-5.5, 1.95, 1.4], [-6.1, 1.2, -1], [-5.9, 0.62, -2.3], [-5.3, 0.62, -2.3]),
    curve([-3.1, 0.62, -2.3], [-2.4, 0.62, -2.3], [-1.65, 0.72, -2.3]),
    curve([-0.15, 0.72, -2.3], [0.9, 0.72, -2.3], [1.4, 1.3, -1.6], [1.5, 1.6, -0.3]),
    curve([1.3, 0.6, 1.3], [0.9, 0.3, 2.2], [-1.8, 0.2, 2.6], [-4, 0.9, 2.5], [-4.58, 1.5, 1.9]),
  ];
  const wires = ways.map((way) => wire(way, 0.05, line)), lights = ways.map((way) => flow(way, 9, 0xdfe8ff, 0.75));
  own.add(shaft, ...wires, ...lights);
  const turn = angles(data.motor, 'w', 1 / 12), charge = angles(data.motor, 'i', 1);
  const records = { t: data.motor.t, a: turn, q: charge };
  return {
    group: own, eye: [-1.5, 9, 24], room: 8, look: [0.5, 0.5, 0], floor: true,
    show(time, part, joined = 0) {
      parts.forEach((one, k) => {
        const come = calm || joined > 0 ? 1 : since(part, k * 0.1, 0.22);
        one.visible = come > 0.001;
        one.position.y = (1 - come) * 5;
        one.scale.setScalar(0.3 + 0.7 * come);
      });
      const reach = calm && joined > 0 ? 1 : ease(joined * 1.6);
      wires.forEach((one, k) => { one.geometry.setDrawRange(0, Math.floor(one.geometry.index.count * clamp(reach * 4 - k, 0, 1))); });
      shaft.scale.set(1, Math.max(reach, 0.001), 1);
      shaft.position.x = 1.7 + 2.8 * reach;
      shaft.visible = reach > 0.01;
      const t = Math.min((time % 14) / 20, 0.5), angle = at(records, 'a', t) * 0.9, run = reach > 0.98;
      lights.forEach((one) => { one.visible = run; one.go(at(records, 'q', t) * 0.55); });
      if (run) {
        small.spin(angle);
        disc.rotation.x = fan.rotation.z = angle;
      }
    },
    still: 3,
  };
}

// The unknowns of docs/examples/motor.scape and those in each of its equations, as the compiler gets them.
const UNKNOWNS = 21, FROM_PARTS = 15, STATES = [6, 11];
const ROWS = [[0, 15, 16], [0], [2, 15, 17], [2, 3], [4, 17, 18], [4, 6], [4, 5, 6], [7, 16, 18], [9, 19, 20], [7, 9], [8, 10], [11, 19], [11, 12], [13, 19, 20], [13, 14], [1, 3], [3, 5], [5, 8], [10, 12, 14], [16], [20]];
const MECHANICAL = new Set([9, 10, 11, 12, 13, 14, 19, 20]);

function matrixScene() {
  const own = new T.Group(), cells = ROWS.flatMap((row, r) => row.map((c) => [r, c])), size = 0.52, half = (UNKNOWNS - 1) / 2;
  const floor = new T.InstancedMesh(box(0.46, 0.05, 0.46, 0.02), solid(0x182c78, { roughness: 0.75 }), UNKNOWNS ** 2);
  const blocks = new T.InstancedMesh(box(0.42, 1, 0.42, 0.05), new T.MeshStandardMaterial({ roughness: 0.3, metalness: 0.2, emissive: 0x101c44 }), cells.length);
  const form = new T.Object3D(), place = (k) => (k - half) * size;
  for (let k = 0; k < UNKNOWNS ** 2; k++) {
    form.position.set(place(k % UNKNOWNS), 0, place(Math.floor(k / UNKNOWNS)));
    form.updateMatrix();
    floor.setMatrixAt(k, form.matrix);
  }
  const color = new T.Color();
  cells.forEach(([r], k) => blocks.setColorAt(k, color.set(r < FROM_PARTS ? BLUE : WARM)));
  blocks.castShadow = floor.receiveShadow = true;
  blocks.frustumCulled = floor.frustumCulled = false;
  const pillars = [[-1.9, BLUE, word('Current in the coil')], [1.9, WARM, word('Speed of the rotor')]].map(([x, tint, name]) => {
    const one = mesh(box(1.5, 1, 1.5, 0.14), glow(tint, 0.35), [x, 0, 0]), word = label(name, 0.5);
    word.position.set(x * 1.2, 4.6, 0);
    own.add(one, word);
    return { one, word, x };
  });
  const words = [label(word('21 unknowns'), 0.55, '#c3cff8'), label(word('21 equations'), 0.55, '#c3cff8')];
  words[0].position.set(0, 0.4, -6.4);
  words[1].position.set(-7, 0.4, 0.4);
  own.add(floor, blocks, ...words);
  // In which order unknowns leave. A cell goes with its own.
  const order = [0, 16, 20, 15, 1, 19, 13, 9, 7, 18, 2, 17, 4, 3, 5, 8, 10, 12, 14];
  return {
    group: own, eye: [7, 13, 16.5], room: 6.2, look: [-0.3, -0.3, 0], floor: true,
    show(time, part, reduced = 0) {
      const gone = calm && reduced > 0 ? 1 : clamp(reduced * 1.35, 0, 1);
      cells.forEach(([r, c], k) => {
        const rise = calm || reduced > 0 ? 1 : since(part * 1.3, (r + c) / 42 * 0.6, 0.3);
        const turn = order.indexOf(c), leave = since(gone, (turn < 0 ? 19 : turn) / 20 * 0.7, 0.22), to = pillars[MECHANICAL.has(c) ? 1 : 0].x;
        const height = Math.max((0.9 + 0.12 * Math.sin(time * 1.4 + r * 0.7 + c * 0.9)) * rise * (1 - leave), 0.001);
        form.position.set(lerp(place(c), to, leave), height / 2 + Math.sin(leave * Math.PI) * 2.6, lerp(place(r), 0, leave));
        form.scale.set(1 - leave * 0.6, height, 1 - leave * 0.6);
        form.updateMatrix();
        blocks.setMatrixAt(k, form.matrix);
      });
      blocks.instanceMatrix.needsUpdate = true;
      const up = since(gone, 0.3, 0.7);
      for (const { one, word } of pillars) {
        one.visible = up > 0.01;
        one.scale.y = Math.max(up * 3.9, 0.01);
        one.position.y = one.scale.y / 2;
        word.material.opacity = since(gone, 0.8, 0.2);
      }
      for (const word of words) word.material.opacity = 1 - since(gone, 0, 0.2);
      own.rotation.y = Math.sin(time * 0.15) * 0.12 + reduced * -0.35;
    },
    still: 1,
  };
}

function stepScene(data) {
  const own = new T.Group(), { t, w, i } = data.motor, long = 14, x = (time) => (time / 0.5 - 0.5) * long, tall = (value, most) => value / most * 4.6;
  const count = t.length - 1, posts = new T.InstancedMesh(new T.BoxGeometry(0.03, 1, 0.8), new T.MeshStandardMaterial({ color: 0x6f95ff, emissive: 0x2f55cc, emissiveIntensity: 0.5, transparent: true, opacity: 0.4, depthWrite: false }), count);
  const form = new T.Object3D();
  posts.frustumCulled = false;
  const ribbon = (values, most, z, color) => {
    const points = t.map((time, k) => new V(x(time), tall(values[k], most) + 0.02, z)).filter((own_, k, all) => !k || own_.distanceTo(all[k - 1]) > 0.02 || k === all.length - 1);
    return wire(new T.CatmullRomCurve3(points, false, 'centripetal'), 0.075, glow(color, 0.6));
  };
  const shapes = [ribbon(w, 260, 0.5, WARM), ribbon(i, 26, -0.5, BLUE)];
  for (const one of shapes) { one.geometry = one.geometry.clone(); one.castShadow = false; }
  const heads = [mesh(new T.SphereGeometry(0.2, 24, 16), glow(WARM, 1.2)), mesh(new T.SphereGeometry(0.2, 24, 16), glow(BLUE, 1.2))];
  own.add(mesh(box(long + 1, 0.12, 2.6), solid(DARK), [0, -0.08, 0]), posts, ...shapes, ...heads);
  for (const ms of [0, 100, 200, 300, 400, 500]) {
    const word = label(ms ? `${ms} ms` : '0', 0.45, '#c3cff8');
    word.position.set(x(ms / 1000), -0.5, 1.5);
    own.add(word);
  }
  // The places of the corners of a ribbon follow the points evenly, not the time, so they are looked up.
  const ends = shapes.map((one) => {
    const place = one.geometry.attributes.position, rings = place.count / 11;
    return Array.from({ length: rings }, (_, k) => place.getX(k * 11));
  });
  return {
    group: own, eye: [-7.5, 6.5, 21], room: 7.4, look: [-0.9, 1.7, 0], floor: true,
    show(time, part) {
      const now = calm ? 0.5 : Math.min(0.5 * ((time % 11) / 8) ** 1.6, 0.5), edge = x(now);
      for (let k = 0; k < count; k++) {
        const seen = t[k + 1] <= now ? 1 : 0.0001, height = Math.max(tall(w[k + 1], 260), 0.25);
        form.position.set(x(t[k + 1]), height * seen / 2, 0);
        form.scale.set(1, height * seen, 1);
        form.updateMatrix();
        posts.setMatrixAt(k, form.matrix);
      }
      posts.instanceMatrix.needsUpdate = true;
      shapes.forEach((one, k) => {
        let ring = ends[k].findIndex((own_) => own_ > edge);
        if (ring < 0) ring = ends[k].length;
        one.geometry.setDrawRange(0, Math.max(ring - 1, 0) * 60);
      });
      heads[0].position.set(edge, tall(at(data.motor, 'w', now), 260), 0.5);
      heads[1].position.set(edge, tall(at(data.motor, 'i', now), 26), -0.5);
      own.rotation.y = 0.2 - part * 0.5;
    },
    still: 8,
  };
}

function languageScene() {
  const own = new T.Group(), names = ['Rust', 'Python', 'C++', 'C', 'Lua', word('Command line'), word('Browser'), word('C for boards')];
  const heart = group(mesh(box(2, 2, 2, 0.3), new T.MeshPhysicalMaterial({ color: BLUE, roughness: 0.15, metalness: 0.1, transparent: true, opacity: 0.35, clearcoat: 1 })),
    mesh(box(1.15, 1.15, 1.15, 0.2), glow(WARM, 0.9)));
  const ring = new T.Group(), all = names.map((name, k) => {
    const angle = k / names.length * 2 * Math.PI, one = new T.Group(), word = label(name, 0.5);
    const plate = mesh(box(Math.max(word.scale.x + 0.5, 1.5), 1, 0.24, 0.12), solid(k % 2 ? 0x2f55cc : 0x1f3c9e));
    word.position.z = 0.3;
    one.add(plate, word);
    const light = flow(new T.CatmullRomCurve3([new V(), new V()]), 6, k % 2 ? 0xbfd0ff : 0xffc9a0, 0.34);
    own.add(light);
    ring.add(one);
    return { one, angle, light };
  });
  own.add(heart, ring);
  const point = new V();
  return {
    group: own, eye: [-0.6, 5, 20.5], room: 6, look: [-0.7, 0, 0], floor: false,
    show(time) {
      heart.rotation.set(time * 0.22, time * 0.3, 0);
      all.forEach(({ one, angle, light }, k) => {
        const now = angle + time * 0.12, high = Math.sin(angle * 2 + 0.6) * 1.5;
        one.position.set(Math.cos(now) * 4.9, high, Math.sin(now) * 4.9);
        const place = light.geometry.attributes.position;
        for (let n = 0; n < 6; n++) {
          const far = ((n / 6 + time * 0.25 * (k % 2 ? 1 : -1)) % 1 + 1) % 1;
          point.copy(one.position).multiplyScalar(0.2 + far * 0.72);
          place.setXYZ(n, point.x, point.y, point.z);
        }
        place.needsUpdate = true;
      });
    },
    still: 2,
  };
}

function droneScene(data) {
  const own = new T.Group(), craft = new T.Group(), land = new T.Group(), { drone } = data, body = solid(0xe9edf8, { roughness: 0.3 });
  craft.add(mesh(box(1.7, 0.42, 1.1, 0.2), body), mesh(box(1.1, 0.26, 0.72, 0.12), solid(0x2f55cc), [0, 0.3, 0]), mesh(new T.SphereGeometry(0.24, 24, 18), solid(0x10152a, { roughness: 0.1 }), [0.85, -0.16, 0]));
  const charge = mesh(box(1, 0.06, 0.14, 0.03), glow(WARM, 1.1), [0, 0.45, 0]);
  craft.add(charge);
  const props = [], discs = [];
  for (const [x, z] of [[1, 1], [1, -1], [-1, 1], [-1, -1]]) {
    const way = curve([x * 0.5, 0, z * 0.35], [x * 1.1, 0.12, z * 0.95], [x * 1.75, 0.14, z * 1.6]);
    const prop = mesh(box(2.3, 0.035, 0.17, 0.015), solid(0x10152a), [x * 1.75, 0.58, z * 1.6]);
    const disc = new T.Mesh(new T.CircleGeometry(1.18, 48), new T.MeshBasicMaterial({ color: 0xdfe6ff, transparent: true, opacity: 0.13, side: T.DoubleSide, depthWrite: false }));
    disc.rotation.x = -Math.PI / 2;
    disc.position.copy(prop.position);
    craft.add(wire(way, 0.1, body), mesh(tube(0.22, 0.36), metal(0x6d7ca8), [x * 1.75, 0.34, z * 1.6]), mesh(tube(0.035, 0.9), body, [x * 1.1, -0.5, z * 0.75], [z * 0.25, 0, x * -0.2]), prop, disc);
    craft.add(mesh(new T.SphereGeometry(0.07), glow(x > 0 ? 0x8fffb0 : 0xff7a66, 2), [x * 1.75, 0.1, z * 1.6]));
    props.push([prop, x * z]);
    discs.push(disc);
  }
  const random = seeded(7), trees = new T.InstancedMesh(new T.ConeGeometry(0.5, 1.5, 7), solid(0x2c7a68, { roughness: 0.9 }), 240), homes = new T.InstancedMesh(new T.BoxGeometry(1, 1, 1), solid(0x8fa3d8, { roughness: 0.8 }), 70), form = new T.Object3D();
  const spread = (many, size) => {
    for (let k = 0; k < many.count; k++) {
      const far = 5 + random() * 34, angle = random() * 2 * Math.PI, tall = size[0] + random() * size[1];
      form.position.set(Math.cos(angle) * far, tall * size[2], Math.sin(angle) * far);
      form.rotation.y = random() * 3;
      form.scale.set(size[3], tall, size[3]);
      form.updateMatrix();
      many.setMatrixAt(k, form.matrix);
    }
    many.castShadow = many.receiveShadow = true;
    many.frustumCulled = false;
  };
  spread(trees, [0.5, 0.8, 0.75, 0.9]);
  spread(homes, [0.6, 2.4, 0.5, 1.1]);
  land.add(mesh(new T.CircleGeometry(42, 64), solid(0x1b3a86, { roughness: 1, metalness: 0 }), [0, 0, 0], [-Math.PI / 2, 0, 0]), mesh(tube(2.2, 0.08, 48), solid(0x2a3b78), [0, 0.04, 0]), mesh(new T.RingGeometry(1.5, 1.7, 48), glow(WARM, 0.8), [0, 0.1, 0], [-Math.PI / 2, 0, 0]), trees, homes);
  const air = dots(150, 0xbfd0ff, 0.16), seeds = Array.from({ length: 150 }, () => [random(), random() * 2 * Math.PI, Math.sqrt(random()), Math.floor(random() * 4)]);
  craft.add(air);
  own.add(craft, land);
  const long = 1200, pace = 34;
  return {
    group: own, eye: [6, 2.9, 10.4], room: 3.3, look: [-0.2, -0.3, 0], floor: false, sky: true,
    show(time, part) {
      const t = (time * pace) % long, h = at(drone, 'h', t), w = at(drone, 'w', t), soc = at(drone, 'soc', t);
      land.position.y = -1 - 0.17 * h;
      craft.position.y = Math.sin(time * 1.3) * 0.05 * Math.min(h, 1);
      craft.rotation.set(Math.sin(time * 0.7) * 0.03, time * 0.1, Math.cos(time * 0.9) * 0.03);
      for (const [prop, way] of props) prop.rotation.y = way * time * w * 0.031;
      for (const disc of discs) disc.material.opacity = 0.16 * Math.min(w / 400, 1.4);
      charge.scale.x = Math.max(soc, 0.02);
      charge.position.x = -(1 - soc) / 2;
      const place = air.geometry.attributes.position;
      seeds.forEach(([begin, angle, r, which], k) => {
        const fall = (begin + time * 0.55) % 1, [prop] = props[which], wide = 0.95 - 0.35 * fall;
        place.setXYZ(k, prop.position.x + Math.cos(angle) * r * wide, 0.5 - fall * 4.2, prop.position.z + Math.sin(angle) * r * wide);
      });
      place.needsUpdate = true;
      air.material.opacity = Math.min(w / 500, 1) * 0.8;
      own.rotation.y = -part * 0.4;
      say('drone-h', `${Math.round(h)} m`);
      say('drone-w', `${Math.round(w * 30 / Math.PI / 10) * 10} rpm`);
      say('drone-soc', `${Math.round(soc * 100)} %`);
    },
    still: 12,
  };
}

function carScene(data) {
  const own = new T.Group(), { car } = data, body = new T.Group(), shape = new T.Shape();
  shape.moveTo(-2.35, 0.42);
  shape.lineTo(-2.3, 1.0);
  shape.bezierCurveTo(-2.2, 1.18, -1.9, 1.2, -1.5, 1.24);
  shape.bezierCurveTo(-1.0, 1.75, -0.6, 1.86, 0.1, 1.86);
  shape.bezierCurveTo(0.75, 1.84, 1.05, 1.5, 1.35, 1.2);
  shape.bezierCurveTo(1.9, 1.12, 2.3, 1.02, 2.38, 0.8);
  shape.lineTo(2.38, 0.42);
  shape.lineTo(1.95, 0.42);
  shape.absarc(1.45, 0.42, 0.5, 0, Math.PI, false);
  shape.lineTo(-0.95, 0.42);
  shape.absarc(-1.45, 0.42, 0.5, 0, Math.PI, false);
  const paint = new T.MeshPhysicalMaterial({ color: 0xe9edf8, metalness: 0.3, roughness: 0.25, clearcoat: 1, transparent: true, opacity: 0.52, side: T.DoubleSide, depthWrite: false });
  body.add(mesh(new T.ExtrudeGeometry(shape, { depth: 1.7, bevelEnabled: true, bevelSize: 0.08, bevelThickness: 0.12, bevelSegments: 5, curveSegments: 24 }), paint, [0, 0, -0.85]));
  const glass = new T.Shape();
  glass.moveTo(-1.25, 1.24); glass.bezierCurveTo(-0.85, 1.65, -0.5, 1.74, 0.1, 1.74); glass.bezierCurveTo(0.6, 1.72, 0.85, 1.5, 1.12, 1.22);
  for (const z of [-0.99, 0.99]) body.add(mesh(new T.ExtrudeGeometry(glass, { depth: 0.01, bevelEnabled: false }), solid(0x10152a, { roughness: 0.1, transparent: true, opacity: 0.75 }), [0, 0, z]));
  const pack = glow(0x2f60ff, 0.7), cells = new T.Group();
  for (let a = 0; a < 8; a++) for (let b = 0; b < 3; b++) cells.add(mesh(box(0.24, 0.2, 0.42, 0.04), pack, [-0.95 + a * 0.28, 0.44, -0.5 + b * 0.5]));
  const drive = mesh(tube(0.26, 0.75), metal(COPPER), [1.45, 0.5, 0], [Math.PI / 2, 0, 0]);
  body.add(cells, drive);
  body.add(mesh(box(0.06, 0.12, 0.4), glow(0xfff2d0, 2.4), [2.42, 0.82, 0.6]), mesh(box(0.06, 0.12, 0.4), glow(0xfff2d0, 2.4), [2.42, 0.82, -0.6]));
  const stop = glow(0xff4a3a, 1);
  body.add(mesh(box(0.06, 0.1, 1.5), stop, [-2.4, 0.95, 0]));
  const wheels = [];
  for (const x of [-1.45, 1.45]) for (const z of [-0.86, 0.86]) {
    const wheel = group(mesh(new T.TorusGeometry(0.33, 0.12, 16, 40), solid(0x10152a, { roughness: 0.8 })), mesh(tube(0.27, 0.16), metal(STEEL), [0, 0, 0], [Math.PI / 2, 0, 0]));
    for (let k = 0; k < 5; k++) wheel.add(mesh(box(0.06, 0.24, 0.19), solid(DARK), [Math.sin(k * 1.2566) * 0.14, Math.cos(k * 1.2566) * 0.14, 0], [0, 0, -k * 1.2566]));
    wheel.position.set(x, 0.42, z);
    wheels.push(wheel);
    body.add(wheel);
  }
  const power = flow(curve([-0.9, 0.62, 0], [0.2, 0.68, 0], [1.45, 0.62, 0]), 12, WHITE, 0.3);
  body.add(power);
  const random = seeded(21), span = 90, town = new T.InstancedMesh(new T.BoxGeometry(1, 1, 1), solid(0x2a46a6, { roughness: 0.8 }), 64), marks = new T.InstancedMesh(new T.BoxGeometry(1.1, 0.02, 0.1), glow(WHITE, 0.4), 30), form = new T.Object3D();
  const houses = Array.from({ length: town.count }, (_, k) => ({ x: random() * span, z: k % 4 ? -6.5 - random() * 9 : 8 + random() * 3, s: [1.3 + random() * 1.8, k % 4 ? 1 + random() * 3.2 : 0.5, 1.3 + random() * 1.8] }));
  town.castShadow = true;
  town.frustumCulled = marks.frustumCulled = false;
  own.add(body, mesh(box(span, 0.1, 5.4), solid(0x1a2450, { roughness: 0.95 }), [0, -0.05, 0]), town, marks);
  let sum = 0, last = 0;
  return {
    group: own, eye: [3.6, 3.3, 9.6], room: 2.9, look: [0.1, 0.8, 0], floor: false, sky: true,
    show(time, part) {
      const t = (time * 3) % 120, v = at(car, 'v', t), x = at(car, 'x', t), p = at(car, 'p', t);
      const wrap = (own_, far) => ((own_ - far) % span + span) % span - span / 2;
      houses.forEach((one, k) => {
        form.position.set(wrap(one.x, x * 0.6), one.s[1] / 2, one.z);
        form.scale.set(...one.s);
        form.updateMatrix();
        town.setMatrixAt(k, form.matrix);
      });
      form.scale.set(1, 1, 1);
      for (let k = 0; k < marks.count; k++) {
        form.position.set(wrap(k * 3, x * 0.6), 0.02, 1.9);
        form.updateMatrix();
        marks.setMatrixAt(k, form.matrix);
      }
      town.instanceMatrix.needsUpdate = marks.instanceMatrix.needsUpdate = true;
      for (const wheel of wheels) wheel.rotation.z = -x * 1.1;
      // The lights go back to the battery while the car brakes.
      sum += clamp(p / 9000, -1.6, 1.6) * clamp(time - last, 0, 0.1);
      last = time;
      power.go(sum);
      power.material.color.set(p < 0 ? 0x9dffc0 : 0xffd0a8);
      stop.emissiveIntensity = p < -1500 ? 3 : 0.35;
      own.rotation.y = -0.28 + part * 0.5;
      say('car-v', `${Math.round(v * 3.6)} km/h`);
      say('car-way', p < -50 ? word('Back to the battery') : word('From the battery'));
      say('car-p', `${number(Math.abs(p) / 1000, 1)} kW`);
      say('car-x', `${number(x / 1000, 2)} km`);
    },
    still: 10,
  };
}

function robotScene(data) {
  const own = new T.Group(), { robot } = data, metre = 4.4, cart = new T.Group(), board = solid(0x1f6d55), gold = metal(0xe9b44c);
  cart.add(mesh(box(1.15, 0.12, 0.8, 0.05), solid(0xe9edf8), [-0.5, 0.42, 0]), mesh(box(0.75, 0.05, 0.6, 0.02), board, [-0.5, 0.62, 0]), mesh(box(0.2, 0.06, 0.2, 0.02), solid(0x10152a), [-0.42, 0.68, 0.05]), mesh(box(0.55, 0.2, 0.36), solid(0x2f55cc), [-0.68, 0.3, 0]), mesh(new T.SphereGeometry(0.11), metal(STEEL), [-0.95, 0.11, 0]));
  for (let k = 0; k < 8; k++) cart.add(mesh(new T.BoxGeometry(0.03, 0.06, 0.03), gold, [-0.82 + k * 0.08, 0.68, 0.24]));
  for (const z of [-0.4, 0.4]) cart.add(mesh(box(0.34, 0.2, 0.2), solid(WARM), [-0.2, 0.28, z * 0.68]));
  const wheels = [-0.5, 0.5].map((z) => {
    const wheel = group(mesh(new T.TorusGeometry(0.23, 0.06, 12, 32), solid(0x10152a, { roughness: 0.9 })), mesh(tube(0.2, 0.08), solid(0xe9b44c), [0, 0, 0], [Math.PI / 2, 0, 0]), ...[0, 1, 2].map((k) => mesh(new T.BoxGeometry(0.34, 0.05, 0.1), solid(DARK), [0, 0, 0], [0, 0, k * Math.PI / 3])));
    wheel.position.set(-0.2, 0.28, z);
    cart.add(wheel);
    return wheel;
  });
  const face = group(mesh(box(0.06, 0.26, 0.56), board), mesh(tube(0.1, 0.12), metal(STEEL), [0.07, 0, 0.14], [0, 0, Math.PI / 2]), mesh(tube(0.1, 0.12), metal(STEEL), [0.07, 0, -0.14], [0, 0, Math.PI / 2]));
  face.position.set(-0.02, 0.66, 0);
  const lift = group(mesh(box(0.1, 0.62, 0.1), solid(WARM), [0, 0.31, 0]), mesh(box(0.28, 0.1, 0.22), solid(0xe9edf8), [0.08, 0.64, 0]));
  lift.position.set(-0.75, 0.66, 0);
  cart.add(face, lift, mesh(box(0.2, 0.18, 0.2), solid(0x10152a), [-0.75, 0.68, 0]));
  const start = -3.6, end = start + 1.5 * metre, wall = new T.Group();
  for (let row = 0; row < 7; row++) for (let k = 0; k < 7; k++) wall.add(mesh(box(0.34, 0.3, 0.66, 0.03), solid((row * 3 + k * 5) % 4 ? 0xc46a42 : 0xa85636, { roughness: 0.9 }), [end + 0.19, 0.16 + row * 0.325, -2.1 + k * 0.7 + (row % 2) * 0.35]));
  const rings = Array.from({ length: 5 }, () => {
    const one = new T.Mesh(new T.TorusGeometry(0.5, 0.018, 8, 48), new T.MeshBasicMaterial({ color: 0xbfd0ff, transparent: true, depthWrite: false, blending: T.AdditiveBlending }));
    one.rotation.y = Math.PI / 2;
    own.add(one);
    return one;
  });
  const beam = mesh(new T.BoxGeometry(1, 0.015, 0.03), glow(WARM, 1)), word = label('30 cm', 0.34);
  own.add(cart, wall, beam, word, mesh(box(13, 0.1, 6), solid(0x21398f, { roughness: 0.9 }), [0.2, -0.05, 0]));
  for (let k = 0; k <= 15; k++) own.add(mesh(new T.BoxGeometry(0.02, 0.012, k % 5 ? 0.25 : 0.55), glow(0xbfd0ff, 0.3), [start + k * 0.1 * metre, 0.01, 1.5]));
  return {
    group: own, eye: [-2.6, 4.4, 12.6], room: 4.4, look: [0.1, 0.7, 0], floor: false,
    show(time, part) {
      const t = Math.min(time % 7.5, 5), x = at(robot, 'x', t), gap = 1.5 - x, front = start + x * metre;
      cart.position.x = front;
      for (const wheel of wheels) wheel.rotation.z = -at(robot, 'wheel', t);
      lift.rotation.z = -at(robot, 'arm', t);
      rings.forEach((one, k) => {
        const far = (k / 5 + time * 0.9) % 1, room = end - front - 0.1, way = far * 2, there = way < 1 ? way : 2 - way;
        one.position.set(front + 0.12 + there * room, 0.66, 0);
        one.scale.setScalar(0.3 + far * 1.1);
        one.material.opacity = (1 - far) * 0.9;
      });
      const stands = t > 4.2;
      beam.visible = word.visible = stands;
      beam.scale.x = end - front;
      beam.position.set((end + front) / 2, 0.06, 0.8);
      word.position.set((end + front) / 2, 0.4, 0.9);
      own.rotation.y = 0.3 - part * 0.55;
      say('robot-gap', `${Math.round(gap * 100)} cm`);
      say('robot-heard', `${Math.round(at(robot, 'heard', t) * 100)} cm`);
      say('robot-arm', `${Math.round(at(robot, 'arm', t) * 180 / Math.PI)}°`);
    },
    still: 2.6,
  };
}

function armScene(data) {
  const own = new T.Group(), { arm } = data, metre = 5.2, frame = new T.Group(), skin = solid(0xe9edf8, { roughness: 0.3 }), joint = metal(0x6d7ca8);
  frame.scale.setScalar(metre);
  frame.rotation.x = -Math.PI / 2;
  frame.position.y = 2.9;
  // The place of a body is that of its joint, and the link begins there.
  const link = (length, r, color) => {
    const one = new T.Group();
    one.add(mesh(new T.CapsuleGeometry(r, length * 0.94, 8, 24), skin, [length / 2, 0, 0], [0, 0, Math.PI / 2]), mesh(tube(r * 1.42, r * 2.7), joint), mesh(tube(r * 1.1, r * 2.9), glow(color, 0.5)), mesh(tube(r * 1.06, length * 0.2), solid(color), [length / 2, 0, 0], [0, 0, Math.PI / 2]));
    frame.add(one);
    return one;
  };
  const upper = link(0.5, 0.05, 0x5f82f2), lower = link(0.4, 0.038, COPPER), grip = new T.Group();
  for (const z of [-1, 1]) grip.add(mesh(box(0.08, 0.018, 0.018, 0.006), joint, [0.475, z * 0.028, 0]));
  grip.add(mesh(box(0.03, 0.09, 0.06, 0.008), joint, [0.43, 0, 0]));
  lower.add(grip);
  own.add(frame, mesh(new T.CylinderGeometry(0.42, 0.75, 2.6, 40), solid(0x3b53b0), [0, 1.3, 0]), mesh(tube(1.1, 0.2, 48), joint, [0, 0.1, 0]), mesh(box(0.8, 0.8, 0.5, 0.12), solid(0x3b53b0), [0, 2.75, -0.45]));
  const poses = ['upper', 'lower'].map((name) => arm[name]), long = arm.t.at(-1), turn = new T.Quaternion(), next = new T.Quaternion(), place = new V(), ahead = new V();
  const put = (one, row, time) => {
    let k = Math.min(Math.floor(time / long * (arm.t.length - 1)), arm.t.length - 2);
    const far = clamp((time - arm.t[k]) / (arm.t[k + 1] - arm.t[k]), 0, 1);
    place.set(row[0][k], row[1][k], row[2][k]).lerp(ahead.set(row[0][k + 1], row[1][k + 1], row[2][k + 1]), far);
    turn.set(row[3][k], row[4][k], row[5][k], row[6][k]).slerp(next.set(row[3][k + 1], row[4][k + 1], row[5][k + 1], row[6][k + 1]), far);
    one.position.copy(place);
    one.quaternion.copy(turn);
  };
  const trail = dots(70, 0xffc9a0, 0.2), marks = trail.geometry.attributes.position, tip = new V(), dial = new T.Mesh(new T.RingGeometry(0.72, 0.9, 64, 1), new T.MeshBasicMaterial({ color: WARM, transparent: true, opacity: 0.9, side: T.DoubleSide }));
  dial.position.set(0, 2.9, 0.42);
  own.add(trail, dial);
  // One turn of the motion, so that the loop has no jump.
  const loop = 2 * Math.PI / 3, whole = dial.geometry.index.count;
  return {
    group: own, eye: [3.2, 5.2, 16.5], room: 3.5, look: [1.9, 3, 0], floor: true,
    show(time, part) {
      const t = time % loop;
      for (let k = 0; k < 70; k++) {
        put(lower, poses[1], ((t - k * 0.014) % loop + loop) % loop);
        tip.set(0.5, 0, 0).applyQuaternion(lower.quaternion).add(lower.position);
        marks.setXYZ(k, tip.x * metre, 2.9 + tip.z * metre, -tip.y * metre);
      }
      marks.needsUpdate = true;
      put(upper, poses[0], t);
      put(lower, poses[1], t);
      const effort = at(arm, 'effort', t), share = clamp(Math.abs(effort) / 40, 0, 1);
      dial.geometry.setDrawRange(0, Math.floor(whole * share / 6) * 6);
      dial.rotation.y = effort < 0 ? Math.PI : 0;
      dial.material.color.set(effort < 0 ? BLUE : WARM);
      own.rotation.y = 0.3 - part * 0.6;
      const q = 2 * Math.atan2(-upper.quaternion.y, upper.quaternion.w) * 180 / Math.PI;
      say('arm-effort', `${number(effort, 1)} N·m`.replace('-', '−'));
      say('arm-q', `${Math.round(q)}°`.replace('-', '−').replace('−0°', '0°'));
    },
    still: 0.5,
  };
}

function buoyScene(data) {
  const own = new T.Group(), { buoy } = data, metre = 0.16, inner = new T.Group(), fine = 84, wide = 260;
  inner.scale.setScalar(metre);
  inner.position.y = 2.2;
  const shape = new T.PlaneGeometry(wide, wide, fine, fine);
  shape.rotateX(-Math.PI / 2);
  const sea = new T.Mesh(shape, new T.MeshPhysicalMaterial({ color: 0x0f3bb0, roughness: 0.2, metalness: 0, transparent: true, opacity: 0.62, side: T.DoubleSide, envMapIntensity: 0.5, depthWrite: false }));
  const ball = group(mesh(new T.SphereGeometry(3, 48, 32), solid(WARM)), mesh(new T.TorusGeometry(3, 0.22, 12, 64), solid(0xe9edf8), [0, 0.3, 0], [Math.PI / 2, 0, 0]), mesh(tube(0.22, 4), metal(STEEL), [0, 4.5, 0]), mesh(new T.SphereGeometry(0.5), glow(0xfff2d0, 3), [0, 6.6, 0]));
  const random = seeded(5), bed = new T.PlaneGeometry(wide, wide, 40, 40);
  bed.rotateX(-Math.PI / 2);
  for (let k = 0; k < bed.attributes.position.count; k++) bed.attributes.position.setY(k, -random() * 1.6);
  bed.computeVertexNormals();
  const ground = mesh(bed, solid(0x14266a, { roughness: 1, metalness: 0, flatShading: true }), [0, -40, 0]);
  // Each line has its ends and ten of the points between them.
  const links = 11, chains = new T.InstancedMesh(new T.CylinderGeometry(0.34, 0.34, 1, 8), metal(0xe9b44c), 3 * links), form = new T.Object3D(), up = new V(0, 1, 0), a = new V(), b = new V(), way = new V();
  chains.frustumCulled = false;
  inner.add(sea, ball, ground, chains);
  for (const [[x, y, z]] of buoy.ends) inner.add(mesh(box(7, 2.4, 7, 0.5), solid(0x8fa3d8, { roughness: 0.9 }), [x, z + 0.6, -y]));
  own.add(inner);
  const waves = [];
  for (let k = 0; k + 4 < buoy.waves.length; k += 5) waves.push(buoy.waves.slice(k, k + 5));
  const height = (x, t) => waves.reduce((sum, [speed, tall, phase, number]) => sum + tall * Math.cos(speed * t - number * x + phase), 0) * (0.5 - 0.5 * Math.cos(Math.PI * clamp(t / buoy.soft_start, 0, 1)));
  const points = shape.attributes.position, long = buoy.t.at(-1), turn = new T.Quaternion(), fix = new T.Quaternion().setFromAxisAngle(new V(1, 0, 0), -Math.PI / 2), back = fix.clone().invert();
  const pose = { t: buoy.t, x: buoy.pose[0], y: buoy.pose[1], z: buoy.pose[2] };
  const world = (target, x, y, z) => target.set(x, z, -y);
  return {
    group: own, eye: [5, 5.4, 18], room: 3.4, look: [0, 0.3, 0], floor: false, sky: true,
    show(time, part) {
      // There and back, so that the sea does not jump.
      const run = (time * 1.6) % (2 * (long - 8)), t = 8 + (run < long - 8 ? run : 2 * (long - 8) - run);
      for (let k = 0; k < points.count; k++) points.setY(k, height(points.getX(k), t));
      points.needsUpdate = true;
      shape.computeVertexNormals();
      const row = Math.min(Math.round(t / long * (buoy.t.length - 1)), buoy.t.length - 1);
      world(ball.position, at(pose, 'x', t), at(pose, 'y', t), at(pose, 'z', t));
      turn.set(buoy.pose[3][row], buoy.pose[4][row], buoy.pose[5][row], buoy.pose[6][row]);
      ball.quaternion.copy(fix).multiply(turn).multiply(back);
      const late = clamp(t / long * (buoy.lines.length - 1), 0, buoy.lines.length - 1.001), k0 = Math.floor(late), far = late - k0, one = buoy.lines[k0], two = buoy.lines[k0 + 1];
      const mix = (n) => lerp(one[n], two[n], far);
      for (let line = 0; line < 3; line++) for (let k = 0; k < links; k++) {
        const end = (target, n) => {
          if (n < 0) return world(target, ...buoy.ends[line][0]);
          if (n > 9) return world(target, ...buoy.ends[line][1]).applyQuaternion(ball.quaternion).add(ball.position);
          const base = (line * 10 + n) * 3;
          return world(target, mix(base), mix(base + 1), mix(base + 2));
        };
        end(a, k - 1);
        end(b, k);
        way.subVectors(b, a);
        form.position.addVectors(a, b).multiplyScalar(0.5);
        form.scale.set(1, way.length(), 1);
        form.quaternion.setFromUnitVectors(up, way.normalize());
        form.updateMatrix();
        chains.setMatrixAt(line * links + k, form.matrix);
      }
      chains.instanceMatrix.needsUpdate = true;
      own.rotation.y = 0.35 - part * 0.7;
      const shown = (value) => `${number(Math.round(value * 10) / 10 || 0, 1)} m`.replace('-', '−');
      say('buoy-z', shown(at(pose, 'z', t)));
      say('buoy-x', shown(at(pose, 'x', t)));
    },
    still: 14,
  };
}

function houseScene(data) {
  const own = new T.Group(), { house } = data, walls = solid(0xf1ece4, { roughness: 0.85, metalness: 0 }), gable = new T.Shape();
  gable.moveTo(-2, 0); gable.lineTo(2, 0); gable.lineTo(2, 1.9); gable.lineTo(0, 3.3); gable.lineTo(-2, 1.9);
  const home = group(mesh(new T.ExtrudeGeometry(gable, { depth: 4.4, bevelEnabled: false }), walls, [-2.2, 0, 0], [0, Math.PI / 2, 0]));
  home.children[0].position.set(-2.2, 0, 0);
  const slope = Math.atan2(1.4, 2), roof = solid(0x5a3a35, { roughness: 0.8 }), cell = new T.MeshPhysicalMaterial({ color: 0x15257a, roughness: 0.12, metalness: 0.5, clearcoat: 1 });
  for (const side of [1, -1]) {
    const plate = mesh(box(4.9, 0.14, 2.75, 0.03), roof, [0, 2.62, side * 1.08], [side * slope, 0, 0]);
    home.add(plate);
    if (side > 0) for (let a = 0; a < 5; a++) for (let b = 0; b < 2; b++) plate.add(mesh(box(0.82, 0.07, 1.08, 0.02), cell, [-1.76 + a * 0.88, 0.11, -0.58 + b * 1.14]));
  }
  const light = glow(0xffd38a, 1);
  for (const x of [-1.45, 0.1, 1.45]) home.add(mesh(box(0.72, 0.8, 0.06, 0.02), x === 0.1 ? solid(0x6b4a3c) : light, [x, x === 0.1 ? 0.72 : 1.1, 2.02]));
  home.children.at(-2).scale.y = 1.7;
  const store = group(mesh(box(0.34, 1.3, 0.8, 0.08), solid(0xe9edf8), [0, 0.95, 0])), level = mesh(box(0.06, 1, 0.5, 0.03), glow(0x9dffc0, 1), [0.18, 0.95, 0]);
  store.add(level);
  store.position.set(2.4, 0, 0.7);
  const pole = group(mesh(tube(0.07, 3.6), solid(0x7a5a48), [0, 1.8, 0]), mesh(box(0.1, 0.1, 1.5), solid(0x7a5a48), [0, 3.3, 0]));
  pole.position.set(-6, 0, -1.2);
  const line = curve([-6, 3.3, -1.2], [-4, 2.55, -0.9], [-2.2, 2.3, -0.4]), grid = flow(line, 9, 0xbfd0ff, 0.36), down = flow(curve([0, 2.9, 1.5], [1.6, 2.2, 2.1], [2.5, 1.7, 1.4], [2.6, 1.1, 0.9]), 10, 0xffe09a, 0.36);
  const ball = new T.Mesh(new T.SphereGeometry(0.75, 32, 24), new T.MeshBasicMaterial({ color: 0xffd76a, fog: false })), halo = dots(1, 0xffc85a, 9), moon = new T.Mesh(new T.SphereGeometry(0.4, 24, 16), new T.MeshBasicMaterial({ color: 0xe9edf8, fog: false })), lamp = new T.PointLight(0xffdf9e, 0, 40, 0.6), warm = new T.PointLight(0xffc070, 0, 9, 1.5);
  halo.material.fog = false;
  warm.position.set(0, 1.2, 3.4);
  const random = seeded(3);
  for (let k = 0; k < 9; k++) {
    const angle = -0.5 - random() * 2.1, far = 5.2 + random() * 2.4, tall = 0.7 + random() * 0.6;
    own.add(group(mesh(tube(0.1, 0.9), solid(0x6b4a3c), [Math.cos(angle) * far, 0.45, Math.sin(angle) * far]), mesh(new T.SphereGeometry(tall, 9, 7), solid(0x2c7a5e, { roughness: 0.95, flatShading: true }), [Math.cos(angle) * far, 0.9 + tall * 0.7, Math.sin(angle) * far])));
  }
  own.add(home, store, pole, wire(line, 0.025, solid(0x10152a)), grid, down, ball, halo, moon, lamp, warm, mesh(new T.CylinderGeometry(9, 8.4, 0.5, 64), solid(0x1f5f52, { roughness: 1, metalness: 0 }), [0, -0.26, 0]));
  let bought = 0, made = 0, last = 0;
  return {
    group: own, eye: [5.5, 5.6, 17], room: 4.4, look: [-0.6, 2, 0], floor: false, sky: true,
    show(time, part) {
      const hours = (time + 5) % 24, t = hours * 3600, sun = Math.max(at(house, 'sun', t), 0), buy = Math.max(at(house, 'grid', t), 0), full = at(house, 'level', t);
      // It rises and sets with the power of the roof: from about five to nineteen.
      const angle = (hours - 6) / 12 * Math.PI, day = ease(Math.sin(angle) * 2.5 + 0.15);
      ball.position.set(-Math.cos(angle) * 9, Math.sin(angle) * 7.4, -4.5);
      moon.position.set(Math.cos(angle) * 9, -Math.sin(angle) * 7, -5);
      ball.visible = halo.visible = ball.position.y > -1;
      moon.visible = moon.position.y > 0.5;
      halo.position.copy(ball.position);
      lamp.position.set(ball.position.x, Math.max(ball.position.y, 0.5), 5);
      lamp.intensity = day * 30;
      light.emissiveIntensity = 0.15 + (1 - day) * 2.2;
      warm.intensity = (1 - day) * 14;
      const dt = clamp(time - last, 0, 0.1);
      last = time;
      made += sun / 2769 * dt * 0.9;
      bought += buy / 1000 * dt * 0.6;
      down.visible = sun > 40;
      grid.visible = buy > 40;
      down.go(made);
      grid.go(bought);
      level.scale.y = Math.max(full, 0.02);
      level.position.y = 0.45 + full / 2;
      own.rotation.y = -0.45 + part * 0.35;
      say('house-t', `${String(Math.floor(hours)).padStart(2, '0')}:${String(Math.floor(hours % 1 * 6) * 10).padStart(2, '0')}`);
      say('house-sun', `${number(sun / 1000, 1)} kW`);
      say('house-level', `${Math.round(full * 100)} %`);
    },
    still: 6.5,
  };
}

// ---------------------------------------------------------------- the stage

function begin(data) {
  const canvas = document.querySelector('#stage canvas');
  const renderer = new T.WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'high-performance' });
  renderer.toneMapping = T.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 0.98;
  renderer.shadowMap.enabled = true;
  const scene = new T.Scene(), camera = new T.PerspectiveCamera(34, 1, 0.5, 220);
  scene.fog = new T.Fog(NIGHT, 26, 62);
  const room = new T.RoomEnvironment(), mirror = new T.PMREMGenerator(renderer);
  scene.environment = mirror.fromScene(room, 0.04).texture;
  scene.environmentIntensity = 0.55;
  mirror.dispose();
  const sky = new T.HemisphereLight(0xbfd0ff, 0x1a2a66, 0.9), sun = new T.DirectionalLight(0xfff1e0, 2.3), rim = new T.DirectionalLight(0x6f95ff, 1.6);
  sun.castShadow = true;
  sun.shadow.mapSize.set(1024, 1024);
  Object.assign(sun.shadow.camera, { left: -13, right: 13, top: 13, bottom: -13, near: 1, far: 50 });
  sun.shadow.normalBias = 0.05;
  scene.add(sky, sun, sun.target, rim, rim.target);

  // Two chapters about one thing share its scene.
  const first = titleScene(data), bench = benchScene(data), matrix = matrixScene();
  const view = (own, more) => ({ ...own, ...more });
  const scenes = {
    title: first,
    parts: bench,
    joined: view(bench, { eye: [3.5, 7.5, 24], look: [0.5, 0.5, 0], show: (time, part) => bench.show(time, 1, Math.max(part, 0.001)) }),
    equations: matrix,
    reduced: view(matrix, { eye: [-1.5, 8, 17.5], look: [0, 1.4, 0], show: (time, part) => matrix.show(time, 1, Math.max(part, 0.001)) }),
    steps: stepScene(data), languages: languageScene(), drone: droneScene(data), car: carScene(data), robot: robotScene(data), arm: armScene(data), buoy: buoyScene(data), house: houseScene(data),
  };
  scenes.end = view(scenes.languages, { eye: [-1, 9, 20.5], look: [-1.6, 0, 0] });
  const sections = [...document.querySelectorAll('main section')], chapters = sections.map((own) => scenes[own.dataset.scene]);
  const places = new Map();
  for (const own of chapters) if (!places.has(own.group)) {
    own.group.position.x = places.size * 64;
    places.set(own.group, own.group.position.x);
    scene.add(own.group);
  }
  const soft_ = document.createElement('canvas'), pen = soft_.getContext('2d');
  soft_.width = soft_.height = 256;
  const shade = pen.createRadialGradient(128, 128, 20, 128, 128, 128);
  shade.addColorStop(0, '#fff');
  shade.addColorStop(1, '#000');
  pen.fillStyle = shade;
  pen.fillRect(0, 0, 256, 256);
  const floor = mesh(new T.CircleGeometry(26, 64), solid(0x10256e, { roughness: 0.8, metalness: 0.1, transparent: true, opacity: 0.9, alphaMap: new T.CanvasTexture(soft_), fog: false, depthWrite: false }), [0, -0.16, 0], [-Math.PI / 2, 0, 0]);
  floor.castShadow = false;
  floor.renderOrder = -1;
  scene.add(floor);
  const dust = dots(500, 0x9db4ff, 0.09), random = seeded(11), grains = dust.geometry.attributes.position;
  for (let k = 0; k < 500; k++) grains.setXYZ(k, (random() - 0.5) * 60, (random() - 0.3) * 26, (random() - 0.7) * 36);
  scene.add(dust);

  const bar = document.querySelector('.dots');
  const marks = sections.map((own, k) => {
    if (!own.dataset.name) return null;
    const link = document.createElement('a'), name = document.createElement('span');
    link.href = `#${own.id}`;
    name.textContent = own.dataset.name;
    link.append(name);
    bar.append(link);
    return [link, k];
  }).filter(Boolean);

  let wide = 1, high = 1, tops = [], narrow = false, sharp = Math.min(devicePixelRatio, 2);
  const measure = () => {
    wide = innerWidth;
    high = document.getElementById('stage').clientHeight;
    narrow = wide <= 860;
    tops = sections.map((own) => [own.offsetTop, own.offsetHeight]);
    renderer.setPixelRatio(sharp);
    renderer.setSize(wide, high, false);
    camera.aspect = wide / high;
    // The card needs room: the scene stands beside it, or above it on a telephone.
    if (narrow) camera.setViewOffset(wide, high, 0, high * 0.235, wide, high);
    else camera.setViewOffset(wide, high, -wide * 0.19, 0, wide, high);
    camera.updateProjectionMatrix();
    wake();
  };
  const mouse = { x: 0, y: 0 }, eye = new V(), look = new V(), from = new V(), to = new V(), there = new V(), goal = new V(), to_ = new V();
  let clock = 0, last = 0, still = calm, chapter = -1, waiting = false, settled = false, slow = 0;
  const still_ = byId('still');

  /** Which chapter is seen, how far it is, and how far the way to the next one. */
  const where = () => {
    const y = scrollY;
    let k = tops.findIndex(([top, tall]) => y < top + tall);
    if (k < 0) k = tops.length - 1;
    const [top, tall] = tops[k], room = Math.max(tall - innerHeight, 1), inside = y - top;
    return [k, clamp(inside / room, 0, 1), k + 1 < tops.length ? clamp((inside - room) / innerHeight, 0, 1) : 0];
  };
  const placeOf = (own, eye_, look_) => {
    const x = places.get(own.group), half = Math.tan(camera.fov / 2 * Math.PI / 180) * camera.aspect * (narrow ? 0.94 : 0.56);
    look_.set(own.look[0] + x, own.look[1], own.look[2]);
    eye_.set(...own.eye).sub(to_.set(...own.look));
    eye_.setLength(Math.max(eye_.length(), (own.room ?? 4) / half)).add(look_);
  };

  function frame(now) {
    waiting = false;
    const dt = Math.min((now - last) / 1000, 0.1);
    last = now;
    if (!still) clock += dt;
    const [k, part, leave] = where(), own = chapters[k], next = chapters[k + 1] ?? own, go = ease(leave);
    for (const group_ of places.keys()) group_.visible = false;
    own.group.visible = true;
    const time = (one) => (still ? one.still : clock + one.still);
    if (next !== own && leave > 0 && next.group !== own.group) {
      next.group.visible = true;
      next.show(time(next), 0);
    }
    own.show(time(own), part);
    placeOf(own, from, look);
    placeOf(next, to, there);
    goal.copy(from).lerp(to, go);
    goal.y += Math.sin(go * Math.PI) * (own.group === next.group ? 0 : 5);
    goal.z += Math.sin(go * Math.PI) * (own.group === next.group ? 0 : 7);
    look.lerp(there, go);
    if (!still) {
      goal.x += mouse.x * 0.9;
      goal.y += mouse.y * 0.5;
    }
    // A jump to another chapter does not fly through all between them.
    const soft = calm || eye.distanceTo(goal) > 50 || chapter < 0 ? 1 : 1 - Math.exp(-dt * 7);
    eye.lerp(goal, soft);
    frame.look ??= look.clone();
    frame.look.lerp(look, soft);
    settled = eye.distanceTo(goal) < 0.002;
    camera.position.copy(eye);
    camera.lookAt(frame.look);
    scene.fog.near = eye.distanceTo(frame.look) + 9;
    scene.fog.far = scene.fog.near + 36;
    const near = go < 0.5 ? own : next, x = places.get(near.group);
    sun.target.position.set(x, 0, 0);
    sun.position.set(x - 7, 15, 11);
    rim.target.position.set(x, 1, 0);
    rim.position.set(x + 9, 6, -12);
    const day = near === scenes.house ? 0.55 : 1;
    sun.intensity = lerp(sun.intensity, 2.3 * day * day, soft);
    floor.position.x = x;
    floor.visible = near.floor;
    dust.position.x = frame.look.x;
    dust.rotation.y = clock * 0.01;
    renderer.render(scene, camera);
    const seen = go < 0.5 ? k : k + 1;
    if (seen !== chapter) {
      chapter = seen;
      for (const [link, n] of marks) if (n === seen) link.setAttribute('aria-current', 'true'); else link.removeAttribute('aria-current');
    }
    // A slow computer gets fewer points instead of fewer pictures.
    slow = dt > 0.034 ? slow + 1 : Math.max(slow - 1, 0);
    if (slow > 50 && sharp > 1) {
      sharp = 1;
      slow = 0;
      measure();
    }
    if (!still || !settled) wake();
  }
  function wake() {
    if (!waiting && !document.hidden) {
      waiting = true;
      requestAnimationFrame(frame);
    }
  }
  const mark = () => {
    still_.setAttribute('aria-pressed', still);
    still_.textContent = still ? word('Let it move') : word('Stop the motion');
    wake();
  };
  still_.onclick = () => { still = !still; mark(); };
  addEventListener('scroll', wake, { passive: true });
  addEventListener('resize', measure);
  addEventListener('pointermove', (event) => {
    if (event.pointerType === 'mouse') {
      mouse.x = event.clientX / innerWidth - 0.5;
      mouse.y = event.clientY / innerHeight - 0.5;
    }
  }, { passive: true });
  document.addEventListener('visibilitychange', () => { last = performance.now(); wake(); });
  canvas.addEventListener('webglcontextlost', (event) => event.preventDefault());
  canvas.addEventListener('webglcontextrestored', wake);
  new ResizeObserver(measure).observe(document.querySelector('main'));
  mark();
  measure();
  document.body.dataset.ready = 'true';
}

// Without graphics the text is still there, and says the same.
const plain = () => document.body.classList.add('no-stage');
try {
  const [data] = await Promise.all([fetch(new URL('data.json', import.meta.url)).then((own) => own.json()), document.fonts.load('600 56px Archivo')]);
  begin(data);
} catch (problem) {
  plain();
  console.warn(`The tour is shown without its stage: ${problem.message}`);
}
