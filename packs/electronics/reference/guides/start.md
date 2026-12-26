# Small electronics and robots

Small motors with their drivers, protection, supplies, lights and sensors, as they are used in robots and devices. Most parameters are the numbers of a data sheet.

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
| Supply the electronics | [battery_holder](../electronics.supplies.md#battery_holder), [voltage_regulator](../electronics.supplies.md#voltage_regulator) |
| Measure an angle or a speed | [quadrature_encoder](../electronics.sensors.md#quadrature_encoder) with [quadrature_decoder](../electronics.sensors.md#quadrature_decoder), [gyroscope](../electronics.sensors.md#gyroscope), [hall_switch](../electronics.sensors.md#hall_switch) |
| Measure a distance or an acceleration | [ultrasonic_distance](../electronics.sensors.md#ultrasonic_distance), [accelerometer](../electronics.sensors.md#accelerometer) |
| Measure current, heat, light or strain | [current_shunt](../electronics.sensors.md#current_shunt), [thermistor](../electronics.sensors.md#thermistor), [photodiode](../electronics.sensors.md#photodiode), [light_dependent_resistor](../electronics.sensors.md#light_dependent_resistor), [strain_gauge_bridge](../electronics.sensors.md#strain_gauge_bridge) |
| Give any signal the steps and the noise of a converter | [readout](../electronics.sensors.md#readout) |

[wheeled_robot](../electronics.robots.md#wheeled_robot) joins most of them: it drives to a wall and stops.

## Conventions

- `share` and `u` are parts of the supply voltage: 0.5 is half of it, and a negative `u` turns the motor backward. `enable` below 0.5 opens all switches, so the motor turns freely.
- Logic signals are 0 or 1 and count as 1 above 0.5.
- `heat` is the power that a driver or a light loses.
- The case of a motor is `C`. A gear motor and a servo have a fixed case that is not drawn.
- Defaults are typical values and not those of a product.

## Averages or pulses

Each bridge computes the average voltage of its pulses, or every pulse with `model = electronics.drivers.detail.pulses`. Averages take far fewer steps and are right for speeds, currents and heat. Take pulses for the ripple of the current. Both agree if the current does not vanish between two pulses. A [stepper_driver](../electronics.drivers.md#stepper_driver) lets the current run freely between its pulses, and reverses the supply only when the current is far too large; it still needs about 60,000 steps for a tenth of a second, against about 20,000 with averages.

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

There are functions for [brushed](../electronics.data_sheets.md#brushed_motor), [geared](../electronics.data_sheets.md#gear_motor), [brushless](../electronics.data_sheets.md#brushless_motor) and [stepper](../electronics.data_sheets.md#stepper_motor) motors, [relays](../electronics.data_sheets.md#relay_coil), [fuses](../electronics.data_sheets.md#fuse_current), [varistors](../electronics.data_sheets.md#varistor_exponent), [thermistors](../electronics.data_sheets.md#thermistor_constant) and [diodes](../electronics.data_sheets.md#diode_curve). Numbers that contradict each other are refused with their names: a motor cannot give more torque than its current makes, and a fuse cannot melt sooner than its melting integral allows. Two points do not make a whole curve: give a varistor a series resistance `R_s` that fits a third point at a large current, and a [transient_suppressor](../electronics.protection.md#transient_suppressor) the numbers for the length of the pulse that matters.

## Traps

- A motor that brakes gives current back. A regulator cannot take it, so put a capacitor at its output, as [wheeled_robot](../electronics.robots.md#wheeled_robot) does.
- The teeth of a [hobby_servo](../electronics.motors.md#hobby_servo) hold a load at rest, so nothing rigid may hold its output as well: two parts would then decide the same speed, and the run ends with a message. Put a spring between them, or take `friction = foundation.enum.friction_model.smooth`. With this smooth friction, which is the default of a [gear_motor](../electronics.motors.md#gear_motor), the losses fade out near rest, so a loaded output creeps for some seconds until it stands.
- A brushless motor that turns faster than its voltage allows lets the diodes of the open winding conduct. Its torque then leaves the straight line.
- Every edge of an encoder and every reading of a sensor is an event. Fewer lines and longer times between readings make a run faster.
- The noise of a sensor follows from its `seed`. Give two sensors different seeds, or they err together.

## How it was checked

The tests in `crates/rustscape/tests/pack_electronics` compare the parts with closed forms: the straight lines of torque and speed, the pull-out torque of a stepper motor from its phasors, the steps it loses under too much load, melting times, the bounces of a relay, and the time and noise of each sensor. Each data-sheet function gets back the parameters from which its numbers were computed. The energy of the parts with power is accounted for. Fuse, thermistor, suppressor, varistor, relay and photodiode are also compared with a few points of published data sheets, which `docs/references.md` lists with the deviations. The other sensors, the motors and the drivers were not compared with data of real ones.

## What is missing

Saturation of the iron, cogging of brushless motors, heating of the motors, field-oriented control, dead time of the bridges, protection of the drivers against too much current and heat, bipolar transistors in the drivers, and the drift of sensors with temperature.
