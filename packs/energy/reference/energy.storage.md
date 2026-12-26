<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# energy.storage

## `supercapacitor`

Supercapacitor
A capacitor with a very large surface. Part of the charge moves deep into its pores only within minutes, so its voltage
falls after a quick charge although nothing is connected; later it falls by leakage.

**Assumptions:** two branches, after L. Zubieta and R. Bonert, IEEE Transactions on Industry Applications 36, 199 (2000): a quick one
whose capacitance rises with its voltage, and a slow one with a constant capacitance. The cells are alike and share
the voltage. Nothing depends on temperature.

**Equations:** for one cell with the current j = i/parallel, v/series = v\_1 + R\_1 j,
j = (C\_0 + C\_v v\_1) dv\_1/dt + (v\_1 - v\_2)/R\_2 + v\_1/R\_leak and C\_2 dv\_2/dt = (v\_1 - v\_2)/R\_2. Its charge is C\_0 v\_1 + C\_v v\_1^2/2 + C\_2 v\_2.
Energy: stores C\_0 v\_1^2/2 + C\_v v\_1^3/3 + C\_2 v\_2^2/2 in each cell; the three resistances make heat.
Limits: it warns above V\_max. It must not be charged the wrong way round. Pores that take hours to fill, and cells that share the voltage
unequally, are left out.
The default values are typical of a cell of 350 F for 2.7 V. energy.data\_sheets.supercapacitor finds them from the numbers of
a data sheet.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `C_0` | `280` | `F` | Quick capacitance at 0 V |
| `C_v` | `35` | `F/V` | Its rise with the voltage |
| `R_1` | `3.2` | `mOhm` | Resistance of the quick branch |
| `C_2` | `30` | `F` | Slow capacitance |
| `R_2` | `8` | `Ohm` | Resistance of the slow branch |
| `R_leak` | `5000` | `Ohm` | Resistance of the leakage |
| `V_max` | `2.7` | `V` | Highest voltage of a cell |
| `series` | `1` |  | Number of equal cells in series that this one stands for |
| `parallel` | `1` |  | Number of such rows in parallel |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n, which charges |
| `v_1` | `0` | `V` | Voltage of the quick branch of a cell |
| `v_2` | `0` | `V` | Voltage of the slow branch of a cell |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `aged` |  |  | Capacitance is lost, and the resistance has grown. The voltages stay, and the energy of the lost part counts as lost. |
| `aged.capacitance` | `0.8` |  | Capacitance that is left, as a share |
| `aged.resistance` | `2` |  | Resistance relative to that before |

Equations from `driveline.heated`:

```scape
if heat_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    variables
        Q = {0, 'W'};  % Heat flow from the port H into the part
    end
    branches
        Q : H.Q -> *;
    end
    equations
        Q == -heat;
    end
end
```

Equations:

```scape
branches
    i : p.i -> n.i;
end

intermediates(Access = private, Energy = stored)
    field = series * parallel * (C_0 * v_1^2 / 2 + C_v * v_1^3 / 3 + C_2 * v_2^2 / 2);
end

intermediates(Access = private, Energy = lost)
    warmth = heat;
end

equations
    assert(C_0 > {0, 'F'} && C_v >= {0, 'F/V'} && C_2 > {0, 'F'}, 'C_0 and C_2 must be greater than 0 F, and C_v 0 F/V or more');
    assert(R_1 > {0, 'Ohm'} && R_2 > {0, 'Ohm'} && R_leak > {0, 'Ohm'}, 'R_1, R_2 and R_leak must be greater than 0 Ohm');
    assert(series > 0 && parallel > 0, 'series and parallel must be greater than 0');
    assert(V_max > {0, 'V'}, 'V_max must be greater than 0 V');
    assert(v_1 >= -V_max / 20, 'the cell must not be charged the wrong way round');
    assert(v_1 <= V_max * 1.001, 'the cell is above its highest voltage', Action = simscape.enum.assert.action.warn);
    v == p.v - n.v;
    v / series == v_1 + R_1 * i / parallel;
    i / parallel == (C_0 + C_v * v_1) * der(v_1) + (v_1 - v_2) / R_2 + v_1 / R_leak;
    C_2 * der(v_2) == (v_1 - v_2) / R_2;
    heat == series * parallel * (R_1 * (i / parallel)^2 + (v_1 - v_2)^2 / R_2 + v_1^2 / R_leak);
end

faults
    fault aged
        % Capacitance is lost, and the resistance has grown. The voltages stay, and the energy of the
        % lost part counts as lost.
        parameters
            capacitance = 0.8;  % Capacitance that is left, as a share
            resistance = 2;     % Resistance relative to that before
        end
        changes
            C_0 = C_0 * capacitance;
            C_v = C_v * capacitance;
            R_1 = R_1 * resistance;
        end
        equations
            assert(capacitance > 0 && capacitance <= 1, 'capacitance must be greater than 0 and at most 1');
            assert(resistance > 0, 'resistance must be greater than 0');
        end
    end
end
```
