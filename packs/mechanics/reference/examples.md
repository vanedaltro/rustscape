<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## Press with a feeding table

![Parts and connections](diagrams/examples.bench_press.svg)

```scape
component bench_press
    % Press with a feeding table
    % The motor of this press gives less than 50 W on average. Its flywheel gives the 9.5 kN
    % at the lowest point of each stroke. After 2.2 seconds, the table has made three steps.
    %

    components
        press = mechanics.systems.press;
    end
end
```

After 2.2 s, `press.table_angle` is 180.0 deg and `press.wheel.w` is 8.951 rad/s.

## Crank that passes its dead points

![Parts and connections](diagrams/examples.crank_through_dead_points.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component crank_through_dead_points
    % Crank that passes its dead points
    % A flywheel carries a slide of 5 kg back and forth. The slide stands still at both
    % dead points, and the wheel gives its energy back and takes it again.
    %

    components
        wheel = driveline.shafts.flywheel(outer = {0.2, 'm'}, w.value = {120, 'rpm'});
        link = mechanics.linkages.slider_crank(angle.value = {90, 'deg'});
        slide = foundation.mechanical.translational.mass(mass = {5, 'kg'}, v.priority = priority.low);
        guide = mechanics.guides.linear_guide;
        frame = foundation.mechanical.translational.reference;
    end

    connections
        connect(wheel.I, link.S);
        connect(link.P, slide.M, guide.R);
        connect(link.G, guide.C, frame.V);
    end
end
```

After 2 s, `link.angle` is 26.16 rad and `wheel.w` is 11.97 rad/s.

## Pulley block that lifts 100 kg

![Parts and connections](diagrams/examples.hoist_with_pulley_block.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component hoist_with_pulley_block
    % Pulley block that lifts 100 kg
    % A winch draws in the rope with 0.2 m/s. Four falls lift the load four times slower, and
    % the winch needs a little more than a quarter of its weight.
    %

    components
        winch = constant_velocity(v0 = {0.2, 'm/s'});
        block = mechanics.ropes.pulley_block(damping_time = {100, 'ms'});
        load = foundation.mechanical.translational.weighted_mass(mass = {100, 'kg'});
        frame = foundation.mechanical.translational.reference;
    end

    connections
        connect(winch.R, block.P);
        connect(winch.C, frame.V);
        connect(block.L, load.M);
    end
end
```

After 3 s, `load.v` is 0.05000 m/s and `block.F` is 271.3 N.

## Table that turns in steps

![Parts and connections](diagrams/examples.indexing_table.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component indexing_table
    % Table that turns in steps
    % A Geneva drive turns a table by 60 degrees for each turn of its driver. In between the
    % table stands still. In the middle of a step it is as fast as the driver.
    %

    components
        motor = constant_angular_velocity(w0 = {30, 'rpm'});
        feed = mechanics.linkages.geneva;
        table = inertia(inertia = {0.5, 'kg*m^2'});
        counter = foundation.mechanical.sensors.rotational_motion;
        frame = reference;
    end

    connections
        connect(motor.R, feed.S);
        connect(feed.O, table.I, counter.R);
        connect(motor.C, counter.C, frame.W);
    end
end
```

After 7 s, `counter.A` is -3.665 rad and `table.w` is -3.142 rad/s.

## Load on a gas spring

![Parts and connections](diagrams/examples.lid_on_a_gas_spring.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component lid_on_a_gas_spring
    % Load on a gas spring
    % A gas spring of 400 N lifts a load of 300 N from its inner stop, slowly because of the
    % oil at the end of its rod.
    %

    components
        load = constant_force(f0 = {300, 'N'});
        lid = foundation.mechanical.translational.mass(mass = {30, 'kg'});
        spring = mechanics.springs.gas_spring(x.value = {200, 'mm'});
        frame = foundation.mechanical.translational.reference;
    end

    connections
        connect(load.R, lid.M);
        connect(lid.N, spring.R);
        connect(load.C, spring.C, frame.V);
    end
end
```

After 0.5 s, `spring.x` is 82.14 mm and `spring.f` is 293.7 N.

## Lift with a counterweight

![Parts and connections](diagrams/examples.lift_with_counterweight.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component lift_with_counterweight
    % Lift with a counterweight
    % A cabin of 400 kg with 200 kg inside goes up with 1 m/s. The counterweight of 500 kg
    % leaves only 100 kg for the motor.
    %

    components
        plan = foundation.signal.sources.ramp(slope = {1, 'm/s^2'}, start = {0, 'm/s'}, t_stop = {1, 's'});
        motor = velocity;
        cabin = foundation.mechanical.translational.weighted_mass(mass = {600, 'kg'});
        weight = mechanics.ropes.counterweight(mass = {500, 'kg'}, stiffness = {2e7, 'N'}, len = {20, 'm'}, damping_time = {20, 'ms'});
        frame = foundation.mechanical.translational.reference;
    end

    connections
        connect(plan.y, motor.S);
        connect(motor.R, cabin.M);
        connect(motor.C, frame.V);
        connect(cabin.M, weight.P);
    end
end
```

After 3 s, `weight.F` is 4905 N and `motor.f` is -981.0 N.

## Capstan that draws a load

![Parts and connections](diagrams/examples.load_on_a_capstan.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component load_on_a_capstan
    % Capstan that draws a load
    % A slow drum with a rope around it one and a half times draws 100 kg over the ground. The
    % hand at the loose end holds only 50 N; the friction adds the rest.
    %

    components
        plan = foundation.signal.sources.ramp(slope = {2, 'rad/s^2'}, start = {0, 'rad/s'}, t_stop = {1, 's'});
        motor = angular_velocity;
        drum = mechanics.ropes.capstan;
        long_rope = mechanics.ropes.rope(len = {20, 'm'});
        load = foundation.mechanical.translational.mass(mass = {100, 'kg'});
        ground = foundation.mechanical.translational.damper(D = {1000, 'N*s/m'});
        short_rope = mechanics.ropes.rope(len = {2, 'm'});
        end_mass = foundation.mechanical.translational.mass(mass = {0.5, 'kg'});
        hand = constant_force(f0 = {50, 'N'});
        frame = reference;
        floor = foundation.mechanical.translational.reference;
    end

    connections
        connect(plan.y, motor.S);
        connect(motor.R, drum.S);
        connect(motor.C, frame.W);
        connect(load.M, ground.R);
        connect(load.N, long_rope.C);
        connect(long_rope.R, drum.A);
        connect(drum.B, short_rope.C);
        connect(short_rope.R, end_mass.M);
        connect(end_mass.N, hand.R);
        connect(hand.C, ground.C, floor.V);
    end
end
```

After 8 s, `load.v` is 0.1549 m/s and `drum.F_A` is 154.9 N and `drum.slip` is 0.04507 m/s.

## Machine that a tuned damper calms

![Parts and connections](diagrams/examples.machine_with_tuned_damper.svg)

```scape
component machine_with_tuned_damper
    % Machine that a tuned damper calms
    % A force of 100 N shakes a machine of 100 kg at its natural frequency of 10 Hz. Without
    % the damper of 5 kg it would swing more and more; with it, the machine moves by
    % less than 1.7 mm in both directions.
    %

    parameters(Access = private)
        [frequency, damping] = mechanics.data_sheets.tuned_damper({100, 'kg'}, {10, 'Hz'}, {5, 'kg'});
    end

    components
        wave = foundation.signal.sources.sine(amp = {100, 'N'}, frequency = {10, 'Hz'});
        shaker = foundation.mechanical.sources.force;
        machine = foundation.mechanical.translational.mass(mass = {100, 'kg'});
        feet = foundation.mechanical.translational.spring(spr_rate = {394.8, 'N/mm'});
        small = mechanics.mounts.tuned_damper(mass = {5, 'kg'}, frequency = frequency, damping = damping);
        floor = foundation.mechanical.translational.reference;
    end

    connections
        connect(wave.y, shaker.S);
        connect(shaker.R, machine.M, feet.R);
        connect(machine.N, small.M);
        connect(shaker.C, feet.C, floor.V);
    end
end
```

After 3 s, `feet.x` is -1.453 mm and `small.x` is -1.452 mm.

## Slide that is stopped softly

![Parts and connections](diagrams/examples.slide_meets_its_stop.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component slide_meets_its_stop
    % Slide that is stopped softly
    % A slide of 20 kg arrives with 1 m/s. The damped stop needs about 400 N over its way,
    % and its spring comes out again.
    %

    components
        slide = foundation.mechanical.translational.mass(mass = {20, 'kg'}, v.value = {1, 'm/s'});
        guide = mechanics.guides.linear_guide(preload = {100, 'N'}, seal = {0, 'N'});
        stop = mechanics.guides.damped_stop(x.value = {-100, 'mm'});
        frame = foundation.mechanical.translational.reference;
    end

    connections
        connect(slide.M, guide.R);
        connect(slide.N, stop.R);
        connect(guide.C, stop.C, frame.V);
    end
end
```

After 0.12 s, `stop.f` is 359.7 N and `slide.v` is 0.6244 m/s.

## Clamp with a toggle

![Parts and connections](diagrams/examples.toggle_clamp.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component toggle_clamp
    % Clamp with a toggle
    % A hand pushes the knee of a clamp with 100 N. Near its line, the clamp presses the
    % stiff workpiece with 7.5 times this force.
    %

    components
        hand = constant_force(f0 = {100, 'N'});
        knee = foundation.mechanical.translational.mass(mass = {0.2, 'kg'});
        grease = foundation.mechanical.translational.damper(D = {200, 'N*s/m'});
        link = mechanics.linkages.toggle(first = {60, 'mm'}, second = {60, 'mm'}, height.value = {5, 'mm'});
        piece = foundation.mechanical.translational.spring(spr_rate = {5000, 'N/mm'});
        frame = foundation.mechanical.translational.reference;
    end

    connections
        connect(hand.R, knee.M, grease.R, link.K);
        connect(link.P, piece.R);
        connect(hand.C, grease.C, link.G, piece.C, frame.V);
    end
end
```

After 1 s, `piece.f` is 746.8 N and `link.height` is 4.008 mm.

## Valve on a cam

![Parts and connections](diagrams/examples.valve_with_cam.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component valve_with_cam
    % Valve on a cam
    % A cam lifts a valve of 0.1 kg against its spring, 10 times in a second. At 50 ms the
    % valve is fully open.
    %

    components
        shaft = constant_angular_velocity(w0 = {600, 'rpm'});
        cam = mechanics.linkages.cam(lift = {9, 'mm'}, rise = {70, 'deg'}, dwell = {0, 'deg'}, fall = {70, 'deg'}, angle.value = {-110, 'deg'});
        valve = foundation.mechanical.translational.mass(mass = {0.1, 'kg'});
        valve_spring = mechanics.springs.coil_spring(turns = 5, x.value = {8, 'mm'});
        frame = foundation.mechanical.translational.reference;
        ground = reference;
    end

    connections
        connect(shaft.R, cam.S);
        connect(shaft.C, ground.W);
        connect(cam.P, valve.M);
        connect(valve.N, valve_spring.R);
        connect(cam.G, valve_spring.C, frame.V);
    end
end
```

After 50 ms, `valve_spring.x` is 16.97 mm and `cam.f` is -175.9 N.

## Ratchet that holds a load

![Parts and connections](diagrams/examples.winch_with_ratchet.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component winch_with_ratchet
    % Ratchet that holds a load
    % A hand pulls a drum forward for one second and then lets go. The load turns it back to
    % the last tooth, where the pawl holds it.
    %

    components
        pull = foundation.signal.sources.step(before = {30, 'N*m'}, after = {0, 'N*m'}, t_step = {1, 's'});
        hand = torque;
        load = constant_torque(t0 = {-10, 'N*m'});
        drum = inertia(inertia = {0.2, 'kg*m^2'});
        oil = damper(D = {10, 'N*m*s/rad'});
        ratchet = mechanics.linkages.ratchet;
        frame = reference;
    end

    connections
        connect(pull.y, hand.S);
        connect(hand.R, load.R, drum.I, oil.R, ratchet.R);
        connect(hand.C, load.C, oil.C, ratchet.C, frame.W);
    end
end
```

After 3 s, `ratchet.seat` is 7.000 and `ratchet.angle` is 1.832 rad.

## Wiper with a four-bar linkage

![Parts and connections](diagrams/examples.wiper.svg)

```scape
import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;

component wiper
    % Wiper with a four-bar linkage
    % A motor turns the crank all around, and the blade swings back and forth. The losses of
    % the blade grow with its speed. After one and a half turns the crank lies in line with
    % the frame, and the blade turns with 30/(150 + 30) of its speed.
    %

    components
        motor = constant_angular_velocity(w0 = {45, 'rpm'});
        link = mechanics.linkages.four_bar(crank = {30, 'mm'}, coupler = {150, 'mm'}, rocker = {60, 'mm'}, frame = {150, 'mm'});
        blade = inertia(inertia = {0.02, 'kg*m^2'}, w.priority = priority.low);
        rubber = damper(D = {0.5, 'N*m*s/rad'});
        frame = reference;
    end

    connections
        connect(motor.R, link.S);
        connect(link.O, blade.I, rubber.R);
        connect(motor.C, rubber.C, frame.W);
    end
end
```

After 2 s, `link.w_O` is 0.7854 rad/s.
