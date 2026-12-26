<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# energy.systems

## `electricity_meter`

Electricity meter
Sits in a three-phase line and counts the energy that passes from p to n, as the meter of a house does.

**Assumptions:** there is no voltage across the meter, and it needs no power itself.

**Equations:** P = sum of V\_k I\_k and d(energy)/dt = P. What flows back is subtracted.
Energy: exchanges none.
Unlike electrical.networks.power\_meter it does not show effective values, whose slope has no limit at a current of 0.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.three_phase` | ~ |
| `n` | `foundation.electrical.three_phase` | ~ |

| Output | Unit | Meaning |
| --- | --- | --- |
| `P` | `W` | P |
| `energy` | `kW*hr` | W |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents from p to n |
| `W` | `0` | `kW*hr` | Energy since the start |

Equations:

```scape
branches
    I : p.I -> n.I;
end

equations
    p.V == n.V;
    P == sum(p.V .* I);
    der(W) == P;
    energy == W;
end
```

## `house`

House with solar modules, a battery and a connection to the grid
The modules on the roof follow the sun, a converter finds their point of most power and feeds a battery, and an inverter supplies the
house and the three-phase grid at a. A run begins at the hour at which the position of the sun begins, and can last
a whole day.

**Assumptions:** those of its parts. All modules have the same light, and their temperature follows the air at once. The air is
coldest at 4 h and warmest at 16 h of the local solar time. The load of the house is the same in all phases and follows a table for 24 hours of the local
solar time.

**Equations:** those of its parts. The local solar time is hour + longitude/15 degrees + time. solar\_energy, load\_energy and grid\_energy
add up the powers since the start; grid\_energy counts what leaves at a.
Energy: that of its parts. The modules bring in power, the battery stores it, and the losses of the converters, of the battery and of the wires are
heat.
Limits: if the battery is full, the converter holds back the solar power that P\_inverter does not let through, so P\_solar is then less
than the modules could give. An empty battery rests, and the grid supplies the converters. Without the grid the inverter has no voltage to follow. For more than some seconds, run it with phasors, as in
rustscape run --phasor "50 Hz"; otherwise the solver follows every wave.
The default values are typical of a house with 12 modules of 260 W, 10 kWh in a battery of iron phosphate, and a use of 11 kWh
on a clear day in June.

![Parts and connections of `house`](diagrams/energy.systems.house.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `a` | `foundation.electrical.three_phase` | ~ |

| Output | Unit | Meaning |
| --- | --- | --- |
| `P_solar` | `W` | Power of the modules behind the converter, Ps |
| `P_load` | `W` | Load of the house, PL |
| `P_grid` | `W` | Power that leaves at a, Pg |
| `level` |  | State of charge of the battery, soc |
| `solar_energy` | `kW*hr` | Energy of P\_solar, Ws |
| `load_energy` | `kW*hr` | Energy of P\_load, WL |
| `grid_energy` | `kW*hr` | Energy that left at a, Wg |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `year` | `2026` |  | Year |
| `month` | `6` |  | Month from 1 to 12 |
| `day` | `21` |  | Day of the month |
| `hour` | `0` |  | Hour in universal time at which the run starts |
| `latitude` | `48` | `deg` | Latitude, positive in the north |
| `longitude` | `10` | `deg` | Longitude, positive in the east |
| `altitude` | `500` | `m` | Height above the sea |
| `clouds` | `0` |  | Share of the sky that clouds cover |
| `T_mean` | `290.15` | `K` | Mean temperature of the air |
| `T_swing` | `6` | `K` | How far the air is above and below it in a day |
| `tilt` | `35` | `deg` | Angle between modules and ground |
| `facing` | `180` | `deg` | Direction to which they face, from north over east |
| `series` | `3` |  | Modules in a string |
| `strings` | `4` |  | Strings side by side |
| `V_oc` | `38` | `V` | Open voltage of a module at 1000 W/m^2 and 25 degC |
| `I_sc` | `9` | `A` | Short current of a module |
| `V_mp` | `31` | `V` | Voltage of a module at the point of most power |
| `I_mp` | `8.4` | `A` | Current at the point of most power |
| `alpha` | `4.5` | `mA/K` | Change of I\_sc with temperature |
| `beta` | `-118` | `mV/K` | Change of V\_oc with temperature |
| `module_cells` | `60` |  | Cells in a module |
| `T_track` | `150` | `s` | Half the time from one step of the search for the most power to the next |
| `capacity` | `200` | `A*hr` | Charge of the battery, which has 16 cells in series |
| `level_start` | `0.4` |  | State of charge at the start |
| `P_inverter` | `5` | `kW` | Nominal power of the inverter |
| `load_hours` | `0:24` | `1 by 25 array hr` | Local solar times of load\_power, from 0 to 24 hours |
| `load_power` | `[200, 180, 170, 170, 180, 220, 400, 700, 600, 400, 350, 400, 700, 500, 350, 350, 400, 600, 900, 1000, 900, 700, 450, 280, 200]` | `1 by 25 array W` | Load of the house |

| Part | Component | Meaning |
| --- | --- | --- |
| `sun` | [`energy.sun.position`](energy.sun.md#position) | at(1, 1) |
| `sky` | [`energy.sun.clear_sky`](energy.sun.md#clear_sky) | at(2, 1) |
| `cover` | `foundation.signal.sources.constant` | at(1, 2) |
| `roof` | [`energy.sun.tilted_plane`](energy.sun.md#tilted_plane) | at(3, 1) |
| `air` | `foundation.signal.sources.sine` | at(2, 2) |
| `warmth` | [`energy.solar.nominal_temperature`](energy.solar.md#nominal_temperature) | at(3, 2) |
| `modules` | [`energy.solar.module`](energy.solar.md#module) | at(4, 1) |
| `converter` | [`energy.converters.solar_converter`](energy.converters.md#solar_converter) | at(5, 1) |
| `store` | `battery.cells.lfp_cell` | at(6, 2) |
| `inverter` | [`energy.converters.inverter`](energy.converters.md#inverter) | at(7, 1) |
| `no_reactive` | `foundation.signal.sources.constant` | at(6, 4) |
| `demand` | `foundation.signal.sources.time_table` | at(5, 3) |
| `control` | [`energy.systems.house_control`](energy.systems.md#house_control) | at(6, 3) |
| `appliances` | [`energy.converters.variable_load`](energy.converters.md#variable_load) | at(8, 2) |
| `sum_solar` | `foundation.signal.continuous.integrator` | at(6, 0) |
| `sum_load` | `foundation.signal.continuous.integrator` | at(6, 5) |
| `meter` | [`energy.systems.electricity_meter`](energy.systems.md#electricity_meter) | at(9, 1) |

Equations:

```scape
connections
    % Sun and roof
    connect(sun.direction, sky.direction, roof.direction);
    connect(sun.strength, sky.strength);
    connect(cover.y, sky.clouds);
    connect(sky.direct, roof.direct);
    connect(sky.diffuse, roof.diffuse);
    connect(roof.E, modules.E, warmth.E);
    connect(air.y, warmth.T_air);
    connect(warmth.T, modules.T);
    % Direct voltage
    connect(modules.p, converter.p);
    connect(converter.o, store.p, inverter.p);
    connect(modules.n, converter.n, store.n, inverter.n, *);
    % Three phases
    connect(inverter.a, appliances.a, meter.p);
    connect(meter.n, a);
    connect(no_reactive.y, inverter.Q, appliances.Q);
    % Signals
    connect(demand.y, appliances.P, control.P_load, P_load, sum_load.u);
    connect(converter.P_out, control.P_solar, P_solar, sum_solar.u);
    connect(store.level, control.level, level);
    connect(control.P_wanted, inverter.P);
    connect(inverter.heat, control.P_loss);
    connect(control.P_solar_max, converter.P_max);
    connect(meter.P, P_grid);
    connect(sum_solar.y, solar_energy);
    connect(sum_load.y, load_energy);
    connect(meter.energy, grid_energy);
