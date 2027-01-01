# Small electronics and robots

Transistors, analog and digital circuits, converters, small motors with their drivers, protection, supplies, lights and sensors, as they are used on circuit boards, in robots and in devices. Most parameters are the numbers of a data sheet.

```toml
[dependencies]
electronics = { version = "0.1", path = "../electronics" }
```

The package uses the packages `electrical`, `driveline` and `battery`, and takes machines, gears and cells from there.

## Which part to take

| You want to | Take |
|---|---|
| Turn something with a brushed motor and a gear | [gear_motor](../electronics.motors.md#gear_motor) at a [motor_bridge](../electronics.drivers.md#motor_bridge) |
| Turn something fast with little loss | [brushless](../electronics.motors.md#brushless) at a [six_step_bridge](../electronics.drivers.md#six_step_bridge) |
| Move by exact steps without a sensor | [stepper](../electronics.motors.md#stepper) at a [stepper_driver](../electronics.drivers.md#stepper_driver) |
| Hold an angle that a pulse asks for | [hobby_servo](../electronics.motors.md#hobby_servo) |
| Switch a load, or protect it | [relay](../electronics.protection.md#relay), [fuse](../electronics.protection.md#fuse), [varistor](../electronics.protection.md#varistor), [transient_suppressor](../electronics.protection.md#transient_suppressor) |
| Supply the electronics | [battery_holder](../electronics.supplies.md#battery_holder), [voltage_regulator](../electronics.supplies.md#voltage_regulator), [switching_regulator](../electronics.supplies.md#switching_regulator), [battery_charger](../electronics.supplies.md#battery_charger) |
| Convert a direct voltage | [step_down](../electronics.converters.md#step_down), [step_up](../electronics.converters.md#step_up), [step_up_down](../electronics.converters.md#step_up_down), [flyback](../electronics.converters.md#flyback), each with [voltage_control](../electronics.converters.md#voltage_control) |
| Switch or amplify a current | [bipolar_transistor](../electronics.semiconductors.md#bipolar_transistor), [field_effect_transistor](../electronics.semiconductors.md#field_effect_transistor) with [gate_driver](../electronics.drivers.md#gate_driver), [thyristor](../electronics.semiconductors.md#thyristor), [triac](../electronics.semiconductors.md#triac), [optocoupler](../electronics.semiconductors.md#optocoupler) |
| Limit or hold a voltage | [zener_diode](../electronics.semiconductors.md#zener_diode), [schottky_diode](../electronics.semiconductors.md#schottky_diode), [voltage_reference](../electronics.analog.md#voltage_reference) |
| Compare, amplify and time | [comparator](../electronics.analog.md#comparator), [instrumentation_amplifier](../electronics.analog.md#instrumentation_amplifier), [timer](../electronics.analog.md#timer) |
| Use logic levels | [logic_gate](../electronics.digital.md#logic_gate), [flip_flop](../electronics.digital.md#flip_flop), [input_pin](../electronics.digital.md#input_pin), [output_pin](../electronics.digital.md#output_pin), [analog_to_digital](../electronics.digital.md#analog_to_digital), [digital_to_analog](../electronics.digital.md#digital_to_analog) |
| Show what an ideal capacitor or coil hides | [real_capacitor](../electronics.passive.md#real_capacitor), [saturating_inductor](../electronics.passive.md#saturating_inductor), [coupled_coils](../electronics.passive.md#coupled_coils), [crystal](../electronics.passive.md#crystal) |
| Make heat, cold, motion or sound | [peltier_element](../electronics.transducers.md#peltier_element), [piezo_element](../electronics.transducers.md#piezo_element), [loudspeaker](../electronics.transducers.md#loudspeaker) |
| Measure an angle or a speed | [quadrature_encoder](../electronics.sensors.md#quadrature_encoder) with [quadrature_decoder](../electronics.sensors.md#quadrature_decoder), [gyroscope](../electronics.sensors.md#gyroscope), [hall_switch](../electronics.sensors.md#hall_switch) |
| Measure a distance or an acceleration | [ultrasonic_distance](../electronics.sensors.md#ultrasonic_distance), [accelerometer](../electronics.sensors.md#accelerometer) |
| Measure current, heat, light, force or strain | [current_shunt](../electronics.sensors.md#current_shunt), [thermistor](../electronics.sensors.md#thermistor), [thermocouple](../electronics.sensors.md#thermocouple), [load_cell](../electronics.sensors.md#load_cell), [photodiode](../electronics.sensors.md#photodiode), [light_dependent_resistor](../electronics.sensors.md#light_dependent_resistor), [strain_gauge_bridge](../electronics.sensors.md#strain_gauge_bridge) |
| Give any signal the steps and the noise of a converter | [readout](../electronics.sensors.md#readout) |

[wheeled_robot](../electronics.robots.md#wheeled_robot) joins most of the parts for robots: it drives to a wall and stops. [thermostat](../electronics.devices.md#thermostat) joins parts for circuit boards: it keeps a bottle warm from two battery cells.

## Conventions

- `share` and `u` are parts of the supply voltage: 0.5 is half of it, and a negative `u` turns the motor backward. `enable` below 0.5 opens all switches, so the motor turns freely.
- Logic signals are 0 or 1 and count as 1 above 0.5.
- `heat` is the power that a driver or a light loses.
- The case of a motor is `C`. A gear motor and a servo have a fixed case that is not drawn.
- Defaults are typical values and not those of a product.

## Averages or pulses

Each bridge computes the average voltage of its pulses, or every pulse with `model = electronics.drivers.detail.pulses`. Averages take far fewer steps and are right for speeds, currents and heat. Take pulses for the ripple of the current. Both agree if the current does not vanish between two pulses. A [stepper_driver](../electronics.drivers.md#stepper_driver) lets the current run freely between its pulses, and reverses the supply only when the current is far too large; it still needs about 60,000 steps for a tenth of a second, against about 20,000 with averages.

The converters with coils have the same two forms. Their averages also hold if the current of the coil ends in each period, and take a few hundred steps where pulses take tens of thousands.

## Numbers from data sheets

The functions in `electronics.data_sheets` find parameters from the numbers that manufacturers give:

```matlab
parameters (Access = protected)
  [R_a, K, D] = electronics.data_sheets.brushed_motor({12, 'V'}, {3000, 'rpm'}, {0.2, 'A'}, {0.1, 'N*m'});
end
components
  motor = electrical.machines.dc_permanent_magnet(R_a = R_a, K = K, D = D);
end
```

There are functions for [bipolar](../electronics.data_sheets.md#bipolar_transistor) and [field-effect](../electronics.data_sheets.md#field_effect_transistor) transistors, the [transit time](../electronics.data_sheets.md#transit_time) of a transistor, [Zener diodes](../electronics.data_sheets.md#zener_diode), [Peltier elements](../electronics.data_sheets.md#peltier_element), the [control of a converter](../electronics.data_sheets.md#converter_control), [brushed](../electronics.data_sheets.md#brushed_motor), [geared](../electronics.data_sheets.md#gear_motor), [brushless](../electronics.data_sheets.md#brushless_motor) and [stepper](../electronics.data_sheets.md#stepper_motor) motors, [relays](../electronics.data_sheets.md#relay_coil), [fuses](../electronics.data_sheets.md#fuse_current), [varistors](../electronics.data_sheets.md#varistor_exponent), [thermistors](../electronics.data_sheets.md#thermistor_constant) and [diodes](../electronics.data_sheets.md#diode_curve). Numbers that contradict each other are refused with their names: a motor cannot give more torque than its current makes, and a fuse cannot melt sooner than its melting integral allows. Two points do not make a whole curve: give a varistor a series resistance `R_s` that fits a third point at a large current, and a [transient_suppressor](../electronics.protection.md#transient_suppressor) the numbers for the length of the pulse that matters.

## Traps

- A motor that brakes gives current back. A regulator cannot take it, so put a capacitor at its output, as [wheeled_robot](../electronics.robots.md#wheeled_robot) does.
- The teeth of a [hobby_servo](../electronics.motors.md#hobby_servo) hold a load at rest, so nothing rigid may hold its output as well: two parts would then decide the same speed, and the run ends with a message. Put a spring between them, or take `friction = foundation.enum.friction_model.smooth`. With this smooth friction, which is the default of a [gear_motor](../electronics.motors.md#gear_motor), the losses fade out near rest, so a loaded output creeps for some seconds until it stands.
- A brushless motor that turns faster than its voltage allows lets the diodes of the open winding conduct. Its torque then leaves the straight line.
- Every edge of an encoder and every reading of a sensor is an event. Fewer lines and longer times between readings make a run faster.
- The noise of a sensor follows from its `seed`. Give two sensors different seeds, or they err together.
- The noise of a [gyroscope](../electronics.sensors.md#gyroscope) or an [accelerometer](../electronics.sensors.md#accelerometer) is independent from one reading to the next, so its density is `noise` times the root of 2 `T`. If a data sheet gives a density, divide it by this root to find `noise`.
- A transistor switches in nanoseconds. After some minutes, a run cannot make steps that are so short, and ends with a message about them. Take `charges = false` for a field-effect transistor that switches a heater or a lamp now and then.
- A switched coil without a diode or a clamp rings for a long time at the small capacitance of the transistor, as a real one does. This takes many steps. A capacitor of 1 nF with 50 Ohm at the transistor helps in both.
- Logic parts start with a low output, and a flip-flop with a low `q`. The level that the inputs ask for shows after the delay.
- A [voltage_control](../electronics.converters.md#voltage_control) for a converter with a diode needs `I_light`, or the output swings under a small load. A [switching_regulator](../electronics.supplies.md#switching_regulator) sets it itself.
- Two gates that hold each other, as in a latch, start with the same level and then change for ever at the same moments. Give one of them `start = 1`.
- A gate of a [thyristor](../electronics.semiconductors.md#thyristor) or [triac](../electronics.semiconductors.md#triac) that gets its current from the anode loses it by firing. Below the latching or holding current the part fires again after each `t_stay`, so a load that always takes less makes events without end.
- A [battery_charger](../electronics.supplies.md#battery_charger) without a battery is not a supply: its output swings, and the run takes very many steps.

## How it was checked

The tests in `crates/rustscape/tests/pack_electronics` compare the parts with closed forms: the straight lines of torque and speed, the pull-out torque of a stepper motor from its phasors, the steps it loses under too much load, melting times, the bounces of a relay, and the time and noise of each sensor. Transistors are compared with the equations of their model and with the points of the data sheet that gave their parameters, capacitors and crystals with their impedance, coils with their flux, the thermocouple with the standard ITS-90 between the points of its table, timers and oscillators with their periods, and converters with the equations of state-space averaging and with their own pulses. Each data-sheet function gets back the parameters from which its numbers were computed. The energy of the parts with power is accounted for. Fuse, suppressor, varistor, relay and the sensors for temperature, light, magnetic fields, current, strain, force, acceleration, speed and distance are also compared with a few published points, which `docs/references.md` lists with the deviations. Some are large: a light-dependent resistor has one pair of time constants for all light, and the amplifier of a current shunt settles sooner than a real one. The encoder, the motors and the drivers were not compared with data of real ones.

## What is missing

Saturation of the iron, cogging of brushless motors, heating of the motors, field-oriented control, dead time of the bridges, protection of the drivers against too much current and heat, bipolar transistors in the drivers, the drift of sensors with temperature, and the largest slope of the amplifier in a [current_shunt](../electronics.sensors.md#current_shunt). Transistors do not break down and do not warm themselves, the capacitances of a field-effect transistor do not depend on the voltage, converters have no losses of switching, and capacitors do not change with frequency or temperature.
