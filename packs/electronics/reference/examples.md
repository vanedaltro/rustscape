<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## Brushless motor with six steps

![Parts and connections](diagrams/examples.brushless_drive.svg)

```scape
component brushless_drive
    % Brushless motor with six steps
    % Three Hall sensors tell the bridge which two windings to use. With half of 24 V the motor runs up to
    % the speed at which its voltage leaves just enough current for the friction D.
    %
    % Two windings in series and two switches make 0.8 Ohm, and K counts twice:
    % 2 K 12 V/0.8 Ohm = (4 K^2/0.8 Ohm + D) w gives 288 rad/s.
    %

    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {24, 'V'});                    % at(1, 2)
        share = foundation.signal.sources.constant(c = 0.5);                                  % at(1, 1)
        bridge = electronics.drivers.six_step_bridge;                                         % at(2, 2)
        motor = electronics.motors.brushless(J = {2e-6, 'kg*m^2'}, D = {2e-6, 'N*m*s/rad'});  % at(3, 2)
        frame = foundation.mechanical.rotational.reference;                                   % at(3, 3)
        ground = foundation.electrical.elements.reference;                                    % at(1, 3)
    end

    connections
        connect(supply.p, bridge.p);
        connect(supply.n, bridge.n, ground.V);
        connect(share.y, bridge.u);
        connect(motor.h, bridge.h);
        connect(bridge.a, motor.s);
        connect(motor.C, frame.W);
    end
end
```

After 0.1 s, `motor.w` is 2.9e2 rad/s.

## Varistor and suppressor in a surge

![Parts and connections](diagrams/examples.clamped_surge.svg)

```scape
component clamped_surge
    % Varistor and suppressor in a surge
    % The same 10 A flow into both parts. The suppressor holds the lower voltage.
    %
    % The varistor has 22 V (10 A/1 mA)^(1/25) + 20 mOhm 10 A, and the suppressor 14 V + (20 V - 14 V) 10/30.
    %

    components
        surge_1 = foundation.electrical.sources.dc_current(i0 = {10, 'A'});
        surge_2 = foundation.electrical.sources.dc_current(i0 = {10, 'A'});
        varistor = electronics.protection.varistor;
        suppressor = electronics.protection.transient_suppressor;
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(surge_1.n, varistor.p);
        connect(surge_2.n, suppressor.p);
        connect(surge_1.p, surge_2.p, varistor.n, suppressor.n, ground.V);
    end
end
```

After 10 us, `varistor.v` is 32.00 V and `suppressor.v` is 16.00 V.

## Converter from two cells to 5 V, as pulses and as averages

![Parts and connections](diagrams/examples.converter_from_cells.svg)

```scape
component converter_from_cells
    % Converter from two cells to 5 V, as pulses and as averages
    % Both converters get the same share of the time. The averages show the mean voltage in few steps, and the pulses also the ripple of the coil current.
    %

    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {7.4, 'V'});
        share = foundation.signal.sources.constant(c = 0.6932);
        mean = electronics.converters.step_down(synchronous = true);
        real = electronics.converters.step_down(model = electronics.drivers.detail.pulses, synchronous = true);
        store_1 = foundation.electrical.elements.capacitor(c = {100, 'uF'}, vc.value = {5, 'V'});
        store_2 = foundation.electrical.elements.capacitor(c = {100, 'uF'}, vc.value = {5, 'V'});
        load_1 = foundation.electrical.elements.resistor(R = {5, 'Ohm'});
        load_2 = foundation.electrical.elements.resistor(R = {5, 'Ohm'});
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(share.y, mean.duty, real.duty);
        connect(supply.p, mean.p, real.p);
        connect(mean.o, store_1.p, load_1.p);
        connect(real.o, store_2.p, load_2.p);
        connect(supply.n, mean.n, real.n, store_1.n, store_2.n, load_1.n, load_2.n, ground.V);
    end
end
```

After 5 ms, `mean.i_L` is 1.00 A.

## Motor of a fan that loses one of its three phases

![Parts and connections](diagrams/examples.drive_loses_a_phase.svg)

