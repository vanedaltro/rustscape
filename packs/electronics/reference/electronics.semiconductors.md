<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.semiconductors

## `bipolar_transistor`

Bipolar transistor
An NPN or PNP transistor for small signals and for switching, with its saturation and the time that its
charge takes to leave.

**Assumptions:** the junctions have the temperature T\_j. The gain does not depend on the current, and the
capacitances do not depend on the voltage. There is no breakdown.

**Equations:** those of Ebers and Moll in the transport form with the effect of Early. With v\_t = k T\_j/q,
i\_F = I\_s (exp(v\_be/v\_t) - 1) and i\_R = I\_s (exp(v\_bc/v\_t) - 1), the current of the collector is
(i\_F - i\_R)(1 + \|v\_be - v\_bc\|/V\_A) - i\_R/beta\_R less the current that charges C\_bc, and that of the base i\_F/beta\_F + i\_R/beta\_R
and what charges C\_be v\_be + t\_F i\_F and C\_bc v\_bc + t\_R i\_R. v\_be and v\_bc are inside of
R\_b and R\_c. For a PNP transistor all voltages and currents have the other sign.
Energy: stores that of the charges; the rest is heat.
Limits: the charges need steps far below 1 ns, which a run cannot make after some minutes; a switch in such a run is better a field\_effect\_transistor with charges = false. Real gains fall at very small and at large currents, so take h\_FE near the current that matters.
The default values are typical of a small transistor for 40 V and 0.2 A. electronics.data\_sheets.bipolar\_transistor
and electronics.data\_sheets.transit\_time find them from a data sheet.

