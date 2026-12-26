<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## Charge an accumulator quickly

![Parts and connections](diagrams/examples.charged_accumulator.svg)

```scape
component charged_accumulator
    % Charge an accumulator quickly
    % A pump presses 1 l of oil into an accumulator within half a second. The gas has no time to give off its heat, and does so later.
    %
    % With 4 l of gas at 90 bar, quick charging gives 90 bar * (4/3)^1.4 = 135 bar. Cooled down, it would be 120 bar.
    %

    components
        oil = fluid_power.liquids.oil;                                                                                  % at(1, 1)
        tank = foundation.isothermal_liquid.elements.reservoir;                                                         % at(2, 1)
        flow = foundation.signal.sources.pulse_train(high = {2, 'l/s'}, t_width = {0.5, 's'}, t_period = {1000, 's'});  % at(1, 2)
        pump = foundation.isothermal_liquid.sources.volume_flow;                                                        % at(2, 2)
        storage = fluid_power.storage.accumulator;                                                                      % at(2, 3)
    end

    connections
        connect(flow.y, pump.S);
        connect(oil.A, tank.A, pump.A);
        connect(pump.B, storage.A);
    end
end
```

After 0.5 s, `storage.p` is 1.3e7 Pa and `storage.T` is 3.3e2 K.

## Clamp a workpiece with air

![Parts and connections](diagrams/examples.clamping.svg)

```scape
component clamping
    % Clamp a workpiece with air
    % A pneumatic cylinder moves out, presses on a workpiece and moves back.
    %
    % The regulator closes at 5 bar above the room, so the piston of 12.57 cm^2 gives 628 N. The
    % seals keep up to 40 N of that to themselves, so 588 N reach the workpiece.
    %

    components
        command = foundation.signal.sources.pulse_train(t_width = {1.5, 's'}, t_period = {3, 's'}, t_delay = {0.1, 's'});  % at(1, 1)
        clamp = fluid_power.systems.clamping_cycle;                                                                        % at(1, 2)
    end

    connections
        connect(command.y, clamp.u);
    end
end
```

After 1.5 s, `clamp.force` is 5.9e2 N.

## Oil of a power unit whose cooling fails

![Parts and connections](diagrams/examples.cooling_fails.svg)

```scape
component cooling_fails
    % Oil of a power unit whose cooling fails
    % A pump drives oil through a throttle, and all its power warms the oil until the tank gives off as much. The
    % guide compares what a fan that stops, a worn pump and a clogged throttle do to the oil.
    %
    % 98 % of 12 l/min through 3.2 mm^2 need 38.5 bar and, with a friction of 4 bar, 0.85 kW at the shaft. At
    % 20 W/K the oil becomes 43 K warmer than the room.
    %

    outputs
        oil = {293.15, 'K'};  % Temperature of the oil in the tank
        power = {0, 'W'};     % Power at the shaft
    end

    components
        unit = fluid_power.systems.power_unit;
    end

    equations
        oil == unit.T;
        power == unit.work_in;
    end
end
```

After 20 hr, `unit.T` is 336 K.

## A pilot opens a check valve

![Parts and connections](diagrams/examples.held_load.svg)

```scape
component held_load
    % A pilot opens a check valve
    % A pilot-operated check valve keeps a load of 500 kg in its place. After one second, pressure at the pilot port opens
    % it, and the load sinks as fast as a throttle allows.
    %
    % Before that, the load rests where it was put, on 4905 N/19.6 cm^2 = 25 bar.
    %

    components
        oil = fluid_power.liquids.oil;                                                                       % at(1, 1)
        tank = foundation.isothermal_liquid.elements.reservoir;                                              % at(3, 1)
        push = foundation.signal.sources.step(after = {80, 'bar'});                                          % at(1, 2)
        pilot = foundation.isothermal_liquid.sources.pressure;                                               % at(2, 2)
        holder = fluid_power.valves.pilot_check_valve;                                                       % at(2, 3)
        brake = fluid_power.valves.throttle(area = {3, 'mm^2'});                                             % at(3, 3)
        cylinder = fluid_power.cylinders.cylinder(x_start = {0.2, 'm'}, p_A_start = {26, 'bar'});            % at(2, 4)
        load = foundation.mechanical.translational.weighted_mass(mass = {500, 'kg'}, x.value = {0.2, 'm'});  % at(2, 5)
        frame = foundation.mechanical.translational.reference;                                               % at(3, 5)
    end

    connections
        connect(push.y, pilot.S);
        connect(oil.A, tank.A, pilot.A, brake.B, cylinder.B);
        connect(pilot.B, holder.X);
        connect(cylinder.A, holder.B);
        connect(holder.A, brake.A);
        connect(cylinder.R, load.M);
        connect(cylinder.C, frame.V);
    end
end
```

