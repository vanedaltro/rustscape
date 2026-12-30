# Bodies in water waves

A buoy or a ship makes waves when it moves, and waves push it. How much depends on its shape, and other programs compute that from a mesh: WAMIT, Aqwa, NEMOH and Capytaine. rustscape reads their results, checks them, and turns them into equations that run in time.

One body that moves up and down (`heave`) becomes a component in Scape. Several bodies, or one that moves in more ways, become a [mechanism](multibody.md) in which they also push each other through the water. Both can be in water at rest or in waves. All of this is the module `waves` of `rustscape`, and the command `rustscape waves`.

To learn it with a whole machine, follow the tutorial of the [converter RM3](tutorial/wave-energy.md), from the wave to the grid and the energy of a year.

## A sphere that is dropped

The folder [`docs/examples/water`](examples/water) has a sphere of 10 m diameter that floats half under water, 50 m deep. NEMOH computed its coefficients, and the folder `sphere` has them. This command made `sphere.scape` from them:

```console
$ rustscape waves write sphere --repair --error 0.03 -o sphere.scape
```

It is a component with a port `R` on the body, to which a spring, a damper or a generator can be connected. The package [marine](../packs/marine/docs/start.md) has generators, hydraulics and control that take power from it. It says what it stores and what the waves give and carry away, so `rustscape run --energy` closes its account. Lifted by one metre and released, it swings:

```console
$ rustscape run sphere.scape --set 'z0=1 m' --stop '20 s' --record z
```

The exact answer of the same theory comes from the table, by an integral over all frequencies. The example agrees with it within 0.8 % of the drop at all times of the first 20 s, with four states for the memory of the water. A test checks that it stays below 1 %.

### What this theory does not explain

The theory is linear. It takes the motion as small, the buoyancy as growing evenly with the depth, and the water as free of friction. A sphere of this kind was dropped in a tank, by M. B. Kramer and others. Compared with these measurements, the theory was wrong by

- 5.4 % of the drop after a drop by a tenth of the diameter, and
- 35 % after one by half of the diameter, when the sphere leaves the water completely.

