<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.analog

## `comparator`

Comparator
Tells which of two voltages is higher, as a logic level at y.

**Assumptions:** those of electronics.digital.output\_pin. The delay does not depend on how far the voltages are apart.

**Equations:** y becomes high at t\_delay after v\_a - v\_b + V\_os rises above V\_hys/2, and low at t\_delay after it falls below -V\_hys/2. With open\_drain = true, y is open instead of high. Each input has R\_in to n.
Energy: that of its parts, which make heat.
Limits: V\_hys must be above 0 V, because a comparator without it flickers in a circuit just as in a run. The range of the inputs is not checked.
The default values are typical of a part with a small own current for batteries.

![Parts and connections of `comparator`](diagrams/electronics.analog.comparator.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.electrical` | + |
| `b` | `foundation.electrical.electrical` | - |
| `y` | `foundation.electrical.electrical` | y |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_hys` | `5` | `mV` | Distance of the two thresholds |
| `V_os` | `0` | `V` | Error of the input |
| `t_delay` | `1` | `us` | Delay |
| `open_drain` | `false` | `true or false` | Is the output open instead of high? |
| `R_high` | `60` | `Ohm` | Resistance of the output while high |
| `R_low` | `50` | `Ohm` | Resistance of the output while low |
| `R_in` | `1000` | `MOhm` | Resistance of each input |
| `I_own` | `5` | `uA` | Current that it needs itself |
| `V_min` | `1.6` | `V` | Supply from which on it works |

| Part | Component | Meaning |
| --- | --- | --- |
| `first` | `foundation.electrical.elements.resistor` | at(1, 1) |
| `second` | `foundation.electrical.elements.resistor` | at(1, 3) |
| `difference` | `foundation.electrical.sensors.voltage` | at(1, 2) |
| `decision` | `electronics.analog.decision` | at(2, 2) |
| `stage` | [`electronics.digital.output_pin`](electronics.digital.md#output_pin) | at(3, 2) |

Equations:

```scape
connections
    connect(a, first.p, difference.p);
    connect(b, second.p, difference.n);
    connect(n, first.n, second.n, stage.n);
    connect(p, stage.p);
    connect(difference.V, decision.v);
    connect(decision.above, stage.level);
    connect(stage.y, y);
end
```

## `instrumentation_amplifier`

Instrumentation amplifier
Amplifies the small difference between two voltages, such as that of a bridge, and suppresses what both have in common.

**Assumptions:** one time constant, and an error that does not depend on temperature or time.

**Equations:** the output goes to v\_r + G (v\_a - v\_b + V\_os + v\_common/cmrr), where v\_r is the voltage of r above n, and v\_common the mean of a and b above r. With a resistance R\_g, G = 1 + R\_0/R\_g. The
time constant is G/(2 pi gbw), and at least 1/(2 pi f\_most). Each input has R\_in to n.
The output comes within V\_low of n and V\_high of p, behind R\_out.
Energy: stores none; what the supply gives and o does not pass on is heat.
Limits: the range of the inputs is not checked: real parts need a and b some 0.1 V to 2 V away from their supply.
The default values are typical of a part whose gain is set by one resistor. cmrr = 1e5 stands for 100 dB.

| Node | Domain | Meaning |
| --- | --- | --- |
| `o` | `foundation.electrical.electrical` | o |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `a` | `foundation.electrical.electrical` | + |
| `b` | `foundation.electrical.electrical` | - |
| `r` | `foundation.electrical.electrical` | ref |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_low` | `20` | `mV` | Smallest distance of the output from n |
| `V_high` | `20` | `mV` | Smallest distance of the output from p |
| `R_out` | `10` | `Ohm` | Resistance of the output |
| `I_own` | `0.5` | `mA` | Current that it needs itself |
| `V_min` | `2` | `V` | Smallest supply with which it works |
| `G_off` | `1e-9` | `1/Ohm` | Conductance of the open output to n |
| `R_0` | `49.4` | `kOhm` | Constant of the gain |
| `R_g` | `499` | `Ohm` | Resistor that sets the gain |
| `V_os` | `50` | `uV` | Error of the input |
| `cmrr` | `1e5` |  | Suppression of what both inputs have in common |
| `gbw` | `12` | `MHz` | Gain times bandwidth |
| `f_most` | `1` | `MHz` | Largest bandwidth |
| `R_in` | `1000` | `MOhm` | Resistance of each input |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current out of o |
| `i_p` | `0` | `A` | Current into p |
| `i_n` | `0` | `A` | Current out of n |
| `x` | `0` | `V` | Voltage of o above n without load |
| `i_a` | `0` | `A` | Current into a |
| `i_b` | `0` | `A` | Current into b |
| `i_r` | `0` | `A` | Current into r |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | Nothing drives the output any more |

Equations from `electronics.analog.output_stage`:

```scape
branches
    i : * -> o.i;
    i_p : p.i -> *;
    i_n : * -> n.i;
end

intermediates(Access = protected)
    v_s = p.v - n.v;
    v_o = o.v - n.v;
end

intermediates(Access = private)
    most = nozc(max(v_s - V_high, V_low));
    given = nozc(min(x, most));
    side_p = if works > 0.5, nozc(max(i, {0, 'A'})) else {0, 'A'} end;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = protected, Energy = lost)
    warmth = v_s * i_p - v_o * i;
end

equations(Initial = true)
    works == (if v_s >= V_min, 1 else 0 end);
end

events
    when edge(v_s >= V_min)
        works = 1;
    elsewhen edge(v_s < 0.95 * V_min)
        works = 0;
    end
end

equations
    assert(V_low >= {0, 'V'} && V_high >= {0, 'V'} && V_min > V_low + V_high, 'V_low and V_high must be 0 V or more and together less than V_min');
    assert(R_out > {0, 'Ohm'} && I_own >= {0, 'A'} && G_off > {0, '1/Ohm'}, 'R_out and G_off must be greater than 0 and I_own 0 A or more');
    T * der(x) == (if works > 0.5, nozc(min(max(wanted, V_low), most)) else {0, 'V'} end) - x;
    stage : if works > 0.5
        v_o == given - R_out * i;
    else
        i == -G_off * v_o;
    end
    i_p == side_p + I_own * nozc(min(max(v_s / V_min, 0), 1));
    i_p == i + i_n;
end

faults
    fault broken
        % Nothing drives the output any more
        equations
            stage : i == -G_off * v_o;
        end
    end
end
```

Equations:

```scape
branches
    i_a : a.i -> n.i;
    i_b : b.i -> n.i;
    i_r : r.i -> n.i;
end

intermediates(Access = private, Energy = lost)
    inputs_warm = R_in * (i_a^2 + i_b^2 + i_r^2);
end

equations
    assert(R_0 > {0, 'Ohm'} && R_g > {0, 'Ohm'} && R_in > {0, 'Ohm'}, 'R_0, R_g and R_in must be greater than 0 Ohm');
    assert(cmrr > 0 && gbw > {0, 'Hz'} && f_most > {0, 'Hz'}, 'cmrr, gbw and f_most must be greater than 0');
    a.v - n.v == R_in * i_a;
    b.v - n.v == R_in * i_b;
    r.v - n.v == R_in * i_r;
    T == max(G / gbw, 1 / f_most) / (2 * pi);
    wanted == r.v - n.v + G * (a.v - b.v + V_os + ((a.v + b.v) / 2 - r.v) / cmrr);
end
```

## `timer`

Timer with two thresholds
The common timer with eight pins: y goes high when trigger falls below a third of the supply and low when threshold rises above two thirds. While y is low, discharge is
connected to n. With two resistors and a capacitor it oscillates, and with one resistor it makes a single pulse.

**Assumptions:** those of electronics.digital.output\_pin. The inputs of the comparators take the current of a resistance.

**Equations:** three resistances R\_div divide the supply, and the upper tap is control. If the voltage of trigger is below half that of control, y becomes high, even if threshold is high as well. If threshold is above control, y becomes low.
reset below V\_reset holds y low; if it is open it is high. Everything shows after t\_delay.
With R\_1 from p to discharge, R\_2 from there to a capacitor C, and trigger and threshold at C, the period is log(2) (R\_1 + 2 R\_2) C and y is high for log(2) (R\_1 + R\_2) C of it.
A single pulse with R and C lasts log(3) R C.
Energy: that of its parts, which make heat.
Limits: the outputs reach the supply with a resistance and not with the voltage drop of a bipolar type.
The default values are typical of a CMOS type.

![Parts and connections of `timer`](diagrams/electronics.analog.timer.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `trigger` | `foundation.electrical.electrical` | trig |
| `threshold` | `foundation.electrical.electrical` | thr |
| `control` | `foundation.electrical.electrical` | ctrl |
| `reset` | `foundation.electrical.electrical` | rst |
| `y` | `foundation.electrical.electrical` | y |
| `discharge` | `foundation.electrical.electrical` | dis |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_div` | `100` | `kOhm` | Each of the three resistances of the divider |
| `R_in` | `1000` | `MOhm` | Resistance of trigger and threshold to n |
| `t_delay` | `200` | `ns` | Delay |
| `R_high` | `50` | `Ohm` | Resistance of the output while high |
| `R_low` | `15` | `Ohm` | Resistance of the output while low |
| `R_dis` | `15` | `Ohm` | Resistance of discharge to n while it conducts |
| `V_reset` | `0.7` | `V` | Voltage of reset below which y stays low |
| `V_min` | `2` | `V` | Supply from which on it works |
| `I_own` | `60` | `uA` | Current that it needs besides that of the divider |

| Part | Component | Meaning |
| --- | --- | --- |
| `upper` | `foundation.electrical.elements.resistor` | at(1, 0) |
| `lower` | `foundation.electrical.elements.resistor` | at(1, 1) |
| `up` | `foundation.electrical.elements.resistor` | at(1, 4) |
| `load_1` | `foundation.electrical.elements.resistor` | at(1, 2) |
| `load_2` | `foundation.electrical.elements.resistor` | at(1, 3) |
| `logic` | `electronics.analog.timer_logic` | at(2, 2) |
| `stage` | [`electronics.digital.output_pin`](electronics.digital.md#output_pin) | at(3, 1) |
| `drain` | [`electronics.digital.output_pin`](electronics.digital.md#output_pin) | at(3, 3) |

Equations:

```scape
connections
    connect(p, upper.p, up.p, stage.p, drain.p);
    connect(n, lower.n, load_1.n, load_2.n, stage.n, drain.n, logic.n);
    connect(control, upper.n, lower.p, logic.control);
    connect(trigger, load_1.p, logic.trigger);
    connect(threshold, load_2.p, logic.threshold);
    connect(reset, up.n, logic.reset);
    connect(stage.on, logic.on);
    connect(logic.high, stage.level, drain.level);
    connect(stage.y, y);
    connect(drain.y, discharge);
end
```

## `voltage_reference`

Adjustable voltage reference
Lets as much current flow from k to a as is needed to keep r at V\_ref above a. With r at k it is a very exact Zener diode; with a divider it holds V\_ref (1 + R\_1/R\_2).

**Assumptions:** it follows at once, so its stability with a capacitor at k is not shown.

**Equations:** i = I\_own + (v\_r - V)/Z for v\_r above V, where v\_r is the voltage of r above a and V = V\_ref (1 + error + TC (T\_a - 298.15 K)). i cannot be larger than (v\_k - V\_on)/R\_on. Without the voltage for it, only I\_own flows, in proportion to v\_k below V\_ref. r takes v\_r I\_r/V\_ref.
In the other direction it is a diode with 0.7 V and R\_on.
Energy: stores none; all that enters is heat.
Limits: give it at least I\_least, or the voltage falls; it warns above I\_most.
The default values are typical of a common part with 2.495 V.

| Node | Domain | Meaning |
| --- | --- | --- |
| `r` | `foundation.electrical.electrical` | r |
| `k` | `foundation.electrical.electrical` | k |
| `a` | `foundation.electrical.electrical` | a |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_ref` | `2.495` | `V` | Voltage of r above a |
| `error` | `0` |  | Relative error of this part |
| `TC` | `3e-5` | `1/K` | Relative change with the temperature |
| `T_a` | `298.15` | `K` | Temperature |
| `Z` | `0.2` | `Ohm` | Dynamic resistance with r at k |
| `I_own` | `0.3` | `mA` | Current that it needs to work |
| `I_r` | `2` | `uA` | Current into r |
| `V_on` | `1.8` | `V` | Smallest voltage of k above a while it conducts |
| `R_on` | `2` | `Ohm` | Resistance at this limit |
| `I_most` | `100` | `mA` | Largest current |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current from k to a |
| `i_r` | `0` | `A` | Current into r |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `open` |  |  | It does not conduct any more |
| `open.leakage` | `1e-9` | `1/Ohm` | What still conducts |

Equations:

```scape
branches
    i : k.i -> a.i;
    i_r : r.i -> a.i;
end

intermediates(Access = private)
    V = V_ref * (1 + error + TC * (T_a - {298.15, 'K'}));
    v_k = k.v - a.v;
    v_r = r.v - a.v;
    regulating = nozc(min(max(asked, {0, 'A'}), max((v_k - V_on) / R_on, {0, 'A'})));
    reversed = nozc(min(v_k + {0.7, 'V'}, {0, 'V'})) / R_on;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = v_k * i + v_r * i_r;
end

equations
    assert(V_ref > V_on && V_on > {0, 'V'}, 'V_on must be greater than 0 V and less than V_ref');
    assert(abs(error) < 0.5, 'error must be between -0.5 and 0.5');
    assert(Z > {0, 'Ohm'} && R_on > {0, 'Ohm'}, 'Z and R_on must be greater than 0 Ohm');
    assert(I_own > {0, 'A'} && I_r > {0, 'A'} && I_most > I_own, 'I_own and I_r must be greater than 0 A and I_most greater than I_own');
    assert(i <= I_most, 'more current than I_most flows through the reference', Action = simscape.enum.assert.action.warn);
    law : i == I_own * nozc(min(max(v_k / V_ref, 0), 1)) + regulating + reversed;
    v_r == V_ref / I_r * i_r;
    v_r - V == nozc(if asked > {0, 'A'}, Z * asked else {1, 'kOhm'} * asked end);
end

faults
    fault open
        % It does not conduct any more
        parameters
            leakage = {1e-9, '1/Ohm'};  % What still conducts
        end
        equations
            assert(leakage >= {0, '1/Ohm'}, 'leakage must be 0 1/Ohm or more');
            law : i == leakage * v_k;
        end
    end
end
```
