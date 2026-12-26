<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# fluid\_power.systems

## `clamping_cycle`

Pneumatic clamp
A regulator feeds a valve with five ports that moves a cylinder out and back. On its way out the rod meets a
workpiece and presses on it. Two speed controllers throttle the air that leaves the cylinder.

**Assumptions:** the supply and the room are so large that their pressures stay the same. The pipes are short: their
volume counts as part of the cylinder and of the tank behind the regulator. The workpiece is a stiff spring with some damping.
The seals of the cylinder hold the rod at rest until a force overcomes them.

**Equations:** those of its parts. force is the force on the workpiece.
Energy: the supply gives the enthalpy of the air. The work of the piston becomes heat in friction and in the
workpiece.
Limits: the solenoid is not part of it; fluid\_power.control.solenoid can give the command.
The default values are typical of a clamp with a bore of 40 mm.

![Parts and connections of `clamping_cycle`](diagrams/fluid_power.systems.clamping_cycle.svg)

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | Command, 0 open and 1 clamped, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `x` | `m` | Position of the rod, x |
| `force` | `N` | Force on the workpiece, F |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `p_supply` | `8` | `bar` | Absolute pressure of the supply |
| `p_clamp` | `5` | `bar` | Pressure above the room at which the regulator is closed |
| `way` | `80` | `mm` | Way of the rod to the workpiece |
| `mass` | `2` | `kg` | Mass that moves |
| `bore` | `40` | `mm` | Diameter of the piston |
| `stroke` | `0.1` | `m` | Stroke of the cylinder |
| `stiffness` | `2e6` | `N/m` | Stiffness of the workpiece |
| `damping` | `2000` | `N*s/m` | Damping of the workpiece |
| `opening` | `0.5` |  | Share of both speed controllers that is open |
| `friction` | `foundation.enum.friction_model.modechart` | `foundation.enum.friction_model`: `smooth`, `modechart` | Behaviour of the friction in the cylinder at rest |

