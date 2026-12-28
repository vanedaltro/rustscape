<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# piping.heating

## `boiler`

Boiler
Burns fuel to warm the water that flows from A to B. The signal u is the heat that is asked for, as a share of the largest.

**Assumptions:** the metal follows the temperature of the water within seconds, the efficiency that of the water that enters within 10 s, and the burner its signal at once. What the efficiency leaves goes out with the flue gas.

**Equations:** the heat flow into the water is Q\_max u. The burner cannot go below share\_min: it goes on when u reaches share\_min, and off when u falls to half of that; in between
it burns with share\_min. It goes off at T\_limit and on again T\_gap below it. The fuel is P\_fuel = Q/efficiency, with the efficiency from a table over the temperature of
the water that enters.
Mass: stores the water in it.
Energy: brings in the heat of the burner, and stores that of water and metal.
Limits: there is no loss while the burner rests. An efficiency above 1 is possible for boilers that condense the steam in the flue gas, if it counts the lower heating value.
The default values are typical of a boiler for a house that condenses.

![Parts and connections of `boiler`](diagrams/piping.heating.boiler.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `P_fuel` | `W` | Power of the fuel, P |
| `on` |  | 1 while it burns, on |
| `T` | `K` | Temperature of the water that leaves, T |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `segments` | `1` |  | Number of volumes in a row |
| `volume` | `8` | `l` | Volume of the water |
| `capacity` | `8` | `kJ/K` | Heat capacity of the metal |
| `Kv` | `4` |  | Flow in m^3/h of water at 1 bar through the whole body |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `t_metal` | `5` | `s` | Time in which the metal follows the water |
| `Q_max` | `20` | `kW` | Largest heat flow into the water |
| `share_min` | `0.2` |  | Smallest heat flow with which it burns, as a share |
| `T_limit` | `90` | `degC` | Temperature at which the burner goes off |
| `T_points` | `[30, 50, 60, 80]` | `1 by 4 array degC` | Temperatures of the water that enters, for efficiencies |
| `efficiencies` | `[1.06, 0.98, 0.96, 0.95]` | `1 by 4 array` | Heat over the lower heating value of the fuel at these |
| `T_gap` | `10` | `K` | How far it cools down until it burns again |

| Part | Component | Meaning |
| --- | --- | --- |
| `burner` | `piping.heating.burner` |  |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `locked` |  |  | The burner does not start any more |
| `locked.left` | `0` |  | Heat flow that is left, as a share |

Equations from `piping.heating.body`:

```scape
for k = 1:segments
    nodes
        W(k) = foundation.thermal.thermal;  % W:top
    end
    components(ExternalAccess = observe)
        water(k) = foundation.thermal_liquid.elements.constant_volume_chamber(volume = volume / segments, p.value = p_start, T.value = T_start);
        metal(k) = foundation.thermal.elements.mass(mass = {1, 'kg'}, sp_heat = capacity / segments / {1, 'kg'}, T.value = T_start);
        film(k) = foundation.thermal.elements.resistance(resistance = t_metal * segments / capacity);
    end
    connections
        connect(way(k).B, water(k).A);
        connect(water(k).H, film(k).A, W(k));
        connect(film(k).B, metal(k).M);
    end
end

for k = 1:segments
    connections
        connect(water(k).A, way(k + 1).A);
    end
end

connections
    connect(A, way(1).A);
    connect(way(segments + 1).B, B);
end

equations
    assert(segments >= 1 && segments == round(segments), 'segments must be a whole number from 1 on');
    assert(volume > {0, 'm^3'}, 'volume must be greater than 0 m^3');
    assert(capacity > {0, 'J/K'}, 'capacity must be greater than 0 J/K');
    assert(t_metal > {0, 's'}, 't_metal must be greater than 0 s');
    assert(Kv > 0, 'Kv must be greater than 0');
end
```

Equations:

```scape
connections
    connect(burner.H, W(segments));
    connect(u, burner.u);
    connect(way(1).T_in, burner.T_return);
    connect(burner.P_fuel, P_fuel);
    connect(burner.on, on);
end

equations
    assert(Q_max > {0, 'W'}, 'Q_max must be greater than 0 W');
    assert(share_min > 0 && share_min <= 1, 'share_min must be above 0 and at most 1');
    assert(T_gap > {0, 'K'}, 'T_gap must be greater than 0 K');
    assert(all(diff(T_points) > {0, 'K'}) && numel(T_points) == numel(efficiencies), 'T_points must rise and have as many values as efficiencies');
    assert(all(efficiencies > 0) && all(efficiencies < 1.2), 'efficiencies must be above 0 and below 1.2');
    T == water(segments).T;
end

faults
    fault locked
        % The burner does not start any more
        parameters
            left = 0;  % Heat flow that is left, as a share
        end
        changes
            Q_max = Q_max * (1 - (1 - left) * severity);
        end
        equations
            assert(left >= 0 && left <= 1, 'left must be between 0 and 1');
        end
    end
end
```

## `floor_heating`

Floor heating
A loop of pipe in the screed of a floor. It warms the room at H and loses a little to what lies below at L.

**Assumptions:** the screed has one temperature at each part of the loop. The layers take up no heat besides the screed.

**Equations:** from the water the heat passes the resistance R\_pipe into the screed and R\_cover through the covering to the surface. From there
q = 8.92 W/m^2 (dT/K)^1.1 goes to the room, the characteristic curve of heated floors in EN 1264-2, where dT is how much warmer the surface is. R\_below leads down.
Friction in the loop is that of foundation.fluid.wall\_friction.
Mass: stores the water in the loop.
Energy: stores that of the water and of the screed.
Limits: the surface may be at most 29 degC warm in rooms where people stay, and a warning says when it is warmer. The heat transfer from the water to the wall of
the pipe comes on top of R\_pipe. piping.data\_sheets.floor\_resistance finds R\_pipe from the heat flow of a data sheet.
The default values are typical of a room of 20 m^2 with pipes 15 cm apart, under tiles.

![Parts and connections of `floor_heating`](diagrams/piping.heating.floor_heating.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `H` | `foundation.thermal.thermal` | H |
| `L` | `foundation.thermal.thermal` | L |

| Output | Unit | Meaning |
| --- | --- | --- |
| `P` | `W` | Heat flow to the room, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `area` | `20` | `m^2` | Area of the floor |
| `spacing` | `0.15` | `m` | Distance from pipe to pipe |
| `diameter` | `12` | `mm` | Inner diameter of the pipe |
| `roughness` | `7e-6` | `m` | Height of the roughness of the pipe |
| `R_pipe` | `0.07` | `m^2*K/W` | Resistance from the pipe into the screed |
| `R_cover` | `0.02` | `m^2*K/W` | Resistance from the screed to the surface |
| `R_below` | `1.25` | `m^2*K/W` | Resistance from the screed to L |
| `capacity` | `120` | `kJ/(m^2*K)` | Heat capacity of the screed for each area |
| `T_max` | `29` | `degC` | Highest temperature of the surface that is permitted |
| `segments` | `5` |  | Number of parts of the loop |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `T_start` | `293.15` | `K` | Temperature of water and screed at the start |

| Part | Component | Meaning |
| --- | --- | --- |
| `loop` | `foundation.thermal_liquid.pipe_core` |  |

Equations:

```scape
for k = 1:segments
    components(ExternalAccess = observe)
        floor(k) = piping.heating.floor_cell(area = area / segments, R_pipe = R_pipe, R_cover = R_cover, R_below = R_below, capacity = capacity, ...
            T_max = T_max, T_start = T_start);
    end
    connections
        connect(loop.W(k), floor(k).W);
        connect(floor(k).H, H);
        connect(floor(k).L, L);
    end
end

connections
    connect(A, loop.A);
    connect(loop.B, B);
end

equations
    assert(area > {0, 'm^2'} && spacing > {0, 'm'}, 'area and spacing must be greater than 0');
    assert(R_pipe > {0, 'm^2*K/W'} && R_cover > {0, 'm^2*K/W'} && R_below > {0, 'm^2*K/W'}, 'R_pipe, R_cover and R_below must be greater than 0 m^2*K/W');
    assert(capacity > {0, 'J/(m^2*K)'}, 'capacity must be greater than 0 J/(m^2*K)');
    P == sum([floor.Q_room]);
end
```

## `heating_curve`

Heating curve
Finds how warm the water for the radiators has to be from the temperature outside.

**Assumptions:** the house loses heat in proportion to how much warmer it is than the air outside, and the radiators give it off with one exponent.

**Equations:** with x = (T\_room - T\_out)/(T\_room - T\_cold), T\_flow = T\_room + (T\_mean - T\_room) x^(1/exponent) + spread/2 x. T\_mean, the mean temperature of the water, and spread, by
which it cools down, hold at the temperature T\_cold outside. The radiators then give off as much as the house loses, if the flow of water stays the same.
Energy: exchanges none.
Limits: T\_flow lies between T\_room and T\_max.
The default values are typical of radiators in an old house.

| Input | Unit | Meaning |
| --- | --- | --- |
| `T_out` | `K` | To |

| Output | Unit | Meaning |
| --- | --- | --- |
| `T_flow` | `K` | T |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `T_room` | `20` | `degC` | Wanted temperature of the rooms |
| `T_cold` | `-12` | `degC` | Temperature outside for which the heating is made |
| `T_mean` | `55` | `degC` | Mean temperature of the water in the radiators then |
| `exponent` | `1.3` |  | Exponent of the radiators |
| `T_max` | `75` | `degC` | Highest temperature of the water |
| `spread` | `15` | `K` | By how much the water cools down then |

Equations:

```scape
intermediates
    x = nozc(max((T_room - T_out) / (T_room - T_cold), 0));
end

equations
    assert(T_cold < T_room, 'T_cold must be below T_room');
    assert(T_mean > T_room && T_mean < T_max, 'T_mean must lie between T_room and T_max');
    assert(spread >= {0, 'K'}, 'spread must be 0 K or more');
    assert(exponent >= 1 && exponent <= 2, 'exponent must be between 1 and 2');
    % The small number keeps the slope finite where no heat is needed.
    T_flow == nozc(min(T_room + (T_mean - T_room) * ((x^2 + 1e-10)^(1 / (2 * exponent)) - 1e-5^(1 / exponent)) + spread / 2 * x, T_max));
end
```

## `radiator`

Radiator
A radiator, convector or heated towel rail that gives off heat to the room at H. The numbers are those of its data sheet.

**Assumptions:** water and metal have the same temperature at each place, and the water flows through the radiator once.

**Equations:** Q = Q\_n (dT/dT\_n)^exponent, where dT is how much warmer the water is than the room. Each segment gives off its share. EN 442 finds
Q\_n and the exponent, with water of 75 degC that leaves at 65 degC into a room of 20 degC, so dT\_n is 50 K.
Mass: stores the water in it.
Energy: stores that of water and metal.
Limits: Q\_n belongs to the mean of the temperatures at both ends. The water cools down along a curve, so the radiator gives a little less, most of all with little flow. Five segments give 2 to 3 % less than many. Radiation and
convection leave together.
The default values are typical of a steel panel of 1.2 m^2 with two layers.

![Parts and connections of `radiator`](diagrams/piping.heating.radiator.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `P` | `W` | Heat flow to the room, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `segments` | `5` |  | Number of volumes in a row |
| `volume` | `6` | `l` | Volume of the water |
| `capacity` | `12` | `kJ/K` | Heat capacity of the metal |
| `Kv` | `3` |  | Flow in m^3/h of water at 1 bar through the whole body |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `t_metal` | `5` | `s` | Time in which the metal follows the water |
| `Q_n` | `1500` | `W` | Heat flow at dT\_n |
| `exponent` | `1.3` |  | Exponent |
| `dT_n` | `50` | `K` | Mean temperature of the water above that of the room for Q\_n |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `sludge` |  |  | Mud in the radiator keeps a part of it cold |
| `sludge.left` | `0.6` |  | Heat that it still gives, as a share |

Equations from `piping.heating.body`:

```scape
for k = 1:segments
    nodes
        W(k) = foundation.thermal.thermal;  % W:top
    end
    components(ExternalAccess = observe)
        water(k) = foundation.thermal_liquid.elements.constant_volume_chamber(volume = volume / segments, p.value = p_start, T.value = T_start);
        metal(k) = foundation.thermal.elements.mass(mass = {1, 'kg'}, sp_heat = capacity / segments / {1, 'kg'}, T.value = T_start);
        film(k) = foundation.thermal.elements.resistance(resistance = t_metal * segments / capacity);
    end
    connections
        connect(way(k).B, water(k).A);
        connect(water(k).H, film(k).A, W(k));
        connect(film(k).B, metal(k).M);
    end
end

for k = 1:segments
    connections
        connect(water(k).A, way(k + 1).A);
    end
end

connections
    connect(A, way(1).A);
    connect(way(segments + 1).B, B);
end

equations
    assert(segments >= 1 && segments == round(segments), 'segments must be a whole number from 1 on');
    assert(volume > {0, 'm^3'}, 'volume must be greater than 0 m^3');
    assert(capacity > {0, 'J/K'}, 'capacity must be greater than 0 J/K');
    assert(t_metal > {0, 's'}, 't_metal must be greater than 0 s');
    assert(Kv > 0, 'Kv must be greater than 0');
end
```

Equations:

```scape
for k = 1:segments
    components(ExternalAccess = observe)
        surface(k) = piping.heating.emitter(Q_n = Q_n / segments, dT_n = dT_n, exponent = exponent);
    end
    connections
        connect(W(k), surface(k).A);
        connect(surface(k).B, H);
    end
end

equations
    assert(Q_n > {0, 'W'}, 'Q_n must be greater than 0 W');
    assert(dT_n > {0, 'K'}, 'dT_n must be greater than 0 K');
    assert(exponent >= 1 && exponent <= 2, 'exponent must be between 1 and 2');
    P == sum([surface.Q]);
end

faults
    fault sludge
        % Mud in the radiator keeps a part of it cold
        parameters
            left = 0.6;  % Heat that it still gives, as a share
        end
        changes
            Q_n = Q_n * (1 - (1 - left) * severity);
        end
        equations
            assert(left > 0 && left <= 1, 'left must be above 0 and at most 1');
        end
    end
end
```

## `room`

Heated room
The air and the walls of a room, which lose heat to the outside at O. Heaters join it at H.

**Assumptions:** the air has one temperature and so have the walls. Furniture counts to the air.

**Equations:** C\_air dT/dt = Q\_H + gain - G\_direct (T - T\_O) - G\_inside (T - T\_wall) and
C\_wall dT\_wall/dt = G\_inside (T - T\_wall) - G\_outside (T\_wall - T\_O).
Energy: stores C\_air T + C\_wall T\_wall. gain, such as that of people and lamps, is brought in.
Limits: it has neither sun nor moisture.
The default values are typical of a room of 20 m^2 with one or two walls to the outside.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `O` | `foundation.thermal.thermal` | O |

| Input | Unit | Meaning |
| --- | --- | --- |
| `gain` | `W` | gain |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `C_air` | `300` | `kJ/K` | Heat capacity of air and furniture |
| `C_wall` | `5` | `MJ/K` | Heat capacity of the walls |
| `G_direct` | `20` | `W/K` | Conductance through windows and by exchange of air |
| `G_inside` | `250` | `W/K` | Conductance from the air to the walls |
| `G_outside` | `25` | `W/K` | Conductance from the walls to the outside |
| `T_start` | `293.15` | `K` | Temperature of the air at the start |
| `T_wall_start` | `T_start` | `K` | Temperature of the walls at the start |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `T` | `T_start` | `K` | Temperature of the air |
| `T_wall` | `T_wall_start` | `K` | Temperature of the walls |
| `Q_H` | `0` | `W` | Heat flow in at H |
| `Q_O` | `0` | `W` | Heat flow out at O |

Equations:

```scape
branches
    Q_H : H.Q -> *;
    Q_O : * -> O.Q;
end

intermediates(Access = private, Energy = stored)
    kept = C_air * T + C_wall * T_wall;
end

intermediates(Access = private, Energy = lost)
    given = Q_O - Q_H - gain;
end

equations
    assert(C_air > {0, 'J/K'} && C_wall > {0, 'J/K'}, 'C_air and C_wall must be greater than 0 J/K');
    assert(G_direct >= {0, 'W/K'} && G_outside >= {0, 'W/K'} && G_inside > {0, 'W/K'}, 'the conductances must be 0 W/K or more, and G_inside greater');
    T == H.T;
    C_air * der(T) == Q_H + gain - G_direct * (T - O.T) - G_inside * (T - T_wall);
    C_wall * der(T_wall) == G_inside * (T - T_wall) - G_outside * (T_wall - O.T);
    Q_O == G_direct * (T - O.T) + G_outside * (T_wall - O.T);
end
```

## `solar_collector`

Solar collector for heat
Light warms the liquid that flows from A to B. The numbers are those of its data sheet.

**Assumptions:** absorber and liquid have the same temperature at each place. The light is that on the plane of the collector and falls nearly straight on it.

**Equations:** for each area Q/area = eta\_0 G - a\_1 dT - a\_2 dT \|dT\|, where dT is how much warmer the liquid is than the air (ISO 9806).
Mass: stores the liquid in it.
Energy: brings in the heat that the absorber wins, after its losses to the air, and stores that of liquid and metal.
Limits: a collector without flow in the sun becomes much warmer than 100 degC, where water boils at low pressure, and the tables of water of the library end at 100 degC. The run stops there, so
keep the liquid moving or give the network another liquid. Light that falls in at a slant, wind and snow are left out.
The default values are typical of two flat collectors with glass.

![Parts and connections of `solar_collector`](diagrams/piping.heating.solar_collector.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `G` | `W/m^2` | Light on the plane of the collector, G |
| `T_air` | `K` | Temperature of the air, Ta |

| Output | Unit | Meaning |
| --- | --- | --- |
| `P` | `W` | Heat flow into the liquid, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `segments` | `4` |  | Number of volumes in a row |
| `volume` | `area * {1, 'l/m^2'}` | `m^3` | Volume of the water |
| `capacity` | `area * {6, 'kJ/(m^2*K)'}` | `kg*m^2*s^-2*K^-1` | Heat capacity of the metal |
| `Kv` | `2` |  | Flow in m^3/h of water at 1 bar through the whole body |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `t_metal` | `5` | `s` | Time in which the metal follows the water |
| `area` | `5` | `m^2` | Area to which the numbers belong |
| `eta_0` | `0.78` |  | Efficiency at the temperature of the air |
| `a_1` | `3.5` | `W/(m^2*K)` | Loss in proportion to the temperature difference |
| `a_2` | `0.015` | `W/(m^2*K^2)` | Loss in proportion to its square |

Equations from `piping.heating.body`:

```scape
for k = 1:segments
    nodes
        W(k) = foundation.thermal.thermal;  % W:top
    end
    components(ExternalAccess = observe)
        water(k) = foundation.thermal_liquid.elements.constant_volume_chamber(volume = volume / segments, p.value = p_start, T.value = T_start);
        metal(k) = foundation.thermal.elements.mass(mass = {1, 'kg'}, sp_heat = capacity / segments / {1, 'kg'}, T.value = T_start);
        film(k) = foundation.thermal.elements.resistance(resistance = t_metal * segments / capacity);
    end
    connections
        connect(way(k).B, water(k).A);
        connect(water(k).H, film(k).A, W(k));
        connect(film(k).B, metal(k).M);
    end
end

for k = 1:segments
    connections
        connect(water(k).A, way(k + 1).A);
    end
end

connections
    connect(A, way(1).A);
    connect(way(segments + 1).B, B);
end

equations
    assert(segments >= 1 && segments == round(segments), 'segments must be a whole number from 1 on');
    assert(volume > {0, 'm^3'}, 'volume must be greater than 0 m^3');
    assert(capacity > {0, 'J/K'}, 'capacity must be greater than 0 J/K');
    assert(t_metal > {0, 's'}, 't_metal must be greater than 0 s');
    assert(Kv > 0, 'Kv must be greater than 0');
end
```

Equations:

```scape
for k = 1:segments
    components(ExternalAccess = observe)
        plate(k) = piping.heating.absorber(area = area / segments, eta_0 = eta_0, a_1 = a_1, a_2 = a_2);
    end
    connections
        connect(plate(k).H, W(k));
        connect(G, plate(k).G);
        connect(T_air, plate(k).T_air);
    end
end

equations
    assert(area > {0, 'm^2'}, 'area must be greater than 0 m^2');
    assert(eta_0 > 0 && eta_0 < 1, 'eta_0 must be between 0 and 1');
    assert(a_1 >= {0, 'W/(m^2*K)'} && a_2 >= {0, 'W/(m^2*K^2)'}, 'a_1 and a_2 must be 0 or more');
    P == sum([plate.Q]);
end
```
