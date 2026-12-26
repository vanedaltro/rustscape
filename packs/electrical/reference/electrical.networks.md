<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electrical.networks

## `ahead`

Angle by which one three-phase voltage is ahead of another
x and y have the voltages of three phases at one moment. For balanced sine waves
of one frequency the result is constant and lies between half a turn behind and
half a turn ahead.

```scape
a = ahead(x, y)
```

## `breaker`

Three-phase breaker
Closed while the signal closed is above 0.5. After the signal falls, each phase
goes on conducting until its current passes zero, as an arc does. With
at\_zero = false all phases open at once.

**Assumptions:** a closed breaker keeps a small resistance and an open one a small
conductance, so that no part of the network loses its connection. Phases that
are switched off in phases stay open. Opening at once in series with an
inductance gives very high voltages. A simulation with phasors has no moments
at which currents pass zero and needs at\_zero = false.

**Equations:** V = R\_closed I in a closed phase and I = G\_open V in an open one,
where V is the voltage of p above n.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.three_phase` | ~ |
| `n` | `foundation.electrical.three_phase` | ~ |

| Input | Unit | Meaning |
| --- | --- | --- |
| `closed` |  | closed |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_closed` | `1` | `mOhm` | Resistance of a closed phase |
| `G_open` | `1e-6` | `1/Ohm` | Conductance of an open phase |
| `phases` | `[1, 1, 1]` | `1 by 3 array` | 1 for each phase that the breaker closes, 0 for the others |
| `at_zero` | `true` | `true or false` | Wait for the current to pass zero? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `V` | `[0, 0, 0]` | `1 by 3 array V` | Voltages of p above n |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents from p to n |
| `on_1` | `0` |  | 1 while phase 1 conducts |
| `on_2` | `0` |  | 1 while phase 2 conducts |
| `on_3` | `0` |  | 1 while phase 3 conducts |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `welded` |  |  | The contacts are closed from then on, also if they were open, and do not open any more |

Equations:

```scape
branches
    I : p.I -> n.I;
end

equations
    assert(all(phases == 0 | phases == 1), 'phases must have 1 or 0 for each phase');
    assert(R_closed > {0, 'Ohm'}, 'R_closed must be greater than 0 Ohm');
    assert(G_open > {0, '1/Ohm'} && G_open * R_closed < 1, 'G_open must be greater than 0 1/Ohm and less than 1/R_closed');
    V == p.V - n.V;
end

if at_zero
    variables(Event = true)
        on_1 = 0;  % 1 while phase 1 conducts
        on_2 = 0;  % 1 while phase 2 conducts
        on_3 = 0;  % 1 while phase 3 conducts
    end
    variables(Event = true, Access = private)
        ending = 0;       % Was the signal to open given?
        way = [0, 0, 0];  % Direction of the currents at that moment
    end
    equations(Initial = true)
        on_1 == (if closed > 0.5, phases(1) else 0 end);
        on_2 == (if closed > 0.5, phases(2) else 0 end);
        on_3 == (if closed > 0.5, phases(3) else 0 end);
    end
    events
        when edge(closed > 0.5)
            ending = 0;
        elsewhen edge(closed <= 0.5)
            ending = 1;
            way = sign(I);
        end
    end
    events
        when edge(closed > 0.5)
            on_1 = phases(1);
        elsewhen edge(ending > 0.5 && way(1) * I(1) <= {0, 'A'})
            on_1 = 0;
        end
        when edge(closed > 0.5)
            on_2 = phases(2);
        elsewhen edge(ending > 0.5 && way(2) * I(2) <= {0, 'A'})
            on_2 = 0;
        end
        when edge(closed > 0.5)
            on_3 = phases(3);
        elsewhen edge(ending > 0.5 && way(3) * I(3) <= {0, 'A'})
            on_3 = 0;
        end
    end
    equations
        contacts : let
            on = [on_1, on_2, on_3];
        in
            on .* (V - R_closed * I) + (1 - on) .* (I - G_open * V) * {1, 'Ohm'} == {[0, 0, 0], 'V'};
        end
    end
else
    equations
        contacts : if closed > 0.5
            phases .* (V - R_closed * I) + (1 - phases) .* (I - G_open * V) * {1, 'Ohm'} == {[0, 0, 0], 'V'};
        else
            I == G_open * V;
        end
    end
end

faults
    fault welded
        % The contacts are closed from then on, also if they were open, and do not open any more
        equations
            contacts : phases .* (V - R_closed * I) + (1 - phases) .* (I - G_open * V) * {1, 'Ohm'} == {[0, 0, 0], 'V'};
        end
    end
end
```

