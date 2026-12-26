<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# fluid\_power 0.1.0

Valves, pumps, motors, cylinders and storage for hydraulics and pneumatics

Licence: MIT

## Guides

- [Hydraulics and pneumatics](guides/start.md)

## [fluid\_power.control](fluid_power.control.md)

| Name | Meaning |
| --- | --- |
| [`double_solenoid`](fluid_power.control.md#double_solenoid) | Two solenoids that move a spool from its middle |
| [`solenoid`](fluid_power.control.md#solenoid) | Solenoid that moves a spool against a spring |
| [`solenoid_coil`](fluid_power.control.md#solenoid_coil) | Coil with a plunger |
| [`spool`](fluid_power.control.md#spool) | Spool that follows a command |

## [fluid\_power.cylinders](fluid_power.cylinders.md)

| Name | Meaning |
| --- | --- |
| [`cushion`](fluid_power.cylinders.md#cushion) | Open share of the way out of a chamber whose piston comes near its end |
| [`cylinder`](fluid_power.cylinders.md#cylinder) | Cylinder with friction, leak and cushions |

## [fluid\_power.data\_sheets](fluid_power.data_sheets.md)

| Name | Meaning |
| --- | --- |
| [`accumulator_size`](fluid_power.data_sheets.md#accumulator_size) | Size of an accumulator from what it has to give |
| [`area_from_cv`](fluid_power.data_sheets.md#area_from_cv) | Area of an opening from its flow coefficient Cv |
| [`area_from_flow`](fluid_power.data_sheets.md#area_from_flow) | Area of an opening from one point of its curve |
| [`area_from_kv`](fluid_power.data_sheets.md#area_from_kv) | Area of an opening from its flow coefficient Kv |
| [`motor_losses`](fluid_power.data_sheets.md#motor_losses) | Losses of a hydraulic motor from the numbers of its data sheet |
| [`oil_viscosity`](fluid_power.data_sheets.md#oil_viscosity) | Viscosity of an oil at any temperature from those at 40 degC and 100 degC |
| [`pneumatic_flow`](fluid_power.data_sheets.md#pneumatic_flow) | Sonic conductance and critical pressure ratio from two flows |
| [`pump_losses`](fluid_power.data_sheets.md#pump_losses) | Losses of a pump from the numbers of its data sheet |
| [`solenoid_coil`](fluid_power.data_sheets.md#solenoid_coil) | Coil of a solenoid from the numbers of its data sheet |
| [`spool_dynamics`](fluid_power.data_sheets.md#spool_dynamics) | Dynamics of a spool from its frequency response |

## [fluid\_power.liquids](fluid_power.liquids.md)

| Name | Meaning |
| --- | --- |
| [`oil`](fluid_power.liquids.md#oil) | Hydraulic oil |
| [`specific_work`](fluid_power.liquids.md#specific_work) | Work that a mass of liquid can do |

## [fluid\_power.machines](fluid_power.machines.md)

| Name | Meaning |
| --- | --- |
| [`compensated_pump`](fluid_power.machines.md#compensated_pump) | Pump with a pressure compensator |
| [`losses`](fluid_power.machines.md#losses) | Leak and friction of a displacement machine |
| [`variable_motor`](fluid_power.machines.md#variable_motor) | Hydraulic motor with a variable displacement |
| [`variable_pump`](fluid_power.machines.md#variable_pump) | Pump with a variable displacement |

## [fluid\_power.pneumatics](fluid_power.pneumatics.md)

| Name | Meaning |
| --- | --- |
| [`check_valve`](fluid_power.pneumatics.md#check_valve) | Pneumatic check valve |
| [`cylinder`](fluid_power.pneumatics.md#cylinder) | Pneumatic cylinder with friction and cushions |
| [`ejector`](fluid_power.pneumatics.md#ejector) | Vacuum ejector |
| [`quick_exhaust`](fluid_power.pneumatics.md#quick_exhaust) | Quick exhaust valve |
| [`regulator`](fluid_power.pneumatics.md#regulator) | Pressure regulator with relief |
| [`sonic_flow`](fluid_power.pneumatics.md#sonic_flow) | Mass flow of air through a valve, positive from A to B |
| [`speed_controller`](fluid_power.pneumatics.md#speed_controller) | Pneumatic throttle with a check valve |
| [`throttle`](fluid_power.pneumatics.md#throttle) | Pneumatic throttle |
| [`valve_3_2`](fluid_power.pneumatics.md#valve_3_2) | Pneumatic valve with three ports and two positions |
| [`valve_5_2`](fluid_power.pneumatics.md#valve_5_2) | Pneumatic valve with five ports and two positions |

## [fluid\_power.storage](fluid_power.storage.md)

| Name | Meaning |
| --- | --- |
| [`accumulator`](fluid_power.storage.md#accumulator) | Accumulator charged with gas |
| [`filter`](fluid_power.storage.md#filter) | Filter with a bypass |
| [`rest`](fluid_power.storage.md#rest) | How far a volume is below zero, blended in over `soft` |
| [`tank`](fluid_power.storage.md#tank) | Tank with a level |

## [fluid\_power.systems](fluid_power.systems.md)

| Name | Meaning |
| --- | --- |
| [`clamping_cycle`](fluid_power.systems.md#clamping_cycle) | Pneumatic clamp |
| [`lifting_circuit`](fluid_power.systems.md#lifting_circuit) | Hydraulic circuit that lifts, holds and lowers a load |
| [`power_unit`](fluid_power.systems.md#power_unit) | Hydraulic power unit that warms up |

## [fluid\_power.thermal](fluid_power.thermal.md)

| Name | Meaning |
| --- | --- |
| [`oil`](fluid_power.thermal.md#oil) | Hydraulic oil that becomes thin as it warms up |
| [`tank`](fluid_power.thermal.md#tank) | Tank with a level, for thermal liquids |
| [`throttle`](fluid_power.thermal.md#throttle) | Adjustable throttle, for thermal liquids |
| [`valve_4_3`](fluid_power.thermal.md#valve_4_3) | Directional valve with four ports and three positions, for thermal liquids |
| [`variable_motor`](fluid_power.thermal.md#variable_motor) | Hydraulic motor with a variable displacement, for thermal liquids |
| [`variable_pump`](fluid_power.thermal.md#variable_pump) | Pump with a variable displacement, for thermal liquids |

## [fluid\_power.valves](fluid_power.valves.md)

| Name | Meaning |
| --- | --- |
| [`centre`](fluid_power.valves.md#centre) | What a valve with three positions joins in its middle position |
| [`check_valve`](fluid_power.valves.md#check_valve) | Tight check valve |
| [`counterbalance_valve`](fluid_power.valves.md#counterbalance_valve) | Counterbalance valve |
| [`flow_control_valve`](fluid_power.valves.md#flow_control_valve) | Flow control valve with pressure compensation |
| [`pilot_check_valve`](fluid_power.valves.md#pilot_check_valve) | Pilot-operated check valve |
| [`ramp`](fluid_power.valves.md#ramp) | x held between 0 and 1 |
| [`reducing_valve`](fluid_power.valves.md#reducing_valve) | Pressure reducing valve |
| [`relief_valve`](fluid_power.valves.md#relief_valve) | Relief valve with a moving poppet |
| [`sequence_valve`](fluid_power.valves.md#sequence_valve) | Sequence valve |
| [`soft_step`](fluid_power.valves.md#soft_step) | A smooth step from 0 at x = 0 to 1 at x = 1 |
| [`throttle`](fluid_power.valves.md#throttle) | Adjustable throttle |
| [`throttle_check_valve`](fluid_power.valves.md#throttle_check_valve) | Throttle with a check valve |
| [`valve_2_2`](fluid_power.valves.md#valve_2_2) | Directional valve with two ports and two positions |
| [`valve_3_2`](fluid_power.valves.md#valve_3_2) | Directional valve with three ports and two positions |
| [`valve_4_2`](fluid_power.valves.md#valve_4_2) | Directional valve with four ports and two positions |
| [`valve_4_3`](fluid_power.valves.md#valve_4_3) | Directional valve with four ports and three positions |

## [Examples](examples.md)

- [Charge an accumulator quickly](examples.md#charge-an-accumulator-quickly)
- [Clamp a workpiece with air](examples.md#clamp-a-workpiece-with-air)
- [Oil of a power unit whose cooling fails](examples.md#oil-of-a-power-unit-whose-cooling-fails)
- [A pilot opens a check valve](examples.md#a-pilot-opens-a-check-valve)
- [A motor with hot oil](examples.md#a-motor-with-hot-oil)
- [Pump and motor as a gear](examples.md#pump-and-motor-as-a-gear)
- [Lift a load, hold it and lower it](examples.md#lift-a-load-hold-it-and-lower-it)
- [Take the numbers of data sheets](examples.md#take-the-numbers-of-data-sheets)
- [Valves that keep pressures](examples.md#valves-that-keep-pressures)
- [Let a cylinder return quickly](examples.md#let-a-cylinder-return-quickly)
- [The same flow at any pressure](examples.md#the-same-flow-at-any-pressure)
- [Two solenoids move a cylinder](examples.md#two-solenoids-move-a-cylinder)
- [Suck a cup empty and keep it so](examples.md#suck-a-cup-empty-and-keep-it-so)
- [Oil of a power unit that warms up](examples.md#oil-of-a-power-unit-that-warms-up)
