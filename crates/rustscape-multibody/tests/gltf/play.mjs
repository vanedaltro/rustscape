// Checks a recording with programs of others: the validator of the Khronos
// Group reports mistakes in the file, and three.js plays it as a viewer does.
//
//   npm install gltf-validator@2.0.0-dev.3.10 three@0.188.0
//   node play.mjs DIRECTORY-WITH-node_modules FILE.glb POSES.json
//
// POSES.json has a list of { time, body, position, rotation } with rotations
// as x, y, z, w, and z upwards.
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const [packages, film, expected] = process.argv.slice(2);
const require = createRequire(join(resolve(packages), 'x.js'));
const bytes = new Uint8Array(readFileSync(film));

const validator = require('gltf-validator');
const report = await validator.validateBytes(bytes);
const { numErrors, numWarnings, numInfos } = report.issues;
if (numErrors || numWarnings || numInfos) {
    console.error(JSON.stringify(report.issues.messages, null, 1));
    process.exit(1);
}

const root = join(resolve(packages), 'node_modules/three');
const three = await import(pathToFileURL(join(root, 'build/three.module.js')));
const { GLTFLoader } = await import(
    pathToFileURL(join(root, 'examples/jsm/loaders/GLTFLoader.js'))
);
const scene = await new Promise((done, fail) =>
    new GLTFLoader().parse(bytes.buffer, '', done, fail)
);
const mixer = new three.AnimationMixer(scene.scene);
scene.animations.forEach((clip) => {
    const action = mixer.clipAction(clip).setLoop(three.LoopOnce);
    // Otherwise it jumps back to the first picture at the end.
    action.clampWhenFinished = true;
    action.play();
});

// From z upwards to y upwards.
const upright = new three.Matrix4().makeRotationX(-Math.PI / 2);
let [worst, now] = [0, -1];
const poses = JSON.parse(readFileSync(expected, 'utf8'));
for (const { time, body, position, rotation } of poses) {
    // A film that has ended would begin again if it were set to its end twice.
    if (time !== now) mixer.setTime(time);
    now = time;
    scene.scene.updateMatrixWorld(true);
    const node = scene.scene.getObjectByName(body);
    const wanted = new three.Matrix4()
        .compose(
            new three.Vector3(...position),
            new three.Quaternion(...rotation),
            new three.Vector3(1, 1, 1)
        )
        .premultiply(upright);
    wanted.elements.forEach((x, k) => {
        worst = Math.max(worst, Math.abs(x - node.matrixWorld.elements[k]));
    });
}
let triangles = 0;
scene.scene.traverse((node) => {
    if (node.isMesh) triangles += node.geometry.index.count / 3;
});
console.log(JSON.stringify({ poses: poses.length, worst, triangles }));
process.exit(worst < 1e-5 && poses.length > 0 && triangles > 0 ? 0 : 1);
