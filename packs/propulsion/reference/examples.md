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

## A motor loses one of its three phases

![Parts and connections](diagrams/examples.fault_lost_phase.svg)

```scape
component fault_lost_phase
    % A motor loses one of its three phases
    % One drive runs at 60 % throttle and 15 V, with the currents of each winding. With the fault drive.motor.machine.lost_phase the first winding is
    % interrupted. Only two of six steps still drive a current, so the torque comes in pulses. The run is short, and starts near the speed at
    % which the drive settles with the fault, which is 499 rad/s and 3.5 N. A healthy drive accelerates from there to 6.6 N:
    %
    % rustscape faults packs/propulsion/examples/fault_lost_phase.scape --stop "40 ms" --show drive.w --show drive.thrust
    % --fault drive.motor.machine.lost_phase
    %
    % A drive with averages has no single windings. It does not offer this fault.
    %

    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {15, 'V'});
        throttle = foundation.signal.sources.constant(c = 0.6);
        drive = propulsion.drives.propeller_drive(follows = propulsion.drives.goal.throttle, model = propulsion.controllers.detail.commutation, ...
            w_start = {500, 'rad/s'}, throttle_start = 0.6, v_start = {15, 'V'});
        air = foundation.thermal.sources.constant_temperature(T0 = {288.15, 'K'});
    end

    connections
        connect(supply.p, drive.p);
        connect(supply.n, drive.n, *);
        connect(throttle.y, drive.throttle);
        connect(air.B, drive.H);
        connect(air.A, *);
    end
end
```

After 40 ms, `drive.thrust` is 5.1 N.

## One of four drives fails

![Parts and connections](diagrams/examples.fault_one_of_four.svg)

```scape
component fault_one_of_four
    % One of four drives fails
    % A quadcopter hovers with four drives that are computed one by one. Each holds a quarter of the thrust, and no flight control
    % makes up for one that fails. Compare what is left of the thrust:
    %
    % rustscape faults packs/propulsion/examples/fault_one_of_four.scape --stop "20 s" --show quad.thrust --show quad.current
    % --show "max(quad.drive(2).propeller.shake)" --fault "quad.drive(2).controller.off(from = 10 s)"
    % --fault "quad.drive(2).controller.stuck(from = 10 s, at = 0.3)" --fault "quad.drive(2).propeller.broken_blade(from = 10 s)"
    %
    % Without its controller the drive gives nothing. Stuck at 30 % it gives 2.4 N instead of 3.7 N. With a broken blade, the motor turns faster and
    % holds the thrust; that costs current, and an unbalanced force of 90 N shakes the arm.
    %

    components
        plan = propulsion.flights.flight;                                       % at(1, 1)
        quad = propulsion.drives.quadcopter(separate = true, soc_start = 0.9);  % at(2, 1)
    end

    connections
        connect(plan.thrust, quad.demand);
        connect(plan.speed, quad.speed);
        connect(plan.height, quad.height);
    end
end
```

After 20 s, `quad.thrust` is 14.7 N.

## One weak cell ends the flight

![Parts and connections](diagrams/examples.fault_weak_cell.svg)

```scape
component fault_weak_cell
    % One weak cell ends the flight
    % A quadcopter hovers with a battery whose four cells are computed one by one. With the fault quad.pack.cell(3).weak, the third one has 80 % of
    % its capacity and 1.5 times its resistance. Compare flight_time, which is the time until the first cell is empty:
    %
    % rustscape faults packs/propulsion/examples/fault_weak_cell.scape --stop "1750 s" --show quad.flight_time --show quad.soc
    % --fault quad.pack.cell(3).weak
    %
    % The controllers see only the voltage of the whole battery, so they do not protect the weak cell.
    %

    components
        plan = propulsion.flights.flight;                            % at(1, 1)
        quad = propulsion.drives.quadcopter(separate_cells = true);  % at(2, 1)
    end

    connections
        connect(plan.thrust, quad.demand);
        connect(plan.speed, quad.speed);
        connect(plan.height, quad.height);
    end
end
```

After 1750 s, `quad.flight_time` is 1696 s.

## Twenty minutes with an aeroplane

![Parts and connections](diagrams/examples.flight_aeroplane.svg)

