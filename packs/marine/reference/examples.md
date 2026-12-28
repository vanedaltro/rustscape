<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## Hydraulics in an irregular sea

![Parts and connections](diagrams/examples.buoy_in_a_sea.svg)

```scape
component buoy_in_a_sea
    % Hydraulics in an irregular sea
    % The float of buoy_with_hydraulics in a sea with a significant height of 2 m and a peak period of 8 s. High and low waves follow each
    % other, and the accumulators cannot even out all of it.
    %

    parameters(ExternalAccess = observe)
        [heights, frequencies, phases] = marine.waves.sea({2, 'm'}, {8, 's'}, 40);  % Amplitudes, frequencies and phases of the waves
    end

    components
        float = marine.bodies.round_float(heights = heights, frequencies = frequencies, phases = phases, soft_start = {16, 's'});  % at(1, 1)
        hydraulics = marine.hydraulics.take_off;                                                                                   % at(1, 2)
        meter = marine.sensors.power_meter(window = {80, 's'});                                                                    % at(2, 2)
        load = foundation.electrical.elements.resistor(R = {2, 'Ohm'});                                                            % at(3, 2)
    end

    connections
        connect(float.R, hydraulics.R);
        connect(hydraulics.C, *);
        connect(hydraulics.p, meter.p);
        connect(meter.n, load.p);
        connect(hydraulics.n, load.n, meter.M, *);
    end
end
```

After 120 s, `meter.mean` is 3.04e4 W.

## A buoy with a linear generator and a resistor

![Parts and connections](diagrams/examples.buoy_with_generator.svg)

```scape
component buoy_with_generator
    % A buoy with a linear generator and a resistor
    % A round float heaves in a regular wave with a height of 2 m and a period of 8 s. Its generator feeds a resistor that is chosen
    % for the best damping of this wave.
    %

    parameters(ExternalAccess = observe)
        w = {2 * pi / 8, 'rad/s'};  % Frequency of the wave
        [more, radiated] = marine.bodies.radiation(w, {100, 'kN*s/m'}, {1.2, 'rad/s'}, {1.2, '1/s'});
        damping = marine.tuning.passive_damping(w, {400, 't'} + more, {800, 'kN/m'}, radiated);  % Best damping
    end

    components
        float = marine.bodies.round_float(frequencies = w);                                                                                       % at(1, 1)
        generator = marine.generators.linear_generator;                                                                                           % at(1, 2)
        load = foundation.electrical.elements.resistor(R = marine.tuning.load_resistance(damping, {2000, 'V*s/m'}, {0.1, 'Ohm'}, {300, 'Ohm'}));  % at(2, 2)
        meter = marine.sensors.power_meter(window = {8, 's'});
    end

    connections
        connect(float.R, generator.R);
        connect(generator.C, *);
        connect(generator.p, meter.p);
        connect(meter.n, load.p);
        connect(generator.n, load.n, meter.M, *);
    end
end
```

After 40 s, `meter.mean` is 7.63e4 W.

## A buoy with cylinder, accumulators and motor

![Parts and connections](diagrams/examples.buoy_with_hydraulics.svg)

```scape
component buoy_with_hydraulics
    % A buoy with cylinder, accumulators and motor
    % A round float heaves in a regular wave with a height of 2 m and a period of 8 s. The accumulators turn its uneven push into
    % an almost even flow through a motor, whose generator feeds a resistor.
    %

    components
        float = marine.bodies.round_float(soft_start = {8, 's'});        % at(1, 1)
        hydraulics = marine.hydraulics.take_off;                         % at(1, 2)
        meter = marine.sensors.power_meter(window = {8, 's'});           % at(2, 2)
        load = foundation.electrical.elements.resistor(R = {2, 'Ohm'});  % at(3, 2)
    end

    connections
        connect(float.R, hydraulics.R);
        connect(hydraulics.C, *);
        connect(hydraulics.p, meter.p);
        connect(meter.n, load.p);
        connect(hydraulics.n, load.n, meter.M, *);
    end
end
```

After 60 s, `meter.mean` is 8.1e4 W.

## A flap on a hinge with a rotary generator

![Parts and connections](diagrams/examples.flap_with_generator.svg)

```scape
component flap_with_generator
    % A flap on a hinge with a rotary generator
    % A flap stands on the seabed and swings in a wave of 8 s, whose moment has an amplitude of 1000 kN*m. The inertia has the water
    % that moves with it, the spring is its buoyancy and the damper the waves that it makes.
    %

    components
        wave = foundation.signal.sources.sine(amp = {1000, 'kN*m'}, frequency = {1 / 8, 'Hz'});                                                                  % at(1, 1)
        push = foundation.mechanical.sources.torque;                                                                                                             % at(2, 1)
        flap = foundation.mechanical.rotational.inertia(inertia = {5e6, 'kg*m^2'});                                                                              % at(3, 1)
        lift = foundation.mechanical.rotational.spring(spr_rate = {2e6, 'N*m/rad'});                                                                             % at(3, 2)
        water = foundation.mechanical.rotational.damper(D = {1e6, 'N*m*s/rad'});                                                                                 % at(3, 3)
        generator = marine.generators.rotary_generator;                                                                                                          % at(4, 1)
        meter = marine.sensors.power_meter(window = {8, 's'});                                                                                                   % at(5, 1)
        load = foundation.electrical.elements.resistor(R = marine.tuning.load_resistance({1.7e6, 'N*m*s/rad'}, {5000, 'V*s/rad'}, {0.1, 'Ohm'}, {300, 'Ohm'}));  % at(6, 1)
    end

    connections
        connect(wave.y, push.S);
        connect(push.R, flap.I, lift.R, water.R, generator.R);
        connect(push.C, lift.C, water.C, generator.C, *);
        connect(generator.p, meter.p);
        connect(meter.n, load.p);
        connect(generator.n, load.n, meter.M, *);
    end
end
```

