<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# battery.cells

## `area_below`

Integral of a table
The area below the straight lines between the values, from the first point to x.
Beyond both ends the first and the last line go on if outside is 1, and the values
stay if it is 0. The points rise or fall all the way.

```scape
a = area_below(points, values, outside, x)
```

## `cell`

Battery cell
An equivalent circuit with tables: a voltage source that follows the charge, a
resistance and two pairs of a resistor and a capacitor, which show how the
voltage settles after a change of the current. The defaults are typical of a
cylindrical cell of 5 A\*hr with a nickel-rich cathode and graphite, and are not
those of a product.

**Assumptions:** the state of the cell is its state of charge; the voltage has no hysteresis, the
whole cell has one temperature T, and charging has the same resistances as
discharging.

**Equations:** a positive current i enters at p and charges the cell. The state of
charge follows health \* capacity \* der(soc) = i, and charge = soc \* health \* capacity. The voltage is
v = ocv(soc) + entropy(soc) \* (T - T\_ref) + R0 \* i + v1 + v2 with
i = C1 \* der(v1) + v1/R1 and the same for v2. R0, R1 and R2 depend on soc and T.
Ageing: if ageing is true, health falls from 1 by 20 % after cycle\_life full
cycles of charge, with the power cycle\_exponent of their number, and by another 20 %
after calendar\_life at T\_ref, with the power calendar\_exponent of the time. At
other temperatures the calendar runs faster by
exp(activation \* (1/T\_ref - 1/T)). Each per cent of lost capacity raises
all resistances by resistance\_rise per cent. The part of
the charge that was in the lost capacity is lost too, so wear alone does not change soc.
Heat: R0 \* i^2 + v1^2/R1 + v2^2/R2 + T \* entropy \* i. If thermal\_port is true, it warms up the
cell, which gives it to the port H through surface\_resistance; otherwise the
temperature is fixed.
Energy: stores the work ocv \* i and that of the capacitors, and makes heat of the rest.
Limits: outside its voltages the cell only warns. Beyond a soc of 0 and 1 the
voltage goes on in a straight line. The depth of the cycles and the current have no
influence of their own on the wear.
With series and parallel, one cell stands for many equal ones: v, i, heat and the
heat capacity are then those of all of them, and the parameters those of one.

