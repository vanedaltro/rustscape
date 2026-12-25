<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# energy.generators

## `generator_set`

Generator set
An engine that turns a synchronous generator, with a governor for the speed and a control for the voltage. It forms a
three-phase grid of its own, as the supply of a site or of a house without another grid. It runs at its speed at the start.

**Assumptions:** those of driveline.engines.engine and electrical.machines.synchronous. Engine and generator sit on one stiff shaft, on
whose case the ground holds. The source of the field takes its power from outside.

**Equations:** those of its parts. The inertia is given by the time T\_run in which the nominal power P\_n would bring the resting
shaft to its speed: J = P\_n T\_run/w^2.
Energy: the engine supplies the work from its fuel, and the field some per cent of the power. The shaft stores motion and the
generator its fields. The losses of the generator are heat; those of the engine are not counted, but the fuel is.
A resistance of 100000 V\_n^2/S\_n in each phase takes 0.001 % of S\_n, so that the set can run without a load.
Limits: a load that needs more torque than the engine has slows it down until the voltage breaks down. Starting is not part of it.
The default values are typical of a small set with 15 kVA. For another size, scale torque\_map too.

![Parts and connections of `generator_set`](diagrams/energy.generators.generator_set.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.three_phase` | ~ |
| `n` | `foundation.electrical.electrical` | n |

| Output | Unit | Meaning |
| --- | --- | --- |
| `speed` | `rpm` | Speed of the shaft, w |
| `fuel_flow` | `g/s` | Fuel that the engine needs, fuel |
| `P` | `W` | Active power that leaves at a, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `S_n` | `15` | `kVA` | Nominal apparent power |
| `P_n` | `12` | `kW` | Nominal active power |
| `V_n` | `400` | `V` | Voltage between phases, effective value |
| `frequency` | `50` | `Hz` | Frequency |
| `pole_pairs` | `2` |  | Pairs of poles of the generator |
| `T_run` | `1.5` | `s` | Time in which P\_n brings the shaft to its speed |
| `droop` | `0` |  | Loss of speed at full throttle, as a share |
| `i_f0` | `2` | `A` | Field current that gives V\_n without load |
| `speeds` | `[0, 800, 1500, 2500, 3500]` | `1 by 5 array rpm` | Speeds of torque\_map |
| `throttles` | `[0, 0.25, 0.5, 0.75, 1]` | `1 by 5 array` | Throttles of torque\_map |
| `torque_map` | `[ ... 0, 0, 0, 0, 0; ... -15, 35, 65, 85, 95; ... -16, 34, 80, 108, 120; ... -18, 28, 84, 122, 138; ... -21, 18, 80, 128, 148]` | `5 by 5 array N*m` | Torque of the engine at each speed (rows) and throttle (columns) |

| Part | Component | Meaning |
| --- | --- | --- |
| `engine` | `driveline.engines.engine` | at(1, 1) |
| `flywheel` | `foundation.mechanical.rotational.inertia` | at(2, 1) |
| `machine` | `electrical.machines.synchronous` | at(3, 1) |
| `idle` | `foundation.electrical.elements.three_phase_star_load` | at(3, 0) |
| `field` | `foundation.electrical.sources.controlled_voltage` | at(3, 2) |
| `meter` | `electrical.networks.power_meter` | at(4, 1) |
| `motion` | `foundation.mechanical.sensors.rotational_motion` | at(2, 2) |
| `governor` | [`energy.generators.governor`](energy.generators.md#governor) | at(1, 2) |
| `regulator` | [`energy.generators.voltage_control`](energy.generators.md#voltage_control) | at(4, 2) |

Equations:

```scape
connections
    connect(engine.R, flywheel.I, motion.R);
    connect(flywheel.J, machine.R);
    connect(engine.C, machine.C, motion.C, *);
    connect(motion.W, governor.w);
    connect(motion.W, speed);
    connect(governor.throttle, engine.throttle);
    connect(engine.fuel_flow, fuel_flow);
    connect(machine.s, idle.p, meter.p);
    connect(meter.n, a);
    connect(machine.n, idle.n, n);
    connect(meter.V, regulator.V);
    connect(meter.P, P);
    connect(regulator.v_field, field.vT);
    connect(field.p, machine.f);
    connect(field.n, machine.g, *);
end

equations
    assert(P_n > {0, 'W'} && P_n <= S_n, 'P_n must be greater than 0 W and at most S_n');
    assert(T_run > {0, 's'}, 'T_run must be greater than 0 s');
end
```

## `governor`

Governor of an engine
Opens the throttle of an engine when it becomes slower than it should.

**Assumptions:** the throttle follows its command with the time constant T\_out.

**Equations:** with e = 1 - droop throttle - w/w\_set, wanted = K\_p e + s, limited to lower and upper,
ds/dt = K\_i (e + (limited - wanted)/K\_p) and T\_out d(throttle)/dt = limited - throttle. In steady state w = (1 - droop throttle) w\_set.
Energy: exchanges none.
The default values suit an engine with a flywheel that needs about a second to reach its speed with its nominal torque.

| Input | Unit | Meaning |
| --- | --- | --- |
| `w` | `rpm` | w |

| Output | Unit | Meaning |
| --- | --- | --- |
| `throttle` |  | u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `K_p` | `6` |  | Output for an error of 1 |
| `K_i` | `6` | `1/s` | The same for each second that the error lasts |
| `lower` | `0` |  | Smallest output |
| `upper` | `1` |  | Largest output |
| `T_out` | `0.1` | `s` | Time constant of the output |
| `start` | `0` |  | Output at the start |
| `w_set` | `1500` | `rpm` | Speed that it holds |
| `droop` | `0` |  | Loss of speed at full throttle, as a share; two sets on one grid need some |

Equations from `energy.generators.limited_control`:

```scape
intermediates(Access = private)
    wanted = K_p * e + s;
    limited = min(max(wanted, lower), upper);
end

intermediates(Access = protected)
    result = out;
end

equations
    assert(K_p > 0 && K_i >= {0, '1/s'}, 'K_p must be greater than 0 and K_i 0 1/s or more');
    assert(T_out > {0, 's'}, 'the time constant of the output must be greater than 0 s');
    der(s) == K_i * (e + (limited - wanted) / K_p);
    T_out * der(out) == limited - out;
end
```

Equations:

```scape
equations
    assert(w_set > {0, 'rad/s'}, 'w_set must be greater than 0 rad/s');
    assert(droop >= 0 && droop < 1, 'droop must be 0 or more and less than 1');
    e == 1 - droop * throttle - w / w_set;
    throttle == result;
end
```

## `voltage_control`

Voltage control of a generator
Raises the voltage of the field winding when that of the generator falls.

**Assumptions:** the source of the field follows its command with the time constant T\_out.

**Equations:** with e = 1 - V/V\_set, wanted = K\_p e + s, limited to lower and upper, ds/dt = K\_i (e + (limited - wanted)/K\_p),
T\_out dx/dt = limited - x, and v\_field = V\_field x.
Energy: exchanges none; it is a signal for a source.
The default values suit a small synchronous generator.

| Input | Unit | Meaning |
| --- | --- | --- |
| `V` | `V` | Voltage between phases, V |

| Output | Unit | Meaning |
| --- | --- | --- |
| `v_field` | `V` | vf |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `K_p` | `8` |  | Output for an error of 1 |
| `K_i` | `12` | `1/s` | The same for each second that the error lasts |
| `lower` | `0` |  | Smallest output |
| `upper` | `6` |  | Largest output |
| `T_out` | `20` | `ms` | Time constant of the output |
| `start` | `1` |  | Output at the start |
| `V_set` | `400` | `V` | Voltage between phases that it holds, effective value |
| `V_field` | `40` | `V` | Voltage of the field that gives V\_set without load |

Equations from `energy.generators.limited_control`:

```scape
intermediates(Access = private)
    wanted = K_p * e + s;
    limited = min(max(wanted, lower), upper);
end

intermediates(Access = protected)
    result = out;
end

equations
    assert(K_p > 0 && K_i >= {0, '1/s'}, 'K_p must be greater than 0 and K_i 0 1/s or more');
    assert(T_out > {0, 's'}, 'the time constant of the output must be greater than 0 s');
    der(s) == K_i * (e + (limited - wanted) / K_p);
    T_out * der(out) == limited - out;
end
```

Equations:

```scape
equations
    assert(V_set > {0, 'V'} && V_field > {0, 'V'}, 'V_set and V_field must be greater than 0 V');
    e == 1 - V / V_set;
    v_field == V_field * result;
end
```
