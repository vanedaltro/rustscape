<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.supplies

## `battery_holder`

Battery holder
Equal cells in series in a holder with springs, as in small devices and robots.

**Assumptions:** those of battery.cells.cell, whose cells are all alike and keep their temperature.
Each cell has two contacts with the resistance R\_contact.

**Equations:** those of battery.cells.cell for cells in series, and a resistance of
2 cells R\_contact. The current i into p charges the cells.
Energy: that of the cells, which store the charge, and of the contacts, which make heat.
Limits: nothing protects the cells from being emptied; the cell only warns.
The default values are typical of two cells of 18 mm by 65 mm with 2.5 A\*hr.

![Parts and connections of `battery_holder`](diagrams/electronics.supplies.battery_holder.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `level` |  | State of charge, soc |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `cells` | `2` |  | Number of cells in series |
| `capacity` | `2.5` | `A*hr` | Charge of a full cell |
| `soc_start` | `0.9` |  | State of charge at the start |
| `resistance_factor` | `1.5` |  | Resistance of a cell relative to the default of battery.cells.cell |
| `R_contact` | `20` | `mOhm` | Resistance of each contact |

| Part | Component | Meaning |
| --- | --- | --- |
| `row` | `battery.cells.cell` | at(1, 1) |
| `springs` | `foundation.electrical.elements.resistor` | at(2, 1) |

Equations:

```scape
connections
    connect(p, springs.p);
    connect(springs.n, row.p);
    connect(row.n, n);
    connect(row.level, level);
end

equations
    assert(cells >= 1 && cells == round(cells), 'cells must be a whole number of 1 or more');
    assert(soc_start >= 0 && soc_start <= 1, 'soc_start must be between 0 and 1');
    assert(R_contact >= {0, 'Ohm'}, 'R_contact must be 0 Ohm or more');
end
```

## `voltage_regulator`

Voltage regulator with drop-out
A linear regulator: it holds o above n at V\_set as long as the voltage of p is high enough,
and turns the rest into heat.

**Assumptions:** the output follows load and supply at once. Without load it does not take current
from the output beyond what R\_back lets through.

**Equations:** for a current i out of o, v\_o = min(V\_set - R\_out i, v\_in - R\_drop i) with
R\_drop = V\_drop/I\_rated. Above I\_limit, v\_o falls by V\_set within another tenth of
I\_limit. A current back into o flows to n through R\_back. The current into p is i plus
I\_quiet, which is in proportion to v\_in below V\_set.
Energy: stores none; heat = v\_in i\_p - v\_o i.
Limits: there is no switch for too high temperature, and v\_in must not be negative.
The default values are typical of a regulator for 5 V and 0.8 A.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `p` | `foundation.electrical.electrical` | in |
| `n` | `foundation.electrical.electrical` | gnd |
| `o` | `foundation.electrical.electrical` | out |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `V_set` | `5` | `V` | Voltage of the output |
| `V_drop` | `1.1` | `V` | Smallest difference between input and output at I\_rated |
| `I_rated` | `0.8` | `A` | Current at which V\_drop was measured |
| `I_limit` | `1` | `A` | Current from which on the output is limited |
| `I_quiet` | `5` | `mA` | Current that the regulator needs itself |
| `R_out` | `10` | `mOhm` | Fall of the output for each ampere |
| `R_back` | `5` | `kOhm` | Resistance for a current back into the output |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `i` | `0` | `A` | Current out of o |
| `i_p` | `0` | `A` | Current into p |
| `i_n` | `0` | `A` | Current out of n |
| `v_in` | `0` | `V` | Voltage of p above n |
| `v_o` | `0` | `V` | Voltage of o above n |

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
    i : * -> o.i;
    i_p : p.i -> *;
    i_n : * -> n.i;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = v_in * i_p - v_o * i;
end

equations
    assert(V_set > {0, 'V'}, 'V_set must be greater than 0 V');
    assert(V_drop > {0, 'V'} && I_rated > {0, 'A'}, 'V_drop and I_rated must be greater than 0');
    assert(I_limit >= I_rated, 'I_limit must be I_rated or more');
    assert(I_quiet >= {0, 'A'}, 'I_quiet must be 0 A or more');
    assert(R_out >= {0, 'Ohm'} && R_back > {0, 'Ohm'}, 'R_out must be 0 Ohm or more and R_back greater than 0 Ohm');
    assert(v_in > {-0.1, 'V'}, 'the voltage of p above n must not be negative');
    v_in == p.v - n.v;
    v_o == o.v - n.v;
    if i < {0, 'A'}
        v_o == min(V_set, v_in) - R_back * i;
    else
        v_o == min(V_set - R_out * i, v_in - V_drop / I_rated * i) ...
            - (if i > I_limit, 10 * V_set / I_limit * (i - I_limit) else {0, 'V'} end);
    end
    i_p == max(i, {0, 'A'}) + I_quiet * min(max(v_in / V_set, 0), 1);
    i_p == i + i_n;
    heat == warmth;
end
```
