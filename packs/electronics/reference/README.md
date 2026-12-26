<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics 0.1.0

Small motors with their drivers, protection, supplies and sensors, for robots and devices

Licence: MIT

Uses: battery 0.1.0, driveline 0.1.0, electrical 0.1.0

## Guides

- [Small electronics and robots](guides/start.md)

## [electronics.data\_sheets](electronics.data_sheets.md)

| Name | Meaning |
| --- | --- |
| [`brushed_motor`](electronics.data_sheets.md#brushed_motor) | Brushed motor from four numbers of its data sheet |
| [`brushless_motor`](electronics.data_sheets.md#brushless_motor) | Brushless motor from the numbers of its data sheet |
| [`diode_curve`](electronics.data_sheets.md#diode_curve) | Diode or light-emitting diode from two points of its curve |
| [`fuse_current`](electronics.data_sheets.md#fuse_current) | Smallest current that melts a fuse |
| [`gear_motor`](electronics.data_sheets.md#gear_motor) | Motor with a gear from the numbers of its data sheet |
| [`relay_coil`](electronics.data_sheets.md#relay_coil) | Coil of a relay from the numbers of its data sheet |
| [`stepper_motor`](electronics.data_sheets.md#stepper_motor) | Stepper motor from the numbers of its data sheet |
| [`thermistor_constant`](electronics.data_sheets.md#thermistor_constant) | Constant B of a thermistor from two points |
| [`varistor_exponent`](electronics.data_sheets.md#varistor_exponent) | Exponent of a varistor from two points of its curve |

## [electronics.drivers](electronics.drivers.md)

| Name | Meaning |
| --- | --- |
| [`detail`](electronics.drivers.md#detail) | How closely a driver is modelled |
| [`motor_bridge`](electronics.drivers.md#motor_bridge) | Bridge for a brushed motor |
| [`phase_leg`](electronics.drivers.md#phase_leg) | Two switches that connect a wire to the supply, to ground or to nothing |
| [`six_step_bridge`](electronics.drivers.md#six_step_bridge) | Three-phase bridge with six steps |
| [`stepper_driver`](electronics.drivers.md#stepper_driver) | Stepper driver with step and direction |

## [electronics.lights](electronics.lights.md)

| Name | Meaning |
| --- | --- |
| [`led`](electronics.lights.md#led) | Light-emitting diode |

## [electronics.motors](electronics.motors.md)

| Name | Meaning |
| --- | --- |
| [`brushless`](electronics.motors.md#brushless) | Brushless motor with Hall sensors |
| [`gear_motor`](electronics.motors.md#gear_motor) | Brushed motor with a gear, from data-sheet numbers |
| [`hobby_servo`](electronics.motors.md#hobby_servo) | Hobby servo with pulse input |
| [`stepper`](electronics.motors.md#stepper) | Stepper motor with two windings |
| [`trapezoid`](electronics.motors.md#trapezoid) | Shape of the voltage of a brushless motor |

## [electronics.protection](electronics.protection.md)

| Name | Meaning |
| --- | --- |
| [`fuse`](electronics.protection.md#fuse) | Fuse with a melting integral |
| [`relay`](electronics.protection.md#relay) | Relay with coil and bouncing contacts |
| [`transient_suppressor`](electronics.protection.md#transient_suppressor) | Transient suppressor |
| [`varistor`](electronics.protection.md#varistor) | Varistor |

## [electronics.robots](electronics.robots.md)

| Name | Meaning |
| --- | --- |
| [`approach_control`](electronics.robots.md#approach_control) | Control that drives to a wall and stops |
| [`drive_unit`](electronics.robots.md#drive_unit) | Driven wheel of a robot |
| [`wheeled_robot`](electronics.robots.md#wheeled_robot) | Small robot that drives to a wall |

## [electronics.sensors](electronics.sensors.md)

| Name | Meaning |
| --- | --- |
| [`accelerometer`](electronics.sensors.md#accelerometer) | Accelerometer for one axis |
| [`current_shunt`](electronics.sensors.md#current_shunt) | Current shunt with amplifier |
| [`gyroscope`](electronics.sensors.md#gyroscope) | Gyroscope for one axis |
| [`hall_switch`](electronics.sensors.md#hall_switch) | Hall switch |
| [`light_dependent_resistor`](electronics.sensors.md#light_dependent_resistor) | Light-dependent resistor |
| [`photodiode`](electronics.sensors.md#photodiode) | Photodiode |
| [`quadrature_decoder`](electronics.sensors.md#quadrature_decoder) | Counter for an encoder with two tracks |
| [`quadrature_encoder`](electronics.sensors.md#quadrature_encoder) | Encoder with two tracks |
| [`readout`](electronics.sensors.md#readout) | Reading of a signal with noise and steps |
| [`strain_gauge_bridge`](electronics.sensors.md#strain_gauge_bridge) | Strain gauge bridge |
| [`thermistor`](electronics.sensors.md#thermistor) | Thermistor |
| [`ultrasonic_distance`](electronics.sensors.md#ultrasonic_distance) | Distance by ultrasound |

## [electronics.supplies](electronics.supplies.md)

| Name | Meaning |
| --- | --- |
| [`battery_holder`](electronics.supplies.md#battery_holder) | Battery holder |
| [`voltage_regulator`](electronics.supplies.md#voltage_regulator) | Voltage regulator with drop-out |

## [Examples](examples.md)

- [Brushless motor with six steps](examples.md#brushless-motor-with-six-steps)
- [Varistor and suppressor in a surge](examples.md#varistor-and-suppressor-in-a-surge)
- [Motor of a fan that loses one of its three phases](examples.md#motor-of-a-fan-that-loses-one-of-its-three-phases)
- [Gear motor with bridge, current sensor and encoder](examples.md#gear-motor-with-bridge-current-sensor-and-encoder)
- [Light-emitting diode at a regulator](examples.md#light-emitting-diode-at-a-regulator)
- [Four sensors that change a voltage or a current](examples.md#four-sensors-that-change-a-voltage-or-a-current)
- [Sensors for motion](examples.md#sensors-for-motion)
- [Robot that stops in front of a wall](examples.md#robot-that-stops-in-front-of-a-wall)
- [Parts from the numbers of their data sheets](examples.md#parts-from-the-numbers-of-their-data-sheets)
- [Bridge with every pulse and with averages](examples.md#bridge-with-every-pulse-and-with-averages)
- [Relay that connects too much load to a fuse](examples.md#relay-that-connects-too-much-load-to-a-fuse)
- [Hobby servo that lifts an arm](examples.md#hobby-servo-that-lifts-an-arm)
- [Stepper motor with microsteps](examples.md#stepper-motor-with-microsteps)
