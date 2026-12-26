# Hydraulics and pneumatics

Valves, pumps, motors, cylinders and storage for oil and compressed air. Most parameters are the numbers of a data sheet.

```toml
[dependencies]
fluid_power = { version = "0.1", path = "../fluid_power" }
```

The package needs no other package. It uses the fluid networks of the library, so its parts join with the pipes, chambers, sources and sensors there.

## Which part to take

| You want to | Take |
|---|---|
| Steer a hydraulic cylinder or motor | [valve_4_3](../fluid_power.valves.md#valve_4_3) with one of five [middle positions](../fluid_power.valves.md#centre), [valve_4_2](../fluid_power.valves.md#valve_4_2), [valve_3_2](../fluid_power.valves.md#valve_3_2), [valve_2_2](../fluid_power.valves.md#valve_2_2) |
| Move the spool of a valve | [spool](../fluid_power.control.md#spool) for a proportional valve, [solenoid](../fluid_power.control.md#solenoid) and [double_solenoid](../fluid_power.control.md#double_solenoid) for switching ones |
| Limit or lower a pressure | [relief_valve](../fluid_power.valves.md#relief_valve), [reducing_valve](../fluid_power.valves.md#reducing_valve), [sequence_valve](../fluid_power.valves.md#sequence_valve) |
| Hold a load | [pilot_check_valve](../fluid_power.valves.md#pilot_check_valve), [counterbalance_valve](../fluid_power.valves.md#counterbalance_valve) |
| Set a flow | [throttle](../fluid_power.valves.md#throttle), [flow_control_valve](../fluid_power.valves.md#flow_control_valve), [throttle_check_valve](../fluid_power.valves.md#throttle_check_valve), [check_valve](../fluid_power.valves.md#check_valve) |
| Turn a shaft into flow, or flow into a shaft | [variable_pump](../fluid_power.machines.md#variable_pump), [compensated_pump](../fluid_power.machines.md#compensated_pump), [variable_motor](../fluid_power.machines.md#variable_motor) |
| Move something straight | [cylinder](../fluid_power.cylinders.md#cylinder), or [cylinder](../fluid_power.pneumatics.md#cylinder) for air |
| Store oil, or clean it | [accumulator](../fluid_power.storage.md#accumulator), [tank](../fluid_power.storage.md#tank), [filter](../fluid_power.storage.md#filter) |
| Let the oil become warm | [oil](../fluid_power.thermal.md#oil), [variable_pump](../fluid_power.thermal.md#variable_pump), [variable_motor](../fluid_power.thermal.md#variable_motor), [valve_4_3](../fluid_power.thermal.md#valve_4_3), [throttle](../fluid_power.thermal.md#throttle), [tank](../fluid_power.thermal.md#tank) |
| Steer compressed air | [valve_5_2](../fluid_power.pneumatics.md#valve_5_2), [valve_3_2](../fluid_power.pneumatics.md#valve_3_2), [regulator](../fluid_power.pneumatics.md#regulator), [speed_controller](../fluid_power.pneumatics.md#speed_controller), [quick_exhaust](../fluid_power.pneumatics.md#quick_exhaust) |
| Make a vacuum | [ejector](../fluid_power.pneumatics.md#ejector) |

Three systems join them: [lifting_circuit](../fluid_power.systems.md#lifting_circuit) lifts, holds and lowers a load, [clamping_cycle](../fluid_power.systems.md#clamping_cycle) presses on a workpiece with air, and [power_unit](../fluid_power.systems.md#power_unit) warms its oil.

## Conventions

- The pressure of a port is absolute. Settings such as `p_set` are differences, for example above the tank.
- Connect [oil](../fluid_power.liquids.md#oil) to a hydraulic network. Without it, the network contains water.
- `s` is the position of a spool or throttle. Valves with two positions take 0 at rest and 1 when switched, and those with three take -1, 0 and 1. In between, the edges open in proportion.
- Pneumatic valves use the sonic conductance and the critical pressure ratio of ISO 6358. Flows in data sheets are volumes of air at 1 bar and 20 °C.
- Defaults are typical values and not those of a product.

## Energy

The isothermal domain has no temperature. What a hydraulic part takes out of the oil therefore leaves the network, and its output `heat` says how much it is. It counts the work that the oil could have done on its way to the pressure of the air, so the losses of a circuit add up with the work of the pump also when the oil is compressed. Take the parts in `fluid_power.thermal` if the oil itself shall become warm. In pneumatic parts, the gas keeps its enthalpy.

## Numbers from data sheets

The functions in `fluid_power.data_sheets` find parameters from the numbers that manufacturers give:

```matlab
parameters (Access = protected)
  area = fluid_power.data_sheets.area_from_kv(1.5, 0.64, {1e-3, 'm^2'});
  [C, b] = fluid_power.data_sheets.pneumatic_flow({700, 'l/min'}, {7, 'bar'}, {500, 'l/min'}, {7, 'bar'}, {5.6, 'bar'});
end
```

There are functions for the opening of a valve from [Kv](../fluid_power.data_sheets.md#area_from_kv), [Cv](../fluid_power.data_sheets.md#area_from_cv) or [one flow](../fluid_power.data_sheets.md#area_from_flow), the [losses of pumps](../fluid_power.data_sheets.md#pump_losses) and [motors](../fluid_power.data_sheets.md#motor_losses), the [viscosity of an oil](../fluid_power.data_sheets.md#oil_viscosity), the [size of an accumulator](../fluid_power.data_sheets.md#accumulator_size), the [frequency response of a spool](../fluid_power.data_sheets.md#spool_dynamics), the [forces of a solenoid](../fluid_power.data_sheets.md#solenoid_coil) and [pneumatic flows](../fluid_power.data_sheets.md#pneumatic_flow). Numbers that contradict each other are refused with their names. Pumps and motors take their efficiencies as parameters and need no call.

## Traps

- Fluid that is shut in between two closed valves needs a chamber, or nothing determines its pressure.
- A small volume between two stiff valves makes a run slow. Take the volume that the pipe really has.
- A pilot-operated check valve with a throttle behind it needs more pilot pressure, because the pressure in front of the throttle also pushes it shut.
- A counterbalance valve with a high pilot ratio makes a load jerk on its way down.
- Accumulators, cylinders, pumps and motors have a rated pressure `p_max`. Above it they give a warning but do not burst, so the run goes on. Put a relief valve where a pump can work against closed valves.
- A cylinder that is loaded at rest creeps with its smooth friction, and takes many steps when the tolerances are tight. With `model = foundation.enum.friction_model.modechart` it stands still. The systems of this package use that. Something with a mass must then be connected to the rod.
- A compensated pump needs a relief valve: it turns back only after the flow has stopped.
- A small volume of air that empties quickly becomes very cold. The run stops below 200 K; connect its walls to the room.

## How it was checked

The tests in `crates/rustscape/tests/pack_fluid_power` compare the flow of every way through each valve with the equations of the opening, the pressures of the pressure valves with the solution of their balance, and pumps and motors with their efficiencies. A cylinder that runs into its cushion, a solenoid that pulls in, and a whole clamping cycle agree with separate integrations. An accumulator that is filled slowly keeps its temperature, and one that is filled quickly its entropy. In the lifting circuit, the work of the pump is found again as lifted weight, heat and stored energy within 0.2 %. No part was compared with a measurement of a real one.

## What is missing

Forces of the flow on a spool, pressure and inertia in long pipes (take those of the library), pulsation of pumps, cavitation, separate drain ports, friction that grows with the pressure, hysteresis of proportional magnets, saturation of the iron, moisture in the air, and the jet of an ejector, which is described only by the numbers of its data sheet.
