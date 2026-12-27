<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Thermal parts

Heat that is stored in bodies and flows between them.

- A heat flow is positive from `A` to `B`, and a temperature difference is that of `A` above `B`.
- A source puts heat into a body if its `A` is at the thermal reference and its `B` at the body.
- The reference is at 0 K. Connect sources and sensors to it, but not bodies.
- A heat flow is itself a power. Energy accounts show what leaves a part through its thermal ports under `heat/J`, and what the reference takes up as dissipated in the reference.

## `foundation.thermal`

### `thermal`

**Thermal.** Connected surfaces have one temperature, and the heat flows into a junction add up to zero. A heat flow is itself a power, so temperature times heat flow is not one.

| Variable | Kind | Unit |
|---|---|---|
| `T` | potential | `K` |
| `Q` | flow | `J/s` |

## `foundation.thermal.elements`

### `elements.conduction`

**Conduction.** Heat flow through a layer of a solid.

**Assumptions:** the layer is flat and even, and stores no heat.

**Equations:** Fourier's law, Q = th\_cond \* area / thickness \* T. Heat: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area` | `1e-4` | `m^2` | Area |
| `thickness` | `0.1` | `m` | Thickness of the layer |
| `th_cond` | `401` | `W/(m*K)` | Thermal conductivity |