```scape
component flight_aeroplane
    % Twenty minutes with an aeroplane
    % One drive pulls an aeroplane from its start to 300 m, through 18 minutes of cruise with 3 N at 16 m/s, and lets it glide down. In the glide the
    % demand is 0 N: the motor turns just fast enough that the propeller neither pulls nor brakes, which takes 9 W.
    %
    % Of 32 W*hr from the cells, 17 move the aeroplane, 7.3 stay in the air behind the propeller and 3.3 in the windings of the motor.
    %

    components
        plan = propulsion.flights.flight(times = {[0, 2, 10, 100, 110, 1200, 1210, 1300, 1310], 's'}, ...
            thrust_points = {[0, 8, 6, 6, 3, 3, 0, 0, 0], 'N'}, speed_points = {[0, 2, 14, 14, 16, 16, 14, 14, 0], 'm/s'}, ...
            height_points = {[0, 0, 0, 300, 300, 300, 300, 0, 0], 'm'});  % at(1, 1)
        plane = propulsion.drives.aeroplane;                              % at(2, 1)
    end

    connections
        connect(plan.thrust, plane.demand);
        connect(plan.speed, plane.speed);
        connect(plan.height, plane.height);
    end
end
```

After 1320 s, `plane.soc` is 0.61 and `plane.E_cells` is 32 W*hr.

## Twenty minutes with a quadcopter

![Parts and connections](diagrams/examples.flight_quadcopter.svg)

```scape
component flight_quadcopter
    % Twenty minutes with a quadcopter
    % An aircraft of 1.5 kg climbs to 100 m with 3 m/s, hovers, sinks slowly and lands after 20 minutes. Each row of the table is a time with the thrust of
    % all four propellers, the speed of the air along their axes and the height. 1.5 kg need 14.7 N to hover.
    %
    % The variables of quad that begin with E are the account of the energy: of 53 W*hr from the cells, 41 stay in the air behind the propellers
    % and 5.3 in the windings of the motors. A third of the charge is left.
    %

    components
        plan = propulsion.flights.flight(times = {[0, 2, 4, 36, 38, 1100, 1102, 1200, 1202], 's'}, ...
            thrust_points = {[0, 14.7, 15.5, 15.5, 14.7, 14.7, 14.2, 14.2, 0], 'N'}, ...
            speed_points = {[0, 0, 3, 3, 0, 0, 0, 0, 0], 'm/s'}, height_points = {[0, 0, 3, 99, 100, 100, 99, 1, 0], 'm'});  % at(1, 1)
        quad = propulsion.drives.quadcopter;                                                                                 % at(2, 1)
    end

    connections
        connect(plan.thrust, quad.demand);
        connect(plan.speed, quad.speed);
        connect(plan.height, quad.height);
    end
end
```

After 1210 s, `quad.soc` is 0.33 and `quad.E_cells` is 53 W*hr.

## A quadcopter that is asked for too much

![Parts and connections](diagrams/examples.flight_short_of_thrust.svg)

```scape
component flight_short_of_thrust
    % A quadcopter that is asked for too much
    % The demand rises by 1 N each second from 14.7 N. Above about 56 N the throttle is at its end. After more than 1 % of the demand has been
    % missing for one second, the run warns with the time and with the thrust that is missing then. check.began has the time at which it began.
    %

    components
        plan = propulsion.flights.flight(times = {[0, 2, 47.3], 's'}, thrust_points = {[0, 14.7, 60], 'N'});  % at(1, 1)
        quad = propulsion.drives.quadcopter;                                                                  % at(2, 1)
    end

    connections
        connect(plan.thrust, quad.demand);
        connect(plan.speed, quad.speed);
        connect(plan.height, quad.height);
    end
end
```

After 50 s, `quad.missing` is 4.4 N.

## Hovering in thin air

![Parts and connections](diagrams/examples.flight_to_3000_m.svg)

```scape
component flight_to_3000_m
    % Hovering in thin air
    % A quadcopter hovers at sea level and, after a climb of 600 s, at 3000 m. The thrust is always 14.7 N, and the speed of the climb is left
    % out to compare only the air. Its density falls to 0.742 of that at sea level, so the motors turn faster by 1/sqrt(0.742) =
    % 1.161, and the propellers take as much more power.
    %

    components
        plan = propulsion.flights.flight(times = {[0, 2, 50, 650], 's'}, thrust_points = {[0, 14.7, 14.7, 14.7], 'N'}, ...
            height_points = {[0, 0, 0, 3000], 'm'});  % at(1, 1)
        quad = propulsion.drives.quadcopter;          % at(2, 1)
    end

    connections
        connect(plan.thrust, quad.demand);
        connect(plan.speed, quad.speed);
        connect(plan.height, quad.height);
    end
end
```

