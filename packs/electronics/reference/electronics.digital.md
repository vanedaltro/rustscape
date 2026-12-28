<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.digital

## `analog_to_digital`

Converter from analog to digital
Reads the voltage of a above g at regular moments and gives it as a whole number, as the converter of a microcontroller does.

**Assumptions:** a reading takes the voltage of one moment. The input is a resistance; the charge that a real one takes for each reading is left out, so put a capacitor at
a source with a large resistance.

**Equations:** with N = 2^bits steps and the reference v\_r of r above g, code = floor(N v\_a/v\_r (1 + gain\_error) + offset), limited to 0 and N - 1. It shows t\_convert after the reading. voltage = code v\_r/N, with the reference
of that moment.
Energy: stores none; both resistances make heat.
The default values are typical of a small microcontroller.

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.electrical` | a |
| `r` | `foundation.electrical.electrical` | ref |
| `g` | `foundation.electrical.electrical` | gnd |

| Output | Unit | Meaning |
| --- | --- | --- |
| `code` |  | Latest number, code |
| `voltage` | `V` | Voltage that belongs to it, v |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `T` | `1` | `ms` | Time from one sampling instant to the next |
| `t_start` | `0` | `s` | First sampling instant |
| `bits` | `10` |  | Number of bits |
| `t_convert` | `13` | `us` | Time that a conversion takes, less than T |
| `gain_error` | `0` |  | Relative error of the slope |
| `offset` | `0` |  | Error of the zero, in steps |
| `R_in` | `100` | `MOhm` | Resistance from a to g |
| `R_ref` | `32` | `kOhm` | Resistance from r to g |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `n` | `0` |  | Number of instants so far |
| `i` | `0` | `A` | Current into a |
| `i_r` | `0` | `A` | Current into r |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | The number does not change any more |

Equations from `foundation.signal.discrete.sampled`:

```scape
intermediates
  due = time >= (t_start + n*T)*(1 - 1e-14);
  at_start = t_start <= {0, 's'};
end

events
  when (initialevent && at_start) || edge(due)
    % One event may have to do for several instants if T is tiny.
    n = max(n + 1, floor((time - t_start)/T) + 1);
  end
end

equations
  assert(T > {0, 's'}, 'T must be greater than 0 s');
  assert(t_start >= {0, 's'}, 't_start must be 0 s or more');
  assert(t_start + T > t_start, 'T is too short to change the time');
  assert(t_start + (n + 1)*T > t_start + n*T, 'T is too short to change the time');
end
```

Equations:

```scape
branches
    i : a.i -> g.i;
    i_r : r.i -> g.i;
end

intermediates(Access = private)
    steps = 2^bits;
    v_a = a.v - g.v;
    v_r = r.v - g.v;
    found = if v_r > {1, 'mV'}, min(max(floor(steps * v_a / max(v_r, {1, 'mV'}) * (1 + gain_error) + offset), 0), steps - 1) else 0 end;
end

events
    when (initialevent && at_start) || edge(due)
        taken = nozc(found);
        v_taken = v_r;
        t_done = time + t_convert;
        ready = 0;
    elsewhen edge(ready < 0.5 && time >= t_done)
        ready = 1;
        shown = taken;
        v_shown = v_taken;
    end
end

equations
    assert(bits >= 1 && bits <= 24 && bits == round(bits), 'bits must be a whole number from 1 to 24');
    assert(t_convert > {0, 's'} && t_convert < T, 't_convert must be greater than 0 s and less than T');
    assert(gain_error > -1, 'gain_error must be greater than -1');
    assert(R_in > {0, 'Ohm'} && R_ref > {0, 'Ohm'}, 'R_in and R_ref must be greater than 0 Ohm');
    v_a == R_in * i;
    v_r == R_ref * i_r;
    reading : code == shown;
    voltage == code * v_shown / steps;
end

faults
    fault stuck
        % The number does not change any more
        equations
            reading : code == frozen(shown);
        end
    end