![Parts and connections of `cell`](diagrams/battery.cells.cell.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `level` |  | State of charge, soc |
| `heat` | `W` | Heat that arises in the cell, heat |
| `cell_v` | `V` | Voltage of one cell, vc |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `capacity` | `5` | `A*hr` | Charge of a new cell between a soc of 0 and 1 |
| `soc_points` | `[0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1]` | `1 by 12 array` | States of charge of the tables |
| `T_points` | `[263.15, 283.15, 298.15, 318.15]` | `1 by 4 array K` | Temperatures of the tables |
| `ocv` | `[2.80, 3.20, 3.36, 3.50, 3.57, 3.63, 3.71, 3.83, 3.93, 4.03, 4.09, 4.19]` | `1 by 12 array V` | Voltage without current, at T\_ref |
| `entropy` | `[-0.30, -0.25, -0.20, -0.10, 0, 0.05, 0.05, 0, -0.05, -0.05, -0.05, -0.05]` | `1 by 12 array mV/K` | Change of the voltage with temperature |
| `R0` | `[ ... 75, 40, 27, 20; ... 68, 37, 25, 19; ... 64, 35, 24, 18; ... 60, 33, 23, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 59, 32, 22, 17; ... 60, 33, 23, 17]` | `12 by 4 array mOhm` | Resistance at once, by soc (rows) and temperature (columns) |
| `R1` | `R0 / 2` | `12 by 4 array mOhm` | Resistance of the fast pair, same order |
| `R2` | `R0 / 2` | `12 by 4 array mOhm` | Resistance of the slow pair, same order |
| `resistance_factor` | `1` |  | Factor for all three resistances of this cell |
| `C1` | `1000` | `F` | Capacitor of the fast pair |
| `C2` | `50000` | `F` | Capacitor of the slow pair |
| `v_max` | `4.2` | `V` | Highest voltage of a cell |
| `v_min` | `2.5` | `V` | Lowest voltage of a cell |
| `T_ref` | `298.15` | `K` | Temperature for ocv and calendar\_life |
| `series` | `1` |  | Number of equal cells in series that this one stands for |
| `parallel` | `1` |  | Number of such rows in parallel |
| `thermal_port` | `false` | `true or false` | Does the cell warm up, with a thermal port H? |
| `ageing` | `false` | `true or false` | Does the cell wear? |
| `T_fixed` | `298.15` | `K` | Temperature without a thermal port |
| `heat_capacity` | `70` | `J/K` | Heat capacity of a cell, with a thermal port |
| `surface_resistance` | `3` | `K/W` | From the inside of a cell to H |
| `cycle_life` | `800` |  | Full cycles to 80 % of the capacity |
| `cycle_exponent` | `1` |  | Power of the number of cycles |
| `calendar_life` | `70000` | `hr` | Time to 80 % of the capacity at T\_ref |
| `calendar_exponent` | `0.5` |  | Power of the time |
| `activation` | `6000` | `K` | Activation energy of the calendar divided by the gas constant |
| `resistance_rise` | `3` |  | Rise of the resistances relative to the lost capacity |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `soc` | `1` |  | State of charge |
| `charge` | `capacity` | `A*hr` | Charge in one cell |
| `T` | `T_fixed` | `K` | Temperature |
| `health` | `1` |  | Capacity relative to that of a new cell |

| Part | Component | Meaning |
| --- | --- | --- |
| `store` | `battery.cells.charge_store` |  |
| `ohmic` | `battery.cells.table_resistor` |  |
| `fast` | `battery.cells.table_pair` |  |
| `slow` | `battery.cells.table_pair` |  |
| `wear` | `battery.cells.wear` |  |
| `body` | `battery.cells.warm_body` |  |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `aged` |  |  | The resistances have grown. An inner short circuit is a fault of its part store. |
| `aged.factor` | `2` |  | Resistances relative to those before |

Equations:

```scape
connections
    connect(p, ohmic.p);
    connect(ohmic.n, fast.p);
    connect(fast.n, slow.p);
    connect(slow.n, store.p);
    connect(store.n, n);
    connect(store.level, ohmic.level, fast.level, slow.level);
    connect(store.current, wear.current);
    connect(wear.capacity_left, store.health);
    connect(wear.growth, ohmic.growth, fast.growth, slow.growth);
    connect(body.T, store.T, ohmic.T, fast.T, slow.T, wear.T);
end

if thermal_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    connections
        connect(store.H, ohmic.H, fast.H, slow.H, body.W);
        connect(body.H, H);
    end
end

equations
    assert(series >= 1 && series == round(series) && parallel >= 1 && parallel == round(parallel), 'series and parallel must be whole numbers of 1 or more');
    assert(T_ref > {0, 'K'} && T_fixed > {0, 'K'}, 'T_ref and T_fixed must be greater than 0 K');
    assert(v_max > v_min, 'v_max must be greater than v_min');
    assert(cell_v <= v_max + {1, 'mV'}, 'the cell is above its highest voltage', Action = simscape.enum.assert.action.warn);
    assert(cell_v >= v_min - {1, 'mV'}, 'the cell is below its lowest voltage', Action = simscape.enum.assert.action.warn);
    v == p.v - n.v;
    cell_v == v / series;
    level == soc;
    soc == store.soc;
    charge == store.charge;
    T == body.T;
    health == wear.capacity_left;
    heat == store.heat + ohmic.heat + fast.heat + slow.heat;
end

faults
    fault aged
        % The resistances have grown. An inner short circuit is a fault of its part store.
        parameters
            factor = 2;  % Resistances relative to those before
        end
        changes
            resistance_factor = resistance_factor * (1 + (factor - 1) * severity);
        end
        equations
            assert(factor > 0, 'factor must be greater than 0');
        end
    end
end
```

## `fade`

Wear relative to that at the end of life
The power law (x/life)^exponent, moved by a small amount so that its slope at
x = 0 is not infinite. It is 0 at x = 0 and exactly 1 at x = life.

```scape
share = fade(x, life, exponent, small)
```

## `lfp_cell`

Battery cell with iron phosphate
The same as cell, with defaults that are typical of a cylindrical cell of
2.5 A\*hr with a cathode of lithium iron phosphate: a flat voltage, a small
resistance and a long life. They are not those of a product.

![Parts and connections of `lfp_cell`](diagrams/battery.cells.lfp_cell.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `level` |  | State of charge, soc |
| `heat` | `W` | Heat that arises in the cell, heat |
| `cell_v` | `V` | Voltage of one cell, vc |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `capacity` | `2.5` | `A*hr` | Charge of a new cell between a soc of 0 and 1 |
| `soc_points` | `[0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1]` | `1 by 12 array` | States of charge of the tables |
| `T_points` | `[263.15, 283.15, 298.15, 318.15]` | `1 by 4 array K` | Temperatures of the tables |
| `ocv` | `[2.50, 3.10, 3.20, 3.25, 3.28, 3.29, 3.29, 3.30, 3.32, 3.33, 3.33, 3.45]` | `1 by 12 array V` | Voltage without current, at T\_ref |
| `entropy` | `[-0.40, -0.35, -0.25, -0.10, 0, 0.05, 0.05, 0.10, 0.05, 0, 0, 0]` | `1 by 12 array mV/K` | Change of the voltage with temperature |
| `R0` | `repmat([50, 24, 14, 10], 12, 1)` | `12 by 4 array mOhm` | Resistance at once, by soc (rows) and temperature (columns) |
| `R1` | `R0 / 2` | `12 by 4 array mOhm` | Resistance of the fast pair, same order |
| `R2` | `R0 / 2` | `12 by 4 array mOhm` | Resistance of the slow pair, same order |
| `resistance_factor` | `1` |  | Factor for all three resistances of this cell |
| `C1` | `1000` | `F` | Capacitor of the fast pair |
| `C2` | `50000` | `F` | Capacitor of the slow pair |
| `v_max` | `3.6` | `V` | Highest voltage of a cell |
| `v_min` | `2.0` | `V` | Lowest voltage of a cell |
| `T_ref` | `298.15` | `K` | Temperature for ocv and calendar\_life |
| `series` | `1` |  | Number of equal cells in series that this one stands for |
| `parallel` | `1` |  | Number of such rows in parallel |
| `thermal_port` | `false` | `true or false` | Does the cell warm up, with a thermal port H? |
| `ageing` | `false` | `true or false` | Does the cell wear? |
| `T_fixed` | `298.15` | `K` | Temperature without a thermal port |
| `heat_capacity` | `75` | `J/K` | Heat capacity of a cell, with a thermal port |
| `surface_resistance` | `3` | `K/W` | From the inside of a cell to H |
| `cycle_life` | `3000` |  | Full cycles to 80 % of the capacity |
| `cycle_exponent` | `1` |  | Power of the number of cycles |
| `calendar_life` | `70000` | `hr` | Time to 80 % of the capacity at T\_ref |
| `calendar_exponent` | `0.5` |  | Power of the time |
| `activation` | `6000` | `K` | Activation energy of the calendar divided by the gas constant |
| `resistance_rise` | `3` |  | Rise of the resistances relative to the lost capacity |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `soc` | `1` |  | State of charge |
| `charge` | `capacity` | `A*hr` | Charge in one cell |
| `T` | `T_fixed` | `K` | Temperature |
| `health` | `1` |  | Capacity relative to that of a new cell |

| Part | Component | Meaning |
| --- | --- | --- |
| `store` | `battery.cells.charge_store` |  |
| `ohmic` | `battery.cells.table_resistor` |  |
| `fast` | `battery.cells.table_pair` |  |
| `slow` | `battery.cells.table_pair` |  |
| `wear` | `battery.cells.wear` |  |
| `body` | `battery.cells.warm_body` |  |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `aged` |  |  | The resistances have grown. An inner short circuit is a fault of its part store. |
| `aged.factor` | `2` |  | Resistances relative to those before |

Equations from [`battery.cells.cell`](battery.cells.md#cell):

```scape
connections
    connect(p, ohmic.p);
    connect(ohmic.n, fast.p);
    connect(fast.n, slow.p);
    connect(slow.n, store.p);
    connect(store.n, n);
    connect(store.level, ohmic.level, fast.level, slow.level);
    connect(store.current, wear.current);
    connect(wear.capacity_left, store.health);
    connect(wear.growth, ohmic.growth, fast.growth, slow.growth);
    connect(body.T, store.T, ohmic.T, fast.T, slow.T, wear.T);
end

if thermal_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    connections
        connect(store.H, ohmic.H, fast.H, slow.H, body.W);
        connect(body.H, H);
    end
end

equations
    assert(series >= 1 && series == round(series) && parallel >= 1 && parallel == round(parallel), 'series and parallel must be whole numbers of 1 or more');
    assert(T_ref > {0, 'K'} && T_fixed > {0, 'K'}, 'T_ref and T_fixed must be greater than 0 K');
    assert(v_max > v_min, 'v_max must be greater than v_min');
    assert(cell_v <= v_max + {1, 'mV'}, 'the cell is above its highest voltage', Action = simscape.enum.assert.action.warn);
    assert(cell_v >= v_min - {1, 'mV'}, 'the cell is below its lowest voltage', Action = simscape.enum.assert.action.warn);
    v == p.v - n.v;
    cell_v == v / series;
    level == soc;
    soc == store.soc;
    charge == store.charge;
    T == body.T;
    health == wear.capacity_left;
    heat == store.heat + ohmic.heat + fast.heat + slow.heat;
end

faults
    fault aged
        % The resistances have grown. An inner short circuit is a fault of its part store.
        parameters
            factor = 2;  % Resistances relative to those before
        end
        changes
            resistance_factor = resistance_factor * (1 + (factor - 1) * severity);
        end
        equations
            assert(factor > 0, 'factor must be greater than 0');
        end
    end
end
```
