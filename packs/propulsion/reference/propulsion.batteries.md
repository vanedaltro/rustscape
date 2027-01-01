<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# propulsion.batteries

## `empty_level`

State of charge at which a voltage is reached
volts are the values at points, with straight lines between them, and have to rise with
the points. The result stays between the first and the last point.

```scape
level = empty_level(points, volts, lowest)
```

## `polymer_cell`

Lithium polymer cell for high currents
A flat cell in a pouch, as electric aircraft carry it, or a battery of equal ones. It is
filled from its capacity and from the largest current, which discharge\_rate gives as a multiple
of the capacity. Resistance, mass and cooling follow from these two if nothing better is known.

**Assumptions:** all cells are equal and have one temperature; the voltage has no hysteresis, and
charging has the same resistances as discharging. The resistance is a product of one
curve over the state of charge and one over the temperature. The leads have a constant resistance, and
their heat goes into the air without warming the cells.

**Equations:** those of battery.cells.cell, with R0 : R1 : R2 = at\_once : fast\_share : the rest and
R0 + R1 + R2 = resistance \* resistance\_factors(soc) \* r(T), where
r(T) = steady\_share + (1 - steady\_share) \* exp(activation \* (1/T - 1/298.15 K)) is a table
with a point each 5 K from 248.15 K to 348.15 K and stays constant outside. Each pair settles with
its time constant at 298.15 K, resistance\_factors = 1 and growth = 1, faster when the cell is warm and
more slowly when its resistance has grown.
With I as the current out of the battery, v = series \* cell\_v - lead\_resistance \* I.
The temperature follows N \* specific\_heat \* mass \* der(T) = heat of the cells - (T - H.T)/cooling\_resistance
for N = series \* parallel cells. The output heat also has the loss of the leads, lead\_resistance \* I^2, which neither
warms the cells nor reaches H. H is the air around the battery.
Charge: usable is the charge that is left until a cell reaches v\_min, if current and temperature
stay as they are and the slow parts have settled.
Energy: stores that of the cells. All other energy leaves as heat: that of the cells through H,
and that of the leads at once.
Limits: the cell only warns below v\_min, above v\_max, above the largest current and above T\_max. It
neither switches off nor is damaged. An empty cell goes on too: below a soc of 0 its voltage falls in a straight line, by 0.1 V
for each hundredth of the charge with the default table, and even below zero. Such numbers have no meaning, and the run warns
once soc is below 0. Only currents out of the battery are compared with the largest one.
Defaults: typical values of our own, not those of a product. The voltage falls by 0.4 V at the largest
current, 150 W\*hr weigh 1 kg at 3.7 V, and the air takes 30 W/(m^2\*K) from the surface of a block
with 2 kg/l, as in a slow flow.
Neglected: that the resistance of real cells is larger at small currents, swelling, differences of temperature within the battery, gas and fire, and wear.
Measurements: with values from three discharges of one cell, it predicted those with 2 and 9.1 times the capacity, from 26.5 degC,
with a mean error of 5 mV and 14 mV. Cold cells, charging and the default values were not compared. For that cell, much longer time constants
and more than twice the default resistance were found.

