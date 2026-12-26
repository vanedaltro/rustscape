<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.protection

## `fuse`

Fuse with a melting integral
A wire that becomes warm and melts. A short circuit melts it after the melting integral
I2t has passed; a current slightly above I\_min takes much longer, and one below never melts
it. It stays open for the rest of the run.

**Assumptions:** the wire has one temperature and gives off heat in proportion to it. Its
resistance is constant. While it melts, an arc holds the voltage V\_arc until the current
ends.

**Equations:** tau dm/dt = (i/I\_min)^2 - m with tau = I2t/I\_min^2, where m is the
heating relative to that at which the wire melts. A constant current from the cold
state melts it after -tau log(1 - (I\_min/i)^2), which is close to I2t/i^2 for large
currents. Before, v = R i. Then \|v\| = V\_arc, until i passes 0, and i = G\_open v
after that.
Energy: stores none for the circuit; all that enters is heat.
Limits: if the voltage of the circuit is higher than V\_arc, the arc does not end, as in a real
fuse above its rated voltage. The melting curves of slow fuses with two time constants are met only at two
points.
The default values are typical of a quick fuse of 2 A. electronics.data\_sheets.fuse\_current finds I\_min
from a point of the melting curve.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `blown` |  | 1 after the wire melted, blown |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `I2t` | `4` | `A^2*s` | Melting integral, for short and large currents |
| `I_min` | `2.6` | `A` | Smallest current that melts the fuse |
| `R` | `50` | `mOhm` | Resistance |
| `V_arc` | `60` | `V` | Voltage of the arc |
| `G_open` | `1e-9` | `1/Ohm` | Conductance after that |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `m` | `0` |  | Heating relative to that at which the wire melts |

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
intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = v * i;
end

equations
    assert(I2t > {0, 'A^2*s'} && I_min > {0, 'A'}, 'I2t and I_min must be greater than 0');
    assert(R > {0, 'Ohm'}, 'R must be greater than 0 Ohm');
    assert(V_arc > {0, 'V'}, 'V_arc must be greater than 0 V');
    assert(G_open > {0, '1/Ohm'} && G_open * R < 1, 'G_open must be greater than 0 1/Ohm and less than 1/R');
    I2t * der(m) == i^2 - I_min^2 * m;
    blown == (if wire > 0.5, 1 else 0 end);
end

modecharts(ExternalAccess = observe)
    wire = modechart
        modes
            mode WHOLE
                equations
                    v == R * i;
                end
            end
            mode ARC_FORWARD
                equations
                    v == V_arc;
                end
            end
            mode ARC_BACKWARD
                equations
                    v == -V_arc;
                end
            end
            mode OPEN
                equations
                    i == G_open * v;
                end
            end
        end
        transitions
            WHOLE -> ARC_FORWARD : m >= 1 && i >= {0, 'A'};
            WHOLE -> ARC_BACKWARD : m >= 1 && i < {0, 'A'};
            ARC_FORWARD -> OPEN : i <= {0, 'A'};
            ARC_BACKWARD -> OPEN : i >= {0, 'A'};
        end
    end
end
```

## `relay`

Relay with coil and bouncing contacts
A coil pulls an armature that connects c to no instead of nc. The contacts bounce before they
rest.

**Assumptions:** the armature starts to move when the current of the coil passes a limit, and
then needs a fixed time. The movement does not change the inductance of the coil. Opened
contacts block at once, without an arc, so an inductive load needs a path for its
current. The polarity of the coil does not matter.

**Equations:** v = R i + L di/dt at the coil. When \|i\| rises above I\_pull, nc opens, and no
closes after t\_close. When \|i\| falls below I\_drop, no opens, and nc closes after t\_open.
From its first touch on, a contact is closed in the first half and open in the second half
of each of the equal parts, bounces in number, into which t\_bounce is divided, and closed
after that. A closed contact has R\_contact and an open one G\_open. At the start, the armature
rests where the current holds it; between I\_drop and I\_pull the start of pulled decides.
Energy: stores L i^2/2; the coil makes the heat R i^2, and each contact its voltage times its current.
The default values are typical of a small relay for 5 V and 10 A. electronics.data\_sheets.relay\_coil
finds the values of the coil from voltages and times.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `c` | `foundation.electrical.electrical` | c |
| `no` | `foundation.electrical.electrical` | no |
| `nc` | `foundation.electrical.electrical` | nc |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R` | `70` | `Ohm` | Resistance of the coil |
| `L` | `0.1` | `H` | Inductance of the coil |
| `I_pull` | `50` | `mA` | Current at which the armature is pulled |
| `I_drop` | `10` | `mA` | Current at which it falls back |
| `t_close` | `5` | `ms` | Time from then until no touches |
| `t_open` | `3` | `ms` | Time from then until nc touches |
| `t_bounce` | `1` | `ms` | Time for which a contact bounces |
| `bounces` | `3` |  | Number of times that it opens again |
| `R_contact` | `20` | `mOhm` | Resistance of a closed contact |
| `G_open` | `1e-9` | `1/Ohm` | Conductance of an open contact |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current through the coil from p to n |
| `v` | `0` | `V` | Voltage of p above n |
| `i_no` | `0` | `A` | Current from c to no |
| `i_nc` | `0` | `A` | Current from c to nc |
| `pulled` | `0` |  | 1 while the armature is pulled |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `welded` |  |  | The contact between c and no is closed from then on, also if it was open, and does not open any more. That to nc closes as before, so c may touch both. |
| `dirty` |  |  | The contact between c and no does not conduct any more |

