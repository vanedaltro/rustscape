<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# propulsion 0.1.0

Electric drives for aircraft, from the battery to the thrust

Licence: MIT

Uses: battery 0.1.0, driveline 0.1.0, electrical 0.1.0, electronics 0.1.0, vehicle 0.1.0

## Guides

- [Electric propulsion](guides/start.md)

## [propulsion.air](propulsion.air.md)

| Name | Meaning |
| --- | --- |
| [`air_source`](propulsion.air.md#air_source) | Where a propeller gets its air from |
| [`atmosphere`](propulsion.air.md#atmosphere) | Standard atmosphere |
| [`curve_axes`](propulsion.air.md#curve_axes) | What the coefficients of a propeller depend on |
| [`propeller`](propulsion.air.md#propeller) | Propeller in the air of a height |
| [`standard`](propulsion.air.md#standard) | Air at a height by the International Standard Atmosphere |

## [propulsion.batteries](propulsion.batteries.md)

| Name | Meaning |
| --- | --- |
| [`empty_level`](propulsion.batteries.md#empty_level) | State of charge at which a voltage is reached |
| [`polymer_cell`](propulsion.batteries.md#polymer_cell) | Lithium polymer cell for high currents |
| [`polymer_pack`](propulsion.batteries.md#polymer_pack) | Lithium polymer pack |
| [`resistance_over_temperature`](propulsion.batteries.md#resistance_over_temperature) | Resistance of a cell relative to that at 25 degC |
| [`separate_cells`](propulsion.batteries.md#separate_cells) | Lithium polymer pack with a model for each cell |

## [propulsion.controllers](propulsion.controllers.md)

| Name | Meaning |
| --- | --- |
| [`averaged_bridge`](propulsion.controllers.md#averaged_bridge) | Bridge with six steps for a motor with averages |
| [`detail`](propulsion.controllers.md#detail) | How closely a speed controller is modelled |
| [`edge_loss`](propulsion.controllers.md#edge_loss) | Losses of switching of a bridge with pulses |
| [`reason`](propulsion.controllers.md#reason) | Why a speed controller gives something else than the throttle asks for |
| [`sine_drive`](propulsion.controllers.md#sine_drive) | Speed controller with sine waves, and its motor |
| [`speed_controller`](propulsion.controllers.md#speed_controller) | Speed controller with six steps |

## [propulsion.motors](propulsion.motors.md)

| Name | Meaning |
| --- | --- |
| [`averaged_machine`](propulsion.motors.md#averaged_machine) | Brushless machine without commutation |
| [`brushless`](propulsion.motors.md#brushless) | Brushless motor for a propeller |
| [`commutation`](propulsion.motors.md#commutation) | What the change of the windings means for the averages of a brushless motor |
| [`data_sheet`](propulsion.motors.md#data_sheet) | Motor for a propeller from the numbers of its data sheet |
| [`detail`](propulsion.motors.md#detail) | How closely a motor is modelled |
| [`ending`](propulsion.motors.md#ending) | Current of a winding that is switched off |
| [`running_losses`](propulsion.motors.md#running_losses) | Losses of a motor that turns |

## [Examples](examples.md)

- [A pack at 20 times its capacity](examples.md#a-pack-at-20-times-its-capacity)
- [A cold cell under load](examples.md#a-cold-cell-under-load)
- [One weak cell in a pack](examples.md#one-weak-cell-in-a-pack)
- [Full throttle from rest](examples.md#full-throttle-from-rest)
- [Sine waves between battery and propeller](examples.md#sine-waves-between-battery-and-propeller)
- [Battery, controller, motor and propeller](examples.md#battery-controller-motor-and-propeller)
- [Motor that warms up under its propeller](examples.md#motor-that-warms-up-under-its-propeller)
- [The same propeller at sea level and at 3000 m](examples.md#the-same-propeller-at-sea-level-and-at-3000-m)
- [A propeller that brakes an aircraft in a dive](examples.md#a-propeller-that-brakes-an-aircraft-in-a-dive)
