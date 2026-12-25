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