Equations:

```scape
intermediates(Access = private)
    touching = mod(changes, 2) > 0.5;
    v_no = c.v - no.v;
    v_nc = c.v - nc.v;
end

intermediates(Access = private, Energy = stored)
    field = L * i^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = R * i^2 + v_no * i_no + v_nc * i_nc;
end

branches
    i : p.i -> n.i;
    i_no : c.i -> no.i;
    i_nc : c.i -> nc.i;
end

events
    % A run may start with a current in the coil; the armature then rests where it holds it.
    when initialevent && abs(i) > I_pull
        pulled = 1;
    elsewhen initialevent && abs(i) < I_drop
        pulled = 0;
    elsewhen edge(abs(i) > I_pull) && pulled < 0.5
        pulled = 1;
        t_touch = time + t_close;
        changes = 0;
    elsewhen edge(abs(i) < I_drop) && pulled > 0.5
        pulled = 0;
        t_touch = time + t_open;
        changes = 0;
    elsewhen edge(changes <= 2 * bounces && time >= t_touch + changes * t_bounce / (2 * max(bounces, 1)))
        changes = changes + 1;
    end
end

equations
    assert(R > {0, 'Ohm'} && L > {0, 'H'}, 'R and L must be greater than 0');
    assert(I_drop > {0, 'A'} && I_drop < I_pull, 'I_drop must be greater than 0 A and less than I_pull');
    assert(t_close >= {0, 's'} && t_open >= {0, 's'}, 't_close and t_open must be 0 s or more');
    assert(t_bounce > {0, 's'}, 't_bounce must be greater than 0 s');
    assert(bounces >= 0 && bounces == round(bounces), 'bounces must be a whole number of 0 or more');
    assert(R_contact > {0, 'Ohm'}, 'R_contact must be greater than 0 Ohm');
    assert(G_open > {0, '1/Ohm'} && G_open * R_contact < 1, 'G_open must be greater than 0 1/Ohm and less than 1/R_contact');
    v == p.v - n.v;
    v == R * i + L * der(i);
    making : if touching && pulled > 0.5
        v_no == R_contact * i_no;
    else
        i_no == G_open * v_no;
    end
    breaking : if touching && pulled < 0.5
        v_nc == R_contact * i_nc;
    else
        i_nc == G_open * v_nc;
    end
end

faults
    fault welded
        % The contact between c and no is closed from then on, also if it was open, and does not open any more. That to nc closes as before, so c may touch both.
        equations
            making : v_no == R_contact * i_no;
        end
    end
    fault dirty
        % The contact between c and no does not conduct any more
        equations
            making : i_no == G_open * v_no;
        end
    end
end
```

## `transient_suppressor`

Transient suppressor
A diode that breaks down at a defined voltage and limits surges within an instant. Connect p to the wire that
it protects. In the other direction it conducts like a diode, or limits as well if
both\_directions is true.

**Assumptions:** the curve consists of straight lines and does not depend on temperature. The capacitance is
constant.

