<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# propulsion 0.1.0

Electric drives for aircraft, from the battery to the thrust

Licence: MIT

Uses: battery 0.1.0, driveline 0.1.0, electrical 0.1.0, electronics 0.1.0, vehicle 0.1.0

## Guides

- [Simple models for flight simulators](guides/simple-models.md)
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

## [propulsion.drives](propulsion.drives.md)

| Name | Meaning |
| --- | --- |
| [`aeroplane`](propulsion.drives.md#aeroplane) | Drive of an aeroplane |
| [`goal`](propulsion.drives.md#goal) | What a drive follows |
| [`propeller_drive`](propulsion.drives.md#propeller_drive) | Drive from the battery to the thrust |
| [`quadcopter`](propulsion.drives.md#quadcopter) | Drives of a quadcopter |
| [`signed_root`](propulsion.drives.md#signed_root) | Root with the sign of its argument |
| [`vtol`](propulsion.drives.md#vtol) | Drives of an aircraft that takes off vertically |

## [propulsion.flights](propulsion.flights.md)

| Name | Meaning |
| --- | --- |
| [`flight`](propulsion.flights.md#flight) | Flight from a table |
| [`vtol_flight`](propulsion.flights.md#vtol_flight) | Flight of an aircraft with drives for lifting and for cruise, from a table |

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

## [propulsion.simple](propulsion.simple.md)

| Name | Meaning |
| --- | --- |
| [`battery`](propulsion.simple.md#battery) | Battery of a flight simulator |
| [`motor`](propulsion.simple.md#motor) | Motor and controller of a flight simulator |

## [propulsion.tables](propulsion.tables.md)

| Name | Meaning |
| --- | --- |
| [`held`](propulsion.tables.md#held) | Each point of a list several times |
| [`holding`](propulsion.tables.md#holding) | Times at which points of a table begin and end |
| [`load_pulses`](propulsion.tables.md#load_pulses) | Current that discharges a battery in pulses |
| [`motor_points`](propulsion.tables.md#motor_points) | Points for the map of a motor |
| [`propeller_stand`](propulsion.tables.md#propeller_stand) | Stand that measures a propeller |

## [Examples](examples.md)

- [A pack at 20 times its capacity](examples.md#a-pack-at-20-times-its-capacity)
- [A cold cell under load](examples.md#a-cold-cell-under-load)
- [One weak cell in a pack](examples.md#one-weak-cell-in-a-pack)
- [Full throttle from rest](examples.md#full-throttle-from-rest)
- [Sine waves between battery and propeller](examples.md#sine-waves-between-battery-and-propeller)
- [Battery, controller, motor and propeller](examples.md#battery-controller-motor-and-propeller)
- [A motor loses one of its three phases](examples.md#a-motor-loses-one-of-its-three-phases)
- [One of four drives fails](examples.md#one-of-four-drives-fails)
- [One weak cell ends the flight](examples.md#one-weak-cell-ends-the-flight)
- [Twenty minutes with an aeroplane](examples.md#twenty-minutes-with-an-aeroplane)
- [Twenty minutes with a quadcopter](examples.md#twenty-minutes-with-a-quadcopter)
- [A quadcopter that is asked for too much](examples.md#a-quadcopter-that-is-asked-for-too-much)
- [Hovering in thin air](examples.md#hovering-in-thin-air)
- [Half an hour to compare two simulators](examples.md#half-an-hour-to-compare-two-simulators)
- [From a vertical start to cruise and back](examples.md#from-a-vertical-start-to-cruise-and-back)
- [Motor that warms up under its propeller](examples.md#motor-that-warms-up-under-its-propeller)
- [The same propeller at sea level and at 3000 m](examples.md#the-same-propeller-at-sea-level-and-at-3000-m)
- [A propeller that brakes an aircraft in a dive](examples.md#a-propeller-that-brakes-an-aircraft-in-a-dive)
- [Simple battery with the current of a table](examples.md#simple-battery-with-the-current-of-a-table)
- [Simple motor at the points of a table](examples.md#simple-motor-at-the-points-of-a-table)
- [Discharge of a pack with two currents](examples.md#discharge-of-a-pack-with-two-currents)
- [Map of a motor with its controller](examples.md#map-of-a-motor-with-its-controller)
- [Coefficients of a propeller as a table](examples.md#coefficients-of-a-propeller-as-a-table)