```scape
component drive_loses_a_phase
    % Motor of a fan that loses one of its three phases
    % A brushless motor with six steps drives a fan. Its parts state what can fail; the guide compares these
    % faults, above all a phase that is lost while the motor turns.
    %
    % Two windings in series and two switches make 0.8 Ohm, and K counts twice:
    % 2 K 12 V/0.8 Ohm = (4 K^2/0.8 Ohm + D) w gives 197 rad/s for the healthy drive.
    %
    % The switches work so often that a table of every step is large; on the command line,
    % `--interval 1e-4` keeps it small.
    %

    outputs
        speed = {0, 'rad/s'};  % Speed of the fan
        current = {0, 'A'};    % Current from the supply
    end

    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {24, 'V'});                                        % at(1, 2)
        share = foundation.signal.sources.constant(c = 0.5);                                                      % at(1, 1)
        bridge = electronics.drivers.six_step_bridge;                                                             % at(2, 2)
        motor = electronics.motors.brushless(L_s = {0.03, 'mH'}, J = {1e-3, 'kg*m^2'}, D = {1e-3, 'N*m*s/rad'});  % at(3, 2)
        frame = foundation.mechanical.rotational.reference;                                                       % at(3, 3)
        ground = foundation.electrical.elements.reference;                                                        % at(1, 3)
    end

    connections
        connect(supply.p, bridge.p);
        connect(supply.n, bridge.n, ground.V);
        connect(share.y, bridge.u);
        connect(motor.h, bridge.h);
        connect(bridge.a, motor.s);
        connect(motor.C, frame.W);
    end

    equations
        speed == motor.w;
        current == -supply.i;
    end
end
```

After 4 s, `motor.w` is 2.0e2 rad/s.

## Gear motor with bridge, current sensor and encoder

![Parts and connections](diagrams/examples.geared_motor.svg)

```scape
component geared_motor
    % Gear motor with bridge, current sensor and encoder
    % The motor pulls 0.2 N*m at 6 V. Its data sheet says 200 rpm and 0.1 A without load, and 0.5 N*m and
    % 2.4 A at rest.
    %
    % From these numbers, R_a = 2.5 Ohm, K = 5.841 mV*s/rad, and the gear passes on 75.9 %. With 0.25 Ohm in the
    % bridge and the shunt, 6 V = 2.75 Ohm i + K 47 w and K i = 0.2 N*m/(47*0.759) + D 47 w give 11.68 rad/s
    % and 1.016 A. The sensor shows 1.65 V + 1 V/A i.
    %

    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'});
        share = foundation.signal.sources.constant(c = 1);
        bridge = electronics.drivers.motor_bridge;
        shunt = electronics.sensors.current_shunt;
        motor = electronics.motors.gear_motor;
        load = foundation.mechanical.sources.constant_torque(t0 = {-0.2, 'N*m'});
        encoder = electronics.sensors.quadrature_encoder;
        counter = electronics.sensors.quadrature_decoder(T = {20, 'ms'});
        frame = foundation.mechanical.rotational.reference;
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(supply.p, bridge.p);
        connect(supply.n, bridge.n, ground.V);
        connect(share.y, bridge.u);
        connect(bridge.a, shunt.p);
        connect(shunt.n, motor.p);
        connect(motor.n, bridge.b);
        connect(motor.R, load.R, encoder.R);
        connect(load.C, encoder.C, frame.W);
        connect(encoder.a, counter.a);
        connect(encoder.b, counter.b);
    end
end
```

After 1 s, `motor.R.w` is 11.68 rad/s and `shunt.y` is 2.666 V.

## Light-emitting diode at a regulator

![Parts and connections](diagrams/examples.light_from_batteries.svg)

```scape
component light_from_batteries
    % Light-emitting diode at a regulator
    % Two cells supply a regulator for 5 V, and a resistor sets the current of the diode.
    %
    % The resistor takes 5 V - 3.1 V at 20 mA, of which the regulator already loses 0.2 mV. So the diode has
    % the values of its data sheet.
    %

    components
        cells = electronics.supplies.battery_holder;
        regulator = electronics.supplies.voltage_regulator;
        series = foundation.electrical.elements.resistor(R = {94.99, 'Ohm'});
        lamp = electronics.lights.led;
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(cells.p, regulator.p);
        connect(regulator.o, series.p);
        connect(series.n, lamp.p);
        connect(cells.n, regulator.n, lamp.n, ground.V);
    end
end
```

