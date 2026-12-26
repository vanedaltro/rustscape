<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# energy.converters

## `inverter`

Inverter that supplies a three-phase grid
Gives the active power P and the reactive power Q to a grid that already has a voltage, and takes
what it needs from a battery or a line for direct voltage. A negative P charges the battery.

**Assumptions:** averages over the pulses. A fast control leads the currents to their wanted values with the time constant T\_i.
The three phases are balanced. A large resistance R\_g leads what all phases have in common to ground.

**Equations:** with the currents I\_c into the phases, w = 2 pi frequency, and I\_w = -(P V' + Q W)/v2, where V' has the voltages less their
average and W the same voltages a quarter of a period before, dI\_c/dt = (I\_w - I\_c)/T\_i - w J, where J are the currents a quarter
of a period before. So I\_c is I\_w in steady state. T\_v d(v2)/dt = sum(V'^2) - v2, and below V\_min, v2 counts as V\_min^2. The direct side supplies
P\_out = -sum(V I\_c) and the loss P\_n (k\_0 + k\_1 \|x\| + k\_2 x^2) with x = P\_out/P\_n.
Energy: stores none, and gives the loss as heat.
Limits: it follows a grid and cannot form one; without another source the voltage is undefined. Above P\_n it only warns.
It suits a calculation with phasors. electrical.converters.two\_level shows the pulses, harmonics and losses of the switches.
The default values are typical of a household inverter. energy.data\_sheets.converter\_losses finds k\_0, k\_1 and k\_2
from efficiencies.

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.three_phase` | ~ |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Input | Unit | Meaning |
| --- | --- | --- |
| `P` | `W` | P |
| `Q` | `var` | Q |

| Output | Unit | Meaning |
| --- | --- | --- |
| `P_out` | `W` | Active power that leaves at a, Po |
| `heat` | `W` | Loss, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_n` | `400` | `V` | Nominal voltage between phases, effective value |
| `V_min` | `280` | `V` | Voltage between phases below which the currents no longer grow, effective value |
| `T_v` | `20` | `ms` | Time constant of the filter for the voltage |
| `R_g` | `1` | `MOhm` | Resistance to ground for the voltage that all phases have in common |
| `P_n` | `5000` | `W` | Nominal power |
| `frequency` | `50` | `Hz` | Frequency of the grid |
| `T_i` | `5` | `ms` | Time constant of the control of the current |
| `k_0` | `0.003` |  | Loss without power, as a share of P\_n |
| `k_1` | `0.012` |  | Loss in proportion to the power |
| `k_2` | `0.016` |  | Loss in proportion to its square, as a share of P\_n at nominal power |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents into the phases |
| `v2` | `V_n^2` | `kg^2*m^4*s^-6*A^-2` | Square of the effective voltage between phases, behind the filter |
| `I_c` | `[0, 0, 0]` | `1 by 3 array A` | Currents that the control leads |
| `i` | `0` | `A` | Current from p to n |
| `v` | `0` | `V` | Voltage of p above n |

Equations from `energy.converters.power_follower`:

```scape
intermediates(Access = protected)
    above = a.V - sum(a.V) / 3;                                               % Voltages less what they have in common
    quarter = [a.V(2) - a.V(3), a.V(3) - a.V(1), a.V(1) - a.V(2)] / sqrt(3);  % The same a quarter of a period before
    wanted = (P * above + Q * quarter) / max(v2, V_min^2);                    % Currents that take P and Q
    leak = sum(a.V) / 3 / R_g;                                                % Current of each phase to ground
end

branches
    I : a.I -> *;
end

equations
    assert(V_n > {0, 'V'} && V_min > {0, 'V'} && V_min < V_n, 'V_min must be greater than 0 V and less than V_n');
    assert(T_v > {0, 's'} && R_g > {0, 'Ohm'}, 'T_v and R_g must be greater than 0');
    T_v * der(v2) == sum(above.^2) - v2;
end
```

Equations:

```scape
branches
    i : p.i -> n.i;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};  % The states belong to its control
end

intermediates(Access = private, Energy = lost)
    warmth = heat + 3 * R_g * leak^2;
end

equations
    assert(P_n > {0, 'W'} && frequency > {0, 'Hz'} && T_i > {0, 's'}, 'P_n, frequency and T_i must be greater than 0');
    assert(k_0 >= 0 && k_1 >= 0 && k_2 >= 0, 'k_0, k_1 and k_2 must be 0 or more');
    assert(v > {0, 'V'}, 'the voltage of p above n must be greater than 0 V');
    assert(abs(P_out) <= 1.2 * P_n, 'the inverter gives more than 1.2 times P_n', Action = simscape.enum.assert.action.warn);
    v == p.v - n.v;
    I == I_c + leak;
    der(I_c) == (-wanted - I_c) / T_i ...
        - 2 * pi * value(frequency, 'Hz') * {1, '1/s'} * [I_c(2) - I_c(3), I_c(3) - I_c(1), I_c(1) - I_c(2)] / sqrt(3);
    P_out == -sum(a.V .* I_c);
    heat == energy.converters.loss(P_out, P_n, k_0, k_1, k_2);
    v * i == P_out + heat;
end
```

## `loss`

Loss of a converter that gives away the power P\_out

**Equations:** P = P\_n (k\_0 + k\_1 \|x\| + k\_2 x^2) with x = P\_out/P\_n.

```scape
P = loss(P_out, P_n, k_0, k_1, k_2)
```

## `perturb_observe`

Tracking of the point of most power
Looks for the voltage at which a solar module gives the most power, as the controllers of solar converters do:
it changes the voltage by a small step and goes on in the same direction as long as the power rises. Between two
steps it waits once, to learn how the power changes by itself, because the light does.

**Assumptions:** a step of the control takes no time, and the module has settled before the next one.

**Equations:** every T, P = v i. The change of P in a time without a step is the drift; the change after a step, less the
drift, is its effect. If the effect is negative, or v\_ref has reached v\_min or v\_max,
the direction turns round. Every 2 T, v\_ref changes by v\_step in the
direction, within v\_min and v\_max. While P is below P\_min, v\_ref is v\_begin. While hold is above 0.5, v\_ref rests, because the
power then does not come from the voltage alone.
If T\_sweep is above 0 s, the search looks at the whole range at the start and again after each T\_sweep: it takes `points` voltages
from v\_min to v\_max, one every T, and goes on from the one with the most power.
Energy: exchanges none.
Limits: at rest the voltage walks to and fro over two steps around the best one. Under partial shade it stays at the first
maximum that it finds, which need not be the highest, unless T\_sweep is above 0 s. A sweep takes points T, in which the module gives
less, and finds the highest maximum only if that is wider than the distance of its voltages and the light stays the same meanwhile. The method with a drift is that of D. Sera et al., Proc. IEEE Int. Symp.
Industrial Electronics, 1420 (2006).

| Input | Unit | Meaning |
| --- | --- | --- |
| `v` | `V` | v |
| `i` | `A` | Current out of the module, i |
| `hold` |  | Above 0.5 the search rests, hold |

| Output | Unit | Meaning |
| --- | --- | --- |
| `v_ref` | `V` | vr |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `T` | `1` | `ms` | Time from one sampling instant to the next |
| `t_start` | `0` | `s` | First sampling instant |
| `v_begin` | `30` | `V` | Voltage with which the search begins, about 80 % of the open voltage |
| `v_step` | `0.2` | `V` | Step of the voltage |
| `v_min` | `10` | `V` | Lowest voltage |
| `v_max` | `45` | `V` | Highest voltage |
| `P_min` | `1` | `W` | Power below which it does not search |
| `T_sweep` | `0` | `s` | Time from one sweep over all voltages to the next; 0 s is no sweep |
| `points` | `20` |  | Voltages of a sweep |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `n` | `0` |  | Number of instants so far |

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
intermediates(Access = private)
    P = v * i;
    ends = (way > 0 && held >= v_max) || (way < 0 && held <= v_min);
    sweeping = place > 0.5;
    begins = place < 0.5 && T_sweep > {0, 's'} && P >= P_min && hold < 0.5 && time >= t_sweep;
    highest = if P > most, held else found end;
    turned = if waits < 0.5 && (P - before < drift || ends), -way else way end;
end

events
    when (initialevent && at_start) || edge(due)
        before = P;
        drift = (if waits > 0.5, P - before else drift end);
        way = (if sweeping || hold > 0.5, way else turned end);
        held = (if begins, v_min ...
            elseif sweeping && place < points, v_min + (v_max - v_min) * place / (points - 1) ...
            elseif sweeping, highest ...
            elseif hold > 0.5, held ...
            elseif P < P_min, v_begin ...
            elseif waits > 0.5, min(max(held + turned * v_step, v_min), v_max) ...
            else held end);
        waits = (if begins || sweeping || hold > 0.5 || P < P_min, 1 else 1 - waits end);
        most = (if begins, {0, 'W'} else max(most, P) end);
        found = highest;
        t_sweep = (if begins, time + T_sweep else t_sweep end);
        place = (if begins, 1 elseif sweeping && place < points, place + 1 else 0 end);
    end
end

equations
    assert(v_step > {0, 'V'}, 'v_step must be greater than 0 V');
    assert(v_min > {0, 'V'} && v_min <= v_begin && v_begin <= v_max, 'v_begin must be between v_min and v_max, and v_min greater than 0 V');
    assert(P_min >= {0, 'W'}, 'P_min must be 0 W or more');
    assert(points >= 2 && points == round(points), 'points must be a whole number of 2 or more');
    assert(T_sweep == {0, 's'} || T_sweep > (points + 1) * T, 'T_sweep must be 0 s or longer than a sweep, points + 1 times T');
    v_ref == held;
end
```

## `solar_converter`

Solar converter with tracking of the point of most power
Takes the power of a solar module at the voltage at which it is largest, and gives it to a battery or a line for
direct voltage between o and n.

**Assumptions:** those of energy.converters.voltage\_stage and energy.converters.perturb\_observe.

**Equations:** those of its parts.
Energy: that of voltage\_stage: stores none, and gives its loss as heat.
With limited = true, the input P\_max is the largest power that may leave at o. Above it, the converter raises the voltage of the
module until the module gives less, and the search for the point of most power rests meanwhile.
Limits: those of its parts. It does not know when a battery is full; a control has to lower P\_max then. The limit acts with the time
constant T\_limit, so P\_out is above P\_max for a moment after a change.
The default values are typical of a charge controller for two modules in series.

![Parts and connections of `solar_converter`](diagrams/energy.converters.solar_converter.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `o` | `foundation.electrical.electrical` | o |

| Input | Unit | Meaning |
| --- | --- | --- |
| `P_max` | `W` | Largest power that leaves at o, Pm |

| Output | Unit | Meaning |
| --- | --- | --- |
| `P_out` | `W` | Power that leaves at o, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `P_n` | `3000` | `W` | Nominal power |
| `k_0` | `0.001` |  | Loss without power, as a share of P\_n |
| `k_1` | `0.012` |  | Loss in proportion to the power |
| `k_2` | `0.012` |  | Loss in proportion to its square, as a share of P\_n at nominal power |
| `T` | `1` | `s` | Half the time from one step of the search to the next |
| `v_begin` | `60` | `V` | Voltage with which the search begins, about 80 % of the open voltage |
| `v_step` | `0.4` | `V` | Step of the voltage |
| `v_min` | `15` | `V` | Lowest voltage |
| `v_max` | `90` | `V` | Highest voltage |
| `T_sweep` | `0` | `s` | Time from one sweep over all voltages to the next, for partial shade; 0 s is no sweep |
| `points` | `20` |  | Voltages of a sweep |
| `limited` | `false` | `true or false` | Is there an input P\_max for the largest power? |
| `T_limit` | `50` | `ms` | Time constant with which the power follows P\_max |

| Part | Component | Meaning |
| --- | --- | --- |
| `search` | [`energy.converters.perturb_observe`](energy.converters.md#perturb_observe) | at(1, 2) |
| `stage` | [`energy.converters.voltage_stage`](energy.converters.md#voltage_stage) | at(1, 1) |
| `limit` |  | at(2, 2) |

Equations:

```scape
connections
    connect(p, stage.p);
    connect(n, stage.n);
    connect(stage.o, o);
    connect(stage.v, search.v);
    connect(stage.i, search.i);
    connect(stage.P_out, P_out);
end

if limited
    parameters
        T_limit = {50, 'ms'};  % Time constant with which the power follows P_max
    end
    inputs
        P_max = {0, 'W'};  % Largest power that leaves at o, Pm:left
    end
    components
        limit = energy.converters.power_limiter(P_n = P_n, v_scale = v_begin, T_limit = T_limit);  % at(2, 2)
    end
    connections
        connect(search.v_ref, limit.v_best);
        connect(stage.P_out, limit.P_out);
        connect(P_max, limit.P_max);
        connect(limit.v_ref, stage.v_ref);
        connect(limit.limited, search.hold);
    end
else
    connections
        connect(search.v_ref, stage.v_ref);
    end
end
```

## `variable_load`

Three-phase load that follows a signal
Takes the active power P and the reactive power Q, which can change during a run, as the load of a house does.

**Assumptions:** at every moment the load is a conductance and a susceptance for the voltages without what all phases have in
common; for that, there is only a large resistance R\_g to ground. Both follow the voltage with the time constant T\_v, so that the powers
are right in steady state at any voltage. Nothing is stored; reactive power is only exchanged between the phases.

**Equations:** I = (P V' + Q W)/v2 + sum(V)/(3 R\_g), where V' has the voltages less their average and W the same voltages a quarter of a period
before, and T\_v d(v2)/dt = sum(V'^2) - v2. Below V\_min, v2 counts as V\_min^2.
Energy: stores none, and takes P sum(V'^2)/v2 + sum(V)^2/(3 R\_g).
Limits: P must be 0 W or more; energy.converters.inverter supplies power. It suits a calculation with phasors.
electrical.networks.power\_load is the same with fixed powers.

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.three_phase` | ~ |

| Input | Unit | Meaning |
| --- | --- | --- |
| `P` | `W` | P |
| `Q` | `var` | Q |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_n` | `400` | `V` | Nominal voltage between phases, effective value |
| `V_min` | `280` | `V` | Voltage between phases below which the currents no longer grow, effective value |
| `T_v` | `20` | `ms` | Time constant of the filter for the voltage |
| `R_g` | `1` | `MOhm` | Resistance to ground for the voltage that all phases have in common |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents into the phases |
| `v2` | `V_n^2` | `kg^2*m^4*s^-6*A^-2` | Square of the effective voltage between phases, behind the filter |

Equations from `energy.converters.power_follower`:

```scape
intermediates(Access = protected)
    above = a.V - sum(a.V) / 3;                                               % Voltages less what they have in common
    quarter = [a.V(2) - a.V(3), a.V(3) - a.V(1), a.V(1) - a.V(2)] / sqrt(3);  % The same a quarter of a period before
    wanted = (P * above + Q * quarter) / max(v2, V_min^2);                    % Currents that take P and Q
    leak = sum(a.V) / 3 / R_g;                                                % Current of each phase to ground
end

branches
    I : a.I -> *;
end

equations
    assert(V_n > {0, 'V'} && V_min > {0, 'V'} && V_min < V_n, 'V_min must be greater than 0 V and less than V_n');
    assert(T_v > {0, 's'} && R_g > {0, 'Ohm'}, 'T_v and R_g must be greater than 0');
    T_v * der(v2) == sum(above.^2) - v2;
end
```

Equations:

```scape
intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};  % The filter belongs to its control
end

intermediates(Access = private, Energy = lost)
    taken = P * sum(above.^2) / max(v2, V_min^2) + 3 * R_g * leak^2;
end

equations
    assert(P >= {0, 'W'}, 'P must be 0 W or more; use energy.converters.inverter to supply power');
    I == wanted + leak;
end
```

## `voltage_stage`

Direct-voltage converter that holds its input voltage
Takes the power of a solar module at the voltage v\_ref and gives it to a battery or a line for direct
voltage between o and n, whatever voltage that has.

**Assumptions:** averages over the pulses. The input has the voltage v\_ref at once. Input and output share the terminal n.

**Equations:** v = v\_ref while current flows into p; if it would flow out, the input is open until the voltage of the source
is above v\_ref. The power P into p leaves at o except for the loss: P = P\_out + loss with
loss = P\_n (k\_0 + k\_1 \|x\| + k\_2 x^2) and x = P\_out/P\_n.
Energy: stores none, and gives the loss as heat. k\_0 is needed at night too, and then comes from o.
Limits: does not start by itself: the voltage of o above n must be greater than 0. Do not connect a capacitor across the input, because
the voltage there jumps. Above P\_n it only warns.
The default values are typical of a charge controller for some modules. energy.data\_sheets.converter\_losses finds k\_0,
k\_1 and k\_2 from efficiencies.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `o` | `foundation.electrical.electrical` | o |

| Input | Unit | Meaning |
| --- | --- | --- |
| `v_ref` | `V` | vr |

| Output | Unit | Meaning |
| --- | --- | --- |
| `v` | `V` | Voltage of p above n, v |
| `i` | `A` | Current into p, i |
| `P_out` | `W` | Power that leaves at o, P |
| `heat` | `W` | Loss, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `P_n` | `3000` | `W` | Nominal power |
| `k_0` | `0.001` |  | Loss without power, as a share of P\_n |
| `k_1` | `0.012` |  | Loss in proportion to the power |
| `k_2` | `0.012` |  | Loss in proportion to its square, as a share of P\_n at nominal power |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_p` | `0` | `A` | Current into p |
| `i_o` | `0` | `A` | Current out of o |
| `i_n` | `0` | `A` | Current out of n |
| `v_o` | `0` | `V` | Voltage of o above n |

Equations:

```scape
branches
    i_p : p.i -> *;
    i_o : * -> o.i;
    i_n : * -> n.i;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = heat;
end

equations
    assert(P_n > {0, 'W'}, 'P_n must be greater than 0 W');
    assert(k_0 >= 0 && k_1 >= 0 && k_2 >= 0, 'k_0, k_1 and k_2 must be 0 or more');
    assert(v_ref > {0, 'V'}, 'v_ref must be greater than 0 V');
    assert(v_o > {0, 'V'}, 'the output o has no voltage, and the converter cannot start by itself: connect a charged battery or capacitor there');
    assert(P_out <= 1.2 * P_n, 'the converter gives more than 1.2 times P_n', Action = simscape.enum.assert.action.warn);
    v == p.v - n.v;
    v_o == o.v - n.v;
    i == i_p;
    i_p == i_o + i_n;
    % With no voltage at all the run must still find a start, so that the check above can say what is wrong.
    max(v_o, {1, 'mV'}) * i_o == P_out;
    heat == energy.converters.loss(P_out, P_n, k_0, k_1, k_2);
    v * i_p == P_out + heat;
end

modecharts(ExternalAccess = observe)
    input = modechart
        modes
            mode TAKING
                equations
                    v == v_ref;
                end
            end
            mode OPEN
                equations
                    i_p == {0, 'A'};
                end
            end
        end
        transitions
            TAKING -> OPEN : i_p < {0, 'A'};
            OPEN -> TAKING : v > v_ref;
        end
    end
end
```
