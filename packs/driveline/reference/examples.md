<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## A V-belt and a toothed belt

![Parts and connections](diagrams/examples.belts_in_a_row.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_torque;

component belts_in_a_row
    % A V-belt and a toothed belt
    % Each belt halves the speed. The V-belt slips by 5.4 mm/s under 60 N, the
    % toothed belt does not slip.
    %

    components
        push = constant_torque(t0 = {3, 'N*m'});
        motor = inertia(inertia = {0.01, 'kg*m^2'});
        v_belt = driveline.belts.belt_drive(radius_A = {50, 'mm'}, radius_B = {100, 'mm'}, distance = {400, 'mm'});
        middle = inertia(inertia = {0.02, 'kg*m^2'});
        toothed = driveline.belts.toothed_belt(radius_A = {20, 'mm'}, radius_B = {40, 'mm'});
        load = inertia(inertia = {0.1, 'kg*m^2'});
        machine = damper(D = {0.5, 'N*m*s/rad'});
        frame = reference;
    end

    connections
        connect(push.C, machine.C, frame.W);
        connect(push.R, motor.I);
        connect(motor.J, v_belt.A);
        connect(v_belt.B, middle.I);
        connect(middle.J, toothed.A);
        connect(toothed.B, load.I);
        connect(load.J, machine.R);
    end
end
```

After 30 s, `load.w` is 24.00 rad/s and `motor.w` is 96.11 rad/s.

## A disk brake that stops a flywheel

![Parts and connections](diagrams/examples.braked_flywheel.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_torque;

component braked_flywheel
    % A disk brake that stops a flywheel
    % 10 bar brake the flywheel of 1 kg*m^2 with 192 N*m. It stops after 1.04 s, and its
    % 20 kJ warm up the disk by 10.9 K.
    %

    components
        pressure = foundation.signal.sources.constant(c = {10, 'bar'});
        wheel = inertia(inertia = {1, 'kg*m^2'}, w.value = {200, 'rad/s'});
        brake = driveline.brakes.disk_brake(piston_area = {20, 'cm^2'}, radius = {0.12, 'm'}, friction = 0.4, heat_port = true);
        disk = foundation.thermal.elements.mass(mass = {4, 'kg'}, sp_heat = {460, 'J/(kg*K)'}, T.value = {20, 'degC'});
        frame = reference;
    end

    connections
        connect(pressure.y, brake.p);
        connect(wheel.J, brake.R);
        connect(brake.C, frame.W);
        connect(brake.H, disk.M);
    end
end
```

After 2 s, `wheel.w` is 0.00 rad/s and `disk.T` is 30.87 degC.

## A car that accelerates from 0 to 100 km/h

![Parts and connections](diagrams/examples.car_from_rest.svg)

```scape
import foundation.mechanical.rotational.*;
import driveline.controls.clutch_timing;
import driveline.clutches.disk_clutch;
import driveline.gears.simple_gear;

component car_from_rest
    % A car that accelerates from 0 to 100 km/h
    % A car of 1400 kg with front-wheel drive and a petrol engine of about 80 kW, at full
    % throttle all the time. Three clutches choose the gear: the next one closes at the
    % moment at which the last one opens, so the wheels are always driven. A separate
    % calculation in the tests of this pack, with the slip of the tyres and the
    % turning masses, gives 11.56 s for the run to 100 km/h.
    %

    parameters
        second = {3.6, 's'};  % When to change into the second gear
        third = {7.8, 's'};   % When to change into the third gear
        quick = {1, 'ms'};    % Time that a clutch takes to open or close
    end

    components
        timing1 = clutch_timing(close = {-1, 's'}, open = second, fall = quick);
        timing2 = clutch_timing(close = second, open = third, rise = quick, fall = quick);
        timing3 = clutch_timing(close = third, rise = quick);
        pedal = foundation.signal.sources.constant(c = 1);
        motor = driveline.engines.engine;
        crank = inertia(inertia = {0.15, 'kg*m^2'}, w.value = {300, 'rad/s'});
        clutch1 = disk_clutch(capacity = {160, 'N*m'});
        clutch2 = disk_clutch(capacity = {200, 'N*m'});
        clutch3 = disk_clutch(capacity = {200, 'N*m'});
        gear1 = simple_gear(ratio = 3.4, efficiency = 0.97);
        gear2 = simple_gear(ratio = 1.95, efficiency = 0.97);
        gear3 = simple_gear(ratio = 1.36, efficiency = 0.97);
        final = driveline.gears.differential(ratio = 4.1, efficiency = 0.97);
        left = inertia(inertia = {0.9, 'kg*m^2'});
        right = inertia(inertia = {0.9, 'kg*m^2'});
        rear = inertia(inertia = {1.8, 'kg*m^2'});
        tyre_left = driveline.vehicles.tyre;
        tyre_right = driveline.vehicles.tyre;
        tyre_rear = driveline.vehicles.tyre;
        half1 = foundation.signal.arithmetic.gain(K = 0.5);
        body = driveline.vehicles.vehicle_body(mass = {1400, 'kg'}, drag_area = {0.65, 'm^2'});
        frame = reference;
    end

    connections
        connect(timing1.y, clutch1.u);
        connect(timing2.y, clutch2.u);
        connect(timing3.y, clutch3.u);
        connect(pedal.y, motor.throttle);
        connect(motor.C, frame.W);
        connect(motor.R, crank.I);
        connect(crank.J, clutch1.R, clutch2.R, clutch3.R);
        connect(clutch1.C, gear1.S);
        connect(clutch2.C, gear2.S);
        connect(clutch3.C, gear3.S);
        connect(gear1.O, gear2.O, gear3.O, final.D);
        connect(final.A, left.I);
        connect(final.B, right.I);
        connect(left.J, tyre_left.A);
        connect(right.J, tyre_right.A);
        connect(rear.J, tyre_rear.A);
        connect(tyre_left.P, tyre_right.P, tyre_rear.P, body.H);
        connect(body.load_front, half1.u);
        connect(half1.y, tyre_left.load, tyre_right.load);
        connect(body.load_rear, tyre_rear.load);
    end
end
```

After 11.56 s, `body.v` is 100 km/hr.

## A shaft between two universal joints

![Parts and connections](diagrams/examples.cardan_shaft.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_angular_velocity;

component cardan_shaft
    % A shaft between two universal joints
    % The machine turns with 10 rad/s. The shaft behind the first joint, which is bent by 30 deg, runs between 8.66 rad/s and
    % 11.55 rad/s. The second joint makes the speed even again, because its fork lies a quarter of a turn ahead.
    %
    % After 1 s the fork stands at 10 rad, and the shaft has 10 rad/s * cos(30 deg)/(1 - sin(30 deg)^2 * cos(10)^2).
    %

    components
        machine = constant_angular_velocity(w0 = {10, 'rad/s'});
        first = driveline.couplings.universal_joint(bend = {30, 'deg'}, efficiency = 1);
        shaft = inertia(inertia = {0.01, 'kg*m^2'}, w.priority = priority.low);
        second = driveline.couplings.universal_joint(bend = {30, 'deg'}, efficiency = 1, angle.value = {90, 'deg'});
        wheel = inertia(inertia = {0.1, 'kg*m^2'}, w.priority = priority.low);
        load = damper(D = {1, 'N*m*s/rad'});
        frame = reference;
    end

    connections
        connect(machine.R, first.S);
        connect(first.O, shaft.I);
        connect(shaft.J, second.S);
        connect(second.O, wheel.I);
        connect(wheel.J, load.R);
        connect(machine.C, load.C, frame.W);
    end
end
```

After 1 s, `shaft.w` is 10.51 rad/s and `wheel.w` is 10.00 rad/s.

## A chain drive with a coupling and worn teeth

![Parts and connections](diagrams/examples.chain_with_coupling.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_torque;

component chain_with_coupling
    % A chain drive with a coupling and worn teeth
    % A motor with 5 N*m drives a flexible coupling, a chain from 19 to 38 teeth, and a load behind a gear with 1 deg of
    % play.
    %
    % The coupling twists by 5 N*m/(3000 N*m/rad). The chain passes on 98 % of twice the torque, 9.8 N*m, which
    % turn the load with 10 rad/s. The worn teeth touch at 0.5 deg and give way by 9.8 N*m/(1e4 N*m/rad).
    %

    components
        push = constant_torque(t0 = {5, 'N*m'});
        motor = inertia(inertia = {0.01, 'kg*m^2'});
        coupling = driveline.couplings.flexible_coupling;
        sprocket = inertia(inertia = {2e-3, 'kg*m^2'});
        chain = driveline.belts.chain;
        middle = inertia(inertia = {0.02, 'kg*m^2'});
        teeth = driveline.couplings.backlash(play = {1, 'deg'});
        load = inertia(inertia = {0.1, 'kg*m^2'});
        machine = damper(D = {0.98, 'N*m*s/rad'});
        frame = reference;
    end

    connections
        connect(push.R, motor.I);
        connect(motor.J, coupling.R);
        connect(coupling.C, sprocket.I);
        connect(sprocket.J, chain.A);
        connect(chain.B, middle.I);
        connect(middle.J, teeth.R);
        connect(teeth.C, load.I);
        connect(load.J, machine.R);
        connect(push.C, machine.C, frame.W);
    end
end
```

After 10 s, `coupling.twist` is 1.667 mrad and `teeth.angle` is 9.71 mrad and `load.w` is 10.00 rad/s.

## A clutch that starts a machine

![Parts and connections](diagrams/examples.closing_clutch.svg)

```scape
import foundation.mechanical.rotational.*;

component closing_clutch
    % A clutch that starts a machine
    % The rotor of 0.2 kg*m^2 turns with 100 rad/s when the clutch begins to pass on
    % 80 N*m to the resting load of 0.3 kg*m^2. Both have the same speed after
    % 0.15 s. Half of the energy that the clutch passes on becomes heat.
    %
    components
        pedal = foundation.signal.sources.constant(c = 1);
        rotor = inertia(inertia = {0.2, 'kg*m^2'}, w.value = {100, 'rad/s'});
        clutch = driveline.clutches.disk_clutch(capacity = {100, 'N*m'}, slip_share = 0.8, heat_port = true);
        load = inertia(inertia = {0.3, 'kg*m^2'});
        mass = foundation.thermal.elements.mass(mass = {2, 'kg'}, sp_heat = {500, 'J/(kg*K)'}, T.value = {20, 'degC'});
    end
    connections
        connect(pedal.y, clutch.u);
        connect(rotor.J, clutch.R);
        connect(clutch.C, load.I);
        connect(clutch.H, mass.M);
    end
end
```

After 0.5 s, `rotor.w` is 40.00 rad/s and `load.w` is 40.00 rad/s and `mass.T` is 20.600 degC.

## A torque converter with the turbine held

![Parts and connections](diagrams/examples.converter_at_stall.svg)

```scape
import foundation.mechanical.rotational.*;

component converter_at_stall
    % A torque converter with the turbine held
    % The brakes hold a car while its engine has full throttle. The engine speeds up until the converter takes all of its torque,
    % and the turbine pushes with twice as much.
    %
    % The converter takes 2.8e-3 N*m*s^2/rad^2 * w^2, and the engine gives 120 N*m at 1500 rpm and
    % 18 N*m more at 2500 rpm. Both are equal at 216 rad/s with 130 N*m.
    %

    components
        pedal = foundation.signal.sources.constant(c = 1);
        engine = driveline.engines.engine;
        rotor = inertia(inertia = {0.15, 'kg*m^2'}, w.value = {900, 'rpm'});
        converter = driveline.couplings.torque_converter;
        frame = reference;
    end

    connections
        connect(pedal.y, engine.throttle);
        connect(engine.R, rotor.I);
        connect(rotor.J, converter.S);
        connect(converter.O, engine.C, frame.W);
    end
end
```

After 3 s, `rotor.w` is 216 rad/s and `converter.t_S` is 130 N*m and `converter.t_O` is -260 N*m.

## A drone arm that lifts itself level

![Parts and connections](diagrams/examples.drone_arm_that_levels.svg)

```scape
component drone_arm_that_levels
    % A drone arm that lifts itself level
    % The arm hangs down at first. The controller speeds up the propeller until the arm is level.
    %
    % The weight of the arm and the motor needs (100 g + 150 g/2) * 9.81 m/s^2 = 1.717 N at the propeller, that is
    % 55.3 turns for each second and 28.4 mN*m. The motor takes 2.68 A at 3.95 V for this, which is 10.6 W.
    %

    components
        wanted = foundation.signal.sources.constant(c = {0, 'deg'});
        arm = driveline.systems.drone_arm;
    end

    connections
        connect(wanted.y, arm.wanted);
    end
end
```

After 15 s, `arm.angle` is 0.0 deg and `arm.thrust` is 1.717 N and `arm.power` is 10.6 W.

## A clutch that closes by itself

![Parts and connections](diagrams/examples.engine_with_centrifugal_clutch.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_torque;

component engine_with_centrifugal_clutch
    % A clutch that closes by itself
    % An engine with 2 N*m speeds up. Above 2500 rpm its clutch begins to take the load along, and in the end both turn alike.
    %
    % The load brakes with 5 mN*m for each rad/s, so 2 N*m keep it at 400 rad/s, or 3820 rpm.
    %

    components
        push = constant_torque(t0 = {2, 'N*m'});
        engine = inertia(inertia = {1e-3, 'kg*m^2'});
        clutch = driveline.clutches.centrifugal_clutch;
        load = inertia(inertia = {5e-3, 'kg*m^2'});
        machine = damper(D = {5e-3, 'N*m*s/rad'});
        frame = reference;
    end

    connections
        connect(push.R, engine.I);
        connect(engine.J, clutch.R);
        connect(clutch.C, load.I);
        connect(load.J, machine.R);
        connect(push.C, machine.C, frame.W);
    end
end
```

After 30 s, `engine.w` is 400 rad/s and `load.w` is 400 rad/s and `clutch.surface` is 1.

## A fan and a pump at their motors

![Parts and connections](diagrams/examples.fan_and_pump.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component fan_and_pump
    % A fan and a pump at their motors
    % The fan needs 9.88 N*m at 1450 rpm. With 5 N*m it reaches the root of 5/9.88 of this speed, which is 108.0 rad/s. The pump
    % turns with 1450 rpm and gives the numbers of its data sheet, 10 l/s and 20 m.
    %
    % The water takes 998 kg/m^3 * 9.81 m/s^2 * 10 l/s * 20 m = 1958 W along, and the pump needs 1958 W/0.7.
    %

    components
        push = constant_torque(t0 = {5, 'N*m'});
        rotor = inertia(inertia = {0.05, 'kg*m^2'});
        fan = driveline.loads.fan;
        motor = constant_angular_velocity(w0 = {1450, 'rpm'});
        pump = driveline.loads.pump;
        frame = reference;
    end

    connections
        connect(push.R, rotor.I);
        connect(rotor.J, fan.A);
        connect(motor.R, pump.A);
        connect(push.C, motor.C, frame.W);
    end
end
```

After 60 s, `rotor.w` is 108.0 rad/s and `pump.flow` is 10.00 l/s and `pump.t` is 18.42 N*m.

## A flywheel that its bearings stop

![Parts and connections](diagrams/examples.flywheel_in_bearings.svg)

```scape
import foundation.mechanical.rotational.reference;

component flywheel_in_bearings
    % A flywheel that its bearings stop
    % A flywheel of 61 kg turns with 1500 rpm. Its two bearings slow it down until it stands, and become warmer.
    %
    % It has 1.223 kg*m^2 and stores 15.09 kJ. All of it ends in 5 kg of steel, which become warmer by 6.56 K.
    %

    components
        weight = foundation.signal.sources.constant(c = {300, 'N'});
        flywheel = driveline.shafts.flywheel(w.value = {1500, 'rpm'});
        left = driveline.bearings.rolling_bearing(heat_port = true);
        right = driveline.bearings.rolling_bearing(heat_port = true);
        housing = foundation.thermal.elements.mass(mass = {5, 'kg'}, sp_heat = {460, 'J/(kg*K)'}, T.value = {20, 'degC'});
        frame = reference;
    end

    connections
        connect(weight.y, left.load, right.load);
        connect(flywheel.I, left.R);
        connect(flywheel.J, right.R);
        connect(left.C, right.C, frame.W);
        connect(left.H, right.H, housing.M);
    end
end
```

After 1.5 hr, `flywheel.w` is 0.00 rad/s and `housing.T` is 26.56 degC.

## A gear shift with two clutches

![Parts and connections](diagrams/examples.gear_shift.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_torque;

component gear_shift
    % A gear shift with two clutches
    % An engine with 100 N*m drives a load through a gear with the ratio 3. After
    % 0.2 s the first clutch opens and a second one closes, behind which the
    % ratio is 2. The second clutch slips for 0.32 s, until the engine has slowed
    % down. The 2.6 kJ that are lost warm up the clutch by 2.6 K.
    %

    components
        timing1 = driveline.controls.clutch_timing(close = {-1, 's'}, open = {0.2, 's'}, fall = {1, 'ms'});
        timing2 = driveline.controls.clutch_timing(close = {0.2, 's'}, rise = {1, 'ms'});
        push = constant_torque(t0 = {100, 'N*m'});
        engine = inertia(inertia = {0.2, 'kg*m^2'}, w.value = {300, 'rad/s'});
        clutch1 = driveline.clutches.disk_clutch(capacity = {200, 'N*m'}, heat_port = true);
        clutch2 = driveline.clutches.disk_clutch(capacity = {200, 'N*m'}, heat_port = true);
        gear1 = driveline.gears.simple_gear(ratio = 3, efficiency = 1);
        gear2 = driveline.gears.simple_gear(ratio = 2, efficiency = 1);
        load = inertia(inertia = {50, 'kg*m^2'}, w.value = {100, 'rad/s'});
        disks = foundation.thermal.elements.mass(mass = {2, 'kg'}, sp_heat = {500, 'J/(kg*K)'}, T.value = {20, 'degC'});
        frame = reference;
    end

    connections
        connect(timing1.y, clutch1.u);
        connect(timing2.y, clutch2.u);
        connect(push.C, frame.W);
        connect(push.R, engine.I);
        connect(engine.J, clutch1.R, clutch2.R);
        connect(clutch1.C, gear1.S);
        connect(clutch2.C, gear2.S);
        connect(gear1.O, gear2.O, load.I);
        connect(clutch1.H, clutch2.H, disks.M);
    end
end
```

After 1 s, `load.w` is 105.1 rad/s and `engine.w` is 210 rad/s and `disks.T` is 22.6 degC.

## A conveyor that lifts gravel

![Parts and connections](diagrams/examples.gravel_conveyor.svg)

```scape
import foundation.mechanical.rotational.reference;
import foundation.mechanical.sources.constant_angular_velocity;

component gravel_conveyor
    % A conveyor that lifts gravel
    % 30 kg/s of gravel fall onto a belt with 1.5 m/s that rises by 8 deg over 50 m.
    %
    % With the belt full, 1000 kg lie on it. It needs 45 N to speed up the gravel, 1365 N to lift it and 870 N against the friction,
    % in all 2281 N at a radius of 0.16 m.
    %

    components
        feed = foundation.signal.sources.constant(c = {30, 'kg/s'});
        drive = constant_angular_velocity(w0 = {9.375, 'rad/s'});
        belt = driveline.loads.conveyor;
        frame = reference;
    end

    connections
        connect(feed.y, belt.feed);
        connect(drive.R, belt.A);
        connect(drive.C, frame.W);
    end
end
```

After 400 s, `belt.M` is 1000 kg and `belt.delivered` is 30.0 kg/s and `belt.t` is 365 N*m.

## A hoist that holds its load without a brake

![Parts and connections](diagrams/examples.hoist_with_worm_gear.svg)

```scape
component hoist_with_worm_gear
    % A hoist that holds its load without a brake
    % The motor gets 180 V for 10 s and lifts 250 kg. Then it gets no voltage, and the worm gear holds the load.
    %
    % The rope pulls with 2452.5 N on a radius of 83 mm. The drum loses 4 %, so the wheel gives 212.0 N*m. With 40 to 1 and
    % the angles 4.5 deg of the lead and 5.471 deg of the friction, the worm needs 11.84 N*m, for which the motor takes 10.77 A. It
    % turns with (180 V - 10.77 V)/1.1 V*s/rad = 153.8 rad/s, which lifts the load by 0.319 m/s.
    %

    components
        command = foundation.signal.sources.step(after = 0, before = 1, t_step = {10, 's'});
        hoist = driveline.systems.hoist;
    end

    variables(Event = true)
        lifting = {0, 'm/s'};  % Speed after 9 s
    end

    events
        when edge(time > {9, 's'})
            lifting = hoist.speed;
        end
    end

    connections
        connect(command.y, hoist.u);
    end
end
```

After 20 s, `lifting` is 0.319 m/s and `hoist.speed` is 0.000 m/s.

## A freewheel that lets a wheel run ahead

![Parts and connections](diagrams/examples.overrunning_wheel.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_torque;

component overrunning_wheel
    % A freewheel that lets a wheel run ahead
    % The wheel turns with 10 rad/s, and 2 N*m speed up the resting drive of
    % 0.1 kg*m^2. After 0.5 s it has caught up, and both go faster together.
    %

    components
        push = constant_torque(t0 = {2, 'N*m'});
        drive = inertia(inertia = {0.1, 'kg*m^2'});
        freewheel = driveline.clutches.freewheel(drag = {0, 'N*m*s/rad'});
        wheel = inertia(inertia = {0.5, 'kg*m^2'}, w.value = {10, 'rad/s'});
        frame = reference;
    end

    connections
        connect(push.C, frame.W);
        connect(push.R, drive.I);
        connect(drive.J, freewheel.R);
        connect(freewheel.C, wheel.I);
    end
end
```

After 2 s, `wheel.w` is 15.00 rad/s and `drive.w` is 15.00 rad/s.

## A planetary gear with its ring held

![Parts and connections](diagrams/examples.planetary_drive.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_torque;

component planetary_drive
    % A planetary gear with its ring held
    % A band brake holds the ring, and a motor with 10 N*m drives the sun. With 30 and
    % 75 teeth, the carrier turns 1 + 75/30 = 3.5 times slower. It delivers
    % 34.5 N*m, because the teeth lose 2 % of what passes to the ring.
    %

    components
        force = foundation.signal.sources.constant(c = {600, 'N'});
        motor = constant_torque(t0 = {10, 'N*m'});
        sun = inertia(inertia = {0.01, 'kg*m^2'});
        gears = driveline.gears.planetary_gear(sun_teeth = 30, ring_teeth = 75);
        ring = inertia(inertia = {0.05, 'kg*m^2'});
        brake = driveline.brakes.band_brake;
        carrier = inertia(inertia = {0.5, 'kg*m^2'});
        load = damper(D = {2, 'N*m*s/rad'});
        frame = reference;
    end

    connections
        connect(force.y, brake.F);
        connect(motor.R, sun.I);
        connect(sun.J, gears.S);
        connect(gears.R, ring.I);
        connect(ring.J, brake.R);
        connect(gears.C, carrier.I);
        connect(carrier.J, load.R);
        connect(motor.C, brake.C, load.C, frame.W);
    end
end
```

After 20 s, `ring.w` is 0.00 rad/s and `carrier.w` is 17.25 rad/s and `sun.w` is 60.38 rad/s.

## A robot joint with a harmonic drive

![Parts and connections](diagrams/examples.robot_joint.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_angular_velocity;

component robot_joint
    % A robot joint with a harmonic drive
    % A motor with 3000 rpm turns a joint a hundred times slower, against a load that brakes with 31.4 N*m.
    %
    % The spring of the drive twists by 1.69 mrad. The motor gives 0.314 N*m for the load, a quarter
    % more for the teeth, which pass on 80 %, and 0.026 N*m that the drive takes without load.
    % The error of the teeth, which would let speed and twist swing a little, is switched off.
    %

    components
        motor = constant_angular_velocity(w0 = {3000, 'rpm'});
        drive = driveline.gears.harmonic_drive(error = {0, 'mrad'});
        joint = inertia(inertia = {2, 'kg*m^2'});
        load = damper(D = {10, 'N*m*s/rad'});
        frame = reference;
    end

    connections
        connect(motor.R, drive.S);
        connect(drive.O, joint.I);
        connect(joint.J, load.R);
        connect(motor.C, load.C, frame.W);
    end
end
```

After 4 s, `joint.w` is -3.14 rad/s and `drive.twist` is -1.69 mrad and `drive.t_S` is 0.419 N*m.

## A lead screw and a ball screw with a load

![Parts and connections](diagrams/examples.screws_that_hold_or_fall.svg)

```scape
import foundation.mechanical.rotational.inertia;
import foundation.mechanical.translational.weighted_mass;

component screws_that_hold_or_fall
    % A lead screw and a ball screw with a load
    % Both screws stand upright without a motor and carry 100 kg. The lead screw has a lead angle of 4.05 deg and an angle of
    % friction of 8.83 deg, so it stays where it is. The ball screw passes on 94 %, and the load turns it.
    %
    % With a = 4.550 deg and q = 0.286 deg, the ball screw gets 981 N * 10 mm * tan(a - q) = 0.731 N*m. It speeds up its own
    % 1e-3 kg*m^2 and the load, which counts as 5.9e-5 kg*m^2, by 690 rad/s^2.
    %

    components
        lead_shaft = inertia(inertia = {1e-3, 'kg*m^2'});                          % at(1, 1)
        lead_screw = driveline.gears.lead_screw;                                   % at(2, 1)
        lead_load = weighted_mass(mass = {100, 'kg'});                             % at(3, 1)
        ball_shaft = inertia(inertia = {1e-3, 'kg*m^2'});                          % at(1, 2)
        ball_screw = driveline.gears.ball_screw;                                   % at(2, 2)
        ball_load = weighted_mass(mass = {100, 'kg'}, v.priority = priority.low);  % at(3, 2)
    end

    connections
        connect(lead_shaft.J, lead_screw.S);
        connect(lead_screw.P, lead_load.M);
        connect(ball_shaft.J, ball_screw.S);
        connect(ball_screw.P, ball_load.M);
    end
end
```

After 0.1 s, `lead_load.v` is 0.000 m/s and `ball_shaft.w` is -69.0 rad/s.

## A cone clutch that lets a dog clutch close

![Parts and connections](diagrams/examples.synchronised_shift.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_angular_velocity;

component synchronised_shift
    % A cone clutch that lets a dog clutch close
    % A shaft that turns with 100 rad/s shall drive a gear that stands. The cone clutch speeds it up
    % with 27.8 N*m for 0.356 s, until 2 rad/s are missing. Then the teeth of the dog clutch find a gap and enter.
    %

    components
        force = foundation.signal.sources.step(after = {0, 'N'}, before = {200, 'N'}, t_step = {0.3555, 's'});
        lever = foundation.signal.sources.step(after = 1, before = 0, t_step = {0.3555, 's'});
        shaft = constant_angular_velocity(w0 = {100, 'rad/s'});
        cones = driveline.clutches.cone_clutch;
        dogs = driveline.clutches.dog_clutch;
        gear = inertia(inertia = {0.1, 'kg*m^2'});
        bearings = damper(D = {5e-3, 'N*m*s/rad'});
        frame = reference;
    end

    variables(Event = true)
        before = {0, 'rad/s'};  % Speed of the gear when the cones open
    end

    events
        when edge(time > {0.3555, 's'})
            before = gear.w;
        end
    end

    connections
        connect(force.y, cones.F);
        connect(lever.y, dogs.u);
        connect(shaft.R, cones.R, dogs.R);
        connect(cones.C, dogs.C, gear.I);
        connect(gear.J, bearings.R);
        connect(shaft.C, bearings.C, frame.W);
    end
end
```

After 3 s, `before` is 98.0 rad/s and `gear.w` is 100.0 rad/s and `dogs.teeth` is 1.

## A steel shaft that twists

![Parts and connections](diagrams/examples.twisted_shaft.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_torque;

component twisted_shaft
    % A steel shaft that twists
    % 500 N*m twist a solid shaft of 30 mm and 1 m by 4.50 deg. The stress at
    % its surface is 94.3 MPa.
    %

    components
        push = constant_torque(t0 = {500, 'N*m'});
        disk = inertia(inertia = {0.1, 'kg*m^2'});
        shaft = driveline.shafts.flexible_shaft(len = {1, 'm'}, outer = {30, 'mm'}, modulus = {80, 'GPa'});
        calm = damper(D = {30, 'N*m*s/rad'});
        angle = foundation.mechanical.sensors.rotational_motion;
        frame = reference;
    end

    connections
        connect(push.R, disk.I, calm.R, angle.R);
        connect(disk.J, shaft.R);
        connect(push.C, calm.C, angle.C, shaft.C, frame.W);
    end
end
```

After 5 s, `angle.A` is 4.50 deg and `shaft.stress` is 94.3 MPa.

## An open and a limited-slip differential

![Parts and connections](diagrams/examples.two_differentials.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.constant_torque;

component two_differentials
    % An open and a limited-slip differential
    % Both drive two brakes, of which one is half as strong. The open differential gives
    % both sides 19.4 N*m, so that the weaker one turns twice as fast. The
    % other one moves 5 N*m to the slower side.
    %

    components
        push1 = constant_torque(t0 = {10, 'N*m'});
        push2 = constant_torque(t0 = {10, 'N*m'});
        open = driveline.gears.differential(ratio = 4, efficiency = 0.97);
        limited = driveline.gears.differential(ratio = 4, efficiency = 0.97, locking = {10, 'N*m'});
        weak1 = damper(D = {1, 'N*m*s/rad'});
        strong1 = damper(D = {2, 'N*m*s/rad'});
        weak2 = damper(D = {1, 'N*m*s/rad'});
        strong2 = damper(D = {2, 'N*m*s/rad'});
        frame = reference;
    end

    connections
        connect(push1.R, open.D);
        connect(push2.R, limited.D);
        connect(open.A, weak1.R);
        connect(open.B, strong1.R);
        connect(limited.A, weak2.R);
        connect(limited.B, strong2.R);
        connect(push1.C, push2.C, weak1.C, strong1.C, weak2.C, strong2.C, frame.W);
    end
end
```

After 1 s, `weak1.w` is 19.40 rad/s and `strong1.w` is 9.70 rad/s and `weak2.w` is 14.40 rad/s and `strong2.w` is 12.20 rad/s.
