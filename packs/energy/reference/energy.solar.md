<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# energy.solar

## `array`

Solar array
Strings of modules in series, side by side, where each group of cells has its own light. A string in the
shade cannot take current from the others if the strings have blocking diodes.

**Assumptions:** those of energy.solar.module. All modules are of one kind and have one temperature.

**Equations:** those of energy.solar.module. light has a share of E for each group: string by string, in a string module
by module, and in a module group by group, beginning at p. A blocking diode follows Shockley's equation.
Energy: stores none. The cells turn light into power and heat; the losses of bypass and blocking diodes, which are not in heat, are
taken from the power of the cells.
With thermal\_port = true, heat flows out of H, whose temperature the cells have; otherwise T is an input.
Limits: for modules that all have the same light, energy.solar.module with series and parallel is much faster.
The default values are those of energy.solar.module.

![Parts and connections of `array`](diagrams/energy.solar.array.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `E` | `W/m^2` | E |
| `light` | `1 by 12 array` | Share of E that reaches each group, S |
| `T` | `K` | T |

| Output | Unit | Meaning |
| --- | --- | --- |
| `power` | `W` | Electric power that the array gives away, P |
| `heat` | `W` | Heat that arises in the cells, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `strings` | `2` |  | Number of strings side by side |
| `modules` | `2` |  | Number of modules in a string |
| `blocking` | `false` | `true or false` | Does each string have a blocking diode? |
| `cells` | `60` |  | Number of cells in series in a module |
| `groups` | `3` |  | Number of groups in a module, each with a bypass diode |
| `I_ph` | `9.016` | `A` | Current of the light at E\_ref and T\_ref |
| `I_01` | `4.8e-11` | `A` | Saturation current of the first diode at T\_ref |
| `n_1` | `0.95` |  | Emission coefficient of the first diode |
| `I_02` | `0` | `A` | Saturation current of the second diode at T\_ref, 0 A for one diode |
| `n_2` | `2` |  | Emission coefficient of the second diode |
| `R_s` | `5.1` | `mOhm` | Resistance in series of a cell |
| `R_sh` | `2.9` | `Ohm` | Resistance in parallel of a cell at E\_ref |
| `dark` | `0.05` |  | Share of the conductance of R\_sh that is left without light |
| `alpha` | `4.5` | `mA/K` | Change of the current of the light with temperature |
| `E_g` | `1.121` | `V` | Gap of the energy at T\_ref, divided by the charge of an electron |
| `area` | `243` | `cm^2` | Area of a cell |
| `absorptance` | `0.9` |  | Share of the light that a cell takes up |
| `E_ref` | `1000` | `W/m^2` | Light for which the values hold |
| `T_ref` | `298.15` | `K` | Temperature for which the values hold |
| `thermal_port` | `false` | `true or false` | Take the temperature from a thermal port H? |
| `I_s_bypass` | `1e-6` | `A` | Saturation current of a bypass or blocking diode |
| `n_bypass` | `1.05` |  | Emission coefficient of a bypass or blocking diode |
| `R_bypass` | `5` | `mOhm` | Series resistance of a bypass or blocking diode |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |

Equations:

```scape
for s = 1:rows
    components
        string(s) = energy.solar.row(cells = length * cells, groups = length * pieces, lights = rows * length * pieces, ...
            first = (s - 1) * length * pieces + 1, I_ph = I_ph, I_01 = I_01, n_1 = n_1, I_02 = I_02, n_2 = n_2, R_s = R_s, ...
            R_sh = R_sh, dark = dark, alpha = alpha, E_g = E_g, area = area, absorptance = absorptance, E_ref = E_ref, T_ref = T_ref, ...
            thermal_port = thermal_port, I_s_bypass = I_s_bypass, n_bypass = n_bypass, R_bypass = R_bypass);
    end
    connections
        connect(string(s).n, n);
        connect(E, string(s).E);
        connect(light, string(s).light);
    end
end

if blocking
    for s = 1:rows
        components
            guard(s) = foundation.electrical.elements.exponential_diode(I_s = I_s_bypass, n_e = n_bypass, R_s = R_bypass);
        end
        connections
            connect(string(s).p, guard(s).p);
            connect(guard(s).n, p);
        end
    end
else
    connections
        connect(string.p, p);
    end
end

equations
    v == p.v - n.v;
    power == sum([string.power]);
    heat == sum([string.heat]);
end

if thermal_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    connections
        connect(H, string.H);
    end
else
    inputs
        T = {298.15, 'K'};  % T:left
    end
    connections
        connect(T, string.T);
    end
end
```

## `cell`

Solar cell
Cells that turn light into electric power, all alike and in the same light. p is the positive
terminal, so the current i, which counts from p to n, is negative while the cells give away power.

**Assumptions:** a source of current with one or two diodes, a resistance in parallel and one in series.
With I\_02 = 0 A there is one diode. The current of the light grows in proportion to the light, and so does
the conductance in parallel, of which the share dark is there without light too. The curve does not depend on the colour of the light.

**Equations:** with g = E/E\_ref, v\_t = k T/q, the voltage u of a cell behind its series resistance and the current
j = -i/parallel out of a cell, v/series = u - R\_s j and
j = g (I\_ph + alpha (T - T\_ref)) - I\_1 (exp(u/(n\_1 v\_t)) - 1) - I\_2 (exp(u/(n\_2 v\_t)) - 1) - (dark + (1 - dark) g) u/R\_sh.
I\_1 = I\_01 (T/T\_ref)^3 exp(x) and I\_2 = I\_02 (T/T\_ref)^1.5 exp(x/2) with
x = E\_g/v\_t(T\_ref) - E\_g (1 - 0.0002677/K (T - T\_ref))/v\_t(T), where E\_g is a voltage.
Energy: stores none. The light brings absorptance area E, of which power leaves as electric power and heat as heat.
With thermal\_port = true, the heat flows out of H, whose temperature the cells have; otherwise T is an input.
Limits: there is no breakdown. A dark cell therefore lets only a small current pass from n to p, and a row in shade needs a
bypass diode, as in energy.solar.module. The junction has no capacitance. Above 80 thermal voltages the
exponentials go on as straight lines.
The default values are typical of a silicon cell with 243 cm^2. energy.data\_sheets.solar\_module finds I\_ph, I\_01,
n\_1, R\_s and R\_sh from a data sheet, and energy.data\_sheets.solar\_module\_two\_diodes those for two diodes.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `E` | `W/m^2` | E |
| `T` | `K` | T |

| Output | Unit | Meaning |
| --- | --- | --- |
| `power` | `W` | Electric power that the cells give away, P |
| `heat` | `W` | Heat that arises in the cells, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `I_ph` | `9.016` | `A` | Current of the light at E\_ref and T\_ref |
| `I_01` | `4.8e-11` | `A` | Saturation current of the first diode at T\_ref |
| `n_1` | `0.95` |  | Emission coefficient of the first diode |
| `I_02` | `0` | `A` | Saturation current of the second diode at T\_ref, 0 A for one diode |
| `n_2` | `2` |  | Emission coefficient of the second diode |
| `R_s` | `5.1` | `mOhm` | Resistance in series |
| `R_sh` | `2.9` | `Ohm` | Resistance in parallel at E\_ref |
| `dark` | `0.05` |  | Share of the conductance of R\_sh that is left without light |
| `alpha` | `4.5` | `mA/K` | Change of the current of the light with temperature |
| `E_g` | `1.121` | `V` | Gap of the energy at T\_ref, divided by the charge of an electron |
| `area` | `243` | `cm^2` | Area of a cell |
| `absorptance` | `0.9` |  | Share of the light that the cell takes up |
| `E_ref` | `1000` | `W/m^2` | Light for which the values hold |
| `T_ref` | `298.15` | `K` | Temperature for which the values hold |
| `series` | `1` |  | Number of equal cells in series that this one stands for |
| `parallel` | `1` |  | Number of such rows in parallel |
| `thermal_port` | `false` | `true or false` | Take the temperature from a thermal port H? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `u` | `0.5` | `V` | Voltage of one cell behind its series resistance |
| `T` | `298.15` | `K` | Temperature of the cells |
| `Q` | `0` | `W` | Heat flow out of H |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `soiled` |  |  | Dirt or shade keeps light away. What the dirt takes up still warms the cells. |
| `soiled.share` | `0.7` |  | Light that is left, as a share |
| `open` |  |  | A connection between the cells is broken |
| `open.resistance` | `1e6` | `Ohm` | What is left of the way through one cell |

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
    j = -i / parallel;
    g = E / E_ref;
    v_ref = {1.380649e-23, 'J/K'} * T_ref / {1.602176634e-19, 'C'};
    v_t = {1.380649e-23, 'J/K'} * T / {1.602176634e-19, 'C'};
    x = E_g / v_ref - E_g * (1 - {0.0002677, '1/K'} * (T - T_ref)) / v_t;
    I_1 = I_01 * (T / T_ref)^3 * exp(x);
    I_2 = I_02 * (T / T_ref)^1.5 * exp(x / 2);
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    supply = v * i;
end

equations
    assert(I_ph > {0, 'A'} && I_01 > {0, 'A'} && I_02 >= {0, 'A'}, 'I_ph and I_01 must be greater than 0 A and I_02 0 A or more');
    assert(n_1 > 0 && n_2 > 0 && E_g > {0, 'V'}, 'n_1, n_2 and E_g must be greater than 0');
    assert(R_s >= {0, 'Ohm'} && R_sh > {0, 'Ohm'}, 'R_s must be 0 Ohm or more and R_sh greater than 0 Ohm');
    assert(dark > 0 && dark <= 1, 'dark must be above 0 and at most 1');
    assert(area > {0, 'm^2'} && absorptance > 0 && absorptance <= 1, 'area must be greater than 0 m^2, and absorptance above 0 and at most 1');
    assert(E_ref > {0, 'W/m^2'} && T_ref > {0, 'K'}, 'E_ref and T_ref must be greater than 0');
    assert(series > 0 && parallel > 0, 'series and parallel must be greater than 0');
    assert(E >= {-1e-3, 'W/m^2'}, 'E must be 0 W/m^2 or more');
    assert(T > {0, 'K'}, 'the temperature must be greater than 0 K');
    v / series == u - R_s * j;
    j == g * (I_ph + alpha * (T - T_ref)) - I_1 * (energy.solar.growth(u / (n_1 * v_t)) - 1) ...
        - I_2 * (energy.solar.growth(u / (n_2 * v_t)) - 1) - (dark + (1 - dark) * g) * u / R_sh;
    power == -v * i;
    heat == series * parallel * absorptance * area * E - power;
end

if thermal_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    variables
        T = {298.15, 'K'};  % Temperature of the cells
        Q = {0, 'W'};       % Heat flow out of H
    end
    branches
        Q : * -> H.Q;
    end
    equations
        T == H.T;
        Q == heat;
    end
else
    inputs
        T = {298.15, 'K'};  % T:left
    end
end

faults
    fault soiled
        % Dirt or shade keeps light away. What the dirt takes up still warms the cells.
        parameters
            share = 0.7;  % Light that is left, as a share
        end
        changes
            g = g * (1 - (1 - share) * severity);
        end
        equations
            assert(share >= 0 && share <= 1, 'share must be between 0 and 1');
        end
    end
    fault open
        % A connection between the cells is broken
        parameters
            resistance = {1e6, 'Ohm'};  % What is left of the way through one cell
        end
        changes
            R_s = resistance;
        end
        equations
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
        end
    end
end
```

## `growth`

Exponential function that goes on as a straight line above 80
Keeps numbers finite while the solver looks for a voltage.

```scape
y = growth(x)
```

## `module`

Solar module
Solar cells in a row, divided into groups with a bypass diode each, as a panel has them. If less light
reaches one group, the current of the others passes through its diode instead of being held back.
p is the positive terminal, and the current i, which counts from p to n, is negative while the module gives away power.

**Assumptions:** those of energy.solar.cell. All cells of a group have the same light, and all groups the
same temperature. The bypass diodes have the temperature of the electrical network.

**Equations:** those of energy.solar.cell for each group, whose light is light(k) E, and
i = I (exp(u/(n\_bypass v\_t)) - 1) with the voltage u behind R\_bypass for each bypass diode.
Energy: stores none. The cells turn light into power and heat; the loss of the bypass diodes, which is not in heat,
is taken from the power of the cells.
With thermal\_port = true, heat flows out of H, whose temperature the cells have; otherwise T is an input.
Limits: a shadow on a single cell counts for its whole group. series and parallel stand for equal modules in the
same light; take energy.solar.array where the light differs.
The default values are typical of a silicon module with 60 cells and 260 W. energy.data\_sheets.solar\_module
finds them from the numbers of a data sheet.

![Parts and connections of `module`](diagrams/energy.solar.module.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `E` | `W/m^2` | E |
| `light` | `1 by 3 array` | Share of E that reaches each group, S |
| `T` | `K` | T |

| Output | Unit | Meaning |
| --- | --- | --- |
| `power` | `W` | Electric power that the module gives away, P |
| `heat` | `W` | Heat that arises in the cells, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `cells` | `60` |  | Number of cells in series in a module |
| `groups` | `3` |  | Number of groups in a module, each with a bypass diode |
| `series` | `1` |  | Number of equal modules in series that this one stands for |
| `parallel` | `1` |  | Number of such rows in parallel |
| `I_ph` | `9.016` | `A` | Current of the light at E\_ref and T\_ref |
| `I_01` | `4.8e-11` | `A` | Saturation current of the first diode at T\_ref |
| `n_1` | `0.95` |  | Emission coefficient of the first diode |
| `I_02` | `0` | `A` | Saturation current of the second diode at T\_ref, 0 A for one diode |
| `n_2` | `2` |  | Emission coefficient of the second diode |
| `R_s` | `5.1` | `mOhm` | Resistance in series of a cell |
| `R_sh` | `2.9` | `Ohm` | Resistance in parallel of a cell at E\_ref |
| `dark` | `0.05` |  | Share of the conductance of R\_sh that is left without light |
| `alpha` | `4.5` | `mA/K` | Change of the current of the light with temperature |
| `E_g` | `1.121` | `V` | Gap of the energy at T\_ref, divided by the charge of an electron |
| `area` | `243` | `cm^2` | Area of a cell |
| `absorptance` | `0.9` |  | Share of the light that a cell takes up |
| `E_ref` | `1000` | `W/m^2` | Light for which the values hold |
| `T_ref` | `298.15` | `K` | Temperature for which the values hold |
| `thermal_port` | `false` | `true or false` | Take the temperature from a thermal port H? |
| `I_s_bypass` | `1e-6` | `A` | Saturation current of a bypass diode |
| `n_bypass` | `1.05` |  | Emission coefficient of a bypass diode |
| `R_bypass` | `5` | `mOhm` | Series resistance of a bypass diode |
| `lights` | `count` |  | Number of values of light |
| `first` | `1` |  | Which of them belongs to the first group |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n through cells and bypass diodes, negative while power is given away |

Equations from `energy.solar.row`:

```scape
branches
    i : p.i -> inner.i;
end

for k = 1:count
    components
        group(k) = energy.solar.cell(series = series * cells / groups, parallel = parallel, I_ph = I_ph, I_01 = I_01, n_1 = n_1, ...
            I_02 = I_02, n_2 = n_2, R_s = R_s, R_sh = R_sh, dark = dark, alpha = alpha, E_g = E_g, area = area, absorptance = absorptance, ...
            E_ref = E_ref, T_ref = T_ref, thermal_port = thermal_port);
        shade(k) = energy.solar.shade(lights = lights, index = first + k - 1);
        bypass(k) = foundation.electrical.elements.exponential_diode(I_s = parallel * I_s_bypass, n_e = series * n_bypass, ...
            R_s = R_bypass * series / parallel);
    end
    connections
        connect(E, shade(k).E);
        connect(light, shade(k).light);
        connect(shade(k).y, group(k).E);
        connect(group(k).p, bypass(k).n);
        connect(group(k).n, bypass(k).p);
    end
end

for k = 1:count - 1
    connections
        connect(group(k).n, group(k + 1).p);
    end
end

connections
    connect(inner, group(1).p);
    connect(group(count).n, n);
end

equations
    assert(cells >= 1 && cells == round(cells), 'cells must be a whole number of 1 or more');
    assert(cells / groups == round(cells / groups), 'groups must be a whole number that divides cells');
    assert(I_s_bypass > {0, 'A'} && n_bypass > 0 && R_bypass > {0, 'Ohm'}, 'I_s_bypass, n_bypass and R_bypass must be greater than 0');
    assert(all(light >= -1e-6), 'light must be 0 or more');
    p.v == inner.v;
    v == p.v - n.v;
    power == sum([group.power]);
    heat == sum([group.heat]);
end

if thermal_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    connections
        connect(H, group.H);
    end
else
    inputs
        T = {298.15, 'K'};  % T:left
    end
    connections
        connect(T, group.T);
    end
end
```

## `nominal_temperature`

Temperature of solar cells in the open air
Estimates how warm the cells of a module are from the temperature of the air and the light, with the nominal
operating temperature of its data sheet.

**Assumptions:** the cells are warmer than the air in proportion to the light. The nominal temperature was measured at
800 W/m^2, 20 degC and a wind of 1 m/s, without a load.

**Equations:** T = T\_air + (T\_nominal - 293.15 K) E/(800 W/m^2).
Energy: exchanges none; it is a signal.
Limits: wind, and the time in which a module becomes warm, some minutes, are left out. For these, give the module a
thermal port with a mass and a resistance.

| Input | Unit | Meaning |
| --- | --- | --- |
| `E` | `W/m^2` | E |
| `T_air` | `K` | Ta |

| Output | Unit | Meaning |
| --- | --- | --- |
| `T` | `K` | T |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `T_nominal` | `318.15` | `K` | Nominal operating temperature of the cells |

Equations:

```scape
equations
    assert(T_nominal > {293.15, 'K'}, 'T_nominal must be above 293.15 K');
    T == T_air + (T_nominal - {293.15, 'K'}) * (E / {800, 'W/m^2'});
end
```
