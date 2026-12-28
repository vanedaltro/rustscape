<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.converters

## `flyback`

Flyback converter
Stores energy from p and n in a coil with two windings, and gives it to o and m, which are isolated from the input. Put a capacitor between o and m.

**Assumptions:** switch and diode change at once and without loss. Both windings share the whole field, so there is no energy that has to be clamped, and it does not saturate.

**Equations:** L and i\_L belong to the winding at p. With the ratio N of the turns, the output without losses is N v\_in duty/(1 - duty) while the field does not end, and v\_in duty sqrt(R/(2 L f)) with a load R if it does (R. W. Erickson and D. Maksimovic,
Fundamentals of Power Electronics). The input duty is the share of the time in which the switch conducts.
Energy: stores L i\_L^2/2. The rest is the heat of the windings, the switch and the diode.
Limits: losses of switching, of the leakage and those that the ripple adds to averages are left out. R\_L of the base has no effect here. electronics.passive.coupled\_coils with a transistor and a diode shows what the leakage does.
The default values are typical of a supply of 10 W from 24 V.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `o` | `foundation.electrical.electrical` | out |
| `m` | `foundation.electrical.electrical` | gnd |

| Input | Unit | Meaning |
| --- | --- | --- |
| `duty` |  | Share of the time in which the switch conducts, d |