After 0.9 s, `load.x` is 0.200 m and `cylinder.body.a.p` is 26 bar.

## A motor with hot oil

![Parts and connections](diagrams/examples.hot_drive.svg)

```scape
component hot_drive
    % A motor with hot oil
    % A valve leads warm oil from a pump to a motor and back to a tank that gives off heat.
    %
    % The pump gives 45 cm^3 for each turn at 1500 rpm, and the motor takes as much, less what leaks in both. The oil has 60 degC at the
    % start, and hardly changes its temperature within three seconds.
    %

    components
        shaft = foundation.mechanical.sources.constant_angular_velocity(w0 = {1500, 'rpm'});                                % at(1, 1)
        full = foundation.signal.sources.constant;                                                                          % at(1, 2)
        start = foundation.signal.sources.time_table(t_table = {[0, 1], 's'}, y_table = [0, 1]);                            % at(1, 3)
        pump = fluid_power.thermal.variable_pump;                                                                           % at(2, 1)
        oil = fluid_power.thermal.oil;                                                                                      % at(3, 1)
        line = foundation.thermal_liquid.elements.constant_volume_chamber(volume = {1, 'l'}, T.value = {333.15, 'K'});      % at(2, 2)
        valve = fluid_power.thermal.valve_4_3;                                                                              % at(2, 3)
        front = foundation.thermal_liquid.elements.constant_volume_chamber(volume = {0.2, 'l'}, T.value = {333.15, 'K'});   % at(1, 4)
        behind = foundation.thermal_liquid.elements.constant_volume_chamber(volume = {0.2, 'l'}, T.value = {333.15, 'K'});  % at(3, 4)
        motor = fluid_power.thermal.variable_motor;                                                                         % at(2, 5)
        rotor = foundation.mechanical.rotational.inertia(inertia = {0.05, 'kg*m^2'});                                       % at(2, 6)
        load = foundation.mechanical.rotational.damper(D = {0.1, 'N*m*s/rad'});                                             % at(3, 6)
        tank = fluid_power.thermal.tank(T.value = {333.15, 'K'});                                                           % at(3, 2)
        room = foundation.thermal.sources.constant_temperature;                                                             % at(4, 2)
    end

    connections
        connect(shaft.R, pump.R);
        connect(start.y, pump.u);
        connect(full.y, valve.s, motor.u);
        connect(oil.A, tank.A, pump.A, valve.T);
        connect(pump.B, line.A, valve.P);
        connect(valve.A, front.A, motor.A);
        connect(valve.B, behind.A, motor.B);
        connect(motor.R, rotor.I, load.R);
        connect(tank.H, room.B);
        connect(room.A, *);
        connect(shaft.C, pump.C, motor.C, load.C, *);
    end
end
```

After 3 s, `rotor.w` is 1.5e2 rad/s and `tank.T` is 3.3e2 K.

## Pump and motor as a gear

![Parts and connections](diagrams/examples.hydrostatic_drive.svg)