After 10 s, `lamp.i` is 0.0200 A and `lamp.intensity` is 8.00 cd.

## Four sensors that change a voltage or a current

![Parts and connections](diagrams/examples.light_heat_and_strain.svg)

```scape
component light_heat_and_strain
    % Four sensors that change a voltage or a current
    % A thermistor at 50 degC in a divider, a resistor and a diode in the light, and a bridge on a bent beam.
    %
    % The thermistor has 10 kOhm exp(3950 (1/323.15 - 1/298.15)) = 3.588 kOhm, so the divider gives 0.736 V of 1 V.
    % At 100 lx the resistor conducts 1 uS + 10^0.7/15 kOhm = 335 uS. The diode gives 0.6 A/W 7.5 mm^2 10 W/m^2 = 45 uA.
    % The bridge gives 5 V times 2 times the strain of 0.001.
    %

    components
        volt = foundation.electrical.sources.dc_voltage(v0 = {1, 'V'});
        volts = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
        warm = foundation.thermal.sources.constant_temperature(T0 = {323.15, 'K'});
        zero = foundation.thermal.elements.reference;
        bead = electronics.sensors.thermistor;
        divider = foundation.electrical.elements.resistor(R = {10, 'kOhm'});
        lamp = foundation.signal.sources.constant(c = {100, 'lx'});
        cell = electronics.sensors.light_dependent_resistor;
        beam = foundation.signal.sources.constant(c = {10, 'W/m^2'});
        diode = electronics.sensors.photodiode;
        bent = foundation.signal.sources.constant(c = 1e-3);
        gauges = electronics.sensors.strain_gauge_bridge;
        meter = foundation.electrical.elements.resistor(R = {10, 'MOhm'});
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(volt.p, bead.p, cell.p);
        connect(bead.n, divider.p);
        connect(warm.B, bead.H);
        connect(warm.A, zero.H);
        connect(lamp.y, cell.E);
        connect(volts.p, diode.n, gauges.p);
        connect(beam.y, diode.E);
        connect(bent.y, gauges.strain);
        connect(gauges.a, meter.p);
        connect(gauges.b, meter.n);
        connect(volt.n, volts.n, divider.n, cell.n, diode.p, gauges.n, ground.V);
    end
end
```

After 200 s, `divider.v` is 0.736 V and `cell.i` is 3.351e-4 A and `diode.i` is -4.50e-5 A and `meter.v` is 0.0100 V.

## Sensors for motion

![Parts and connections](diagrams/examples.motion_sensors.svg)

```scape
component motion_sensors
    % Sensors for motion
    % A force of 2 N moves 1 kg, a table turns by 90 degrees per second, and a wall stands 0.9 m away. A
    % magnet passes a Hall switch.
    %
    % Without noise and offset, the readings are the true values within the steps of each sensor. The magnet
    % exceeds 5 mT after 0.1 s and stays.
    %

    components
        push = foundation.mechanical.sources.constant_force(f0 = {2, 'N'});
        body = foundation.mechanical.translational.mass(mass = {1, 'kg'});
        shaking = electronics.sensors.accelerometer(noise = {0, 'm/s^2'});
        wall = foundation.mechanical.translational.reference;
        table = foundation.mechanical.sources.constant_angular_velocity(w0 = {90, 'deg/s'});
        turning = electronics.sensors.gyroscope(noise = {0, 'deg/s'}, offset = {0, 'deg/s'});
        frame = foundation.mechanical.rotational.reference;
        way = foundation.signal.sources.constant(c = {0.9, 'm'});
        calls = foundation.signal.sources.pulse_train(t_width = {1, 'ms'}, t_period = {60, 'ms'}, t_delay = {5, 'ms'});
        ears = electronics.sensors.ultrasonic_distance;
        magnet = foundation.signal.sources.ramp(slope = {50, 'mT/s'});
        hall = electronics.sensors.hall_switch;
        level = foundation.signal.sources.constant(c = {1.2345, 'V'});
        meter = electronics.sensors.readout(resolution = {10, 'mV'}, lowest = {0, 'V'}, highest = {5, 'V'});
    end

    connections
        connect(push.R, body.M, shaking.V);
        connect(push.C, wall.V);
        connect(table.R, turning.R);
        connect(table.C, turning.C, frame.W);
        connect(way.y, ears.d);
        connect(calls.y, ears.trigger);
        connect(magnet.y, hall.B);
        connect(level.y, meter.u);
    end
end
```