## `droop_source`

Voltage source that shares power by droop
Holds the voltage between phases and lets the frequency fall while it gives
more power than P, as controlled generators and inverters that form a grid do.
Together with a grid of fixed frequency it settles where it supplies exactly P.

**Assumptions:** symmetric, without inner impedance. The power is measured through
a filter.

**Equations:** V\_k - v\_n = sqrt(2/3) V\_n sin(2 pi frequency t + shift + delta
- (k - 1) 2 pi/3), T dP\_m/dt = P\_out - P\_m and
d(delta)/dt = 2 pi frequency droop (P - P\_m)/S\_n, where P\_out is the power that
leaves at p.
Energy: supplies what the network takes.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.three_phase` | ~ |
| `n` | `foundation.electrical.electrical` | n |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `P` | `50` | `kW` | Power at nominal frequency |
| `S_n` | `100` | `kVA` | Nominal apparent power |
| `V_n` | `400` | `V` | Voltage between phases, effective value |
| `frequency` | `50` | `Hz` | Nominal frequency |
| `shift` | `0` | `deg` | Phase of the first voltage at the start of the run |
| `droop` | `0.02` |  | Loss of frequency from no load to S\_n, as a share |
| `T` | `20` | `ms` | Time constant of the filter for the power |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `delta` | `0` | `rad` | Angle gained on the nominal frequency |
| `P_m` | `P` | `kW` | Power after the filter |
| `P_out` | `0` | `W` | Power that leaves at p |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents into the phases |
| `i_n` | `0` | `A` | Current into n |

Equations:

```scape
intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};  % The states belong to its control
end

intermediates(Access = private, Energy = lost)
    supply = -P_out;
end

branches
    I : p.I -> *;
    i_n : n.i -> *;
end

equations
    assert(S_n > {0, 'VA'} && V_n > {0, 'V'} && frequency > {0, 'Hz'}, 'S_n, V_n and frequency must be greater than 0');
    assert(droop > 0, 'droop must be greater than 0');
    assert(T > {0, 's'}, 'T must be greater than 0 s');
    p.V - n.v == sqrt(2 / 3) * V_n * sin(2 * pi * frequency * time + shift + delta - [0, 2 * pi / 3, 4 * pi / 3]);
    i_n == -sum(I);
    P_out == -sum((p.V - n.v) .* I);
    T * der(P_m) == P_out - P_m;
    der(delta) == 2 * pi * frequency * droop * (P - P_m) / S_n;
end
```

## `effective`

Effective voltage between phases
x has the voltages of three phases at one moment. For balanced sine waves the
result is constant: the root of the sum of the squares of the voltages less
their average. A millionth of the unit is added in the same way, so that the
result can begin at zero.

```scape
v = effective(x)
```

## `fault`

Short circuit to ground
Connects one, two or three phases to ground for some time, through a small
resistance. The short circuit ends in each phase when its current passes zero.

**Assumptions:** those of electrical.networks.breaker.

**Equations:** V = R\_fault I in the phases with a short circuit from t\_start on
until the first zero of the current after t\_start + duration, and
I = G\_open V otherwise.

![Parts and connections of `fault`](diagrams/electrical.networks.fault.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.three_phase` | ~ |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `t_start` | `0.1` | `s` | Beginning of the short circuit |
| `duration` | `0.1` | `s` | Time until it is switched off |
| `R_fault` | `10` | `mOhm` | Resistance of each phase to ground |
| `G_open` | `1e-6` | `1/Ohm` | Conductance without short circuit |
| `phases` | `[1, 1, 1]` | `1 by 3 array` | 1 for each phase with a short circuit, 0 for the others |
| `at_zero` | `true` | `true or false` | Wait for the current to pass zero? |