end
```

## `house_control`

Control of a house with solar modules and a battery
Decides how much power the inverter of a house gives. The solar power first serves the house, then fills the battery, and
only what is left goes to the grid. When there is too little of it, the battery helps until it is empty. If the battery is full and
the inverter cannot take more, the solar power is held back.

**Assumptions:** it knows all powers and the state of charge at every moment.

**Equations:** with share(x) = x limited to 0 and 1, low = share((level - level\_min)/band), high = share((level - level\_max)/band)
and full = share((level - level\_max)/band - 1), and the power P = P\_solar - P\_loss that is left of the solar power,
P\_wanted = min(P\_load, P) + low max(P\_load - P, 0) + high max(P - P\_load, 0), at most P\_n, and
P\_solar\_max = P\_n + P\_loss + (1 - full) P\_charge.
Energy: exchanges none.
Limits: it does not charge the battery from the grid. With an empty battery and no sun, P is negative: the grid then supplies what
the inverter and the solar converter need themselves.

| Input | Unit | Meaning |
| --- | --- | --- |
| `P_load` | `W` | PL |
| `P_solar` | `W` | Ps |
| `level` |  | soc |
| `P_loss` | `W` | Loss of the inverter, l |

| Output | Unit | Meaning |
| --- | --- | --- |
| `P_wanted` | `W` | P |
| `P_solar_max` | `W` | Largest solar power, Pm |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `P_n` | `5` | `kW` | Largest power of the inverter |
| `level_min` | `0.1` |  | State of charge below which the battery no longer helps |
| `level_max` | `0.95` |  | State of charge above which solar power goes to the grid |
| `band` | `0.02` |  | Range of the state of charge in which this changes |
| `P_charge` | `5` | `kW` | Largest power into the battery while it is not full |

Equations:

```scape
intermediates(Access = private)
    low = min(max((level - level_min) / band, 0), 1);
    high = min(max((level - level_max) / band, 0), 1);
    full = min(max((level - level_max) / band - 1, 0), 1);
    left = P_solar - P_loss;
end

equations
    assert(P_n > {0, 'W'} && P_charge > {0, 'W'} && band > 0, 'P_n, P_charge and band must be greater than 0');
    assert(level_min >= 0 && level_min + band <= level_max && level_max + 2 * band <= 1 + 1e-12, 'level_min and level_max must lie between 0 and 1, with band between them and twice band above level_max');
    P_wanted == min(min(P_load, left) + low * max(P_load - left, {0, 'W'}) + high * max(left - P_load, {0, 'W'}), P_n);
    P_solar_max == P_n + P_loss + (1 - full) * P_charge;
end
```
