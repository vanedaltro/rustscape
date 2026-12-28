<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.supplies

## `battery_charger`

Charger for a lithium battery
Charges a battery between o and n from a higher voltage at p, first with a constant current and then with a constant voltage.

**Assumptions:** those of electronics.converters.step\_down, electronics.converters.voltage\_control and electronics.supplies.charge\_logic.

**Equations:** those of its parts. The mean current of the coil is that into the battery.
Energy: that of its parts: coil and capacitor store some, resistances and diode make heat.
Limits: averages charge a battery for hours in a few steps, whereas pulses are made for some milliseconds. It may stay connected to the battery without a supply; the battery then gives it only the leakage R\_leak. It is not a supply: without a battery, its output swings between
about V\_again and 1.15 V\_full, which takes very many steps.
The default values are typical of a charger for one cell from 5 V to 12 V.

![Parts and connections of `battery_charger`](diagrams/electronics.supplies.battery_charger.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | in |
| `n` | `foundation.electrical.electrical` | gnd |
| `o` | `foundation.electrical.electrical` | out |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `electronics.drivers.detail.averages` | [`electronics.drivers.detail`](electronics.drivers.md#detail): `averages`, `pulses` | Averages, or every pulse |
| `V_full` | `4.2` | `V` | Voltage of the full battery |
| `V_pre` | `3` | `V` | Voltage from which on it gets the full current |
| `V_again` | `4.05` | `V` | Voltage below which it charges again |
| `I_charge` | `1.25` | `A` | Current of charging |
| `I_pre` | `0.125` | `A` | Current below V\_pre |
| `I_end` | `0.125` | `A` | Current at which it ends |
| `V_in` | `9` | `V` | Usual voltage of the input, for the control |
| `f` | `500` | `kHz` | Frequency of the pulses |
| `L` | `10` | `uH` | Inductance of the coil |
| `C` | `47` | `uF` | Capacitor at the output |
| `R_leak` | `1` | `MOhm` | Resistance from o to n |

| Part | Component | Meaning |
| --- | --- | --- |
| `stage` | [`electronics.converters.step_down`](electronics.converters.md#step_down) | at(2, 1) |
| `store` | `foundation.electrical.elements.capacitor` | at(3, 1) |
| `output` | `foundation.electrical.sensors.voltage` | at(4, 1) |
| `logic` | [`electronics.supplies.charge_logic`](electronics.supplies.md#charge_logic) | at(4, 2) |
| `control` | [`electronics.converters.voltage_control`](electronics.converters.md#voltage_control) | at(3, 2) |

Equations:

```scape
connections
    connect(p, stage.p);
    connect(n, stage.n, store.n, output.n);
    connect(stage.o, store.p, output.p, o);
    connect(output.V, logic.v, control.v);
    connect(control.i_ref, logic.i);
    connect(logic.limit, control.limit);
    connect(logic.enable, control.enable);
    connect(stage.current, control.i);
    connect(control.duty, stage.duty);
end
```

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

## `charge_logic`

Steps of charging a lithium battery
Tells a converter how much current a battery may get: little while it is nearly empty, then the full current until its voltage is reached and the current falls by itself, and then none until the battery has lost some charge.

**Assumptions:** it measures without error.

**Equations:** in the mode CAREFUL the limit is I\_pre, until v reaches V\_pre. In the mode CHARGES it is I\_charge, and the control of the converter holds V\_full. It ends when i has been below I\_end for t\_check while v is
above 0.98 V\_full. In the mode DONE nothing flows, until v falls below V\_again.
If v falls below 0.95 V\_pre in the mode CHARGES, because the battery was emptied or exchanged, it is careful again.
Energy: exchanges none.
Limits: it knows neither the temperature nor a time after which something must be wrong.
The default values are typical of a cell with 2.5 A\*hr.

| Input | Unit | Meaning |
| --- | --- | --- |
| `v` | `V` | Voltage of the battery, v |
| `i` | `A` | Current that is asked for, i |

| Output | Unit | Meaning |
| --- | --- | --- |
| `limit` | `A` | Largest current now, lim |
| `enable` |  | 0 when it is done, on |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_full` | `4.2` | `V` | Voltage of the full battery |
| `V_pre` | `3` | `V` | Voltage from which on it gets the full current |
| `V_again` | `4.05` | `V` | Voltage below which it charges again |
| `I_charge` | `1.25` | `A` | Current of charging |
| `I_pre` | `0.125` | `A` | Current below V\_pre |
| `I_end` | `0.125` | `A` | Current at which it ends |
| `t_check` | `50` | `ms` | Time for which the current must be small |

Equations:

```scape
intermediates(Access = private)
    small = i < I_end && v > 0.98 * V_full;
end

events
    when edge(small)
        t_end = time + t_check;
    elsewhen edge(~small)
        t_end = {1e30, 's'};
    end
end

modecharts(ExternalAccess = observe)
    step = modechart
        modes
            mode CAREFUL
                equations
                    limit == I_pre;
                    enable == 1;
                end
            end
            mode CHARGES
                equations
                    limit == I_charge;
                    enable == 1;
                end
            end
            mode DONE
                equations
                    limit == {0, 'A'};
                    enable == 0;
                end
            end
        end
        transitions
            CAREFUL -> CHARGES : v > V_pre;
            CHARGES -> CAREFUL : v < 0.95 * V_pre;
            CHARGES -> DONE : time >= t_end;
            DONE -> CHARGES : v < V_again;
        end
    end
end

equations
    assert(V_pre > {0, 'V'} && V_again > V_pre && V_full > V_again, 'V_pre, V_again and V_full must be greater than 0 V and rise in this order');
    assert(I_pre > {0, 'A'} && I_end > {0, 'A'} && I_charge > I_pre && I_charge > I_end, 'I_pre and I_end must be greater than 0 A and less than I_charge');
    assert(t_check > {0, 's'}, 't_check must be greater than 0 s');
end
```

## `switching_regulator`

Voltage regulator with a coil
A converter that steps down, with its control and its capacitor: it holds o at V\_set above n and loses much less than a linear regulator.

**Assumptions:** those of electronics.converters.step\_down and electronics.converters.voltage\_control.

**Equations:** those of its parts. With synchronous = false, the share of the pulses is limited while less than 0.1 I\_most is asked for. It works while the voltage of p is above V\_on, and stops 5 % below.
Energy: that of its parts: coil and capacitor store some, resistances and diode make heat, and I\_own flows from p to n.
Limits: the output cannot be higher than about 0.95 of the input. It does not protect itself against heat. The output rises some 3 % too high at the start, and only the load takes this charge away again.
The default values are typical of a small converter from 12 V to 5 V for 2 A.

![Parts and connections of `switching_regulator`](diagrams/electronics.supplies.switching_regulator.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | in |
| `n` | `foundation.electrical.electrical` | gnd |
| `o` | `foundation.electrical.electrical` | out |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `electronics.drivers.detail.averages` | [`electronics.drivers.detail`](electronics.drivers.md#detail): `averages`, `pulses` | Averages, or every pulse |
| `V_set` | `5` | `V` | Voltage of the output |
| `I_most` | `3` | `A` | Largest current of the coil |
| `V_in` | `12` | `V` | Usual voltage of the input, for the control |
| `f` | `200` | `kHz` | Frequency of the pulses |
| `L` | `22` | `uH` | Inductance of the coil |
| `R_L` | `50` | `mOhm` | Resistance of the coil |
| `R_on` | `80` | `mOhm` | Resistance of the switch |
| `synchronous` | `true` | `true or false` | Does a second switch take the place of the diode? |
| `C` | `100` | `uF` | Capacitor at the output |
| `ESR` | `10` | `mOhm` | Its resistance |
| `t_soft` | `2` | `ms` | Time in which the output rises at the start |
| `V_on` | `6` | `V` | Input from which on it works |
| `I_own` | `0.2` | `mA` | Current that it needs itself |

| Part | Component | Meaning |
| --- | --- | --- |
| `stage` | [`electronics.converters.step_down`](electronics.converters.md#step_down) | at(2, 1) |
| `store` | `foundation.electrical.elements.capacitor` | at(3, 1) |
| `output` | `foundation.electrical.sensors.voltage` | at(4, 1) |
| `input` | `foundation.electrical.sensors.voltage` | at(1, 2) |
| `own` | `foundation.electrical.elements.resistor` | at(1, 1) |
| `watch` | `electronics.analog.decision` | at(2, 2) |
| `control` | [`electronics.converters.voltage_control`](electronics.converters.md#voltage_control) | at(3, 2) |

Equations:

```scape
connections
    connect(p, stage.p, own.p, input.p);
    connect(n, stage.n, own.n, input.n, store.n, output.n);
    connect(stage.o, store.p, output.p, o);
    connect(input.V, watch.v);
    connect(watch.above, control.enable);
    connect(output.V, control.v);
    connect(stage.current, control.i);
    connect(control.duty, stage.duty);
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