```scape
component hydrostatic_drive
    % Pump and motor as a gear
    % A pump whose displacement a signal sets drives a motor, first forward and then backward.
    %
    % With 80 % of the displacement, an ideal pair would turn the motor at 0.8 * 1500 rpm = 126 rad/s, and backward with
    % the opposite signal. The leaks of both take some of it away.
    %

    components
        shaft = foundation.mechanical.sources.constant_angular_velocity(w0 = {1500, 'rpm'});                                % at(1, 2)
        command = foundation.signal.sources.time_table(t_table = {[0, 0.5, 2, 3], 's'}, y_table = [0, 0.8, 0.8, -0.8]);     % at(1, 1)
        full = foundation.signal.sources.constant;                                                                          % at(1, 5)
        oil = fluid_power.liquids.oil;                                                                                      % at(3, 1)
        pump = fluid_power.machines.variable_pump;                                                                          % at(2, 2)
        motor = fluid_power.machines.variable_motor;                                                                        % at(2, 5)
        upper = foundation.isothermal_liquid.elements.constant_volume_chamber(volume = {0.5, 'l'}, p.value = {30, 'bar'});  % at(2, 3)
        lower = foundation.isothermal_liquid.elements.constant_volume_chamber(volume = {0.5, 'l'}, p.value = {30, 'bar'});  % at(3, 3)
        boost = foundation.isothermal_liquid.elements.reservoir(p0 = {30, 'bar'});                                          % at(4, 2)
        feed_upper = fluid_power.valves.check_valve;                                                                        % at(2, 4)
        feed_lower = fluid_power.valves.check_valve;                                                                        % at(3, 4)
        rotor = foundation.mechanical.rotational.inertia(inertia = {0.1, 'kg*m^2'});                                        % at(2, 6)
        load = foundation.mechanical.rotational.damper(D = {0.2, 'N*m*s/rad'});                                             % at(3, 6)
    end

    connections
        connect(shaft.R, pump.R);
        connect(command.y, pump.u);
        connect(full.y, motor.u);
        connect(oil.A, boost.A, feed_upper.A, feed_lower.A);
        connect(pump.B, upper.A, motor.A, feed_upper.B);
        connect(motor.B, lower.A, pump.A, feed_lower.B);
        connect(motor.R, rotor.I, load.R);
        connect(shaft.C, pump.C, motor.C, load.C, *);
    end
end
```

After 4 s, `rotor.w` is -1.2e2 rad/s.

## Lift a load, hold it and lower it

![Parts and connections](diagrams/examples.lifting.svg)

```scape
component lifting
    % Lift a load, hold it and lower it
    % A proportional valve leads the oil of a pump to a cylinder with a load of 1 t. While the valve rests, a
    % counterbalance valve holds the load.
    %
    % The weight of 9.81 kN rests on the piston of 19.6 cm^2, so the oil below it would have 50 bar above the air without
    % friction. The seals hold the load where it comes to rest, with up to 150 N or 0.76 bar.
    %

    components
        command = foundation.signal.sources.time_table( ...
            t_table = {[0, 0.1, 0.15, 1.15, 1.2, 2.2, 2.25, 2.75, 2.8], 's'}, ...
            y_table = [0, 0, 1, 1, 0, 0, -1, -1, 0]);   % at(1, 1)
        circuit = fluid_power.systems.lifting_circuit;  % at(1, 2)
    end

    connections
        connect(command.y, circuit.u);
    end
end
```

After 2 s, `circuit.cylinder.body.a.p` is 50.4 bar.

## Take the numbers of data sheets

![Parts and connections](diagrams/examples.parts_from_data_sheets.svg)

```scape
component parts_from_data_sheets
    % Take the numbers of data sheets
    % A pump, a valve and a pneumatic valve get their parameters from what manufacturers print.
    %
    % A valve with Kv = 1 passes 1 m^3/h of water at 1 bar. At 100 bar, oil with 873 kg/m^3 flows with
    % sqrt(100 * 1000/873) = 10.7 m^3/h or 2.60 kg/s. The pump of 28 cm^3 gives 92 % of 42 l/min, 0.563 kg/s with
    % oil of 874 kg/m^3. A pneumatic valve for 700 l/min that leave freely from 7 bar gives 700 l/min of air with
    % 1.185 kg/m^3, or 13.8 g/s.
    %

    parameters(Access = protected)
        area = fluid_power.data_sheets.area_from_kv(1, 0.64, {1e-3, 'm^2'});
        [C, b] = fluid_power.data_sheets.pneumatic_flow({700, 'l/min'}, {7, 'bar'}, {500, 'l/min'}, {7, 'bar'}, {5.6, 'bar'});
    end

    components
        oil = fluid_power.liquids.oil;                                                        % at(1, 1)
        tank = foundation.isothermal_liquid.elements.reservoir;                               % at(2, 1)
        line = foundation.isothermal_liquid.elements.reservoir(p0 = {101, 'bar'});            % at(2, 3)
        valve = fluid_power.valves.throttle(area = area);                                     % at(3, 2)
        full = foundation.signal.sources.constant;                                            % at(4, 2)
        shaft = foundation.mechanical.sources.constant_angular_velocity(w0 = {1500, 'rpm'});  % at(1, 2)
        pump = fluid_power.machines.variable_pump(displacement = {28, 'cm^3/rev'}, ...
            dp_nominal = {100, 'bar'}, efficiency_volumetric = 0.92, efficiency_total = 0.85);  % at(2, 2)
        air = foundation.gas.elements.reservoir(p0 = {7, 'bar'});                               % at(3, 3)
        room = foundation.gas.elements.reservoir;                                               % at(3, 5)
        air_valve = fluid_power.pneumatics.throttle(C = C, b = b);                              % at(3, 4)
    end

    connections
        connect(oil.A, tank.A, pump.A, valve.B);
        connect(line.A, pump.B, valve.A);
        connect(full.y, valve.s, pump.u, air_valve.s);
        connect(shaft.R, pump.R);
        connect(shaft.C, pump.C, *);
        connect(air.A, air_valve.A);
        connect(air_valve.B, room.A);
    end
end
```