More states or a finer table do not help against this. Large motions need at least the buoyancy of the [real shape](#the-real-shape-of-a-body), which brings the second number down to 14 %.

**A run warns** when a body moves by more than a fifth of its size. By then the buoyancy of a sphere that floats half under water is wrong by 5 %, and at half its diameter by a third. The files do not say how large a body is, only its volume and its stiffness. `write` makes an estimate from them, the height or the width, whichever is less, of a round body with straight sides that floats half under water, and calls it so: 6.7 m for this sphere, whose diameter is 10 m. Set `size` if you know better. The run goes on after the warning.

## Several bodies in all motions

With `--mechanism`, `write` makes a [mechanism](multibody.md#bodies-in-water) of all bodies of the file, or of the one that `--body` names. RM3 is a public example of WEC-Sim, a float that slides on a spar:

```console
$ rustscape waves write rm3.h5 --mechanism --motions heave --repair --sea regular --height '2.5 m' --period '8 s' --soft-start '100 s' -o rm3.scape
```

The text has the bodies, and items for their added mass, buoyancy and memory and for the sea. Added mass and memory go across the bodies, so one feels the waves that another makes. All tables of numbers are in the text, 160 kB for two bodies in all motions and 200 waves.

Nothing holds the bodies yet. The next step is yours: change the joints, and add springs, dampers and ports. For RM3 with its generator, the float slides on the spar:

```scape
mechanism generator
  bodies
    float = point({725.8, 't'});
    spar = point({886.7, 't'});
  end
  joints
    spar_joint = prismatic(ground, spar, [0 0 1], on_parent = {[0 0 -21.29], 'm'});
    float_joint = prismatic(spar, float, [0 0 1], on_parent = {[0 0 20.57], 'm'}, ...
        damping = {1200, 'kN*s/m'});
  end
end
```

`--motions` is `heave`, or `surge,heave,pitch` for bodies that stay in a plane, or all six if it is left out.

**What the file does not say is asked for**, and nothing is taken as zero instead:

| Option | Needed |
|---|---|
| `--inertia 'float=2.1e7 2.1e7 3.7e7'` | For bodies that turn. Moments of inertia about the centre of mass, in kg m^2. No program writes them |
| `--centre 'float=0 0 -0.72'` | If the file has no centre of mass. The height counts from the surface at rest |
| `--reference 'float=0 0 0'` | If the file does not say about which point it takes moments. This point may lie beside the body |
| `--mass 'float=725833'` | Never. Without it, a body weighs as much as the water that it displaces |
| `--shape "float=mesh('float.stl')"` | Never. For [large motions](#the-real-shape-of-a-body) |

With one body, the name can be left out. A body with another mass than the water that it displaces, such as a flap on the seabed, needs a joint that holds it: its lift and its weight are two forces here. The weight counts once, although the stiffness in the files contains its moment.

**Do not trust the slow drift of a body that nothing holds**; see [below](#drift). Hold it with a [mooring](#moorings), let the waves grow slowly with `--soft-start`, and look at the motions after that time. The command says so when a file has free bodies or a sea that begins at once.

Waves push a body where it rests, not where it has drifted to. This holds with its [real shape](#the-real-shape-of-a-body) too, where only the height and the tilt of the body count.

### Drift

Real waves push a floating body along, by a mean force that grows with the square of their height. Linear theory does not have this force, and neither has a mechanism here. For a feeling of its size: a round float of 10 m radius and 2.5 m draft, free in waves of 2.5 m, feels about 42 kN in waves of 5 s, 3 kN in waves of 6 s and next to nothing in waves of 8 s, which it follows like a cork. These numbers are ours, from the waves that Capytaine computed around the float and the law of momentum of [H. Maruo and J. N. Newman](references.md#waves). A body that takes power from the waves, or that is held, feels more. WEC-Sim adds this force if the file has it; rustscape does not read it yet.

What a run shows instead has two causes, and both are no forecast:

- **The start.** A body that begins at rest in the middle of a wave keeps a mean speed from it, in proportion to the height, because nothing slows a steady motion in this theory. **This is large without `--soft-start`**, which is not set by itself: in a sea of 2.5 m and 8 s with 200 waves, the float of RM3 goes 45 m in 100 s and the spar 15 m, both against the waves. With 50 s of soft start it is 3 m and less than 0.5 m.
- **The added mass** [turns with the body](multibody.md#bodies-in-water). A body that heaves and pitches at the same time therefore moves on with a mean speed that grows with the square of the height. The float of RM3 alone does so against the waves, with 0.05 m/s in waves of 2.5 m and 8 s. A long body also turns slowly in waves from one side: a barge of 50 m by 14 m turns by 42 degrees in 200 s in waves of 2.5 m and 8 s that come at 45 degrees, and by less than one degree in a tenth of that height.

With the [real shape](#the-real-shape-of-a-body) there is a third one. The undisturbed waves push a body that heaves and pitches with a mean force, which is only a part of the true one; the scattered waves have the rest, and they are linear here. The float of RM3 feels about 5 kN in waves of 2.5 m and 8 s, along the waves, where the true force is next to nothing, and drifts 12 m in 100 s. **In a sea it is much more**, because the shorter waves make the float lag behind: with 2.5 m, 8 s, 200 waves and 50 s of soft start it feels about 50 kN. Three such seas, with other phases, moved it by 35 m, 44 m and 50 m in 100 s, and by 59 m to 85 m in 120 s. The true mean force on a similar float in that sea is about 9 kN. So a body with its real shape needs a [mooring](#moorings) even more; there is an example of this float with three chains.

An earlier state of this program had another cause, which was a mistake. The memory of the water tilted with the body while the forces of the waves and the lift did not. The mean of pitch times the force of the memory on heave then pushed the body without end: the float of RM3 by 27 kN against waves of 2.5 m and 8 s, and by 224 kN at 5 s, where it pitches most. RM3, free in all motions, drifted 62 m in 100 s against a sea of 2.5 m with 50 s of soft start. Now the memory [stays level](multibody.md#bodies-in-water), as in WEC-Sim, and the same run gives 3 m. In waves it also keeps the heading of rest, as in WEC-Sim without its option `yaw`: as long as it turned with the body, that barge was pushed 28 m against the waves in 200 s, faster and faster, instead of 6 m. A run still [warns](#what-this-theory-does-not-explain) when a body goes further than a fifth of its size, to the side as well.

### Drag, slender parts and currents

Potential flow knows no friction and no eddies. [Mechanisms](multibody.md#waves-currents-and-drag) add them: `drag` for a whole body, `morison` for slender parts, and a current in `waves`.

## The real shape of a body

The stiffness in a file belongs to a small motion, and so does the force of the waves. `--shape` puts the pressure of the water on the real surface of a body instead, up to the surface of the waves, wherever both are at the moment:

```console
$ rustscape waves write sphere --mechanism --motions heave --repair --centre '0 0 0' --reference '0 0 0' --shape "sphere({5, 'm'})" -o ball.scape
```

The shape is one of a [mechanism](multibody.md#pressure-on-the-real-shape), also `mesh('hull.stl')` for a closed surface from a file. Its origin is the centre of mass of the body. With several bodies, put the name in front, as in `--shape "float=mesh('float.stl')"`. The text then has an item `pressure`, and the `buoyancy` of the body only says where it rests.

**Nothing counts twice.** Buoyancy and the force of the undisturbed waves, named after Froude and Krylov, are parts of the linear theory too. The lift and the stiffness are left out. From the wave force in the file, the part of the undisturbed waves is taken off, computed on the same surface with the body at rest. So the file need not give the parts apart, and in small waves the sum is the force in the file. In waves of 10 cm, the float of RM3 with the surface from WEC-Sim heaves by 0.9 % more than with the table.

**The mass has to fit the shape.** Without `--mass`, a body has that of the volume in the file, and the volume of a mesh often differs. The surface of the spar of RM3 has 2.8 % more volume under water than the file says, and the spar is slender, so it rests 0.9 m higher. With the usual 200 triangles instead of its 356, it is 1.0 m, and the spar tilts by 0.1 degrees. Look at a run without waves first, and give a slender body more `panels`.

What it changes for the sphere that was [dropped in a tank](#what-this-theory-does-not-explain), as the largest difference from the measurement in the first eight periods, in parts of the drop. No number was fitted:

| Drop | Linear | Real shape |
|---|---|---|
| A tenth of the diameter | 5.6 % | 4.7 % |
| Half of the diameter | 35 %, 13 % on average | 14 %, 4.6 % on average |

These runs have a memory with eight states and, for the real shape, 800 triangles. The averages are roots of mean squares. After the large drop, the turning points now come 3 % late at first and 1 % later on, but the sphere swings back too little: to 0.59 of the drop instead of 0.67.

**What is still missing** is the rest of the water. The waves that the body makes and scatters, and the added mass, still are those of the shape under water at rest, although the sphere leaves the water completely in that drop. There is no slamming, no water on deck, and no force that grows with the square of the wave height except those in the pressure of the undisturbed waves. So a body that nothing holds [drifts](#drift) by a force that is not the true one.

**Time.** On a laptop, 30 s of the sphere take 0.3 s. RM3 with both surfaces and all motions takes 6 s for 100 s in a regular wave, and 20 s in a sea of 200 waves, against 0.3 s and 2 s with the linear theory. Fewer `panels` than the usual 200 are faster.

## Moorings

A floating body needs something that brings it back. There are three ways to write it, all as items in `contacts` of a [mechanism](multibody.md#moorings):

| Item | Is | Use it for |
|---|---|---|
| `mooring` | Matrices for stiffness and damping, and a pull at rest | Small motions around one position |
| `mooring_table` | The force of one line over the distance to its anchor, and over the height | Large slow motions |
| `mooring_line` | A chain or a rope that moves by itself, with drag and the seabed | Loads in the line, and lines whose own motion counts |

The file [`moored.scape`](examples/water/moored.scape) is a whole example: a buoy of 6 m across that three chains hold in three waves and a current, 40 m deep.

```scape
mechanism moored
    % A buoy that three chains hold in waves and a current
    % It has 6 m across and floats half under water, 40 m deep. The numbers of
    % the water around it are rough ones for a sphere.
    parameters
        rho = {1025, 'kg/m^3'};
        r = {3, 'm'};
        m = {48, 't'};  % Less than the water that it displaces: the chains pull
        chain = {20, 'kg/m'};
    end
    bodies
        buoy = sphere(m, r);
    end
    joints
        free_buoy = free(ground, buoy);
    end
    contacts
        sea = waves(frequencies = {[0.75 0.9 1.1], 'rad/s'}, ...
            amplitudes = {[0.6 0.7 0.3], 'm'}, phases = {[0 2 4], 'rad'}, ...
            depth = {40, 'm'}, soft_start = {20, 's'}, current = {[0.5 0 0], 'm/s'});
        water = pressure(buoy, rho);
        carried = added_mass(buoy, mass = rho * pi / 3 * r^3 * [1 0 0; 0 1 0; 0 0 1]);
        friction = drag(buoy, force_vv = rho / 2 * pi / 2 * r^2 * [0.8 0 0; 0 0.8 0; 0 0 0.8], ...
            force_v = {[3 0 0; 0 3 0; 0 0 10], 'kN*s/m'});
        north = mooring_line(ground, buoy, {110, 'm'}, chain, {60, 'mm'}, {8e7, 'N'}, ...
            on_first = {[-50 86.6 -40], 'm'}, on_second = {[-1.5 2.6 0], 'm'}, friction = 0.6);
        south = mooring_line(ground, buoy, {110, 'm'}, chain, {60, 'mm'}, {8e7, 'N'}, ...
            on_first = {[-50 -86.6 -40], 'm'}, on_second = {[-1.5 -2.6 0], 'm'}, friction = 0.6);
        lee = mooring_line(ground, buoy, {110, 'm'}, chain, {60, 'mm'}, {8e7, 'N'}, ...
            on_first = {[100 0 -40], 'm'}, on_second = {[3 0 0], 'm'}, friction = 0.6);
    end
end
```

```console
$ rustscape run moored.scape --stop '60 s' --rtol 1e-4 --atol 1e-6 --record 'free_buoy.q*' --record '*.tension2'
```

The buoy goes with the current by 1 m to 4 m and stays there. `tension1` and `tension2` are the forces at both ends of a line, and `x7`, `y7`, `z7` the place of its seventh mass.

**Lines start at rest.** Before the run, the shape is found in which every line hangs still between its ends, also on the seabed and in the current. The bodies stay where their joints put them, so the pull of the lines has to be a part of their balance: here the buoy weighs 10 t less than the water that it displaces.

**How many pieces.** The usual 20 are enough for the tension at rest within 1 % when a line is drawn out. A loose one is bent sharply where it leaves the seabed, and its pieces have to be shorter than a quarter of the level tension over the weight of a metre. Compare a run with twice as many.

**Time.** A pull runs through a chain at 2 km/s, and an explicit method has to follow it with steps of milliseconds. The solver here is implicit and takes the steps that the accuracy asks for, so choose that: `--rtol 1e-4 --atol 1e-6` is enough for lines. For the float of RM3 [below](#the-float-of-rm3-in-a-sea), 100 s of a sea of 200 waves took

| Held by | Steps | Seconds of a processor |
|---|---|---|
| Nothing | 1,150 | 9 |
| A `mooring` with a matrix | 1,230 | 10 |
| Three chains, 10 pieces each | 3,700 | 23 |
| Three chains, 20 pieces each | 5,610 | 30 |
| The same, 40 pieces | 9,230 | 53 |
| 20 pieces, ten times as stiff | 9,660 | 53 |
| 20 pieces with the usual tolerances | 14,950 | 80 |

With the usual tolerances the float was at the same place within 2 µm. So stiff lines do cost steps, about 1.7 times as many for ten times the stiffness, where an explicit method needs more than three times as many. The computer was busy with other work, so only the ratios count.

What helps besides the tolerances: fewer pieces, `calm = true`, which leaves out the waves at the line but not the current, and a seabed that is not harder than needed. Every mass that touches the seabed costs small steps. The usual seabed is soft clay with 3e5 N/m³ (`ground_stiffness`), into which a chain sinks by one or two centimetres.

### The float of RM3 in a sea

The float of RM3 with its [real shape](#the-real-shape-of-a-body), free in all motions, is pushed away by a sea of 2.5 m and 8 s, as described [above](#drift). In a run with the coefficients of WAMIT, 200 waves and 50 s of soft start it was 44 m away after 100 s, and went on. With three chains of 250 m and 100 kg/m to anchors 237 m away, 70 m deep, it stayed within 4.2 m in the same sea. The largest slow forces of that sea are still [not the true ones](#drift), so this shows how a mooring works and not how strong it has to be.

### Matrices and tables from lines

`Catenary` in the module `waves` solves the elastic catenary, with a part of the line on the seabed. `Holding` makes the matrix of several lines about a position of a body, and `table` the numbers for a `mooring_table`:

```rust
use rustscape::multibody::{BodyId, Frame, Mechanism, Mooring, MooringTable};
use rustscape::waves::{Catenary, Holding, MooredLine};

/// Holds a body, whose origin rests at the origin, with three chains, 40 m deep.
fn moor(m: &mut Mechanism, buoy: BodyId) -> Result<(), rustscape::Diagnostic> {
    // The length, the weight of a metre in water, and the stiffness.
    let chain = Catenary::new(110.0, 167.7, 8e7);
    let line = |anchor: [f64; 3], fairlead: [f64; 3]| MooredLine { line: chain, anchor, fairlead };
    let lines = [
        line([-50.0, 86.6, -40.0], [-1.5, 2.6, 0.0]),
        line([-50.0, -86.6, -40.0], [-1.5, -2.6, 0.0]),
    ];
    let own = Holding::new(&lines, [0.0; 3], 40.0)?;
    let rows = (0..6).map(|row| own.stiffness.row(row).to_vec()).collect();
    let matrix = Mooring::new(buoy, Frame::identity(), rows).pulling(own.force, own.moment);
    m.mooring("two", matrix);

    // The third one as a table over the distance and the height.
    let distances: Vec<f64> = (0..19).map(|k| 82.0 + f64::from(k)).collect();
    let heights = [36.0, 38.0, 40.0, 42.0, 44.0];
    let [level, down] = chain.table(&distances, &heights, true)?;
    let table = MooringTable::new((buoy, [3.0, 0.0, 0.0]), [100.0, 0.0, -40.0], &distances, &level);
    m.mooring_table("third", table.over_heights(&heights, &down));
    Ok(())
}
```

#### Lines from a table

On the command line, `waves moor` does the same for lines in a table:

```console
$ rustscape waves moor docs/examples/water/lines.csv --depth 40 --body buoy
```

```text
anchor x [m],anchor y [m],anchor z [m],end x [m],end y [m],end z [m],length [m],weight [N/m],stiffness [N]
-50,86.6,-40,-1.5,2.6,0,110,167.7,8e7
-50,-86.6,-40,-1.5,-2.6,0,110,167.7,8e7
100,0,-40,3,0,0,110,167.7,8e7
```

Places are along the axes of the ground, with `z` up from the surface, while the body rests. `--rest` says where its origin is then, if not at the origin of the ground. The weight is that of a metre in the water; instead of it, `mass` and `diameter` can be given, and `friction` is that on the seabed. The command writes the text of an item, which you put under `contacts` in your mechanism. It says how strongly the lines pull at rest, which the body has to carry.

Without more options this is one `mooring` with a matrix, for small motions. With `--reach 5` it is a `mooring_table` for each line, for a body that moves by up to 5 m to all sides.

A matrix and a table give back all that they take, unless a matrix for damping is given. They have no drag and no mass, and they do not know how fast a line can follow: in short waves a real chain is much stiffer than its catenary, because the water holds it.

### What lines do not have

Lines do not bend stiffly, do not twist and do not stretch for good. They do not touch bodies or each other, and shed no eddies. The waves act on them as they are where the line rests, and not where it has moved to. Their mass across their direction is that of the mean direction of both neighbours. The seabed is flat.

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

A sea is a sum of waves, 200 if `--count` says nothing. All have the same energy, and their frequencies are drawn at random, each from a part of the spectrum. So the sea does not repeat after a short time, as one from equal steps does. The command warns if within three hours it becomes much like its start again. Without `--soft-start` the waves begin at full height at once. That is a push which no sea has, and its swings die slowly; the command then proposes a time of some periods, and a run should be judged only after it. Four times the standard deviation of the height is the significant height; over 1000 periods it was within 3 % for all seeds that the tests use.

`--seed` chooses the sea. The same number gives the same heights to the last bit, in Scape and in Rust. The depth of the water and gravity come from the file, and the length of each wave solves the dispersion relation for this depth. `--direction` must lie between directions of the file. If the file does not say where each of several bodies is, only its own directions can be used.

The component records the height at the origin as `surface` and the force as `wave`.

A mechanism records the height as `sea.surface`, and the forces and moments on each body along the axes of the ground, such as `sea.float.fz`.

### The sea in a picture

The [model editor](model-editor.md), the page of [`run --view`](multibody.md#a-page-with-the-motion), the page of [`run --watch`](live-view.md) and the motion [in a notebook](bindings/python.md#in-a-notebook) draw the surface of the water around a mechanism that has `waves`. A mechanism without waves gets a level surface if it has a `pressure`.

```sh
rustscape run docs/examples/water/moored.scape --stop "20 s" --interval "100 ms" --view moored.html
```

- **It is the sea of the run.** The picture has the list of waves that push the bodies: their frequencies, heights, phases and directions, how fast they grow at the start, and their lengths for the depth of the water. It adds them up at each place for the time that is shown, also between two moments that were recorded. At the origin this is the variable `sea.surface`. The forces have the waves of the place where a body rests, and the picture those of the place where the body is. So a buoy that has drifted by a part of a wavelength seems to follow the water a little too early or too late.
- **Lines:** each `mooring_line` is drawn where its points are at that time, at least as thick as can be seen. A `mooring` or a `mooring_table` has no shape, so it is not drawn. A line is left out if its points were not recorded, as with `--without` or a short `record` in a program. The motion in a notebook that goes on shows no lines.
- **`Sea`** switches the water off and on. In the model editor, which draws without the graphics card, a picture with water is a little coarser while it moves, and sharp again when it rests.

The surface is a square around the middle of the picture that grows with the distance of the eye, and it has 64 parts along each side. Its corners have the right height, but waves shorter than two parts cannot be seen as waves: come closer for them. Slopes are shaded three times as steep as they are, since long waves would look flat otherwise. The waves that a body makes itself are not drawn, and with a current the water is where the waves alone put it, as in the forces. The seabed is not drawn. If several mechanisms of a model have a sea, it is that of the first.

## The energy of a year

A site is described by its seas and by how many hours of a year each of them lasts. `rustscape site` runs a device in each and adds up mean power times hours:

```text
Hs [m],Te [s],hours [h]
0.5,5.5,2100
1,6,2900
1.5,7,2060
2.5,8,1300
4,9.5,400
```

```console
$ rustscape site packs/marine/examples/reactive_buoy.scape --table docs/examples/water/site.csv
absorbed: `take_off.absorbed`, the power taken from the waves by the take-off
delivered: `take_off.delivered`, the power delivered, after the losses that the model has

  state  height [m]  period [s]  hours  absorbed [kW]  scatter  energy [MWh]  delivered [kW]  scatter  energy [MWh]
      1         0.5     6.08881   2100  4.389 +- 0.32      6 %         9.218   3.616 +- 0.28      6 %         7.593
      2           1     6.64234   2900   22.42 +- 2.3      8 %         65.02      19.35 +- 2      8 %         56.11
      3         1.5      7.7494   2060     71.7 +- 12     14 %         147.7     61.81 +- 11     14 %         127.3
      4         2.5     8.85646   1300    138.2 +- 11      6 %         179.7    114.6 +- 7.6      5 %         148.9
      5           4      10.517    400    216.3 +- 13      5 %         86.53    155.3 +- 8.2      4 %         62.11

energy absorbed in 8760 h: 488.1 +- 25 MWh, on average 55.72 kW
energy delivered in 8760 h: 402.1 +- 22 MWh, on average 45.9 kW
Each mean is over 1051.7 s, after 105.17 s that are left out, in which the waves grow for 52.5852 s.
Each state has 5 seas with other phases. `scatter` is the standard deviation of their means, and the mean of all possible seas is within `+-` with 95 %.
```

This took 460 s of computing, shared by the cores. In regular waves (`--sea regular`) it takes a few seconds, but it answers another question. A regular wave carries twice the energy of a sea whose significant height is the height of this wave, and it has only one period. Here it gives 1017 MWh instead of 488. Use it to compare designs quickly, and not for the energy of a site.

The command also says that the buoy moves by more than a fifth of its size in four of the five states. Linear theory is not made for that, and the true energy is then likely less.

**Which power.** `absorbed` is the power that the take-off takes from the waves, and `delivered` what is left after the losses that the model has. The parts of the [package `marine`](../packs/marine/docs/start.md) have outputs with these names. For another model, name the variables with `--absorbed` and `--delivered`. If only one is known, the answer says so.

**The table.** Columns are found by usual names: `Hs` or `height`, `hours`, `direction`, and one period. `Tp` is that of the peak, `Te` the energy period and `Tz` that between crossings; the last two are converted to that of the peak for the chosen spectrum, and a note says how. `--column "hours = column 3"` names others. A direction is where the waves go, as everywhere here, and not where they come from. A row that is not complete is an error. If the hours are not those of a year, a warning says so, and the energy is that of the hours in the table.

**The model** needs waves that are parameters. The bodies of `marine` and those that `waves write --sea` makes have them, and each state takes the place of the sea that was written. The forces of a body from a file depend on the frequency, so name this file again with `--coefficients`.

**How sure a mean is.** A mean over a random sea depends on its phases and on the length. So each state has 5 seas (`--seeds`), and each mean leaves out the start: twice the time in which the waves grow, and at least 10 periods. It is then taken over 100 of the longest periods of the table (`--length`). `scatter` is the standard deviation between the seas. With 95 %, the mean of all possible seas is within `+-`, by [Student's distribution](references.md#waves). This says nothing about errors of the model, of linear theory, or of the table. In regular waves there is one run for each state, and a note tells if its power still changes, as when an accumulator fills slowly. In irregular waves, look at `change` in the JSON.

**A state that fails** is named with the reason and is not in the sum, and the exit code is 1. The energy then says for how many hours it is.

### The best settings for a site

With `--vary`, the command searches the settings that give the most energy in a year:

```sh
rustscape site buoy.scape --table site.csv --vary "damper.d = 10 .. 500 kN*s/m" --limit "max(z) <= 2 m"
```

`--vary` and `--limit` are written as for [`rustscape optimise`](command-line.md#the-best-design). All candidates meet the same seas, so a difference between them is not chance. But the best one was chosen for these seas. So its year is computed again in others, and this number is the one to expect. `--goal` chooses between `absorbed` and `delivered`; without it, it is what is delivered, if that is known. Limits hold in every sea from the beginning of the run. A design with a state that fails is not taken.

One setting for the whole year is searched. A machine that adapts to each sea gets more: run the command for tables with one state each.

A search needs many runs: designs times states times seas. Begin with `--sea regular` or few and short seas, and use all of them at the end.

## In Rust

The energy of a year is `Project::site_yield`, and the search `Project::site_optimise`, with the feature `site`, which is on if nothing else is said.

The module `waves` has more: `Floating` writes mechanisms, and there are seas from a table of a spectrum or from measured heights, waves from many directions, and memories of several bodies.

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

## Compared with WEC-Sim

[WEC-Sim](https://github.com/WEC-Sim/WEC-Sim) keeps results of some runs to test itself. Five of them are RM3 in heave with a generator of 1200 kN s/m, for 200 s, in waves that grow for 100 s. The tests compare these with the mechanism that `write` makes from the same table. The numbers are the largest difference at any time, as a part of the largest value:

| Case of WEC-Sim | Float | Spar | Force of the generator | Its mean power |
|---|---|---|---|---|
| `regular`: a wave of 2.5 m and 8 s, coefficients of one frequency | 0.7 % | 1.3 % | 0.8 % | 1.3 % |
| `regularCIC`: the same, with the integral of Cummins | 0.5 % | 1.1 % | 0.6 % | 1.0 % |
| `regularSS`: the same, with a state space | 0.2 % * | 0.8 % * | 0.3 % * | 0.5 % * |
| `irregularCIC`: Pierson-Moskowitz, 2.5 m and 8 s | 0.8 % | 0.9 % | 1.4 % | 0.6 % |
| `irregularSS`: the same, with a state space | 0.6 % * | 0.7 % * | 0.9 % * | 0.3 % * |

\* With the two states for each body that the file of WEC-Sim has for these cases. They are too few: at the frequency of the wave, the added mass of the float is 7 % too large. With a memory that follows the table, both cases are 3 % away at the float, and just as far are the other cases of WEC-Sim. So these states are the reason.

Nothing was fitted to these curves. WEC-Sim draws the phases of its waves with a generator of MATLAB and does not store them with these cases, but a run with the same seed in its collection of applications has them. The frequencies and the energies can be computed.

The force is not stored; it is the damping times the difference of the speeds of both bodies, which are not stored either and follow from the heights. What remains of the difference, up to 1.3 % at the spar, was not traced to one cause.

The two programs do not compute the same way:

| | WEC-Sim, in these cases | rustscape |
|---|---|---|
| Memory | An integral over the last 20 s, or states | States that cannot give out energy |
| Added mass | A part of it acts as a force, from the acceleration a moment before | Inertia, solved with the motion |
| Products of velocities | None with added mass | Those of Kirchhoff; none in heave |
| Forces from one body to the other | Left out (`b2b` is off) | Left out for this comparison only |
| Steps | 0.1 s, of the fourth order | As short as the tolerance needs |

The fourth line matters most. **With the forces between the bodies**, which `write` puts in, the spar of RM3 moves by 0.163 m instead of 0.124 m in the regular wave, and the float by 1.019 m instead of 0.984 m. That is the answer of the table; WEC-Sim gives it with `b2b`, for which it stores no run.

**OSWEC**, a flap on a hinge at the seabed, has one stored case, `irregularSpread_OSWEC`: a sea of 2.5 m and 8 s from three directions, for 200 s. Its phases are known for a third of the waves, all those up to 0.81 rad/s. What is slower than that in both curves can therefore be compared: between 0.47 and 0.72 rad/s, the angle of the flap differs by 2.0 % of its largest value at most. For the linear answer straight from the table, without a memory that is fitted, the two differ by 1.3 %. What is left out:

- Faster waves, which have two fifths of the energy of this curve, because their phases are not known. Between 0.9 and 1.2 rad/s the stored curve has 0.92 times the energy that the table gives on average over all phases.
- Below 0.45 rad/s there are no waves. The stored curve still has up to 0.002 rad there, near the frequency of 0.32 rad/s at which the flap swings by itself. That here has up to 0.001 rad. These are effects of second order, in which the two programs differ.

Between 0.7 and 0.9 rad/s the stored angle has 3.4 times the energy that the table gives on average. That is chance, and not a mistake of either program: from 0.70 to 0.78 rad/s, where most of it is, the table gives 3.7 times the average as well once it has the known phases. In a run that is so short, about one sea in 70 has as much there.

The mechanism of the flap was also tested against its own table: in two regular waves of 5 cm, from two directions, its angle is within 0.1 % of the answer for that frequency.

## How it was tested

- The energy of a year for one body with a linear damper: in regular waves, the mean power of each state is within 0.01 % of the closed form. In irregular waves it agrees with the sum over the spectrum within the margin that is shown. The best damping for a year is within 0.3 % of that of a direct search over the closed form. The answer is the same text with 1, 2 and 7 threads. For the sphere of NEMOH with a damper, three states agree with the equation for each frequency within 0.5 %.
- The text of `waves moor`: a body on the matrix is pulled at rest as by the catenaries within 2 N, and one on the tables, 3.5 m away from there, within 60 N of 50 kN.
- Lines at rest against closed forms: a line that hardly stretches is the classical catenary within 1e-9, and the matrix of the three lines of the floating wind turbine OC3-Hywind agrees with the [published one](references.md#waves) within 0.2 %. The tension of a line of 20 pieces is within 0.1 % of the catenary when it is drawn out, and within 0.7 % with 40 pieces when it is loose.
- Lines that move: a hanging chain swings as the five first motions of a chain do, within 10 % of the largest swing with 30 pieces and 41 % with 10. A line that falls to the seabed loses what its drag, its damping and the seabed take, within 0.01 %. One line of OC3-Hywind whose upper end is led on a path of up to 8 m was compared with [MoorDyn](references.md#waves) 2.7.2: over 60 s the places of two masses agree within 4 cm, and the tensions, which go up to 2180 kN, within 14 kN.
- A body on a matrix keeps its energy within 1e-5 for 30 s, and one on a table moves as with the catenary itself within 3 cm in 10 s.

- The pressure on the real shape against closed forms: a ball at 25 heights within 0.2 % of its largest lift with 200 triangles, a block that tilts by up to 40 degrees within rounding, a cylinder within 0.1 %, and a small ball below waves in deep and shallow water within 0.1 % of the pressure's slope times its volume. A mesh of 14,400 triangles, made simpler to 120, 200 or 400, gives the same lift within 0.6 %. A ball that falls into water at rest and jumps out again keeps its energy within 1 % for 30 s.
- Two bodies from a file in a small wave from the side: all twelve motions follow the answer of the coupled linear equations for the frequency within 0.2 % of the largest one. The same holds for a pair of bodies whose twelve motions all act on each other, in waves of two frequencies, and for its decay without waves.

- The public examples of [WEC-Sim](references.md#waves) for a sphere, two cubes, the converter RM3 and the flap OSWEC were read from all programs that they have, by hand. Between 0.2 and 2 rad/s, all programs agree for the sphere within 2 % in added mass, 3 % in damping and 1.1 % in the wave force. For the cubes, WAMIT, Capytaine and NEMOH agree within 4.1 %, 6.1 % and 2.4 %. For RM3 they differ more, at narrow resonances and in how far the matrices are symmetric. The public files of Aqwa for the cubes, RM3 and OSWEC have values far from those of the others: the added mass of a cube in heave, for example, is negative in long waves. Only its file for the sphere confirms that reader.
- In the damping of the sphere and the force of the waves on it, two separate results, the [relation of Haskind](references.md#waves) holds at five frequencies from 0.02 to 3.4 rad/s: for WAMIT within 0.3 %, and for NEMOH within 2 %.
- Aqwa counts the angle of a force from the crest at the centre of mass, and the reader moves it to the origin. No public file has a body for which this matters, so only a text of our own tests it.
- The tests in the repository use files that Capytaine made for them, and the sphere of NEMOH. WAMIT and Aqwa are not free, so their layouts are tested with texts that the tests write.
- Files with bytes that were changed at random end in an error or in coefficients, never in a crash.
- Not tested: HDF5 files with other compression than gzip, which are refused, bodies turned about `z` in WAMIT, which are refused too, and seas compared with other programs.
