<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electrical.converters

## `averaged_cell_arm`

Arm with cells, averaged
One of the six arms of a modular multilevel converter: N half bridges in
series, each with its own capacitor. The share d of them is inserted, and the
current flows past the others. Voltages are averages over a period of the
carrier, and all cells together are one capacitor, so steps of the solver can
be long and do not depend on N. It has the ports of switching\_cell\_arm.

**Assumptions:** all cells have the same voltage, and N d need not be whole. In each
cell one device conducts with the resistance R\_on. Its switching costs nothing.
d is limited to the range from 0 to 1. What describes pulses and balance has no
effect here.

**Equations:** v = d v\_sum + N R\_on i and (C/N) dv\_sum/dt = d i, for a current i
from p to n.
Energy: C v\_sum^2/(2 N) is stored, and N R\_on i^2 leaves as heat through H.
Limits: the diodes of the cells are not modelled, so the voltage of a cell must
not be negative, and the arm cannot be blocked.
The default values are typical of a converter for 10 kV and 2 MVA.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Input | Unit | Meaning |
| --- | --- | --- |
| `d` |  | d |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `N` | `10` |  | Number of cells in each arm |
| `C` | `3` | `mF` | Capacitance of a cell |
| `R_on` | `4` | `mOhm` | Resistance of the device that conducts in a cell |
| `V_start` | `1` | `kV` | Voltage of each cell at the start |
| `pulses` | `electrical.converters.cell_pulses.carrier` | [`electrical.converters.cell_pulses`](electrical.converters.md#cell_pulses): `carrier`, `nearest` | How the number of inserted cells follows the signal |
| `balance` | `electrical.converters.cell_balance.sorted` | [`electrical.converters.cell_balance`](electrical.converters.md#cell_balance): `sorted`, `fixed` | Which cells are inserted |
| `f_sw` | `2` | `kHz` | Frequency of the carrier, and of sorting the cells |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current from p to n |
| `v` | `0` | `V` | Voltage of p above n |
| `v_sum` | `0` | `V` | Sum of the voltages of all cells |
| `loss` | `0` | `W` | Heat flow out of H |
| `v_all` | `N * V_start` | `kg*m^2*s^-3*A^-1` | Voltage of the capacitor that stands for all cells |

Equations from `electrical.converters.cell_data`:

```scape
equations
    assert(N >= 1 && N == round(N), 'N must be a whole number of 1 or more');
    assert(C > {0, 'F'}, 'C must be greater than 0 F');
    assert(R_on >= {0, 'Ohm'}, 'R_on must be 0 Ohm or more');
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
end
```

Equations from `electrical.converters.cell_arm`:

```scape
intermediates(Access = protected)
    share = if d <= 0, 0 elseif d >= 1, 1 else d end;
end

branches
    i : p.i -> n.i;
    loss : * -> H.Q;
end

equations
    v == p.v - n.v;
    loss == N * R_on * i^2;
end
```

Equations:

```scape
intermediates(Access = private, Energy = stored)
    charge = C * v_all^2 / (2 * N);
end

intermediates(Access = private, Energy = lost)
    warmth = N * R_on * i^2;
end

equations
    assert(v_all >= -0.01 * N * V_start, 'the voltage of the cells must not be negative');
    v_sum == v_all;
    C / N * der(v_all) == share * i;
    v == share * v_all + N * R_on * i;
end
```

## `averaged_dual_active_bridge`

Dual active bridge, averaged
Two full bridges at both sides of a transformer with leakage, without their
pulses: voltages and currents are averages over a period, so steps of the
solver can be long. It has the ports of switching\_dual\_active\_bridge, where the
input d and the currents I\_1 and I\_2 are explained. Put a capacitor between o
and m.

**Assumptions:** those of switching\_dual\_active\_bridge. Voltages and d change little
within a period, and the current of the transformer is always that of the
steady state.

**Equations:** a square wave of 1 V drives through L and R a current whose mean
product with another square wave, ahead by the share d, is g(d, a)/(2 f L) with
g = (1 - 2 d + 2/a (exp(a (d - 1/2))/cosh(a/2) - 1))/a and a = R/(2 f L). The
currents are sums of two such products, one for each bridge. Without
resistance g = -d (1 - d), so i\_1 = v\_2 d (1 - \|d\|)/(2 N f L) and
i\_2 = v\_1 d (1 - \|d\|)/(2 N f L) with N = ratio. I\_1 and I\_2 are those without
resistance.
Energy: stores none. What enters at p and does not leave at o is the heat of R
for the current with all its ripple, and leaves through H.
Limits: the direct current that a sudden change of d leaves in the coil is not
shown. d is limited to the range from -1 to 1. The output needs a connection to
ground of its own.
The default values are typical of a charger of 10 kW between two lines of 400 V.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `o` | `foundation.electrical.electrical` | out |
| `m` | `foundation.electrical.electrical` | gnd |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `d` |  | Share of half a period by which the bridge at o follows, d |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f` | `50` | `kHz` | Frequency of both bridges |
| `ratio` | `1` |  | Turns of the winding at o relative to that at p |
| `L` | `30` | `uH` | Leakage inductance and that of a coil in series, seen from p |
| `R` | `50` | `mOhm` | Resistance of four switches and both windings, seen from p |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_1` | `0` | `A` | Current from p to n |
| `i_2` | `0` | `A` | Current out of o and back into m |
| `loss` | `0` | `W` | Heat flow out of H |
| `I_1` | `0` | `A` | Current that the bridge at p turns off; its edges can be soft if it is positive |
| `I_2` | `0` | `A` | The same for the bridge at o, seen from p |

Equations from `electrical.converters.isolated_ports`:

```scape
intermediates
    v_1 = p.v - n.v;  % Direct voltage at p and n
    v_2 = o.v - m.v;  % Direct voltage at o and m
end

branches
    i_1 : p.i -> n.i;
    i_2 : m.i -> o.i;
    loss : * -> H.Q;
end
```

Equations from `electrical.converters.dual_active_bridge_ports`:

```scape
intermediates(Access = protected)
    shift = nozc(min(max(d, -1), 1));
    v_s = v_2 / ratio;  % Voltage of the second bridge, seen from p
    % Currents that turn off the switches, if there is no resistance.
    edge_1 = (v_1 - (1 - 2 * abs(shift)) * v_s) / (4 * f * L);
    edge_2 = (v_s - (1 - 2 * abs(shift)) * v_1) / (4 * f * L);
end

equations
    assert(f > {0, 'Hz'} && ratio > 0 && L > {0, 'H'}, 'f, ratio and L must be greater than 0');
    assert(R >= {0, 'Ohm'}, 'R must be 0 Ohm or more');
end
```

Equations:

```scape
intermediates(Access = private)
    a = R / (2 * f * L);
    G = 1 / (2 * f * L);
    own = square_product(0, a);
    to_1 = if shift >= 0, square_product(shift, a) else -square_product(1 + shift, a) end;
    to_2 = if shift >= 0, -square_product(1 - shift, a) else square_product(-shift, a) end;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = v_1 * i_1 - v_2 * i_2;
end

equations
    i_1 == G * (v_1 * own - v_s * to_1);
    i_2 == G * (v_1 * to_2 - v_s * own) / ratio;
    I_1 == edge_1;
    I_2 == edge_2;
    loss == warmth;
end
```

## `averaged_half_bridge`

Half bridge, averaged
Two switches with diodes that connect a to p for the share d of the time, and
to n for the rest. Voltages and currents are averages over a period of the
carrier, so steps of the solver can be long. It has the ports of
switching\_half\_bridge and detailed\_half\_bridge.

**Assumptions:** the current changes little within a period, and there is no dead
time. All devices have the temperature of H. Energies of switching grow in
proportion to the voltage. A share of 0 or 1 does not switch at all, and d is
limited to this range.

**Equations:** v\_a - v\_n = d v\_dc - drop. For a current i out of a,
drop = d V\_switch(i, T) + (1 - d) V\_diode(i, T), and for a current into a the
diodes and the switches change places. The current into p is d i + i\_sw with
i\_sw = f\_sw (E\_on + E\_off + E\_rec)/V\_data. The heat out of H is
drop i + i\_sw v\_dc, which is all that is lost between the electrical ports.
Limits: the voltage of p above n must not be negative. If the current of the
real converter stops within each period, the average is not right.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `a` | `foundation.electrical.electrical` | a |

| Input | Unit | Meaning |
| --- | --- | --- |
| `d` |  | d |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_sw` | `10` | `kHz` | Frequency of the carrier |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_switch` | `[0, 0; 0.85, 0.75; 1.15, 1.15; 1.35, 1.45; 1.7, 2; 2.3, 3]` | `6 by 2 array V` | Voltage of a conducting switch; a row for each current, a column for each temperature |
| `V_diode` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Voltage of a conducting diode |
| `E_on` | `[0, 0; 1e-3, 1.5e-3; 3e-3, 4.5e-3; 6e-3, 9e-3; 13e-3, 19e-3; 32e-3, 45e-3]` | `6 by 2 array J` | Energy lost in turning on a switch, at V\_data |
| `E_off` | `[0, 0; 1e-3, 1.5e-3; 4e-3, 6e-3; 8e-3, 12e-3; 16e-3, 23e-3; 31e-3, 44e-3]` | `6 by 2 array J` | Energy lost in turning off a switch, at V\_data |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy of a diode, at V\_data |
| `V_data` | `600` | `V` | Voltage at which the energies were measured |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current out of a |
| `i_p` | `0` | `A` | Current into p |
| `i_n` | `0` | `A` | Current into n |
| `loss` | `0` | `W` | Heat flow out of H |

Equations from `electrical.converters.loss_data`:

```scape
equations
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(I_data(1) == {0, 'A'} && V_switch(1, 1) == {0, 'V'} && V_diode(1, 1) == {0, 'V'}, 'the first point of the tables must be 0 A with 0 V');
end
```

Equations from `electrical.converters.half_bridge_tables`:

```scape
intermediates
    v_dc = p.v - n.v;  % Direct voltage
end

intermediates(Access = protected)
    V_p = tablelookup(I_both, T_data, V_high, i, H.T);
    V_n = tablelookup(I_both, T_data, V_low, i, H.T);
    % Charges, because the energies grow in proportion to the voltage.
    Q_rise = tablelookup(I_both, T_data, E_rise, i, H.T) / V_data;
    Q_fall = tablelookup(I_both, T_data, E_fall, i, H.T) / V_data;
end

branches
    i : * -> a.i;
    i_p : p.i -> *;
    i_n : n.i -> *;
    loss : * -> H.Q;
end

equations
    assert(v_dc > -0.01 * V_data, 'the voltage of p above n must not be negative');
    drop == s * V_p + (1 - s) * V_n;
    a.v - n.v == s * v_dc - drop;
    i_p == s * i + i_sw;
    i_n == i - i_p;
    loss == drop * i + i_sw * v_dc;
end
```

Equations:

```scape
equations
    s == (if d <= 0, 0 elseif d >= 1, 1 else d end);
    i_sw == (if d <= 0 || d >= 1, {0, 'A'} else f_sw * (Q_rise + Q_fall) end);
end
```

## `averaged_three_level_leg`

Leg with three levels, averaged
One phase of a neutral-point-clamped converter with four switches and six
diodes. Voltages and currents are averages over a period of the carrier, so
steps of the solver can be long. It has the ports of
switching\_three\_level\_leg and detailed\_three\_level\_leg.

**Assumptions:** the current changes little within a period, and there is no dead
time. All devices have the temperature of H. Energies of switching grow in
proportion to the voltage. A signal of 0, -1 or 1 does not switch at all, and
u is limited to the range from -1 to 1.

**Equations:** v\_a - v\_o = u v\_po - drop for u \> 0 and u v\_on - drop for u \< 0,
where v\_po and v\_on are the voltages of the upper and the lower half. The
phase is connected to p for the share u or to n for the share -u, and
otherwise to o. For a current i out of a, two switches conduct at p, two diodes
at n, and one of each at o; for a current into a, the switches are at n. The
losses of switching are f\_sw (E\_on + E\_off + E\_rec) at the voltage of the half
that is in use, and are taken from it. The heat out of H is all that is lost.
Limits: the voltages of both halves must not be negative.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `o` | `foundation.electrical.electrical` | 0 |
| `a` | `foundation.electrical.electrical` | a |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_sw` | `10` | `kHz` | Frequency of the carrier |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_switch` | `[0, 0; 0.85, 0.75; 1.15, 1.15; 1.35, 1.45; 1.7, 2; 2.3, 3]` | `6 by 2 array V` | Voltage of a conducting switch; a row for each current, a column for each temperature |
| `V_diode` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Voltage of a conducting diode |
| `E_on` | `[0, 0; 1e-3, 1.5e-3; 3e-3, 4.5e-3; 6e-3, 9e-3; 13e-3, 19e-3; 32e-3, 45e-3]` | `6 by 2 array J` | Energy lost in turning on a switch, at V\_data |
| `E_off` | `[0, 0; 1e-3, 1.5e-3; 4e-3, 6e-3; 8e-3, 12e-3; 16e-3, 23e-3; 31e-3, 44e-3]` | `6 by 2 array J` | Energy lost in turning off a switch, at V\_data |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy of a diode, at V\_data |
| `V_data` | `600` | `V` | Voltage at which the energies were measured |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current out of a |
| `i_p` | `0` | `A` | Current into p |
| `i_o` | `0` | `A` | Current into o |
| `i_n` | `0` | `A` | Current into n |
| `loss` | `0` | `W` | Heat flow out of H |

Equations from `electrical.converters.loss_data`:

```scape
equations
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(I_data(1) == {0, 'A'} && V_switch(1, 1) == {0, 'V'} && V_diode(1, 1) == {0, 'V'}, 'the first point of the tables must be 0 A with 0 V');
end
```

Equations from `electrical.converters.three_level_tables`:

```scape
intermediates
    v_upper = p.v - o.v;  % Voltage of p above o
    v_lower = o.v - n.v;  % Voltage of o above n
end

intermediates(Access = protected)
    V_p = tablelookup(I_both, T_data, V_high, i, H.T);
    V_n = tablelookup(I_both, T_data, V_low, i, H.T);
    % Charges, because the energies grow in proportion to the voltage.
    Q_rise = tablelookup(I_both, T_data, E_rise, i, H.T) / V_data;
    Q_fall = tablelookup(I_both, T_data, E_fall, i, H.T) / V_data;
end

branches
    i : * -> a.i;
    i_p : p.i -> *;
    i_o : o.i -> *;
    i_n : n.i -> *;
    loss : * -> H.Q;
end

equations
    assert(v_upper > -0.01 * V_data, 'the voltage of p above o must not be negative');
    assert(v_lower > -0.01 * V_data, 'the voltage of o above n must not be negative');
    % Two devices conduct in series: two switches, two diodes, or one of each.
    drop == V_p + V_n + (s_p - s_n) * (V_p - V_n);
    a.v - o.v == s_p * v_upper - s_n * v_lower - drop;
    i_p == s_p * i + i_u;
    i_n == s_n * i - i_l;
    i_p + i_o + i_n == i;
    loss == drop * i + i_u * v_upper + i_l * v_lower;
end
```

Equations:

```scape
equations
    s_p == (if u <= 0, 0 elseif u >= 1, 1 else u end);
    s_n == (if u >= 0, 0 elseif u <= -1, 1 else -u end);
    i_u == (if u <= 0 || u >= 1, {0, 'A'} else f_sw * (Q_rise + Q_fall) end);
    i_l == (if u >= 0 || u <= -1, {0, 'A'} else f_sw * (Q_rise + Q_fall) end);
end
```

## `cell_balance`

Which cells of an arm are inserted

| Choice | Value | Meaning |
| --- | --- | --- |
| `sorted` | `1` | Those with the lowest voltages while the current charges them, otherwise those with the highest |
| `fixed` | `2` | Always the first ones, so that the voltages drift apart |

## `cell_pulses`

How the number of inserted cells follows a signal

| Choice | Value | Meaning |
| --- | --- | --- |
| `carrier` | `1` | One cell at a time switches with a triangular carrier, the others stay |
| `nearest` | `2` | The nearest whole number of cells, without a carrier |

## `detailed_half_bridge`

Half bridge from single devices
Two IGBTs with diodes and the generator of their pulses. They are turned on by
the same carrier as in switching\_half\_bridge, but the time t\_dead later than
the other one was turned off. It has the ports of averaged\_half\_bridge and
switching\_half\_bridge.

**Assumptions:** those of electrical.semiconductors.igbt, whose tables get the
values of this component. Both devices heat H directly.

**Equations:** those of its parts. While both devices are off, the current itself
chooses a diode. The output voltage is therefore lower by up to
t\_dead f\_sw v\_dc if the current flows out of a, and higher if it flows in.
Limits: t\_dead must be longer than t\_tail and t\_rec and shorter than the
pulses.

![Parts and connections of `detailed_half_bridge`](diagrams/electrical.converters.detailed_half_bridge.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `a` | `foundation.electrical.electrical` | a |

| Input | Unit | Meaning |
| --- | --- | --- |
| `d` |  | d |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_sw` | `10` | `kHz` | Frequency of the carrier |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_switch` | `[0, 0; 0.85, 0.75; 1.15, 1.15; 1.35, 1.45; 1.7, 2; 2.3, 3]` | `6 by 2 array V` | Voltage of a conducting switch; a row for each current, a column for each temperature |
| `V_diode` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Voltage of a conducting diode |
| `E_on` | `[0, 0; 1e-3, 1.5e-3; 3e-3, 4.5e-3; 6e-3, 9e-3; 13e-3, 19e-3; 32e-3, 45e-3]` | `6 by 2 array J` | Energy lost in turning on a switch, at V\_data |
| `E_off` | `[0, 0; 1e-3, 1.5e-3; 4e-3, 6e-3; 8e-3, 12e-3; 16e-3, 23e-3; 31e-3, 44e-3]` | `6 by 2 array J` | Energy lost in turning off a switch, at V\_data |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy of a diode, at V\_data |
| `V_data` | `600` | `V` | Voltage at which the energies were measured |
| `t_dead` | `1` | `us` | Time between turning off one device and turning on the other |
| `t_tail` | `0.5` | `us` | Time after turning off in which the switching losses occur |
| `t_rec` | `0.5` | `us` | Duration of the recovery of a diode |

| Part | Component | Meaning |
| --- | --- | --- |
| `pulses` | [`electrical.converters.pulse_generator`](electrical.converters.md#pulse_generator) | at(1, 1) |
| `upper` | [`electrical.semiconductors.igbt`](electrical.semiconductors.md#igbt) | at(2, 1) |
| `lower` | [`electrical.semiconductors.igbt`](electrical.semiconductors.md#igbt) | at(2, 2) |

Equations from `electrical.converters.loss_data`:

```scape
equations
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(I_data(1) == {0, 'A'} && V_switch(1, 1) == {0, 'V'} && V_diode(1, 1) == {0, 'V'}, 'the first point of the tables must be 0 A with 0 V');
end
```

Equations:

```scape
connections
    connect(d, pulses.d);
    connect(pulses.upper, upper.g);
    connect(pulses.lower, lower.g);
    connect(p, upper.p);
    connect(upper.n, lower.p, a);
    connect(lower.n, n);
    connect(H, upper.H, lower.H);
end

equations
    assert(t_dead >= t_tail && t_dead >= t_rec, 't_dead must be at least t_tail and t_rec');
end
```

## `detailed_three_level_leg`

Leg with three levels from single devices
One phase of a neutral-point-clamped converter: four IGBTs with diodes in a
row and two diodes that clamp the points between them to o. The first and the
third switch are pulsed by the upper carrier, the second and the fourth by the
lower one, as in switching\_three\_level\_leg but with dead time. It has the ports
of averaged\_three\_level\_leg and switching\_three\_level\_leg.

**Assumptions:** those of electrical.semiconductors.igbt and diode, whose tables
get the values of this component. All devices heat H directly.

**Equations:** those of its parts. While two devices are off, the current itself
chooses its path.
Limits: t\_dead must be longer than t\_tail and t\_rec and shorter than the
pulses.

![Parts and connections of `detailed_three_level_leg`](diagrams/electrical.converters.detailed_three_level_leg.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `o` | `foundation.electrical.electrical` | 0 |
| `a` | `foundation.electrical.electrical` | a |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_sw` | `10` | `kHz` | Frequency of the carrier |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_switch` | `[0, 0; 0.85, 0.75; 1.15, 1.15; 1.35, 1.45; 1.7, 2; 2.3, 3]` | `6 by 2 array V` | Voltage of a conducting switch; a row for each current, a column for each temperature |
| `V_diode` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Voltage of a conducting diode |
| `E_on` | `[0, 0; 1e-3, 1.5e-3; 3e-3, 4.5e-3; 6e-3, 9e-3; 13e-3, 19e-3; 32e-3, 45e-3]` | `6 by 2 array J` | Energy lost in turning on a switch, at V\_data |
| `E_off` | `[0, 0; 1e-3, 1.5e-3; 4e-3, 6e-3; 8e-3, 12e-3; 16e-3, 23e-3; 31e-3, 44e-3]` | `6 by 2 array J` | Energy lost in turning off a switch, at V\_data |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy of a diode, at V\_data |
| `V_data` | `600` | `V` | Voltage at which the energies were measured |
| `t_dead` | `1` | `us` | Time between turning off one device and turning on the other |
| `t_tail` | `0.5` | `us` | Time after turning off in which the switching losses occur |
| `t_rec` | `0.5` | `us` | Duration of the recovery of a diode |

| Part | Component | Meaning |
| --- | --- | --- |
| `shares` | `electrical.converters.level_shares` | at(1, 2) |
| `upper` | [`electrical.converters.pulse_generator`](electrical.converters.md#pulse_generator) | at(2, 1) |
| `lower` | [`electrical.converters.pulse_generator`](electrical.converters.md#pulse_generator) | at(2, 3) |
| `s1` | [`electrical.semiconductors.igbt`](electrical.semiconductors.md#igbt) | at(4, 1) |
| `s2` | [`electrical.semiconductors.igbt`](electrical.semiconductors.md#igbt) | at(4, 2) |
| `s3` | [`electrical.semiconductors.igbt`](electrical.semiconductors.md#igbt) | at(4, 3) |
| `s4` | [`electrical.semiconductors.igbt`](electrical.semiconductors.md#igbt) | at(4, 4) |
| `d1` | [`electrical.semiconductors.diode`](electrical.semiconductors.md#diode) | at(3, 2) |
| `d2` | [`electrical.semiconductors.diode`](electrical.semiconductors.md#diode) | at(3, 3) |

Equations from `electrical.converters.loss_data`:

```scape
equations
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(I_data(1) == {0, 'A'} && V_switch(1, 1) == {0, 'V'} && V_diode(1, 1) == {0, 'V'}, 'the first point of the tables must be 0 A with 0 V');
end
```

Equations:

```scape
connections
    connect(u, shares.u);
    connect(shares.upper, upper.d);
    connect(shares.lower, lower.d);
    connect(upper.upper, s1.g);
    connect(lower.upper, s2.g);
    connect(upper.lower, s3.g);
    connect(lower.lower, s4.g);
    connect(p, s1.p);
    connect(s1.n, s2.p, d1.n);
    connect(s2.n, s3.p, a);
    connect(s3.n, s4.p, d2.p);
    connect(s4.n, n);
    connect(d1.p, d2.n, o);
    connect(H, s1.H, s2.H, s3.H, s4.H, d1.H, d2.H);
end

equations
    assert(t_dead >= t_tail && t_dead >= t_rec, 't_dead must be at least t_tail and t_rec');
end
```

## `fidelity`

How closely a converter is modelled

| Choice | Value | Meaning |
| --- | --- | --- |
| `averaged` | `1` | Averages over the periods of the carrier, without events |
| `switching` | `2` | Every pulse, with ideal edges and losses from tables |
| `detailed` | `3` | Every device by itself, with dead time |

## `full_bridge`

Full bridge
Two half bridges that connect a load between a and b. The signal u sets the
average of the voltage of a above b as a share of the direct voltage, from -1
to 1, so power can flow in all four quadrants.

**Assumptions:** those of the half bridge that model chooses: averages without
pulses, pulses with losses from tables, or single devices with dead time. All
have the same ports. Both half bridges compare their share with the same
carrier, so that the voltage has three levels and its ripple twice the
frequency of the carrier.

**Equations:** those of two half bridges with d = (1 + u)/2 for a and
d = (1 - u)/2 for b. Without losses, v\_a - v\_b = u v\_dc on average.
Limits: the voltage of p above n must not be negative.

![Parts and connections of `full_bridge`](diagrams/electrical.converters.full_bridge.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `a` | `foundation.electrical.electrical` | a |
| `b` | `foundation.electrical.electrical` | b |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_sw` | `10` | `kHz` | Frequency of the carrier |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_switch` | `[0, 0; 0.85, 0.75; 1.15, 1.15; 1.35, 1.45; 1.7, 2; 2.3, 3]` | `6 by 2 array V` | Voltage of a conducting switch; a row for each current, a column for each temperature |
| `V_diode` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Voltage of a conducting diode |
| `E_on` | `[0, 0; 1e-3, 1.5e-3; 3e-3, 4.5e-3; 6e-3, 9e-3; 13e-3, 19e-3; 32e-3, 45e-3]` | `6 by 2 array J` | Energy lost in turning on a switch, at V\_data |
| `E_off` | `[0, 0; 1e-3, 1.5e-3; 4e-3, 6e-3; 8e-3, 12e-3; 16e-3, 23e-3; 31e-3, 44e-3]` | `6 by 2 array J` | Energy lost in turning off a switch, at V\_data |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy of a diode, at V\_data |
| `V_data` | `600` | `V` | Voltage at which the energies were measured |
| `model` | `electrical.converters.fidelity.switching` | [`electrical.converters.fidelity`](electrical.converters.md#fidelity): `averaged`, `switching`, `detailed` | Averages, pulses, or single devices with dead time |
| `t_dead` | `1` | `us` | Dead time, only with single devices |
| `t_tail` | `0.5` | `us` | Time after turning off in which the switching losses occur, only with single devices |
| `t_rec` | `0.5` | `us` | Duration of the recovery of a diode, only with single devices |

| Part | Component | Meaning |
| --- | --- | --- |
| `shares` | `electrical.converters.opposite_shares` | at(1, 1) |
| `leg_a` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 1) |
| `leg_b` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 2) |
| `leg_a` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 1) |
| `leg_b` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 2) |
| `leg_a` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 1) |
| `leg_b` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 2) |

Equations from `electrical.converters.loss_data`:

```scape
equations
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(I_data(1) == {0, 'A'} && V_switch(1, 1) == {0, 'V'} && V_diode(1, 1) == {0, 'V'}, 'the first point of the tables must be 0 A with 0 V');
end
```

Equations:

```scape
connections
    connect(u, shares.u);
    connect(shares.a, leg_a.d);
    connect(shares.b, leg_b.d);
    connect(p, leg_a.p, leg_b.p);
    connect(n, leg_a.n, leg_b.n);
    connect(H, leg_a.H, leg_b.H);
    connect(leg_a.a, a);
    connect(leg_b.a, b);
end
```

## `llc_converter`

Resonant converter with two coils and a capacitor (LLC)
A bridge gives a square wave with the frequency f to a capacitor, a coil and a
transformer whose magnetising inductance also takes part. Four diodes and a
capacitor make a direct voltage of it, which is isolated from the input. The
frequency sets the output: more voltage below the resonance, less above it.
Every edge and every change between the diodes is located exactly.

**Assumptions:** the switches conduct in both directions and change at once and
without loss. All leakage of the transformer belongs to L\_r, and it does not
saturate.

**Equations:** with N = ratio, L\_r di\_r/dt = v\_b - v\_c - R\_1 i\_r - v\_m,
C\_r dv\_c/dt = i\_r and L\_m di\_m/dt = v\_m. v\_b is v\_1 and -v\_1 in turn, or v\_1 and
0 with half\_bridge = true. While diodes conduct, N \|v\_m\| = v\_2 + V\_d + R\_2 i\_s with
i\_s = \|i\_r - i\_m\|/N; otherwise i\_r = i\_m. C\_o dv\_2/dt = i\_s - i\_2.
At f\_0 = 1/(2 pi sqrt(L\_r C\_r)) without losses, v\_2 = N v\_1 for any load, and
half of it with a half bridge.
The approximation by the fundamental gives, with x = f/f\_0, k = L\_m/L\_r,
Q = sqrt(L\_r/C\_r)/R\_e and R\_e = 8/pi^2 R/N^2 for a load R,
v\_2/(N v\_1) = 1/sqrt((1 + (1 - 1/x^2)/k)^2 + Q^2 (x - 1/x)^2)
(R. L. Steigerwald, A comparison of half-bridge resonant converter topologies,
IEEE Transactions on Power Electronics 3, 174 (1988)).
It is not exact: for k = 5 and Q from 0.1 to 0.5 it is too low below f\_0 and too
high above it, by up to 5 % between 0.8 f\_0 and 1.2 f\_0 and by up to 10 % between
0.7 f\_0 and 1.5 f\_0. Farther away or with more load it can miss about a quarter, and
below f\_0 it also misses more with hardly any load. This part follows the real
waves and has no such error.
Energy: stores that of both coils and both capacitors. The rest is the heat of
the resistances and the diodes, which leaves through H.
Limits: capacitances of the switches and the diodes are left out. A start at the
resonance with an empty capacitor C\_o gives a very high current; begin with a
higher frequency. The voltage of o above m must not be negative. The output
has no connection to the input, so it needs one to ground of its own.
The default values are typical of a supply of 1 kW from 400 V to 48 V.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `o` | `foundation.electrical.electrical` | out |
| `m` | `foundation.electrical.electrical` | gnd |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `f` | `kHz` | Frequency of the bridge, f |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `half_bridge` | `false` | `true or false` | Is the bridge only a half one, which gives half the voltage? |
| `ratio` | `0.12` |  | Turns of the winding at the rectifier relative to that at the bridge |
| `L_r` | `80` | `uH` | Inductance in resonance, with the leakage |
| `C_r` | `32` | `nF` | Capacitor in resonance |
| `L_m` | `400` | `uH` | Magnetising inductance, seen from the bridge |
| `C_o` | `100` | `uF` | Capacitor at the output |
| `R_1` | `0.2` | `Ohm` | Resistance of the switches, the coil and the winding at the bridge |
| `R_2` | `5` | `mOhm` | Resistance of the other winding and two diodes |
| `V_d` | `1` | `V` | Voltage at which two diodes in series begin to conduct |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_1` | `0` | `A` | Current from p to n |
| `i_2` | `0` | `A` | Current out of o and back into m |
| `loss` | `0` | `W` | Heat flow out of H |
| `i_r` | `0` | `A` | Current of the bridge, the coil and the capacitor in resonance |
| `i_m` | `0` | `A` | Magnetising current, seen from the bridge |
| `v_c` | `0` | `V` | Voltage of the capacitor in resonance |
| `v_o` | `0` | `V` | Voltage of the capacitor at the output |

Equations from `electrical.converters.isolated_ports`:

```scape
intermediates
    v_1 = p.v - n.v;  % Direct voltage at p and n
    v_2 = o.v - m.v;  % Direct voltage at o and m
end

branches
    i_1 : p.i -> n.i;
    i_2 : m.i -> o.i;
    loss : * -> H.Q;
end
```

Equations:

```scape
intermediates(Access = private)
    phase = turns - n_period;
    first = phase < 0.5 || phase >= 1;
    s = if first, 1 elseif half_bridge, 0 else -1 end;
    i_s = (i_r - i_m) / ratio;
    v_free = (s * v_1 - v_c - R_1 * i_r) * L_m / (L_r + L_m);  % Voltage of the transformer without diodes
    v_need = (v_o + V_d) / ratio;                              % Voltage at which diodes begin to conduct
end

intermediates(Access = private, Energy = stored)
    field = L_r * i_r^2 / 2 + L_m * i_m^2 / 2 + C_r * v_c^2 / 2 + C_o * v_o^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = R_1 * i_r^2 + side^2 * R_2 * i_s^2 + side * V_d * i_s;
end

events
    when edge(phase >= 1)
        n_period = n_period + 1;
    end
end

modecharts(ExternalAccess = observe)
    rectifier = modechart
        modes
            mode RESTS  % No diode conducts
                equations
                    v_m == v_free;
                    side == 0;
                end
            end
            mode FORWARD  % One pair conducts
                equations
                    v_m == v_need + R_2 * i_s / ratio;
                    side == 1;
                end
            end
            mode BACKWARD  % The other pair conducts
                equations
                    v_m == -v_need + R_2 * i_s / ratio;
                    side == -1;
                end
            end
        end
        transitions
            % A run can begin with any current through the diodes.
            RESTS -> FORWARD : time <= {0, 's'} && i_s > {0, 'A'};
            RESTS -> BACKWARD : time <= {0, 's'} && i_s < {0, 'A'};
            RESTS -> FORWARD : v_free > v_need;
            RESTS -> BACKWARD : v_free < -v_need;
            FORWARD -> RESTS : i_s <= {0, 'A'} && v_free < v_need;
            BACKWARD -> RESTS : i_s >= {0, 'A'} && v_free > -v_need;
        end
    end
end

equations
    assert(f > {0, 'Hz'}, 'f must be greater than 0 Hz');
    assert(ratio > 0 && L_r > {0, 'H'} && L_m > {0, 'H'}, 'ratio, L_r and L_m must be greater than 0');
    assert(C_r > {0, 'F'} && C_o > {0, 'F'}, 'C_r and C_o must be greater than 0 F');
    assert(R_1 >= {0, 'Ohm'} && R_2 >= {0, 'Ohm'} && V_d >= {0, 'V'}, 'R_1, R_2 and V_d must be 0 or more');
    assert(v_o > {-0.1, 'V'} - V_d, 'the voltage of o above m must not be negative');
    der(turns) == f;
    L_r * der(i_r) == s * v_1 - v_c - R_1 * i_r - v_m;
    C_r * der(v_c) == i_r;
    L_m * der(i_m) == v_m;
    C_o * der(v_o) == side * i_s - i_2;
    v_o == v_2;
    i_1 == s * i_r;
    loss == warmth;
end
```

## `modular_multilevel`

Modular multilevel converter
Six arms between a direct voltage and three phases, each with N half bridges in
series and a coil, as an inverter or as an active rectifier. Every half bridge
has its own capacitor. The signal u has a value from -1 to 1 for each phase and
sets the average voltage of the phase above the middle of the direct voltage as
a share of half the direct voltage.

**Assumptions:** those of the arm that model chooses: averages or pulses. Both have
the same ports. The shares of inserted cells follow u alone, without regard to
the voltages of the cells or the currents that circulate. The phases share the
carriers.

**Equations:** those of three legs, multilevel\_leg. Sine waves with the amplitude M
in u give phases with a peak of about M v\_dc/2. For a current of the peak I,
whose phase is phi behind, each arm also carries M I cos(phi)/4 as direct
current. If nothing else circulates, the energy of an arm swings by
v\_dc I/(2 w) (1 - (M cos(phi)/2)^2)^(3/2) from its least to its largest value, at
the angular frequency w.
Energy: in the capacitors and the coils. The resistances of devices and coils
give their heat to H, and there are no other losses.
Limits: those of the leg. Without a control of its own, a current with twice the
frequency circulates between the phases, which changes this swing.
The default values are typical of a converter for 10 kV and 2 MVA.

![Parts and connections of `modular_multilevel`](diagrams/electrical.converters.modular_multilevel.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `a` | `foundation.electrical.three_phase` | ~ |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` | `1 by 3 array` | u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `N` | `10` |  | Number of cells in each arm |
| `C` | `3` | `mF` | Capacitance of a cell |
| `R_on` | `4` | `mOhm` | Resistance of the device that conducts in a cell |
| `V_start` | `1` | `kV` | Voltage of each cell at the start |
| `pulses` | `electrical.converters.cell_pulses.carrier` | [`electrical.converters.cell_pulses`](electrical.converters.md#cell_pulses): `carrier`, `nearest` | How the number of inserted cells follows the signal |
| `balance` | `electrical.converters.cell_balance.sorted` | [`electrical.converters.cell_balance`](electrical.converters.md#cell_balance): `sorted`, `fixed` | Which cells are inserted |
| `f_sw` | `2` | `kHz` | Frequency of the carrier, and of sorting the cells |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `model` | `electrical.converters.fidelity.switching` | [`electrical.converters.fidelity`](electrical.converters.md#fidelity): `averaged`, `switching`, `detailed` | Averages or pulses |
| `L_arm` | `8` | `mH` | Inductance of the coil of an arm |
| `R_arm` | `50` | `mOhm` | Resistance of the coil of an arm |
| `doubled` | `false` | `true or false` | With a carrier: do the arms of a leg switch in turn, for 2 N + 1 levels instead of N + 1? |

| Part | Component | Meaning |
| --- | --- | --- |
| `signals` | `electrical.converters.phase_signals` | at(1, 2) |
| `leg_a` | [`electrical.converters.multilevel_leg`](electrical.converters.md#multilevel_leg) | at(2, 1) |
| `leg_b` | [`electrical.converters.multilevel_leg`](electrical.converters.md#multilevel_leg) | at(2, 2) |
| `leg_c` | [`electrical.converters.multilevel_leg`](electrical.converters.md#multilevel_leg) | at(2, 3) |
| `joined` | `foundation.electrical.elements.phase_splitter` | at(3, 2) |

Equations from `electrical.converters.cell_data`:

```scape
equations
    assert(N >= 1 && N == round(N), 'N must be a whole number of 1 or more');
    assert(C > {0, 'F'}, 'C must be greater than 0 F');
    assert(R_on >= {0, 'Ohm'}, 'R_on must be 0 Ohm or more');
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
end
```

Equations from `electrical.converters.arm_data`:

```scape
equations
    assert(model ~= electrical.converters.fidelity.detailed, 'model must be averaged or switching, as there are no single devices here');
end
```

Equations:

```scape
connections
    connect(u, signals.u);
    connect(signals.a, leg_a.u);
    connect(signals.b, leg_b.u);
    connect(signals.c, leg_c.u);
    connect(p, leg_a.p, leg_b.p, leg_c.p);
    connect(n, leg_a.n, leg_b.n, leg_c.n);
    connect(H, leg_a.H, leg_b.H, leg_c.H);
    connect(leg_a.a, joined.a);
    connect(leg_b.a, joined.b);
    connect(leg_c.a, joined.c);
    connect(joined.p, a);
end
```

## `multilevel_leg`

Leg of a modular multilevel converter
One phase: an arm of N cells with a coil from p to the phase, and another one
from the phase to n. The signal u has a value from -1 to 1 and sets the average
voltage of the phase above the middle of the direct voltage as a share of half
the direct voltage. The capacitors of the cells replace the one between p and n.

**Assumptions:** those of the arm that model chooses: averages or pulses. Both have
the same ports. The shares of inserted cells follow u alone, without regard to
the voltages of the cells or the current that circulates.

**Equations:** the upper arm inserts the share (1 - u)/2 of its cells and the lower
one (1 + u)/2. With equal cells, whose voltages add up to v\_dc in each arm, the
phase without a current has the voltage u v\_dc/2 above the middle.
With a carrier, the pulses of both arms come together if doubled is false: N
cells are inserted in total at every moment, and the phase has N + 1 levels. If
it is true, they come in turn and the phase has 2 N + 1 levels, but the coils
take the voltage of a cell at each pulse.
Without a carrier, N cells are inserted in total and the phase has N + 1 levels,
whatever doubled is. If both arms ask for a whole number and a half, the lower
one rounds up and the upper one down.
Energy: in the capacitors and the coils. The resistances of devices and coils
give their heat to H, and there are no other losses.
Limits: those of the arms. i\_c swings with twice the frequency of a sine wave in
u, and is large if the coils and the capacitors are near resonance, which is at
the angular frequency sqrt(N (3 + 2 M^2)/(48 L\_arm C)) for the amplitude M of u.
If the load starts with a current, give coil\_u.i and coil\_l.i start values that
fit to it. Otherwise the start is a compromise, and a warning says so.
The default values are typical of a converter for 10 kV and 2 MVA.

![Parts and connections of `multilevel_leg`](diagrams/electrical.converters.multilevel_leg.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `a` | `foundation.electrical.electrical` | a |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `N` | `10` |  | Number of cells in each arm |
| `C` | `3` | `mF` | Capacitance of a cell |
| `R_on` | `4` | `mOhm` | Resistance of the device that conducts in a cell |
| `V_start` | `1` | `kV` | Voltage of each cell at the start |
| `pulses` | `electrical.converters.cell_pulses.carrier` | [`electrical.converters.cell_pulses`](electrical.converters.md#cell_pulses): `carrier`, `nearest` | How the number of inserted cells follows the signal |
| `balance` | `electrical.converters.cell_balance.sorted` | [`electrical.converters.cell_balance`](electrical.converters.md#cell_balance): `sorted`, `fixed` | Which cells are inserted |
| `f_sw` | `2` | `kHz` | Frequency of the carrier, and of sorting the cells |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `model` | `electrical.converters.fidelity.switching` | [`electrical.converters.fidelity`](electrical.converters.md#fidelity): `averaged`, `switching`, `detailed` | Averages or pulses |
| `L_arm` | `8` | `mH` | Inductance of the coil of an arm |
| `R_arm` | `50` | `mOhm` | Resistance of the coil of an arm |
| `doubled` | `false` | `true or false` | With a carrier: do the arms of a leg switch in turn, for 2 N + 1 levels instead of N + 1? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_c` | `0` | `A` | Current that flows from p to n through both arms |

| Part | Component | Meaning |
| --- | --- | --- |
| `shares` | `electrical.converters.arm_shares` | at(1, 2) |
| `coil_u` | `electrical.converters.arm_coil` | at(3, 1) |
| `coil_l` | `electrical.converters.arm_coil` | at(3, 3) |
| `upper` | [`electrical.converters.switching_cell_arm`](electrical.converters.md#switching_cell_arm) | at(2, 1) |
| `lower` | [`electrical.converters.switching_cell_arm`](electrical.converters.md#switching_cell_arm) | at(2, 3) |
| `upper` | [`electrical.converters.switching_cell_arm`](electrical.converters.md#switching_cell_arm) | at(2, 1) |
| `lower` | [`electrical.converters.switching_cell_arm`](electrical.converters.md#switching_cell_arm) | at(2, 3) |

Equations from `electrical.converters.cell_data`:

```scape
equations
    assert(N >= 1 && N == round(N), 'N must be a whole number of 1 or more');
    assert(C > {0, 'F'}, 'C must be greater than 0 F');
    assert(R_on >= {0, 'Ohm'}, 'R_on must be 0 Ohm or more');
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
end
```

Equations from `electrical.converters.arm_data`:

```scape
equations
    assert(model ~= electrical.converters.fidelity.detailed, 'model must be averaged or switching, as there are no single devices here');
end
```

Equations:

```scape
connections
    connect(u, shares.u);
    connect(shares.upper, upper.d);
    connect(shares.lower, lower.d);
    connect(p, upper.p);
    connect(upper.n, coil_u.p);
    connect(coil_u.n, a, coil_l.p);
    connect(coil_l.n, lower.p);
    connect(lower.n, n);
    connect(H, upper.H, lower.H, coil_u.H, coil_l.H);
end

equations
    i_c == (coil_u.i + coil_l.i) / 2;
end
```

## `phase_shifted_full_bridge`

Full bridge with shifted phases, transformer and rectifier
Two half bridges, each of them on for half of every period, drive a transformer.
The second one follows the first by the share d of half a period, and only
during this share the transformer gets a voltage. Four diodes and a coil make a
direct voltage of it, which is isolated from the input. Every edge and every
change between the diodes is located exactly. Put a capacitor between o and m.

**Assumptions:** the switches conduct in both directions and change at once and
without loss. The magnetising current of the transformer is left out. L\_s is
the whole leakage, seen from p.

**Equations:** with N = ratio, the bridge gives u v\_1 with u = 1, 0 or -1, and
u v\_1 = R\_1 i\_p + L\_s di\_p/dt + v\_t. While one pair of diodes conducts,
i\_p = N i\_o or -N i\_o, and N \|v\_t\| = V\_d + R\_2 i\_o + L\_o di\_o/dt + v\_2. While all
four conduct, v\_t = 0. After each zero of the voltage the current i\_p
must first change its sign, and the output gets nothing meanwhile. For a large
L\_o without losses this takes the share 4 N i\_o L\_s f/v\_1 away from d, so that
v\_2 = N v\_1 (d - 4 N i\_o L\_s f/v\_1) (J. A. Sabate et al., Design considerations
for high-voltage high-power full-bridge zero-voltage-switched PWM converter,
IEEE Applied Power Electronics Conference (1990)).
Energy: stores L\_s i\_p^2/2 + L\_o i\_o^2/2. The rest is the heat of the
resistances and the diodes, which leaves through H.
Limits: capacitances of the switches are left out, and with them the ringing at
the diodes and the losses of an edge that is not soft. d is limited to the range
from 0 to 1. A run must start with i\_p between -N i\_o and N i\_o. The output has
no connection to the input, so it needs one to ground of its own.
The default values are typical of a supply of 3 kW from 400 V to 48 V.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `o` | `foundation.electrical.electrical` | out |
| `m` | `foundation.electrical.electrical` | gnd |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `d` |  | Share of half a period by which the second half bridge follows, d |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f` | `100` | `kHz` | Frequency of the voltage at the transformer |
| `ratio` | `0.2` |  | Turns of the winding at the rectifier relative to that at the bridge |
| `L_s` | `10` | `uH` | Leakage inductance, seen from the bridge |
| `L_o` | `10` | `uH` | Inductance of the coil at the output |
| `R_1` | `0.1` | `Ohm` | Resistance of two switches and the winding at the bridge |
| `R_2` | `2` | `mOhm` | Resistance of the other winding, two diodes and the coil |
| `V_d` | `1` | `V` | Voltage at which two diodes in series begin to conduct |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_1` | `0` | `A` | Current from p to n |
| `i_2` | `0` | `A` | Current out of o and back into m |
| `loss` | `0` | `W` | Heat flow out of H |
| `i_p` | `0` | `A` | Current of the transformer at the bridge |
| `i_o` | `0` | `A` | Current of the coil at the output |

Equations from `electrical.converters.isolated_ports`:

```scape
intermediates
    v_1 = p.v - n.v;  % Direct voltage at p and n
    v_2 = o.v - m.v;  % Direct voltage at o and m
end

branches
    i_1 : p.i -> n.i;
    i_2 : m.i -> o.i;
    loss : * -> H.Q;
end
```

Equations:

```scape
intermediates(Access = private)
    phase = f * time - n_period;
    late = phase - nozc(min(max(d, 0), 1)) / 2;
    first = phase < 0.5 || phase >= 1;
    second = (late >= 0 && late < 0.5) || late >= 1;
    u = (if first, 1 else 0 end) - (if second, 1 else 0 end);
    % Voltage that drives the current of both coils up, through one or the other
    % pair of diodes, and the voltage at the rectifier that follows from it.
    against = V_d + (R_2 + ratio^2 * R_1) * i_o + v_2;
    up_a = ratio * u * v_1 - against;
    up_b = -ratio * u * v_1 - against;
    at_a = V_d + R_2 * i_o + v_2 + L_o / L_both * up_a;
    at_b = V_d + R_2 * i_o + v_2 + L_o / L_both * up_b;
end

intermediates(Access = private, Energy = stored)
    field = L_s * i_p^2 / 2 + L_o * i_o^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = R_1 * i_p^2 + R_2 * i_o^2 + V_d * i_o;
end

equations(Initial = true)
    % The end of a run can be some mA off, by the current of a late event.
    assert(abs(i_p) <= ratio * i_o + {10, 'mA'}, 'i_p must start between -N i_o and N i_o');
end

events
    when edge(phase >= 1)
        n_period = n_period + 1;
    end
end

modecharts(ExternalAccess = observe)
    rectifier = modechart
        modes
            mode RESTS  % No diode conducts
                equations
                    L_s * der(i_p) == {0, 'V'};
                    L_o * der(i_o) == {0, 'V'};
                end
            end
            mode FORWARD  % One pair conducts
                equations
                    i_p == ratio * i_o;
                    L_both * der(i_o) == up_a;
                end
            end
            mode BACKWARD  % The other pair conducts
                equations
                    i_p == -ratio * i_o;
                    L_both * der(i_o) == up_b;
                end
            end
            mode ALL  % All diodes conduct, and the transformer is shorted
                equations
                    L_s * der(i_p) == u * v_1 - R_1 * i_p;
                    L_o * der(i_o) == -V_d - R_2 * i_o - v_2;
                end
            end
        end
        transitions
            % A run can begin with any current of the coil.
            RESTS -> ALL : i_o > {0, 'A'} || V_d + v_2 < {0, 'V'};
            RESTS -> FORWARD : up_a > {0, 'V'};
            RESTS -> BACKWARD : up_b > {0, 'V'};
            FORWARD -> RESTS : i_o <= {0, 'A'} && up_a < {0, 'V'} && V_d + v_2 >= {0, 'V'};
            FORWARD -> ALL : at_a < {0, 'V'};
            BACKWARD -> RESTS : i_o <= {0, 'A'} && up_b < {0, 'V'} && V_d + v_2 >= {0, 'V'};
            BACKWARD -> ALL : at_b < {0, 'V'};
            ALL -> RESTS : i_o <= {0, 'A'} && V_d + v_2 > {0, 'V'};
            ALL -> FORWARD : i_p >= ratio * i_o && at_a > {0, 'V'};
            ALL -> BACKWARD : i_p <= -ratio * i_o && at_b > {0, 'V'};
        end
    end
end

equations
    assert(f > {0, 'Hz'} && ratio > 0, 'f and ratio must be greater than 0');
    assert(L_s > {0, 'H'} && L_o > {0, 'H'}, 'L_s and L_o must be greater than 0 H');
    assert(R_1 >= {0, 'Ohm'} && R_2 >= {0, 'Ohm'} && V_d >= {0, 'V'}, 'R_1, R_2 and V_d must be 0 or more');
    i_1 == u * i_p;
    i_2 == i_o;
    loss == warmth;
end
```

## `pulse_generator`

Pulses for the two switches of a half bridge
Compares the share d with a triangular carrier between 0 and 1. The upper
switch gets a signal of 1 while d is above the carrier, and the lower switch
while it is not. After each edge both are off for the time t\_dead.

**Assumptions:** the comparison takes place at every moment and not once in a
period. Every edge is located exactly. A share of 0 or less or of 1 or more
gives no pulses at all.

**Equations:** upper = 1 if d \> carrier, lower = 1 if d \<= carrier, and both are 0
until t\_dead after the last change. The carrier rises from 0 to 1 in the first
half of its period and falls in the second.

| Input | Unit | Meaning |
| --- | --- | --- |
| `d` |  | d |

| Output | Unit | Meaning |
| --- | --- | --- |
| `upper` |  | upper |
| `lower` |  | lower |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_sw` | `10` | `kHz` | Frequency of the carrier |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `t_dead` | `1` | `us` | Time between turning off one switch and turning on the other |

Equations:

```scape
intermediates(Access = private)
    phase = f_sw * time + shift - n;
    carrier = if phase < 0.5, 2 * phase else 2 - 2 * phase end;
    % A share of 0 or 1 only touches the carrier, which is no edge.
    high = d >= 1 || (d > 0 && d > carrier);
    waiting = time < t_edge + t_dead;
end

events
    when edge(phase >= 1)
        n = n + 1;
    end
    when edge(high) || edge(~high)
        t_edge = time;
    end
end

equations
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
    assert(t_dead >= {0, 's'}, 't_dead must be 0 s or more');
    upper == (if high && ~waiting, 1 else 0 end);
    lower == (if ~high && ~waiting, 1 else 0 end);
end
```

## `switching_cell_arm`

Arm with cells and pulses
One of the six arms of a modular multilevel converter: N half bridges in
series, each with its own capacitor. A whole number of them is inserted, and the
current flows past the others. Every change is located exactly, and every cell
has its own voltage. It has the ports of averaged\_cell\_arm.

**Assumptions:** the edges take no time, and there is no dead time. In each cell one
device conducts with the resistance R\_on. Its switching costs nothing. d is
limited to the range from 0 to 1.

**Equations:** v = sum(s\_k v\_k) + N R\_on i and C dv\_k/dt = s\_k i, where s\_k is 1
for an inserted cell and 0 otherwise. With the carrier c between 0 and 1, the
number of inserted cells is N d - c, rounded up: N carriers on top of each
other give the same. Without a carrier it is N d, rounded to the nearest number,
or N d - threshold, rounded up, if threshold is not 0.5.
Sorting takes place at each change of this number and at the start of each
period 1/f\_sw. If i charges the cells, those with the lowest voltages are
inserted, and otherwise those with the highest. The voltages then stay within a
band of about I/(f\_sw C), for the peak I of the current of the arm.
Energy: the sum of C v\_k^2/2 is stored, and N R\_on i^2 leaves as heat through H.
Limits: the diodes of the cells are not modelled, so the voltage of a cell must
not be negative, and the arm cannot be blocked. Sorting does not spare the
devices: a cell may switch much more often than the number of cells changes,
and insertions counts how often. With a carrier, f\_sw should be more than twice
N times the frequency of d, or its side bands reach down to this frequency.
The default values are typical of a converter for 10 kV and 2 MVA.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Input | Unit | Meaning |
| --- | --- | --- |
| `d` |  | d |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `N` | `10` |  | Number of cells in each arm |
| `C` | `3` | `mF` | Capacitance of a cell |
| `R_on` | `4` | `mOhm` | Resistance of the device that conducts in a cell |
| `V_start` | `1` | `kV` | Voltage of each cell at the start |
| `pulses` | `electrical.converters.cell_pulses.carrier` | [`electrical.converters.cell_pulses`](electrical.converters.md#cell_pulses): `carrier`, `nearest` | How the number of inserted cells follows the signal |
| `balance` | `electrical.converters.cell_balance.sorted` | [`electrical.converters.cell_balance`](electrical.converters.md#cell_balance): `sorted`, `fixed` | Which cells are inserted |
| `f_sw` | `2` | `kHz` | Frequency of the carrier, and of sorting the cells |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `threshold` | `0.5` |  | Part of a cell above which one more is inserted, without a carrier |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current from p to n |
| `v` | `0` | `V` | Voltage of p above n |
| `v_sum` | `0` | `V` | Sum of the voltages of all cells |
| `loss` | `0` | `W` | Heat flow out of H |
| `v_cell` | `V_start * ones(1, N)` | `1 by 10 array kg*m^2*s^-3*A^-1` | Voltage of each cell |
| `on` | `zeros(1, N)` | `1 by 10 array` | 1 for each cell that is inserted |
| `count` | `0` |  | Number of inserted cells |
| `insertions` | `0` |  | How often a cell was inserted so far, all together |

Equations from `electrical.converters.cell_data`:

```scape
equations
    assert(N >= 1 && N == round(N), 'N must be a whole number of 1 or more');
    assert(C > {0, 'F'}, 'C must be greater than 0 F');
    assert(R_on >= {0, 'Ohm'}, 'R_on must be 0 Ohm or more');
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
end
```

Equations from `electrical.converters.cell_arm`:

```scape
intermediates(Access = protected)
    share = if d <= 0, 0 elseif d >= 1, 1 else d end;
end

branches
    i : p.i -> n.i;
    loss : * -> H.Q;
end

equations
    v == p.v - n.v;
    loss == N * R_on * i^2;
end
```

Equations:

```scape
intermediates(Access = private, Energy = stored)
    charge = C * sum(v_cell.^2) / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = N * R_on * i^2;
end

intermediates(Access = private)
    phase = f_sw * time + shift - n_carrier;
    % How many cells have a lower voltage than each cell
    others = repmat(transpose(v_cell), 1, N);
    own = repmat(v_cell, N, 1);
    lower = sum(before .* double(others <= own) + after .* double(others < own), 1);
end

if pulses == electrical.converters.cell_pulses.carrier
    intermediates(Access = private)
        carrier = if phase < 0.5, 2 * phase else 2 - 2 * phase end;
    end
else
    intermediates(Access = private)
        carrier = threshold;
    end
end

if balance == electrical.converters.cell_balance.sorted
    intermediates(Access = private)
        chosen = if i >= {0, 'A'}, double(lower < wanted - 0.5) else double(lower > N - wanted - 0.5) end;
    end
else
    intermediates(Access = private)
        chosen = double((1:N) < wanted + 0.5);
    end
end

events
    when edge(phase >= 1)
        n_carrier = n_carrier + 1;
    end
    when initialevent
        count = round(wanted);
        on = chosen;
    elsewhen edge(wanted > count + 0.5) || edge(wanted < count - 0.5) || edge(phase >= 1)
        count = round(wanted);
        on = chosen;
        insertions = insertions + sum(chosen .* (1 - on));
    end
end

equations
    assert(threshold > 0 && threshold < 1, 'threshold must be greater than 0 and less than 1');
    assert(min(v_cell) >= -0.01 * V_start, 'the voltage of the cells must not be negative');
    wanted == (if share <= 0, 0 elseif share >= 1, N else ceil(N * share - carrier) end);
    v_sum == sum(v_cell);
    C * der(v_cell) == on * i;
    v == sum(on .* v_cell) + N * R_on * i;
end
```

## `switching_dual_active_bridge`

Dual active bridge with pulses
Two full bridges at both sides of a transformer with leakage. Each gives a
square wave, and the share d of half a period by which the second one follows
the first sets the power: from p to o if d is positive, and back if it is
negative. Every edge is located exactly. It has the ports of
averaged\_dual\_active\_bridge. Put a capacitor between o and m.

**Assumptions:** the switches conduct in both directions and change at once and
without loss. The magnetising current of the transformer is left out.

**Equations:** L di/dt = s\_1 v\_1 - s\_2 v\_2/N - R i with s\_1 and s\_2 = 1 or -1,
i\_1 = s\_1 i and i\_2 = s\_2 i/N, where N = ratio and i is seen from p. In the
steady state without losses, the mean power is
v\_1 v\_2 d (1 - \|d\|)/(2 N f L), which is largest at d = 0.5
(R. W. De Doncker, D. M. Divan and M. H. Kheraluwala, A three-phase soft-switched
high-power-density DC/DC converter for high-power applications, IEEE
Transactions on Industry Applications 27, 63 (1991)). I\_1 and I\_2 are the
currents that the switches of each bridge turn off, and the larger one is the
peak: (v\_1 - (1 - 2 \|d\|) v\_2/N)/(4 f L) and (v\_2/N - (1 - 2 \|d\|) v\_1)/(4 f L).
The edges of a bridge can be soft only while its current is positive. So both
are soft at any d if v\_2 = N v\_1.
Energy: stores L i^2/2. The rest is the heat of R, which leaves through H.
Limits: capacitances and dead time are left out, so soft edges need a little
more current than 0. If d changes at once, a direct current stays in the coil and
fades with L/R. With settled = false the same happens at the start, and with
settled = true as far as the resistance changes the current. It does not
change the mean power. d is limited to the range from -1 to 1. The output has
no connection to the input, so it needs one to ground of its own.
The default values are typical of a charger of 10 kW between two lines of 400 V.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `o` | `foundation.electrical.electrical` | out |
| `m` | `foundation.electrical.electrical` | gnd |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `d` |  | Share of half a period by which the bridge at o follows, d |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f` | `50` | `kHz` | Frequency of both bridges |
| `ratio` | `1` |  | Turns of the winding at o relative to that at p |
| `L` | `30` | `uH` | Leakage inductance and that of a coil in series, seen from p |
| `R` | `50` | `mOhm` | Resistance of four switches and both windings, seen from p |
| `settled` | `true` | `true or false` | Does the current begin as in the steady state without resistance? Otherwise it begins with its start value |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_1` | `0` | `A` | Current from p to n |
| `i_2` | `0` | `A` | Current out of o and back into m |
| `loss` | `0` | `W` | Heat flow out of H |
| `i` | `0` | `A` | Current of the transformer, seen from p |
| `I_1` | `0` | `A` | Current that the bridge at p turned off last; its edge can be soft if it is positive |
| `I_2` | `0` | `A` | The same for the bridge at o, seen from p |

Equations from `electrical.converters.isolated_ports`:

```scape
intermediates
    v_1 = p.v - n.v;  % Direct voltage at p and n
    v_2 = o.v - m.v;  % Direct voltage at o and m
end

branches
    i_1 : p.i -> n.i;
    i_2 : m.i -> o.i;
    loss : * -> H.Q;
end
```

Equations from `electrical.converters.dual_active_bridge_ports`:

```scape
intermediates(Access = protected)
    shift = nozc(min(max(d, -1), 1));
    v_s = v_2 / ratio;  % Voltage of the second bridge, seen from p
    % Currents that turn off the switches, if there is no resistance.
    edge_1 = (v_1 - (1 - 2 * abs(shift)) * v_s) / (4 * f * L);
    edge_2 = (v_s - (1 - 2 * abs(shift)) * v_1) / (4 * f * L);
end

equations
    assert(f > {0, 'Hz'} && ratio > 0 && L > {0, 'H'}, 'f, ratio and L must be greater than 0');
    assert(R >= {0, 'Ohm'}, 'R must be 0 Ohm or more');
end
```

Equations:

```scape
intermediates(Access = private)
    phase = f * time - n_period;
    late = phase - shift / 2;
    first = phase < 0.5 || phase >= 1;
    second = (late >= 0 && late < 0.5) || late >= 1;
    s_1 = if first, 1 else -1 end;
    s_2 = if second, 1 else -1 end;
end

intermediates(Access = private, Energy = stored)
    field = L * i^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = R * i^2;
end

if settled
    equations(Initial = true)
        i == -edge_1;
    end
end

events
    when edge(phase >= 1)
        n_period = n_period + 1;
    end
    when edge(first)
        I_1 = -i;
    elsewhen edge(~first)
        I_1 = i;
    end
    when edge(second)
        I_2 = i;
    elsewhen edge(~second)
        I_2 = -i;
    end
end

equations
    L * der(i) == s_1 * v_1 - s_2 * v_s - R * i;
    i_1 == s_1 * i;
    i_2 == s_2 * i / ratio;
    loss == warmth;
end
```

## `switching_half_bridge`

Half bridge with pulses
Two switches with diodes. a is connected to p while d is above a triangular
carrier between 0 and 1, and to n otherwise. Every edge is located exactly. It
has the ports of averaged\_half\_bridge and detailed\_half\_bridge.

**Assumptions:** the edges take no time and there is no dead time. All devices
have the temperature of H. The energies of switching of one period of the
carrier are taken from the direct voltage evenly over the next one, and grow in
proportion to the voltage. A share of 0 or 1 does not switch at all.

**Equations:** v\_a - v\_n = s v\_dc - drop, where s is 1 or 0. For a current i out
of a, drop is V\_switch(i, T) if s = 1 and V\_diode(i, T) if s = 0; for a current
into a, the diodes and the switches change places. Of the two edges of a period
one costs E\_on + E\_rec and the other E\_off, for the current at that moment. The
heat out of H is all that is lost between the electrical ports.
Limits: the voltage of p above n must not be negative.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `a` | `foundation.electrical.electrical` | a |

| Input | Unit | Meaning |
| --- | --- | --- |
| `d` |  | d |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_sw` | `10` | `kHz` | Frequency of the carrier |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_switch` | `[0, 0; 0.85, 0.75; 1.15, 1.15; 1.35, 1.45; 1.7, 2; 2.3, 3]` | `6 by 2 array V` | Voltage of a conducting switch; a row for each current, a column for each temperature |
| `V_diode` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Voltage of a conducting diode |
| `E_on` | `[0, 0; 1e-3, 1.5e-3; 3e-3, 4.5e-3; 6e-3, 9e-3; 13e-3, 19e-3; 32e-3, 45e-3]` | `6 by 2 array J` | Energy lost in turning on a switch, at V\_data |
| `E_off` | `[0, 0; 1e-3, 1.5e-3; 4e-3, 6e-3; 8e-3, 12e-3; 16e-3, 23e-3; 31e-3, 44e-3]` | `6 by 2 array J` | Energy lost in turning off a switch, at V\_data |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy of a diode, at V\_data |
| `V_data` | `600` | `V` | Voltage at which the energies were measured |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current out of a |
| `i_p` | `0` | `A` | Current into p |
| `i_n` | `0` | `A` | Current into n |
| `loss` | `0` | `W` | Heat flow out of H |

Equations from `electrical.converters.loss_data`:

```scape
equations
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(I_data(1) == {0, 'A'} && V_switch(1, 1) == {0, 'V'} && V_diode(1, 1) == {0, 'V'}, 'the first point of the tables must be 0 A with 0 V');
end
```

Equations from `electrical.converters.half_bridge_tables`:

```scape
intermediates
    v_dc = p.v - n.v;  % Direct voltage
end

intermediates(Access = protected)
    V_p = tablelookup(I_both, T_data, V_high, i, H.T);
    V_n = tablelookup(I_both, T_data, V_low, i, H.T);
    % Charges, because the energies grow in proportion to the voltage.
    Q_rise = tablelookup(I_both, T_data, E_rise, i, H.T) / V_data;
    Q_fall = tablelookup(I_both, T_data, E_fall, i, H.T) / V_data;
end

branches
    i : * -> a.i;
    i_p : p.i -> *;
    i_n : n.i -> *;
    loss : * -> H.Q;
end

equations
    assert(v_dc > -0.01 * V_data, 'the voltage of p above n must not be negative');
    drop == s * V_p + (1 - s) * V_n;
    a.v - n.v == s * v_dc - drop;
    i_p == s * i + i_sw;
    i_n == i - i_p;
    loss == drop * i + i_sw * v_dc;
end
```

Equations:

```scape
intermediates(Access = private)
    phase = f_sw * time + shift - n_carrier;
    carrier = if phase < 0.5, 2 * phase else 2 - 2 * phase end;
    % A share of 0 or 1 only touches the carrier, which is no edge.
    high = d >= 1 || (d > 0 && d > carrier);
end

events
    when edge(phase >= 1)
        n_carrier = n_carrier + 1;
        Q_before = Q_all - Q_known;
        Q_known = Q_all;
    end
    % An edge at the very moment at which a period ends counts for the next one.
    when edge(high)
        Q_all = Q_all + Q_rise;
    elsewhen edge(~high)
        Q_all = Q_all + Q_fall;
    end
end

equations
    s == (if high, 1 else 0 end);
    i_sw == Q_before * f_sw;
end
```

## `switching_three_level_leg`

Leg with three levels and pulses
One phase of a neutral-point-clamped converter with four switches and six
diodes. The phase is connected to p while u is above a triangular carrier
between 0 and 1, to n while u is below the same carrier less 1, and to o
otherwise. Every edge is located exactly. It has the ports of
averaged\_three\_level\_leg and detailed\_three\_level\_leg.

**Assumptions:** the edges take no time and there is no dead time. All devices
have the temperature of H. The energies of switching of one period of the
carrier are taken from the direct voltage evenly over the next one, and grow in
proportion to the voltage. A signal of 0, -1 or 1 does not switch at all.

**Equations:** v\_a = v\_p - drop, v\_o - drop or v\_n - drop. For a current i out of
a, two switches conduct at p, two diodes at n, and one of each at o; for a
current into a, the switches are at n. An edge costs E\_on + E\_rec if it raises
the voltage and the current flows out of a, or lowers it and the current flows
in; otherwise it costs E\_off. The heat out of H is all that is lost between the
electrical ports.
Limits: the voltages of both halves must not be negative.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `o` | `foundation.electrical.electrical` | 0 |
| `a` | `foundation.electrical.electrical` | a |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_sw` | `10` | `kHz` | Frequency of the carrier |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_switch` | `[0, 0; 0.85, 0.75; 1.15, 1.15; 1.35, 1.45; 1.7, 2; 2.3, 3]` | `6 by 2 array V` | Voltage of a conducting switch; a row for each current, a column for each temperature |
| `V_diode` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Voltage of a conducting diode |
| `E_on` | `[0, 0; 1e-3, 1.5e-3; 3e-3, 4.5e-3; 6e-3, 9e-3; 13e-3, 19e-3; 32e-3, 45e-3]` | `6 by 2 array J` | Energy lost in turning on a switch, at V\_data |
| `E_off` | `[0, 0; 1e-3, 1.5e-3; 4e-3, 6e-3; 8e-3, 12e-3; 16e-3, 23e-3; 31e-3, 44e-3]` | `6 by 2 array J` | Energy lost in turning off a switch, at V\_data |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy of a diode, at V\_data |
| `V_data` | `600` | `V` | Voltage at which the energies were measured |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current out of a |
| `i_p` | `0` | `A` | Current into p |
| `i_o` | `0` | `A` | Current into o |
| `i_n` | `0` | `A` | Current into n |
| `loss` | `0` | `W` | Heat flow out of H |

Equations from `electrical.converters.loss_data`:

```scape
equations
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(I_data(1) == {0, 'A'} && V_switch(1, 1) == {0, 'V'} && V_diode(1, 1) == {0, 'V'}, 'the first point of the tables must be 0 A with 0 V');
end
```

Equations from `electrical.converters.three_level_tables`:

```scape
intermediates
    v_upper = p.v - o.v;  % Voltage of p above o
    v_lower = o.v - n.v;  % Voltage of o above n
end

intermediates(Access = protected)
    V_p = tablelookup(I_both, T_data, V_high, i, H.T);
    V_n = tablelookup(I_both, T_data, V_low, i, H.T);
    % Charges, because the energies grow in proportion to the voltage.
    Q_rise = tablelookup(I_both, T_data, E_rise, i, H.T) / V_data;
    Q_fall = tablelookup(I_both, T_data, E_fall, i, H.T) / V_data;
end

branches
    i : * -> a.i;
    i_p : p.i -> *;
    i_o : o.i -> *;
    i_n : n.i -> *;
    loss : * -> H.Q;
end

equations
    assert(v_upper > -0.01 * V_data, 'the voltage of p above o must not be negative');
    assert(v_lower > -0.01 * V_data, 'the voltage of o above n must not be negative');
    % Two devices conduct in series: two switches, two diodes, or one of each.
    drop == V_p + V_n + (s_p - s_n) * (V_p - V_n);
    a.v - o.v == s_p * v_upper - s_n * v_lower - drop;
    i_p == s_p * i + i_u;
    i_n == s_n * i - i_l;
    i_p + i_o + i_n == i;
    loss == drop * i + i_u * v_upper + i_l * v_lower;
end
```

Equations:

```scape
intermediates(Access = private)
    phase = f_sw * time + shift - n_carrier;
    carrier = if phase < 0.5, 2 * phase else 2 - 2 * phase end;
    % A signal of 0, 1 or -1 only touches the carriers, which is no edge.
    high = u >= 1 || (u > 0 && u > carrier);
    low = u <= -1 || (u < 0 && u < carrier - 1);
end

events
    when edge(phase >= 1)
        n_carrier = n_carrier + 1;
        Q_before = [Q_upper, Q_lower] - Q_known;
        Q_known = [Q_upper, Q_lower];
    end
    % Edges at one moment all count, also those at the end of a period.
    when edge(high)
        Q_upper = Q_upper + Q_rise;
    elsewhen edge(~high)
        Q_upper = Q_upper + Q_fall;
    end
    when edge(~low)
        Q_lower = Q_lower + Q_rise;
    elsewhen edge(low)
        Q_lower = Q_lower + Q_fall;
    end
end

equations
    s_p == (if high, 1 else 0 end);
    s_n == (if low, 1 else 0 end);
    i_u == Q_before(1) * f_sw;
    i_l == Q_before(2) * f_sw;
end
```

## `three_level`

Three-phase bridge with three levels
Three legs of a neutral-point-clamped converter, which connect each phase to p,
n, or the middle o of the direct voltage. The signal u has a value from -1 to
1 for each phase and sets the average voltage of the phase above the middle as
a share of half the direct voltage.

**Assumptions:** those of the leg that model chooses: averages without pulses,
pulses with losses from tables, or single devices with dead time. All have the
same ports. The three phases share the carriers.

**Equations:** those of three legs. Without losses, the average of the voltage of
phase k above o is u\_k (v\_p - v\_o) for a positive u\_k and u\_k (v\_o - v\_n) for
a negative one.
Limits: the voltages of p above o and of o above n must not be negative. They
have to be kept equal from outside, by two sources or by control of two
capacitors.

![Parts and connections of `three_level`](diagrams/electrical.converters.three_level.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `o` | `foundation.electrical.electrical` | 0 |
| `a` | `foundation.electrical.three_phase` | ~ |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` | `1 by 3 array` | u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_sw` | `10` | `kHz` | Frequency of the carrier |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_switch` | `[0, 0; 0.85, 0.75; 1.15, 1.15; 1.35, 1.45; 1.7, 2; 2.3, 3]` | `6 by 2 array V` | Voltage of a conducting switch; a row for each current, a column for each temperature |
| `V_diode` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Voltage of a conducting diode |
| `E_on` | `[0, 0; 1e-3, 1.5e-3; 3e-3, 4.5e-3; 6e-3, 9e-3; 13e-3, 19e-3; 32e-3, 45e-3]` | `6 by 2 array J` | Energy lost in turning on a switch, at V\_data |
| `E_off` | `[0, 0; 1e-3, 1.5e-3; 4e-3, 6e-3; 8e-3, 12e-3; 16e-3, 23e-3; 31e-3, 44e-3]` | `6 by 2 array J` | Energy lost in turning off a switch, at V\_data |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy of a diode, at V\_data |
| `V_data` | `600` | `V` | Voltage at which the energies were measured |
| `model` | `electrical.converters.fidelity.switching` | [`electrical.converters.fidelity`](electrical.converters.md#fidelity): `averaged`, `switching`, `detailed` | Averages, pulses, or single devices with dead time |
| `t_dead` | `1` | `us` | Dead time, only with single devices |
| `t_tail` | `0.5` | `us` | Time after turning off in which the switching losses occur, only with single devices |
| `t_rec` | `0.5` | `us` | Duration of the recovery of a diode, only with single devices |

| Part | Component | Meaning |
| --- | --- | --- |
| `signals` | `electrical.converters.phase_signals` | at(1, 2) |
| `joined` | `foundation.electrical.elements.phase_splitter` | at(3, 2) |
| `leg_a` | [`electrical.converters.switching_three_level_leg`](electrical.converters.md#switching_three_level_leg) | at(2, 1) |
| `leg_b` | [`electrical.converters.switching_three_level_leg`](electrical.converters.md#switching_three_level_leg) | at(2, 2) |
| `leg_c` | [`electrical.converters.switching_three_level_leg`](electrical.converters.md#switching_three_level_leg) | at(2, 3) |
| `leg_a` | [`electrical.converters.switching_three_level_leg`](electrical.converters.md#switching_three_level_leg) | at(2, 1) |
| `leg_b` | [`electrical.converters.switching_three_level_leg`](electrical.converters.md#switching_three_level_leg) | at(2, 2) |
| `leg_c` | [`electrical.converters.switching_three_level_leg`](electrical.converters.md#switching_three_level_leg) | at(2, 3) |
| `leg_a` | [`electrical.converters.switching_three_level_leg`](electrical.converters.md#switching_three_level_leg) | at(2, 1) |
| `leg_b` | [`electrical.converters.switching_three_level_leg`](electrical.converters.md#switching_three_level_leg) | at(2, 2) |
| `leg_c` | [`electrical.converters.switching_three_level_leg`](electrical.converters.md#switching_three_level_leg) | at(2, 3) |

Equations from `electrical.converters.loss_data`:

```scape
equations
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(I_data(1) == {0, 'A'} && V_switch(1, 1) == {0, 'V'} && V_diode(1, 1) == {0, 'V'}, 'the first point of the tables must be 0 A with 0 V');
end
```

Equations:

```scape
connections
    connect(u, signals.u);
    connect(signals.a, leg_a.u);
    connect(signals.b, leg_b.u);
    connect(signals.c, leg_c.u);
    connect(p, leg_a.p, leg_b.p, leg_c.p);
    connect(n, leg_a.n, leg_b.n, leg_c.n);
    connect(o, leg_a.o, leg_b.o, leg_c.o);
    connect(H, leg_a.H, leg_b.H, leg_c.H);
    connect(leg_a.a, joined.a);
    connect(leg_b.a, joined.b);
    connect(leg_c.a, joined.c);
    connect(joined.p, a);
end
```

## `thyristor_bridge`

Thyristor bridge with six pulses
Turns the voltages of three phases into a direct voltage that the angle alpha
sets, by firing six thyristors one after another. Below 90 degrees it is a
rectifier. Above, with a source that drives the current, it is an inverter that
feeds the mains. With alpha = 0 or less it works as a bridge of diodes.

The bridge follows the mains by itself. alpha counts from the moment at which a
diode would take over the current, 30 degrees after the voltage of a phase
passes zero. What counts is the voltage of the mains behind L\_mains and R\_mains,
which the bridge calculates from its own voltages and currents. It takes the
mean over the last period, so neither the notches of commutation nor harmonics
or unequal phases move the angle. With L\_mains = 0 it counts from the
fundamental of its own voltages, which lags behind the mains under load.

**Assumptions:** the coils that limit the commutation are outside, such as those of
the mains or of a transformer. Each thyristor has its signal for a third of a
period, so that a current with gaps can start again.

**Equations:** those of six thyristors, v = V\_T0 + r\_T i while one conducts. For a
steady current I and the effective voltage V between two phases, without
losses, v = 3 sqrt(2)/pi V cos(alpha) - 3 w L\_mains I/pi on average, and the
overlap mu follows from cos(alpha) - cos(alpha + mu) = 2 w L\_mains I/(sqrt(2) V).
Both hold as long as mu is below 60 degrees. With more current the voltage falls
faster.
Energy: stores none; what the thyristors lose is heat that leaves through H.
Limits: the phases must follow each other in the order 1, 2, 3. If
alpha + mu leaves less than w t\_q up to 180 degrees, the commutation of an
inverter fails, as in reality: a thyristor goes on conducting, and the direct
voltage changes its sign. After a sudden change of the mains the angle is right
again after at most 4/3 of a period. More than 180 degrees count as 180. All
thyristors block at the start, so coils in the mains should start without
current. A load of more than some kOhm takes hardly more current than the
blocking thyristors let through, which then raises the direct voltage.
The default values are typical of a module for 300 A at mains of 400 V.

![Parts and connections of `thyristor_bridge`](diagrams/electrical.converters.thyristor_bridge.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.three_phase` | ~ |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `alpha` | `deg` | alpha |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `frequency` | `50` | `Hz` | Nominal frequency of the mains |
| `L_mains` | `0` | `H` | Inductance between the mains and the bridge in each phase, for the angle only |
| `R_mains` | `0` | `Ohm` | Resistance between them, for the angle only |
| `V_T0` | `0.85` | `V` | Voltage at which a thyristor begins to conduct |
| `r_T` | `1` | `mOhm` | Resistance of a conducting thyristor |
| `t_q` | `150` | `us` | Time without forward voltage that a thyristor needs after its current has ended |
| `G_off` | `3e-5` | `1/Ohm` | Conductance of a blocking thyristor |

| Part | Component | Meaning |
| --- | --- | --- |
| `mains` | `electrical.converters.mains_follower` | at(1, 1) |
| `upper_1` | `electrical.converters.thyristor_valve` | at(2, 1) |
| `upper_2` | `electrical.converters.thyristor_valve` | at(3, 1) |
| `upper_3` | `electrical.converters.thyristor_valve` | at(4, 1) |
| `lower_1` | `electrical.converters.thyristor_valve` | at(2, 2) |
| `lower_2` | `electrical.converters.thyristor_valve` | at(3, 2) |
| `lower_3` | `electrical.converters.thyristor_valve` | at(4, 2) |

Equations:

```scape
connections
    connect(a, mains.p);
    connect(alpha, mains.alpha);
    connect(mains.a, upper_1.p, lower_1.n);
    connect(mains.b, upper_2.p, lower_2.n);
    connect(mains.c, upper_3.p, lower_3.n);
    connect(p, upper_1.n, upper_2.n, upper_3.n);
    connect(n, lower_1.p, lower_2.p, lower_3.p);
    connect(H, upper_1.H, upper_2.H, upper_3.H, lower_1.H, lower_2.H, lower_3.H);
end

connections
    connect(mains.g_1, upper_1.g);
    connect(mains.g_2, lower_3.g);
    connect(mains.g_3, upper_2.g);
    connect(mains.g_4, lower_1.g);
    connect(mains.g_5, upper_3.g);
    connect(mains.g_6, lower_2.g);
end
```

## `twelve_pulse_bridge`

Thyristor bridge with twelve pulses
Two bridges with six pulses in series, each with a transformer of its own. The
windings of both transformers are in delta on the side of the mains. On the
other side one is in star and one in delta, so that the voltages of the bridges
are 30 degrees apart. The direct voltages add up, and the harmonics 5, 7, 17, 19
and so on of the currents from the mains cancel. 11, 13, 23, 25 and so on stay.

**Assumptions:** those of thyristor\_bridge and of electrical.networks.transformer.
Both bridges get the same angle alpha and follow the mains each by itself. They
know the leakage of their transformer, so alpha counts from the moment at which
a diode would take over without any current. L\_mains tells them what lies between
the mains and a; as both bridges flow through it, it counts twice for each.

**Equations:** those of two bridges, each with the effective voltage V = V\_2/tap
between two phases and the inductance L = x\_k V\_2^2/(2 pi frequency S\_n). For a
steady current I, without other losses and with L\_mains = 0,
v = 2 (3 sqrt(2)/pi V cos(alpha) - 3 w L I/pi) on average.
Energy: stores the fields of the transformers. Their losses are heat that stays
in them, and those of the thyristors leave through H.
Limits: those of both parts. With i\_0 above 0, the currents that magnetise the
transformers need many periods after the start to become steady. The neutral
point of the star is not connected, so the side of the direct voltage has no
connection to the ground of the mains. Connect one point of it to ground.
The default values are typical of a drive for 300 A at mains of 10 kV.

![Parts and connections of `twelve_pulse_bridge`](diagrams/electrical.converters.twelve_pulse_bridge.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.three_phase` | ~ |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `alpha` | `deg` | alpha |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `S_n` | `200` | `kVA` | Nominal apparent power of each transformer |
| `V_1` | `10` | `kV` | Nominal voltage of the mains between phases, effective value |
| `V_2` | `400` | `V` | Nominal voltage of each bridge between phases, effective value |
| `frequency` | `50` | `Hz` | Nominal frequency of the mains |
| `r_k` | `0.01` |  | Resistance of each transformer in the test with short circuit, as a share of V^2/S\_n |
| `x_k` | `0.06` |  | Reactance in this test, as a share |
| `p_0` | `0.0015` |  | Losses of each transformer without load, as a share of S\_n |
| `i_0` | `0.005` |  | Current without load, as a share of the nominal one |
| `tap` | `1` |  | Turns of the first windings, as a share of the nominal ones |
| `L_mains` | `0` | `H` | Inductance between the mains and a in each phase, for the angle only |
| `R_mains` | `0` | `Ohm` | Resistance between them, for the angle only |
| `V_T0` | `0.85` | `V` | Voltage at which a thyristor begins to conduct |
| `r_T` | `1` | `mOhm` | Resistance of a conducting thyristor |
| `t_q` | `150` | `us` | Time without forward voltage that a thyristor needs after its current has ended |
| `G_off` | `3e-5` | `1/Ohm` | Conductance of a blocking thyristor |

| Part | Component | Meaning |
| --- | --- | --- |
| `to_star` | [`electrical.networks.transformer`](electrical.networks.md#transformer) | at(1, 1) |
| `to_delta` | [`electrical.networks.transformer`](electrical.networks.md#transformer) | at(1, 2) |
| `upper` | [`electrical.converters.thyristor_bridge`](electrical.converters.md#thyristor_bridge) | at(2, 1) |
| `lower` | [`electrical.converters.thyristor_bridge`](electrical.converters.md#thyristor_bridge) | at(2, 2) |

Equations:

```scape
connections
    connect(alpha, upper.alpha, lower.alpha);
    connect(a, to_star.p, to_delta.p);
    connect(to_star.s, upper.a);
    connect(to_delta.s, lower.a);
    connect(p, upper.p);
    connect(upper.n, lower.p);
    connect(lower.n, n);
    connect(H, upper.H, lower.H);
end

equations
    assert(L_mains >= {0, 'H'} && R_mains >= {0, 'Ohm'}, 'L_mains and R_mains must be 0 or more');
end
```

## `two_level`

Three-phase bridge with two levels
Three half bridges between a direct voltage and three phases, as an inverter or
as an active rectifier. The signal u has a value from -1 to 1 for each phase
and sets the average voltage of the phase above the middle of the direct
voltage as a share of half the direct voltage.

**Assumptions:** those of the half bridge that model chooses: averages without
pulses, pulses with losses from tables, or single devices with dead time. All
have the same ports. The three phases share one carrier.

**Equations:** those of three half bridges with d = (1 + u)/2. Without losses, the
average of the voltage of phase k above n is (1 + u\_k) v\_dc/2. Sine waves with
the amplitude M in u give phases with the peak M v\_dc/2.
Limits: the voltage of p above n must not be negative. Beyond -1 and 1 the
phases stay at n or p, which distorts sine waves.

![Parts and connections of `two_level`](diagrams/electrical.converters.two_level.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `a` | `foundation.electrical.three_phase` | ~ |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` | `1 by 3 array` | u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_sw` | `10` | `kHz` | Frequency of the carrier |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_switch` | `[0, 0; 0.85, 0.75; 1.15, 1.15; 1.35, 1.45; 1.7, 2; 2.3, 3]` | `6 by 2 array V` | Voltage of a conducting switch; a row for each current, a column for each temperature |
| `V_diode` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Voltage of a conducting diode |
| `E_on` | `[0, 0; 1e-3, 1.5e-3; 3e-3, 4.5e-3; 6e-3, 9e-3; 13e-3, 19e-3; 32e-3, 45e-3]` | `6 by 2 array J` | Energy lost in turning on a switch, at V\_data |
| `E_off` | `[0, 0; 1e-3, 1.5e-3; 4e-3, 6e-3; 8e-3, 12e-3; 16e-3, 23e-3; 31e-3, 44e-3]` | `6 by 2 array J` | Energy lost in turning off a switch, at V\_data |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy of a diode, at V\_data |
| `V_data` | `600` | `V` | Voltage at which the energies were measured |
| `model` | `electrical.converters.fidelity.switching` | [`electrical.converters.fidelity`](electrical.converters.md#fidelity): `averaged`, `switching`, `detailed` | Averages, pulses, or single devices with dead time |
| `t_dead` | `1` | `us` | Dead time, only with single devices |
| `t_tail` | `0.5` | `us` | Time after turning off in which the switching losses occur, only with single devices |
| `t_rec` | `0.5` | `us` | Duration of the recovery of a diode, only with single devices |

| Part | Component | Meaning |
| --- | --- | --- |
| `signals` | `electrical.converters.phase_signals` | at(1, 2) |
| `joined` | `foundation.electrical.elements.phase_splitter` | at(3, 2) |
| `leg_a` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 1) |
| `leg_b` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 2) |
| `leg_c` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 3) |
| `leg_a` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 1) |
| `leg_b` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 2) |
| `leg_c` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 3) |
| `leg_a` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 1) |
| `leg_b` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 2) |
| `leg_c` | [`electrical.converters.switching_half_bridge`](electrical.converters.md#switching_half_bridge) | at(2, 3) |

Equations from `electrical.converters.loss_data`:

```scape
equations
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(I_data(1) == {0, 'A'} && V_switch(1, 1) == {0, 'V'} && V_diode(1, 1) == {0, 'V'}, 'the first point of the tables must be 0 A with 0 V');
end
```

Equations:

```scape
connections
    connect(u, signals.u);
    connect(signals.a, leg_a.d);
    connect(signals.b, leg_b.d);
    connect(signals.c, leg_c.d);
    connect(p, leg_a.p, leg_b.p, leg_c.p);
    connect(n, leg_a.n, leg_b.n, leg_c.n);
    connect(H, leg_a.H, leg_b.H, leg_c.H);
    connect(leg_a.a, joined.a);
    connect(leg_b.a, joined.b);
    connect(leg_c.a, joined.c);
    connect(joined.p, a);
end
```
