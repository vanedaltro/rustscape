# Tables and results of WEC-Sim

From [WEC-Sim](https://github.com/WEC-Sim/WEC-Sim), commit 6a3ed0e, under the Apache License 2.0 in [`LICENSE`](LICENSE). The files were changed: they have parts of the originals as text, in SI units and with fewer digits.

| File | From | Content |
|---|---|---|
| `rm3_heave.csv` | `examples/RM3/hydroData/rm3.h5` | Added mass, damping and wave force of the float (`f`) and the spar (`s`) in heave. All 260 frequencies, but none of the other motions |
| `rm3_motions.csv` | the files `*_org.mat` of five cases in `tests/RegressionTests` | Height of both bodies above their rest, each fifth step. WEC-Sim stores nothing else |
| `oswec_flap.csv` | `examples/OSWEC/hydroData/oswec.h5` | The flap in surge (1), heave (3) and pitch (5) about its centre of mass, for waves in 0, 30 and 90 degrees. Only the 150 frequencies up to 6 rad/s, and nothing of the base |
| `oswec_motion.csv` | `irregularSpread_OSWEC_org.mat` in the same folder | Angle of the flap on its hinge, each fifth step |

`rm3_waves.csv` and `oswec_waves.csv` have the waves of the irregular cases. WEC-Sim stores neither the waves nor their phases with these cases. The frequencies and amplitudes follow from its rule of equal energies. The phases are from a run that was stored as a whole, `Passive_Yaw/PassiveYawRegression/IrrYaw_org.mat` in [WEC-Sim_Applications](https://github.com/WEC-Sim/WEC-Sim_Applications), commit d53d4d4, also under the Apache License 2.0. It drew 500 numbers with the same seed, 1, as the cases here:

- RM3 has one direction and 500 waves, so all its phases are known.
- OSWEC has three directions. It takes three numbers for each frequency in turn, so the 500 numbers give the first 166 of its 500 frequencies, up to 0.81 rad/s.

That these are the right numbers shows in the curves, which they explain without any fit.
