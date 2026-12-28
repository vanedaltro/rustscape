<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.passive

## `coupled_coils`

Coupled coils with losses and saturation
Two windings on one core, such as a small transformer or the coil of a flyback converter. Current into a and into c magnetises in the same direction.

**Assumptions:** the field that passes only one winding does not saturate. There is no hysteresis; R\_core stands for the losses of the core.

**Equations:** with n = N\_2/N\_1, v\_1 = R\_1 i\_1 + (1 - k) L\_1 di\_1/dt + v\_m, v\_2 = R\_2 i\_2 + (1 - k) n^2 L\_1 di\_2/dt + n v\_m and v\_m = L\_m di\_m/dt with
i\_m = i\_1 + n i\_2 - v\_m/R\_core and L\_m = k L\_1/(1 + (i\_m/I\_h)^2). I\_h = I\_sat sqrt(7/3), so that 30 % of L\_m are lost at I\_sat.
Energy: stores that of the three fields; the resistances make heat.
Limits: capacitances between the windings are left out. foundation.electrical.elements.mutual\_inductor has two coils without losses.
The default values are typical of a transformer for a converter of 10 W.

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.electrical` | a |
| `b` | `foundation.electrical.electrical` | b |
| `c` | `foundation.electrical.electrical` | c |
| `d` | `foundation.electrical.electrical` | d |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `L_1` | `100` | `uH` | Inductance of the winding between a and b |
| `ratio` | `0.5` |  | Turns of the winding between c and d relative to the other one |
| `k` | `0.98` |  | Coupling |
| `R_1` | `0.1` | `Ohm` | Resistance of the winding between a and b |
| `R_2` | `0.05` | `Ohm` | Resistance of the winding between c and d |
| `R_core` | `20` | `kOhm` | Resistance for the losses of the core, seen from a and b |
| `I_sat` | `2` | `A` | Magnetising current at which 30 % of the inductance are lost |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_1` | `0` | `A` | Current from a to b |
| `i_2` | `0` | `A` | Current from c to d |
| `i_m` | `0` | `A` | Magnetising current, seen from a and b |
| `v_m` | `0` | `V` | Voltage that the core induces for the first winding |

Equations:

```scape
branches
    i_1 : a.i -> b.i;
    i_2 : c.i -> d.i;
end

intermediates(Access = private, Energy = stored)
    field = L_s * i_1^2 / 2 + L_s * ratio^2 * i_2^2 / 2 + k * L_1 * I_h^2 / 2 * log(1 + (i_m / I_h)^2);
end

intermediates(Access = private, Energy = lost)
    warmth = R_1 * i_1^2 + R_2 * i_2^2 + v_m^2 / R_core;
end

equations
    assert(L_1 > {0, 'H'} && ratio > 0 && I_sat > {0, 'A'}, 'L_1, ratio and I_sat must be greater than 0');
    assert(k > 0 && k < 1, 'k must be greater than 0 and less than 1');
    assert(R_1 >= {0, 'Ohm'} && R_2 >= {0, 'Ohm'} && R_core > {0, 'Ohm'}, 'R_1 and R_2 must be 0 Ohm or more and R_core greater than 0 Ohm');
    a.v - b.v == R_1 * i_1 + L_s * der(i_1) + v_m;
    c.v - d.v == R_2 * i_2 + L_s * ratio^2 * der(i_2) + ratio * v_m;
    v_m == k * L_1 / (1 + (i_m / I_h)^2) * der(i_m);
    i_m == i_1 + ratio * i_2 - v_m / R_core;
end
```

## `crystal`

Quartz crystal
A body of quartz that vibrates at a very exact frequency.

**Assumptions:** one mode of vibration, without influence of the temperature or of the strength of the vibration.

**Equations:** the circuit of Butterworth and Van Dyke: L\_1, C\_1 and R\_1 in series, and C\_p in parallel to them. L\_1 = 1/((2 pi f\_s)^2 C\_1). The quality is
1/(2 pi f\_s R\_1 C\_1), and the parallel resonance lies at f\_s sqrt(1 + C\_1/C\_p).
Energy: stores that of L\_1, C\_1 and C\_p; R\_1 makes heat.
Limits: an oscillator needs many thousand periods to start and a run some 50 steps for each, so begin with a current i\_1.
The default values are typical of a small crystal for a clock with 32768 Hz.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_s` | `32768` | `Hz` | Frequency of the resonance in series |
| `C_1` | `3e-3` | `pF` | Capacitance of the vibration |
| `R_1` | `40` | `kOhm` | Resistance of the vibration |
| `C_p` | `1.2` | `pF` | Capacitance of the case and the electrodes |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `i_1` | `0` | `A` | Current of the vibration |
| `v_1` | `0` | `V` | Voltage of C\_1 |
| `v_p` | `0` | `V` | Voltage of C\_p |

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
    field = L_1 * i_1^2 / 2 + C_1 * v_1^2 / 2 + C_p * v_p^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = R_1 * i_1^2;
end

equations
    assert(f_s > {0, 'Hz'} && C_1 > {0, 'F'} && C_p > {0, 'F'}, 'f_s, C_1 and C_p must be greater than 0');
    assert(R_1 >= {0, 'Ohm'}, 'R_1 must be 0 Ohm or more');
    v == v_p;
    v == v_1 + R_1 * i_1 + L_1 * der(i_1);
    i_1 == C_1 * der(v_1);
    i == i_1 + C_p * der(v_p);
end
```

## `real_capacitor`

Capacitor with its losses, inductance and loss of capacitance
A capacitor as it is on a board: ceramic ones lose capacitance under voltage, and all have a resistance and an inductance in series and a leakage.