| Node | Domain | Meaning |
| --- | --- | --- |
| `b` | `foundation.electrical.electrical` | b |
| `c` | `foundation.electrical.electrical` | c |
| `e` | `foundation.electrical.electrical` | e |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `polarity` | `electronics.semiconductors.polarity.n` | [`electronics.semiconductors.polarity`](electronics.semiconductors.md#polarity): `n`, `p` | NPN or PNP |
| `I_s` | `1e-14` | `A` | Saturation current |
| `beta_F` | `200` |  | Gain of the current from the base to the collector |
| `beta_R` | `4` |  | The same with collector and emitter exchanged |
| `V_A` | `100` | `V` | Early voltage |
| `R_b` | `10` | `Ohm` | Resistance of the base |
| `R_c` | `1` | `Ohm` | Resistance of the collector |
| `t_F` | `0.4` | `ns` | Transit time, for the charge while it conducts |
| `t_R` | `200` | `ns` | Transit time of the collector junction, for the charge in saturation |
| `C_be` | `8` | `pF` | Capacitance between base and emitter |
| `C_bc` | `4` | `pF` | Capacitance between base and collector |
| `T_j` | `300.15` | `K` | Temperature of the junctions |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_b` | `0` | `A` | Current into the base |
| `i_c` | `0` | `A` | Current into the collector |
| `v_be` | `0` | `V` | Voltage of the emitter junction, positive if it conducts |
| `v_bc` | `0` | `V` | Voltage of the collector junction, positive if it conducts |

Equations:

```scape
branches
    i_b : b.i -> e.i;
    i_c : c.i -> e.i;
end

intermediates(Access = private)
    u_F = v_be / v_t;
    u_R = v_bc / v_t;
    i_F = I_s * (electronics.semiconductors.growth(u_F) - 1);
    i_R = I_s * (electronics.semiconductors.growth(u_R) - 1);
    i_t = (i_F - i_R) * (1 + nozc(abs(v_be - v_bc)) / V_A);  % From collector to emitter
    i_be = i_F / beta_F;
    i_bc = i_R / beta_R;
    q_bc = (C_bc + t_R * I_s / v_t * electronics.semiconductors.growth(u_R)) * der(v_bc);
    q_be = (C_be + t_F * I_s / v_t * electronics.semiconductors.growth(u_F)) * der(v_be);
end

intermediates(Access = private, Energy = stored)
    charge = C_be * v_be^2 / 2 + C_bc * v_bc^2 / 2 ...
        + t_F * I_s * v_t * ((u_F - 1) * electronics.semiconductors.growth(u_F) + 1) + t_R * I_s * v_t * ((u_R - 1) * electronics.semiconductors.growth(u_R) + 1);
end

intermediates(Access = private, Energy = lost)
    warmth = R_b * i_b^2 + R_c * i_c^2 + (v_be - v_bc) * i_t + v_be * i_be + v_bc * i_bc;
end

equations
    assert(I_s > {0, 'A'} && beta_F > 0 && beta_R > 0, 'I_s, beta_F and beta_R must be greater than 0');
    assert(V_A > {0, 'V'} && T_j > {0, 'K'}, 'V_A and T_j must be greater than 0');
    assert(R_b >= {0, 'Ohm'} && R_c >= {0, 'Ohm'}, 'R_b and R_c must be 0 Ohm or more');
    assert(t_F >= {0, 's'} && t_R >= {0, 's'}, 't_F and t_R must be 0 s or more');
    assert(C_be > {0, 'F'} && C_bc > {0, 'F'}, 'C_be and C_bc must be greater than 0 F');
    sign * (b.v - e.v) == v_be + R_b * sign * i_b;
    sign * (b.v - c.v) == v_bc + R_b * sign * i_b - R_c * sign * i_c;
    base : sign * i_b == i_be + i_bc + q_be + q_bc;
    collector : sign * i_c == i_t - i_bc - q_bc;
end
```

## `field_effect_transistor`

Field-effect transistor
A MOS transistor of the enhancement type as a switch or amplifier, with its body diode and the capacitances that slow it down.

**Assumptions:** the current rises with the square of the voltage above V\_th, and nothing flows below it. The capacitances
do not depend on the voltage, and the temperature does not matter. There is no breakdown.

**Equations:** the channel follows C.-T. Sah, IEEE Transactions on Electron Devices 11, 324 (1964): i = K/2 (max(v\_gs - V\_th, 0)^2 - max(v\_gd - V\_th, 0)^2)(1 + lambda \|v\|), where v = v\_gs - v\_gd is the voltage of
the channel. This is K (u v - v^2/2) while it is below u = v\_gs - V\_th, and K u^2/2 beyond. R\_d lies in
series. The body diode conducts (-v\_ds - V\_diode)/R\_diode from source to drain. C\_iss = C\_gs + C\_gd,
C\_rss = C\_gd and C\_oss = C\_ds + C\_gd as in data sheets. For a p-channel transistor all voltages and currents have the other sign.
With charges = false the capacitances are left out, and it follows at once.
Energy: stores that of the capacitances; the rest is heat.
Limits: the capacitances need steps far below 1 ns, which a run cannot make after some minutes; take charges = false for such runs. C\_gd of a real part grows many times at a small voltage, so times of switching are only near to those of a data sheet if
C\_rss is chosen as the charge of the plateau divided by the voltage that is switched.
The default values are typical of a small transistor for 30 V and 5 A with a threshold for logic.
electronics.data\_sheets.field\_effect\_transistor finds K, V\_th and R\_d. electrical.semiconductors.mosfet is made for power
electronics with tables of losses.

| Node | Domain | Meaning |
| --- | --- | --- |
| `g` | `foundation.electrical.electrical` | g |
| `d` | `foundation.electrical.electrical` | d |
| `s` | `foundation.electrical.electrical` | s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `polarity` | `electronics.semiconductors.polarity.n` | [`electronics.semiconductors.polarity`](electronics.semiconductors.md#polarity): `n`, `p` | With an n-channel or a p-channel |
| `V_th` | `1.5` | `V` | Threshold, positive for both kinds |
| `K` | `20` | `A/V^2` | Factor of the current |
| `lambda` | `0.01` | `1/V` | Growth of the current with the voltage of the channel |
| `R_d` | `15` | `mOhm` | Resistance in series with the channel |
| `R_g` | `3` | `Ohm` | Resistance of the gate |
| `C_iss` | `600` | `pF` | Capacitance of the input |
| `C_rss` | `60` | `pF` | Capacitance from drain to gate |
| `C_oss` | `120` | `pF` | Capacitance of the output |
| `charges` | `true` | `true or false` | Do capacitances make it slow, as in reality? |
| `V_diode` | `0.7` | `V` | Voltage at which the body diode begins to conduct |
| `R_diode` | `30` | `mOhm` | Resistance of the conducting body diode |
| `G_off` | `1e-8` | `1/Ohm` | Conductance from drain to source while it blocks |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_g` | `0` | `A` | Current into the gate |
| `i_d` | `0` | `A` | Current into the drain |
| `v_gs` | `0` | `V` | Voltage of the gate, inside |
| `v_ds` | `0` | `V` | Voltage of the drain; both have the other sign for a p-channel |
| `i_ch` | `0` | `A` | Current of the channel |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck_open` |  |  | The channel does not conduct any more. The body diode still does. |
| `shorted` |  |  | Drain and source touch |
| `shorted.resistance` | `10` | `mOhm` | Resistance of the short circuit |

Equations:

```scape
branches
    i_g : g.i -> s.i;
    i_d : d.i -> s.i;
end

intermediates(Access = private)
    v_ch = v_ds - R_d * i_ch;
    v_gd = v_gs - v_ds;
    from_s = nozc(max(v_gs - V_th, {0, 'V'}));
    from_d = nozc(max(v_gs - v_ch - V_th, {0, 'V'}));
    i_body = (if v_ds < -V_diode, (v_ds + V_diode) / R_diode else {0, 'A'} end) + G_off * v_ds;
end

if charges
    intermediates(Access = private)
        j_g = C_iss * der(v_gs) - C_rss * der(v_ds);
        j_d = C_oss * der(v_ds) - C_rss * der(v_gs);
        charge = (C_iss - C_rss) * v_gs^2 / 2 + C_rss * v_gd^2 / 2 + (C_oss - C_rss) * v_ds^2 / 2;
    end
else
    intermediates(Access = private)
        j_g = {0, 'A'};
        j_d = {0, 'A'};
        charge = {0, 'J'};
    end
end

intermediates(Access = private, Energy = stored)
    field = charge;
end

intermediates(Access = private, Energy = lost)
    warmth = R_g * i_g^2 + G_g * v_gs^2 + v_ds * (i_ch + i_body);
end

equations
    assert(V_th > {0, 'V'} && K > {0, 'A/V^2'}, 'V_th and K must be greater than 0');
    assert(lambda >= {0, '1/V'}, 'lambda must be 0 1/V or more');
    assert(R_d >= {0, 'Ohm'} && R_g > {0, 'Ohm'}, 'R_d must be 0 Ohm or more and R_g greater than 0 Ohm');
    assert(C_rss > {0, 'F'} && C_iss > C_rss && C_oss > C_rss, 'C_rss must be greater than 0 F, and C_iss and C_oss greater than C_rss');
    assert(V_diode >= {0, 'V'} && R_diode > {0, 'Ohm'}, 'V_diode must be 0 V or more and R_diode greater than 0 Ohm');
    assert(G_off > {0, '1/Ohm'}, 'G_off must be greater than 0 1/Ohm');
    gate : sign * (g.v - s.v) == v_gs + R_g * sign * i_g;
    sign * (d.v - s.v) == v_ds;
    channel : i_ch == K / 2 * (from_s^2 - from_d^2) * (1 + lambda * nozc(abs(v_ch)));
    sign * i_g == G_g * v_gs + j_g;
    sign * i_d == i_ch + i_body + j_d;
end

faults
    fault stuck_open
        % The channel does not conduct any more. The body diode still does.
        equations
            channel : i_ch == {1e-9, '1/Ohm'} * v_ds;
        end
    end
    fault shorted
        % Drain and source touch
        parameters
            resistance = {10, 'mOhm'};  % Resistance of the short circuit
        end
        equations
            assert(resistance > {0, 'Ohm'}, 'resistance must be greater than 0 Ohm');
            channel : i_ch == v_ds / resistance;
        end
    end
end
```

## `gate_current`

Current into the gate of a thyristor
Reaches I\_gt at V\_gt, and beyond it rises with the small resistance R\_g.

```scape
i = gate_current(v, V_gt, I_gt, R_g)
```

## `growth`

Exponential function that goes on as a straight line above 80
Keeps the numbers of a junction finite while a solver searches.

```scape
y = growth(u)
```

## `optocoupler`

Optocoupler
A light-emitting diode between p and n that opens a transistor between c and e. Nothing connects both sides.

**Assumptions:** the current of the transistor is proportional to that of the diode, and follows it with one time constant. The junction of the diode has 25 degC and a capacitance that does not depend on the voltage.

**Equations:** the diode takes i\_f = I (exp(v\_f/(n\_e v\_t)) - 1) with V\_f at I\_f, and C\_in dv\_f/dt besides. T di\_o/dt = CTR i\_f - i\_o with T = t\_r/log(9), where t\_r is the time from 10 % to 90 %.
The transistor lets i\_o (1 - exp(-v\_ce/V\_k)) + G\_off v\_ce pass, where V\_k gives V\_sat at the current I\_sat with I\_f in the diode. Against its direction it blocks.
Energy: stores C\_in v\_f^2/2; both sides make heat.
Limits: the ratio CTR of a real part depends on the current and falls with age; take it for the current that matters.
The default values are typical of a part with a single transistor.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `c` | `foundation.electrical.electrical` | c |
| `e` | `foundation.electrical.electrical` | e |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `CTR` | `1` |  | Current of the transistor relative to that of the diode, far from saturation |
| `I_f` | `5` | `mA` | Current of the diode for which V\_f and V\_sat hold |
| `V_f` | `1.2` | `V` | Voltage of the diode at I\_f |
| `n_e` | `1.8` |  | Emission coefficient of the diode |
| `C_in` | `30` | `pF` | Capacitance of the diode |
| `V_sat` | `0.15` | `V` | Voltage of the transistor at I\_sat |
| `I_sat` | `1` | `mA` | Current of the transistor for which V\_sat holds, less than CTR\*I\_f |
| `t_r` | `4` | `us` | Time in which the current rises from 10 % to 90 % |
| `G_off` | `1e-9` | `1/Ohm` | Conductance of the transistor in the dark |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_in` | `0` | `A` | Current from p to n |
| `i_c` | `0` | `A` | Current from c to e |
| `i_f` | `0` | `A` | Current that makes light |
| `v_in` | `0` | `V` | Voltage of the diode |
| `i_o` | `0` | `A` | Current that the light allows |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `aged` |  |  | The diode gives less light |
| `aged.share` | `0.5` |  | Light that is left, as a share |

Equations:

```scape
branches
    i_in : p.i -> n.i;
    i_c : c.i -> e.i;
end

intermediates(Access = private)
    v_ce = c.v - e.v;
end

intermediates(Access = private, Energy = stored)
    field = C_in * v_in^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = v_in * i_f + v_ce * i_c;
end

equations
    assert(CTR > 0 && I_f > {0, 'A'} && V_f > {0, 'V'} && n_e > 0, 'CTR, I_f, V_f and n_e must be greater than 0');
    assert(V_sat > {0, 'V'} && I_sat > {0, 'A'} && I_sat < CTR * I_f, 'V_sat must be greater than 0 V and I_sat between 0 A and CTR*I_f');
    assert(t_r > {0, 's'} && G_off > {0, '1/Ohm'} && C_in > {0, 'F'}, 't_r, G_off and C_in must be greater than 0');
    v_in == p.v - n.v;
    i_in == i_f + C_in * der(v_in);
    i_f == I_f * (electronics.semiconductors.growth(v_in / v_t) - 1) / (exp(V_f / v_t) - 1);
    light : T * der(i_o) == CTR * left * nozc(max(i_f, {0, 'A'})) - i_o;
    i_c == i_o * nozc(if v_ce > {0, 'V'}, 1 - exp(-v_ce / V_k) else 0 end) + G_off * v_ce;
end

faults
    fault aged
        % The diode gives less light
        parameters
            share = 0.5;  % Light that is left, as a share
        end
        changes
            left = 1 - (1 - share) * severity;
        end
        equations
            assert(share > 0 && share <= 1, 'share must be greater than 0 and at most 1');
        end
    end
end
```

## `polarity`

Kind of a transistor

| Choice | Value | Meaning |
| --- | --- | --- |
| `n` | `1` | NPN, or n-channel: conducts with a positive voltage at base or gate |
| `p` | `-1` | PNP, or p-channel: all voltages and currents are the other way round |

## `schottky_diode`

Schottky diode
A diode of metal and silicon with a small forward voltage, no stored charge except that of its capacitance, and a leakage that grows quickly
with the temperature. p is the anode.

**Assumptions:** the capacitance does not depend on the voltage. There is no breakdown. The leakage grows in proportion to the voltage.

**Equations:** i = I (exp(u/(n\_e v\_t)) - 1) + I\_R g u/V\_R + C dv/dt with u = v - R\_s (i - C dv/dt) and v\_t = k T\_j/q. The saturation current is
I = I\_s (T\_j/T\_0)^(2/n\_e) exp(g\_0/n\_e) and the leakage grows by g = (T\_j/T\_0)^2 exp(g\_0), with g\_0 = phi q/k (1/T\_0 - 1/T\_j) and T\_0 = 298.15 K,
as thermionic emission does.
Energy: stores C v^2/2; the rest is heat.
Limits: warming by the own power is left out; repeat a run with the T\_j that follows from it. Above 80 n\_e v\_t the curve goes on as a straight line.
The default values are typical of a part for 40 V and 1 A. electronics.data\_sheets.diode\_curve finds I\_s and R\_s from two points.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `I_s` | `1` | `uA` | Saturation current at 25 degC |
| `n_e` | `1.05` |  | Emission coefficient |
| `R_s` | `60` | `mOhm` | Resistance in series |
| `I_R` | `20` | `uA` | Leakage at the voltage V\_R against the diode, at 25 degC, besides I\_s |
| `V_R` | `40` | `V` | Voltage for which I\_R holds |
| `C` | `100` | `pF` | Capacitance |
| `phi` | `0.7` | `V` | Height of the barrier |
| `T_j` | `298.15` | `K` | Temperature of the junction |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `v_c` | `0` | `V` | Voltage of the capacitance |
| `i_d` | `0` | `A` | Current besides that of the capacitance |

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
    u = v - R_s * i_d;
end

intermediates(Access = private, Energy = stored)
    field = C * v_c^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = v * i_d;
end

equations
    assert(I_s > {0, 'A'} && n_e > 0 && T_j > {0, 'K'}, 'I_s, n_e and T_j must be greater than 0');
    assert(R_s >= {0, 'Ohm'} && I_R >= {0, 'A'}, 'R_s and I_R must be 0 or more');
    assert(V_R > {0, 'V'} && C > {0, 'F'} && phi > {0, 'V'}, 'V_R, C and phi must be greater than 0');
    v == v_c;
    i == i_d + C * der(v_c);
    i_d == I * (electronics.semiconductors.growth(u / (n_e * v_t)) - 1) + G * u;
end
```

## `thermal_voltage`

Thermal voltage k T/q of a junction

```scape
v_t = thermal_voltage(T)
```

## `thyristor`

Thyristor
Begins to conduct from a to k when a current flows into its gate, and goes on without it until its own current is nearly gone.

**Assumptions:** it fires at once, and the temperature does not matter. It does not fire by itself, neither by a high nor by a steep
voltage, and may be loaded with a voltage again right after it has blocked.

**Equations:** while it conducts, v = V\_T0 + r\_T i, otherwise i = G\_off v. It fires if i\_g \>= I\_gt and v \> V\_T0. It
blocks once i has been below I\_h without the current of the gate for the time t\_stay, or below I\_L if i has not yet reached I\_L since it fired. It blocks at once if i falls below 0 A. The gate takes i\_g = I\_gt v\_gk/V\_gt, and
(v\_gk - V\_gt)/R\_g more above V\_gt.
Energy: stores none; all that enters is heat.
Limits: take a real time t\_q for recovering into account yourself. If the gate gets its current from a, it loses it by firing. Below I\_L or I\_h the thyristor then fires again after each t\_stay, which is a few events for the
rise of a current in a coil, and never ends with a load that always takes less.
The default values are typical of a sensitive part for 8 A.

| Node | Domain | Meaning |
| --- | --- | --- |
| `g` | `foundation.electrical.electrical` | g |
| `a` | `foundation.electrical.electrical` | a |
| `k` | `foundation.electrical.electrical` | k |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_T0` | `0.85` | `V` | Voltage at which it begins to conduct |
| `r_T` | `40` | `mOhm` | Resistance while it conducts |
| `I_gt` | `5` | `mA` | Current of the gate that fires it |
| `V_gt` | `0.8` | `V` | Voltage of the gate at I\_gt |
| `R_g` | `20` | `Ohm` | Resistance of the gate above V\_gt |
| `I_h` | `6` | `mA` | Holding current |
| `I_L` | `10` | `mA` | Latching current |
| `t_stay` | `20` | `us` | Time for which its charge keeps it conducting without enough current |
| `G_off` | `1e-7` | `1/Ohm` | Conductance while it blocks |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current from a to k |
| `i_g` | `0` | `A` | Current into the gate |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `not_fired` |  |  | The wire of the gate is broken inside |

Equations:

```scape
branches
    i : a.i -> k.i;
    i_g : g.i -> k.i;
end

intermediates(Access = private)
    v = a.v - k.v;
    v_g = g.v - k.v;
    fires = i_g >= I_gt;
    fades = state > 0.5 && ~fires && i < (if latched > 0.5, I_h else I_L end);
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = v * i + v_g * i_g;
end

modecharts(ExternalAccess = observe)
    state = modechart
        modes
            mode BLOCKS
                equations
                    i == G_off * v;
                end
            end
            mode CONDUCTS
                equations
                    v == V_T0 + r_T * i;
                end
            end
        end
        transitions
            BLOCKS -> CONDUCTS : fires && v > V_T0;
            CONDUCTS -> BLOCKS : i < {0, 'A'} || (fades && time >= t_end);
        end
    end
end

events
    when edge(state > 0.5 && i >= I_L)
        latched = 1;
    elsewhen edge(state < 0.5)
        latched = 0;
    end
    when edge(fades)
        t_end = time + t_stay;
    elsewhen edge(~fades)
        t_end = {1e30, 's'};
    end
end

equations
    assert(V_T0 > {0, 'V'} && r_T > {0, 'Ohm'}, 'V_T0 and r_T must be greater than 0');
    assert(I_gt > {0, 'A'} && V_gt > {0, 'V'} && R_g > {0, 'Ohm'}, 'I_gt, V_gt and R_g must be greater than 0');
    assert(I_h > {0, 'A'} && I_L >= I_h, 'I_h must be greater than 0 A and I_L I_h or more');
    assert(t_stay > {0, 's'}, 't_stay must be greater than 0 s');
    assert(G_off > {0, '1/Ohm'} && G_off * V_T0 < I_h, 'G_off must be greater than 0 1/Ohm and less than I_h/V_T0');
    gate : i_g == electronics.semiconductors.gate_current(v_g, V_gt, I_gt, R_g);
end

faults
    fault not_fired
        % The wire of the gate is broken inside
        equations
            gate : i_g == {1e-9, '1/Ohm'} * v_g;
        end
    end
end
```

## `triac`

Triac
A switch for alternating current. A current through its gate in any direction fires it, and it conducts in both directions between a and k until its own
current is nearly gone.

**Assumptions:** it fires at once and is alike in both directions and for both signs of the gate. The temperature does not matter. It does not
fire by itself, neither by a high nor by a steep voltage.

**Equations:** while it conducts, v = V\_T0 + r\_T i for a current from a to k and v = -V\_T0 + r\_T i for one from k to a, otherwise i = G\_off v. It fires if
\|i\_g\| \>= I\_gt and \|v\| \> V\_T0. It blocks once the current has been below I\_h without that of the gate for the time t\_stay, and at once if it changes its direction.
The gate takes i\_g = I\_gt v\_g/V\_gt, and (\|v\_g\| - V\_gt)/R\_g more above V\_gt, where v\_g is measured from g to k.
Energy: stores none; all that enters is heat.
Limits: with an inductive load, the voltage returns steeply after the current has ended, which can fire a real triac again; use an RC circuit there. If the gate gets its current from a, it loses it by firing, and below I\_h
the triac fires again after each t\_stay. This ends when the load takes more.
The default values are typical of a part for 8 A.

| Node | Domain | Meaning |
| --- | --- | --- |
| `g` | `foundation.electrical.electrical` | g |
| `a` | `foundation.electrical.electrical` | a |
| `k` | `foundation.electrical.electrical` | k |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_T0` | `0.9` | `V` | Voltage at which it begins to conduct |
| `r_T` | `50` | `mOhm` | Resistance while it conducts |
| `I_gt` | `10` | `mA` | Current of the gate that fires it |
| `V_gt` | `0.9` | `V` | Voltage of the gate at I\_gt |
| `R_g` | `20` | `Ohm` | Resistance of the gate above V\_gt |
| `I_h` | `15` | `mA` | Holding current |
| `t_stay` | `20` | `us` | Time for which its charge keeps it conducting without enough current |
| `G_off` | `1e-7` | `1/Ohm` | Conductance while it blocks |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current from a to k |
| `i_g` | `0` | `A` | Current into the gate |

Equations:

```scape
branches
    i : a.i -> k.i;
    i_g : g.i -> k.i;
end

intermediates(Access = private)
    v = a.v - k.v;
    v_g = g.v - k.v;
    fires = i_g >= I_gt || i_g <= -I_gt;
    fades = state > 0.5 && ~fires && i < I_h && i > -I_h;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = v * i + v_g * i_g;
end

modecharts(ExternalAccess = observe)
    state = modechart
        modes
            mode BLOCKS
                equations
                    i == G_off * v;
                end
            end
            mode FORWARD
                equations
                    v == V_T0 + r_T * i;
                end
            end
            mode BACKWARD
                equations
                    v == -V_T0 + r_T * i;
                end
            end
        end
        transitions
            BLOCKS -> FORWARD : fires && v > V_T0;
            BLOCKS -> BACKWARD : fires && v < -V_T0;
            FORWARD -> BLOCKS : i < {0, 'A'} || (fades && time >= t_end);
            BACKWARD -> BLOCKS : i > {0, 'A'} || (fades && time >= t_end);
        end
    end
end

events
    when edge(fades)
        t_end = time + t_stay;
    elsewhen edge(~fades)
        t_end = {1e30, 's'};
    end
end

equations
    assert(V_T0 > {0, 'V'} && r_T > {0, 'Ohm'}, 'V_T0 and r_T must be greater than 0');
    assert(I_gt > {0, 'A'} && V_gt > {0, 'V'} && R_g > {0, 'Ohm'}, 'I_gt, V_gt and R_g must be greater than 0');
    assert(I_h > {0, 'A'}, 'I_h must be greater than 0 A');
    assert(t_stay > {0, 's'}, 't_stay must be greater than 0 s');
    assert(G_off > {0, '1/Ohm'} && G_off * V_T0 < I_h, 'G_off must be greater than 0 1/Ohm and less than I_h/V_T0');
    i_g == electronics.semiconductors.gate_current(v_g, V_gt, I_gt, R_g) - nozc(max(-v_g - V_gt, {0, 'V'})) / R_g;
end
```

## `zener_diode`

Zener diode
Holds a voltage of n above p, and conducts like a diode from p to n. p is the anode.

**Assumptions:** the junction has the temperature T\_j. Its capacitance does not depend on the voltage.

**Equations:** with the voltage u = v - R\_s i of the junction, i = I\_f (exp(u/v\_f) - 1) - I\_z (exp(-(u + V\_b)/V\_k) - exp(-V\_b/V\_k)) + C du/dt, where
V\_b = V\_z (1 + TC (T\_j - 298.15 K)) - R\_s I\_z. So n is V\_z above p at the current I\_z, and the dynamic resistance there is
V\_k/I\_z + R\_s. I\_f follows from the forward voltage V\_f at I\_z, and v\_f is k T\_j/q.
Energy: stores C u^2/2; the rest is heat.
Limits: the voltage at the current I\_z does not depend on the time for which it flows, so the warming by the own power is left out.
The default values are typical of a part of 0.5 W for 5.1 V. electronics.data\_sheets.zener\_diode finds V\_k and R\_s from
the dynamic resistance at two currents.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_z` | `5.1` | `V` | Voltage of n above p at I\_z, at 25 degC |
| `I_z` | `5` | `mA` | Current for which V\_z holds |
| `V_k` | `90` | `mV` | Sharpness of the knee: rise of the voltage while the current grows by a factor of e |
| `R_s` | `10` | `Ohm` | Resistance in series |
| `V_f` | `0.7` | `V` | Forward voltage at I\_z |
| `TC` | `2e-4` | `1/K` | Relative change of V\_z with the temperature |
| `C` | `100` | `pF` | Capacitance of the junction |
| `T_j` | `298.15` | `K` | Temperature of the junction |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `u` | `0` | `V` | Voltage of the junction |
| `i_j` | `0` | `A` | Current besides that of the capacitance |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `shorted` |  |  | It conducts in both directions, with R\_s in series |
| `shorted.resistance` | `1` | `Ohm` | Resistance of the short circuit |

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
    field = C * u^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = R_s * i^2 + u * i_j;
end

equations
    assert(V_z > {0, 'V'} && I_z > {0, 'A'} && V_k > {0, 'V'}, 'V_z, I_z and V_k must be greater than 0');
    assert(T_j > {0, 'K'} && C > {0, 'F'}, 'T_j and C must be greater than 0');
    assert(R_s >= {0, 'Ohm'} && V_f > R_s * I_z, 'R_s must be 0 Ohm or more and V_f greater than R_s*I_z');
    assert(V_b > 3 * V_k, 'V_z must be greater than 3 V_k + R_s*I_z');
    v == u + R_s * i;
    i == i_j + C * der(u);
    law : i_j == I_f * (electronics.semiconductors.growth(u / v_t) - 1) ...
        - I_z * (electronics.semiconductors.growth(-(u + V_b) / V_k) - exp(-V_b / V_k));
end

faults
    fault shorted
        % It conducts in both directions, with R_s in series
        parameters
            resistance = {1, 'Ohm'};  % Resistance of the short circuit
        end
        equations
            assert(resistance > {0, 'Ohm'}, 'resistance must be greater than 0 Ohm');
            law : u == resistance * i_j;
        end
    end
end
```