end
```

## `digital_to_analog`

Converter from digital to analog
Gives a voltage of o above n in proportion to a whole number.

**Assumptions:** all steps are equal, and the output settles with one time constant.

**Equations:** with N = 2^bits, the voltage without a load goes to v\_r c/N with the time constant t\_settle/log(2 N), so that the error after a full step is below half a step after t\_settle. v\_r is the voltage of r above n, and c is
code, rounded and limited to 0 and N - 1. The rest is that of an amplifier: it comes within V\_low of n and V\_high of p, behind R\_out.
Energy: stores none; what the supply gives and o does not pass on is heat, also in R\_ref.
The default values are typical of a small converter with an amplifier.

| Node | Domain | Meaning |
| --- | --- | --- |
| `o` | `foundation.electrical.electrical` | o |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `r` | `foundation.electrical.electrical` | ref |

| Input | Unit | Meaning |
| --- | --- | --- |
| `code` |  | code |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_low` | `20` | `mV` | Smallest distance of the output from n |
| `V_high` | `20` | `mV` | Smallest distance of the output from p |
| `R_out` | `10` | `Ohm` | Resistance of the output |
| `I_own` | `0.5` | `mA` | Current that it needs itself |
| `V_min` | `2` | `V` | Smallest supply with which it works |
| `G_off` | `1e-9` | `1/Ohm` | Conductance of the open output to n |
| `bits` | `10` |  | Number of bits |
| `t_settle` | `5` | `us` | Time until the output is right within half a step |
| `R_ref` | `100` | `kOhm` | Resistance from r to n |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current out of o |
| `i_p` | `0` | `A` | Current into p |
| `i_n` | `0` | `A` | Current out of n |
| `x` | `0` | `V` | Voltage of o above n without load |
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
    i_r : r.i -> n.i;
end

intermediates(Access = private)
    steps = 2^bits;
end

intermediates(Access = private, Energy = lost)
    reference = R_ref * i_r^2;
end

equations
    assert(bits >= 1 && bits <= 24 && bits == round(bits), 'bits must be a whole number from 1 to 24');
    assert(t_settle > {0, 's'} && R_ref > {0, 'Ohm'}, 't_settle and R_ref must be greater than 0');
    r.v - n.v == R_ref * i_r;
    T == t_settle / log(2 * steps);
    wanted == (r.v - n.v) * min(max(round(code), 0), steps - 1) / steps;
end
```

## `flip_flop`

Flip-flop that stores a level at a rising clock
When the clock c rises, q takes the level that d had just before. A low level at clear sets q to low at any time. With q\_not connected to d, it halves a frequency.

**Assumptions:** those of electronics.digital.input\_pin and electronics.digital.output\_pin. The times for which d has to be steady before and after the clock are zero.

**Equations:** q shows the stored level after t\_delay, and q\_not its opposite. An open clear is high, because R\_up connects it to p.
Energy: that of its parts, which make heat.
The default values are typical of CMOS logic at 5 V. It starts with a low q and a high q\_not.

![Parts and connections of `flip_flop`](diagrams/electronics.digital.flip_flop.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `d` | `foundation.electrical.electrical` | d |
| `c` | `foundation.electrical.electrical` | c |
| `clear` | `foundation.electrical.electrical` | clr |
| `q` | `foundation.electrical.electrical` | q |
| `q_not` | `foundation.electrical.electrical` | qn |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `high` | `0.7` |  | Threshold for high, as a share of the supply |
| `low` | `0.3` |  | Threshold for low, as a share of the supply |
| `t_delay` | `15` | `ns` | Delay |
| `R_high` | `40` | `Ohm` | Resistance of the outputs while high |
| `R_low` | `30` | `Ohm` | Resistance of the outputs while low |
| `R_up` | `100` | `kOhm` | Resistance from clear to p |

| Part | Component | Meaning |
| --- | --- | --- |
| `data` | [`electronics.digital.input_pin`](electronics.digital.md#input_pin) | at(1, 1) |
| `clock` | [`electronics.digital.input_pin`](electronics.digital.md#input_pin) | at(1, 2) |
| `reset` | [`electronics.digital.input_pin`](electronics.digital.md#input_pin) | at(1, 3) |
| `up` | `foundation.electrical.elements.resistor` | at(0, 3) |
| `memory` | `electronics.digital.stored_level` | at(2, 2) |
| `stage` | [`electronics.digital.output_pin`](electronics.digital.md#output_pin) | at(3, 1) |
| `stage_not` | [`electronics.digital.output_pin`](electronics.digital.md#output_pin) | at(3, 3) |

Equations:

```scape
connections
    connect(p, data.p, clock.p, reset.p, up.p, stage.p, stage_not.p);
    connect(n, data.n, clock.n, reset.n, stage.n, stage_not.n);
    connect(d, data.a);
    connect(c, clock.a);
    connect(clear, reset.a, up.n);
    connect(data.level, memory.d);
    connect(clock.level, memory.c);
    connect(reset.level, memory.keep);
    connect(memory.q, stage.level);
    connect(memory.q_not, stage_not.level);
    connect(stage.y, q);
    connect(stage_not.y, q_not);
