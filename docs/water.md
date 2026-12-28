# Bodies in water waves

A buoy or a ship makes waves when it moves, and waves push it. How much depends on its shape, and other programs compute that from a mesh: WAMIT, Aqwa, NEMOH and Capytaine. rustscape reads their results, checks them, and turns them into equations that run in time.

So far one body can move up and down (`heave`) as a component in Scape, in water at rest or in waves. The tables and the memories are there for all six motions of several bodies, but [mechanisms](multibody.md) do not use them yet. All of this is the module `waves` of `rustscape`, and the command `rustscape waves`.

## A sphere that is dropped

The folder [`docs/examples/water`](examples/water) has a sphere of 10 m diameter that floats half under water, 50 m deep. NEMOH computed its coefficients, and the folder `sphere` has them. This command made `sphere.scape` from them:

```console
$ rustscape waves write sphere --repair --error 0.03 -o sphere.scape
```

It is a component with a port `R` on the body, to which a spring, a damper or a generator can be connected. Lifted by one metre and released, it swings:

```console
$ rustscape run sphere.scape --set 'z0=1 m' --stop '20 s' --record z
```

The exact answer of the same theory comes from the table, by an integral over all frequencies. The example agrees with it within 0.8 % of the drop at all times of the first 20 s, with four states for the memory of the water. A test checks that it stays below 1 %.

### What this theory does not explain

The theory is linear. It takes the motion as small, the buoyancy as growing evenly with the depth, and the water as free of friction. A sphere of this kind was dropped in a tank, by M. B. Kramer and others. Compared with these measurements, the theory was wrong by

- 5.4 % of the drop after a drop by a tenth of the diameter, and
- 35 % after one by half of the diameter, when the sphere leaves the water completely.

More states or a finer table do not help against this. Large motions need the buoyancy of the real shape, which rustscape does not have yet, and **a run gives no warning when a body moves too far**. Look at `z`: it should stay small against the draught of the body and the width at its surface.

## Read and check a file

```console
$ rustscape waves check sphere
from NEMOH, water of 1000 kg/m^3, 50 m deep
210 frequencies from 0.0400 to 8.4000 rad/s
```

| File | Program | Notes |
|---|---|---|
| ends in `.h5` | WEC-Sim, from its program BEMIO | |
| ends in `.nc` | Capytaine | NetCDF 3 and 4. `Hydrostatics.dat` and `KH.dat` in the same folder add the volume and the stiffness |
| ends in `.out` | WAMIT 6 and 7 | Give the density of the water, as in `--density '1025 kg/m^3'` |
| ends in `.AH1` | Aqwa | |
| the folder with `Nemoh.cal` | NEMOH 2 and 3 | Reads `Results` and `Mesh`, or `mesh` |

The check reports what no body can have, with its name, its motion and the frequencies:

| Finding | Meaning |
|---|---|
| Values are not numbers | Capytaine writes these for some very low frequencies |
| The damping is below zero | A body that moves in still water cannot get energy from it |
| Damping gives out energy | The same for several motions together |
| A false band | Values leave the curve on both sides of them, as they do near an *irregular frequency*. Methods with panels have these; they do not exist in the water |
| The table ends too early, or begins late | The damping is still large at the last or first frequency, so the memory has to guess the rest |
| The matrix is not symmetric | What one motion does to another must be the same the other way round. Usually the mesh is too coarse |

False bands are found by comparison with the values beside them. A very narrow peak that is real, such as water that swings in a gap between two bodies, can look the same. Look at the band before you replace it.

**Nothing is changed unless you ask.** A table with wrong values is refused. `--repair` puts straight lines in the place of the bands and names each, `--until` leaves out the end of a table, and `--accept` takes it as it is.

## The memory of the water

Waves that a body made come back to it as a force that depends on its past motion. W. E. Cummins wrote this as an integral over the past. `rustscape waves memory` replaces the integral by a few linear equations:

```text
der(x) = A x + B v        force on the body = -B' x
```

`v` has the velocities of the motions. The matrices have a form that cannot give out more energy than went in, for any motion and any number of motions and bodies together: `A + A'` is a diagonal without a positive number, and the force uses the same `B` as the input. This holds for all frequencies, also those that the table does not have.

The number of equations grows until the error is as small as `--error` asks, or more equations do not help. The command states four errors:

