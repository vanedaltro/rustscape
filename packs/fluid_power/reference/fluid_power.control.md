<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# fluid\_power.control

## `double_solenoid`

Two solenoids that move a spool from its middle
A voltage at pa and na moves the spool to s = 1, and one at pb and nb to s = -1. Springs bring it back to the
middle. It switches valves with three positions.

**Assumptions:** those of fluid\_power.control.solenoid\_coil. The forces of the flow are left out, and the friction
of the spool is viscous. Both springs together act like one that is relaxed in the middle.

**Equations:** mass d2x/dt2 = pull\_a - pull\_b - stiffness x - damping dx/dt, between stops at -stroke and stroke;
s = x/stroke. At x = 0 both gaps are stroke wide.
Energy: that of its parts: the coils make heat and store their fields, the spring and the spool store
theirs, and damper and stops make heat.
Limits: the stops give way by some micrometres.
The default values are typical of a valve of size 6 for 24 V.

![Parts and connections of `double_solenoid`](diagrams/fluid_power.control.double_solenoid.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `pa` | `foundation.electrical.electrical` | a+ |
| `na` | `foundation.electrical.electrical` | a- |
| `pb` | `foundation.electrical.electrical` | b+ |
| `nb` | `foundation.electrical.electrical` | b- |

| Output | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Position of the spool from -1 to 1, s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_coil` | `19.2` | `Ohm` | Resistance of each coil |
| `L_closed` | `0.4` | `H` | Inductance of each coil with a closed gap |
| `g_rest` | `3` | `mm` | Gap in the iron that stays when the plunger has arrived |
| `stroke` | `3` | `mm` | Way of the spool to each side |
| `mass` | `80` | `g` | Mass of spool and plungers |
| `stiffness` | `8` | `N/mm` | Stiffness of both springs together |
| `damping` | `20` | `N*s/m` | Damping of the spool |
| `stop_stiffness` | `1e7` | `N/m` | Stiffness of the stops |
| `stop_damping` | `500` | `N*s/m` | Damping of the stops |

| Part | Component | Meaning |
| --- | --- | --- |
| `coil_a` | [`fluid_power.control.solenoid_coil`](fluid_power.control.md#solenoid_coil) | at(1, 1) |
| `coil_b` | [`fluid_power.control.solenoid_coil`](fluid_power.control.md#solenoid_coil) | at(1, 3) |
| `spool` | `foundation.mechanical.translational.mass` | at(2, 2) |
| `spring` | `foundation.mechanical.translational.spring` | at(3, 1) |
| `friction` | `foundation.mechanical.translational.damper` | at(3, 2) |
| `ends` | `foundation.mechanical.translational.hard_stop` | at(3, 3) |
| `way` | `foundation.mechanical.sensors.translational_motion` | at(3, 4) |
| `scale` | `foundation.signal.arithmetic.gain` | at(4, 4) |

Equations:

```scape
connections
    connect(pa, coil_a.p);
    connect(na, coil_a.n);
    connect(pb, coil_b.p);
    connect(nb, coil_b.n);
    connect(coil_a.R, coil_b.C, spool.M, spring.R, friction.R, ends.R, way.R);
    connect(coil_a.C, coil_b.R, spring.C, friction.C, ends.C, way.C, *);
    connect(way.P, scale.u);
    connect(scale.y, s);
end

equations
    assert(stroke > {0, 'm'}, 'stroke must be greater than 0 m');
    assert(stiffness > {0, 'N/m'}, 'stiffness must be greater than 0 N/m');
end
```

## `solenoid`

Solenoid that moves a spool against a spring
A voltage at p and n moves the spool from s = 0 to s = 1, and the spring moves it back. It switches valves with
two positions.

**Assumptions:** those of fluid\_power.control.solenoid\_coil. The forces of the flow are left out, and the friction
of the spool is viscous.

**Equations:** mass d2x/dt2 = pull - preload - stiffness x - damping dx/dt, between stops at 0 and stroke; s = x/stroke.
Energy: that of its parts: the coil makes heat and stores its field, the spring and the spool store
theirs, and damper and stops make heat.
Limits: the stops give way by some micrometres.
The default values are typical of a switching solenoid for 24 V at a valve of size 6.

![Parts and connections of `solenoid`](diagrams/fluid_power.control.solenoid.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Position of the spool from 0 to 1, s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_coil` | `19.2` | `Ohm` | Resistance of the coil |
| `L_closed` | `0.4` | `H` | Inductance with a closed gap |
| `g_rest` | `3` | `mm` | Gap in the iron that stays when the plunger has arrived |
| `stroke` | `3` | `mm` | Way of the spool |
| `mass` | `60` | `g` | Mass of spool and plunger |
| `preload` | `12` | `N` | Force of the spring at rest |
| `stiffness` | `4` | `N/mm` | Stiffness of the spring |
| `damping` | `15` | `N*s/m` | Damping of the spool |
| `stop_stiffness` | `1e7` | `N/m` | Stiffness of the stops |
| `stop_damping` | `500` | `N*s/m` | Damping of the stops |

| Part | Component | Meaning |
| --- | --- | --- |
| `coil` | [`fluid_power.control.solenoid_coil`](fluid_power.control.md#solenoid_coil) | at(1, 1) |
| `spool` | `foundation.mechanical.translational.mass` | at(2, 1) |
| `spring` | `foundation.mechanical.translational.spring` | at(3, 1) |
| `friction` | `foundation.mechanical.translational.damper` | at(3, 2) |
| `ends` | `foundation.mechanical.translational.hard_stop` | at(3, 3) |
| `way` | `foundation.mechanical.sensors.translational_motion` | at(3, 4) |
| `scale` | `foundation.signal.arithmetic.gain` | at(4, 4) |

Equations:

```scape
connections
    connect(p, coil.p);
    connect(n, coil.n);
    connect(coil.R, spool.M, spring.R, friction.R, ends.R, way.R);
    connect(coil.C, spring.C, friction.C, ends.C, way.C, *);
    connect(way.P, scale.u);
    connect(scale.y, s);
end

equations
    assert(stroke > {0, 'm'}, 'stroke must be greater than 0 m');
    assert(preload >= {0, 'N'}, 'preload must be 0 N or more');
    assert(stiffness > {0, 'N/m'}, 'stiffness must be greater than 0 N/m');
end
```

## `solenoid_coil`

Coil with a plunger
A current pulls the plunger R forward against the housing C, whatever its direction. The force grows as the gap closes.

**Assumptions:** the iron does not saturate and has no losses. The gap decides the inductance.

**Equations:** with the gap g = gap\_start - x, the inductance is L = L\_closed g\_rest/(g\_rest + g). The force is
i^2/2 L\_closed g\_rest/(g\_rest + g)^2, and v = R\_coil i + d(L i)/dt.
fluid\_power.data\_sheets.solenoid\_coil finds R\_coil, L\_closed and g\_rest from the numbers of a data sheet.
Energy: stores L i^2/2, turns R\_coil i^2 into heat, and gives the rest to the plunger.
Limits: real coils pull less than this near the closed gap, because their iron saturates.
The default values are typical of a solenoid for 24 V and 30 W.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_coil` | `19.2` | `Ohm` | Resistance |
| `L_closed` | `0.4` | `H` | Inductance with a closed gap |
| `g_rest` | `3` | `mm` | Gap in the iron that stays when the plunger has arrived |
| `gap_start` | `3` | `mm` | Gap at x = 0 |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `current` | `0` | `A` | Current |
| `x` | `0` | `m` | Position of R relative to C |
| `speed` | `0` | `m/s` | Speed of R relative to C |
| `f` | `0` | `N` | Force from R to C |

Equations from `foundation.electrical.branch`:

```scape
branches
  i : p.i -> n.i;
end

equations
  v == p.v - n.v;
end
```

Equations:

```scape
branches
    f : R.f -> C.f;
end

intermediates(Access = private)
    reach = g_rest + gap_start - x;
    L = L_closed * g_rest / reach;
    slope = L_closed * g_rest / reach^2;
end

intermediates(Access = private, Energy = stored)
    field = L * current^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = R_coil * current^2;
end

equations
    assert(R_coil > {0, 'Ohm'} && L_closed > {0, 'H'}, 'R_coil and L_closed must be greater than 0');
    assert(g_rest > {0, 'm'} && gap_start > {0, 'm'}, 'g_rest and gap_start must be greater than 0 m');
    assert(reach > {0, 'm'}, 'the plunger went through the iron; a stop must hold it');
    current == i;
    speed == R.v - C.v;
    der(x) == speed;
    v == R_coil * i + L * der(current) + slope * speed * i;
    f == -slope * i^2 / 2;
end
```

## `spool`

Spool that follows a command
The position of the spool of a valve whose own control or pilot stage moves it, as in proportional and servo
valves. It follows the command like a mass on a spring with a damper, and not faster than the
stroke time allows.

**Assumptions:** pressure and flow do not act back on the spool.

**Equations:** dx/dt = v and dv/dt = 2 damping w\_n (v\_wanted - v), where v\_wanted = w\_n (command - x)/(2 damping) is
held between -1/t\_stroke and 1/t\_stroke, and w\_n = 2 pi f\_n. Below this limit that is the
transfer function w\_n^2/(s^2 + 2 damping w\_n s + w\_n^2).
fluid\_power.data\_sheets.spool\_dynamics finds f\_n and damping from a frequency response.
Energy: none; it only passes on signals.
Limits: with little damping the position swings beyond the command; valves hold it at the end of the stroke.
The default values are typical of a proportional valve of size 6.

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | Command, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Position of the spool relative to its stroke, s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_n` | `40` | `Hz` | Natural frequency |
| `damping` | `0.8` |  | Damping ratio |
| `t_stroke` | `15` | `ms` | Shortest time for the way from 0 to 1 |
| `s_start` | `0` |  | Position at the start |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `x` | `s_start` |  | Position |
| `v` | `0` | `1/s` | Speed |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | The spool jams where it is. Its friction is not modelled, so it stops at once. |

Equations:

```scape
equations
    assert(f_n > {0, 'Hz'}, 'f_n must be greater than 0 Hz');
    assert(damping > 0, 'damping must be greater than 0');
    assert(t_stroke > {0, 's'}, 't_stroke must be greater than 0 s');
    let
        wanted = w_n * (nozc(min(max(u, -1), 1)) - x) / (2 * damping);
        held = nozc(min(max(wanted, -1 / t_stroke), 1 / t_stroke));
    in
        der(v) == 2 * damping * w_n * (held - v);
    end
    moving : der(x) == v;
    s == x;
end

faults
    fault stuck
        % The spool jams where it is. Its friction is not modelled, so it stops at once.
        equations
            moving : der(x) == {0, '1/s'};
        end
    end
end
```