After 0.3 s, `shaking.A` is 2.00 m/s^2 and `turning.W` is 1.571 rad/s and `ears.distance` is 0.900 m and `hall.y` is 1 and `meter.y` is 1.23 V.

## Robot that stops in front of a wall

![Parts and connections](diagrams/examples.parking_robot.svg)

```scape
component parking_robot
    % Robot that stops in front of a wall
    % A robot with two driven wheels hears the wall 1.5 m ahead, drives with 0.4 m/s, and stops 0.3 m from it. Its battery
    % feeds the motors through a fuse and a relay, and a regulator makes 5 V for a servo, which lifts an arm by 45
    % degrees after a second.
    %
    % The control rests within 5 mm, and the sensor has steps of 3 mm. The servo has a dead band of 0.3 degrees.
    %

    components
        robot = electronics.robots.wheeled_robot;
    end
end
```

After 5 s, `robot.x` is 1.20 m and `robot.servo.angle` is 0.8 rad and `robot.regulator.v_o` is 5.00 V.

## Parts from the numbers of their data sheets

![Parts and connections](diagrams/examples.parts_from_data_sheets.svg)

```scape
component parts_from_data_sheets
    % Parts from the numbers of their data sheets
    % The functions in electronics.data_sheets turn the numbers that manufacturers give into parameters. Numbers
    % that contradict each other are refused.
    %
    % The motor turns with its speed without load, 3000 rpm at 12 V. The relay has pulled its armature, and the
    % thermistor has 3.6 kOhm at 50 degC.
    %

    parameters(Access = protected)
        [R_a, K, D] = electronics.data_sheets.brushed_motor({12, 'V'}, {3000, 'rpm'}, {0.2, 'A'}, {0.1, 'N*m'});
        [I_pull, I_drop, t_close, t_open] = electronics.data_sheets.relay_coil({5, 'V'}, {70, 'Ohm'}, {0.1, 'H'}, {3.75, 'V'}, {0.5, 'V'}, {7, 'ms'}, {4, 'ms'});
        I_min = electronics.data_sheets.fuse_current({15, 'A^2*s'}, {10, 'A'}, {0.5, 's'});
        alpha = electronics.data_sheets.varistor_exponent({18, 'V'}, {1, 'mA'}, {36, 'V'}, {10, 'A'});
        B = electronics.data_sheets.thermistor_constant({298.15, 'K'}, {10, 'kOhm'}, {323.15, 'K'}, {3.6, 'kOhm'});
    end

    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
        five = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
        relay = electronics.protection.relay(I_pull = I_pull, I_drop = I_drop, t_close = t_close, t_open = t_open);
        fuse = electronics.protection.fuse(I2t = {15, 'A^2*s'}, I_min = I_min, R = {1, 'mOhm'});
        varistor = electronics.protection.varistor(V_1 = {18, 'V'}, alpha = alpha);
        motor = electrical.machines.dc_permanent_magnet(R_a = R_a, L_a = {1, 'mH'}, K = K, D = D, J = {1e-5, 'kg*m^2'});
        bead = electronics.sensors.thermistor(B = B);
        warm = foundation.thermal.sources.constant_temperature(T0 = {323.15, 'K'});
        series = foundation.electrical.elements.resistor(R = {1, 'MOhm'});
        zero = foundation.thermal.elements.reference;
        frame = foundation.mechanical.rotational.reference;
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(five.p, relay.p, series.p);
        connect(series.n, bead.p);
        connect(warm.B, bead.H);
        connect(warm.A, zero.H);
        connect(supply.p, fuse.p);
        connect(fuse.n, relay.c);
        connect(relay.no, motor.p, varistor.p);
        connect(motor.C, frame.W);
        connect(supply.n, five.n, relay.n, motor.n, varistor.n, bead.n, ground.V);
    end
end
```

