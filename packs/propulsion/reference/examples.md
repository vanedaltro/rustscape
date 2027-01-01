<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## A pack at 20 times its capacity

![Parts and connections](diagrams/examples.battery_climb.svg)

```scape
component battery_climb
    % A pack at 20 times its capacity
    % Six cells of 5 A*hr give 100 A for two minutes, as in a long climb. Two thirds of the charge are
    % gone, and the pack is 18 K warmer than the air.
    %

    components
        pack = propulsion.batteries.polymer_pack;                                   % at(1, 0)
        load = foundation.electrical.sources.dc_current(i0 = {100, 'A'});           % at(0, 0)
        ground = foundation.electrical.elements.reference;                          % at(0, 1)
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});  % at(1, 1)
        zero = foundation.thermal.elements.reference;                               % at(1, 2)
    end

    connections
        connect(pack.p, load.p);
        connect(pack.n, load.n, ground.V);
        connect(pack.H, air.B);
        connect(air.A, zero.H);
    end
end
```

After 120 s, `pack.soc` is 0.333 and `pack.v` is 21.4 V and `pack.T` is 316.6 K.

## A cold cell under load

![Parts and connections](diagrams/examples.battery_cold_cell.svg)

```scape
component battery_cold_cell
    % A cold cell under load
    % A cell of 5 A*hr gives 50 A at -5 degC. Its resistance is more than twice that at 25 degC, so the
    % voltage falls at once; while the cell warms up, the resistance falls again.
    %

    components
        cell = propulsion.batteries.polymer_cell(T_start = {268.15, 'K'});
        load = foundation.electrical.sources.dc_current(i0 = {50, 'A'});
        ground = foundation.electrical.elements.reference;
        air = foundation.thermal.sources.constant_temperature(T0 = {268.15, 'K'});
        zero = foundation.thermal.elements.reference;
    end

    connections
        connect(cell.p, load.p);
        connect(cell.n, load.n, ground.V);
        connect(cell.H, air.B);
        connect(air.A, zero.H);
    end
end
```

After 60 s, `cell.cell_v` is 3.82 V.

## One weak cell in a pack

![Parts and connections](diagrams/examples.battery_weak_cell.svg)

```scape
component battery_weak_cell
    % One weak cell in a pack
    % The third of six cells has 80 % of the capacity and 1.5 times the resistance of the others. It
    % becomes the emptiest and the hottest one, and ends the flight for the whole pack.
    %

    components
        pack = propulsion.batteries.separate_cells(capacity_factors = [1, 1, 0.8, 1, 1, 1], cell_factors = [1, 1, 1.5, 1, 1, 1]);
        load = foundation.electrical.sources.dc_current(i0 = {50, 'A'});
        ground = foundation.electrical.elements.reference;
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});
        zero = foundation.thermal.elements.reference;
    end

    connections
        connect(pack.p, load.p);
        connect(pack.n, load.n, ground.V);
        connect(pack.H, air.B);
        connect(air.A, zero.H);
    end
end
```

After 200 s, `pack.soc` is 0.306 and `pack.usable` is 0.97 A*hr.

## Full throttle from rest

![Parts and connections](diagrams/examples.controller_limits.svg)

```scape
component controller_limits
    % Full throttle from rest
    % The throttle jumps to its end while the motor stands. The controller holds the current of the motor just below
    % 30 A and says so with limit = 1, until the motor is fast enough that the voltage leaves less current.
    %
    % After 0.1 s the limit still holds: the current is 29.4 A. After 1 s the motor turns at
    % 981 rad/s with 22.4 A, limit is 0, and the propeller pushes with 13.7 N.
    %

    components
        battery = foundation.electrical.sources.dc_voltage(v0 = {14.8, 'V'});          % at(1, 2)
        throttle = foundation.signal.sources.constant(c = 1);                          % at(1, 1)
        controller = propulsion.controllers.speed_controller(t_ramp = {20, 'ms'});     % at(2, 2)
        motor = propulsion.motors.brushless;                                           % at(3, 2)
        rotor = foundation.mechanical.rotational.inertia(inertia = {5e-5, 'kg*m^2'});  % at(4, 1)
        propeller = propulsion.air.propeller;                                          % at(4, 2)
        air = foundation.thermal.sources.constant_temperature(T0 = {25, 'degC'});      % at(3, 3)
    end

    connections
        connect(battery.p, controller.p);
        connect(battery.n, controller.n, *);
        connect(throttle.y, controller.throttle);
        connect(controller.s, motor.s);
        connect(motor.h, controller.h);
        connect(motor.R, rotor.I, propeller.A);
        connect(motor.C, *);
        connect(propeller.P, *);
        connect(controller.H, motor.H, air.B);
        connect(air.A, *);
    end
end
```

After 0.1 s, `controller.limit` is 1.

## Sine waves between battery and propeller

![Parts and connections](diagrams/examples.controller_waves.svg)