**Equations:** i = C dv/dt + G\_off v + i\_z, where i\_z = (v - V\_br)/R\_z for v \> V\_br with
R\_z = (V\_clamp - V\_br)/I\_pulse, and i\_z = (v + V\_f)/R\_f for v \< -V\_f, or the
mirrored curve of v \> V\_br if both\_directions is true.
Energy: stores C v^2/2; the rest is heat, and W is what it took up so far.
Limits: a long pulse warms the junction, which raises its voltage. Take V\_clamp and I\_pulse for the length of the pulse
that matters: with numbers for 1 ms, a pulse of 20 us gave 62 % more than the data sheet of a part of 600 W says. More power than P\_max destroys a real part; here there is only a warning. The limit holds for the
duration of the pulse in the data sheet, usually 1 ms.
The default values are typical of a part of 600 W for 12 V supplies.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_br` | `14` | `V` | Voltage at which it begins to conduct |
| `V_clamp` | `20` | `V` | Voltage at the current I\_pulse |
| `I_pulse` | `30` | `A` | Largest current of the pulse for which it is made |
| `both_directions` | `false` | `true or false` | Does it limit both polarities? |
| `V_f` | `0.8` | `V` | Voltage of the diode in the other direction |
| `R_f` | `10` | `mOhm` | Resistance of the diode in the other direction |
| `C` | `2` | `nF` | Capacitance |
| `G_off` | `1e-7` | `1/Ohm` | Conductance while it blocks |
| `P_max` | `600` | `W` | Largest power |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `v_c` | `0` | `V` | Voltage of the capacitance |
| `i_z` | `0` | `A` | Current besides that of the capacitance |
| `W` | `0` | `J` | Energy that became heat so far |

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
intermediates(Access = private)
    R_z = (V_clamp - V_br) / I_pulse;
    beyond = if v > V_br, (v - V_br) / R_z else {0, 'A'} end;
end

intermediates(Access = private, Energy = stored)
    field = C * v_c^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = v * i_z;
end

equations
    assert(V_br > {0, 'V'}, 'V_br must be greater than 0 V');
    assert(V_clamp > V_br, 'V_clamp must be greater than V_br');
    assert(I_pulse > {0, 'A'} && P_max > {0, 'W'}, 'I_pulse and P_max must be greater than 0');
    assert(V_f >= {0, 'V'} && R_f > {0, 'Ohm'}, 'V_f must be 0 V or more and R_f greater than 0 Ohm');
    assert(C > {0, 'F'} && G_off > {0, '1/Ohm'}, 'C and G_off must be greater than 0');
    assert(warmth <= P_max, 'the suppressor takes up more power than P_max', Action = simscape.enum.assert.action.warn);
    v == v_c;
    i == i_z + C * der(v_c);
    der(W) == warmth;
end

if both_directions
    equations
        i_z == beyond + (if v < -V_br, (v + V_br) / R_z else {0, 'A'} end) + G_off * v;
    end
else
    equations
        i_z == beyond + (if v < -V_f, (v + V_f) / R_f else {0, 'A'} end) + G_off * v;
    end
end
```

## `varistor`

Varistor
A resistor of metal oxide whose current grows with a high power of the voltage. It limits surges in
both directions and takes up their energy.

**Assumptions:** the curve does not depend on temperature and does not age. The
capacitance is constant.

**Equations:** i = C dv/dt + i\_o with v = v\_o + R\_s i\_o and
i\_o = I\_1 (\|v\_o\|/V\_1)^alpha in the direction of v\_o.
Energy: stores C v^2/2; the rest is heat, and W is what it took up so far.
Limits: a real curve bends upward at large currents. From two points alone, the voltage at 14 times the current of the second point
came out 34 % too low for a disk of 14 mm; choose R\_s so that a third point, at the largest current, fits as well. A surge with more energy than W\_max destroys a real varistor; here there is only a warning.
The default values are typical of a disk of 14 mm for 14 V supplies with 22 V at 1 mA.
electronics.data\_sheets.varistor\_exponent finds alpha from two points.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_1` | `22` | `V` | Voltage at the current I\_1 |
| `I_1` | `1` | `mA` | Current at which V\_1 was measured |
| `alpha` | `25` |  | Exponent of the curve |
| `R_s` | `20` | `mOhm` | Resistance in series, which counts for large currents |
| `C` | `10` | `nF` | Capacitance |
| `W_max` | `4` | `J` | Largest energy of one surge |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `v_c` | `0` | `V` | Voltage of the capacitance |
| `v_o` | `0` | `V` | Voltage of the oxide |
| `i_o` | `0` | `A` | Current through the oxide |
| `W` | `0` | `J` | Energy that became heat so far |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `aged` |  |  | Surges have lowered the voltage at which it conducts |
| `aged.share` | `0.9` |  | Voltage that is left, as a share |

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
intermediates(Access = private, Energy = stored)
    field = C * v_c^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = v * i_o;
end

equations
    assert(V_1 > {0, 'V'} && I_1 > {0, 'A'}, 'V_1 and I_1 must be greater than 0');
    assert(alpha > 1, 'alpha must be greater than 1');
    assert(R_s >= {0, 'Ohm'}, 'R_s must be 0 Ohm or more');
    assert(C > {0, 'F'}, 'C must be greater than 0 F');
    assert(W_max > {0, 'J'}, 'W_max must be greater than 0 J');
    assert(W <= W_max, 'the varistor took up more energy than W_max', Action = simscape.enum.assert.action.warn);
    v == v_c;
    v == v_o + R_s * i_o;
    i_o == I_1 * (v_o / V_1) * (abs(v_o) / V_1)^(alpha - 1);
    i == i_o + C * der(v_c);
    der(W) == warmth;
end

faults
    fault aged
        % Surges have lowered the voltage at which it conducts
        parameters
            share = 0.9;  % Voltage that is left, as a share
        end
        changes
            V_1 = V_1 * (1 - (1 - share) * severity);
        end
        equations
            assert(share > 0 && share <= 1, 'share must be greater than 0 and at most 1');
        end
    end
end
```
