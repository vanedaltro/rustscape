# three.js for the tour

`three.js` beside this file is [three.js](https://threejs.org) 0.188.0 with only the names that `tour.js` uses, in one file, so that the page asks no other host for anything. Its licence is in `three-licence.txt`.

To make it again, or with a newer version, write the names into `entry.js` in an empty folder:

```js
export { Scene, Mesh } from 'three'; // and all others that tour.js uses after `T.`
export { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
export { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
```

Then run there:

```sh
npm install three@0.188.0 esbuild
npx esbuild entry.js --bundle --minify --format=esm --legal-comments=none --outfile=three.js
```

Keep the first line of the present file, which names the version and the licence.

`data.json` has the results that the scenes follow. `data.py` computes them with rustscape.