After 150 s, `motor.w` is 314 rad/s and `relay.pulled` is 1 and `bead.R` is 3600 Ohm.

## Bridge with every pulse and with averages

![Parts and connections](diagrams/examples.pulses_and_averages.svg)

```scape
component pulses_and_averages
    % Bridge with every pulse and with averages
    % Two bridges give a quarter of 12 V to equal coils. One computes each of its 20,000 pulses per second, the
    % other their average, which takes far fewer steps.
    %
    % On average both coils carry 3 V/(4 Ohm + 2*0.1 Ohm) = 0.714 A. The current of the pulses follows
    % exponentials, which bend, so that in the middle of a pulse, at the end of the run, it is 0.716 A.
    %

    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
        share = foundation.signal.sources.constant(c = 0.25);
        average = electronics.drivers.motor_bridge;
        pulses = electronics.drivers.motor_bridge(model = electronics.drivers.detail.pulses);
        r_1 = foundation.electrical.elements.resistor(R = {4, 'Ohm'});
        r_2 = foundation.electrical.elements.resistor(R = {4, 'Ohm'});
        smooth = foundation.electrical.elements.inductor(l = {1, 'mH'});
        chopped = foundation.electrical.elements.inductor(l = {1, 'mH'});
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(supply.p, average.p, pulses.p);
        connect(supply.n, average.n, pulses.n, ground.V);
        connect(share.y, average.u, pulses.u);
        connect(average.a, r_1.p);
        connect(r_1.n, smooth.p);
        connect(smooth.n, average.b);
        connect(pulses.a, r_2.p);
        connect(r_2.n, chopped.p);
        connect(chopped.n, pulses.b);
    end
end
```

After 4 ms, `smooth.i_L` is 0.714 A and `chopped.i_L` is 0.716 A.

## Relay that connects too much load to a fuse

![Parts and connections](diagrams/examples.relay_and_fuse.svg)

```scape
component relay_and_fuse
    % Relay that connects too much load to a fuse
    % The relay is turned on at once. Its contact bounces, and then 10 A flow until the fuse melts, long
    % before the end of the run.
    %
    % At 10 A the fuse melts after -(4 A^2*s/(2.6 A)^2) log(1 - (2.6/10)^2) = 41 ms. 5 V make 71.4 mA in the
    % coil.
    %

    components
        coil = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
        supply = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
        relay = electronics.protection.relay;
        fuse = electronics.protection.fuse;
        load = foundation.electrical.elements.resistor(R = {1.13, 'Ohm'});
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(coil.p, relay.p);
        connect(supply.p, relay.c);
        connect(relay.no, fuse.p);
        connect(fuse.n, load.p);
        connect(load.n, supply.n, coil.n, relay.n, ground.V);
    end
end
```

After 0.1 s, `fuse.blown` is 1 and `relay.i` is 0.0714 A.

## Hobby servo that lifts an arm

![Parts and connections](diagrams/examples.servo_arm.svg)

```scape
component servo_arm
    % Hobby servo that lifts an arm
    % Pulses of 1.75 ms ask for half of the way from the middle to 45 degrees. The servo stops within its
    % dead band of 0.3 degrees around 22.5 degrees.
    %

    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
        pulses = foundation.signal.sources.pulse_train(t_width = {1.75, 'ms'}, t_period = {20, 'ms'});
        servo = electronics.motors.hobby_servo;
        arm = foundation.mechanical.rotational.inertia(inertia = {2e-5, 'kg*m^2'});
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(supply.p, servo.p);
        connect(supply.n, servo.n, ground.V);
        connect(pulses.y, servo.pulse);
        connect(servo.R, arm.I);
    end
end
```

After 1 s, `servo.angle` is 0.4 rad.

## Stepper motor with microsteps

![Parts and connections](diagrams/examples.stepper_positions.svg)

