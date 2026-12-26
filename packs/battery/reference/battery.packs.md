<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# battery.packs

## `module`

Battery module
Groups of cells in parallel, with the groups in series. Each cell is computed for
itself, so cells may differ in capacity, resistance and charge.

**Assumptions:** the cells of a group are joined without resistance; a resistance for the
joints is in series with all groups. Each cell warms up for itself, gives
heat to the port H through cooling\_resistance, and exchanges heat with the cell in the same
place of the next group through neighbour\_resistance.
The cells are numbered group by group, beginning at n.

**Equations:** those of the cells. If balancing is true, a resistor at each group takes
charge from it as long as its voltage is too far above that of the lowest group.
Energy: stores that of the cells, and makes heat, which flows out at H.
Limits: the module does not protect its cells. lowest and highest show the voltages of the
weakest and the strongest group, for a control outside. The time to build a module grows with the square of the number of cells;
more than 1000 are refused. battery.cells.cell with series and parallel stands for any number of equal cells.

![Parts and connections of `module`](diagrams/battery.packs.module.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `reference` | `V` | Voltage of the lowest group anywhere, ref |

| Output | Unit | Meaning |
| --- | --- | --- |
| `lowest` | `V` | Voltage of the lowest group, low |
| `highest` | `V` | Voltage of the highest group, high |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `series` | `4` |  | Groups in series |
| `parallel` | `2` |  | Cells in each group |
| `capacity` | `5` | `A*hr` | Charge of a new cell |
| `capacity_factors` | `ones(1, series * parallel)` | `1 by 8 array` | Capacity of each cell relative to capacity |
| `resistance_factors` | `ones(1, series * parallel)` | `1 by 8 array` | Resistance of each cell relative to that of the tables |
| `soc_start` | `ones(1, series * parallel)` | `1 by 8 array` | State of charge of each cell at the start |
| `soc_points` | `[0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1]` | `1 by 12 array` | States of charge of the tables |
| `T_points` | `[263.15, 283.15, 298.15, 318.15]` | `1 by 4 array K` | Temperatures of the tables |
| `ocv` | `[2.80, 3.20, 3.36, 3.50, 3.57, 3.63, 3.71, 3.83, 3.93, 4.03, 4.09, 4.19]` | `1 by 12 array V` | Voltage without current, at T\_ref |
| `entropy` | `[-0.30, -0.25, -0.20, -0.10, 0, 0.05, 0.05, 0, -0.05, -0.05, -0.05, -0.05]` | `1 by 12 array mV/K` | Change of the voltage with temperature |
| `R0` | `[ ... 75, 40, 27, 20; ... 68, 37, 25, 19; ... 64, 35, 24, 18; ... 60, 33, 23, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 59, 32, 22, 17; ... 60, 33, 23, 17]` | `12 by 4 array mOhm` | Resistance at once, by soc (rows) and temperature (columns) |
| `R1` | `R0 / 2` | `12 by 4 array mOhm` | Resistance of the fast pair, same order |
| `R2` | `R0 / 2` | `12 by 4 array mOhm` | Resistance of the slow pair, same order |
| `C1` | `1000` | `F` | Capacitor of the fast pair |
| `C2` | `50000` | `F` | Capacitor of the slow pair |
| `v_max` | `4.2` | `V` | Highest voltage of a cell |
| `v_min` | `2.5` | `V` | Lowest voltage of a cell |
| `heat_capacity` | `70` | `J/K` | Heat capacity of each cell |
| `surface_resistance` | `3` | `K/W` | From the inside of a cell to its surface |
| `cycle_life` | `800` |  | Full cycles to 80 % of the capacity, with ageing |
| `calendar_life` | `70000` | `hr` | Time to 80 % of the capacity at 298.15 K, with ageing |
| `T_start` | `298.15` | `K` | Temperature of the cells at the start |
| `joint_resistance` | `1` | `mOhm` | Resistance of all joints together |
| `cooling_resistance` | `3` | `K/W` | From the surface of each cell to H |
| `neighbour_resistance` | `10` | `K/W` | Between neighbours of two groups |
| `ageing` | `false` | `true or false` | Do the cells wear? |
| `balancing` | `false` | `true or false` | Balance the groups with resistors? |
| `bleed_R` | `33` | `Ohm` | Resistor for each group |
| `bleed_start` | `10` | `mV` | Difference at which balancing starts |
| `bleed_stop` | `3` | `mV` | Difference at which it stops |
| `bleed_time` | `10` | `s` | Shortest time for which a resistor is connected |
| `shared_reference` | `false` | `true or false` | Balance towards the voltage of the input reference? |
| `count` | `checked(series * parallel, series * parallel <= 1000 \|\| series == inf \|\| parallel == inf, ... 'more than 1000 cells would take minutes to build; one battery.cells.cell with series and parallel stands for any number of equal ones')` |  | Number of cells |
| `rows` | `if count > 0, series else 0 end` |  | Groups in series that are built |

| Part | Component | Meaning |
| --- | --- | --- |
| `joints` | `foundation.electrical.elements.resistor` |  |
| `compare` | [`battery.balancing.extremes`](battery.balancing.md#extremes) |  |

Equations:

```scape
for k = 1:count
    components
        cell(k) = battery.cells.cell(thermal_port = true, ageing = ageing, ...
            capacity = capacity * capacity_factors(k), ...
            resistance_factor = resistance_factors(k), ...
            soc_points = soc_points, T_points = T_points, ocv = ocv, entropy = entropy, ...
            R0 = R0, R1 = R1, R2 = R2, C1 = C1, C2 = C2, v_max = v_max, v_min = v_min, ...
            heat_capacity = heat_capacity, surface_resistance = surface_resistance, ...
            cycle_life = cycle_life, calendar_life = calendar_life, ...
            soc.value = soc_start(k), T.value = T_start);
        cooling(k) = resistance(resistance = cooling_resistance);
    end
    connections
        connect(cell(k).H, cooling(k).A);
        connect(cooling(k).B, H);
    end
end

for g = 1:rows
    for m = 2:parallel
        connections
            connect(cell((g - 1) * parallel + 1).p, cell((g - 1) * parallel + m).p);
            connect(cell((g - 1) * parallel + 1).n, cell((g - 1) * parallel + m).n);
        end
    end
end

for g = 1:rows - 1
    connections
        connect(cell(g * parallel + 1).n, cell((g - 1) * parallel + 1).p);
    end
    for m = 1:parallel
        components
            neighbour((g - 1) * parallel + m) = resistance(resistance = neighbour_resistance);
        end
        connections
            connect(cell((g - 1) * parallel + m).H, neighbour((g - 1) * parallel + m).A);
            connect(cell(g * parallel + m).H, neighbour((g - 1) * parallel + m).B);
        end
    end
end

connections
    connect(p, joints.p);
    connect(joints.n, cell((series - 1) * parallel + 1).p);
    connect(cell(1).n, n);
    connect([cell(1:parallel:count).cell_v], compare.u);
    connect(compare.lowest, lowest);
    connect(compare.highest, highest);
end

equations
    assert(series >= 1 && series - floor(series) == 0, 'series must be a whole number from 1 on');
    assert(parallel >= 1 && parallel - floor(parallel) == 0, 'parallel must be a whole number from 1 on');
    assert(T_start > {0, 'K'}, 'T_start must be greater than 0 K');
    assert(numel(capacity_factors) == count, 'capacity_factors must have one value for each cell');
    assert(numel(resistance_factors) == count, 'resistance_factors must have one value for each cell');
    assert(numel(soc_start) == count, 'soc_start must have one value for each cell');
end

if balancing
    for g = 1:rows
        components
            bleed(g) = battery.balancing.bleed_resistor(R = bleed_R, start = bleed_start, stop = bleed_stop, ...
                least_on = bleed_time, ...
                thermal_port = true);
        end
        connections
            connect(cell((g - 1) * parallel + 1).p, bleed(g).p);
            connect(cell((g - 1) * parallel + 1).n, bleed(g).n);
            connect(bleed(g).H, H);
        end
    end
    if shared_reference
        inputs
            reference = {0, 'V'};  % Voltage of the lowest group anywhere, ref:left
        end
        connections
            connect(reference, bleed.lowest);
        end
    else
        connections
            connect(compare.lowest, bleed.lowest);
        end
    end
end
```

## `pack`

Battery pack
Modules in series, each on a plate that a coolant keeps at its temperature.

**Assumptions:** those of module. The modules are joined without resistance other than that of
their joints. Each plate has one temperature, and the port H is the coolant.
The cells are numbered module by module, and in a module group by group, beginning
at n.

**Equations:** those of the modules, and plate\_capacity \* der(T) = heat of the module -
(T - H.T)/plate\_resistance for each plate. With balancing, all modules are led to the voltage
of the lowest group of the whole pack.
Energy: stores that of the cells, and makes heat, which flows out at H.
Limits: the pack does not protect its cells. For a pack of equal cells with one
temperature, cell with series and parallel is much faster. More than 1000 cells are refused, because the time to build a pack
grows with the square of their number.

![Parts and connections of `pack`](diagrams/battery.packs.pack.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `lowest` | `V` | Voltage of the lowest group, low |
| `highest` | `V` | Voltage of the highest group, high |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `modules` | `2` |  | Modules in series |
| `series` | `4` |  | Groups in series in each module |
| `parallel` | `2` |  | Cells in each group |
| `capacity` | `5` | `A*hr` | Charge of a new cell |
| `capacity_factors` | `ones(1, modules * series * parallel)` | `1 by 16 array` | Capacity of each cell relative to capacity |
| `resistance_factors` | `ones(1, modules * series * parallel)` | `1 by 16 array` | Resistance of each cell relative to that of the tables |
| `soc_start` | `ones(1, modules * series * parallel)` | `1 by 16 array` | State of charge of each cell at the start |
| `soc_points` | `[0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1]` | `1 by 12 array` | States of charge of the tables |
| `T_points` | `[263.15, 283.15, 298.15, 318.15]` | `1 by 4 array K` | Temperatures of the tables |
| `ocv` | `[2.80, 3.20, 3.36, 3.50, 3.57, 3.63, 3.71, 3.83, 3.93, 4.03, 4.09, 4.19]` | `1 by 12 array V` | Voltage without current, at T\_ref |
| `entropy` | `[-0.30, -0.25, -0.20, -0.10, 0, 0.05, 0.05, 0, -0.05, -0.05, -0.05, -0.05]` | `1 by 12 array mV/K` | Change of the voltage with temperature |
| `R0` | `[ ... 75, 40, 27, 20; ... 68, 37, 25, 19; ... 64, 35, 24, 18; ... 60, 33, 23, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 58, 32, 22, 17; ... 59, 32, 22, 17; ... 60, 33, 23, 17]` | `12 by 4 array mOhm` | Resistance at once, by soc (rows) and temperature (columns) |
| `R1` | `R0 / 2` | `12 by 4 array mOhm` | Resistance of the fast pair, same order |
| `R2` | `R0 / 2` | `12 by 4 array mOhm` | Resistance of the slow pair, same order |
| `C1` | `1000` | `F` | Capacitor of the fast pair |
| `C2` | `50000` | `F` | Capacitor of the slow pair |
| `v_max` | `4.2` | `V` | Highest voltage of a cell |
| `v_min` | `2.5` | `V` | Lowest voltage of a cell |
| `heat_capacity` | `70` | `J/K` | Heat capacity of each cell |
| `surface_resistance` | `3` | `K/W` | From the inside of a cell to its surface |
| `cycle_life` | `800` |  | Full cycles to 80 % of the capacity, with ageing |
| `calendar_life` | `70000` | `hr` | Time to 80 % of the capacity at 298.15 K, with ageing |
| `T_start` | `298.15` | `K` | Temperature of the cells at the start |
| `joint_resistance` | `1` | `mOhm` | Resistance of the joints of each module |
| `cooling_resistance` | `3` | `K/W` | From the surface of each cell to the plate of its module |
| `neighbour_resistance` | `10` | `K/W` | Between neighbours of two groups |
| `ageing` | `false` | `true or false` | Do the cells wear? |
| `balancing` | `false` | `true or false` | Balance the groups with resistors? |
| `bleed_R` | `33` | `Ohm` | Resistor for each group |
| `bleed_start` | `10` | `mV` | Difference at which balancing starts |
| `bleed_stop` | `3` | `mV` | Difference at which it stops |
| `bleed_time` | `10` | `s` | Shortest time for which a resistor is connected |
| `plate_capacity` | `500` | `J/K` | Heat capacity of the plate of each module |
| `plate_resistance` | `0.2` | `K/W` | From each plate to the coolant |
| `count` | `series * parallel` |  | Number of cells in each module |
| `length` | `checked(modules, modules * series * parallel <= 1000 \|\| modules == inf \|\| series == inf \|\| parallel == inf, ... 'more than 1000 cells would take minutes to build; one battery.cells.cell with series and parallel stands for any number of equal ones')` |  | Number of modules |

| Part | Component | Meaning |
| --- | --- | --- |
| `compare` | [`battery.balancing.extremes`](battery.balancing.md#extremes) |  |

Equations:

```scape
for k = 1:length
    components
        part(k) = battery.packs.module(series = series, parallel = parallel, shared_reference = true, ...
            capacity_factors = capacity_factors((k - 1) * count + 1:k * count), ...
            resistance_factors = resistance_factors((k - 1) * count + 1:k * count), ...
            soc_start = soc_start((k - 1) * count + 1:k * count), ...
            capacity = capacity, soc_points = soc_points, T_points = T_points, ocv = ocv, ...
            entropy = entropy, R0 = R0, R1 = R1, R2 = R2, C1 = C1, C2 = C2, v_max = v_max, ...
            v_min = v_min, heat_capacity = heat_capacity, surface_resistance = surface_resistance, ...
            cycle_life = cycle_life, calendar_life = calendar_life, T_start = T_start, ...
            joint_resistance = joint_resistance, cooling_resistance = cooling_resistance, ...
            neighbour_resistance = neighbour_resistance, ageing = ageing, balancing = balancing, ...
            bleed_R = bleed_R, bleed_start = bleed_start, bleed_stop = bleed_stop, ...
            bleed_time = bleed_time);
        plate(k) = foundation.thermal.elements.mass(mass = {1, 'kg'}, sp_heat = plate_capacity / {1, 'kg'}, T.value = T_start);
        wall(k) = foundation.thermal.elements.resistance(resistance = plate_resistance);
    end
    connections
        connect(part(k).H, plate(k).M, wall(k).A);
        connect(wall(k).B, H);
    end
end

for k = 1:length - 1
    connections
        connect(part(k + 1).n, part(k).p);
    end
end

if balancing
    connections
        connect(compare.lowest, part.reference);
    end
end

connections
    connect(p, part(modules).p);
    connect(part(1).n, n);
    connect([part.lowest, part.highest], compare.u);
    connect(compare.lowest, lowest);
    connect(compare.highest, highest);
end

equations
    assert(modules >= 1 && modules - floor(modules) == 0, 'modules must be a whole number from 1 on');
    assert(numel(capacity_factors) == modules * count, 'capacity_factors must have one value for each cell');
    assert(numel(resistance_factors) == modules * count, 'resistance_factors must have one value for each cell');
    assert(numel(soc_start) == modules * count, 'soc_start must have one value for each cell');
end
```