**Assumptions:** the resistance does not depend on the frequency or the temperature.

**Equations:** v = v\_c + ESR i + ESL di/dt and i = C dv\_c/dt + v\_c/R\_leak. With bias = true, C = C\_0/(1 + (v\_c/V\_half)^2), otherwise C = C\_0.
Energy: stores ESL i^2/2 and C\_0 v\_c^2/2, or C\_0 V\_half^2/2 log(1 + (v\_c/V\_half)^2) with bias.
Limits: ESL must be above 0 H; for a capacitor without it use foundation.electrical.elements.capacitor. Data sheets often give the capacitance that is left at one voltage V as a share s:
V\_half = V sqrt(s/(1 - s)).
The default values are typical of a ceramic capacitor of 10 uF for 25 V.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `C_0` | `10` | `uF` | Capacitance without voltage |
| `ESR` | `4` | `mOhm` | Resistance in series |
| `ESL` | `1` | `nH` | Inductance in series |
| `R_leak` | `50` | `MOhm` | Resistance of the leakage |
| `bias` | `false` | `true or false` | Does the capacitance fall with the voltage? |
| `V_half` | `8` | `V` | Voltage at which half of the capacitance is left, with bias |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `v_c` | `0` | `V` | Voltage of the plates |
| `i_l` | `0` | `A` | Current of the inductance |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | Age has taken a part of the capacitance and raised the resistance. The energy of the lost part counts as lost. |
| `worn.share` | `0.5` |  | Capacitance that is left, as a share |
| `worn.added` | `100` | `mOhm` | Growth of the resistance in series |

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
    x = v_c / V_half;
end

intermediates(Access = private, Energy = stored)
    field = ESL * i_l^2 / 2 + C_0 / 2 * (if bias, V_half^2 * log(1 + x^2) else v_c^2 end);
end

intermediates(Access = private, Energy = lost)
    warmth = ESR * i_l^2 + v_c^2 / R_leak;
end

equations
    assert(C_0 > {0, 'F'} && ESL > {0, 'H'}, 'C_0 and ESL must be greater than 0');
    assert(ESR >= {0, 'Ohm'} && R_leak > {0, 'Ohm'}, 'ESR must be 0 Ohm or more and R_leak greater than 0 Ohm');
    assert(V_half > {0, 'V'}, 'V_half must be greater than 0 V');
    i == i_l;
    v == v_c + ESR * i_l + ESL * der(i_l);
    i_l == C_0 * (if bias, 1 / (1 + x^2) else 1 end) * der(v_c) + v_c / R_leak;
end

faults
    fault worn
        % Age has taken a part of the capacitance and raised the resistance. The energy of the lost part counts as lost.
        parameters
            share = 0.5;            % Capacitance that is left, as a share
            added = {100, 'mOhm'};  % Growth of the resistance in series
        end
        changes
            C_0 = C_0 * share;
            ESR = ESR + added;
        end
        equations
            assert(share > 0 && share <= 1, 'share must be greater than 0 and at most 1');
            assert(added >= {0, 'Ohm'}, 'added must be 0 Ohm or more');
        end
    end
end
```

## `saturating_inductor`

Coil with losses and saturation
A coil on a core. Its inductance falls when the current grows beyond what the core can carry.

**Assumptions:** the core has no hysteresis; R\_core stands for all its losses. The temperature does not matter.

**Equations:** v = R i + v\_m, where v\_m = L di\_m/dt and i = i\_m + v\_m/R\_core. L = L\_inf + (L\_0 - L\_inf)/(1 + (i\_m/I\_h)^2), where I\_h gives the loss
L(I\_sat) = (1 - drop) L\_0 of the data sheet, and L\_inf = rest L\_0 is what the winding has without its core.
Energy: stores L\_inf i\_m^2/2 + (L\_0 - L\_inf) I\_h^2/2 log(1 + (i\_m/I\_h)^2); the resistances make heat.
Limits: cores with a gap saturate more slowly and ferrites without one more suddenly than this curve.
The default values are typical of a shielded coil for a converter of 2 A.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `L_0` | `22` | `uH` | Inductance at small currents |
| `I_sat` | `3` | `A` | Current at which the inductance has fallen by drop |
| `drop` | `0.3` |  | Loss of inductance at I\_sat, as a share of L\_0 |
| `rest` | `0.05` |  | Inductance far beyond saturation, as a share of L\_0 |
| `R` | `50` | `mOhm` | Resistance of the winding |
| `R_core` | `5` | `kOhm` | Resistance in parallel for the losses of the core |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `i_m` | `0` | `A` | Current that magnetises the core |
| `L` | `22` | `uH` | Inductance now |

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
    x = i_m / I_h;
    v_m = v - R * i;
end

intermediates(Access = private, Energy = stored)
    field = L_0 * (rest * i_m^2 + (1 - rest) * I_h^2 * log(1 + x^2)) / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = R * i^2 + v_m^2 / R_core;
end

equations
    assert(L_0 > {0, 'H'} && I_sat > {0, 'A'}, 'L_0 and I_sat must be greater than 0');
    assert(drop > 0 && rest > 0 && drop + rest < 1, 'drop and rest must be greater than 0 and together less than 1');
    assert(R >= {0, 'Ohm'} && R_core > {0, 'Ohm'}, 'R must be 0 Ohm or more and R_core greater than 0 Ohm');
    L == L_0 * (rest + (1 - rest) / (1 + x^2));
    v_m == L * der(i_m);
    i == i_m + v_m / R_core;
end
```