| Part | Component | Meaning |
| --- | --- | --- |
| `supply` | `foundation.gas.elements.reservoir` | at(1, 3) |
| `room` | `foundation.gas.elements.reservoir` | at(4, 5) |
| `regulator` | [`fluid_power.pneumatics.regulator`](fluid_power.pneumatics.md#regulator) | at(2, 3) |
| `store` | `foundation.gas.elements.constant_volume_chamber` | at(3, 3) |
| `spool` | [`fluid_power.control.spool`](fluid_power.control.md#spool) | at(3, 1) |
| `valve` | [`fluid_power.pneumatics.valve_5_2`](fluid_power.pneumatics.md#valve_5_2) | at(4, 3) |
| `screw` | `foundation.signal.sources.constant` | at(4, 1) |
| `out` | [`fluid_power.pneumatics.speed_controller`](fluid_power.pneumatics.md#speed_controller) | at(5, 4) |
| `back` | [`fluid_power.pneumatics.speed_controller`](fluid_power.pneumatics.md#speed_controller) | at(5, 2) |
| `cylinder` | [`fluid_power.pneumatics.cylinder`](fluid_power.pneumatics.md#cylinder) | at(6, 3) |
| `walls` | `foundation.thermal.sources.constant_temperature` | at(6, 5) |
| `arm` | `foundation.mechanical.translational.mass` | at(7, 3) |
| `work` | `foundation.mechanical.translational.hard_stop` | at(8, 3) |

Equations:

```scape
connections
    connect(u, spool.u);
    connect(spool.s, valve.s);
    connect(supply.A, regulator.P);
    connect(regulator.A, store.A, valve.P);
    connect(room.A, regulator.R, valve.RA, valve.RB);
    connect(valve.A, back.B);
    connect(back.A, cylinder.A);
    connect(valve.B, out.B);
    connect(out.A, cylinder.B);
    connect(screw.y, out.s, back.s);
    connect(cylinder.H, walls.B);
    connect(walls.A, *);
    connect(cylinder.R, arm.M, work.R);
    connect(cylinder.C, work.C, *);
    connect(cylinder.x, x);
end

equations
    assert(way > {0, 'm'} && way < stroke, 'way must be above 0 m and below stroke');
    force == work.f;
end
```

## `lifting_circuit`

Hydraulic circuit that lifts, holds and lowers a load
A motor drives a pump with a pressure compensator. A proportional valve leads the oil to a cylinder with a load on its rod:
u = 1 lifts it and u = -1 lowers it. With u = 0, a counterbalance valve holds the load, because the middle
position of the valve empties both lines into the tank. The oil returns through a filter.

**Assumptions:** the motor keeps its speed, and the oil its temperature. The pipes are short: each is a volume
without friction or inertia. The seals of the cylinder hold the load at rest until a force overcomes them.

**Equations:** those of its parts, and of the weight of the load.
Energy: the motor gives work, which lifts the load and otherwise becomes heat. work\_in is its power and heat that of
all losses in the oil and at the seals, without the stops of the cylinder.
Limits: the load must not push harder than p\_hold allows. The relief valve only protects; the pump turns back before.
The default values are typical of a small lifting table for 1 t.

![Parts and connections of `lifting_circuit`](diagrams/fluid_power.systems.lifting_circuit.svg)

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | Command from -1 (down) to 1 (up), u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `x` | `m` | Height of the load, x |
| `work_in` | `W` | Power of the motor, in |
| `heat` | `W` | Power of all losses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `load` | `1000` | `kg` | Mass of the load |
| `speed` | `1500` | `rpm` | Speed of the motor |
| `displacement` | `16` | `cm^3/rev` | Displacement of the pump |
| `p_pump` | `110` | `bar` | Pressure at which the pump turns back |
| `p_relief` | `140` | `bar` | Pressure at which the relief valve begins to open |
| `p_hold` | `70` | `bar` | Pressure at which the counterbalance valve opens without a pilot |
| `pilot_ratio` | `1.5` |  | Its pilot ratio; a high one makes the load jerk |
| `area_valve` | `12` | `mm^2` | Area of each way of the proportional valve |
| `bore` | `50` | `mm` | Diameter of the piston |
| `rod` | `28` | `mm` | Diameter of the rod |
| `stroke` | `0.6` | `m` | Stroke of the cylinder |
| `x_start` | `0.05` | `m` | Height at the start |
| `friction` | `foundation.enum.friction_model.modechart` | `foundation.enum.friction_model`: `smooth`, `modechart` | Behaviour of the friction in the cylinder at rest |

| Part | Component | Meaning |
| --- | --- | --- |
| `oil` | [`fluid_power.liquids.oil`](fluid_power.liquids.md#oil) | at(1, 6) |
| `motor` | `foundation.mechanical.sources.constant_angular_velocity` | at(1, 4) |
| `pump` | [`fluid_power.machines.compensated_pump`](fluid_power.machines.md#compensated_pump) | at(2, 4) |
| `tank` | [`fluid_power.storage.tank`](fluid_power.storage.md#tank) | at(2, 6) |
| `supply` | `foundation.isothermal_liquid.elements.constant_volume_chamber` | at(3, 3) |
| `relief` | [`fluid_power.valves.relief_valve`](fluid_power.valves.md#relief_valve) | at(3, 5) |
| `spool` | [`fluid_power.control.spool`](fluid_power.control.md#spool) | at(3, 1) |
| `valve` | [`fluid_power.valves.valve_4_3`](fluid_power.valves.md#valve_4_3) | at(4, 3) |
| `filter` | [`fluid_power.storage.filter`](fluid_power.storage.md#filter) | at(4, 6) |
| `line_A` | `foundation.isothermal_liquid.elements.constant_volume_chamber` | at(5, 4) |
| `line_B` | `foundation.isothermal_liquid.elements.constant_volume_chamber` | at(5, 2) |
| `holder` | [`fluid_power.valves.counterbalance_valve`](fluid_power.valves.md#counterbalance_valve) | at(6, 4) |
| `cylinder` | [`fluid_power.cylinders.cylinder`](fluid_power.cylinders.md#cylinder) | at(7, 3) |
| `weight` | `foundation.mechanical.translational.weighted_mass` | at(8, 3) |

Equations:

```scape
connections
    connect(u, spool.u);
    connect(spool.s, valve.s);
    connect(motor.R, pump.R);
    connect(motor.C, pump.C, *);
    connect(oil.A, tank.A, pump.A, relief.B, filter.B);
    connect(pump.B, supply.A, relief.A, valve.P);
    connect(valve.T, filter.A);
    connect(valve.A, line_A.A, holder.B);
    connect(valve.B, line_B.A, holder.X, cylinder.B);
    connect(holder.A, cylinder.A);
    connect(cylinder.R, weight.M);
    connect(cylinder.C, *);
    connect(cylinder.x, x);
end

equations
    work_in == pump.t * pump.w;
    heat == pump.heat + relief.heat + valve.heat + filter.heat + holder.heat + cylinder.heat;
end
```

## `power_unit`

Hydraulic power unit that warms up
A pump drives oil round through a throttle, which stands for the work and its losses, back to the tank. All power
of the motor warms the oil, which becomes thinner, until the walls of the tank give off as much heat.

**Assumptions:** the motor keeps its speed. Only the tank gives off heat.

**Equations:** those of its parts. In the end the oil is warmer than the room by the power over the
conductance of the tank.
Energy: the motor gives work\_in, all of which becomes heat.
Limits: the inertia of the oil and the heat stored in metal are left out.
The default values are typical of a unit with 1 kW and 40 l.

![Parts and connections of `power_unit`](diagrams/fluid_power.systems.power_unit.svg)

| Output | Unit | Meaning |
| --- | --- | --- |
| `T` | `K` | Temperature of the oil in the tank, T |
| `work_in` | `W` | Power of the motor, in |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `speed` | `1500` | `rpm` | Speed of the motor |
| `displacement` | `8` | `cm^3/rev` | Displacement of the pump |
| `area` | `3.2` | `mm^2` | Area of the throttle |
| `p_relief` | `120` | `bar` | Pressure at which the relief valve begins to open |
| `K` | `20` | `W/K` | Conductance of the walls of the tank |
| `T_room` | `293.15` | `K` | Temperature of the room and of the oil at the start |

| Part | Component | Meaning |
| --- | --- | --- |
| `oil` | [`fluid_power.thermal.oil`](fluid_power.thermal.md#oil) | at(1, 3) |
| `motor` | `foundation.mechanical.sources.constant_angular_velocity` | at(1, 1) |
| `pump` | [`fluid_power.thermal.variable_pump`](fluid_power.thermal.md#variable_pump) | at(2, 1) |
| `line` | `foundation.thermal_liquid.elements.constant_volume_chamber` | at(3, 1) |
| `relief` | `foundation.thermal_liquid.elements.pressure_relief_valve` | at(4, 3) |
| `throttle` | [`fluid_power.thermal.throttle`](fluid_power.thermal.md#throttle) | at(4, 2) |
| `tank` | [`fluid_power.thermal.tank`](fluid_power.thermal.md#tank) | at(2, 3) |
| `room` | `foundation.thermal.sources.constant_temperature` | at(3, 4) |

Equations:

```scape
connections
    connect(motor.R, pump.R);
    connect(motor.C, pump.C, *);
    connect(oil.A, tank.A, pump.A, throttle.B, relief.B);
    connect(pump.B, line.A, throttle.A, relief.A);
    connect(tank.H, room.B);
    connect(room.A, *);
end

equations
    T == tank.T;
    work_in == pump.t * pump.w;
end
```