| Error | Compared with |
|---|---|
| of the damping, on average and at most | the damping of the table, as a part of its largest value |
| of the added mass | the added mass of the table. It counts less above the frequency at which the damping is largest |
| of the answer to a push | the integral of Cummins, whose kernel comes from the table |

```console
$ rustscape waves memory rm3.out --density '1000 kg/m^3' --motions heave --format json
```

A table that contradicts itself cannot be met exactly. In that of the sphere, added mass and damping differ by up to 6 % from what one says about the other. A table that is not symmetric is compared by the mean of both sides.

## Waves

`write` puts the body into a sea:

```console
$ rustscape waves write sphere --repair --sea jonswap --height '2.5 m' --period '8 s' --soft-start '20 s' -o sea.scape
```

| `--sea` | `--height` | `--period` |
|---|---|---|
| `regular` | From trough to crest | Of the wave |
| `pierson-moskowitz`, a sea that wind has blown on for long | Significant height | Of the peak |
| `jonswap`, a sea that still grows; `--sharpness` is 3.3 if nothing is said | Significant height | Of the peak |

A sea is a sum of waves, 200 if `--count` says nothing. All have the same energy, and their frequencies are drawn at random, each from a part of the spectrum. So the sea does not repeat after a short time, as one from equal steps does. The command warns if within three hours it becomes much like its start again. Four times the standard deviation of the height is the significant height; over 1000 periods it was within 3 % for all seeds that the tests use.

`--seed` chooses the sea. The same number gives the same heights to the last bit, in Scape and in Rust. The depth of the water and gravity come from the file, and the length of each wave solves the dispersion relation for this depth. `--direction` must lie between directions of the file. If the file does not say where each of several bodies is, only its own directions can be used.

The component records the height at the origin as `surface` and the force as `wave`.

## In Rust

The module `waves` has more: seas from a table of a spectrum or from measured heights, waves from many directions, and memories of several bodies.

```rust
use rustscape::waves::{Coefficients, FitOptions, Memory, Motion, Sea, SeaOptions, Spectrum};

/// The memory of two bodies in heave, and the wave force on the second.
fn prepare(own: &Coefficients) -> Result<(), rustscape::Diagnostic> {
    let places = [0, 1].map(|body| Coefficients::place(body, Motion::Heave));
    let memory = Memory::fit(own, &places, &FitOptions::default())?;
    println!("{} states, error {:.4}", memory.states(), memory.errors.worst());

    let spectrum = Spectrum::jonswap(2.5, 8.0, 3.3)?;
    let sea = Sea::irregular(&spectrum, &SeaOptions { seed: 7, ..SeaOptions::of(own) })?;
    let force = sea.force(own, places[1])?;
    println!("{} waves push it", force.len());
    Ok(())
}
```

`rustscape::waves::open` reads a file. `z` points up from the surface at rest, a direction is where waves go, turned from `x` to `y`, and moments are about `Body::reference`. The phases of all programs are brought to one rule: a force is the real part of `X a exp(i w t)`, where `a exp(i w t)` is the height at the origin.

## How it was tested

- The public examples of [WEC-Sim](references.md#waves) for a sphere, two cubes, the converter RM3 and the flap OSWEC were read from all programs that they have, by hand. Between 0.2 and 2 rad/s, all programs agree for the sphere within 2 % in added mass, 3 % in damping and 1.1 % in the wave force. For the cubes, WAMIT, Capytaine and NEMOH agree within 4.1 %, 6.1 % and 2.4 %. For RM3 they differ more, at narrow resonances and in how far the matrices are symmetric. The public files of Aqwa for the cubes, RM3 and OSWEC have values far from those of the others: the added mass of a cube in heave, for example, is negative in long waves. Only its file for the sphere confirms that reader.
- In the damping of the sphere and the force of the waves on it, two separate results, the [relation of Haskind](references.md#waves) holds at five frequencies from 0.02 to 3.4 rad/s: for WAMIT within 0.3 %, and for NEMOH within 2 %.
- Aqwa counts the angle of a force from the crest at the centre of mass, and the reader moves it to the origin. No public file has a body for which this matters, so only a text of our own tests it.
- The tests in the repository use files that Capytaine made for them, and the sphere of NEMOH. WAMIT and Aqwa are not free, so their layouts are tested with texts that the tests write.
- Files with bytes that were changed at random end in an error or in coefficients, never in a crash.
- Not tested: HDF5 files with other compression than gzip, which are refused, bodies turned about `z` in WAMIT, which are refused too, and seas compared with other programs.
