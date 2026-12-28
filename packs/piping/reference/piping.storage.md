<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# piping.storage

## `buffer_tank`

Buffer tank with layers
A tank full of water that is warm at the top and cold at the bottom. The pipes with warm water join it at A, and those with cold water at B.

**Assumptions:** the tank consists of layers of equal size, each well mixed. The water moves from layer to layer nearly without loss of pressure,
and loses rho v^2/2 at each port.

**Equations:** each layer is a foundation.thermal\_liquid.elements.constant\_volume\_chamber. Resting layers exchange heat by k area/distance, and if a lower one is warmer, 10 kW/K
mix them. Each gives off its share of K\_wall to H.
Mass: stores that of the water.
Energy: stores that of the water.
Limits: a border between warm and cold water that moves through the tank becomes about sqrt(layers) layers wide, wider than in a good tank. More layers make it sharper. The
jet of the water that enters does not mix the layers.
The default values are typical of a house with a heat pump or a wood boiler.

![Parts and connections of `buffer_tank`](diagrams/piping.storage.buffer_tank.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `S_top` | `K` | Temperature of the uppermost layer, top |
| `S_bottom` | `K` | Temperature of the lowest layer, bottom |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `volume` | `500` | `l` | Volume |
| `height` | `1.6` | `m` | Height |
| `layers` | `10` |  | Number of layers |
| `diameter` | `25` | `mm` | Inner diameter of both ports |
| `K_wall` | `2` | `W/K` | Conductance of all walls to H |
| `k_water` | `0.6` | `W/(m*K)` | Conductivity of water, or more to count the walls inside |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `T_top` | `293.15` | `K` | Temperature at the top at the start |
| `T_bottom` | `T_top` | `K` | Temperature at the bottom at the start |

| Part | Component | Meaning |
| --- | --- | --- |
| `neck_A` | [`piping.fittings.fitting`](piping.fittings.md#fitting) |  |
| `neck_B` | [`piping.fittings.fitting`](piping.fittings.md#fitting) |  |

Equations:

```scape
for k = 1:layers
    components(ExternalAccess = observe)
        layer(k) = foundation.thermal_liquid.elements.constant_volume_chamber(volume = volume / layers, p.value = p_start, ...
            T.value = T_top + (T_bottom - T_top) * (k - 1) / (layers - 1));
        skin(k) = foundation.thermal.elements.resistance(resistance = layers / (K_wall + {1e-9, 'W/K'}));
    end
    connections
        connect(layer(k).H, skin(k).A);
        connect(skin(k).B, H);
    end
end

for k = 1:layers - 1
    components(ExternalAccess = observe)
        down(k) = foundation.thermal_liquid.elements.flow_resistance(mdot_nominal = {1, 'kg/s'}, delta_p_nominal = {10, 'Pa'}, laminar_fraction = 0.1, ...
            port_area = volume / height, port_distance = {1000, 'm'});
        mix(k) = piping.storage.overturn(G_still = k_water * volume / height / (height / layers));
    end
    connections
        connect(layer(k).A, down(k).A);
        connect(down(k).B, layer(k + 1).A);
        connect(layer(k + 1).H, mix(k).A);
        connect(mix(k).B, layer(k).H);
    end
end

connections
    connect(A, neck_A.A);
    connect(neck_A.B, layer(1).A);
    connect(B, neck_B.A);
    connect(neck_B.B, layer(layers).A);
end

equations
    assert(volume > {0, 'm^3'} && height > {0, 'm'}, 'volume and height must be greater than 0');
    assert(layers >= 2 && layers == round(layers), 'layers must be a whole number from 2 on');
    assert(K_wall >= {0, 'W/K'}, 'K_wall must be 0 W/K or more');
    assert(k_water >= {0, 'W/(m*K)'}, 'k_water must be 0 W/(m*K) or more');
    S_top == layer(1).T;
    S_bottom == layer(layers).T;
end
```

## `closed_tank`

Closed tank with a cushion of gas
A vessel in which gas above the liquid is pressed together as liquid enters at A. It keeps up the pressure of a supply of water while the pump rests.

**Assumptions:** the walls are upright, the liquid rests and is well mixed, and the gas neither dissolves nor leaves.

**Equations:** the pressure of the gas is p\_gas ((V - V\_start)/(V - V\_liquid))^exponent, with an exponent of 1 for slow changes and 1.4 for very quick ones. That at the
bottom is higher by rho gravity level. The port and the end of the outflow are those of piping.storage.open\_tank.
Mass: stores rho area level.
Energy: stores that of the liquid and of its weight. The work on the gas counts as lost, and comes back when the gas pushes liquid out; what the gas keeps of
it and what it gives off as heat are not told apart.
Limits: the run stops when the vessel is nearly full. An empty vessel gives nothing, and there is a warning.
The default values are typical of a small waterworks of a house.

![Parts and connections of `closed_tank`](diagrams/piping.storage.closed_tank.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `level` | `m` | Level, level |
| `P` | `Pa` | Absolute pressure of the gas, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `area` | `0.2` | `m^2` | Area of the bottom |
| `height` | `1.5` | `m` | Height of the vessel |
| `level_start` | `0.5` | `m` | Level at the start |
| `p_gas` | `3` | `bar` | Absolute pressure of the gas at the start |
| `exponent` | `1.2` |  | Exponent of the change of the gas |
| `level_min` | `0.02` | `m` | Level below which the outflow ends |
| `diameter` | `25` | `mm` | Inner diameter of the port |
| `K_port` | `1` |  | Loss coefficient of the port |
| `K_wall` | `0` | `W/K` | Conductance of the walls to H |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `gravity` | `9.80665` | `m/s^2` | Acceleration of gravity |

| Part | Component | Meaning |
| --- | --- | --- |
| `pool` | `piping.storage.gas_pool` | at(2, 1) |
| `bottom` | `piping.storage.bottom_port` | at(1, 1) |

Equations:

```scape
connections
    connect(A, bottom.A);
    connect(bottom.B, pool.A);
    connect(pool.H, H);
    connect(pool.level, bottom.level, level);
    connect(pool.P, P);
end

equations
    assert(K_wall >= {0, 'W/K'}, 'K_wall must be 0 W/K or more');
    assert(level_min < height, 'level_min must be below height');
end
```

## `expansion_vessel`

Expansion vessel
A vessel with a membrane between gas and water. It takes up the water of a circuit that expands as it becomes warm, and so limits the pressure.

**Assumptions:** the gas keeps the temperature of its surroundings, and the membrane has no strength.

**Equations:** with p\_rest = p\_gas + p\_environment, the water fills V\_nominal (1 - p\_rest/p) above p\_rest and nothing below it, besides a dead volume.
Then the membrane rests on the port, and the pressure
falls steeply within half of the dead volume.
The pipe to it loses 1.5 rho v^2/2.
Mass: stores the water in it.
Energy: stores that of the water. The work p dV on the gas leaves as heat, because the gas does not become warmer, and comes back when the water leaves; it counts as lost.
Limits: water that enters keeps its warmth, and passes heat only to H. The part does not burst, but warns above p\_max.
The default values are typical of a house. piping.data\_sheets.expansion\_vessel finds the size.

![Parts and connections of `expansion_vessel`](diagrams/piping.storage.expansion_vessel.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `fill` |  | Share of the volume with water, fill |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_nominal` | `25` | `l` | Volume of the vessel |
| `p_gas` | `1` | `bar` | Pressure of the gas without water, above that of the air |
| `p_environment` | `101325` | `Pa` | Pressure of the air |
| `p_max` | `3` | `bar` | Highest pressure that is permitted, above that of the air |
| `dead` | `0.01` |  | Share of the volume that always has water |
| `K_wall` | `0.5` | `W/K` | Conductance from the water to H |
| `p_start` | `2.5e5` | `Pa` | Absolute pressure at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `diameter` | `20` | `mm` | Inner diameter of the pipe to the vessel |

| Part | Component | Meaning |
| --- | --- | --- |
| `neck` | [`piping.fittings.fitting`](piping.fittings.md#fitting) | at(1, 1) |
| `bag` | `piping.storage.bag` | at(2, 1) |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `lost_gas` |  |  | The gas has leaked out over the years |
| `lost_gas.left` | `0.3` |  | Pressure p\_gas that is left, as a share |

Equations:

```scape
connections
    connect(A, neck.A);
    connect(neck.B, bag.A);
    connect(bag.H, H);
    connect(bag.fill, fill);
end

equations
    assert(p_max > p_gas, 'p_max must be greater than p_gas');
    assert(bag.p - p_environment <= p_max, 'the pressure in the expansion vessel is above p_max; a safety valve could limit it', Action = simscape.enum.assert.action.warn);
end

faults
    fault lost_gas
        % The gas has leaked out over the years
        parameters
            left = 0.3;  % Pressure p_gas that is left, as a share
        end
        changes
            p_gas = p_gas * (1 - (1 - left) * severity);
        end
        equations
            assert(left > 0 && left <= 1, 'left must be above 0 and at most 1');
        end
    end
end
```

## `open_tank`

Open tank
A tank under air. Pipes at A end at its bottom, and those at T above its liquid, which falls in from there.

**Assumptions:** the walls are upright, the liquid rests and is well mixed, and it does not evaporate.

**Equations:** the pressure at the bottom is p\_environment + rho gravity level. The port A loses K rho v^2/2. What flows out at A is multiplied by a share that goes
from 1 at level\_min to 0 at an empty tank, as when air enters the pipe. What enters at T does so at the pressure of the air and brings its warmth.
Above height, liquid runs over the rim, whose length is that of a round tank, as over a sharp weir (G. Poleni). The walls give off heat to H.
Mass: stores rho area level. What runs over leaves the model.
Energy: stores that of the liquid and of its weight, and gives p\_environment times the change of its volume to the air.
Limits: an empty tank gives nothing, and the level does not become negative, so a pump behind it draws a vacuum until it stops or the run ends with a
message. Stop it with the output level. Warnings tell when the tank runs empty or over.
The default values are typical of a tank for rain water of 200 l.

![Parts and connections of `open_tank`](diagrams/piping.storage.open_tank.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `T` | `foundation.thermal_liquid.thermal_liquid` | T |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `level` | `m` | Level, level |
| `spill` | `kg/s` | What runs over the rim, spill |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `area` | `0.2` | `m^2` | Area of the bottom |
| `height` | `1` | `m` | Height of the walls |
| `level_start` | `0.5` | `m` | Level at the start |
| `level_min` | `0.02` | `m` | Level below which the outflow ends |
| `diameter` | `25` | `mm` | Inner diameter of both ports |
| `K_port` | `1` |  | Loss coefficient of the port A |
| `K_wall` | `0` | `W/K` | Conductance of the walls to H |
| `p_environment` | `101325` | `Pa` | Pressure of the air |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `gravity` | `9.80665` | `m/s^2` | Acceleration of gravity |

| Part | Component | Meaning |
| --- | --- | --- |
| `pool` | `piping.storage.open_pool` | at(2, 1) |
| `bottom` | `piping.storage.bottom_port` | at(1, 2) |
| `inlet` | `piping.storage.top_port` | at(1, 0) |
| `rim` | `piping.storage.overflow` | at(3, 0) |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `clogged` |  |  | Dirt narrows the port at the bottom |
| `clogged.left` | `0.2` |  | Area that is left, as a share |

Equations:

```scape
connections
    connect(A, bottom.A);
    connect(T, inlet.A);
    connect(bottom.B, inlet.B, pool.A, rim.A);
    connect(pool.H, H);
    connect(pool.level, bottom.level, rim.level, level);
    connect(rim.M, spill);
end

equations
    assert(K_wall >= {0, 'W/K'}, 'K_wall must be 0 W/K or more');
    assert(p_environment > {0, 'Pa'}, 'p_environment must be greater than 0 Pa');
    assert(level_min < height, 'level_min must be below height');
end

faults
    fault clogged
        % Dirt narrows the port at the bottom
        parameters
            left = 0.2;  % Area that is left, as a share
        end
        changes
            K_port = K_port / (1 - (1 - left) * severity)^2;
        end
        equations
            assert(left > 0 && left <= 1, 'left must be above 0 and at most 1');
        end
    end
end
```