Example: [A heated room behind a wall](#a-heated-room-behind-a-wall)

### `elements.contact`

**Thermal contact.** Heat flow between two surfaces that are pressed together. The better they fit, the more heat passes.

**Assumptions:** the conductance depends only on the pressure. Outside the table it has the value at the nearest end.

**Equations:** Q = h \* area \* T, where h is read from the table at the pressure P, with straight lines between the points. Heat: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |
| `P` | input | `Pa` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area` | `1e-4` | `m^2` | Area of contact |
| `pressure` | `[0, 0.1, 1, 10]` | `MPa` | Pressures of the table |
| `conductance` | `[100, 1000, 5000, 20000]` | `W/(m^2*K)` | Conductance at these pressures |

Example: [A chip on a cold plate, and a hot plate that radiates](#a-chip-on-a-cold-plate-and-a-hot-plate-that-radiates)

### `elements.convection`

**Convection.** Heat flow between a surface and a moving fluid.

**Assumptions:** the coefficient does not depend on temperature or flow.

**Equations:** Newton's law of cooling, Q = heat\_tr\_coeff \* area \* T. Heat: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area` | `1e-4` | `m^2` | Area of the surface |
| `heat_tr_coeff` | `20` | `W/(m^2*K)` | Heat transfer coefficient |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `fan_stopped` | | | The surface is cooled by still air only, which this counts as a share of the flow |
| `fan_stopped.share` | `0.2` |  | Heat transfer that is left, as a share |

Example: [A heated room behind a wall](#a-heated-room-behind-a-wall)

### `elements.mass`

**Thermal mass.** A body that becomes warmer as heat flows into it.

**Assumptions:** the whole body has one temperature, and its specific heat does not depend on it.

**Equations:** heat flow = mass \* sp\_heat \* rate of the temperature. Heat: stores mass \* sp\_heat \* change of the temperature.

| Port | Kind | Domain or unit |
|---|---|---|
| `M` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mass` | `1` | `kg` | Mass |
| `sp_heat` | `447` | `J/(kg*K)` | Specific heat |

Example: [A heated room behind a wall](#a-heated-room-behind-a-wall)

### `elements.perfect_insulator`

**Perfect insulator.** Closes a port through which no heat flows.

**Assumptions:** none.

**Equations:** the heat flow is zero at any temperature. Heat: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `H` | node | `foundation.thermal.thermal` |

Example: [A chip on a cold plate, and a hot plate that radiates](#a-chip-on-a-cold-plate-and-a-hot-plate-that-radiates)

### `elements.radiation`

**Radiation.** Heat exchange between two surfaces by radiation.

**Assumptions:** the surfaces are grey, and their emissivities and the view between them are contained in one coefficient. For black surfaces that see only each other it is the constant of Stefan and Boltzmann, 5.67e-8 W/(m^2\*K^4).

**Equations:** Q = rad\_tr\_coeff \* area \* (T\_A^4 - T\_B^4) with absolute temperatures. Heat: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area` | `1e-4` | `m^2` | Area |
| `rad_tr_coeff` | `4e-8` | `W/(m^2*K^4)` | Radiation coefficient |

Example: [A chip on a cold plate, and a hot plate that radiates](#a-chip-on-a-cold-plate-and-a-hot-plate-that-radiates)

### `elements.reference`

**Thermal reference.** Absolute zero, from which temperatures are measured.

**Assumptions:** any heat can flow into it.

**Equations:** the temperature of the port is 0 K. Heat: takes whatever arrives. Connect it to sources and sensors, not to bodies.

| Port | Kind | Domain or unit |
|---|---|---|
| `H` | node | `foundation.thermal.thermal` |

Example: [A heated room behind a wall](#a-heated-room-behind-a-wall)

### `elements.resistance`

**Thermal resistance.** Heat flow in proportion to a temperature difference.

**Assumptions:** the resistance does not depend on temperature.

**Equations:** T = resistance \* Q. Heat: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `resistance` | `1` | `K/W` | Thermal resistance |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `loosened` | | | The parts do not touch well any more |
| `loosened.factor` | `5` |  | Resistance relative to that before |

Example: [A heated room behind a wall](#a-heated-room-behind-a-wall)

### `elements.split_mass`

**Thermal mass that splits a network.** A body that becomes warmer as heat flows into it. It separates the parts of a network at its two ports: what one side does reaches the other a time \`delay\_time\` later, so that both can be computed separately, each with its own steps.

**Assumptions:** it is a line in which waves travel, so that it also has an inertia of the heat flow 4\*delay\_time^2/(mass\*sp\_heat). That is the error of this coupler. It grows with the square of \`delay\_time\`, never adds energy, and shows as \`gap\`, the difference between the temperature of one port now and that of the other a time \`delay\_time\` ago. Without the error, both would be equal. If it exceeds \`limit\`, the run stops.

**Equations:** T1 - z\*Q1 = s1 and delay\_time\*der(s1) = T2(t - delay\_time) + z\*Q2(t - delay\_time) - s1, and the same with 1 and 2 exchanged, where z = 2\*delay\_time/(mass\*sp\_heat). The lag of s1 is half of the way of a wave, and smooths jumps so that they do not go to and fro.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mass` | `1` | `kg` | Mass |
| `sp_heat` | `447` | `J/(kg*K)` | Specific heat |
| `delay_time` | `1` | `s` | Time after which one side feels the other |
| `limit` | `inf` | `K` | Largest error that is permitted |
| `T_start` | `300` | `K` | Temperature at the start |

Example: [A heated wall that splits what is on its two sides](#a-heated-wall-that-splits-what-is-on-its-two-sides)

## `foundation.thermal.sensors`

### `sensors.heat_flow`

**Heat flow sensor.** Shows the heat flow from A to B.

**Assumptions:** the sensor stores no heat and has no resistance.

**Equations:** H = Q, and both ports have the same temperature. Heat: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |
| `H` | output | `W` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `W` | Added to it |

Example: [A heated room behind a wall](#a-heated-room-behind-a-wall)

### `sensors.temperature`

**Temperature sensor.** Shows how much warmer A is than B.

**Assumptions:** the sensor takes no heat.

**Equations:** S = T\_A - T\_B. If B is at a thermal reference, this is the absolute temperature of A. Heat: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |
| `S` | output | `K` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `K` | Added to it |

Example: [A heated wall that splits what is on its two sides](#a-heated-wall-that-splits-what-is-on-its-two-sides)

## `foundation.thermal.sources`

### `sources.constant_heat_flow`

**Constant heat flow source.** Moves a fixed heat flow from A to B.

**Assumptions:** the source works against any temperature difference.

**Equations:** Q = Q0. If A is at a thermal reference, B is heated by it. Heat: passes on all of it; what comes from the reference is new to the model.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `Q0` | `1` | `W` | Heat flow |

Example: [A heated room behind a wall](#a-heated-room-behind-a-wall)

### `sources.constant_temperature`

**Constant temperature source.** Keeps B warmer than A by a fixed value.

**Assumptions:** the source supplies any heat flow.

**Equations:** T\_B - T\_A = T0. If A is at a thermal reference, this is the absolute temperature of B. Heat: passes on all of it; what comes from the reference is new to the model.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T0` | `293.15` | `K` | Temperature of B above A |

Example: [A heated room behind a wall](#a-heated-room-behind-a-wall)

### `sources.heat_flow`

**Heat flow source.** Moves a heat flow that follows a signal from A to B.

**Assumptions:** the source works against any temperature difference.

**Equations:** Q = S. If A is at a thermal reference, B is heated by it. Heat: passes on all of it; what comes from the reference is new to the model.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |
| `S` | input | `W` |

Example: [A chip on a cold plate, and a hot plate that radiates](#a-chip-on-a-cold-plate-and-a-hot-plate-that-radiates)

### `sources.temperature`

**Temperature source.** Keeps B warmer than A by the value of a signal.

**Assumptions:** the source supplies any heat flow.

**Equations:** T\_B - T\_A = S. If A is at a thermal reference, this is the absolute temperature of B. Heat: passes on all of it; what comes from the reference is new to the model.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal.thermal` |
| `B` | node | `foundation.thermal.thermal` |
| `S` | input | `K` |

Example: [A chip on a cold plate, and a hot plate that radiates](#a-chip-on-a-cold-plate-and-a-hot-plate-that-radiates)

## Examples

### A chip on a cold plate, and a hot plate that radiates

```scape
import foundation.thermal.elements.*;

component cooled_chip
% A chip on a cold plate, and a hot plate that radiates
% The chip is pressed on the cold plate, and no heat leaves it on the other side.
% The hot plate faces the cold one without touching it.
  components
    power = foundation.signal.sources.constant(c = {100, 'W'});
    losses = foundation.thermal.sources.heat_flow;
    chip = mass(mass = {0.01, 'kg'}, sp_heat = {500, 'J/(kg*K)'});
    lid = perfect_insulator;
    pressure = foundation.signal.sources.constant(c = {1, 'MPa'});
    joint = contact(area = {0.01, 'm^2'});
    plate = foundation.thermal.sources.constant_temperature(T0 = {300, 'K'});
    setting = foundation.signal.sources.constant(c = {500, 'K'});
    hot = foundation.thermal.sources.temperature;
    gap = radiation(area = {1, 'm^2'}, rad_tr_coeff = {5e-8, 'W/(m^2*K^4)'});
    thermometer = foundation.thermal.sensors.temperature;
    zero = reference;
  end
  connections
    connect(power.y, losses.S);
    connect(pressure.y, joint.P);
    connect(setting.y, hot.S);
    connect(losses.B, chip.M, lid.H, joint.A, thermometer.A);
    connect(joint.B, plate.B, gap.B);
    connect(hot.B, gap.A);
    connect(losses.A, plate.A, hot.A, thermometer.B, zero.H);
  end
end
```

After 10 s, `thermometer.S` is 302.00 K and `gap.Q` is 2720.0 W.

### A heated room behind a wall

```scape
import foundation.thermal.elements.*;

component heated_room
% A heated room behind a wall
% The heat passes from the air to the wall, through the wall, and through a thin
% layer outside, where it is freezing. Together they have 0.04 K/W.
  components
    heater = foundation.thermal.sources.constant_heat_flow(Q0 = {1000, 'W'});
    room = mass(mass = {10, 'kg'}, sp_heat = {1000, 'J/(kg*K)'}, T = {293.15, 'K'});
    inside = convection(area = {10, 'm^2'}, heat_tr_coeff = {10, 'W/(m^2*K)'});
    wall = conduction(area = {10, 'm^2'}, thickness = {0.1, 'm'}, th_cond = {0.5, 'W/(m*K)'});
    meter = foundation.thermal.sensors.heat_flow;
    layer = resistance(resistance = {0.01, 'K/W'});
    outside = foundation.thermal.sources.constant_temperature(T0 = {273.15, 'K'});
    zero = reference;
  end
  connections
    connect(heater.B, room.M, inside.A);
    connect(inside.B, wall.A);
    connect(wall.B, meter.A);
    connect(meter.B, layer.A);
    connect(layer.B, outside.B);
    connect(heater.A, outside.A, zero.H);
  end
end
```

After 10000 s, `room.T` is 40.00 degC and `meter.H` is 1000.0 W.

### A heated wall that splits what is on its two sides

```scape
import foundation.thermal.elements.*;

component split_wall
    % A heated wall that splits what is on its two sides
    % The wall is a body between a heater and the air outside, and both sides can also be
    % computed apart: `rustscape run --split --interval 60`. At the end all heat goes through the
    % outer resistance: 280 K + 50 W * 0.4 K/W.
        % Run: 20 h
    % Expect: thermometer.S = 300.00 K
    components
        heater = foundation.thermal.sources.constant_heat_flow(Q0 = {50, 'W'});
        inside = resistance(resistance = {0.1, 'K/W'});
        wall = split_mass(mass = {20, 'kg'}, sp_heat = {800, 'J/(kg*K)'}, T_start = {285, 'K'}, ...
            delay_time = {10, 's'});
        outside = resistance(resistance = {0.4, 'K/W'});
        air = foundation.thermal.sources.constant_temperature(T0 = {280, 'K'});
        thermometer = foundation.thermal.sensors.temperature;
        zero = reference;
        zero_outside = reference;
    end
    connections
        connect(heater.B, inside.A);
        connect(inside.B, wall.A);
        connect(wall.B, outside.A, thermometer.A);
        connect(outside.B, air.B);
        connect(heater.A, zero.H);
        connect(air.A, thermometer.B, zero_outside.H);
    end
end
```

After 20 h, `thermometer.S` is 300.00 K.
