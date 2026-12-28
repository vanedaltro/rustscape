# Springs, linkages, ropes and guides

Parts for machines that move along a line or around a fixed axis: springs that begin to move only above a load, dampers and mounts, cranks and cams, ropes that become slack, and stops. They use the mechanical domains of the built-in library, so its masses, sources and sensors fit everywhere, and so do the parts of the packages driveline and fluid_power.

```toml
[dependencies]
mechanics = { version = "0.1", path = "../mechanics" }
```

## Which part to take

| You want to | Take |
|---|---|
| Push back with a force that grows | [coil_spring](../mechanics.springs.md#coil_spring), [disc_spring](../mechanics.springs.md#disc_spring), [leaf_spring](../mechanics.springs.md#leaf_spring), or [curve_spring](../mechanics.springs.md#curve_spring) with measured points |
| Push or pull with an almost constant force | [gas_spring](../mechanics.springs.md#gas_spring), [constant_force_spring](../mechanics.springs.md#constant_force_spring) |
| Give way only above a load | [preloaded_spring](../mechanics.springs.md#preloaded_spring) |
| Calm a motion | [shock_absorber](../mechanics.dampers.md#shock_absorber), [rubber_mount](../mechanics.mounts.md#rubber_mount), [tuned_damper](../mechanics.mounts.md#tuned_damper) |
| Turn a rotation into a way and back | [slider_crank](../mechanics.linkages.md#slider_crank), [scotch_yoke](../mechanics.linkages.md#scotch_yoke), [cam](../mechanics.linkages.md#cam) |
| Swing, or turn unevenly | [four_bar](../mechanics.linkages.md#four_bar) |
| Press or clamp with a large force | [toggle](../mechanics.linkages.md#toggle) |
| Go on in steps, or in one direction only | [geneva](../mechanics.linkages.md#geneva), [ratchet](../mechanics.linkages.md#ratchet) |
| Pull with a rope | [rope](../mechanics.ropes.md#rope), [pulley_block](../mechanics.ropes.md#pulley_block), [capstan](../mechanics.ropes.md#capstan), [counterweight](../mechanics.ropes.md#counterweight) |
| Guide something and catch it | [linear_guide](../mechanics.guides.md#linear_guide), [damped_stop](../mechanics.guides.md#damped_stop) |

The [press](../mechanics.systems.md#press) joins most of them: a flywheel drives a ram with a crank, a Geneva drive turns the table to the next workpiece, and a cam pushes the finished one out.

Gears, clutches, belts, screws, winches and brakes are in the package driveline, and mechanisms in space in the three-dimensional mechanics.

## Conventions

- Springs, dampers, mounts, guides and stops lie between `R` and `C`. Their way `x` grows while `R` moves toward `C`, so pressing a spring together is positive. Their force is positive if it acts from `R` to `C`.
- A rope pulls if `R` moves away from its other end; its `x` is its stretch.
- Linkages have a shaft `S`, a slide `P`, and a frame `G` that takes the force of the slide. Connect `G` to the reference, or to a mass if the machine may shake. Forces and torques are positive if they act on the slide or on the shaft.
- `heat` is the power that a part loses. With `heat_port = true` it leaves the part at the port `H`.
- Defaults are typical values and not those of a product.

## Dead points

A linkage passes on all power at each moment. Where a crank and its rod lie in one line, the slide has no speed and no force on it turns the crank. Only something that turns on the shaft carries it through: put an inertia on `S`, such as a flywheel, `driveline.shafts.flywheel`.

An inertia on the shaft and a mass on the slide move as one, so only one of their speeds can be chosen for the start. Set the other one free with `v.priority = priority.low`, or there is a warning.

## Numbers from data sheets

The functions in `mechanics.data_sheets` find parameters from the numbers that data sheets and drawings give, and refuse a spring whose wire would break:

```matlab
parameters (Access = private)
  [frequency, damping] = mechanics.data_sheets.tuned_damper({100, 'kg'}, {10, 'Hz'}, {5, 'kg'});
end
components
  small = mechanics.mounts.tuned_damper(mass = {5, 'kg'}, frequency = frequency, damping = damping);
end
```

| Function | From |
|---|---|
| [coil_spring](../mechanics.data_sheets.md#coil_spring) | Wire, diameter, turns and the largest load; gives rate, stress and solid length |
| [torsion_spring](../mechanics.data_sheets.md#torsion_spring) | The same for a spring that is twisted; its rate fits a rotational spring of the library |
| [gas_spring](../mechanics.data_sheets.md#gas_spring) | Forces at both ends of the way |
| [rubber_mount](../mechanics.data_sheets.md#rubber_mount) | Static and dynamic stiffness, and the loss factor at a frequency |
| [tuned_damper](../mechanics.data_sheets.md#tuned_damper) | Mass and natural frequency of the machine; gives the best frequency and damping |
| [damped_stop](../mechanics.data_sheets.md#damped_stop) | Mass, speed and way; gives the damping for an even force |

## Traps

- [Preloaded springs](../mechanics.springs.md#preloaded_spring) and [gas springs](../mechanics.springs.md#gas_spring) have rigid stops and need a mass on one side. If a linkage without anything elastic also fixes the way, stop and linkage must not meet: leave some way free, or take the elastic stops.
- A [linear_guide](../mechanics.guides.md#linear_guide) holds exactly while it stands. A crank that starts exactly at its dead point cannot start against it. Begin a little beside it, or take `model = foundation.enum.friction_model.smooth`.
- A [capstan](../mechanics.ropes.md#capstan) needs a [rope](../mechanics.ropes.md#rope) at both ends, because only these know that a rope cannot push.
- The losses of a [pulley_block](../mechanics.ropes.md#pulley_block) fade out near rest, so there a load needs the same force as without friction.
- A [cam](../mechanics.linkages.md#cam) that turns too fast loses its follower. That is real, but a follower that bounces makes the run slow.
- The stress of springs is a number for a warning, not a proof of strength. It says nothing about how many times a spring can be loaded, or whether a long one buckles.

## How it was checked

The tests in `crates/rustscape/tests/pack_mechanics` compare every part with a closed form or a second calculation, and check its energy. Linkages are compared with circles that meet and with the balance of energy through several dead points, a leaf spring with the bending of the beams that it is made of, a machine with a tuned damper with the solution of Den Hartog at eight frequencies, a cam with the speed at which its follower must lift off, and a rope on a drum with the ratio of Euler in both directions. Each kind of part was also broken on purpose to see that a test fails.

## What is missing

Springs that swing by themselves, buckle or tire, and disc springs with ground ends. Play, friction and mass in the joints of linkages, and links that bend. The side force of rods and cams on their guides, and guides that jam. Ropes with weight or that wear, and sheaves with inertia. Stops whose oil becomes warm. No part was compared with a measurement of a real one.
