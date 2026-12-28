<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.drivers

## `detail`

How closely a driver is modelled

| Choice | Value | Meaning |
| --- | --- | --- |
| `averages` | `1` | Averages over the pulses, without their events |
| `pulses` | `2` | Every pulse |

## `gate_driver`

Gate driver
Switches the gate of a transistor quickly with a large current, as a logic level asks for it. The input has its own ground g, so with an isolated or lifted supply it also drives an upper transistor.

**Assumptions:** those of electronics.digital.input\_pin and electronics.digital.output\_pin.

**Equations:** y is connected to p through V\_test/I\_source for high and to n through V\_test/I\_sink for low, at t\_rise or t\_fall after a - g crosses V\_high or V\_low. Below V\_off of the supply y is open towards p and rests at n through R\_down.
It starts at V\_on.
Energy: that of its parts, which make heat.
Limits: the current is that of a resistance, and largest at the first moment.
The default values are typical of a part for 1 A. A longer t\_rise than t\_fall gives a dead time between two drivers.

![Parts and connections of `gate_driver`](diagrams/electronics.drivers.gate_driver.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.electrical` | a |
| `g` | `foundation.electrical.electrical` | gnd |
| `y` | `foundation.electrical.electrical` | y |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_test` | `12` | `V` | Supply for which I\_source and I\_sink hold |
| `I_source` | `1` | `A` | Largest current out of y |
| `I_sink` | `1.5` | `A` | Largest current into y |
| `t_rise` | `60` | `ns` | Time until y goes high |
| `t_fall` | `50` | `ns` | Time until y goes low |
| `V_high` | `2` | `V` | Threshold of the input for high |
| `V_low` | `0.8` | `V` | Threshold of the input for low |
| `V_on` | `8.5` | `V` | Supply from which on it works |
| `V_off` | `8` | `V` | Supply below which it stops |
| `I_own` | `0.3` | `mA` | Current that it needs itself |
| `R_in` | `200` | `kOhm` | Resistance from a to g |
| `R_down` | `100` | `kOhm` | Resistance from y to n |

| Part | Component | Meaning |
| --- | --- | --- |
| `entry` | [`electronics.digital.input_pin`](electronics.digital.md#input_pin) | at(1, 1) |
| `own` | `foundation.electrical.sources.dc_voltage` | at(1, 0) |
| `stage` | [`electronics.digital.output_pin`](electronics.digital.md#output_pin) | at(2, 1) |
| `down` | `foundation.electrical.elements.resistor` | at(3, 1) |

Equations:

```scape
connections
    connect(a, entry.a);
    connect(own.p, entry.p);
    connect(g, entry.n, own.n);
    connect(entry.level, stage.level);
    connect(p, stage.p);
    connect(stage.y, down.p, y);
    connect(n, stage.n, down.n);
end

equations
    assert(V_test > {0, 'V'} && I_source > {0, 'A'} && I_sink > {0, 'A'}, 'V_test, I_source and I_sink must be greater than 0');
end
```

## `motor_bridge`

Bridge for a brushed motor
Two half bridges that connect a motor between a and b in both directions. The signal u from -1
to 1 sets the average voltage of a above b as a share of the supply. With u = 0, both
sides are at n, which brakes the motor. If enable is 0.5 or less, all switches are open and
the motor turns freely.

**Assumptions:** those of electronics.drivers.phase\_leg. One side is chopped with the frequency f\_pwm while
the other one stays at n, and the current goes on through the switches in between. There is no
dead time and no limit of the current.

**Equations:** v\_a - v\_b = u v - 2 R\_on i on average, for a current i out of a.
Energy: that of the two half bridges, which only make heat.
The default values are typical of a small integrated driver.

![Parts and connections of `motor_bridge`](diagrams/electronics.drivers.motor_bridge.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `a` | `foundation.electrical.electrical` | a |
| `b` | `foundation.electrical.electrical` | b |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |
| `enable` |  | on |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat of all switches, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `electronics.drivers.detail.averages` | [`electronics.drivers.detail`](electronics.drivers.md#detail): `averages`, `pulses` | Averages, or every pulse |
| `f_pwm` | `20` | `kHz` | Frequency of the pulses |
| `R_on` | `0.1` | `Ohm` | Resistance of a closed switch |
| `V_diode` | `0.7` | `V` | Voltage at which the diode of a switch begins to conduct |
| `R_diode` | `0.05` | `Ohm` | Resistance of a conducting diode |

| Part | Component | Meaning |
| --- | --- | --- |
| `logic` | `electronics.drivers.bridge_logic` | at(1, 1) |
| `leg_a` | [`electronics.drivers.phase_leg`](electronics.drivers.md#phase_leg) | at(2, 1) |
| `leg_b` | [`electronics.drivers.phase_leg`](electronics.drivers.md#phase_leg) | at(2, 2) |

Equations:

```scape
connections
    connect(p, leg_a.p, leg_b.p);
    connect(n, leg_a.n, leg_b.n);
    connect(leg_a.a, a);
    connect(leg_b.a, b);
end

connections
    connect(u, logic.u);
    connect(enable, logic.enable);
    connect(logic.a, leg_a.share);
    connect(logic.b, leg_b.share);
    connect(logic.on, leg_a.on, leg_b.on);
end

equations
    heat == leg_a.heat + leg_b.heat;
end
```

## `phase_leg`

Two switches that connect a wire to the supply, to ground or to nothing
The half bridge from which all drivers of this package are made. While on is above 0.5, it
connects a to p for the share of the time and to n for the rest. Otherwise both
switches are open, and a current that still flows takes the diodes of the switches.

**Assumptions:** the switches are transistors that conduct in both directions, and change without
time and losses. A share between 0 and 1 stands for the average over pulses.

**Equations:** with v the voltage of p above n, a.v - n.v = share v - R\_on i and i\_p = share i,
where i flows out of a. While both switches are open, each diode conducts
(u - V\_diode)/R\_diode if its voltage u is above V\_diode, and each switch leaks G\_off.
Energy: stores none; what enters and does not leave is heat, R\_on i^2 while it is on.
Limits: the voltage of p above n must not be negative.
The default values are typical of a small integrated driver.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `a` | `foundation.electrical.electrical` | a |

| Input | Unit | Meaning |
| --- | --- | --- |
| `share` |  | share |
| `on` |  | on |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |
| `current` | `A` | Current out of a, i |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `R_on` | `0.1` | `Ohm` | Resistance of a closed switch |
| `V_diode` | `0.7` | `V` | Voltage at which a diode begins to conduct |
| `R_diode` | `0.05` | `Ohm` | Resistance of a conducting diode |
| `G_off` | `1e-6` | `1/Ohm` | Conductance of an open switch |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `i` | `0` | `A` | Current out of a |
| `i_p` | `0` | `A` | Current into p |
| `i_n` | `0` | `A` | Current into n |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `dead` |  |  | Both switches stay open, as without the voltage for their gates. The diodes still work. |

Equations from `driveline.heated`:

```scape
if heat_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    variables
        Q = {0, 'W'};  % Heat flow from the port H into the part
    end
    branches
        Q : H.Q -> *;
    end
    equations
        Q == -heat;
    end
end
```

Equations:

```scape
branches
    i : * -> a.i;
    i_p : p.i -> *;
    i_n : n.i -> *;
end

intermediates(Access = private)
    active = on;  % Above 0.5 while the switches work
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = p.v * i_p + n.v * i_n - a.v * i;
end

equations
    assert(R_on > {0, 'Ohm'} && R_diode > {0, 'Ohm'}, 'R_on and R_diode must be greater than 0 Ohm');
    assert(V_diode >= {0, 'V'}, 'V_diode must be 0 V or more');
    assert(G_off > {0, '1/Ohm'}, 'G_off must be greater than 0 1/Ohm');
    assert(p.v - n.v > {-0.1, 'V'}, 'the voltage of p above n must not be negative');
    i == i_p + i_n;
    heat == warmth;
    current == i;
    let
        s = min(max(share, 0), 1);
        above = a.v - p.v;
        below = n.v - a.v;
    in
        if active > 0.5
            a.v - n.v == s * (p.v - n.v) - R_on * i;
            i_p == s * i;
        else
            i_p == -(if above > V_diode, (above - V_diode) / R_diode else {0, 'A'} end) - G_off * above;
            i_n == (if below > V_diode, (below - V_diode) / R_diode else {0, 'A'} end) + G_off * below;
        end
    end
end

faults
    fault dead
        % Both switches stay open, as without the voltage for their gates. The diodes still work.
        changes
            active = 0;
        end
    end
end
```

## `six_step_bridge`

Three-phase bridge with six steps
Drives a brushless motor by its Hall sensors: of its three windings two carry the current,
and the third is open. The signal u from -1 to 1 sets the average voltage between the two as a share
of the supply, and its sign the direction. If enable is 0.5 or less, all
switches are open.

**Assumptions:** those of electronics.drivers.phase\_leg. The upper side is chopped with the frequency
f\_pwm, and the lower side stays at n. The signals of the sensors act at once. When a
winding is opened, its current ends through the diodes.

**Equations:** winding k is on the upper side if h\_k = 1 and h\_(k+1) = 0, on the lower side if
h\_k = 0 and h\_(k+1) = 1, and open otherwise; k + 1 after 3 is 1. A negative u exchanges
the sides. With h = \[1, 1, 1\] or \[0, 0, 0\], which cannot come from three good sensors, all is open.
Energy: that of the three half bridges, which only make heat.
The default values are typical of a small integrated driver.

![Parts and connections of `six_step_bridge`](diagrams/electronics.drivers.six_step_bridge.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `a` | `foundation.electrical.three_phase` | ~ |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |
| `enable` |  | on |
| `h` | `1 by 3 array` | h |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat of all switches, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `electronics.drivers.detail.averages` | [`electronics.drivers.detail`](electronics.drivers.md#detail): `averages`, `pulses` | Averages, or every pulse |
| `f_pwm` | `20` | `kHz` | Frequency of the pulses |
| `R_on` | `0.1` | `Ohm` | Resistance of a closed switch |
| `V_diode` | `0.7` | `V` | Voltage at which the diode of a switch begins to conduct |
| `R_diode` | `0.05` | `Ohm` | Resistance of a conducting diode |

| Part | Component | Meaning |
| --- | --- | --- |
| `logic` | `electronics.drivers.six_step_logic` | at(1, 2) |
| `leg_1` | [`electronics.drivers.phase_leg`](electronics.drivers.md#phase_leg) | at(2, 1) |
| `leg_2` | [`electronics.drivers.phase_leg`](electronics.drivers.md#phase_leg) | at(2, 2) |
| `leg_3` | [`electronics.drivers.phase_leg`](electronics.drivers.md#phase_leg) | at(2, 3) |
| `joined` | `foundation.electrical.elements.phase_splitter` | at(3, 2) |

Equations:

```scape
connections
    connect(p, leg_1.p, leg_2.p, leg_3.p);
    connect(n, leg_1.n, leg_2.n, leg_3.n);
    connect(leg_1.a, joined.a);
    connect(leg_2.a, joined.b);
    connect(leg_3.a, joined.c);
    connect(joined.p, a);
end

connections
    connect(u, logic.u);
    connect(enable, logic.enable);
    connect(h, logic.h);
    connect(logic.share_1, leg_1.share);
    connect(logic.share_2, leg_2.share);
    connect(logic.share_3, leg_3.share);
    connect(logic.on_1, leg_1.on);
    connect(logic.on_2, leg_2.on);
    connect(logic.on_3, leg_3.on);
end

equations
    heat == leg_1.heat + leg_2.heat + leg_3.heat;
end
```

## `stepper_driver`

Stepper driver with step and direction
Two bridges that lead sine-shaped currents through the windings of a stepper motor. Every rise of
the signal step moves the pattern on by one microstep, forward if dir is above 0.5 and
backward otherwise. A control keeps the currents as long as the supply can.

**Assumptions:** those of electronics.drivers.phase\_leg. The currents are measured without error.

**Equations:** after k steps the angle of the pattern is y = 90 deg k/microsteps, and the
wanted currents are I\_peak cos(y) and I\_peak sin(y). With microsteps = 1 and two\_phase = true, y is larger
by 45 degrees, so that both windings carry 0.71 I\_peak at every step. With averages, each bridge applies
the share (wanted - i)/ripple of the supply, between -1 and 1. With pulses, it
applies the supply until the current is ripple/2 too large, and then lets it run freely through both low switches until it is
ripple/2 too small. It reverses the supply while the current is more than 1.5 ripple too large.
Energy: that of the four half bridges, which only make heat.
Limits: at high step rates the supply cannot build up the currents in time, and the torque falls. The driver does not
notice lost steps. With pulses, a current that falls slowly may stay up to 1.5 ripple above what is wanted.
The default values are typical of a small integrated driver.

![Parts and connections of `stepper_driver`](diagrams/electronics.drivers.stepper_driver.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `a_p` | `foundation.electrical.electrical` | a+ |
| `a_n` | `foundation.electrical.electrical` | a- |
| `b_p` | `foundation.electrical.electrical` | b+ |
| `b_n` | `foundation.electrical.electrical` | b- |

| Input | Unit | Meaning |
| --- | --- | --- |
| `step` |  | step |
| `dir` |  | dir |
| `enable` |  | on |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat of all switches, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `electronics.drivers.detail.averages` | [`electronics.drivers.detail`](electronics.drivers.md#detail): `averages`, `pulses` | Averages, or every pulse |
| `I_peak` | `1.5` | `A` | Peak of the current in a winding |
| `microsteps` | `16` |  | Microsteps for each full step; 1 for full and 2 for half steps |
| `two_phase` | `true` | `true or false` | With full steps: does the current flow in both windings? |
| `ripple` | `0.1` | `A` | Width of the band around the wanted current |
| `R_on` | `0.2` | `Ohm` | Resistance of a closed switch |
| `V_diode` | `0.7` | `V` | Voltage at which the diode of a switch begins to conduct |
| `R_diode` | `0.05` | `Ohm` | Resistance of a conducting diode |

| Part | Component | Meaning |
| --- | --- | --- |
| `logic` | `electronics.drivers.stepper_logic` | at(1, 2) |
| `leg_a1` | [`electronics.drivers.phase_leg`](electronics.drivers.md#phase_leg) | at(2, 1) |
| `leg_a2` | [`electronics.drivers.phase_leg`](electronics.drivers.md#phase_leg) | at(2, 2) |
| `leg_b1` | [`electronics.drivers.phase_leg`](electronics.drivers.md#phase_leg) | at(2, 3) |
| `leg_b2` | [`electronics.drivers.phase_leg`](electronics.drivers.md#phase_leg) | at(2, 4) |

Equations:

```scape
connections
    connect(p, leg_a1.p, leg_a2.p, leg_b1.p, leg_b2.p);
    connect(n, leg_a1.n, leg_a2.n, leg_b1.n, leg_b2.n);
    connect(leg_a1.a, a_p);
    connect(leg_a2.a, a_n);
    connect(leg_b1.a, b_p);
    connect(leg_b2.a, b_n);
end

connections
    connect(step, logic.step);
    connect(dir, logic.dir);
    connect(leg_a1.current, logic.i_a);
    connect(leg_b1.current, logic.i_b);
    connect(logic.a1, leg_a1.share);
    connect(logic.a2, leg_a2.share);
    connect(logic.b1, leg_b1.share);
    connect(logic.b2, leg_b2.share);
    connect(enable, leg_a1.on, leg_a2.on, leg_b1.on, leg_b2.on);
end

equations
    heat == leg_a1.heat + leg_a2.heat + leg_b1.heat + leg_b2.heat;
end
```
