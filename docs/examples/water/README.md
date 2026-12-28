# Bodies in water

`sphere.scape` is a sphere that floats in water at rest. `rustscape waves write` made it from the results of NEMOH in the folder `sphere`. The page [Bodies in water waves](../../water.md) explains it.

The files in `sphere` are from the example `BEMIO/NEMOH/NEMOH_v2.3/Sphere` of [WEC-Sim](https://github.com/WEC-Sim/WEC-Sim) at commit 6a3ed0e3b58db70f9ef0f0571c824f2f125f81c4, under the Apache License 2.0 in the file `sphere/LICENSE`.

They were changed: only the motion up and down and its force are left, at every second frequency, and `Nemoh.cal` says so. The numbers are the original ones, with their mistakes: near 2.2, 3.3, 4.1 and 4.8 rad/s the table is wrong.
