# Design

## Context

A solver for potential flow gives, for each frequency, the added mass `A`, the damping `B` and the wave force of a body. In time, the water pushes back with `A_inf` times the acceleration and with a memory of past speeds, the convolution of Cummins (1962). WEC-Sim is the open reference for this.

## Goals / Non-Goals

**Goals:**

- One model from the wave to the grid, in text, in the editor and in every language.
- Results that agree with WEC-Sim where both make the same assumptions, and that name these assumptions.

**Non-Goals:**

- Computing the coefficients from a shape. Capytaine, NEMOH and others do this.
- Breaking waves, slamming, and other flows that need the full equations of fluids.
- For now: floating wind turbines, oscillating water columns, flexible bodies, forces of second order.

## Result of the trial

A sphere of 10 m that moves only up and down, with the coefficients of NEMOH from the examples of WEC-Sim, was written in Scape with the engine as it is.

| Compared with | Largest difference |
|---|---|
| Exact answer for regular waves, 0.5 to 2.5 rad/s, with and without a power take-off | 0.5 percent |
| Exact linear answer for free decay, memory with 4 states | 0.6 percent of the drop |
| The same with 2 states | 4.5 percent of the drop |
| Linear model of Kramer and others (Energies 2021, 14, 269), drop of 0.1 diameters | 0.5 percent of the drop |
| Their measurement, drop of 0.1 diameters | 5.4 percent of the drop |
| Their measurement, drop of 0.5 diameters | 35 percent of the drop |

What it teaches:

- Ordinary equations are good enough for the memory, and 4 states suffice here.
- The coefficients had four narrow bands with false values, known as irregular frequencies of the solver, some with a damping below zero. Fits with 6 states followed them and had almost no damping. They must be found before a fit.
- The fit gave out a little energy at high frequencies: its damping went to -0.13 percent of the largest one. A fit has to be made passive.
- For large motions the linear theory is wrong, whoever computes it. A sphere that is dropped from half a diameter needs at least the buoyancy of its real shape.

## Result of the comparison with WEC-Sim

RM3 in heave, against stored runs of WEC-Sim. The largest difference at any time, as a part of the largest value:

| Case | Float | Spar | Force of the power take-off |
|---|---|---|---|
| Regular wave | 0.67 percent | 1.32 percent | 0.79 percent |
| Regular wave, convolution | 0.45 percent | 1.11 percent | 0.60 percent |
| Irregular sea, convolution | 0.82 percent | 0.93 percent | not computed again |
| Regular wave, states of WEC-Sim | 0.17 percent | 0.83 percent | 0.28 percent |
| Irregular sea, states of WEC-Sim | 0.57 percent | 0.73 percent | not computed again |

- The phases of the irregular sea come from a run in WEC-Sim_Applications (commit `d53d4d4`) that stores 500 of them for the same seed. So nothing is fitted; an earlier comparison had fitted them to the float.
- The force is not stored either. It is the damping times the relative velocity from the stored positions.
- With the usual memory of this project, the float is 2.8 and 3.4 percent away from the two cases with states. The cause is the fit with two states in `rm3.h5`, whose added mass is 7 percent too large at the frequency of the wave.
- These cases leave out the forces between the bodies. With them, the spar moves about a third more.
- What is left, up to 1.3 percent at the spar, is not traced to a cause.
- OSWEC agrees within 2.0 percent of its largest angle between 0.47 and 0.72 rad/s. Above 0.81 rad/s its phases are not known, so nothing can be said there. Its flap agrees with the frequency domain within 0.1 percent.
- The drift of RM3 against the waves was a mistake of this project: the memory of the water turned with the tilt and the heading of a body, and the force of the waves did not. The float now drifts 3 m instead of 62 m in 100 s with a soft start of 50 s. Without a soft start it still goes 45 m, from the kick at the start.
- RM3 in all six motions has no reference to compare with, since the stored runs have heave only.

With the pressure on the real shape, the sphere that is dropped from half a diameter is 14 percent of the drop away from the measurement, instead of 35 percent. Waves that the body makes, and its added mass, stay linear. A free body in a sea then drifts much too far, 35 m to 50 m in 100 s for the float of RM3, depending on the phases of the waves, because the second-order force of the scattered waves is missing. Such a body needs a mooring.

