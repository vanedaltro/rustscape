<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# piping.systems

## `heating_circuit`

Heating of a flat over a day
A boiler warms two rooms with radiators and thermostatic valves, and a third with floor heating behind a mixing valve. The air outside is coldest at 6 h and warmest at 18 h.

**Assumptions:** those of its parts. The pipes between the boiler and the rooms run through a cellar that stays at T\_cellar.

**Equations:** those of its parts. piping.heating.heating\_curve says how warm the water has to be, and a controller sets the burner. A second one holds the
water of the floor at T\_floor with the mixing valve.
Mass: the expansion vessel takes up the water that becomes thinner, so none enters or leaves unless the safety valve opens.
Energy: that of its parts. The burner and both pumps bring it in, and the rooms and the cellar lose it.
Limits: it has no hot water for the taps, and neither sun nor people warm the rooms.
The default values are typical of an old flat of 60 m^2 in winter.

![Parts and connections of `heating_circuit`](diagrams/piping.systems.heating_circuit.svg)

| Output | Unit | Meaning |
| --- | --- | --- |
| `T_room_1` | `K` | Temperature of the first room, T1 |
| `T_room_2` | `K` | Temperature of the second room, T2 |
| `T_room_3` | `K` | Temperature of the third room, T3 |
| `fuel` | `kW*hr` | Energy of the fuel since the start, fuel |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `T_mean` | `0` | `degC` | Mean temperature of the air outside |
| `T_floor` | `35` | `degC` | Temperature of the water into the floor |
| `T_cellar` | `12` | `degC` | Temperature of the cellar |
| `Q_boiler` | `8` | `kW` | Largest heat flow of the boiler |
| `p_fill` | `2.5` | `bar` | Absolute pressure of the water at the start |
| `T_swing` | `5` | `K` | How far the air outside is above and below it in a day |

| Part | Component | Meaning |
| --- | --- | --- |
| `boiler` | [`piping.heating.boiler`](piping.heating.md#boiler) | at(1, 2) |
| `supply` | [`piping.pipes.insulated_pipe`](piping.pipes.md#insulated_pipe) | at(2, 2) |
| `back` | [`piping.pipes.insulated_pipe`](piping.pipes.md#insulated_pipe) | at(2, 5) |
| `vessel` | [`piping.storage.expansion_vessel`](piping.storage.md#expansion_vessel) | at(0, 5) |
| `safety` | [`piping.valves.safety_valve`](piping.valves.md#safety_valve) | at(1, 1) |
| `drain` | `foundation.thermal_liquid.elements.reservoir` | at(0, 1) |
| `pump` | [`piping.pumps.circulator`](piping.pumps.md#circulator) | at(3, 2) |
| `head` | `foundation.signal.sources.constant` | at(3, 1) |
| `valve_1` | [`piping.valves.thermostatic_valve`](piping.valves.md#thermostatic_valve) | at(4, 1) |
| `valve_2` | [`piping.valves.thermostatic_valve`](piping.valves.md#thermostatic_valve) | at(4, 3) |
| `radiator_1` | [`piping.heating.radiator`](piping.heating.md#radiator) | at(5, 1) |
| `radiator_2` | [`piping.heating.radiator`](piping.heating.md#radiator) | at(5, 3) |
| `mixer` | [`piping.valves.mixing_valve`](piping.valves.md#mixing_valve) | at(4, 5) |
| `floor_pump` | [`piping.pumps.circulator`](piping.pumps.md#circulator) | at(5, 5) |
| `fast` | `foundation.signal.sources.constant` | at(5, 6) |
| `floor` | [`piping.heating.floor_heating`](piping.heating.md#floor_heating) | at(6, 5) |
| `way_back` | [`piping.fittings.fitting`](piping.fittings.md#fitting) | at(3, 5) |
| `room_1` | [`piping.heating.room`](piping.heating.md#room) | at(6, 1) |
| `room_2` | [`piping.heating.room`](piping.heating.md#room) | at(6, 3) |
| `room_3` | [`piping.heating.room`](piping.heating.md#room) | at(7, 5) |
| `outside` | `foundation.thermal.sources.temperature` | at(8, 3) |
| `cellar` | `foundation.thermal.sources.constant_temperature` | at(2, 4) |
| `zero` | `foundation.thermal.elements.reference` | at(8, 6) |
| `weather` | `foundation.signal.sources.sine` | at(0, 0) |
| `curve` | [`piping.heating.heating_curve`](piping.heating.md#heating_curve) | at(1, 0) |
| `too_cold` | `foundation.signal.arithmetic.subtract` | at(2, 0) |
| `burn` | `foundation.signal.continuous.pi_controller` | at(3, 0) |
| `wanted` | `foundation.signal.sources.constant` | at(2, 7) |
| `mixed` | `foundation.thermal_liquid.sensors.temperature` | at(5, 7) |
| `too_cool` | `foundation.signal.arithmetic.subtract` | at(3, 7) |
| `turn` | `foundation.signal.continuous.pi_controller` | at(4, 7) |
| `meter` | `foundation.signal.continuous.integrator` | at(4, 0) |

Equations:

```scape
connections
    % Water
    connect(boiler.B, supply.A, safety.A);
    connect(safety.B, drain.A);
    connect(supply.B, pump.A, mixer.A);
    connect(pump.B, valve_1.A, valve_2.A);
    connect(valve_1.B, radiator_1.A);
    connect(valve_2.B, radiator_2.A);
    connect(mixer.AB, floor_pump.A, mixed.A);
    connect(floor_pump.B, floor.A);
    connect(floor.B, mixer.B, way_back.A);
    connect(way_back.B, radiator_1.B, radiator_2.B, back.A);
    connect(back.B, boiler.A, vessel.A);
    % Heat
    connect(radiator_1.H, valve_1.S, room_1.H);
    connect(radiator_2.H, valve_2.S, room_2.H);
    connect(floor.H, room_3.H);
    connect(room_1.O, room_2.O, room_3.O, outside.B);
    connect(cellar.B, supply.H, back.H, vessel.H, floor.L);
    connect(zero.H, outside.A, cellar.A);
    % Signals
    connect(weather.y, outside.S, curve.T_out);
    connect(curve.T_flow, too_cold.u1);
    connect(boiler.T, too_cold.u2);
    connect(too_cold.y, burn.u);
    connect(burn.y, boiler.u);
    connect(head.y, pump.u);
    connect(fast.y, floor_pump.u);
    connect(wanted.y, too_cool.u1);
    connect(mixed.S, too_cool.u2);
    connect(too_cool.y, turn.u);
    connect(turn.y, mixer.s);
    connect(boiler.P_fuel, meter.u);
    connect(meter.y, fuel);
end

equations
    T_room_1 == room_1.T;
    T_room_2 == room_2.T;
    T_room_3 == room_3.T;
end
```
