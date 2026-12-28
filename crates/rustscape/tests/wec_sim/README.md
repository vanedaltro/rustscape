# Tables and results of WEC-Sim

From [WEC-Sim](https://github.com/WEC-Sim/WEC-Sim), commit 6a3ed0e, under the Apache License 2.0 in [`LICENSE`](LICENSE). The files were changed: they have parts of the originals as text, in SI units and with fewer digits.

| File | From | Content |
|---|---|---|
| `rm3_heave.csv` | `examples/RM3/hydroData/rm3.h5` | Added mass, damping and wave force of the float (`f`) and the spar (`s`) in heave. All 260 frequencies, but none of the other motions |
| `rm3_motions.csv` | the files `*_org.mat` of five cases in `tests/RegressionTests` | Height of both bodies above their rest, each fifth step. WEC-Sim stores nothing else |
| `oswec_flap.csv` | `examples/OSWEC/hydroData/oswec.h5` | The flap in surge (1), heave (3) and pitch (5) about its centre of mass, for waves in 0, 30 and 90 degrees. Only the 150 frequencies up to 6 rad/s, and nothing of the base |

`rm3_waves.csv` is our own. The irregular cases of WEC-Sim draw their phases from a generator whose use of the seed is not published, and the stored results do not have them. These waves have the 500 frequencies of WEC-Sim, and amplitudes and phases that follow from the stored motion of the float in `irregularCIC` by least squares. They explain that motion, and are not the sea itself. The motion of the spar and the case `irregularSS` were not used for them.