After 0.1 s, `valve.mdot` is 2.6 kg/s and `pump.mdot` is 0.56 kg/s and `air_valve.mdot` is 13.8 g/s.

## Valves that keep pressures

![Parts and connections](diagrams/examples.pressure_valves.svg)

```scape
component pressure_valves
    % Valves that keep pressures
    % A pump feeds a main line, which a relief valve protects. A reducing valve feeds a second line with less
    % pressure, and a sequence valve opens a third one only when the main line is ready.
    %
    % The second line gives 9 l/min to a throttle of 2 mm^2. Its valve closes at 60 bar and needs 0.2 bar less for this
    % flow. The other 19 l/min of the pump go through the relief valve, which opens between 200 bar and 220 bar and
    % needs 0.08 of its 30 mm^2, or 201.6 bar.
    %

    components
        oil = fluid_power.liquids.oil;                                                               % at(1, 1)
        tank = fluid_power.storage.tank;                                                             % at(3, 1)
        motor = foundation.mechanical.sources.constant_angular_velocity(w0 = {1500, 'rpm'});         % at(1, 2)
        pump = fluid_power.machines.variable_pump(displacement = {20, 'cm^3/rev'});                  % at(2, 2)
        frame = foundation.mechanical.rotational.reference;                                          % at(1, 3)
        full = foundation.signal.sources.constant;                                                   % at(2, 1)
        main = foundation.isothermal_liquid.elements.constant_volume_chamber(volume = {0.5, 'l'});   % at(2, 3)
        relief = fluid_power.valves.relief_valve;                                                    % at(3, 3)
        reducer = fluid_power.valves.reducing_valve;                                                 % at(2, 4)
        small = foundation.isothermal_liquid.elements.constant_volume_chamber(volume = {0.1, 'l'});  % at(2, 5)
        user = fluid_power.valves.throttle(area = {2, 'mm^2'});                                      % at(1, 5)
        order = fluid_power.valves.sequence_valve(p_set = {80, 'bar'});                              % at(3, 4)
        late = foundation.isothermal_liquid.elements.constant_volume_chamber(volume = {0.1, 'l'});   % at(3, 5)
    end

    connections
        connect(motor.R, pump.R);
        connect(motor.C, pump.C, frame.W);
        connect(full.y, pump.u, user.s);
        connect(oil.A, tank.A, pump.A, relief.B, reducer.T, order.Y, user.B);
        connect(pump.B, main.A, relief.A, reducer.P, order.A);
        connect(reducer.A, small.A, user.A);
        connect(order.B, late.A);
    end
end
```

After 2 s, `main.p` is 203 bar and `small.p` is 60.8 bar.

## Let a cylinder return quickly

![Parts and connections](diagrams/examples.quick_return.svg)