After 700 s, `quad.drive.w` is 590 rad/s.

## Half an hour to compare two simulators

![Parts and connections](diagrams/examples.flight_to_compare.svg)

```scape
component flight_to_compare
    % Half an hour to compare two simulators
    % An aeroplane starts, climbs to 1500 m, cruises, glides down with a third of the throttle, goes around and lands. The drive follows the throttle and not a
    % thrust, and nothing else takes power from the battery, so another simulator can do the same with the same throttle, speed and density of the air.
    % The page about simple models compares the result with that of a flight simulator.
    %

    components
        plan = propulsion.flights.flight(times = {[0, 2, 15, 17, 400, 403, 1700, 1702, 1850, 1852, 1856, 1858, 1895, 1897, 1900], 's'}, ...
            throttle_points = [0, 0.95, 0.95, 0.75, 0.75, 0.6, 0.6, 0.35, 0.35, 0.95, 0.95, 0.45, 0.45, 0, 0], ...
            thrust_points = {zeros(1, 15), 'N'}, speed_points = {[0, 0, 12, 14, 14, 16, 16, 15, 15, 13, 14, 12, 10, 8, 2], 'm/s'}, ...
            height_points = {[0, 0, 20, 30, 1500, 1500, 1500, 1500, 100, 100, 110, 110, 0, 0, 0], 'm'});         % at(1, 1)
        plane = propulsion.drives.aeroplane(follows = propulsion.drives.goal.throttle, P_equipment = {0, 'W'});  % at(2, 1)
    end

    connections
        connect(plan.throttle, plane.throttle);
        connect(plan.speed, plane.speed);
        connect(plan.height, plane.height);
    end
end
```

After 1900 s, `plane.soc` is 0.429.

## From a vertical start to cruise and back

![Parts and connections](diagrams/examples.flight_vtol.svg)

```scape
component flight_vtol
    % From a vertical start to cruise and back
    % Four drives lift an aircraft to 50 m and hold it until the fifth has brought it to the speed of cruise, where wings carry it. The wings are not
    % part of the model: the table says how much thrust the propellers still have to give. After ten minutes the aircraft lands vertically.
    %
    % All five drives take their current from one battery. Compare craft.P_lift with craft.P_cruise: to hover takes about three times the power of
    % cruise. craft.E_pull is the work that moves the aircraft, and craft.E_wake stays in the air behind the propellers.
    %

    components
        plan = propulsion.flights.vtol_flight;  % at(1, 1)
        craft = propulsion.drives.vtol;         % at(2, 1)
    end

    connections
        connect(plan.lift, craft.lift_demand);
        connect(plan.cruise, craft.cruise_demand);
        connect(plan.climb, craft.climb);
        connect(plan.speed, craft.speed);
        connect(plan.height, craft.height);
    end
end
```

After 660 s, `craft.soc` is 0.82 and `craft.E_cells` is 24 W*hr.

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

## Simple battery with the current of a table

![Parts and connections](diagrams/examples.simple_battery.svg)

```scape
component simple_battery
    % Simple battery with the current of a table
    % The current comes from a column of a table, and the simple battery says which voltage belongs to it. With a table of the example table_battery or of a
    % measurement, rustscape fit finds the resistance and the ends of the straight line:
    %
    % rustscape fit simple_battery.scape --data battery.csv --column "time = time" --column "current = current" --column "voltage = voltage"
    % --vary "resistance = 1 .. 200 mOhm" --vary "full_voltage = 14 .. 18 V" --vary "empty_voltage = 10 .. 16 V" --rtol 1e-9 --atol 1e-11
    %
    % The resistance alone can be found only if the ends of the line are right. With those below and the table of table_battery, it ends at the lower end of its range,
    % which has no meaning. The charge stays as it is given: with another one, another end of the line gives the same voltages.
    %

    parameters
        full_voltage = {16.8, 'V'};   % Voltage without current when it is full
        empty_voltage = {12.8, 'V'};  % The same when it is empty
        capacity = {5, 'A*hr'};       % Charge between both
        resistance = {12, 'mOhm'};    % Resistance of the whole battery
    end

    inputs
        current = {10, 'A'};  % Current out of the battery, i:left
    end

    outputs
        voltage = {0, 'V'};  % Voltage at its terminals, v:right
    end

    components
        load = foundation.electrical.sources.controlled_current;                                                                                     % at(1, 1)
        pack = propulsion.simple.battery(full_voltage = full_voltage, empty_voltage = empty_voltage, capacity = capacity, resistance = resistance);  % at(2, 1)
    end

    connections
        connect(current, load.iT);
        connect(pack.p, load.p);
        connect(pack.n, load.n, *);
    end

    equations
        voltage == pack.v;
    end
end
```

