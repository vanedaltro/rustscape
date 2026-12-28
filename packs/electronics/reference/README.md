<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics 0.1.0

Transistors, analog and digital circuits, converters, small motors, protection and sensors, for circuit boards, robots and devices

Licence: MIT

Uses: battery 0.1.0, driveline 0.1.0, electrical 0.1.0

## Guides

- [Small electronics and robots](guides/start.md)

## [electronics.analog](electronics.analog.md)

| Name | Meaning |
| --- | --- |
| [`comparator`](electronics.analog.md#comparator) | Comparator |
| [`instrumentation_amplifier`](electronics.analog.md#instrumentation_amplifier) | Instrumentation amplifier |
| [`timer`](electronics.analog.md#timer) | Timer with two thresholds |
| [`voltage_reference`](electronics.analog.md#voltage_reference) | Adjustable voltage reference |

## [electronics.converters](electronics.converters.md)

| Name | Meaning |
| --- | --- |
| [`flyback`](electronics.converters.md#flyback) | Flyback converter |
| [`step_down`](electronics.converters.md#step_down) | Converter that steps a voltage down |
| [`step_up`](electronics.converters.md#step_up) | Converter that steps a voltage up |
| [`step_up_down`](electronics.converters.md#step_up_down) | Converter that steps a voltage up or down |
| [`voltage_control`](electronics.converters.md#voltage_control) | Control of a converter |

## [electronics.data\_sheets](electronics.data_sheets.md)

| Name | Meaning |
| --- | --- |
| [`bipolar_transistor`](electronics.data_sheets.md#bipolar_transistor) | Bipolar transistor from the numbers of its data sheet |
| [`brushed_motor`](electronics.data_sheets.md#brushed_motor) | Brushed motor from four numbers of its data sheet |
| [`brushless_motor`](electronics.data_sheets.md#brushless_motor) | Brushless motor from the numbers of its data sheet |
| [`converter_control`](electronics.data_sheets.md#converter_control) | Control for a converter from its coil, its capacitor and its frequency |
| [`diode_curve`](electronics.data_sheets.md#diode_curve) | Diode or light-emitting diode from two points of its curve |
| [`field_effect_transistor`](electronics.data_sheets.md#field_effect_transistor) | Field-effect transistor from the numbers of its data sheet |
| [`fuse_current`](electronics.data_sheets.md#fuse_current) | Smallest current that melts a fuse |
| [`gear_motor`](electronics.data_sheets.md#gear_motor) | Motor with a gear from the numbers of its data sheet |
| [`peltier_element`](electronics.data_sheets.md#peltier_element) | Peltier element from the numbers of its data sheet |
| [`relay_coil`](electronics.data_sheets.md#relay_coil) | Coil of a relay from the numbers of its data sheet |
| [`stepper_motor`](electronics.data_sheets.md#stepper_motor) | Stepper motor from the numbers of its data sheet |
| [`thermistor_constant`](electronics.data_sheets.md#thermistor_constant) | Constant B of a thermistor from two points |
| [`transit_time`](electronics.data_sheets.md#transit_time) | Transit time of a bipolar transistor from its transition frequency |
| [`varistor_exponent`](electronics.data_sheets.md#varistor_exponent) | Exponent of a varistor from two points of its curve |
| [`zener_diode`](electronics.data_sheets.md#zener_diode) | Knee of a Zener diode from its dynamic resistance at two currents |

## [electronics.devices](electronics.devices.md)

| Name | Meaning |
| --- | --- |
| [`thermostat`](electronics.devices.md#thermostat) | Thermostat with a Peltier element |

## [electronics.digital](electronics.digital.md)

| Name | Meaning |
| --- | --- |
| [`analog_to_digital`](electronics.digital.md#analog_to_digital) | Converter from analog to digital |
| [`digital_to_analog`](electronics.digital.md#digital_to_analog) | Converter from digital to analog |
| [`flip_flop`](electronics.digital.md#flip_flop) | Flip-flop that stores a level at a rising clock |
| [`gate_kind`](electronics.digital.md#gate_kind) | What a gate computes from its inputs |
| [`input_pin`](electronics.digital.md#input_pin) | Input for a logic level |
| [`logic_gate`](electronics.digital.md#logic_gate) | Logic gate |
| [`output_pin`](electronics.digital.md#output_pin) | Output for a logic level |

## [electronics.drivers](electronics.drivers.md)

| Name | Meaning |
| --- | --- |
| [`detail`](electronics.drivers.md#detail) | How closely a driver is modelled |
| [`gate_driver`](electronics.drivers.md#gate_driver) | Gate driver |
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

## [electronics.passive](electronics.passive.md)

| Name | Meaning |
| --- | --- |
| [`coupled_coils`](electronics.passive.md#coupled_coils) | Coupled coils with losses and saturation |
| [`crystal`](electronics.passive.md#crystal) | Quartz crystal |
| [`real_capacitor`](electronics.passive.md#real_capacitor) | Capacitor with its losses, inductance and loss of capacitance |
| [`saturating_inductor`](electronics.passive.md#saturating_inductor) | Coil with losses and saturation |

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

## [electronics.semiconductors](electronics.semiconductors.md)

| Name | Meaning |
| --- | --- |
| [`bipolar_transistor`](electronics.semiconductors.md#bipolar_transistor) | Bipolar transistor |
| [`field_effect_transistor`](electronics.semiconductors.md#field_effect_transistor) | Field-effect transistor |
| [`gate_current`](electronics.semiconductors.md#gate_current) | Current into the gate of a thyristor |
| [`growth`](electronics.semiconductors.md#growth) | Exponential function that goes on as a straight line above 80 |
| [`optocoupler`](electronics.semiconductors.md#optocoupler) | Optocoupler |
| [`polarity`](electronics.semiconductors.md#polarity) | Kind of a transistor |
| [`schottky_diode`](electronics.semiconductors.md#schottky_diode) | Schottky diode |
| [`thermal_voltage`](electronics.semiconductors.md#thermal_voltage) | Thermal voltage k T/q of a junction |
| [`thyristor`](electronics.semiconductors.md#thyristor) | Thyristor |
| [`triac`](electronics.semiconductors.md#triac) | Triac |
| [`zener_diode`](electronics.semiconductors.md#zener_diode) | Zener diode |

## [electronics.sensors](electronics.sensors.md)

| Name | Meaning |
| --- | --- |
| [`accelerometer`](electronics.sensors.md#accelerometer) | Accelerometer for one axis |
| [`current_shunt`](electronics.sensors.md#current_shunt) | Current shunt with amplifier |
| [`gyroscope`](electronics.sensors.md#gyroscope) | Gyroscope for one axis |
| [`hall_switch`](electronics.sensors.md#hall_switch) | Hall switch |
| [`light_dependent_resistor`](electronics.sensors.md#light_dependent_resistor) | Light-dependent resistor |
| [`load_cell`](electronics.sensors.md#load_cell) | Load cell |
| [`photodiode`](electronics.sensors.md#photodiode) | Photodiode |
| [`quadrature_decoder`](electronics.sensors.md#quadrature_decoder) | Counter for an encoder with two tracks |
| [`quadrature_encoder`](electronics.sensors.md#quadrature_encoder) | Encoder with two tracks |
| [`readout`](electronics.sensors.md#readout) | Reading of a signal with noise and steps |
| [`strain_gauge_bridge`](electronics.sensors.md#strain_gauge_bridge) | Strain gauge bridge |
| [`thermistor`](electronics.sensors.md#thermistor) | Thermistor |
| [`thermocouple`](electronics.sensors.md#thermocouple) | Thermocouple |
| [`ultrasonic_distance`](electronics.sensors.md#ultrasonic_distance) | Distance by ultrasound |

## [electronics.supplies](electronics.supplies.md)

| Name | Meaning |
| --- | --- |
| [`battery_charger`](electronics.supplies.md#battery_charger) | Charger for a lithium battery |
| [`battery_holder`](electronics.supplies.md#battery_holder) | Battery holder |
| [`charge_logic`](electronics.supplies.md#charge_logic) | Steps of charging a lithium battery |
| [`switching_regulator`](electronics.supplies.md#switching_regulator) | Voltage regulator with a coil |
| [`voltage_regulator`](electronics.supplies.md#voltage_regulator) | Voltage regulator with drop-out |

## [electronics.transducers](electronics.transducers.md)

| Name | Meaning |
| --- | --- |
| [`loudspeaker`](electronics.transducers.md#loudspeaker) | Loudspeaker |
| [`peltier_element`](electronics.transducers.md#peltier_element) | Peltier element |
| [`piezo_element`](electronics.transducers.md#piezo_element) | Piezo element |

## [Examples](examples.md)

- [Brushless motor with six steps](examples.md#brushless-motor-with-six-steps)
- [Varistor and suppressor in a surge](examples.md#varistor-and-suppressor-in-a-surge)
- [Converter from two cells to 5 V, as pulses and as averages](examples.md#converter-from-two-cells-to-5-v-as-pulses-and-as-averages)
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
- [Timer that sounds a loudspeaker](examples.md#timer-that-sounds-a-loudspeaker)
- [Thermostat for a bottle, from battery cells](examples.md#thermostat-for-a-bottle-from-battery-cells)