```scape
component controller_waves
    % Sine waves between battery and propeller
    % A controller with sine waves and its motor turn a propeller with 70 % throttle. The drive contains the motor with its
    % losses in winding, iron and bearings, which warm it up.
    %
    % With sine waves, the same throttle gives less voltage than six steps do, so the motor is slower: 713 rad/s
    % instead of 756 rad/s, and 7.2 N instead of 8.1 N.
    %

    components
        battery = foundation.electrical.sources.dc_voltage(v0 = {14.8, 'V'});          % at(1, 2)
        throttle = foundation.signal.sources.constant(c = 0.7);                        % at(1, 1)
        drive = propulsion.controllers.sine_drive;                                     % at(2, 2)
        rotor = foundation.mechanical.rotational.inertia(inertia = {5e-5, 'kg*m^2'});  % at(3, 1)
        propeller = propulsion.air.propeller;                                          % at(3, 2)
        air = foundation.thermal.sources.constant_temperature(T0 = {25, 'degC'});      % at(2, 3)
    end

    connections
        connect(battery.p, drive.p);
        connect(battery.n, drive.n, *);
        connect(throttle.y, drive.throttle);
        connect(drive.R, rotor.I, propeller.A);
        connect(drive.C, *);
        connect(propeller.P, *);
        connect(drive.H, drive.M, air.B);
        connect(air.A, *);
    end
end
```

After 1 s, `drive.w` is 713 rad/s.

## Battery, controller, motor and propeller

![Parts and connections](diagrams/examples.drive_at_constant_throttle.svg)

```scape
import foundation.electrical.elements.*;

component drive_at_constant_throttle
    % Battery, controller, motor and propeller
    % Four cells of 5 A*hr feed a motor of 60 g through wires and a controller. It turns a propeller of 10 inches that stands in the air
    % at sea level. The throttle stays at 60 %, and each part has its own account of what it loses.
    %
    % The parts also show the currents of each winding, or every pulse: choose commutation or pulses for the controller and
    % windings for the motor. They then give up to 2.5 % less thrust,
    % and take minutes instead of a second. A whole flight needs the averages.
    %
    % The wires have a little inductance, which keeps the pulses out of the battery. Their current is not given at the start,
    % so that the capacitor of the controller can begin with the voltage of the battery.
    %

    components
        pack = propulsion.batteries.polymer_pack(series = 4, soc_start = 0.9);          % at(1, 2)
        wire = resistor(R = {3, 'mOhm'});                                               % at(2, 1)
        loop = inductor(l = {0.3, 'uH'}, i_L.priority = priority.none);                 % at(3, 1)
        throttle = foundation.signal.sources.constant(c = 0.6);                         % at(3, 0)
        controller = propulsion.controllers.speed_controller(v_start = {16.4, 'V'});    % at(4, 2)
        motor = propulsion.motors.brushless;                                            % at(5, 2)
        propeller = propulsion.air.propeller;                                           % at(6, 2)
        blades = foundation.mechanical.rotational.inertia(inertia = {5e-5, 'kg*m^2'});  % at(6, 1)
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});      % at(4, 3)
    end

    connections
        connect(pack.p, wire.p);
        connect(wire.n, loop.p);
        connect(loop.n, controller.p);
        connect(pack.n, controller.n, *);
        connect(throttle.y, controller.throttle);
        connect(controller.s, motor.s);
        connect(motor.h, controller.h);
        connect(motor.R, blades.I, propeller.A);
        connect(motor.C, *);
        connect(propeller.P, *);
        connect(pack.H, controller.H, motor.H, air.B);
        connect(air.A, *);
    end
end
```

After 1 s, `motor.w` is 725 rad/s and `propeller.thrust` is 7.47 N and `pack.current` is 6.83 A.

## Motor that warms up under its propeller

![Parts and connections](diagrams/examples.motor_warms_up.svg)