```scape
component stepper_positions
    % Stepper motor with microsteps
    % A thousand pulses per second come for 0.32 s. Each of the 320 pulses moves the motor by a
    % sixteenth of 1.8 degrees, which makes 36 degrees.
    %

    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {24, 'V'});
        pulses = foundation.signal.sources.pulse_train(t_width = {0.5, 'ms'}, t_period = {1, 'ms'}, t_delay = {0.2, 'ms'});
        until = foundation.signal.sources.step(before = 1, after = 0, t_step = {320, 'ms'});
        gate = foundation.signal.arithmetic.multiply;
        driver = electronics.drivers.stepper_driver(microsteps = 16);
        motor = electronics.motors.stepper(J = {5e-6, 'kg*m^2'}, D = {2e-3, 'N*m*s/rad'});
        frame = foundation.mechanical.rotational.reference;
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(pulses.y, gate.u1);
        connect(until.y, gate.u2);
        connect(gate.y, driver.step);
        connect(supply.p, driver.p);
        connect(supply.n, driver.n, ground.V);
        connect(driver.a_p, motor.a_p);
        connect(driver.a_n, motor.a_n);
        connect(driver.b_p, motor.b_p);
        connect(driver.b_n, motor.b_n);
        connect(motor.C, frame.W);
    end
end
```

After 0.5 s, `motor.angle` is 0.6283 rad.

## Timer that sounds a loudspeaker

![Parts and connections](diagrams/examples.tone_from_a_timer.svg)

```scape
component tone_from_a_timer
    % Timer that sounds a loudspeaker
    % A timer oscillates with 480 Hz and switches a transistor, which draws current through a loudspeaker. A diode takes the current of the coil when the transistor turns off.
    %
    % The period is log(2) (R_1 + 2 R_2) C = 2.08 ms.
    %

    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
        clock = electronics.analog.timer;
        r_1 = foundation.electrical.elements.resistor(R = {10, 'kOhm'});
        r_2 = foundation.electrical.elements.resistor(R = {10, 'kOhm'});
        store = foundation.electrical.elements.capacitor(c = {100, 'nF'});
        base = foundation.electrical.elements.resistor(R = {470, 'Ohm'});
        transistor = electronics.semiconductors.bipolar_transistor;
        limit = foundation.electrical.elements.resistor(R = {47, 'Ohm'});
        speaker = electronics.transducers.loudspeaker;
        freewheel = electronics.semiconductors.schottky_diode;
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(supply.p, clock.p, r_1.p, limit.p, freewheel.n);
        connect(r_1.n, clock.discharge, r_2.p);
        connect(r_2.n, clock.trigger, clock.threshold, store.p);
        connect(clock.y, base.p);
        connect(base.n, transistor.b);
        connect(limit.n, speaker.p);
        connect(speaker.n, transistor.c, freewheel.p);
        connect(supply.n, clock.n, store.n, transistor.e, ground.V);
    end
end
```

After 20 ms, `speaker.i` is 0.0921 A.

## Thermostat for a bottle, from battery cells

![Parts and connections](diagrams/examples.warm_bottle.svg)

```scape
component warm_bottle
    % Thermostat for a bottle, from battery cells
    % Two cells warm 60 g of water to 37 degC and keep it there, in a room with 20 degC.
    %

    components
        cells = electronics.supplies.battery_holder;
        holder = electronics.devices.thermostat;
        water = foundation.thermal.elements.mass(mass = {60, 'g'}, sp_heat = {4180, 'J/(kg*K)'}, T = {293.15, 'K'});
        walls = foundation.thermal.elements.resistance(resistance = {4, 'K/W'});
        fins = foundation.thermal.elements.resistance(resistance = {1, 'K/W'});
        room = foundation.thermal.sources.constant_temperature(T0 = {293.15, 'K'});
        zero = foundation.thermal.elements.reference;
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(cells.p, holder.p);
        connect(cells.n, holder.n, ground.V);
        connect(holder.H, water.M, walls.A);
        connect(holder.C, fins.A);
        connect(walls.B, fins.B, room.B);
        connect(room.A, zero.H);
    end
end
```

After 900 s, `holder.T` is 310 K.