end
```

## `gate_kind`

What a gate computes from its inputs

| Choice | Value | Meaning |
| --- | --- | --- |
| `and_gate` | `1` | 1 if both are 1 |
| `or_gate` | `2` | 1 if one is 1 or both are |
| `nand_gate` | `3` | 0 if both are 1 |
| `nor_gate` | `4` | 0 if one is 1 or both are |
| `xor_gate` | `5` | 1 if both are different |
| `xnor_gate` | `6` | 1 if both are the same |
| `buffer` | `7` | What a is |
| `inverter` | `8` | The opposite of a |

## `input_pin`

Input for a logic level
Tells whether the voltage of a above n counts as high. Between both thresholds it keeps what it said before, so slow or noisy signals do not make it flicker.

**Assumptions:** the current of the input follows from one resistance, and there is no capacitance and no protection against voltages beyond the supply.

**Equations:** level becomes 1 when v\_a \>= high u and 0 when v\_a \<= low u, where u is the voltage of p above n, or 1 V with fixed = true. At the start, a voltage in between counts as low. Without a supply above V\_min, level is 0.
Energy: stores none; R\_in makes heat.
The default values are typical of CMOS logic.

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.electrical` | a |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `level` |  | 1 for high, y |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `fixed` | `false` | `true or false` | Are the thresholds fixed voltages, and not shares of the supply? |
| `high` | `0.7` |  | Threshold for high, as a share of the supply, or in V with fixed = true |
| `low` | `0.3` |  | Threshold for low, in the same way |
| `R_in` | `10` | `MOhm` | Resistance from a to n |
| `V_min` | `1` | `V` | Smallest supply |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current into a |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | It says the same all the time |
| `stuck.shown` | `1` |  | What it says |

Equations:

```scape
branches
    i : a.i -> n.i;
end

intermediates(Access = private)
    v_s = p.v - n.v;
    u = if fixed, {1, 'V'} else v_s end;
    v_a = a.v - n.v;
    rises = v_s > V_min && v_a >= high * u;
    falls = v_s < 0.9 * V_min || v_a <= low * u;
end

equations(Initial = true)
    seen == (if rises, 1 else 0 end);
end

events
    when edge(rises)
        seen = 1;
    elsewhen edge(falls)
        seen = 0;
    end
end

equations
    assert(low < high && low > 0, 'low must be greater than 0 and less than high');
    assert(R_in > {0, 'Ohm'} && V_min > {0, 'V'}, 'R_in and V_min must be greater than 0');
    v_a == R_in * i;
    reading : level == seen;
end

faults
    fault stuck
        % It says the same all the time
        parameters
            shown = 1;  % What it says
        end
        equations
            assert(shown == 0 || shown == 1, 'shown must be 0 or 1');
            reading : level == shown;
        end
    end
end
```

## `logic_gate`

Logic gate
A gate with electrical inputs and output, with thresholds, a delay and a supply.

**Assumptions:** those of electronics.digital.input\_pin and electronics.digital.output\_pin.

**Equations:** y shows what kind makes of the levels of a and b, after t\_delay. A buffer and an inverter use only a; b may stay open, and an open input is low.
Energy: that of its parts, which make heat.
Limits: the charge of the inputs is left out, so the delay does not grow with the number of inputs at an output. Two equal gates that hold each other, as in a latch, both change at the same moment and never
settle if nothing decides; give one of them start = 1, or a slightly longer delay if both are also released at once.
The default values are typical of CMOS logic at 5 V. high and low are the thresholds of a data sheet divided by the supply; give 0.5 and more distance for an input of Schmitt.