```scape
component motor_warms_up
    % Motor that warms up under its propeller
    % The parameters come from the numbers of a data sheet: 900 rpm/V, 0.1 Ohm between two terminals, 0.6 A without
    % load at 10 V, 18 A at most, 14 magnets and 60 g. An ideal supply of 11 V feeds the motor through a bridge with
    % six steps, and it turns a propeller of 10 inches that stands in the air.
    %
    % The motor takes less than its largest current, so the winding stays below the 120 degC that the filler assumes there.
    % The hot winding has more resistance, which costs speed: the thrust falls from 8.9 N at the start to 8.7 N.
    %

    parameters(Access = protected)
        [pole_pairs, R_s, L_s, K, t_hysteresis, k_eddy, t_bearing, J, C_winding, C_case, R_winding, R_case] = ...
            propulsion.motors.data_sheet({900, 'rpm/V'}, {0.1, 'Ohm'}, {10, 'V'}, {0.6, 'A'}, {18, 'A'}, 14, {60, 'g'});
    end

    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {11, 'V'});                                                                        % at(1, 2)
        throttle = foundation.signal.sources.constant(c = 1);                                                                                     % at(1, 1)
        bridge = propulsion.controllers.averaged_bridge(pole_pairs = pole_pairs, K_v = {900, 'rpm/V'}, R_line = {0.1, 'Ohm'}, L_line = 2 * L_s);  % at(2, 2)
        motor = propulsion.motors.brushless(pole_pairs = pole_pairs, R_s = R_s, L_s = L_s, K = K, ...
            t_hysteresis = t_hysteresis, k_eddy = k_eddy, t_bearing = t_bearing, J = J, C_winding = C_winding, ...
            C_case = C_case, R_winding = R_winding, R_case = R_case);                   % at(3, 2)
        propeller = propulsion.air.propeller;                                           % at(4, 2)
        blades = foundation.mechanical.rotational.inertia(inertia = {3e-5, 'kg*m^2'});  % at(4, 1)
        mount = foundation.mechanical.translational.reference;                          % at(5, 2)
        frame = foundation.mechanical.rotational.reference;                             % at(4, 3)
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});      % at(3, 3)
        zero = foundation.thermal.elements.reference;                                   % at(3, 4)
        ground = foundation.electrical.elements.reference;                              % at(1, 3)
    end

    connections
        connect(supply.p, bridge.p);
        connect(supply.n, bridge.n, ground.V);
        connect(throttle.y, bridge.u);
        connect(motor.h, bridge.h);
        connect(bridge.a, motor.s);
        connect(motor.R, blades.I, propeller.A);
        connect(propeller.P, mount.V);
        connect(motor.C, frame.W);
        connect(motor.H, air.B);
        connect(air.A, zero.H);
    end
end
```

After 400 s, `motor.T_winding` is 339.8 K and `propeller.thrust` is 8.65 N.

## The same propeller at sea level and at 3000 m

![Parts and connections](diagrams/examples.propeller_in_thin_air.svg)

```scape
import foundation.mechanical.sources.*;
import foundation.signal.sources.ramp;

component propeller_in_thin_air
    % The same propeller at sea level and at 3000 m
    % Two propellers turn with 6000 rpm and do not move. One stays at sea level, and the other climbs to 3000 m in 60 s. By the table of
    % the standard atmosphere, the density falls from 1.2250 to 0.90925 kg/m^3, and the thrust and the power with it.
    %
    % At rest the coefficient of thrust is 0.11, so the thrust at sea level is 0.11 * 1.225 kg/m^3 * (100/s)^2 * (0.254 m)^4 = 5.609 N, and
    % at 3000 m it is 0.74225 times as much.
    %

    components
        climb = ramp(slope = {50, 'm/s'}, t_stop = {60, 's'});  % at(1, 2)
        motor = constant_angular_velocity(w0 = {6000, 'rpm'});  % at(1, 1)
        low = propulsion.air.propeller;                         % at(2, 1)
        top = propulsion.air.propeller;                         % at(2, 2)
    end

    connections
        connect(climb.y, top.height);
        connect(motor.R, low.A, top.A);
        connect(motor.C, *);
        connect(low.P, top.P, *);
    end
end
```

After 70 s, `low.thrust` is 5.609 N and `top.thrust` is 4.163 N.

## A propeller that brakes an aircraft in a dive

![Parts and connections](diagrams/examples.propeller_turned_by_the_wind.svg)

```scape
import foundation.mechanical.sources.constant_velocity;
import foundation.mechanical.rotational.*;

component propeller_turned_by_the_wind
    % A propeller that brakes an aircraft in a dive
    % The motor is off, and only the friction of its bearings is left, 1e-5 N*m*s/rad. At 15 m/s the air keeps the propeller turning
    % that had 600 rad/s before. It slows down until the torque of the air and that of the friction are the same. The advance ratio is then
    % between 0.7 and 0.8, where the coefficient of power falls by 0.15 (J - 0.7) from 0.01 and goes below zero, and the thrust is negative.
    % Both torques are the same at J = 0.794, which is 15 m/s/(0.794 * 0.254 m) = 74.4 turns for each second.
    %

    components
        flight = constant_velocity(v0 = {15, 'm/s'});                                                         % at(3, 1)
        rotor = inertia(inertia = {2.5e-5, 'kg*m^2'}, w.value = {600, 'rad/s'}, w.priority = priority.high);  % at(1, 1)
        bearing = damper(D = {1e-5, 'N*m*s/rad'});                                                            % at(1, 2)
        blade = propulsion.air.propeller;                                                                     % at(2, 1)
    end

    connections
        connect(rotor.J, blade.A, bearing.R);
        connect(blade.P, flight.R);
        connect(bearing.C, *);
        connect(flight.C, *);
    end
end
```

After 20 s, `rotor.w` is 467 rad/s and `blade.J` is 0.794 and `blade.thrust` is -0.716 N.
