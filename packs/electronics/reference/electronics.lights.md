<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.lights

## `led`

Light-emitting diode
Shines in proportion to its current. p is the anode.

**Assumptions:** the junction has the temperature T\_j. It does not break down in the other
direction. The light grows in proportion to the current, which is true for small currents; bright
diodes lose efficiency at large ones.

**Equations:** i = I\_s (exp((v - R\_s i)/v\_t) - 1) with v\_t = n\_e k T\_j/q, and light = P\_light i/I\_test and
intensity = I\_v i/I\_test for a positive current. I\_s follows from the voltage V\_f at the
current I\_test.
Energy: stores none. All that enters leaves, light as radiation and heat = v i - light as heat.
Limits: above 80 v\_t at the junction the curve goes on as a straight line.
The default values are typical of a white diode of 5 mm. electronics.data\_sheets.diode\_curve finds
R\_s from two points of the curve.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `light` | `W` | Power of the light, light |
| `intensity` | `cd` | Luminous intensity in front of the diode, Iv |
| `heat` | `W` | Heat of the diode, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_f` | `3.1` | `V` | Forward voltage at I\_test |
| `I_test` | `20` | `mA` | Current for which V\_f, P\_light and I\_v hold |
| `n_e` | `3` |  | Emission coefficient |
| `R_s` | `8` | `Ohm` | Resistance in series |
| `T_j` | `300.15` | `K` | Temperature of the junction |
| `P_light` | `18` | `mW` | Power of the light at I\_test |
| `I_v` | `8` | `cd` | Luminous intensity in front of the diode at I\_test |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `open` |  |  | A bond wire is broken |
| `open.leakage` | `1e-9` | `1/Ohm` | What still conducts |
| `shorted` |  |  | It conducts in both directions, with R\_s in series, and gives no light |
| `shorted.resistance` | `1` | `mOhm` | Resistance of the short circuit |
| `dimmed` |  |  | Age has taken a part of the light |
| `dimmed.share` | `0.7` |  | Light that is left, as a share |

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
    given = heat + light;
end

equations
    assert(T_j > {0, 'K'} && n_e > 0, 'T_j and n_e must be greater than 0');
    assert(I_test > {0, 'A'} && R_s >= {0, 'Ohm'}, 'I_test must be greater than 0 A and R_s 0 Ohm or more');
    assert(V_f > R_s * I_test, 'V_f must be greater than R_s*I_test');
    assert(P_light >= {0, 'W'} && P_light < V_f * I_test, 'P_light must be 0 W or more and less than V_f*I_test');
    assert(I_v >= {0, 'cd'}, 'I_v must be 0 cd or more');
    curve : let
        x = v_j / v_t;
    in
        i == I_s * ((if x > 80, exp(80) * (x - 79) else exp(x) end) - 1);
    end
    v == v_j + R_s * i;
    light == P_light * max(i, {0, 'A'}) / I_test;
    intensity == I_v * max(i, {0, 'A'}) / I_test;
    heat == v * i - light;
end

faults
    fault open
        % A bond wire is broken
        parameters
            leakage = {1e-9, '1/Ohm'};  % What still conducts
        end
        equations
            assert(leakage >= {0, '1/Ohm'}, 'leakage must be 0 1/Ohm or more');
            curve : i == leakage * v_j;
        end
    end
    fault shorted
        % It conducts in both directions, with R_s in series, and gives no light
        parameters
            resistance = {1, 'mOhm'};  % Resistance of the short circuit
        end
        changes
            P_light = {0, 'W'};
            I_v = {0, 'cd'};
        end
        equations
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
            curve : v_j == resistance * i;
        end
    end
    fault dimmed
        % Age has taken a part of the light
        parameters
            share = 0.7;  % Light that is left, as a share
        end
        changes
            P_light = P_light * (1 - (1 - share) * severity);
            I_v = I_v * (1 - (1 - share) * severity);
        end
        equations
            assert(share >= 0 && share <= 1, 'share must be between 0 and 1');
        end
    end
end
```