After 1200 s, `voltage` is 14.0 V.

## Simple motor at the points of a table

![Parts and connections](diagrams/examples.simple_motor.svg)

```scape
component simple_motor
    % Simple motor at the points of a table
    % Throttle, voltage and torque come from the columns of a table, and the simple motor says which speed and current belong to them. With a table of the example
    % table_motor or of a measurement, rustscape fit finds K_v, resistance and I_0:
    %
    % rustscape fit simple_motor.scape --data motor.csv --column "time = time" --column "throttle = throttle" --column "voltage = voltage"
    % --column "torque = torque" --column "speed = speed" --column "current = current" --start "1 s"
    % --vary "K_v = 300 .. 3000 rpm/V" --vary "resistance = 0.01 .. 1 Ohm" --vary "I_0 = 0 .. 5 A"
    %
    % The start leaves out the first row, in which the motor is at rest and resists with a small torque. The simple motor cannot do this if I_0 is small.
    %
    % At the values below, the motor carries 0.1 N*m/k + 0.6 A = 10.02 A, with k = 1/(900 rpm/V), and turns with 900 rpm/V (0.7 * 14.8 V - 0.1 Ohm * 10.02 A).
    %

    parameters
        K_v = {900, 'rpm/V'};       % Speed for each volt without load
        resistance = {0.1, 'Ohm'};  % Resistance of motor and controller together
        I_0 = {0.6, 'A'};           % Current without load
    end

    inputs
        throttle = 0.7;         % u:left
        voltage = {14.8, 'V'};  % Voltage of the supply, v:left
        torque = {0.1, 'N*m'};  % Torque at the shaft, t:left
    end

    outputs
        speed = {0, 'rad/s'};  % Speed of the motor, w:right
        current = {0, 'A'};    % Current from the supply, i:right
    end

    components
        supply = foundation.electrical.sources.controlled_voltage;                       % at(1, 1)
        motor = propulsion.simple.motor(K_v = K_v, resistance = resistance, I_0 = I_0);  % at(2, 1)
        brake = foundation.mechanical.sources.torque;                                    % at(3, 1)
    end

    connections
        connect(voltage, supply.vT);
        connect(supply.p, motor.p);
        connect(supply.n, motor.n, *);
        connect(throttle, motor.throttle);
        connect(motor.R, brake.C);
        connect(motor.C, brake.R, *);
        connect(torque, brake.S);
        connect(motor.current, current);
    end

    equations
        speed == motor.w;
    end
end
```

After 1 s, `speed` is 881.9 rad/s and `current` is 7.02 A.

## Discharge of a pack with two currents

![Parts and connections](diagrams/examples.table_battery.svg)

```scape
component table_battery
    % Discharge of a pack with two currents
    % Four cells of 5 A*hr give 5 A and 20 A in turn, 36 s each, until a tenth of their charge is left. The table shows the voltage over the charge, and how far it
    % falls with the current.
    %
    % rustscape run table_battery.scape --stop "1296 s" --interval "6 s" --record "*" -o battery.csv
    % writes the table, and the example simple_battery finds the numbers of a simple battery from it.
    %

    outputs
        current = {0, 'A'};  % Current out of the battery, i:right
        voltage = {0, 'V'};  % Voltage at its terminals, v:right
        soc = 1;             % State of charge, soc:right
    end

    components
        pulses = propulsion.tables.load_pulses;                                     % at(0, 1)
        load = foundation.electrical.sources.controlled_current;                    % at(1, 1)
        pack = propulsion.batteries.polymer_pack(series = 4);                       % at(2, 1)
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});  % at(2, 2)
    end

    connections
        connect(pulses.current, load.iT, current);
        connect(pack.p, load.p);
        connect(pack.n, load.n, *);
        connect(pack.H, air.B);
        connect(air.A, *);
        connect(pack.soc, soc);
    end

    equations
        voltage == pack.v;
    end
end
```