## Decisions

- **Water is in the larger engine of the pages,** behind the feature `water`, which a model loads by itself. New parts go into the list `Kept`; see "The engines of the pages" in `docs/architecture.md`.
- **The lift acts on the vertical line through the centre of mass,** also when a file takes its moments about a point beside the body.
- **Morison elements follow their formula,** with the acceleration only, so they have none of the terms of Kirchhoff. In a current, `added_mass` still counts the speed against the ground.
- **The size of a body** from a file is an estimate, and called so: the smaller of height and width of a round body with straight sides that floats half under water.

- **Added mass belongs to the inertia.** `A_inf` is a full matrix of 6 by 6 for each body and couples bodies. It is added to the equations of motion, not applied as a force that depends on the acceleration.
- **The added mass turns with the body.** Its matrix is constant in a frame on the body, and the equations have the velocity terms of Kirchhoff, also between bodies, so energy and momentum of the whole are kept. The pages of WEC-Sim name no such terms, so results can differ for fast or large turns. They leave a mean speed of about 0.05 m/s for the float of RM3, and a slow turning of long bodies in waves from the side. A level added mass would remove both and give up the exact momentum; it stays as it is until a comparison shows that this matters.
- **The weight counts once.** Programs for potential flow put a part of the weight into the stiffness against roll and pitch. Here gravity pulls at the body, so an importer places the buoyancy at the centre of mass, or corrects roll and pitch. A rest position that is not upright is refused.
- **A place that a file does not state is asked for.** Moments and forces between directions depend on it. The importer never takes the origin instead.
- **The memory keeps level axes.** It never tilts with a body. In waves it also keeps the heading of rest, as the force of the waves does; in calm water it follows the heading.
- **Nothing counts twice.** A body with `pressure` cannot also have a linear lift or stiffness, and the part of the undisturbed wave is taken off the forces of the table.
- **The best damping** holds for an ideal damper within 1 percent. The controller of a real converter acts like a small mass, 1.6 t with the usual values, and moves the optimum by up to 1.6 percent.
- **Memory as states.** A fit in the time domain gives a linear system, made passive. Its error against the table is reported, and the number of states follows from the wanted error. A convolution is kept in the tests as the reference.
- **Check first.** An importer reports false bands, damping below zero, tables that end too early and matrices that are not symmetric. It repairs nothing without being told.
- **Waves are data of the model.** Phases come from a seed that is stored, so a sea can be repeated in every language to the last bit.
- **Formats.** The HDF5 files of WEC-Sim come first. A reader in Rust without a library in C is needed for the browser; which one is decided in 2.3.
- **The reference for RM3 and OSWEC** are the files of WEC-Sim's own cases, `rm3.h5` and `oswec.h5`. Tables of different programs differ by more than 2 percent near narrow resonances, and the public files of Aqwa for these devices are far from all others, for a reason that is not known. The reader for Aqwa is confirmed for one body at the origin only.
- **RM3 is the first complete device,** a float on a spar with a plate. OSWEC, a flap with a hinge, is the second.

**Seas of a site.** The sea of a body that `rustscape waves write` made consists of public parameters, which the study of a site replaces together. Directions say where the waves go. Regular waves with the significant height carry twice the energy of the sea, so they serve to compare designs and not to compute the energy of a year. The feature `site` stays out of the engines of the pages.

**Slopes at a limit.** Where a controller leaves its limit, the slope of a state by a parameter has a kink. Errors of slopes do not count in steps that are not longer than the tolerance for the time of events, since otherwise a search never ends there.

**The sea in pictures.** A view gets the list of waves and adds them up itself, so the surface is right at every time without data for each moment. The drawn sea is that of the place where a body is, while the forces use the place where it rests. Mooring lines use the points that a run records.

## Risks / Trade-offs

- The mass matrix of mechanisms assumes rigid bodies in many places. The change there is the largest risk and gets its own tests with closed forms.
- Long irregular runs with many wave components can be slow. The forces are sums of sines, which can be computed together.
- Linear theory invites wrong trust. Results say how far a body moved compared with its size, and warn when this is large.