![Parts and connections of `polymer_cell`](diagrams/propulsion.batteries.polymer_cell.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `soc` |  | State of charge, soc |
| `cell_v` | `V` | Voltage of one cell, vc |
| `current` | `A` | Current out of the battery, i |
| `T` | `K` | Temperature, T |
| `heat` | `W` | Heat in all cells and the leads, heat |
| `usable` | `A*hr` | Charge of the battery that is left until v\_min at this current, left |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `capacity` | `5` | `A*hr` | Charge of a cell between a soc of 0 and 1 |
| `discharge_rate` | `30` |  | Largest current out of a cell, as a multiple of its capacity in one hour |
| `series` | `1` |  | Cells in series |
| `parallel` | `1` |  | Such rows in parallel |
| `resistance` | `{0.4, 'V'} / (discharge_rate * capacity / {1, 'hr'})` | `kg*m^2*s^-3*A^-2` | Resistance of a cell after a long time, at 25 degC and half full |
| `at_once` | `0.6` |  | Share of the resistance that acts at once |
| `fast_share` | `0.2` |  | Share of the fast pair; the slow pair has the rest |
| `fast_time` | `3` | `s` | Time constant of the fast pair |
| `slow_time` | `40` | `s` | Time constant of the slow pair |
| `lead_resistance` | `0` | `Ohm` | Resistance of leads and connector of the battery |
| `soc_points` | `[0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1]` | `1 by 12 array` | States of charge of the tables |
| `ocv` | `[3.00, 3.50, 3.65, 3.72, 3.76, 3.80, 3.85, 3.91, 3.98, 4.05, 4.11, 4.19]` | `1 by 12 array V` | Voltage of a cell without current, at 25 degC |
| `entropy` | `[-0.30, -0.25, -0.20, -0.15, -0.10, -0.05, 0, 0, 0, 0, 0, 0]` | `1 by 12 array mV/K` | Change of this voltage with temperature |
| `resistance_factors` | `[2.2, 1.6, 1.3, 1.1, 1, 1, 1, 1, 1, 1, 1, 1]` | `1 by 12 array` | Resistance relative to a cell that is half full |
| `growth` | `1` |  | Resistance relative to that of a new cell |
| `fade` | `1` |  | Capacity relative to capacity, for a cell that has lost some of it |
| `activation` | `3000` | `K` | How fast the resistance falls when warm: activation energy divided by the gas constant |
| `steady_share` | `0.3` |  | Share of the resistance that does not depend on the temperature |
| `v_max` | `4.2` | `V` | Highest voltage of a cell |
| `v_min` | `3.3` | `V` | Lowest voltage of a cell |
| `T_max` | `333.15` | `K` | Highest temperature |
| `soc_start` | `1` |  | State of charge at the start |
| `T_start` | `298.15` | `K` | Temperature at the start |
| `mass` | `capacity * {3.7, 'V'} / {150, 'W*hr/kg'}` | `kg` | Mass of a cell |
| `specific_heat` | `1000` | `J/(kg*K)` | Heat for each kilogram and kelvin |
| `air_side` | `30` | `W/(m^2*K)` | Heat that the air takes from each square metre of the surface, for the default of cooling\_resistance |
| `cooling_resistance` | `1 / (air_side * {0.042, 'm^2'} * (series * parallel * mass / {1, 'kg'})^(2 / 3))` | `kg^-1*m^-2*s^3*K` | From the inside of the whole battery to H |
| `current_max` | `parallel * discharge_rate * capacity / {1, 'hr'}` | `A` | Largest current out of the battery |
| `total_mass` | `series * parallel * mass` | `kg` | Mass of all cells |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |

| Part | Component | Meaning |
| --- | --- | --- |
| `cells` | `battery.cells.cell` | at(1, 1) |
| `leads` | `foundation.electrical.elements.resistor` | at(0, 1) |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `aged` |  |  | All resistances of the cells have grown, as after many flights |
| `aged.factor` | `2` |  | Resistances relative to those before |
| `weak` |  |  | The cells have lost a part of their capacity, and their resistances have grown. The state of charge stays when the fault begins, so the charge in the lost part is gone; its energy counts as lost, but warms up nothing. |
| `weak.left` | `0.8` |  | Share of the capacity that is left |
| `weak.factor` | `1.5` |  | Resistances relative to those before |

Equations:

```scape
connections
    connect(p, leads.p);
    connect(leads.n, cells.p);
    connect(cells.n, n);
    connect(cells.H, H);
end

intermediates(Access = private)
    each = current / parallel;
    now = tablelookup(T_points, over_temperature, T, extrapolation = nearest);
    settled = ocv + entropy * (T - {298.15, 'K'}) - each * resistance * growth * now * resistance_factors;
end

equations
    assert(discharge_rate > 0, 'discharge_rate must be greater than 0');
    assert(resistance > {0, 'Ohm'}, 'resistance must be greater than 0 Ohm');
    assert(growth > 0, 'growth must be greater than 0');
    assert(fade > 0 && fade <= 1, 'fade must be greater than 0 and at most 1');
    assert(at_once > 0 && fast_share > 0 && at_once + fast_share < 1, 'at_once and fast_share must be greater than 0 and leave something for the slow pair');
    assert(fast_time > {0, 's'} && slow_time > {0, 's'}, 'fast_time and slow_time must be greater than 0 s');
    assert(mass > {0, 'kg'} && specific_heat > {0, 'J/(kg*K)'}, 'mass and specific_heat must be greater than 0');
    assert(cooling_resistance > {0, 'K/W'}, 'cooling_resistance must be greater than 0 K/W');
    assert(activation >= {0, 'K'} && steady_share >= 0 && steady_share <= 1, 'activation must be 0 K or more, and steady_share between 0 and 1');
    assert(all(ocv(2:end) > ocv(1:end - 1)), 'ocv must rise with the charge');
    assert(all(resistance_factors(2:end) <= resistance_factors(1:end - 1)), 'resistance_factors must not rise with the charge');
    assert(current <= current_max * (1 + 1e-6), 'the battery gives more than its largest current', Action = simscape.enum.assert.action.warn);
    assert(T <= T_max, 'the battery is hotter than T_max', Action = simscape.enum.assert.action.warn);
    assert(soc >= -1e-6, 'the battery is empty: its charge is below 0, and its voltage has no meaning any more', Action = simscape.enum.assert.action.warn);
    v == p.v - n.v;
    soc == cells.soc;
    cell_v == cells.cell_v;
    current == -leads.i;
    T == cells.T;
    heat == cells.heat + leads.v * leads.i;
    usable == parallel * capacity * fade * max(soc - propulsion.batteries.empty_level(soc_points, settled, v_min), 0);
end

faults
    fault aged
        % All resistances of the cells have grown, as after many flights
        parameters
            factor = 2;  % Resistances relative to those before
        end
        changes
            growth = growth * (1 + (factor - 1) * severity);
        end
        equations
            assert(factor > 0, 'factor must be greater than 0');
        end
    end
    fault weak
        % The cells have lost a part of their capacity, and their resistances have grown. The state of charge stays when the fault begins, so the charge in the
        % lost part is gone; its energy counts as lost, but warms up nothing.
        parameters
            left = 0.8;    % Share of the capacity that is left
            factor = 1.5;  % Resistances relative to those before
        end
        changes
            fade = fade * left;
            growth = growth * factor;
        end
        equations
            assert(left > 0 && left <= 1, 'left must be greater than 0 and at most 1');
            assert(factor > 0, 'factor must be greater than 0');
        end
    end
end
```

## `polymer_pack`

Lithium polymer pack
The same as polymer\_cell, with six cells in series and with leads and a connector. All
cells are equal; separate\_cells computes each for itself.

Assumptions, equations, energy, limits and what is neglected: those of polymer\_cell. It also
goes on with numbers that have no meaning when it is empty, and warns.
Defaults: typical values of our own, not those of a product. 1.5 mOhm are two short leads with a
connector and the joints between the cells.
Measurements: this pack was not compared with a measurement.

![Parts and connections of `polymer_pack`](diagrams/propulsion.batteries.polymer_pack.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `soc` |  | State of charge, soc |
| `cell_v` | `V` | Voltage of one cell, vc |
| `current` | `A` | Current out of the battery, i |
| `T` | `K` | Temperature, T |
| `heat` | `W` | Heat in all cells and the leads, heat |
| `usable` | `A*hr` | Charge of the battery that is left until v\_min at this current, left |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `capacity` | `5` | `A*hr` | Charge of a cell between a soc of 0 and 1 |
| `discharge_rate` | `30` |  | Largest current out of a cell, as a multiple of its capacity in one hour |
| `series` | `6` |  | Cells in series |
| `parallel` | `1` |  | Such rows in parallel |
| `resistance` | `{0.4, 'V'} / (discharge_rate * capacity / {1, 'hr'})` | `kg*m^2*s^-3*A^-2` | Resistance of a cell after a long time, at 25 degC and half full |
| `at_once` | `0.6` |  | Share of the resistance that acts at once |
| `fast_share` | `0.2` |  | Share of the fast pair; the slow pair has the rest |
| `fast_time` | `3` | `s` | Time constant of the fast pair |
| `slow_time` | `40` | `s` | Time constant of the slow pair |
| `lead_resistance` | `1.5` | `mOhm` | Resistance of leads and connector of the battery |
| `soc_points` | `[0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1]` | `1 by 12 array` | States of charge of the tables |
| `ocv` | `[3.00, 3.50, 3.65, 3.72, 3.76, 3.80, 3.85, 3.91, 3.98, 4.05, 4.11, 4.19]` | `1 by 12 array V` | Voltage of a cell without current, at 25 degC |
| `entropy` | `[-0.30, -0.25, -0.20, -0.15, -0.10, -0.05, 0, 0, 0, 0, 0, 0]` | `1 by 12 array mV/K` | Change of this voltage with temperature |
| `resistance_factors` | `[2.2, 1.6, 1.3, 1.1, 1, 1, 1, 1, 1, 1, 1, 1]` | `1 by 12 array` | Resistance relative to a cell that is half full |
| `growth` | `1` |  | Resistance relative to that of a new cell |
| `fade` | `1` |  | Capacity relative to capacity, for a cell that has lost some of it |
| `activation` | `3000` | `K` | How fast the resistance falls when warm: activation energy divided by the gas constant |
| `steady_share` | `0.3` |  | Share of the resistance that does not depend on the temperature |
| `v_max` | `4.2` | `V` | Highest voltage of a cell |
| `v_min` | `3.3` | `V` | Lowest voltage of a cell |
| `T_max` | `333.15` | `K` | Highest temperature |
| `soc_start` | `1` |  | State of charge at the start |
| `T_start` | `298.15` | `K` | Temperature at the start |
| `mass` | `capacity * {3.7, 'V'} / {150, 'W*hr/kg'}` | `kg` | Mass of a cell |
| `specific_heat` | `1000` | `J/(kg*K)` | Heat for each kilogram and kelvin |
| `air_side` | `30` | `W/(m^2*K)` | Heat that the air takes from each square metre of the surface, for the default of cooling\_resistance |
| `cooling_resistance` | `1 / (air_side * {0.042, 'm^2'} * (series * parallel * mass / {1, 'kg'})^(2 / 3))` | `kg^-1*m^-2*s^3*K` | From the inside of the whole battery to H |
| `current_max` | `parallel * discharge_rate * capacity / {1, 'hr'}` | `A` | Largest current out of the battery |
| `total_mass` | `series * parallel * mass` | `kg` | Mass of all cells |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |

| Part | Component | Meaning |
| --- | --- | --- |
| `cells` | `battery.cells.cell` | at(1, 1) |
| `leads` | `foundation.electrical.elements.resistor` | at(0, 1) |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `aged` |  |  | All resistances of the cells have grown, as after many flights |
| `aged.factor` | `2` |  | Resistances relative to those before |
| `weak` |  |  | The cells have lost a part of their capacity, and their resistances have grown. The state of charge stays when the fault begins, so the charge in the lost part is gone; its energy counts as lost, but warms up nothing. |
| `weak.left` | `0.8` |  | Share of the capacity that is left |
| `weak.factor` | `1.5` |  | Resistances relative to those before |

Equations from [`propulsion.batteries.polymer_cell`](propulsion.batteries.md#polymer_cell):

```scape
connections
    connect(p, leads.p);
    connect(leads.n, cells.p);
    connect(cells.n, n);
    connect(cells.H, H);
end

intermediates(Access = private)
    each = current / parallel;
    now = tablelookup(T_points, over_temperature, T, extrapolation = nearest);
    settled = ocv + entropy * (T - {298.15, 'K'}) - each * resistance * growth * now * resistance_factors;
end

equations
    assert(discharge_rate > 0, 'discharge_rate must be greater than 0');
    assert(resistance > {0, 'Ohm'}, 'resistance must be greater than 0 Ohm');
    assert(growth > 0, 'growth must be greater than 0');
    assert(fade > 0 && fade <= 1, 'fade must be greater than 0 and at most 1');
    assert(at_once > 0 && fast_share > 0 && at_once + fast_share < 1, 'at_once and fast_share must be greater than 0 and leave something for the slow pair');
    assert(fast_time > {0, 's'} && slow_time > {0, 's'}, 'fast_time and slow_time must be greater than 0 s');
    assert(mass > {0, 'kg'} && specific_heat > {0, 'J/(kg*K)'}, 'mass and specific_heat must be greater than 0');
    assert(cooling_resistance > {0, 'K/W'}, 'cooling_resistance must be greater than 0 K/W');
    assert(activation >= {0, 'K'} && steady_share >= 0 && steady_share <= 1, 'activation must be 0 K or more, and steady_share between 0 and 1');
    assert(all(ocv(2:end) > ocv(1:end - 1)), 'ocv must rise with the charge');
    assert(all(resistance_factors(2:end) <= resistance_factors(1:end - 1)), 'resistance_factors must not rise with the charge');
    assert(current <= current_max * (1 + 1e-6), 'the battery gives more than its largest current', Action = simscape.enum.assert.action.warn);
    assert(T <= T_max, 'the battery is hotter than T_max', Action = simscape.enum.assert.action.warn);
    assert(soc >= -1e-6, 'the battery is empty: its charge is below 0, and its voltage has no meaning any more', Action = simscape.enum.assert.action.warn);
    v == p.v - n.v;
    soc == cells.soc;
    cell_v == cells.cell_v;
    current == -leads.i;
    T == cells.T;
    heat == cells.heat + leads.v * leads.i;
    usable == parallel * capacity * fade * max(soc - propulsion.batteries.empty_level(soc_points, settled, v_min), 0);
end

faults
    fault aged
        % All resistances of the cells have grown, as after many flights
        parameters
            factor = 2;  % Resistances relative to those before
        end
        changes
            growth = growth * (1 + (factor - 1) * severity);
        end
        equations
            assert(factor > 0, 'factor must be greater than 0');
        end
    end
    fault weak
        % The cells have lost a part of their capacity, and their resistances have grown. The state of charge stays when the fault begins, so the charge in the
        % lost part is gone; its energy counts as lost, but warms up nothing.
        parameters
            left = 0.8;    % Share of the capacity that is left
            factor = 1.5;  % Resistances relative to those before
        end
        changes
            fade = fade * left;
            growth = growth * factor;
        end
        equations
            assert(left > 0 && left <= 1, 'left must be greater than 0 and at most 1');
            assert(factor > 0, 'factor must be greater than 0');
        end
    end
end
```

## `resistance_over_temperature`

Resistance of a cell relative to that at 25 degC
The share steady, such as that of the metal, does not change. The rest follows
exp(activation \* (1/T - 1/298.15 K)), as the movement of ions does.

```scape
r = resistance_over_temperature(T, activation, steady)
```

## `separate_cells`

Lithium polymer pack with a model for each cell
The same battery as polymer\_pack, but its cells may differ in capacity, resistance and charge, and
a single cell can have a fault, as in pack.cell(3).aged. It shows what a weak cell does to the whole.

**Assumptions:** those of polymer\_cell for each cell. The cells of a group in parallel are joined without
resistance. Heat goes from the inside of each cell to its surface, from there to the air, and to the cell in
the same place of the next group. The cells are numbered group by group, beginning at n.

**Equations:** those of polymer\_cell for each cell, with resistance \* cell\_factors(k) and
capacity \* capacity\_factors(k); its time constants stay. The mass and the largest
current are the same for all cells. A cell follows
specific\_heat \* mass \* der(T) = its heat - (T - T\_surface)/inner\_resistance, and from its surface to H
there are N \* cooling\_resistance - inner\_resistance for N = series \* parallel. Equal cells thus behave as
those of polymer\_cell.
Charge: usable is that of the group which reaches v\_min first, if the current of each cell stays as it is.
Energy: stores that of the cells. All other energy leaves as heat: that of the cells through H,
and that of the leads at once.
Limits: each cell warns for itself below v\_min, above v\_max, above its share of the largest current and above
T\_max, and when it is empty. Nothing is switched off, and the voltage of an empty cell goes on below zero, as polymer\_cell says. At most 1000 cells.
Defaults: those of polymer\_cell. Cells of 5 A\*hr have 0.5 K/W inside and 1.5 K/W between them, the
values for flat cells that touch each other.
Neglected: what polymer\_cell neglects, except that the cells can have different temperatures.
Measurements: this pack was not compared with a measurement.

![Parts and connections of `separate_cells`](diagrams/propulsion.batteries.separate_cells.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `soc` |  | State of charge of the emptiest cell, soc |
| `cell_v` | `V` | Voltage of the lowest group, vc |
| `current` | `A` | Current out of the battery, i |
| `T` | `K` | Temperature of the hottest cell, T |
| `heat` | `W` | Heat in all cells and the leads, heat |
| `usable` | `A*hr` | Charge of the battery that is left until v\_min at this current, left |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `series` | `6` |  | Groups in series |
| `parallel` | `1` |  | Cells in each group |
| `capacity` | `5` | `A*hr` | Charge of a cell between a soc of 0 and 1 |
| `discharge_rate` | `30` |  | Largest current out of a cell, as a multiple of its capacity in one hour |
| `resistance` | `{0.4, 'V'} / (discharge_rate * capacity / {1, 'hr'})` | `kg*m^2*s^-3*A^-2` | Resistance of a cell after a long time, at 25 degC and half full |
| `capacity_factors` | `ones(1, series * parallel)` | `1 by 6 array` | Capacity of each cell relative to capacity |
| `cell_factors` | `ones(1, series * parallel)` | `1 by 6 array` | Resistance of each cell relative to resistance |
| `soc_start` | `ones(1, series * parallel)` | `1 by 6 array` | State of charge of each cell at the start |
| `at_once` | `0.6` |  | Share of the resistance that acts at once |
| `fast_share` | `0.2` |  | Share of the fast pair; the slow pair has the rest |
| `fast_time` | `3` | `s` | Time constant of the fast pair |
| `slow_time` | `40` | `s` | Time constant of the slow pair |
| `lead_resistance` | `1.5` | `mOhm` | Resistance of leads and connector of the battery |
| `soc_points` | `[0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1]` | `1 by 12 array` | States of charge of the tables |
| `ocv` | `[3.00, 3.50, 3.65, 3.72, 3.76, 3.80, 3.85, 3.91, 3.98, 4.05, 4.11, 4.19]` | `1 by 12 array V` | Voltage of a cell without current, at 25 degC |
| `entropy` | `[-0.30, -0.25, -0.20, -0.15, -0.10, -0.05, 0, 0, 0, 0, 0, 0]` | `1 by 12 array mV/K` | Change of this voltage with temperature |
| `resistance_factors` | `[2.2, 1.6, 1.3, 1.1, 1, 1, 1, 1, 1, 1, 1, 1]` | `1 by 12 array` | Resistance relative to a cell that is half full |
| `activation` | `3000` | `K` | How fast the resistance falls when warm: activation energy divided by the gas constant |
| `steady_share` | `0.3` |  | Share of the resistance that does not depend on the temperature |
| `v_max` | `4.2` | `V` | Highest voltage of a cell |
| `v_min` | `3.3` | `V` | Lowest voltage of a cell |
| `T_max` | `333.15` | `K` | Highest temperature |
| `T_start` | `298.15` | `K` | Temperature at the start |
| `mass` | `capacity * {3.7, 'V'} / {150, 'W*hr/kg'}` | `kg` | Mass of a cell |
| `specific_heat` | `1000` | `J/(kg*K)` | Heat for each kilogram and kelvin |
| `air_side` | `30` | `W/(m^2*K)` | Heat that the air takes from each square metre of the surface, for the default of cooling\_resistance |
| `cooling_resistance` | `1 / (air_side * {0.042, 'm^2'} * (series * parallel * mass / {1, 'kg'})^(2 / 3))` | `kg^-1*m^-2*s^3*K` | From the inside of the whole battery to H |
| `inner_resistance` | `{0.5, 'K/W'} * ({5, 'A*hr'} / capacity)` | `K/W` | From the inside of a cell to its surface |
| `neighbour_resistance` | `{1.5, 'K/W'} * ({5, 'A*hr'} / capacity)` | `K/W` | Between the surfaces of neighbours of two groups |
| `count` | `checked(series * parallel, series * parallel <= 1000, 'more than 1000 cells are not computed one by one; one polymer_pack stands for any number of equal ones')` |  | Number of cells |
| `current_max` | `parallel * discharge_rate * capacity / {1, 'hr'}` | `A` | Largest current out of the battery |
| `total_mass` | `series * parallel * mass` | `kg` | Mass of all cells |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |

| Part | Component | Meaning |
| --- | --- | --- |
| `leads` | `foundation.electrical.elements.resistor` |  |

Equations:

```scape
for k = 1:count
    components
        cell(k) = propulsion.batteries.polymer_cell(capacity = capacity * capacity_factors(k), ...
            discharge_rate = discharge_rate / capacity_factors(k), resistance = resistance * cell_factors(k), ...
            at_once = at_once, fast_share = fast_share, fast_time = fast_time, slow_time = slow_time, ...
            soc_points = soc_points, ocv = ocv, entropy = entropy, resistance_factors = resistance_factors, ...
            activation = activation, steady_share = steady_share, v_max = v_max, v_min = v_min, T_max = T_max, ...
            soc_start = soc_start(k), T_start = T_start, mass = mass, specific_heat = specific_heat, ...
            cooling_resistance = inner_resistance);
        cooling(k) = foundation.thermal.elements.resistance(resistance = series * parallel * cooling_resistance - inner_resistance);
    end
    connections
        connect(cell(k).H, cooling(k).A);
        connect(cooling(k).B, H);
    end
end

for g = 1:series
    for m = 2:parallel
        connections
            connect(cell((g - 1) * parallel + 1).p, cell((g - 1) * parallel + m).p);
            connect(cell((g - 1) * parallel + 1).n, cell((g - 1) * parallel + m).n);
        end
    end
end

for g = 1:series - 1
    connections
        connect(cell(g * parallel + 1).n, cell((g - 1) * parallel + 1).p);
    end
    for m = 1:parallel
        components
            neighbour((g - 1) * parallel + m) = foundation.thermal.elements.resistance(resistance = neighbour_resistance);
        end
        connections
            connect(cell((g - 1) * parallel + m).H, neighbour((g - 1) * parallel + m).A);
            connect(cell(g * parallel + m).H, neighbour((g - 1) * parallel + m).B);
        end
    end
end

connections
    connect(p, leads.p);
    connect(leads.n, cell((series - 1) * parallel + 1).p);
    connect(cell(1).n, n);
end

equations
    assert(series >= 1 && series == round(series) && parallel >= 1 && parallel == round(parallel), 'series and parallel must be whole numbers of 1 or more');
    assert(inner_resistance > {0, 'K/W'} && series * parallel * cooling_resistance > inner_resistance, ...
        'inner_resistance must be greater than 0 K/W and less than the share of a cell in cooling_resistance');
    assert(numel(capacity_factors) == count, 'capacity_factors must have one value for each cell');
    assert(numel(cell_factors) == count, 'cell_factors must have one value for each cell');
    assert(numel(soc_start) == count, 'soc_start must have one value for each cell');
    v == p.v - n.v;
    current == -leads.i;
    soc == min([cell(1:count).soc]);
    cell_v == min([cell(1:count).cell_v]);
    T == max([cell(1:count).T]);
    heat == sum([cell(1:count).heat]) + leads.v * leads.i;
    usable == min(sum(reshape([cell(1:count).usable], parallel, series), 1));
end
```