After 1296 s, `soc` is 0.101 and `voltage` is 14.3 V.

## Map of a motor with its controller

![Parts and connections](diagrams/examples.table_motor.svg)

```scape
import foundation.mechanical.sources.angular_velocity;
import foundation.electrical.sources.dc_voltage;

component table_motor
    % Map of a motor with its controller
    % A motor of 60 g and its controller go through 54 pairs of throttle and speed at 14.8 V, one each second, with currents of the battery from 0.2 A to 18 A. Row k of
    % the table shows point k. The heat capacities are so large that motor and controller stay at 40 degC,
    % a temperature in the middle of a flight.
    %
    % rustscape run table_motor.scape --stop "54 s" --interval "1 s" --record "*" -o motor.csv
    % writes the table, and the example simple_motor finds the three numbers of a simple motor from it.
    %

    parameters
        T_motor = {313.15, 'K'};  % Temperature of motor and controller
    end

    outputs
        throttle = 0;          % u:right
        voltage = {0, 'V'};    % Voltage of the supply, v:right
        speed = {0, 'rad/s'};  % Speed of the motor, w:right
        current = {0, 'A'};    % Current from the supply, i:right
        torque = {0, 'N*m'};   % Torque at the shaft, t:right
    end

    components
        points = propulsion.tables.motor_points;                                                                  % at(0, 1)
        supply = dc_voltage(v0 = {14.8, 'V'});                                                                    % at(1, 2)
        controller = propulsion.controllers.speed_controller(C_body = {1e9, 'J/K'}, T_start = T_motor);           % at(2, 2)
        motor = propulsion.motors.brushless(C_winding = {1e9, 'J/K'}, C_case = {1e9, 'J/K'}, T_start = T_motor);  % at(3, 2)
        brake = angular_velocity;                                                                                 % at(4, 2)
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});                                % at(2, 3)
    end

    connections
        connect(supply.p, controller.p);
        connect(supply.n, controller.n, *);
        connect(points.throttle, controller.throttle, throttle);
        connect(points.speed, brake.S, speed);
        connect(controller.s, motor.s);
        connect(motor.h, controller.h);
        connect(motor.R, brake.R);
        connect(motor.C, brake.C, *);
        connect(controller.H, motor.H, air.B);
        connect(air.A, *);
    end

    equations
        voltage == supply.v;
        current == -supply.i;
        torque == brake.t;
    end
end
```

After 54 s, `speed` is 1004 rad/s and `torque` is 0.208 N*m.

## Coefficients of a propeller as a table

![Parts and connections](diagrams/examples.table_propeller.svg)

```scape
component table_propeller
    % Coefficients of a propeller as a table
    % A propeller of 10 inches turns with 6000 rpm while the air comes faster from point to point, one each second. Thrust and power give the
    % coefficients CT and CP at ten advance ratios J.
    %
    % rustscape run table_propeller.scape --stop "9 s" --interval "1 s" --record J --record "C*" -o propeller.csv
    % writes the table.
    %

    outputs
        J = 0;   % Advance ratio, J:right
        CT = 0;  % Coefficient of thrust, CT:right
        CP = 0;  % Coefficient of power, CP:right
    end

    components
        stand = propulsion.tables.propeller_stand;                                    % at(0, 1)
        propeller = propulsion.air.propeller(air = propulsion.air.air_source.given);  % at(1, 1)
    end

    connections
        connect(stand.A, propeller.A);
        connect(propeller.P, *);
        connect(stand.wind, propeller.wind);
        connect(propeller.thrust, stand.thrust);
        connect(propeller.power, stand.power);
        connect(stand.J, J);
        connect(stand.CT, CT);
        connect(stand.CP, CP);
    end
end
```

After 5 s, `J` is 0.5 and `CT` is 0.047 and `CP` is 0.033.
