<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electrical.semiconductors

## `diode`

Power diode
Conducts from p to n with the voltage of a table from its datasheet, and
blocks in the other direction. When it is turned off while it carries
current, a recovery current flows backwards for a short time and turns the
recovery energy of the datasheet into heat. All heat leaves through H.

**Assumptions:** the whole chip has the temperature of H. The recovery current is
constant for the time t\_rec, so its energy is right and its shape is not, and
it grows in proportion to the voltage that the diode blocks. There is no
breakdown.

**Equations:** v = V\_on(i, T) for v \> 0, otherwise i = G\_off v - I\_rec during
recovery and i = G\_off v after it, with I\_rec = E\_rec(i\_F, T)/(V\_data t\_rec),
where i\_F is the current at the end of conduction, taken from
t\_rec di\_F/dt = i - i\_F. Q = -v i, where Q is the heat that enters at H.
Limits: the tables go on in straight lines beyond their last points.

![Parts and connections of `diode`](diagrams/electrical.semiconductors.diode.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_on` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Forward voltage; a row for each current, a column for each temperature |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy at V\_data |
| `V_data` | `600` | `V` | Blocking voltage at which E\_rec was measured |
| `t_rec` | `0.5` | `us` | Duration of the recovery |
| `G_off` | `1e-6` | `1/Ohm` | Conductance when blocking |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `Q` | `0` | `W` | Heat flow that enters at H |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `open` |  |  | It never conducts |
| `open.leakage` | `1e-9` | `1/Ohm` | What still conducts |
| `shorted` |  |  | It conducts in both directions |
| `shorted.resistance` | `1` | `mOhm` | Resistance of the short circuit |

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
    Q : H.Q -> *;
end

events
    when edge(v < {0, 'V'})
        I_rec = (if recent.y > {0, 'A'}, tablelookup(I_data, T_data, E_rec, recent.y, H.T) / (V_data * t_rec) else {0, 'A'} end);
        t_end = time + t_rec;
    end
end

equations
    assert(V_on(1, 1) == {0, 'V'} && I_data(1) == {0, 'A'}, 'the first point of the tables must be 0 A with 0 V');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(t_rec > {0, 's'}, 't_rec must be greater than 0 s');
    assert(G_off > {0, '1/Ohm'}, 'G_off must be greater than 0 1/Ohm');
    law : if v > {0, 'V'}
        v == tablelookup(I_data, T_data, V_on, i, H.T);
    else
        % The millivolt lets both states be possible up to a nanoampere, so rounding
        % cannot switch between them.
        i == G_off * (v + {1, 'mV'}) + (if time < t_end, I_rec * tanh(v / (0.02 * V_data)) else {0, 'A'} end);
    end
    recent.x == i;
    Q == -v * i;
end

faults
    fault open
        % It never conducts
        parameters
            leakage = {1e-9, '1/Ohm'};  % What still conducts
        end
        equations
            assert(leakage >= {0, '1/Ohm'}, 'leakage must be 0 1/Ohm or more');
            law : i == leakage * v;
        end
    end
    fault shorted
        % It conducts in both directions
        parameters
            resistance = {1, 'mOhm'};  % Resistance of the short circuit
        end
        equations
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
            law : v == resistance * i;
        end
    end
end
```

## `igbt`

IGBT with antiparallel diode
Conducts from p to n while the signal g is above 0.5, and through its diode
from n to p at any time. The voltages and the energies of switching come from
tables of the datasheet, for the current and the temperature. All losses are
taken from the circuit and leave as heat through H.

**Assumptions:** switch and diode have the temperature of H. Switching takes no
time. Its losses are drawn as a constant current that flows for the time
t\_tail after the device was turned off, while it blocks; this includes the
energy of the turning on before, for the current t\_tail + t\_rec after it.
Energies grow in proportion to the voltage. The tail current has to be smaller
than the current that is switched, so t\_tail must be longer than
(E\_on + E\_off)/(V\_data i). There is no breakdown and no limit of current.

**Equations:** i = i\_s + i\_d. While g \> 0.5 and v \> 0, v = V\_on(i\_s, T); otherwise
i\_s = G\_off v/2 + I\_tail, with I\_tail = (E\_on + E\_off)/(V\_data t\_tail) for the
time t\_tail. For v \< 0, v = -V\_diode(-i\_d, T); otherwise i\_d = G\_off v/2 + I\_rec
with I\_rec = E\_rec/(V\_data t\_rec) for the time t\_rec. Q = -v i, where Q is the
heat that enters at H.
Limits: the tables go on in straight lines beyond their last points. The
default values are typical of a module for 1200 V and 200 A.

![Parts and connections of `igbt`](diagrams/electrical.semiconductors.igbt.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `g` |  | g |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_diode` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Forward voltage of the diode; a row for each current, a column for each temperature |
| `E_on` | `[0, 0; 1e-3, 1.5e-3; 3e-3, 4.5e-3; 6e-3, 9e-3; 13e-3, 19e-3; 32e-3, 45e-3]` | `6 by 2 array J` | Energy lost in turning on, at V\_data |
| `E_off` | `[0, 0; 1e-3, 1.5e-3; 4e-3, 6e-3; 8e-3, 12e-3; 16e-3, 23e-3; 31e-3, 44e-3]` | `6 by 2 array J` | Energy lost in turning off, at V\_data |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy of the diode, at V\_data |
| `V_data` | `600` | `V` | Voltage at which the energies were measured |
| `t_tail` | `0.5` | `us` | Time after turning off in which the switching losses occur |
| `t_rec` | `0.5` | `us` | Duration of the recovery of the diode |
| `G_off` | `1e-6` | `1/Ohm` | Conductance when blocking |
| `V_on` | `[0, 0; 0.85, 0.75; 1.15, 1.15; 1.35, 1.45; 1.7, 2; 2.3, 3]` | `6 by 2 array V` | Voltage of the switch when conducting |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `i_s` | `0` | `A` | Current through the switch |
| `i_d` | `0` | `A` | Current through the diode, negative when it conducts |
| `Q` | `0` | `W` | Heat flow that enters at H |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck_open` |  |  | The gate has no signal any more. The diode still conducts. |
| `shorted` |  |  | The switch conducts in both directions |
| `shorted.resistance` | `1` | `mOhm` | Resistance of the short circuit |

Equations from `foundation.electrical.branch`:

```scape
branches
  i : p.i -> n.i;
end

equations
  v == p.v - n.v;
end
```

Equations from `electrical.semiconductors.controlled_device`:

```scape
intermediates(Access = protected)
    early = time < t_on + t_tail + t_rec;  % Is the current still disturbed by the turning on?
    % A blocked switch carries this current. The millivolt lets the state before
    % remain possible for half a nanoampere around zero, so rounding cannot
    % switch between both.
    i_block = G_off * (v + {1, 'mV'}) / 2 + (if time < t_off && v > {0, 'V'}, I_tail * tanh(v / (0.02 * V_data)) else {0, 'A'} end);
end

branches
    Q : H.Q -> *;
end

equations(Initial = true)
    on == (if g > 0.5, 1 else 0 end);
end

events
    when edge(g > 0.5)
        on = 1;
        t_on = time;
    elsewhen edge(g <= 0.5)
        on = 0;
        % What was lost in turning on follows now, because the device takes it
        % from the circuit as a current while it blocks.
        I_tail = (E_last + (if early && i_s > {0, 'A'}, tablelookup(I_data, T_data, E_on, i_s, H.T) else {0, 'J'} end) + (if i_s > {0, 'A'}, tablelookup(I_data, T_data, E_off, i_s, H.T) else {0, 'J'} end)) / (V_data * t_tail);
        t_off = time + t_tail;
        E_last = {0, 'J'};
    elsewhen edge(~early)
        E_last = (if i_s > {0, 'A'} && on > 0.5, tablelookup(I_data, T_data, E_on, i_s, H.T) else {0, 'J'} end);
    end
    when edge(v > {0, 'V'})
        I_rec = (if recent.y > {0, 'A'}, tablelookup(I_data, T_data, E_rec, recent.y, H.T) / (V_data * t_rec) else {0, 'A'} end);
        t_end = time + t_rec;
    end
end

equations
    assert(V_diode(1, 1) == {0, 'V'} && I_data(1) == {0, 'A'}, 'the first point of the tables must be 0 A with 0 V');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(t_tail > {0, 's'} && t_rec > {0, 's'}, 't_tail and t_rec must be greater than 0 s');
    assert(G_off > {0, '1/Ohm'}, 'G_off must be greater than 0 1/Ohm');
    i == i_s + i_d;
    if v < {0, 'V'}
        v == -tablelookup(I_data, T_data, V_diode, -i_d, H.T);
    else
        i_d == G_off * (v - {1, 'mV'}) / 2 + (if time < t_end, I_rec * tanh(v / (0.02 * V_data)) else {0, 'A'} end);
    end
    recent.x == -i_d;
    Q == -v * i;
end
```

Equations:

```scape
equations
    assert(V_on(1, 1) == {0, 'V'}, 'the first voltage of V_on must be 0 V');
    law : if on > 0.5 && v > {0, 'V'}
        v == tablelookup(I_data, T_data, V_on, i_s, H.T);
    else
        i_s == i_block;
    end
end

faults
    fault stuck_open
        % The gate has no signal any more. The diode still conducts.
        equations
            law : i_s == i_block;
        end
    end
    fault shorted
        % The switch conducts in both directions
        parameters
            resistance = {1, 'mOhm'};  % Resistance of the short circuit
        end
        equations
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
            law : v == resistance * i_s;
        end
    end
end
```

## `mosfet`

MOSFET with body diode
A resistance in both directions while the signal g is above 0.5, and a diode
from n to p at any time. The energies of switching come from tables of the
datasheet, for the current and the temperature. All losses are taken from the
circuit and leave as heat through H.

**Assumptions:** channel and diode have the temperature of H. Switching takes no
time. Its losses are drawn as a constant current that flows for the time
t\_tail after the device was turned off, while it blocks; this includes the
energy of the turning on before, for the current at the time t\_tail + t\_rec after it.
Energies grow in proportion to the voltage. The tail current has to be smaller
than the current that is switched, so t\_tail must be longer than
(E\_on + E\_off)/(V\_data i). There is no breakdown and no limit of current.

**Equations:** i = i\_s + i\_d. While g \> 0.5, v = R\_on(T) i\_s; otherwise
i\_s = G\_off v/2 + I\_tail, with I\_tail = (E\_on + E\_off)/(V\_data t\_tail) for the
time t\_tail. For v \< 0, v = -V\_diode(-i\_d, T); otherwise i\_d = G\_off v/2 + I\_rec
with I\_rec = E\_rec/(V\_data t\_rec) for the time t\_rec. Q = -v i, where Q is the
heat that enters at H.
Limits: the tables go on in straight lines beyond their last points. The
default values are typical of silicon carbide for 1200 V and 100 A.

![Parts and connections of `mosfet`](diagrams/electrical.semiconductors.mosfet.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `g` |  | g |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `I_data` | `[0, 0.1, 5, 20, 50, 100, 200]` | `1 by 7 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_diode` | `[0, 0; 2, 1.6; 2.6, 2.2; 3.2, 2.8; 3.9, 3.5; 4.9, 4.6; 6.8, 6.6]` | `7 by 2 array V` | Forward voltage of the diode; a row for each current, a column for each temperature |
| `E_on` | `[0, 0; 2e-6, 2e-6; 0.1e-3, 0.1e-3; 0.3e-3, 0.3e-3; 0.8e-3, 0.8e-3; 2e-3, 2.1e-3; 5.5e-3, 6e-3]` | `7 by 2 array J` | Energy lost in turning on, at V\_data |
| `E_off` | `[0, 0; 1e-6, 1e-6; 0.05e-3, 0.05e-3; 0.1e-3, 0.1e-3; 0.3e-3, 0.3e-3; 0.8e-3, 0.8e-3; 2.4e-3, 2.5e-3]` | `7 by 2 array J` | Energy lost in turning off, at V\_data |
| `E_rec` | `[0, 0; 1e-6, 2e-6; 0.05e-3, 0.1e-3; 0.1e-3, 0.2e-3; 0.15e-3, 0.3e-3; 0.2e-3, 0.4e-3; 0.3e-3, 0.6e-3]` | `7 by 2 array J` | Recovery energy of the diode, at V\_data |
| `V_data` | `800` | `V` | Voltage at which the energies were measured |
| `t_tail` | `0.1` | `us` | Time after turning off in which the switching losses occur |
| `t_rec` | `0.1` | `us` | Duration of the recovery of the diode |
| `G_off` | `1e-6` | `1/Ohm` | Conductance when blocking |
| `R_on` | `[16, 28]` | `1 by 2 array mOhm` | Resistance of the channel at the temperatures of T\_data |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `i_s` | `0` | `A` | Current through the switch |
| `i_d` | `0` | `A` | Current through the diode, negative when it conducts |
| `Q` | `0` | `W` | Heat flow that enters at H |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck_open` |  |  | The gate has no signal any more. The diode still conducts. |
| `shorted` |  |  | The switch conducts in both directions |
| `shorted.resistance` | `1` | `mOhm` | Resistance of the short circuit |

Equations from `foundation.electrical.branch`:

```scape
branches
  i : p.i -> n.i;
end

equations
  v == p.v - n.v;
end
```

Equations from `electrical.semiconductors.controlled_device`:

```scape
intermediates(Access = protected)
    early = time < t_on + t_tail + t_rec;  % Is the current still disturbed by the turning on?
    % A blocked switch carries this current. The millivolt lets the state before
    % remain possible for half a nanoampere around zero, so rounding cannot
    % switch between both.
    i_block = G_off * (v + {1, 'mV'}) / 2 + (if time < t_off && v > {0, 'V'}, I_tail * tanh(v / (0.02 * V_data)) else {0, 'A'} end);
end

branches
    Q : H.Q -> *;
end

equations(Initial = true)
    on == (if g > 0.5, 1 else 0 end);
end

events
    when edge(g > 0.5)
        on = 1;
        t_on = time;
    elsewhen edge(g <= 0.5)
        on = 0;
        % What was lost in turning on follows now, because the device takes it
        % from the circuit as a current while it blocks.
        I_tail = (E_last + (if early && i_s > {0, 'A'}, tablelookup(I_data, T_data, E_on, i_s, H.T) else {0, 'J'} end) + (if i_s > {0, 'A'}, tablelookup(I_data, T_data, E_off, i_s, H.T) else {0, 'J'} end)) / (V_data * t_tail);
        t_off = time + t_tail;
        E_last = {0, 'J'};
    elsewhen edge(~early)
        E_last = (if i_s > {0, 'A'} && on > 0.5, tablelookup(I_data, T_data, E_on, i_s, H.T) else {0, 'J'} end);
    end
    when edge(v > {0, 'V'})
        I_rec = (if recent.y > {0, 'A'}, tablelookup(I_data, T_data, E_rec, recent.y, H.T) / (V_data * t_rec) else {0, 'A'} end);
        t_end = time + t_rec;
    end
end

equations
    assert(V_diode(1, 1) == {0, 'V'} && I_data(1) == {0, 'A'}, 'the first point of the tables must be 0 A with 0 V');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(t_tail > {0, 's'} && t_rec > {0, 's'}, 't_tail and t_rec must be greater than 0 s');
    assert(G_off > {0, '1/Ohm'}, 'G_off must be greater than 0 1/Ohm');
    i == i_s + i_d;
    if v < {0, 'V'}
        v == -tablelookup(I_data, T_data, V_diode, -i_d, H.T);
    else
        i_d == G_off * (v - {1, 'mV'}) / 2 + (if time < t_end, I_rec * tanh(v / (0.02 * V_data)) else {0, 'A'} end);
    end
    recent.x == -i_d;
    Q == -v * i;
end
```

Equations:

```scape
equations
    assert(all(R_on > {0, 'Ohm'}), 'R_on must be greater than 0 Ohm');
    law : if on > 0.5
        v == tablelookup(T_data, R_on, H.T) * i_s;
    else
        i_s == i_block;
    end
end

faults
    fault stuck_open
        % The gate has no signal any more. The diode still conducts.
        equations
            law : i_s == i_block;
        end
    end
    fault shorted
        % The switch conducts in both directions
        parameters
            resistance = {1, 'mOhm'};  % Resistance of the short circuit
        end
        equations
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
            law : v == resistance * i_s;
        end
    end
end
```