![Parts and connections of `logic_gate`](diagrams/electronics.digital.logic_gate.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.electrical` | a |
| `b` | `foundation.electrical.electrical` | b |
| `y` | `foundation.electrical.electrical` | y |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `kind` | `electronics.digital.gate_kind.nand_gate` | [`electronics.digital.gate_kind`](electronics.digital.md#gate_kind): `and_gate`, `or_gate`, `nand_gate`, `nor_gate`, `xor_gate`, `xnor_gate`, `buffer`, `inverter` | What it computes |
| `high` | `0.7` |  | Threshold for high, as a share of the supply |
| `low` | `0.3` |  | Threshold for low, as a share of the supply |
| `t_delay` | `10` | `ns` | Delay |
| `R_high` | `40` | `Ohm` | Resistance of the output while high |
| `R_low` | `30` | `Ohm` | Resistance of the output while low |
| `open_drain` | `false` | `true or false` | Is the output open instead of high? |
| `start` | `0` |  | Level of the output at the start, 0 or 1 |

| Part | Component | Meaning |
| --- | --- | --- |
| `first` | [`electronics.digital.input_pin`](electronics.digital.md#input_pin) | at(1, 1) |
| `second` | [`electronics.digital.input_pin`](electronics.digital.md#input_pin) | at(1, 2) |
| `logic` | `electronics.digital.gate_table` | at(2, 1) |
| `stage` | [`electronics.digital.output_pin`](electronics.digital.md#output_pin) | at(3, 1) |

Equations:

```scape
connections
    connect(p, first.p, second.p, stage.p);
    connect(n, first.n, second.n, stage.n);
    connect(a, first.a);
    connect(b, second.a);
    connect(first.level, logic.a);
    connect(second.level, logic.b);
    connect(logic.y, stage.level);
    connect(stage.y, y);
end
```

## `output_pin`

Output for a logic level
Connects y to p for a level of 1 and to n for 0, some time after the level has changed. Without a supply it is open.

**Assumptions:** the transistors of the output are resistances. A level that lasts for less than the delay is lost.

**Equations:** v\_y = v\_p - R\_high i for high and v\_y = v\_n - R\_low i for low, with the current i out of y. A level counts as 1 above 0.5. A rise shows after t\_rise and a fall after t\_fall. With open\_drain = true, high means open.
The output is on once the supply reaches V\_on, and open from below V\_min; an open output has G\_off to n. The part itself takes I\_own, in proportion to the supply below V\_on.
It starts with the level `start`, and changes after its delay if the level asks for another.
Energy: stores none; what the supply gives and y does not pass on is heat.
Limits: the current is not limited. Diodes against voltages beyond the supply are left out.
The default values are typical of CMOS logic at 5 V. The resistances are those of a data sheet: (v\_p - V\_OH)/I\_OH and V\_OL/I\_OL.

| Node | Domain | Meaning |
| --- | --- | --- |
| `y` | `foundation.electrical.electrical` | y |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Input | Unit | Meaning |
| --- | --- | --- |
| `level` |  | u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `on` |  | 1 while the supply is sufficient, on |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_high` | `40` | `Ohm` | Resistance to p while high |
| `R_low` | `30` | `Ohm` | Resistance to n while low |
| `t_rise` | `10` | `ns` | Time until a rise shows |
| `t_fall` | `10` | `ns` | Time until a fall shows |
| `open_drain` | `false` | `true or false` | Is it open instead of high? |
| `start` | `0` |  | Level that it shows at the start, 0 or 1 |
| `V_on` | `1.6` | `V` | Supply from which on it works |
| `V_min` | `1.4` | `V` | Supply below which it stops |
| `I_own` | `1` | `uA` | Current that it needs itself |
| `G_off` | `1e-9` | `1/Ohm` | Conductance to n while it is open |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current out of y |
| `i_p` | `0` | `A` | Current into p |
| `i_n` | `0` | `A` | Current out of n |
| `shown` | `start` |  | The level that the output shows |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | Nothing drives the output any more |

Equations:

```scape
branches
    i : * -> y.i;
    i_p : p.i -> *;
    i_n : * -> n.i;
end

intermediates(Access = private)
    v_s = p.v - n.v;
    v_y = y.v - n.v;
    own = I_own * nozc(min(max(v_s / V_on, 0), 1));
    i_up = if works > 0.5 && shown > 0.5 && ~open_drain, i else {0, 'A'} end;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = v_s * i_p - v_y * i;
end

equations(Initial = true)
    works == (if v_s >= V_on, 1 else 0 end);
end

events
    when edge(v_s >= V_on)
        works = 1;
    elsewhen edge(v_s < V_min)
        works = 0;
    end
    when (edge(level > 0.5) || (initialevent && level > 0.5)) && next < 0.5
        next = 1;
        t_next = time + t_rise;
    elsewhen (edge(level <= 0.5) || (initialevent && level <= 0.5)) && next > 0.5
        next = 0;
        t_next = time + t_fall;
    end
    when edge(time >= t_next && shown ~= next)
        shown = next;
    end
end

equations
    assert(R_high > {0, 'Ohm'} && R_low > {0, 'Ohm'}, 'R_high and R_low must be greater than 0 Ohm');
    assert(t_rise > {0, 's'} && t_fall > {0, 's'}, 't_rise and t_fall must be greater than 0 s');
    assert(V_min > {0, 'V'} && V_on > V_min, 'V_min must be greater than 0 V and V_on greater than V_min');
    assert(I_own >= {0, 'A'} && G_off > {0, '1/Ohm'}, 'I_own must be 0 A or more and G_off greater than 0 1/Ohm');
    assert(start == 0 || start == 1, 'start must be 0 or 1');
    on == works;
    stage : if works > 0.5 && shown < 0.5
        v_y == -R_low * i;
    elseif works > 0.5 && ~open_drain
        v_y == v_s - R_high * i;
    else
        i == -G_off * v_y;
    end
    i_p == i_up + own;
    i_p == i + i_n;
end

faults
    fault broken
        % Nothing drives the output any more
        equations
            stage : i == -G_off * v_y;
        end
    end
end
```