```scape
component quick_return
    % Let a cylinder return quickly
    % A valve feeds a cylinder through a long, narrow hose. On the way back, a quick exhaust valve at the cylinder
    % lets the air out there and not through the hose, and a spring moves the piston back.
    %
    % Without pressure, the spring brings the rod back to its stop. Before, 5 bar on 12.57 cm^2 pressed it out with 628 N.
    %

    components
        supply = foundation.gas.elements.reservoir(p0 = {8, 'bar'});                                        % at(1, 1)
        room = foundation.gas.elements.reservoir;                                                           % at(3, 2)
        regulator = fluid_power.pneumatics.regulator(p_set = {5, 'bar'});                                   % at(2, 1)
        store = foundation.gas.elements.constant_volume_chamber(volume = {1, 'l'}, p.value = {5, 'bar'});   % at(3, 1)
        command = foundation.signal.sources.pulse_train(t_width = {1, 's'}, t_period = {5, 's'});           % at(1, 2)
        valve = fluid_power.pneumatics.valve_3_2;                                                           % at(2, 2)
        hose = fluid_power.pneumatics.throttle(C = {0.4, 'l/(s*bar)'});                                     % at(2, 3)
        open = foundation.signal.sources.constant;                                                          % at(1, 3)
        pipe = foundation.gas.elements.constant_volume_chamber(volume = {20, 'ml'});                        % at(3, 3)
        exhaust = fluid_power.pneumatics.quick_exhaust;                                                     % at(2, 4)
        cylinder = fluid_power.pneumatics.cylinder;                                                         % at(2, 5)
        load = foundation.mechanical.translational.mass(mass = {1, 'kg'});                                  % at(2, 6)
        spring = foundation.mechanical.translational.spring(spr_rate = {1, 'N/mm'}, x.value = {0.1, 'm'});  % at(3, 6)
        walls = foundation.thermal.sources.constant_temperature;                                            % at(1, 5)
    end

    connections
        connect(supply.A, regulator.P);
        connect(regulator.A, store.A, valve.P);
        connect(room.A, regulator.R, valve.R, exhaust.R, cylinder.B);
        connect(command.y, valve.s);
        connect(open.y, hose.s);
        connect(valve.A, hose.A);
        connect(hose.B, pipe.A, exhaust.P);
        connect(exhaust.A, cylinder.A);
        connect(cylinder.H, pipe.H, walls.B);
        connect(walls.A, *);
        connect(cylinder.R, load.M, spring.R);
        connect(cylinder.C, spring.C, *);
    end
end
```

After 2 s, `cylinder.way.x` is 0.000 m.

## The same flow at any pressure

![Parts and connections](diagrams/examples.steady_flow.svg)

```scape
component steady_flow
    % The same flow at any pressure
    % A flow control valve and a plain throttle lie side by side. The pressure in front of them rises from 50 bar to 200 bar.
    %
    % The valve keeps between 8 bar and 9 bar at its edge of 15 mm^2, whatever the pressure is: 0.64 * 15 mm^2 *
    % sqrt(2 * 9 bar/875 kg/m^3) = 26 l/min or 0.38 kg/s. The throttle of 6 mm^2 passes 0.64 * 6 mm^2 *
    % sqrt(2 * 200 bar * 877 kg/m^3) = 0.72 kg/s in the end, twice as much as at the start.
    %

    components
        oil = fluid_power.liquids.oil;                                                       % at(1, 1)
        tank = foundation.isothermal_liquid.elements.reservoir;                              % at(3, 2)
        rise = foundation.signal.sources.ramp(slope = {150, 'bar/s'}, start = {50, 'bar'});  % at(1, 2)
        pump = foundation.isothermal_liquid.sources.pressure;                                % at(2, 2)
        open = foundation.signal.sources.constant;                                           % at(1, 3)
        valve = fluid_power.valves.flow_control_valve;                                       % at(2, 3)
        plain = fluid_power.valves.throttle(area = {6, 'mm^2'});                             % at(3, 3)
    end

    connections
        connect(rise.y, pump.S);
        connect(open.y, valve.s, plain.s);
        connect(oil.A, tank.A, pump.A, valve.B, plain.B);
        connect(pump.B, valve.A, plain.A);
    end
end
```

After 1 s, `valve.edge.mdot` is 0.38 kg/s and `plain.mdot` is 0.72 kg/s.

## Two solenoids move a cylinder

![Parts and connections](diagrams/examples.switched_cylinder.svg)