After 80 s, `meter.mean` is 8.74e4 W.

## A flap that pushes a cylinder

![Parts and connections](diagrams/examples.flap_with_hydraulics.svg)

```scape
component flap_with_hydraulics
    % A flap that pushes a cylinder
    % The flap of flap_with_generator moves the rod of a hydraulic take-off through an arm of 1.5 m.
    %

    components
        wave = foundation.signal.sources.sine(amp = {1000, 'kN*m'}, frequency = {1 / 8, 'Hz'});  % at(1, 1)
        push = foundation.mechanical.sources.torque;                                             % at(2, 1)
        flap = foundation.mechanical.rotational.inertia(inertia = {5e6, 'kg*m^2'});              % at(3, 1)
        lift = foundation.mechanical.rotational.spring(spr_rate = {2e6, 'N*m/rad'});             % at(3, 2)
        water = foundation.mechanical.rotational.damper(D = {1e6, 'N*m*s/rad'});                 % at(3, 3)
        arm = foundation.mechanical.mechanisms.wheel_axle(radius = {1.5, 'm'});                  % at(4, 1)
        hydraulics = marine.hydraulics.take_off;                                                 % at(5, 1)
        meter = marine.sensors.power_meter(window = {8, 's'});                                   % at(6, 1)
        load = foundation.electrical.elements.resistor(R = {2, 'Ohm'});                          % at(7, 1)
    end

    connections
        connect(wave.y, push.S);
        connect(push.R, flap.I, lift.R, water.R, arm.A);
        connect(push.C, lift.C, water.C, *);
        connect(hydraulics.C, *);
        connect(arm.P, hydraulics.R);
        connect(hydraulics.p, meter.p);
        connect(meter.n, load.p);
        connect(hydraulics.n, load.n, meter.M, *);
    end
end
```

After 80 s, `meter.mean` is 7.8e4 W.

## A buoy that a brake holds for a part of each wave

![Parts and connections](diagrams/examples.latched_buoy.svg)

```scape
component latched_buoy
    % A buoy that a brake holds for a part of each wave
    % The same float with a generator and a resistor. At each end of its way a brake holds it for some time, so that it moves in step with a wave
    % whose period is longer than its own.
    %

    parameters(ExternalAccess = observe)
        w = {2 * pi / 8, 'rad/s'};  % Frequency of the wave
        [more, radiated] = marine.bodies.radiation(w, {100, 'kN*s/m'}, {1.2, 'rad/s'}, {1.2, '1/s'});
    end

    components
        float = marine.bodies.round_float(heights = {0.5, 'm'}, soft_start = {16, 's'});                        % at(1, 1)
        brake = marine.brakes.latch(hold_time = marine.tuning.hold_time(w, {400, 't'} + more, {800, 'kN/m'}));  % at(0, 2)
        generator = marine.generators.linear_generator;                                                         % at(1, 2)
        meter = marine.sensors.power_meter(window = {8, 's'});                                                  % at(2, 2)
        load = foundation.electrical.elements.resistor(R = {15, 'Ohm'});                                        % at(3, 2)
    end

    connections
        connect(float.R, generator.R, brake.R);
        connect(generator.C, brake.C, *);
        connect(generator.p, meter.p);
        connect(meter.n, load.p);
        connect(generator.n, load.n, meter.M, *);
    end
end
```

After 80 s, `meter.mean` is 5.18e4 W.

## A buoy that its generator brings closer to resonance

![Parts and connections](diagrams/examples.reactive_buoy.svg)

```scape
component reactive_buoy
    % A buoy that its generator brings closer to resonance
    % The same float in a smaller wave, 0.8 m high. The converter gives the generator a negative stiffness, so that the buoy moves more. For
    % a part of each wave, power flows back from the line to the buoy.
    %
    % A take-off without losses would want own_stiffness and a damping as small as radiated, and would get limit. This one takes less of
    % both, because each ampere costs something and the float must not move too far.
    %

    parameters(ExternalAccess = observe)
        w = {2 * pi / 8, 'rad/s'};  % Frequency of the wave
        [more, radiated] = marine.bodies.radiation(w, {100, 'kN*s/m'}, {1.2, 'rad/s'}, {1.2, '1/s'});
        [best_damping, own_stiffness] = marine.tuning.reactive(w, {400, 't'} + more, {800, 'kN/m'}, radiated);
        limit = marine.tuning.most_power({0.4, 'm'} * marine.waves.force(w, radiated, {1025, 'kg/m^3'}, {9.80665, 'm/s^2'}), radiated);  % Largest power from this wave
    end

    components
        float = marine.bodies.round_float(heights = {0.4, 'm'}, soft_start = {16, 's'});                          % at(1, 1)
        take_off = marine.systems.driven_generator(damping = {150, 'kN*s/m'}, stiffness = 0.85 * own_stiffness);  % at(1, 2)
        meter = marine.sensors.power_meter(window = {8, 's'});                                                    % at(2, 2)
        line = foundation.electrical.sources.dc_voltage(v0 = {3000, 'V'});                                        % at(3, 2)
    end

    connections
        connect(float.R, take_off.R);
        connect(take_off.C, *);
        connect(take_off.P, meter.p);
        connect(meter.n, line.p);
        connect(take_off.N, line.n, meter.M, *);
    end
end
```

After 80 s, `meter.mean` is 4.37e4 W.
