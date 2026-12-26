# Drives and vehicles

Parts for the way of the power from a motor to its load: gears, clutches, couplings, belts, shafts and bearings, and loads from a fan to a car. They use the mechanical domains of the built-in library, so its inertias, dampers, sources and sensors fit everywhere.

```toml
[dependencies]
driveline = { version = "0.1", path = "../driveline" }
```

## Which part to take

| You want to | Take |
|---|---|
| Change speed and torque | [simple_gear](../driveline.gears.md#simple_gear), [planetary_gear](../driveline.gears.md#planetary_gear), [worm_gear](../driveline.gears.md#worm_gear), [harmonic_drive](../driveline.gears.md#harmonic_drive), [belt_drive](../driveline.belts.md#belt_drive), [toothed_belt](../driveline.belts.md#toothed_belt), [chain](../driveline.belts.md#chain) |
| Drive two wheels | [differential](../driveline.gears.md#differential) |
| Turn a rotation into a way | [lead_screw](../driveline.gears.md#lead_screw), [ball_screw](../driveline.gears.md#ball_screw), [winch](../driveline.loads.md#winch) |
| Connect and separate shafts | [disk_clutch](../driveline.clutches.md#disk_clutch), [cone_clutch](../driveline.clutches.md#cone_clutch), [centrifugal_clutch](../driveline.clutches.md#centrifugal_clutch), [dog_clutch](../driveline.clutches.md#dog_clutch), [freewheel](../driveline.clutches.md#freewheel) |
| Join shafts for good | [flexible_coupling](../driveline.couplings.md#flexible_coupling), [universal_joint](../driveline.couplings.md#universal_joint), [torque_converter](../driveline.couplings.md#torque_converter), [flexible_shaft](../driveline.shafts.md#flexible_shaft) |
| Add play, a store or friction | [backlash](../driveline.couplings.md#backlash), [flywheel](../driveline.shafts.md#flywheel), [rolling_bearing](../driveline.bearings.md#rolling_bearing) |
| Stop something | [disk_brake](../driveline.brakes.md#disk_brake), [band_brake](../driveline.brakes.md#band_brake) |
| Load a motor | [fan](../driveline.loads.md#fan), [pump](../driveline.loads.md#pump), [propeller](../driveline.loads.md#propeller), [conveyor](../driveline.loads.md#conveyor), [winch](../driveline.loads.md#winch) |
| Drive a car | [engine](../driveline.engines.md#engine), [tyre](../driveline.vehicles.md#tyre), [vehicle_body](../driveline.vehicles.md#vehicle_body) |

Two systems join them: [hoist](../driveline.systems.md#hoist) lifts a load with a worm gear that holds it without a brake, and [drone_arm](../driveline.systems.md#drone_arm) keeps an arm level with the thrust of a propeller.

## Conventions

- Clutches, brakes, bearings and couplings lie between `R` and `C`. Their torque is positive if it acts from `R` to `C`, and their speed is that of `R` relative to `C`.
- Gears, joints, belts and tyres have a fixed case that is not drawn. The torque at each port is positive if it acts on the part. Loads have their shaft at `A`.
- `heat` is the power that a part loses. With `heat_port = true` it leaves the part at the port `H`, for example into a thermal mass.
- Defaults are typical values and not those of a product.

## Inertias

No part has an inertia of its own, except for the flexible shaft, the flywheel, the conveyor, the body of the vehicle and the two systems. Put an inertia on each side of a clutch. Two inertias that a gear joins move as one; this is allowed.

## Gear shifts

[Clutches](../driveline.clutches.md#disk_clutch) either slip or stay locked, and change between both at an exact time. While one is locked, its two sides have the same speed without any creep. A shift is therefore two clutches of which one opens while the other one closes. [Timings](../driveline.controls.md#clutch_timing) can do that by a plan; any signal from 0 to 1 can take their place. If both clutches hold at the same time, they work against each other until one slips, as in a real gearbox.

## Gears that lock themselves

A worm gear or a screw locks itself if its angle of friction is larger than its lead angle. `teeth.surface` of a [worm_gear](../driveline.gears.md#worm_gear) and `thread.surface` of a [lead_screw](../driveline.gears.md#lead_screw) are 1 while they stand, and then they stand exactly, without creeping. A gear that locks only at rest, with `static_friction`, may go on turning once a shock has set it in motion.

A heavy wheel that drives such a gear while it still turns jams it. Between rigid parts this would need a torque without limit, and the run stops with `no-solution`, as it does if the motor starts such a wheel in the direction in which a load pulls. Real shafts give way: put a [flexible_coupling](../driveline.couplings.md#flexible_coupling) between the gear and the heavy wheel.

## Numbers from data sheets

The functions in `driveline.data_sheets` find parameters from the numbers that manufacturers give:

```matlab
parameters (Access = protected)
  [friction, static_friction] = driveline.data_sheets.worm_gear({4.5, 'deg'}, {20, 'deg'}, 0.6, 0.45);
end
components
  gear = driveline.gears.worm_gear(friction = friction, static_friction = static_friction);
end
```

| Function | From |
|---|---|
| [worm_gear](../driveline.data_sheets.md#worm_gear) | Efficiencies while running and starting |
| [screw](../driveline.data_sheets.md#screw) | Efficiencies in both directions, for lead and ball screws |
| [harmonic_drive](../driveline.data_sheets.md#harmonic_drive) | Twist at two torques, or two stiffnesses |
| [centrifugal_clutch](../driveline.data_sheets.md#centrifugal_clutch) | Torque at one speed |
| [flexible_coupling](../driveline.data_sheets.md#flexible_coupling) | Relative damping after DIN 740 |
| [torque_converter](../driveline.data_sheets.md#torque_converter) | K factor and torque ratio over the speed ratio |
| [propeller](../driveline.data_sheets.md#propeller) | Thrust and power at rest |

Numbers that contradict each other are refused with their names. No screw that needs 70 % of its work for friction can be turned by its nut, and no propeller needs less power than an ideal one. Fans, pumps and bearings take the numbers of a data sheet as parameters.

## Traps

- The losses of planetary gears, differentials, harmonic drives, joints, chains and winches fade out near rest, so a load creeps where real friction would hold it. A [simple_gear](../driveline.gears.md#simple_gear) does so too unless it has `friction = foundation.enum.friction_model.modechart`. The others have several shafts or work together with a spring, for which one mode chart is not enough; put a [rolling_bearing](../driveline.bearings.md#rolling_bearing) with friction at rest on their input.
- A dog clutch closes only when a tooth meets a gap. Shafts that stand tooth before tooth stay apart until one of them turns a little.
- A torque converter pushes while its turbine stands, so a car with a running engine creeps, as real ones do. At equal speeds it passes on nothing.
- The curves of a propeller depend on its shape. Those of the default suit propellers whose pitch is about half of the diameter.

## How it was checked

The tests in `crates/rustscape/tests/pack_driveline` compare every part with a closed form or a second calculation and check its energy. The energy lost in a shift agrees with the warming of the clutch plates. Parts that take their parameters from a data-sheet function are simulated and have the efficiencies and the twist of that data sheet. The friction of worms, screws, cones and bearings is compared with the formulas of textbooks in all directions of speed and load, the universal joint with the geometry of its cross, a pump with the point where its curve meets that of the pipe, and the hoist and the arm with the balance of their torques. A car that accelerates from 0 to 100 km/h is compared with a calculation that finds the acceleration from the balance of forces in small steps.

## What is missing

Steering and side forces, tyres that need some length to build up their force, turbochargers and exhaust. Friction of teeth that depends on speed, temperature or wear, the change of the speed of a chain from link to link, hysteresis of harmonic drives and couplings, moments that bend shafts, seals of bearings, the weight of the rope, a belt that stretches or slips on its pulley, and forces of a propeller in a wind from the side. No part was compared with a measurement of a real one.