```scape
component switched_cylinder
    % Two solenoids move a cylinder
    % 24 V at one solenoid move the spool of a valve, which lets a cylinder with 50 kg run out into its cushion.
    %
    % The rated current is 24 V/19.2 Ohm = 1.25 A. In the end the rod is at its stop at 0.3 m.
    %

    components
        battery = foundation.electrical.sources.dc_voltage(v0 = {24, 'V'});          % at(1, 1)
        ground = foundation.electrical.elements.reference;                           % at(2, 1)
        magnet = fluid_power.control.double_solenoid;                                % at(1, 2)
        valve = fluid_power.valves.valve_4_3(area = {5, 'mm^2'});                    % at(2, 3)
        oil = fluid_power.liquids.oil;                                               % at(3, 2)
        supply = foundation.isothermal_liquid.elements.reservoir(p0 = {51, 'bar'});  % at(1, 3)
        tank = foundation.isothermal_liquid.elements.reservoir;                      % at(3, 3)
        return_line = fluid_power.storage.filter;                                    % at(3, 4)
        clean = foundation.signal.sources.constant(c = 0);                           % at(4, 4)
        cylinder = fluid_power.cylinders.cylinder;                                   % at(2, 5)
        load = foundation.mechanical.translational.mass(mass = {50, 'kg'});          % at(2, 6)
        frame = foundation.mechanical.translational.reference;                       % at(3, 6)
    end

    connections
        connect(battery.p, magnet.pa);
        connect(battery.n, ground.V, magnet.na, magnet.pb, magnet.nb);
        connect(magnet.s, valve.s);
        connect(oil.A, tank.A, return_line.B);
        connect(supply.A, valve.P);
        connect(valve.T, return_line.A);
        connect(clean.y, return_line.clogging);
        connect(valve.A, cylinder.A);
        connect(valve.B, cylinder.B);
        connect(cylinder.R, load.M);
        connect(cylinder.C, frame.V);
    end
end
```

After 2.5 s, `magnet.coil_a.current` is 1.25 A and `load.v` is 0.000 m/s and `cylinder.way.x` is 0.300 m.

## Suck a cup empty and keep it so

![Parts and connections](diagrams/examples.vacuum_gripper.svg)

```scape
component vacuum_gripper
    % Suck a cup empty and keep it so
    % A solenoid opens a valve that feeds an ejector. The vacuum in a suction cup grows until the ejector can
    % give no more. When the supply ends, a check valve keeps it.
    %
    % The deepest vacuum is 0.85 bar, so 0.163 bar are left.
    %

    components
        pulse = foundation.electrical.sources.pulse_voltage(v_high = {24, 'V'}, t_width = {1.5, 's'}, t_period = {10, 's'});  % at(1, 1)
        ground = foundation.electrical.elements.reference;                                                                    % at(2, 1)
        magnet = fluid_power.control.solenoid;                                                                                % at(1, 2)
        supply = foundation.gas.elements.reservoir(p0 = {7, 'bar'});                                                          % at(1, 3)
        room = foundation.gas.elements.reservoir;                                                                             % at(3, 3)
        valve = fluid_power.pneumatics.valve_3_2;                                                                             % at(2, 3)
        pipe = foundation.gas.elements.constant_volume_chamber(volume = {5, 'ml'});                                           % at(1, 4)
        ejector = fluid_power.pneumatics.ejector;                                                                             % at(2, 4)
        neck = foundation.gas.elements.constant_volume_chamber(volume = {2, 'ml'});                                           % at(3, 4)
        keeper = fluid_power.pneumatics.check_valve(C = {0.5, 'l/(s*bar)'}, dp_crack = {1, 'mbar'}, dp_open = {5, 'mbar'});   % at(3, 5)
        cup = foundation.gas.elements.constant_volume_chamber(volume = {30, 'ml'});                                           % at(3, 6)
        walls = foundation.thermal.sources.constant_temperature;                                                              % at(4, 5)
    end

    connections
        connect(pulse.p, magnet.p);
        connect(pulse.n, magnet.n, ground.V);
        connect(magnet.s, valve.s);
        connect(supply.A, valve.P);
        connect(room.A, valve.R, ejector.R);
        connect(valve.A, pipe.A, ejector.P);
        connect(ejector.V, neck.A, keeper.B);
        connect(keeper.A, cup.A);
        connect(pipe.H, neck.H, cup.H, walls.B);
        connect(walls.A, *);
    end
end
```

After 2 s, `cup.p` is 0.16 bar.

## Oil of a power unit that warms up

![Parts and connections](diagrams/examples.warming_oil.svg)

```scape
component warming_oil
    % Oil of a power unit that warms up
    % A pump drives oil through a throttle. All its power warms the oil until the tank gives off as much.
    %
    % 98 % of 12 l/min through 3.2 mm^2 need 38.5 bar and, with a friction of 4 bar, 0.85 kW at the shaft. At
    % 20 W/K the oil becomes 43 K warmer than the room.
    %

    components
        unit = fluid_power.systems.power_unit;
    end
end
```

After 10 hr, `unit.T` is 336 K.
