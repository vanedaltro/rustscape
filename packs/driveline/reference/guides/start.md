# Drivelines and vehicles

Parts for the way of the power from an engine to the road. They use the mechanical domains of the built-in library, so its inertias, dampers, sources and sensors fit everywhere.

```toml
[dependencies]
driveline = { version = "0.1", path = "../driveline" }
```

## Conventions

- Clutches and brakes lie between `R` and `C`. Their torque is positive if it acts from `R` to `C`, and their speed is that of `R` relative to `C`.
- Gears, belts and tyres have a fixed case that is not drawn. The torque at each port is positive if it acts on the part.
- `heat` is the power that a part loses. With `heat_port = true` it leaves the part at the port `H`, for example into a thermal mass.
- Defaults are typical values and not those of a product.

## Inertias

No part has an inertia of its own, except for the flexible shaft and the body of the vehicle. Put an inertia on each side of a clutch. Two inertias that a gear joins move as one; this is allowed.

## Gear shifts

[Clutches](../driveline.clutches.md#disk_clutch) either slip or stay locked, and change between both at an exact time. While one is locked, its two sides have the same speed without any creep. A shift is therefore two clutches of which one opens while the other one closes. [Timings](../driveline.controls.md#clutch_timing) can do that by a plan; any signal from 0 to 1 can take their place. If both clutches hold at the same time, they work against each other until one slips, as in a real gearbox.

## How it was checked

The tests in `crates/rustscape/tests/pack_driveline` compare every part with a closed form or a second calculation and check its energy. The energy lost in a shift agrees with the warming of the clutch plates. A car that accelerates from 0 to 100 km/h is compared with a calculation that finds the acceleration from the balance of forces in small steps.

## What is missing

Steering and side forces, tyres that need some length to build up their force, torque converters, synchronisers, turbochargers and exhaust.
