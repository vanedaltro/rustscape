<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electrical.converters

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