| Output | Unit | Meaning |
| --- | --- | --- |
| `current` | `A` | Current of the coil, iL |
| `heat` | `W` | Heat of coil, switch and diode, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `electronics.drivers.detail.averages` | [`electronics.drivers.detail`](electronics.drivers.md#detail): `averages`, `pulses` | Averages, or every pulse |
| `f` | `200` | `kHz` | Frequency of the pulses |
| `L` | `100` | `uH` | Inductance of the coil |
| `R_L` | `0` | `Ohm` | Resistance of the coil |
| `R_on` | `80` | `mOhm` | Resistance of a conducting switch |
| `V_diode` | `0.4` | `V` | Voltage at which the diode begins to conduct |
| `R_diode` | `50` | `mOhm` | Resistance of the conducting diode |
| `synchronous` | `false` | `true or false` | Does a second switch take the place of the diode? |
| `ratio` | `0.5` |  | Turns of the winding at o relative to that at p |
| `R_1` | `0.1` | `Ohm` | Resistance of the winding at p |
| `R_2` | `0.05` | `Ohm` | Resistance of the winding at o |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_L` | `0` | `A` | Current of the coil |
| `i_p` | `0` | `A` | Current from p to n |
| `i_o` | `0` | `A` | Current out of o |

Equations from `electronics.converters.switched_coil`:

```scape
intermediates(Access = private)
    d = nozc(min(max(duty, 0), 1));
    off = duty <= 0;
    v_on = u_on - R_up * i_c;
    v_off = u_off + V_down + R_down * i_c;
end

intermediates(Access = private, Energy = stored)
    field = L * i_L^2 / 2;
end

intermediates(Access = protected, Energy = lost)
    warmth = (s_on * R_up + s_off * R_down) * i_c^2 + s_off * V_down * i_c;
end

equations
    assert(f > {0, 'Hz'} && L > {0, 'H'}, 'f and L must be greater than 0');
    assert(R_L >= {0, 'Ohm'} && R_on > {0, 'Ohm'} && R_diode > {0, 'Ohm'}, 'R_L must be 0 Ohm or more, and R_on and R_diode greater than 0 Ohm');
    assert(V_diode >= {0, 'V'}, 'V_diode must be 0 V or more');
    current == i_L;
    heat == warmth;
end

if model == electronics.drivers.detail.averages
    intermediates(Access = private)
        begins = duty > 1e-3;
        rises = false;
        least = nozc(max(d, 1e-3));
        ends = 2 * L * f * i_L / (least * nozc(max(v_on, {1, 'mV'}))) - least;
    end
else
    variables(Event = true, Access = private)
        n = 0;     % Finished periods
        gate = 0;  % 1 while the switch shall conduct
    end
    intermediates(Access = private)
        phase = f * time - n;
        begins = false;
        rises = gate > 0.5;
        least = 1;
        ends = 0;
    end
    equations(Initial = true)
        gate == (if duty > 0, 1 else 0 end);
    end
    events
        when edge(phase >= 1)
            n = n + 1;
            gate = (if duty > 0, 1 else 0 end);
        elsewhen edge(phase >= duty)
            gate = 0;
        end
    end
end

intermediates(Access = private)
    falls = if synchronous, 1 - least else nozc(min(max(ends, 0), 1 - least)) end;  % s_off of the averages
    both = least + falls;
end

modecharts(ExternalAccess = observe)
    way = modechart
        modes
            mode RESTS  % No current
                equations
                    s_on == 0;
                    s_off == 0;
                    i_c == i_L;
                    L * der(i_L) == {0, 'V'};
                end
            end
            mode RUNS  % Averages over the pulses
                equations
                    s_on == least;
                    s_off == falls;
                    i_c == i_L / both;
                    L * der(i_L) == (least * v_on - falls * v_off) / both;
                end
            end
            mode RISES  % The switch conducts
                equations
                    s_on == 1;
                    s_off == 0;
                    i_c == i_L;
                    L * der(i_L) == v_on;
                end
            end
            mode FALLS  % The diode or the second switch conducts
                equations
                    s_on == 0;
                    s_off == 1;
                    i_c == i_L;
                    L * der(i_L) == -v_off;
                end
            end
        end
        transitions
            RESTS -> RUNS : begins && (synchronous || u_on > {0, 'V'});
            RESTS -> RISES : rises && (synchronous || u_on > {0, 'V'});
            RESTS -> FALLS : ~rises && u_off + V_down < {0, 'V'};
            RUNS -> FALLS : off;
            RUNS -> RESTS : ~synchronous && i_L <= {0, 'A'} && v_on < {0, 'V'};
            RISES -> FALLS : ~rises && (~off || i_L >= {0, 'A'});
            RISES -> RESTS : ~synchronous && i_L <= {0, 'A'} && v_on < {0, 'V'};
            FALLS -> RUNS : begins && (synchronous || i_L > {0, 'A'} || u_on > {0, 'V'});
            FALLS -> RISES : (rises && (synchronous || i_L > {0, 'A'} || u_on > {0, 'V'})) || (off && i_L < {-1, 'mA'});
            FALLS -> RESTS : (~synchronous || off) && i_L <= {0, 'A'} && v_off > {0, 'V'};
        end
    end
end
```

Equations:

```scape
branches
    i_p : p.i -> n.i;
    i_o : m.i -> o.i;
end

equations
    assert(ratio > 0, 'ratio must be greater than 0');
    assert(R_1 >= {0, 'Ohm'} && R_2 >= {0, 'Ohm'}, 'R_1 and R_2 must be 0 Ohm or more');
    u_on == p.v - n.v;
    u_off == (o.v - m.v) / ratio;
    i_p == s_on * i_c;
    i_o == s_off * i_c / ratio;
end
```

## `step_down`

Converter that steps a voltage down
Makes a smaller voltage of o above n from that of p, with a switch, a diode and a coil. Put a capacitor at o, and one at p if the supply has a resistance.

**Assumptions:** switch and diode change at once and without loss, and the coil does not saturate.

**Equations:** without losses the output is duty v\_in while the current of the coil does not end, and 2 v\_in/(1 + sqrt(1 + 8 L f/(R duty^2))) with a load R if it does (R. W. Erickson and D. Maksimovic, Fundamentals of Power
Electronics). The input duty is the share of the time in which the switch conducts. averages and pulses are two forms of the same converter.
Energy: stores L i\_L^2/2. The rest is the heat of the coil, the switch and the diode.
Limits: losses of switching and those that the ripple adds to averages are left out. The diode of the switch, which conducts from o to p if the output is higher, is left out too.
The default values are typical of a converter for 2 A.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | in |
| `n` | `foundation.electrical.electrical` | gnd |
| `o` | `foundation.electrical.electrical` | out |

| Input | Unit | Meaning |
| --- | --- | --- |
| `duty` |  | Share of the time in which the switch conducts, d |

| Output | Unit | Meaning |
| --- | --- | --- |
| `current` | `A` | Current of the coil, iL |
| `heat` | `W` | Heat of coil, switch and diode, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `electronics.drivers.detail.averages` | [`electronics.drivers.detail`](electronics.drivers.md#detail): `averages`, `pulses` | Averages, or every pulse |
| `f` | `200` | `kHz` | Frequency of the pulses |
| `L` | `22` | `uH` | Inductance of the coil |
| `R_L` | `50` | `mOhm` | Resistance of the coil |
| `R_on` | `80` | `mOhm` | Resistance of a conducting switch |
| `V_diode` | `0.4` | `V` | Voltage at which the diode begins to conduct |
| `R_diode` | `50` | `mOhm` | Resistance of the conducting diode |
| `synchronous` | `false` | `true or false` | Does a second switch take the place of the diode? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_L` | `0` | `A` | Current of the coil |
| `i_p` | `0` | `A` | Current into p |
| `i_o` | `0` | `A` | Current out of o |

Equations from `electronics.converters.switched_coil`:

```scape
intermediates(Access = private)
    d = nozc(min(max(duty, 0), 1));
    off = duty <= 0;
    v_on = u_on - R_up * i_c;
    v_off = u_off + V_down + R_down * i_c;
end

intermediates(Access = private, Energy = stored)
    field = L * i_L^2 / 2;
end

intermediates(Access = protected, Energy = lost)
    warmth = (s_on * R_up + s_off * R_down) * i_c^2 + s_off * V_down * i_c;
end

equations
    assert(f > {0, 'Hz'} && L > {0, 'H'}, 'f and L must be greater than 0');
    assert(R_L >= {0, 'Ohm'} && R_on > {0, 'Ohm'} && R_diode > {0, 'Ohm'}, 'R_L must be 0 Ohm or more, and R_on and R_diode greater than 0 Ohm');
    assert(V_diode >= {0, 'V'}, 'V_diode must be 0 V or more');
    current == i_L;
    heat == warmth;
end

if model == electronics.drivers.detail.averages
    intermediates(Access = private)
        begins = duty > 1e-3;
        rises = false;
        least = nozc(max(d, 1e-3));
        ends = 2 * L * f * i_L / (least * nozc(max(v_on, {1, 'mV'}))) - least;
    end
else
    variables(Event = true, Access = private)
        n = 0;     % Finished periods
        gate = 0;  % 1 while the switch shall conduct
    end
    intermediates(Access = private)
        phase = f * time - n;
        begins = false;
        rises = gate > 0.5;
        least = 1;
        ends = 0;
    end
    equations(Initial = true)
        gate == (if duty > 0, 1 else 0 end);
    end
    events
        when edge(phase >= 1)
            n = n + 1;
            gate = (if duty > 0, 1 else 0 end);
        elsewhen edge(phase >= duty)
            gate = 0;
        end
    end
end

intermediates(Access = private)
    falls = if synchronous, 1 - least else nozc(min(max(ends, 0), 1 - least)) end;  % s_off of the averages
    both = least + falls;
end

modecharts(ExternalAccess = observe)
    way = modechart
        modes
            mode RESTS  % No current
                equations
                    s_on == 0;
                    s_off == 0;
                    i_c == i_L;
                    L * der(i_L) == {0, 'V'};
                end
            end
            mode RUNS  % Averages over the pulses
                equations
                    s_on == least;
                    s_off == falls;
                    i_c == i_L / both;
                    L * der(i_L) == (least * v_on - falls * v_off) / both;
                end
            end
            mode RISES  % The switch conducts
                equations
                    s_on == 1;
                    s_off == 0;
                    i_c == i_L;
                    L * der(i_L) == v_on;
                end
            end
            mode FALLS  % The diode or the second switch conducts
                equations
                    s_on == 0;
                    s_off == 1;
                    i_c == i_L;
                    L * der(i_L) == -v_off;
                end
            end
        end
        transitions
            RESTS -> RUNS : begins && (synchronous || u_on > {0, 'V'});
            RESTS -> RISES : rises && (synchronous || u_on > {0, 'V'});
            RESTS -> FALLS : ~rises && u_off + V_down < {0, 'V'};
            RUNS -> FALLS : off;
            RUNS -> RESTS : ~synchronous && i_L <= {0, 'A'} && v_on < {0, 'V'};
            RISES -> FALLS : ~rises && (~off || i_L >= {0, 'A'});
            RISES -> RESTS : ~synchronous && i_L <= {0, 'A'} && v_on < {0, 'V'};
            FALLS -> RUNS : begins && (synchronous || i_L > {0, 'A'} || u_on > {0, 'V'});
            FALLS -> RISES : (rises && (synchronous || i_L > {0, 'A'} || u_on > {0, 'V'})) || (off && i_L < {-1, 'mA'});
            FALLS -> RESTS : (~synchronous || off) && i_L <= {0, 'A'} && v_off > {0, 'V'};
        end
    end
end
```

Equations from `electronics.converters.coil_ports`:

```scape
branches
    i_p : p.i -> n.i;
    i_o : n.i -> o.i;
end

intermediates(Access = protected)
    v_in = p.v - n.v;
    v_o = o.v - n.v;
end
```

Equations:

```scape
equations
    u_on == v_in - v_o;
    u_off == v_o;
    i_p == s_on * i_c;
    i_o == (s_on + s_off) * i_c;
end
```

## `step_up`

Converter that steps a voltage up
Makes a larger voltage of o above n from that of p, with a coil, a switch and a diode. Put a capacitor at o.

**Assumptions:** switch and diode change at once and without loss, and the coil does not saturate.

**Equations:** without losses the output is v\_in/(1 - duty) while the current of the coil does not end, and v\_in (1 + sqrt(1 + 2 duty^2 R/(L f)))/2 with a load R if it does (R. W. Erickson and D. Maksimovic, Fundamentals of
Power Electronics). The input duty is the share of the time in which the switch conducts.
Energy: stores L i\_L^2/2. The rest is the heat of the coil, the switch and the diode.
Limits: losses of switching and those that the ripple adds to averages are left out. Without pulses, the output still gets the voltage of p through coil and diode, and a short circuit there is not limited. With duty near 1 the current
grows without giving anything; keep it below 0.9.
The default values are typical of a converter for 2 A.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | in |
| `n` | `foundation.electrical.electrical` | gnd |
| `o` | `foundation.electrical.electrical` | out |

| Input | Unit | Meaning |
| --- | --- | --- |
| `duty` |  | Share of the time in which the switch conducts, d |

| Output | Unit | Meaning |
| --- | --- | --- |
| `current` | `A` | Current of the coil, iL |
| `heat` | `W` | Heat of coil, switch and diode, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `electronics.drivers.detail.averages` | [`electronics.drivers.detail`](electronics.drivers.md#detail): `averages`, `pulses` | Averages, or every pulse |
| `f` | `200` | `kHz` | Frequency of the pulses |
| `L` | `22` | `uH` | Inductance of the coil |
| `R_L` | `50` | `mOhm` | Resistance of the coil |
| `R_on` | `80` | `mOhm` | Resistance of a conducting switch |
| `V_diode` | `0.4` | `V` | Voltage at which the diode begins to conduct |
| `R_diode` | `50` | `mOhm` | Resistance of the conducting diode |
| `synchronous` | `false` | `true or false` | Does a second switch take the place of the diode? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_L` | `0` | `A` | Current of the coil |
| `i_p` | `0` | `A` | Current into p |
| `i_o` | `0` | `A` | Current out of o |

Equations from `electronics.converters.switched_coil`:

```scape
intermediates(Access = private)
    d = nozc(min(max(duty, 0), 1));
    off = duty <= 0;
    v_on = u_on - R_up * i_c;
    v_off = u_off + V_down + R_down * i_c;
end

intermediates(Access = private, Energy = stored)
    field = L * i_L^2 / 2;
end

intermediates(Access = protected, Energy = lost)
    warmth = (s_on * R_up + s_off * R_down) * i_c^2 + s_off * V_down * i_c;
end

equations
    assert(f > {0, 'Hz'} && L > {0, 'H'}, 'f and L must be greater than 0');
    assert(R_L >= {0, 'Ohm'} && R_on > {0, 'Ohm'} && R_diode > {0, 'Ohm'}, 'R_L must be 0 Ohm or more, and R_on and R_diode greater than 0 Ohm');
    assert(V_diode >= {0, 'V'}, 'V_diode must be 0 V or more');
    current == i_L;
    heat == warmth;
end

if model == electronics.drivers.detail.averages
    intermediates(Access = private)
        begins = duty > 1e-3;
        rises = false;
        least = nozc(max(d, 1e-3));
        ends = 2 * L * f * i_L / (least * nozc(max(v_on, {1, 'mV'}))) - least;
    end
else
    variables(Event = true, Access = private)
        n = 0;     % Finished periods
        gate = 0;  % 1 while the switch shall conduct
    end
    intermediates(Access = private)
        phase = f * time - n;
        begins = false;
        rises = gate > 0.5;
        least = 1;
        ends = 0;
    end
    equations(Initial = true)
        gate == (if duty > 0, 1 else 0 end);
    end
    events
        when edge(phase >= 1)
            n = n + 1;
            gate = (if duty > 0, 1 else 0 end);
        elsewhen edge(phase >= duty)
            gate = 0;
        end
    end
end

intermediates(Access = private)
    falls = if synchronous, 1 - least else nozc(min(max(ends, 0), 1 - least)) end;  % s_off of the averages
    both = least + falls;
end

modecharts(ExternalAccess = observe)
    way = modechart
        modes
            mode RESTS  % No current
                equations
                    s_on == 0;
                    s_off == 0;
                    i_c == i_L;
                    L * der(i_L) == {0, 'V'};
                end
            end
            mode RUNS  % Averages over the pulses
                equations
                    s_on == least;
                    s_off == falls;
                    i_c == i_L / both;
                    L * der(i_L) == (least * v_on - falls * v_off) / both;
                end
            end
            mode RISES  % The switch conducts
                equations
                    s_on == 1;
                    s_off == 0;
                    i_c == i_L;
                    L * der(i_L) == v_on;
                end
            end
            mode FALLS  % The diode or the second switch conducts
                equations
                    s_on == 0;
                    s_off == 1;
                    i_c == i_L;
                    L * der(i_L) == -v_off;
                end
            end
        end
        transitions
            RESTS -> RUNS : begins && (synchronous || u_on > {0, 'V'});
            RESTS -> RISES : rises && (synchronous || u_on > {0, 'V'});
            RESTS -> FALLS : ~rises && u_off + V_down < {0, 'V'};
            RUNS -> FALLS : off;
            RUNS -> RESTS : ~synchronous && i_L <= {0, 'A'} && v_on < {0, 'V'};
            RISES -> FALLS : ~rises && (~off || i_L >= {0, 'A'});
            RISES -> RESTS : ~synchronous && i_L <= {0, 'A'} && v_on < {0, 'V'};
            FALLS -> RUNS : begins && (synchronous || i_L > {0, 'A'} || u_on > {0, 'V'});
            FALLS -> RISES : (rises && (synchronous || i_L > {0, 'A'} || u_on > {0, 'V'})) || (off && i_L < {-1, 'mA'});
            FALLS -> RESTS : (~synchronous || off) && i_L <= {0, 'A'} && v_off > {0, 'V'};
        end
    end
end
```

Equations from `electronics.converters.coil_ports`:

```scape
branches
    i_p : p.i -> n.i;
    i_o : n.i -> o.i;
end

intermediates(Access = protected)
    v_in = p.v - n.v;
    v_o = o.v - n.v;
end
```

Equations:

```scape
equations
    u_on == v_in;
    u_off == v_o - v_in;
    i_p == (s_on + s_off) * i_c;
    i_o == s_off * i_c;
end
```

## `step_up_down`

Converter that steps a voltage up or down
Stores energy from p in a coil and gives it to o. The voltage of o above n is positive with four switches, or negative with inverted = true and one switch and a diode. Put a capacitor at o.

**Assumptions:** switches and diode change at once and without loss, and the coil does not saturate.

**Equations:** without losses the size of the output is v\_in duty/(1 - duty) while the current of the coil does not end, and v\_in duty sqrt(R/(2 L f)) with a load R if it does (R. W. Erickson and D. Maksimovic, Fundamentals of
Power Electronics). The input duty is the share of the time in which the coil is connected to p.
Energy: stores L i\_L^2/2. The rest is the heat of the coil, the switches and the diode.
Limits: losses of switching and those that the ripple adds to averages are left out. With four switches, R\_on and R\_diode stand for two parts in series. Keep duty below 0.9.
The default values are typical of a converter for 2 A.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | in |
| `n` | `foundation.electrical.electrical` | gnd |
| `o` | `foundation.electrical.electrical` | out |

| Input | Unit | Meaning |
| --- | --- | --- |
| `duty` |  | Share of the time in which the switch conducts, d |

| Output | Unit | Meaning |
| --- | --- | --- |
| `current` | `A` | Current of the coil, iL |
| `heat` | `W` | Heat of coil, switch and diode, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `electronics.drivers.detail.averages` | [`electronics.drivers.detail`](electronics.drivers.md#detail): `averages`, `pulses` | Averages, or every pulse |
| `f` | `200` | `kHz` | Frequency of the pulses |
| `L` | `22` | `uH` | Inductance of the coil |
| `R_L` | `50` | `mOhm` | Resistance of the coil |
| `R_on` | `80` | `mOhm` | Resistance of a conducting switch |
| `V_diode` | `0.4` | `V` | Voltage at which the diode begins to conduct |
| `R_diode` | `50` | `mOhm` | Resistance of the conducting diode |
| `synchronous` | `false` | `true or false` | Does a second switch take the place of the diode? |
| `inverted` | `false` | `true or false` | Is the output negative? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_L` | `0` | `A` | Current of the coil |
| `i_p` | `0` | `A` | Current into p |
| `i_o` | `0` | `A` | Current out of o |

Equations from `electronics.converters.switched_coil`:

```scape
intermediates(Access = private)
    d = nozc(min(max(duty, 0), 1));
    off = duty <= 0;
    v_on = u_on - R_up * i_c;
    v_off = u_off + V_down + R_down * i_c;
end

intermediates(Access = private, Energy = stored)
    field = L * i_L^2 / 2;
end

intermediates(Access = protected, Energy = lost)
    warmth = (s_on * R_up + s_off * R_down) * i_c^2 + s_off * V_down * i_c;
end

equations
    assert(f > {0, 'Hz'} && L > {0, 'H'}, 'f and L must be greater than 0');
    assert(R_L >= {0, 'Ohm'} && R_on > {0, 'Ohm'} && R_diode > {0, 'Ohm'}, 'R_L must be 0 Ohm or more, and R_on and R_diode greater than 0 Ohm');
    assert(V_diode >= {0, 'V'}, 'V_diode must be 0 V or more');
    current == i_L;
    heat == warmth;
end

if model == electronics.drivers.detail.averages
    intermediates(Access = private)
        begins = duty > 1e-3;
        rises = false;
        least = nozc(max(d, 1e-3));
        ends = 2 * L * f * i_L / (least * nozc(max(v_on, {1, 'mV'}))) - least;
    end
else
    variables(Event = true, Access = private)
        n = 0;     % Finished periods
        gate = 0;  % 1 while the switch shall conduct
    end
    intermediates(Access = private)
        phase = f * time - n;
        begins = false;
        rises = gate > 0.5;
        least = 1;
        ends = 0;
    end
    equations(Initial = true)
        gate == (if duty > 0, 1 else 0 end);
    end
    events
        when edge(phase >= 1)
            n = n + 1;
            gate = (if duty > 0, 1 else 0 end);
        elsewhen edge(phase >= duty)
            gate = 0;
        end
    end
end

intermediates(Access = private)
    falls = if synchronous, 1 - least else nozc(min(max(ends, 0), 1 - least)) end;  % s_off of the averages
    both = least + falls;
end

modecharts(ExternalAccess = observe)
    way = modechart
        modes
            mode RESTS  % No current
                equations
                    s_on == 0;
                    s_off == 0;
                    i_c == i_L;
                    L * der(i_L) == {0, 'V'};
                end
            end
            mode RUNS  % Averages over the pulses
                equations
                    s_on == least;
                    s_off == falls;
                    i_c == i_L / both;
                    L * der(i_L) == (least * v_on - falls * v_off) / both;
                end
            end
            mode RISES  % The switch conducts
                equations
                    s_on == 1;
                    s_off == 0;
                    i_c == i_L;
                    L * der(i_L) == v_on;
                end
            end
            mode FALLS  % The diode or the second switch conducts
                equations
                    s_on == 0;
                    s_off == 1;
                    i_c == i_L;
                    L * der(i_L) == -v_off;
                end
            end
        end
        transitions
            RESTS -> RUNS : begins && (synchronous || u_on > {0, 'V'});
            RESTS -> RISES : rises && (synchronous || u_on > {0, 'V'});
            RESTS -> FALLS : ~rises && u_off + V_down < {0, 'V'};
            RUNS -> FALLS : off;
            RUNS -> RESTS : ~synchronous && i_L <= {0, 'A'} && v_on < {0, 'V'};
            RISES -> FALLS : ~rises && (~off || i_L >= {0, 'A'});
            RISES -> RESTS : ~synchronous && i_L <= {0, 'A'} && v_on < {0, 'V'};
            FALLS -> RUNS : begins && (synchronous || i_L > {0, 'A'} || u_on > {0, 'V'});
            FALLS -> RISES : (rises && (synchronous || i_L > {0, 'A'} || u_on > {0, 'V'})) || (off && i_L < {-1, 'mA'});
            FALLS -> RESTS : (~synchronous || off) && i_L <= {0, 'A'} && v_off > {0, 'V'};
        end
    end
end
```

Equations from `electronics.converters.coil_ports`:

```scape
branches
    i_p : p.i -> n.i;
    i_o : n.i -> o.i;
end

intermediates(Access = protected)
    v_in = p.v - n.v;
    v_o = o.v - n.v;
end
```

Equations:

```scape
equations
    u_on == v_in;
    u_off == sign * v_o;
    i_p == s_on * i_c;
    i_o == sign * s_off * i_c;
end
```

## `voltage_control`

Control of a converter
Finds the share duty of the pulses with which the output v of a converter stays at V\_set, and never asks the coil for more than I\_most.

**Assumptions:** it acts continuously, and measures voltage and current without error.

**Equations:** two controls in a row. The outer one makes the wanted current of the coil i\_ref = min(max(K\_v e + z, 0), I) from e = V - v, where V rises from 0 V to V\_set within t\_soft. The inner one makes duty = min(max(K\_i (i\_ref - i) + y, 0), d\_most).
The integrals follow dz/dt = (i\_ref - z)/T\_v and dy/dt = (duty - y)/T\_i, so that they do not run on while a limit holds.
I is the smaller one of I\_most and the input limit. While enable is 0.5 or less, duty is 0 and both integrals go back to 0.
Energy: exchanges none.
Limits: with pulses, the ripple of the current also reaches duty, which costs a little accuracy of the current and not of the voltage.
If the current of the coil ends in each period, the inner control becomes slow, and the output swings and rises too high at the start. For a converter without synchronous = true, give I\_light about 0.1 I\_most:
the share is then at most d\_most i\_ref/I\_light. The voltage stays exact, but i\_ref is more than the current that flows.
electronics.data\_sheets.converter\_control finds K\_v, T\_v, K\_i and T\_i for a coil and a capacitor.
The default values suit a converter from 12 V with 22 uH, 100 uF and 200 kHz.

| Input | Unit | Meaning |
| --- | --- | --- |
| `v` | `V` | Voltage of the output, v |
| `i` | `A` | Current of the coil, iL |
| `limit` | `A` | Another limit for the current of the coil, lim |
| `enable` |  | on |

| Output | Unit | Meaning |
| --- | --- | --- |
| `duty` |  | d |
| `i_ref` | `A` | Wanted current of the coil, ir |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_set` | `5` | `V` | Voltage of the output |
| `I_most` | `3` | `A` | Largest current of the coil |
| `d_most` | `0.9` |  | Largest share |
| `t_soft` | `2` | `ms` | Time in which the output rises at the start |
| `K_v` | `1.4` | `A/V` | Gain of the control of the voltage |
| `T_v` | `0.2` | `ms` | Its integral time |
| `K_i` | `0.15` | `1/A` | Gain of the control of the current |
| `T_i` | `36` | `us` | Its integral time |
| `I_light` | `0` | `A` | Wanted current below which duty is limited, or 0 A for no such limit |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `z` | `0` | `A` |  |
| `y` | `0` |  |  |

Equations:

```scape
intermediates(Access = private)
    most = min(I_most, limit);
    i_free = K_v * (V_set * nozc(min((time - t_on) / t_soft, 1)) - v) + z;
    d_free = K_i * (i_ref - i) + y;
    d_now = d_most * (if I_light > {0, 'A'}, nozc(min(i_ref / I_light, 1)) else 1 end);
end

events
    when edge(enable > 0.5)
        t_on = time;
    end
end

equations
    assert(V_set > {0, 'V'} && I_most > {0, 'A'} && t_soft > {0, 's'}, 'V_set, I_most and t_soft must be greater than 0');
    assert(d_most > 0 && d_most <= 1, 'd_most must be greater than 0 and at most 1');
    assert(K_v > {0, 'A/V'} && K_i > {0, '1/A'} && T_v > {0, 's'} && T_i > {0, 's'}, 'K_v, K_i, T_v and T_i must be greater than 0');
    assert(I_light >= {0, 'A'}, 'I_light must be 0 A or more');
    i_ref == nozc(min(max(i_free, {0, 'A'}), max(most, {0, 'A'})));
    if enable > 0.5
        duty == nozc(min(max(d_free, 0), d_now));
        der(z) == (i_ref - z) / T_v;
        der(y) == (duty - y) / T_i;
    else
        duty == 0;
        der(z) == -z / T_i;
        der(y) == -y / T_i;
    end
end
```