| Part | Component | Meaning |
| --- | --- | --- |
| `timer` | `foundation.signal.sources.pulse_train` | at(1, 1) |
| `path` | [`electrical.networks.breaker`](electrical.networks.md#breaker) | at(2, 1) |

Equations:

```scape
equations
    assert(t_start >= {0, 's'}, 't_start must be 0 s or more');
    assert(duration > {0, 's'}, 'duration must be greater than 0 s');
end

connections
    connect(timer.y, path.closed);
    connect(p, path.p);
    connect(path.n, *);
end
```

## `grid`

Three-phase grid behind an impedance
A symmetric voltage source with the short-circuit power of a real grid,
connected in star around n.

**Assumptions:** the grid is a source of constant voltage and frequency behind the
same impedance in each phase.

**Equations:** V\_k - v\_n = E\_k + R I\_k + L dI\_k/dt for currents into the source,
with E\_k = sqrt(2/3) V\_n sin(2 pi frequency t + shift - (k - 1) 2 pi/3),
Z = V\_n^2/S\_k, 2 pi frequency L = Z x\_r/sqrt(1 + x\_r^2) and
R = Z/sqrt(1 + x\_r^2).
Energy: supplies what the network takes; R gives heat.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.three_phase` | ~ |
| `n` | `foundation.electrical.electrical` | n |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_n` | `400` | `V` | Voltage between phases without load, effective value |
| `frequency` | `50` | `Hz` | Frequency |
| `shift` | `0` | `deg` | Phase of the first voltage at the start of the run |
| `S_k` | `10000` | `kVA` | Short-circuit power |
| `x_r` | `10` |  | Reactance of the grid for each ohm of its resistance |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents into the phases |
| `E` | `[0, 0, 0]` | `1 by 3 array V` | Voltages without load |
| `i_n` | `0` | `A` | Current into n |

Equations:

```scape
branches
    I : p.I -> *;
    i_n : n.i -> *;
end

equations
    assert(V_n > {0, 'V'} && frequency > {0, 'Hz'} && S_k > {0, 'VA'}, 'V_n, frequency and S_k must be greater than 0');
    assert(x_r > 0, 'x_r must be greater than 0');
    E == sqrt(2 / 3) * V_n * sin(2 * pi * frequency * time + shift - [0, 2 * pi / 3, 4 * pi / 3]);
    p.V - n.v == E + R * I + L * der(I);
    i_n == -sum(I);
end
```

## `impedance_load`

Load with constant impedance
Three equal branches in star connection, given by the power that they take at
the nominal voltage and frequency. A positive reactive power belongs to
inductances, a negative one to capacitors.

**Assumptions:** for Q \> 0 each branch is a resistance and an inductance in series,
for Q \< 0 a resistance and a capacitor in parallel. Power grows with the square
of the voltage. Changing the sign of Q means building the model again.

**Equations:** with S^2 = P^2 + Q^2 and Q \> 0, V = R I + L dI/dt with
R = V\_n^2 P/S^2 and 2 pi frequency L = V\_n^2 Q/S^2; otherwise
I = P/V\_n^2 V + C dV/dt with 2 pi frequency C = -Q/V\_n^2. V is the voltage of a
phase above n.
Energy: stores the fields; the resistances give heat.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.three_phase` | ~ |
| `n` | `foundation.electrical.electrical` | n |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `P` | `100` | `kW` | Active power of all phases at V\_n |
| `Q` | `0` | `kvar` | Reactive power of all phases at V\_n |
| `V_n` | `400` | `V` | Nominal voltage between phases, effective value |
| `frequency` | `50` | `Hz` | Nominal frequency |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `V` | `[0, 0, 0]` | `1 by 3 array V` | Voltages of the phases above n |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents into the phases |
| `i_n` | `0` | `A` | Current into n |
| `I_L` | `[0, 0, 0]` |  | Currents through the inductances |
| `V_C` | `[0, 0, 0]` |  | Voltages of the capacitors |

Equations:

```scape
branches
    I : p.I -> *;
    i_n : n.i -> *;
end

equations
    assert(P >= {0, 'W'}, 'P must be 0 W or more');
    assert(P > {0, 'W'} || Q > {0, 'W'} || Q < {0, 'W'}, 'P and Q must not both be 0');
    assert(V_n > {0, 'V'} && frequency > {0, 'Hz'}, 'V_n and frequency must be greater than 0');
    V == p.V - n.v;
    i_n == -sum(I);
end

if Q > {0, 'W'}
    variables
        I_L = {value = {[0, 0, 0], 'A'}, priority = priority.high};  % Currents through the inductances
    end
    equations
        I == I_L;
        V == V_n^2 * P / (P^2 + Q^2) * I + V_n^2 * Q / (P^2 + Q^2) / (2 * pi * frequency) * der(I_L);
    end
elseif Q < {0, 'W'}
    variables
        V_C = {value = {[0, 0, 0], 'V'}, priority = priority.high};  % Voltages of the capacitors
    end
    equations
        V == V_C;
        I == P / V_n^2 * V - Q / V_n^2 / (2 * pi * frequency) * der(V_C);
    end
else
    equations
        I == P / V_n^2 * V;
    end
end
```

## `line`

Three-phase line
An overhead line or a cable with resistance, inductance and capacitance. The
capacitance is divided between the two ends.

**Assumptions:** the three phases are equal, and the line is short against the
length of a wave, up to some 200 km at 50 Hz. For a longer one connect several
in a row. The values do not depend on the frequency. With a susceptance of zero
the line has no capacitance; changing this means building the model again.
Inductance and capacitance of a short line swing at many kilohertz, which takes
very many steps, so set B to zero unless its charge matters.

**Equations:** for the current I through the line and V = V\_p - V\_n,
V = R I + L dI/dt + ((R\_0 - R) sum(I) + (L\_0 - L) sum(dI/dt))/3 in each phase,
and into each end flows also C/2 dV/dt + (C\_0 - C)/6 sum(dV/dt), where V is the
voltage of the phase to ground. R, L = X/(2 pi frequency) and
C = B/(2 pi frequency) hold for three balanced currents, and those with the
index 0 for three equal ones.
Energy: stores the fields; the resistances give heat.
The default values are typical of an overhead line for 110 kV.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.three_phase` | ~ |
| `n` | `foundation.electrical.three_phase` | ~ |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `len` | `50` | `km` | Length |
| `frequency` | `50` | `Hz` | Nominal frequency, for which reactances and susceptances are given |
| `R` | `0.12` | `Ohm/km` | Resistance for balanced currents |
| `X` | `0.39` | `Ohm/km` | Reactance for balanced currents |
| `B` | `2.9e-6` | `1/(Ohm*km)` | Susceptance for balanced voltages |
| `R_0` | `0.31` | `Ohm/km` | Resistance for equal currents in all phases |
| `X_0` | `1.2` | `Ohm/km` | Reactance for equal currents in all phases |
| `B_0` | `1.7e-6` | `1/(Ohm*km)` | Susceptance for equal voltages in all phases |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents through the line from p to n |
| `V` | `[0, 0, 0]` | `1 by 3 array V` | Voltages of p above n |
| `I_p` | `[0, 0, 0]` | `1 by 3 array A` | Currents that enter at p |
| `I_n` | `[0, 0, 0]` | `1 by 3 array A` | Currents that enter at n |
| `V_p` | `[0, 0, 0]` | `1 by 3 array V` | Voltages of p to ground |
| `V_n` | `[0, 0, 0]` | `1 by 3 array V` | Voltages of n to ground |

Equations:

```scape
intermediates(Access = private, Energy = stored)
    coils = (L_1 * sum(I.^2) + L_c * sum(I)^2) / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = R * len * sum(I.^2) + (R_0 - R) * len / 3 * sum(I)^2;
end

branches
    I_p : p.I -> *;
    I_n : n.I -> *;
end

equations
    assert(len > {0, 'km'}, 'len must be greater than 0 km');
    assert(frequency > {0, 'Hz'}, 'frequency must be greater than 0 Hz');
    assert(R >= {0, 'Ohm/km'} && R_0 >= {0, 'Ohm/km'}, 'R and R_0 must be 0 Ohm/km or more');
    assert(X > {0, 'Ohm/km'} && X_0 > {0, 'Ohm/km'}, 'X and X_0 must be greater than 0 Ohm/km');
    assert(B >= {0, '1/(Ohm*km)'} && (B == {0, '1/(Ohm*km)'} || B_0 > {0, '1/(Ohm*km)'}), 'B must be 0 or more, and B_0 greater than 0 unless B is 0');
    V == p.V - n.V;
    V == R * len * I + L_1 * der(I) + (R_0 - R) * len / 3 * sum(I) + L_c * sum(der(I));
end

if B > {0, '1/(Ohm*km)'}
    variables
        V_p = {value = {[0, 0, 0], 'V'}, priority = priority.low};  % Voltages of p to ground
        V_n = {value = {[0, 0, 0], 'V'}, priority = priority.low};  % Voltages of n to ground
    end
    intermediates(Access = private, Energy = stored)
        capacitors = (C_1 * (sum(V_p.^2) + sum(V_n.^2)) + C_c * (sum(V_p)^2 + sum(V_n)^2)) / 4;
    end
    equations
        V_p == p.V;
        V_n == n.V;
        I_p == I + (C_1 * der(V_p) + C_c * sum(der(V_p))) / 2;
        I_n == -I + (C_1 * der(V_n) + C_c * sum(der(V_n))) / 2;
    end
else
    equations
        I_p == I;
        I_n == -I;
    end
end
```

## `power_load`

Load with constant power
Takes the same active and reactive power at any voltage, as many loads with
electronic control do: it changes its conductance until the powers are right.

**Assumptions:** at every moment the load is a conductance and a susceptance for the
voltages without what all phases have in common, and no current flows to ground.
Both follow a change of the voltage with the time constant T. Nothing is
stored, so reactive power is only exchanged between the phases. Below V\_min the
load keeps the conductance that it has there, so that it can start and survive
faults. It cannot supply power: a negative conductance behind the inductance of
a network has no stable state. Use electrical.networks.droop\_source for that.

**Equations:** I = g (P V' + Q W)/V\_n^2, where V' has the voltages less their
average and W = \[V\_2 - V\_3, V\_3 - V\_1, V\_1 - V\_2\]/sqrt(3) are the same voltages a
quarter of a period before. With v^2 as the sum of the squares of V', but at
least V\_min^2, T dg/dt = V\_n^2/v^2 - g. For balanced voltages, v is the
effective voltage between phases, and P and Q are exact in steady state.
Energy: takes g P v^2/V\_n^2 at every moment.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.three_phase` | ~ |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `P` | `100` | `kW` | Active power of all phases |
| `Q` | `0` | `kvar` | Reactive power of all phases, positive for a current that lags |
| `V_n` | `400` | `V` | Voltage between phases for which the load is prepared at the start, effective value |
| `V_min` | `280` | `V` | Voltage between phases below which the load is an impedance, effective value |
| `T` | `10` | `ms` | Time constant with which the load follows the voltage |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents into the phases |
| `g` | `1` |  | Conductance, relative to that at V\_n |
| `v2` | `0` | `V^2` | Square of the effective voltage between phases |

Equations:

```scape
intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};  % The time constant belongs to its control
end

intermediates(Access = private, Energy = lost)
    taken = g * P * v2 / V_n^2;
end

branches
    I : p.I -> *;
end

equations
    assert(P >= {0, 'W'}, 'P must be 0 W or more; use droop_source to supply power');
    assert(V_n > {0, 'V'} && V_min > {0, 'V'}, 'V_n and V_min must be greater than 0 V');
    assert(T > {0, 's'}, 'T must be greater than 0 s');
    v2 == sum((p.V - sum(p.V) / 3).^2);
    I == g / V_n^2 * (P * (p.V - sum(p.V) / 3) + Q * [p.V(2) - p.V(3), p.V(3) - p.V(1), p.V(1) - p.V(2)] / sqrt(3));
    T * der(g) == V_n^2 / (if v2 > V_min^2, v2 else V_min^2 end) - g;
end
```

## `power_meter`

Meter for power, voltage and current
Sits in a three-phase line and measures what passes from p to n. The values
follow at every moment without averaging over a period.

**Assumptions:** there is no voltage across the meter and no current is lost. V, A
and Q leave out what all phases have in common. For balanced sine waves all
values are constant; otherwise they swing around their averages.

**Equations:** P = sum of V\_k I\_k,
Q = ((V\_2 - V\_3) I\_1 + (V\_3 - V\_1) I\_2 + (V\_1 - V\_2) I\_3)/sqrt(3), positive for
currents that lag, V^2 = sum of the squares of the voltages less their average,
A^2 = a third of the sum of the squares of the currents less their average.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.three_phase` | ~ |
| `n` | `foundation.electrical.three_phase` | ~ |

| Output | Unit | Meaning |
| --- | --- | --- |
| `P` | `W` | P |
| `Q` | `var` | Q |
| `V` | `V` | V |
| `A` | `A` | A |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents from p to n |

Equations:

```scape
branches
    I : p.I -> n.I;
end

equations
    p.V == n.V;
    P == sum(p.V .* I);
    Q == ((p.V(2) - p.V(3)) * I(1) + (p.V(3) - p.V(1)) * I(2) + (p.V(1) - p.V(2)) * I(3)) / sqrt(3);
    V == electrical.networks.effective(p.V);
    A == electrical.networks.effective(I) / sqrt(3);
end
```

## `transformer`

Three-phase transformer with two windings
Three equal pairs of windings, connected in star or delta on each side. The
values are those of the plate and of the tests with short circuit and without
load. A star has a port for its neutral point.

**Assumptions:** no saturation, and the phases do not share iron. The whole
impedance of the short circuit lies in the second winding, and what flows
without load is taken at the first one. With i\_0 = 0 there is no such current.
A star whose neutral point is not connected then needs another way to know its
voltage, such as a load to ground on the other side.

**Equations:** with U and J for voltage and current of each winding,
U\_2 = U\_1/N + R J\_2 + L dJ\_2/dt, J\_1 = -J\_2/N + J\_m and
U\_1 = R\_m J\_m + L\_m dJ\_m/dt. N is tap times the ratio of the nominal voltages of
the windings, R = r\_k Z\_2 and 2 pi frequency L = x\_k Z\_2, with the nominal
impedances Z\_1 and Z\_2 of the windings, R\_m = Z\_1 p\_0/i\_0^2 and
2 pi frequency L\_m = Z\_1 sqrt(i\_0^2 - p\_0^2)/i\_0^2, so that p\_0 and i\_0 are right at
the nominal frequency. In a star, U\_k = V\_k - v\_n and I = J. In a delta,
U\_k = V\_k - V\_(k+1) and I\_k = J\_k - J\_(k-1). With delta and star, the voltages of
the star are therefore 30 degrees ahead of those of the delta (Dyn11 and Yd1).
Energy: stores the fields; r\_k and p\_0 give heat.
The default values are typical of a distribution transformer of 400 kV A.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.three_phase` | ~1 |
| `s` | `foundation.electrical.three_phase` | ~2 |
| `n1` | `foundation.electrical.electrical` | n1 |
| `n2` | `foundation.electrical.electrical` | n2 |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `S_n` | `400` | `kVA` | Nominal apparent power |
| `V_1` | `20` | `kV` | Nominal voltage of the first side between phases, effective value |
| `V_2` | `0.4` | `kV` | Nominal voltage of the second side between phases, effective value |
| `frequency` | `50` | `Hz` | Nominal frequency |
| `r_k` | `0.01` |  | Resistance in the test with short circuit, as a share of V^2/S\_n |
| `x_k` | `0.04` |  | Reactance in this test, as a share |
| `p_0` | `0.0015` |  | Losses without load, as a share of S\_n |
| `i_0` | `0.005` |  | Current without load, as a share of the nominal one |
| `tap` | `1` |  | Turns of the first winding, as a share of the nominal ones |
| `connection_1` | `electrical.networks.winding.delta` | [`electrical.networks.winding`](electrical.networks.md#winding): `star`, `delta` | Connection of the first side |
| `connection_2` | `electrical.networks.winding.star` | [`electrical.networks.winding`](electrical.networks.md#winding): `star`, `delta` | Connection of the second side |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `I_1` | `[0, 0, 0]` | `1 by 3 array A` | Currents that enter at p |
| `I_2` | `[0, 0, 0]` | `1 by 3 array A` | Currents that enter at s |
| `U_1` | `[0, 0, 0]` | `1 by 3 array V` | Voltages of the first windings |
| `U_2` | `[0, 0, 0]` | `1 by 3 array V` | Voltages of the second windings |
| `J_1` | `[0, 0, 0]` | `1 by 3 array A` | Currents of the first windings |
| `J_2` | `[0, 0, 0]` | `1 by 3 array A` | Currents of the second windings |
| `J_m` | `[0, 0, 0]` | `1 by 3 array A` | Currents that magnetise the iron |
| `i_n1` | `0` | `A` | Current that enters at n1 |
| `i_n2` | `0` | `A` | Current that enters at n2 |

Equations:

```scape
branches
    I_1 : p.I -> *;
    I_2 : s.I -> *;
end

equations
    assert(S_n > {0, 'VA'} && V_1 > {0, 'V'} && V_2 > {0, 'V'} && frequency > {0, 'Hz'}, 'S_n, V_1, V_2 and frequency must be greater than 0');
    assert(r_k >= 0 && x_k > 0, 'r_k must be 0 or more and x_k greater than 0');
    assert(tap > 0, 'tap must be greater than 0');
    assert(p_0 >= 0 && (i_0 > p_0 || i_0 == 0 && p_0 == 0), 'p_0 must be 0 or more and i_0 greater than p_0, or both must be 0');
    U_2 == U_1 / N + r_k * Z_2 * J_2 + L_2 * der(J_2);
end

if i_0 > 0
    variables
        J_m = {value = {[0, 0, 0], 'A'}, priority = priority.high};  % Currents that magnetise the iron
    end
    equations
        J_1 == -J_2 / N + J_m;
        U_1 == Z_1 * p_0 / i_0^2 * J_m + Z_1 * sqrt(i_0^2 - p_0^2) / i_0^2 / (2 * pi * frequency) * der(J_m);
    end
else
    equations
        J_1 == -J_2 / N;
    end
end

if connection_1 == electrical.networks.winding.star
    nodes
        n1 = foundation.electrical.electrical;  % n1:left
    end
    variables
        i_n1 = {0, 'A'};  % Current that enters at n1
    end
    branches
        i_n1 : n1.i -> *;
    end
    equations
        U_1 == p.V - n1.v;
        I_1 == J_1;
        i_n1 == -sum(J_1);
    end
else
    equations
        U_1 == p.V - [p.V(2), p.V(3), p.V(1)];
        I_1 == J_1 - [J_1(3), J_1(1), J_1(2)];
    end
end

if connection_2 == electrical.networks.winding.star
    nodes
        n2 = foundation.electrical.electrical;  % n2:right
    end
    variables
        i_n2 = {0, 'A'};  % Current that enters at n2
    end
    branches
        i_n2 : n2.i -> *;
    end
    equations
        U_2 == s.V - n2.v;
        I_2 == J_2;
        i_n2 == -sum(J_2);
    end
else
    equations
        U_2 == s.V - [s.V(2), s.V(3), s.V(1)];
        I_2 == J_2 - [J_2(3), J_2(1), J_2(2)];
    end
end
```

## `winding`

How the three windings on one side of a transformer are connected

| Choice | Value | Meaning |
| --- | --- | --- |
| `star` | `1` | From each phase to a common neutral point |
| `delta` | `2` | From each phase to the next one |
