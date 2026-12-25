<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline 0.1.0

Gears, clutches, couplings, belts, shafts, bearings, loads, engines and vehicles

Licence: MIT

## Guides

- [Drives and vehicles](guides/start.md)

## [driveline.bearings](driveline.bearings.md)

| Name | Meaning |
| --- | --- |
| [`oil_viscosity`](driveline.bearings.md#oil_viscosity) | Viscosity of an oil or grease while the temperature changes |
| [`rolling_bearing`](driveline.bearings.md#rolling_bearing) | Friction of a rolling bearing |

## [driveline.belts](driveline.belts.md)

| Name | Meaning |
| --- | --- |
| [`belt_drive`](driveline.belts.md#belt_drive) | Belt drive |
| [`chain`](driveline.belts.md#chain) | Roller chain |
| [`toothed_belt`](driveline.belts.md#toothed_belt) | Toothed belt |

## [driveline.brakes](driveline.brakes.md)

| Name | Meaning |
| --- | --- |
| [`band_brake`](driveline.brakes.md#band_brake) | Band brake |
| [`disk_brake`](driveline.brakes.md#disk_brake) | Disk brake |

## [driveline.clutches](driveline.clutches.md)

| Name | Meaning |
| --- | --- |
| [`centrifugal_clutch`](driveline.clutches.md#centrifugal_clutch) | Centrifugal clutch |
| [`cone_clutch`](driveline.clutches.md#cone_clutch) | Cone clutch |
| [`disk_clutch`](driveline.clutches.md#disk_clutch) | Disk clutch |
| [`dog_clutch`](driveline.clutches.md#dog_clutch) | Dog clutch |
| [`freewheel`](driveline.clutches.md#freewheel) | Freewheel |

## [driveline](driveline.md)

| Name | Meaning |
| --- | --- |
| [`contact`](driveline.md#contact) | Two parts with play that touch on either side |

## [driveline.controls](driveline.controls.md)

| Name | Meaning |
| --- | --- |
| [`clutch_timing`](driveline.controls.md#clutch_timing) | Timing of a clutch |

## [driveline.couplings](driveline.couplings.md)

| Name | Meaning |
| --- | --- |
| [`backlash`](driveline.couplings.md#backlash) | Play between two shafts |
| [`flexible_coupling`](driveline.couplings.md#flexible_coupling) | Flexible coupling |
| [`torque_converter`](driveline.couplings.md#torque_converter) | Torque converter |
| [`universal_joint`](driveline.couplings.md#universal_joint) | Universal joint |

## [driveline.data\_sheets](driveline.data_sheets.md)

| Name | Meaning |
| --- | --- |
| [`centrifugal_clutch`](driveline.data_sheets.md#centrifugal_clutch) | Mass of the shoes of a centrifugal clutch from its data sheet |
| [`flexible_coupling`](driveline.data_sheets.md#flexible_coupling) | Damping of a flexible coupling from its data sheet |
| [`harmonic_drive`](driveline.data_sheets.md#harmonic_drive) | Spring of a harmonic drive from two points of its data sheet |
| [`propeller`](driveline.data_sheets.md#propeller) | Curves of a propeller from a test at rest |
| [`screw`](driveline.data_sheets.md#screw) | Friction of a screw from the efficiencies of its data sheet |
| [`torque_converter`](driveline.data_sheets.md#torque_converter) | Curves of a torque converter from its data sheet |
| [`worm_gear`](driveline.data_sheets.md#worm_gear) | Friction of a worm gear from the efficiencies of its data sheet |

## [driveline.engines](driveline.engines.md)

| Name | Meaning |
| --- | --- |
| [`engine`](driveline.engines.md#engine) | Combustion engine with maps |

## [driveline](driveline.md)

| Name | Meaning |
| --- | --- |
| [`excess`](driveline.md#excess) | Largest value of x \* y - z along curves with straight lines |

## [driveline.gears](driveline.gears.md)

| Name | Meaning |
| --- | --- |
| [`ball_screw`](driveline.gears.md#ball_screw) | Ball screw |
| [`differential`](driveline.gears.md#differential) | Differential |
| [`harmonic_drive`](driveline.gears.md#harmonic_drive) | Harmonic drive |
| [`lead_screw`](driveline.gears.md#lead_screw) | Lead screw |
| [`mesh_loss`](driveline.gears.md#mesh_loss) | Torque that a pair of teeth loses |
| [`planetary_gear`](driveline.gears.md#planetary_gear) | Planetary gear set |
| [`simple_gear`](driveline.gears.md#simple_gear) | Gear pair with losses |
| [`worm_gear`](driveline.gears.md#worm_gear) | Worm gear |

## [driveline.loads](driveline.loads.md)

| Name | Meaning |
| --- | --- |
| [`conveyor`](driveline.loads.md#conveyor) | Belt conveyor |
| [`fan`](driveline.loads.md#fan) | Fan |
| [`propeller`](driveline.loads.md#propeller) | Propeller |
| [`pump`](driveline.loads.md#pump) | Centrifugal pump |
| [`winch`](driveline.loads.md#winch) | Winch with rope |

## [driveline.shafts](driveline.shafts.md)

| Name | Meaning |
| --- | --- |
| [`flexible_shaft`](driveline.shafts.md#flexible_shaft) | Flexible shaft |
| [`flywheel`](driveline.shafts.md#flywheel) | Flywheel |

## [driveline.systems](driveline.systems.md)

| Name | Meaning |
| --- | --- |
| [`drone_arm`](driveline.systems.md#drone_arm) | Arm of a drone on a test stand |
| [`hoist`](driveline.systems.md#hoist) | Hoist with a worm gear |

## [driveline.vehicles](driveline.vehicles.md)

| Name | Meaning |
| --- | --- |
| [`tyre`](driveline.vehicles.md#tyre) | Tyre |
| [`vehicle_body`](driveline.vehicles.md#vehicle_body) | Body of a vehicle |

## [Examples](examples.md)

- [A V-belt and a toothed belt](examples.md#a-v-belt-and-a-toothed-belt)
- [A disk brake that stops a flywheel](examples.md#a-disk-brake-that-stops-a-flywheel)
- [A car that accelerates from 0 to 100 km/h](examples.md#a-car-that-accelerates-from-0-to-100-kmh)
- [A shaft between two universal joints](examples.md#a-shaft-between-two-universal-joints)
- [A chain drive with a coupling and worn teeth](examples.md#a-chain-drive-with-a-coupling-and-worn-teeth)
- [A clutch that starts a machine](examples.md#a-clutch-that-starts-a-machine)
- [A torque converter with the turbine held](examples.md#a-torque-converter-with-the-turbine-held)
- [A drone arm that lifts itself level](examples.md#a-drone-arm-that-lifts-itself-level)
- [A clutch that closes by itself](examples.md#a-clutch-that-closes-by-itself)
- [A fan and a pump at their motors](examples.md#a-fan-and-a-pump-at-their-motors)
- [A flywheel that its bearings stop](examples.md#a-flywheel-that-its-bearings-stop)
- [A gear shift with two clutches](examples.md#a-gear-shift-with-two-clutches)
- [A conveyor that lifts gravel](examples.md#a-conveyor-that-lifts-gravel)
- [A hoist that holds its load without a brake](examples.md#a-hoist-that-holds-its-load-without-a-brake)
- [A freewheel that lets a wheel run ahead](examples.md#a-freewheel-that-lets-a-wheel-run-ahead)
- [A planetary gear with its ring held](examples.md#a-planetary-gear-with-its-ring-held)
- [A robot joint with a harmonic drive](examples.md#a-robot-joint-with-a-harmonic-drive)
- [A lead screw and a ball screw with a load](examples.md#a-lead-screw-and-a-ball-screw-with-a-load)
- [A cone clutch that lets a dog clutch close](examples.md#a-cone-clutch-that-lets-a-dog-clutch-close)
- [A steel shaft that twists](examples.md#a-steel-shaft-that-twists)
- [An open and a limited-slip differential](examples.md#an-open-and-a-limited-slip-differential)
