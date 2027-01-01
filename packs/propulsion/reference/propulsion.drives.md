<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# propulsion.drives

## `aeroplane`

Drive of an aeroplane
One drive on a battery, from the cells to the thrust, over a flight that is given as signals: thrust or throttle, speed
of the air and height. propulsion.flights.flight makes them from a table.

**Assumptions:** those of propulsion.drives.propeller\_drive and of the battery.

**Equations:** those of the parts. The air has the density of the standard atmosphere at the height, and its temperature
cools battery, controller and motor. The account has the energy of the cells and where it went, in W\*hr; E\_pull is the work of the thrust on the way of the
aircraft. flight\_time is the time until the battery is empty.
The controller does not brake the motor with the default of braking, so that the propeller turns in the wind when the throttle is zero.
Energy: that of the parts. The heat leaves into the air.
Limits: no motion of the aircraft, no wings and no body: the thrust of the table must suit speed and climb. A demand of 0 N holds the thrust
at zero, for which the motor still turns. A demand below 0 N is followed only as far as the wind can brake with the propeller; beyond that, the run warns.
The cooling does not change with the speed of the air. A propeller that stands in the wind does not start by itself.
It was not compared with a measurement.
The default values are our own, typical of an aeroplane of 2 kg with four cells of 5 A\*hr and a propeller of 10 inches.

![Parts and connections of `aeroplane`](diagrams/propulsion.drives.aeroplane.svg)

| Input | Unit | Meaning |
| --- | --- | --- |
| `height` | `m` | Height above the sea, h |
| `speed` | `m/s` | Speed of the air from the front, v |
| `demand` | `N` | Thrust, F |
| `throttle` |  | Throttle from 0 to 1, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `missing` | `N` | Thrust that the drives cannot give, added up, missing |
| `current` | `A` | Current of the battery, i |
| `voltage` | `V` | Voltage of the battery, v |
| `soc` |  | State of charge of its emptiest cell, soc |
| `time_left` | `s` | Time until it is empty if nothing changes, left |
| `flight_time` | `s` | Time until it was empty, or until now, t |
| `T_battery` | `K` | Temperature of its hottest cell, Tb |
| `T_controller` | `K` | Temperature of the hottest controller, Tc |
| `T_motor` | `K` | Temperature of the hottest winding, Tm |
| `thrust` | `N` | Thrust, F |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `series` | `4` |  | Cells in series |
| `parallel` | `1` |  | Such rows in parallel |
| `capacity` | `5` | `A*hr` | Charge of a cell |
| `discharge_rate` | `30` |  | Largest current of a cell, as a multiple of its capacity in one hour |
| `lead_resistance` | `1.5` | `mOhm` | Resistance of leads and connector of the battery |
| `separate_cells` | `false` | `true or false` | Compute each cell for itself, so that one can differ or fail? |
| `capacity_factors` | `ones(1, series * parallel)` | `1 by 4 array` | Capacity of each cell relative to capacity, with separate\_cells |
| `cell_factors` | `ones(1, series * parallel)` | `1 by 4 array` | Resistance of each cell relative to the usual one, with separate\_cells |
| `soc_start` | `1` |  | State of charge at the start |
| `v_min` | `3.3` | `V` | Lowest voltage of a cell |
| `V_low` | `series * v_min` | `V` | Voltage of the battery below which the controllers reduce the power |
| `P_equipment` | `5` | `W` | Power of everything besides the drives |
| `offset` | `0` | `K` | Temperature of the air above that of the standard atmosphere |
| `T_start` | `{288.15, 'K'} + offset` | `K` | Temperature of battery, controllers and motors at the start |
| `follows` | `goal.thrust` | [`propulsion.drives.goal`](propulsion.drives.md#goal): `thrust`, `throttle` | What it follows: a thrust or a throttle |
| `model` | `propulsion.controllers.detail.averages` | [`propulsion.controllers.detail`](propulsion.controllers.md#detail): `averages`, `commutation`, `pulses` | How closely controller and motor are modelled |
| `braking` | `false` | `true or false` | May the controller brake the motor? |
| `K_v` | `900` | `rpm/V` | Speed of the motor for each volt without load |
| `R_line` | `0.1` | `Ohm` | Resistance between two terminals of the motor at 20 degC |
| `V_0` | `10` | `V` | Voltage for I\_0 |
| `I_0` | `0.6` | `A` | Current of the motor without load at V\_0 |
| `I_motor` | `18` | `A` | Largest current that the motor carries for long |
| `poles` | `14` |  | Number of magnets of the motor |
| `motor_mass` | `60` | `g` | Mass of the motor |
| `diameter` | `254` | `mm` | Diameter of the propeller |
| `advance` | `[0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9]` | `1 by 10 array` | Advance ratios of its curves |
| `C_T` | `[0.110, 0.104, 0.095, 0.082, 0.066, 0.047, 0.025, 0, -0.027, -0.055]` | `1 by 10 array` | Coefficient of thrust at each advance ratio |
| `C_P` | `[0.045, 0.046, 0.046, 0.044, 0.040, 0.033, 0.023, 0.010, -0.005, -0.022]` | `1 by 10 array` | Coefficient of power at each advance ratio |
| `blade_inertia` | `5e-5` | `kg*m^2` | Moment of inertia of the propeller |
| `I_most` | `30` | `A` | Largest current of the motor that the controller allows |
| `w_start` | `0` | `rad/s` | Speed of the motors at the start |
| `throttle_start` | `0` |  | Throttle at the start |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `E_cells` | `0` | `W*hr` | Energy from the cells |
| `E_battery` | `0` | `W*hr` | Lost in the cells and their leads |
| `E_equipment` | `0` | `W*hr` | For the other equipment |
| `E_wires` | `0` | `W*hr` | Lost in the wires to the controllers |
| `E_conduction` | `0` | `W*hr` | Lost in the switches while they conduct |
| `E_switching` | `0` | `W*hr` | Lost by edges of the pulses and dead time |
| `E_buffer` | `0` | `W*hr` | Lost in the capacitors of the controllers |
| `E_winding` | `0` | `W*hr` | Lost in the windings of the motors |
| `E_iron` | `0` | `W*hr` | Lost in their iron |
| `E_bearings` | `0` | `W*hr` | Lost in their bearings |
| `E_pull` | `0` | `W*hr` | Work of the thrust: thrust times speed of the air |
| `E_wake` | `0` | `W*hr` | Lost in the air behind the propellers |
| `E_open` | `0` | `W*hr` | What is stored or not accounted for |
| `steady_v` | `0` | `V` | Voltage of the battery without short changes |
| `steady_cell` | `0` | `V` | That of its lowest group |
| `empty` | `0` |  | 1 when the battery is empty |
| `emptied` | `0` | `s` | When it became empty |

| Part | Component | Meaning |
| --- | --- | --- |
| `others` | `vehicle.storage.power_load` | at(0, 2) |
| `air` | [`propulsion.air.atmosphere`](propulsion.air.md#atmosphere) | at(1, 1) |
| `outside` | `foundation.thermal.sources.temperature` | at(1, 3) |
| `pack` | [`propulsion.batteries.polymer_pack`](propulsion.batteries.md#polymer_pack) | at(1, 2) |
| `pack` | [`propulsion.batteries.polymer_pack`](propulsion.batteries.md#polymer_pack) | at(1, 2) |
| `drive` | [`propulsion.drives.propeller_drive`](propulsion.drives.md#propeller_drive) | at(2, 2) |

Equations from `propulsion.drives.energy_account`:

```scape
equations
    der(E_terminals) == P_battery;
    der(E) == [P_heat, P_others, losses];
    E_cells == E_terminals + E(1);
    [E_battery, E_equipment, E_wires, E_conduction, E_switching, E_buffer, E_winding, E_iron, E_bearings, E_pull, E_wake] == E;
    E_open == E_cells - sum(E);
end
```

Equations from `propulsion.drives.aircraft`:

```scape
if separate_cells
    components
        pack = propulsion.batteries.separate_cells(series = series, parallel = parallel, capacity = capacity, discharge_rate = discharge_rate, ...
            lead_resistance = lead_resistance, capacity_factors = capacity_factors, cell_factors = cell_factors, ...
            soc_start = soc_start * ones(1, series * parallel), v_min = v_min, T_start = T_start);  % at(1, 2)
    end
else
    components
        pack = propulsion.batteries.polymer_pack(series = series, parallel = parallel, capacity = capacity, discharge_rate = discharge_rate, ...
            lead_resistance = lead_resistance, soc_start = soc_start, v_min = v_min, T_start = T_start);  % at(1, 2)
    end
    equations
        assert(all(capacity_factors == 1) && all(cell_factors == 1), 'capacity_factors and cell_factors need separate_cells = true');
    end
end

connections
    connect(height, air.height);
    connect(air.T, outside.S);
    connect(outside.A, *);
    connect(pack.H, outside.B);
    connect(pack.p, others.p);
    connect(pack.n, others.n, *);
    connect(pack.current, current);
    connect(pack.soc, soc);
    connect(pack.T, T_battery);
end

events
    when initialevent && (steady_v < V_low || steady_cell < v_min)
        empty = 1;
        emptied = time;
    elsewhen edge(steady_v < V_low || steady_cell < v_min) && empty < 0.5
        empty = 1;
        emptied = time;
    end
end

equations
    assert(V_low > {0, 'V'}, 'V_low must be greater than 0 V');
    voltage == pack.v;
    P_battery == pack.v * pack.current;
    P_heat == pack.heat;
    P_others == others.v * others.i;
    {5, 's'} * der(steady_v) == pack.v - steady_v;
    {5, 's'} * der(steady_cell) == pack.cell_v - steady_cell;
    time_left == pack.usable / max(pack.current, parallel * capacity / {100, 'hr'});
    flight_time == (if empty > 0.5, emptied else time end);
end

equations(Initial = true)
    steady_v == pack.v;
    steady_cell == pack.cell_v;
end
```

Equations:

```scape
if follows == goal.thrust
    inputs
        demand = {0, 'N'};  % Thrust, F:left
    end
    connections
        connect(demand, drive.demand);
    end
else
    inputs
        throttle = 0;  % Throttle from 0 to 1, u:left
    end
    connections
        connect(throttle, drive.throttle);
    end
end

connections
    connect(pack.p, drive.p);
    connect(pack.n, drive.n);
    connect(outside.B, drive.H);
    connect(speed, drive.speed);
    connect(air.density, drive.density);
    connect(air.sound, drive.sound);
    connect(drive.thrust, thrust);
    connect(drive.missing, missing);
    connect(drive.T_motor, T_motor);
    connect(drive.T_controller, T_controller);
end

equations
    losses == drive.losses;
end
```

## `goal`

What a drive follows

| Choice | Value | Meaning |
| --- | --- | --- |
| `thrust` | `1` | A thrust, for which a control in the drive finds the throttle |
| `throttle` | `2` | A throttle from 0 to 1 |

## `propeller_drive`

Drive from the battery to the thrust
Wires, a speed controller with six steps, a brushless motor and a propeller. It follows a thrust or a throttle, in air
whose density and speed are signals. The motor is given by the numbers of its data sheet.

**Assumptions:** those of the parts, and those of propulsion.motors.data\_sheet for what the numbers do not say. The air flows along
the axis of the propeller with the signal speed, and nothing moves but the rotor. With count above 1, the drive stands for so many
equal ones: one is computed, and the others take the same current from the battery. That is exact as long as all are equal.

**Equations:** those of the parts. With follows = thrust, propulsion.drives.thrust\_control finds the throttle for the share
demand/count of each propeller, and propulsion.drives.shortage warns if the drive cannot give it. losses are the powers of all
count drives in this order: wires, conduction and switching of the controller, its capacitor, winding, iron, bearings,
thrust times the speed of the air, and what else the propeller gives to the air.
Energy: stores that of the parts. What the drives give to the air leaves the model; heat of the controller and the motor leaves at H, but only
that of the one drive that is computed.
Limits: averages are for whole flights. The other two depths are for tenths and hundredths of a second, as propulsion.controllers.speed\_controller says,
and need v\_start near the voltage of the battery. The cooling of the motor does not change with the speed of the propeller or the density
of the air. Demands that change faster than about 0.3 s are followed with a delay.
It was not compared with a measurement.
The default values are our own, typical of a propeller of 10 inches, a motor of 60 g and four cells in series.

![Parts and connections of `propeller_drive`](diagrams/propulsion.drives.propeller_drive.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `speed` | `m/s` | Speed of the air along the axis, from the front, v |
| `density` | `kg/m^3` | Density of the air, rho |
| `sound` | `m/s` | Speed of sound, a |
| `demand` | `N` | Thrust of all drives together, F |
| `throttle` |  | Throttle from 0 to 1, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `thrust` | `N` | Thrust of all drives, F |
| `missing` | `N` | Thrust that they cannot give, missing |
| `power` | `W` | Power that all drives take from the battery, P |
| `losses` | `1 by 9 array W` | Where the power of all drives goes, losses |
| `w` | `rad/s` | Speed of the motor, w |
| `given` |  | Throttle that the controller gets, u |
| `T_motor` | `K` | Temperature of the winding, Tm |
| `T_controller` | `K` | Temperature of the controller, Tc |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `follows` | `goal.thrust` | [`propulsion.drives.goal`](propulsion.drives.md#goal): `thrust`, `throttle` | What it follows: a thrust or a throttle |
| `model` | `detail.averages` | [`propulsion.controllers.detail`](propulsion.controllers.md#detail): `averages`, `commutation`, `pulses` | How closely the controller and the motor are modelled |
| `count` | `1` |  | Number of equal drives that this one stands for |
| `K_v` | `900` | `rpm/V` | Speed of the motor for each volt without load |
| `R_line` | `0.1` | `Ohm` | Resistance between two terminals of the motor at 20 degC |
| `V_0` | `10` | `V` | Voltage for I\_0 |
| `I_0` | `0.6` | `A` | Current without load at V\_0 |
| `I_motor` | `18` | `A` | Largest current that the motor carries for long |
| `poles` | `14` |  | Number of magnets |
| `motor_mass` | `60` | `g` | Mass of the motor |
| `diameter` | `254` | `mm` | Diameter of the propeller |
| `advance` | `[0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9]` | `1 by 10 array` | Advance ratios of its curves |
| `C_T` | `[0.110, 0.104, 0.095, 0.082, 0.066, 0.047, 0.025, 0, -0.027, -0.055]` | `1 by 10 array` | Coefficient of thrust at each advance ratio |
| `C_P` | `[0.045, 0.046, 0.046, 0.044, 0.040, 0.033, 0.023, 0.010, -0.005, -0.022]` | `1 by 10 array` | Coefficient of power at each advance ratio |
| `blade_inertia` | `5e-5` | `kg*m^2` | Moment of inertia of the propeller |
| `I_most` | `30` | `A` | Largest current of the motor that the controller allows |
| `braking` | `true` | `true or false` | May the controller brake the motor? |
| `V_low` | `13.2` | `V` | Voltage of the battery below which the controller reduces the power |
| `R_on` | `3` | `mOhm` | Resistance of a closed switch |
| `C_controller` | `20` | `J/K` | Heat capacity of the controller |
| `R_controller` | `6` | `K/W` | Thermal resistance from the controller to the air |
| `R_wire` | `3` | `mOhm` | Resistance of the wires from the battery |
| `L_wire` | `0.3` | `uH` | Their inductance, which averages leave out |
| `v_start` | `16.4` | `V` | Voltage at the start, for commutation and pulses |
| `w_start` | `0` | `rad/s` | Speed at the start |
| `throttle_start` | `0` |  | Throttle at the start |
| `T_start` | `288.15` | `K` | Temperature of motor and controller at the start |
| `gain` | `1` |  | Gain of the control of the thrust |
| `t_control` | `0.1` | `s` | Time in which it adds up an error |

| Part | Component | Meaning |
| --- | --- | --- |
| `copies` | `propulsion.drives.several` | at(1, 2) |
| `wire` | `foundation.electrical.elements.resistor` | at(2, 2) |
| `controller` | [`propulsion.controllers.speed_controller`](propulsion.controllers.md#speed_controller) | at(4, 2) |
| `motor` | [`propulsion.motors.brushless`](propulsion.motors.md#brushless) | at(5, 2) |
| `blades` | `foundation.mechanical.rotational.inertia` | at(6, 1) |
| `propeller` | [`propulsion.air.propeller`](propulsion.air.md#propeller) | at(6, 2) |
| `loop` |  | at(3, 2) |
| `control` | `propulsion.drives.thrust_control` | at(2, 1) |
| `check` | `propulsion.drives.shortage` | at(3, 1) |
| `share` | `foundation.signal.arithmetic.gain` | at(1, 1) |

Equations:

```scape
if model == detail.averages
    connections
        connect(wire.n, controller.p);
    end
else
    components
        loop = inductor(l = L_wire, i_L.priority = priority.none);  % at(3, 2)
    end
    connections
        connect(wire.n, loop.p);
        connect(loop.n, controller.p);
    end
end

if follows == goal.thrust
    inputs
        demand = {0, 'N'};  % Thrust of all drives together, F:left
    end
    components
        control = propulsion.drives.thrust_control(F_scale = F_scale, gain = gain, t_control = t_control, start = throttle_start);  % at(2, 1)
        check = propulsion.drives.shortage(count = count, least = 5e-4 * F_scale);                                                  % at(3, 1)
        share = foundation.signal.arithmetic.gain(K = 1 / count);                                                                   % at(1, 1)
    end
    connections
        connect(demand, share.u);
        connect(share.y, control.wanted, check.wanted);
        connect(propeller.thrust, control.thrust, check.thrust);
        connect(control.throttle, check.throttle, controller.throttle, given);
    end
    equations
        missing == check.missing;
    end
else
    inputs
        throttle = 0;  % Throttle from 0 to 1, u:left
    end
    connections
        connect(throttle, controller.throttle, given);
    end
    equations
        missing == {0, 'N'};
    end
end

connections
    connect(p, copies.p);
    connect(copies.a, wire.p);
    connect(n, copies.n, controller.n);
    connect(controller.s, motor.s);
    connect(motor.h, controller.h);
    connect(motor.R, blades.I, propeller.A);
    connect(motor.C, *);
    connect(propeller.P, *);
    connect(controller.H, motor.H, H);
    connect(speed, propeller.wind);
    connect(density, propeller.density);
    connect(sound, propeller.sound);
    connect(motor.w, w);
    connect(motor.T_winding, T_motor);
    connect(controller.T, T_controller);
end

equations
    assert(count >= 1, 'count must be 1 or more');
    thrust == count * propeller.thrust;
    power == count * (p.v - n.v) * wire.i;
    losses == count * [wire.v * wire.i, controller.conduction, controller.switching, controller.buffer, motor.copper, motor.iron, ...
        motor.bearings, propeller.thrust * speed, propeller.power - propeller.thrust * speed];
end
```

## `quadcopter`

Drives of a quadcopter
Four equal drives on one battery, from the cells to the thrust, over a flight that is given as signals: thrust or
throttle, speed of the air and height. propulsion.flights.flight makes them from a table.

**Assumptions:** those of propulsion.drives.propeller\_drive and of the battery. All four get the same demand, a quarter of the thrust, and
the same throttle otherwise. One of them is computed and counted four times, which is exact since they are equal. With separate =
true, all four are computed, so that drive(2) can have a fault; the run then takes three to four times as long. There is no
flight control: if one drive fails, the others go on as before and do not replace its thrust.

**Equations:** those of the parts. The air has the density of the standard atmosphere at the height, and its temperature
cools battery, controllers and motors. speed is that of the air along the axes of the propellers, such as the speed of a climb.
The account has the energy of the cells and where it went, in W\*hr. flight\_time is the time until the
battery is empty.
Energy: that of the parts. The heat leaves into the air.
Limits: no motion of the aircraft and no forces on its body. The propellers do not influence each other. Wind from the side, as in fast forward
flight, and descending into the own wake are not in the curves of the propellers, so give the thrust and leave speed at 0 there.
A demand below 0 N is followed only as far as the wind can brake with the propellers; beyond that, the run warns.
It was not compared with a measurement.
The default values are our own, typical of an aircraft of 1.5 kg with four cells of 5 A\*hr and propellers of 10 inches.

![Parts and connections of `quadcopter`](diagrams/propulsion.drives.quadcopter.svg)

| Input | Unit | Meaning |
| --- | --- | --- |
| `height` | `m` | Height above the sea, h |
| `speed` | `m/s` | Speed of the air along the axes of the propellers, v |
| `demand` | `N` | Thrust of all drives together, F |
| `throttle` |  | Throttle of all drives from 0 to 1, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `missing` | `N` | Thrust that the drives cannot give, added up, missing |
| `current` | `A` | Current of the battery, i |
| `voltage` | `V` | Voltage of the battery, v |
| `soc` |  | State of charge of its emptiest cell, soc |
| `time_left` | `s` | Time until it is empty if nothing changes, left |
| `flight_time` | `s` | Time until it was empty, or until now, t |
| `T_battery` | `K` | Temperature of its hottest cell, Tb |
| `T_controller` | `K` | Temperature of the hottest controller, Tc |
| `T_motor` | `K` | Temperature of the hottest winding, Tm |
| `thrust` | `N` | Thrust of all drives, F |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `series` | `4` |  | Cells in series |
| `parallel` | `1` |  | Such rows in parallel |
| `capacity` | `5` | `A*hr` | Charge of a cell |
| `discharge_rate` | `30` |  | Largest current of a cell, as a multiple of its capacity in one hour |
| `lead_resistance` | `1.5` | `mOhm` | Resistance of leads and connector of the battery |
| `separate_cells` | `false` | `true or false` | Compute each cell for itself, so that one can differ or fail? |
| `capacity_factors` | `ones(1, series * parallel)` | `1 by 4 array` | Capacity of each cell relative to capacity, with separate\_cells |
| `cell_factors` | `ones(1, series * parallel)` | `1 by 4 array` | Resistance of each cell relative to the usual one, with separate\_cells |
| `soc_start` | `1` |  | State of charge at the start |
| `v_min` | `3.3` | `V` | Lowest voltage of a cell |
| `V_low` | `series * v_min` | `V` | Voltage of the battery below which the controllers reduce the power |
| `P_equipment` | `5` | `W` | Power of everything besides the drives |
| `offset` | `0` | `K` | Temperature of the air above that of the standard atmosphere |
| `T_start` | `{288.15, 'K'} + offset` | `K` | Temperature of battery, controllers and motors at the start |
| `follows` | `goal.thrust` | [`propulsion.drives.goal`](propulsion.drives.md#goal): `thrust`, `throttle` | What it follows: a thrust or a throttle |
| `separate` | `false` | `true or false` | Compute each drive for itself? |
| `model` | `propulsion.controllers.detail.averages` | [`propulsion.controllers.detail`](propulsion.controllers.md#detail): `averages`, `commutation`, `pulses` | How closely controllers and motors are modelled |
| `count` | `4` |  | Number of drives |
| `K_v` | `900` | `rpm/V` | Speed of a motor for each volt without load |
| `R_line` | `0.1` | `Ohm` | Resistance between two terminals of a motor at 20 degC |
| `V_0` | `10` | `V` | Voltage for I\_0 |
| `I_0` | `0.6` | `A` | Current of a motor without load at V\_0 |
| `I_motor` | `18` | `A` | Largest current that a motor carries for long |
| `poles` | `14` |  | Number of magnets of a motor |
| `motor_mass` | `60` | `g` | Mass of a motor |
| `diameter` | `254` | `mm` | Diameter of a propeller |
| `advance` | `[0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9]` | `1 by 10 array` | Advance ratios of its curves |
| `C_T` | `[0.110, 0.104, 0.095, 0.082, 0.066, 0.047, 0.025, 0, -0.027, -0.055]` | `1 by 10 array` | Coefficient of thrust at each advance ratio |
| `C_P` | `[0.045, 0.046, 0.046, 0.044, 0.040, 0.033, 0.023, 0.010, -0.005, -0.022]` | `1 by 10 array` | Coefficient of power at each advance ratio |
| `blade_inertia` | `5e-5` | `kg*m^2` | Moment of inertia of a propeller |
| `I_most` | `30` | `A` | Largest current of a motor that its controller allows |
| `w_start` | `0` | `rad/s` | Speed of the motors at the start |
| `throttle_start` | `0` |  | Throttle at the start |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `E_cells` | `0` | `W*hr` | Energy from the cells |
| `E_battery` | `0` | `W*hr` | Lost in the cells and their leads |
| `E_equipment` | `0` | `W*hr` | For the other equipment |
| `E_wires` | `0` | `W*hr` | Lost in the wires to the controllers |
| `E_conduction` | `0` | `W*hr` | Lost in the switches while they conduct |
| `E_switching` | `0` | `W*hr` | Lost by edges of the pulses and dead time |
| `E_buffer` | `0` | `W*hr` | Lost in the capacitors of the controllers |
| `E_winding` | `0` | `W*hr` | Lost in the windings of the motors |
| `E_iron` | `0` | `W*hr` | Lost in their iron |
| `E_bearings` | `0` | `W*hr` | Lost in their bearings |
| `E_pull` | `0` | `W*hr` | Work of the thrust: thrust times speed of the air |
| `E_wake` | `0` | `W*hr` | Lost in the air behind the propellers |
| `E_open` | `0` | `W*hr` | What is stored or not accounted for |
| `steady_v` | `0` | `V` | Voltage of the battery without short changes |
| `steady_cell` | `0` | `V` | That of its lowest group |
| `empty` | `0` |  | 1 when the battery is empty |
| `emptied` | `0` | `s` | When it became empty |

| Part | Component | Meaning |
| --- | --- | --- |
| `others` | `vehicle.storage.power_load` | at(0, 2) |
| `air` | [`propulsion.air.atmosphere`](propulsion.air.md#atmosphere) | at(1, 1) |
| `outside` | `foundation.thermal.sources.temperature` | at(1, 3) |
| `pack` | [`propulsion.batteries.polymer_pack`](propulsion.batteries.md#polymer_pack) | at(1, 2) |
| `pack` | [`propulsion.batteries.polymer_pack`](propulsion.batteries.md#polymer_pack) | at(1, 2) |
| `part` | `foundation.signal.arithmetic.gain` | at(0, 1) |

Equations from `propulsion.drives.energy_account`:

```scape
equations
    der(E_terminals) == P_battery;
    der(E) == [P_heat, P_others, losses];
    E_cells == E_terminals + E(1);
    [E_battery, E_equipment, E_wires, E_conduction, E_switching, E_buffer, E_winding, E_iron, E_bearings, E_pull, E_wake] == E;
    E_open == E_cells - sum(E);
end
```

Equations from `propulsion.drives.aircraft`:

```scape
if separate_cells
    components
        pack = propulsion.batteries.separate_cells(series = series, parallel = parallel, capacity = capacity, discharge_rate = discharge_rate, ...
            lead_resistance = lead_resistance, capacity_factors = capacity_factors, cell_factors = cell_factors, ...
            soc_start = soc_start * ones(1, series * parallel), v_min = v_min, T_start = T_start);  % at(1, 2)
    end
else
    components
        pack = propulsion.batteries.polymer_pack(series = series, parallel = parallel, capacity = capacity, discharge_rate = discharge_rate, ...
            lead_resistance = lead_resistance, soc_start = soc_start, v_min = v_min, T_start = T_start);  % at(1, 2)
    end
    equations
        assert(all(capacity_factors == 1) && all(cell_factors == 1), 'capacity_factors and cell_factors need separate_cells = true');
    end
end

connections
    connect(height, air.height);
    connect(air.T, outside.S);
    connect(outside.A, *);
    connect(pack.H, outside.B);
    connect(pack.p, others.p);
    connect(pack.n, others.n, *);
    connect(pack.current, current);
    connect(pack.soc, soc);
    connect(pack.T, T_battery);
end

events
    when initialevent && (steady_v < V_low || steady_cell < v_min)
        empty = 1;
        emptied = time;
    elsewhen edge(steady_v < V_low || steady_cell < v_min) && empty < 0.5
        empty = 1;
        emptied = time;
    end
end

equations
    assert(V_low > {0, 'V'}, 'V_low must be greater than 0 V');
    voltage == pack.v;
    P_battery == pack.v * pack.current;
    P_heat == pack.heat;
    P_others == others.v * others.i;
    {5, 's'} * der(steady_v) == pack.v - steady_v;
    {5, 's'} * der(steady_cell) == pack.cell_v - steady_cell;
    time_left == pack.usable / max(pack.current, parallel * capacity / {100, 'hr'});
    flight_time == (if empty > 0.5, emptied else time end);
end

equations(Initial = true)
    steady_v == pack.v;
    steady_cell == pack.cell_v;
end
```

Equations:

```scape
for k = 1:computed
    components
        drive(k) = propulsion.drives.propeller_drive(follows = follows, model = model, count = count / computed, K_v = K_v, R_line = R_line, ...
            V_0 = V_0, I_0 = I_0, I_motor = I_motor, poles = poles, motor_mass = motor_mass, diameter = diameter, advance = advance, ...
            C_T = C_T, C_P = C_P, blade_inertia = blade_inertia, I_most = I_most, V_low = V_low, v_start = series * {4.1, 'V'}, ...
            w_start = w_start, throttle_start = throttle_start, T_start = T_start);  % at(2, 1 + k)
    end
    connections
        connect(pack.p, drive(k).p);
        connect(pack.n, drive(k).n);
        connect(outside.B, drive(k).H);
        connect(speed, drive(k).speed);
        connect(air.density, drive(k).density);
        connect(air.sound, drive(k).sound);
    end
end

if follows == goal.thrust
    inputs
        demand = {0, 'N'};  % Thrust of all drives together, F:left
    end
    components
        part = foundation.signal.arithmetic.gain(K = 1 / computed);  % at(0, 1)
    end
    connections
        connect(demand, part.u);
    end
    for k = 1:computed
        connections
            connect(part.y, drive(k).demand);
        end
    end
else
    inputs
        throttle = 0;  % Throttle of all drives from 0 to 1, u:left
    end
    for k = 1:computed
        connections
            connect(throttle, drive(k).throttle);
        end
    end
end

equations
    assert(count >= 1 && count == round(count), 'count must be a whole number of 1 or more');
    thrust == sum([drive(1:computed).thrust]);
    missing == sum([drive(1:computed).missing]);
    T_motor == max([drive(1:computed).T_motor]);
    T_controller == max([drive(1:computed).T_controller]);
    losses == sum(reshape([drive(1:computed).losses], 9, computed), 2)';
end
```

## `signed_root`

Root with the sign of its argument
About sqrt(\|x\|) sign(x). Below 1e-4 it becomes a straight line, so that it has a slope at 0.

```scape
r = signed_root(x)
```

## `vtol`

Drives of an aircraft that takes off vertically
Four equal drives that lift and one that pulls or pushes forward in cruise, all on one battery, over a flight that is given as signals:
thrust or throttle of both kinds, speeds of the air and height. propulsion.flights.vtol\_flight makes them from a table.

**Assumptions:** those of propulsion.drives.propeller\_drive and of the battery. The drives that lift get equal demands. One of them is
computed and counted four times, which is exact since they are equal; with separate = true all are computed, so that
lift\_drive(2) can have a fault. Nothing replaces the thrust of a drive that fails.

**Equations:** those of the parts. The air has the density of the standard atmosphere at the height, and its temperature
cools all parts. The drives that lift see the air with the speed climb along their axes, and the other one with the speed forward.
The account has the energy of the cells and where it went, in W\*hr. flight\_time is the time until the battery is
empty. P\_lift and P\_cruise are what the drives of each kind take from the battery.
Energy: that of the parts. The heat leaves into the air.
Limits: no motion of the aircraft, no wings and no body: the table must suit the flight. The propellers that lift have no wind from the side, which changes their thrust
and power while the aircraft changes to cruise. With a demand of 0 N they stand still.
A demand below 0 N is followed only as far as the wind can brake with the propellers; beyond that, the run warns.
It was not compared with a measurement.
The default values are our own, typical of an aircraft of 2.5 kg with four cells of 8 A\*hr and propellers of 10 inches.

![Parts and connections of `vtol`](diagrams/propulsion.drives.vtol.svg)

| Input | Unit | Meaning |
| --- | --- | --- |
| `height` | `m` | Height above the sea, h |
| `climb` | `m/s` | Speed of the air along the axes of the propellers that lift, vz |
| `speed` | `m/s` | Speed of the air from the front, v |
| `lift_demand` | `N` | Thrust of all drives that lift, Fz |
| `cruise_demand` | `N` | Thrust of the drive for cruise, F |
| `lift_throttle` |  | Throttle of all drives that lift from 0 to 1, uz |
| `cruise_throttle` |  | Throttle of the drive for cruise from 0 to 1, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `missing` | `N` | Thrust that the drives cannot give, added up, missing |
| `current` | `A` | Current of the battery, i |
| `voltage` | `V` | Voltage of the battery, v |
| `soc` |  | State of charge of its emptiest cell, soc |
| `time_left` | `s` | Time until it is empty if nothing changes, left |
| `flight_time` | `s` | Time until it was empty, or until now, t |
| `T_battery` | `K` | Temperature of its hottest cell, Tb |
| `T_controller` | `K` | Temperature of the hottest controller, Tc |
| `T_motor` | `K` | Temperature of the hottest winding, Tm |
| `lift` | `N` | Thrust of all drives that lift, Fz |
| `cruise` | `N` | Thrust of the drive for cruise, F |
| `P_lift` | `W` | Power that the drives that lift take from the battery, Pz |
| `P_cruise` | `W` | Power that the drive for cruise takes from it, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `series` | `4` |  | Cells in series |
| `parallel` | `1` |  | Such rows in parallel |
| `capacity` | `8` | `A*hr` | Charge of a cell |
| `discharge_rate` | `30` |  | Largest current of a cell, as a multiple of its capacity in one hour |
| `lead_resistance` | `1.5` | `mOhm` | Resistance of leads and connector of the battery |
| `separate_cells` | `false` | `true or false` | Compute each cell for itself, so that one can differ or fail? |
| `capacity_factors` | `ones(1, series * parallel)` | `1 by 4 array` | Capacity of each cell relative to capacity, with separate\_cells |
| `cell_factors` | `ones(1, series * parallel)` | `1 by 4 array` | Resistance of each cell relative to the usual one, with separate\_cells |
| `soc_start` | `1` |  | State of charge at the start |
| `v_min` | `3.3` | `V` | Lowest voltage of a cell |
| `V_low` | `series * v_min` | `V` | Voltage of the battery below which the controllers reduce the power |
| `P_equipment` | `5` | `W` | Power of everything besides the drives |
| `offset` | `0` | `K` | Temperature of the air above that of the standard atmosphere |
| `T_start` | `{288.15, 'K'} + offset` | `K` | Temperature of battery, controllers and motors at the start |
| `follows` | `goal.thrust` | [`propulsion.drives.goal`](propulsion.drives.md#goal): `thrust`, `throttle` | What the drives follow: thrusts or throttles |
| `separate` | `false` | `true or false` | Compute each drive that lifts for itself? |
| `model` | `propulsion.controllers.detail.averages` | [`propulsion.controllers.detail`](propulsion.controllers.md#detail): `averages`, `commutation`, `pulses` | How closely controllers and motors are modelled |
| `count` | `4` |  | Number of drives that lift |
| `lift_K_v` | `900` | `rpm/V` | Speed of a motor that lifts for each volt without load |
| `lift_R_line` | `0.1` | `Ohm` | Resistance between two of its terminals at 20 degC |
| `lift_V_0` | `10` | `V` | Voltage for its current without load |
| `lift_I_0` | `0.6` | `A` | Its current without load at this voltage |
| `lift_I_motor` | `18` | `A` | Largest current that it carries for long |
| `lift_poles` | `14` |  | Number of its magnets |
| `lift_motor_mass` | `60` | `g` | Its mass |
| `lift_diameter` | `254` | `mm` | Diameter of a propeller that lifts |
| `lift_advance` | `[0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9]` | `1 by 10 array` | Advance ratios of its curves |
| `lift_C_T` | `[0.110, 0.104, 0.095, 0.082, 0.066, 0.047, 0.025, 0, -0.027, -0.055]` | `1 by 10 array` | Coefficient of thrust at each advance ratio |
| `lift_C_P` | `[0.045, 0.046, 0.046, 0.044, 0.040, 0.033, 0.023, 0.010, -0.005, -0.022]` | `1 by 10 array` | Coefficient of power at each advance ratio |
| `lift_blade_inertia` | `5e-5` | `kg*m^2` | Moment of inertia of a propeller that lifts |
| `lift_I_most` | `30` | `A` | Largest current of a motor that lifts that its controller allows |
| `cruise_K_v` | `900` | `rpm/V` | Speed of the motor for cruise for each volt without load |
| `cruise_R_line` | `0.1` | `Ohm` | Resistance between two of its terminals at 20 degC |
| `cruise_V_0` | `10` | `V` | Voltage for its current without load |
| `cruise_I_0` | `0.6` | `A` | Its current without load at this voltage |
| `cruise_I_motor` | `18` | `A` | Largest current that it carries for long |
| `cruise_poles` | `14` |  | Number of its magnets |
| `cruise_motor_mass` | `60` | `g` | Its mass |
| `cruise_diameter` | `254` | `mm` | Diameter of the propeller for cruise |
| `cruise_advance` | `[0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9]` | `1 by 10 array` | Advance ratios of its curves |
| `cruise_C_T` | `[0.110, 0.104, 0.095, 0.082, 0.066, 0.047, 0.025, 0, -0.027, -0.055]` | `1 by 10 array` | Coefficient of thrust at each advance ratio |
| `cruise_C_P` | `[0.045, 0.046, 0.046, 0.044, 0.040, 0.033, 0.023, 0.010, -0.005, -0.022]` | `1 by 10 array` | Coefficient of power at each advance ratio |
| `cruise_blade_inertia` | `5e-5` | `kg*m^2` | Moment of inertia of the propeller for cruise |
| `cruise_I_most` | `30` | `A` | Largest current of the motor for cruise that its controller allows |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `E_cells` | `0` | `W*hr` | Energy from the cells |
| `E_battery` | `0` | `W*hr` | Lost in the cells and their leads |
| `E_equipment` | `0` | `W*hr` | For the other equipment |
| `E_wires` | `0` | `W*hr` | Lost in the wires to the controllers |
| `E_conduction` | `0` | `W*hr` | Lost in the switches while they conduct |
| `E_switching` | `0` | `W*hr` | Lost by edges of the pulses and dead time |
| `E_buffer` | `0` | `W*hr` | Lost in the capacitors of the controllers |
| `E_winding` | `0` | `W*hr` | Lost in the windings of the motors |
| `E_iron` | `0` | `W*hr` | Lost in their iron |
| `E_bearings` | `0` | `W*hr` | Lost in their bearings |
| `E_pull` | `0` | `W*hr` | Work of the thrust: thrust times speed of the air |
| `E_wake` | `0` | `W*hr` | Lost in the air behind the propellers |
| `E_open` | `0` | `W*hr` | What is stored or not accounted for |
| `steady_v` | `0` | `V` | Voltage of the battery without short changes |
| `steady_cell` | `0` | `V` | That of its lowest group |
| `empty` | `0` |  | 1 when the battery is empty |
| `emptied` | `0` | `s` | When it became empty |

| Part | Component | Meaning |
| --- | --- | --- |
| `others` | `vehicle.storage.power_load` | at(0, 2) |
| `air` | [`propulsion.air.atmosphere`](propulsion.air.md#atmosphere) | at(1, 1) |
| `outside` | `foundation.thermal.sources.temperature` | at(1, 3) |
| `pack` | [`propulsion.batteries.polymer_pack`](propulsion.batteries.md#polymer_pack) | at(1, 2) |
| `pack` | [`propulsion.batteries.polymer_pack`](propulsion.batteries.md#polymer_pack) | at(1, 2) |
| `cruise_drive` | [`propulsion.drives.propeller_drive`](propulsion.drives.md#propeller_drive) | at(2, 3) |
| `part` | `foundation.signal.arithmetic.gain` | at(0, 1) |

Equations from `propulsion.drives.energy_account`:

```scape
equations
    der(E_terminals) == P_battery;
    der(E) == [P_heat, P_others, losses];
    E_cells == E_terminals + E(1);
    [E_battery, E_equipment, E_wires, E_conduction, E_switching, E_buffer, E_winding, E_iron, E_bearings, E_pull, E_wake] == E;
    E_open == E_cells - sum(E);
end
```

Equations from `propulsion.drives.aircraft`:

```scape
if separate_cells
    components
        pack = propulsion.batteries.separate_cells(series = series, parallel = parallel, capacity = capacity, discharge_rate = discharge_rate, ...
            lead_resistance = lead_resistance, capacity_factors = capacity_factors, cell_factors = cell_factors, ...
            soc_start = soc_start * ones(1, series * parallel), v_min = v_min, T_start = T_start);  % at(1, 2)
    end
else
    components
        pack = propulsion.batteries.polymer_pack(series = series, parallel = parallel, capacity = capacity, discharge_rate = discharge_rate, ...
            lead_resistance = lead_resistance, soc_start = soc_start, v_min = v_min, T_start = T_start);  % at(1, 2)
    end
    equations
        assert(all(capacity_factors == 1) && all(cell_factors == 1), 'capacity_factors and cell_factors need separate_cells = true');
    end
end

connections
    connect(height, air.height);
    connect(air.T, outside.S);
    connect(outside.A, *);
    connect(pack.H, outside.B);
    connect(pack.p, others.p);
    connect(pack.n, others.n, *);
    connect(pack.current, current);
    connect(pack.soc, soc);
    connect(pack.T, T_battery);
end

events
    when initialevent && (steady_v < V_low || steady_cell < v_min)
        empty = 1;
        emptied = time;
    elsewhen edge(steady_v < V_low || steady_cell < v_min) && empty < 0.5
        empty = 1;
        emptied = time;
    end
end

equations
    assert(V_low > {0, 'V'}, 'V_low must be greater than 0 V');
    voltage == pack.v;
    P_battery == pack.v * pack.current;
    P_heat == pack.heat;
    P_others == others.v * others.i;
    {5, 's'} * der(steady_v) == pack.v - steady_v;
    {5, 's'} * der(steady_cell) == pack.cell_v - steady_cell;
    time_left == pack.usable / max(pack.current, parallel * capacity / {100, 'hr'});
    flight_time == (if empty > 0.5, emptied else time end);
end

equations(Initial = true)
    steady_v == pack.v;
    steady_cell == pack.cell_v;
end
```

Equations:

```scape
for k = 1:computed
    components
        lift_drive(k) = propulsion.drives.propeller_drive(follows = follows, model = model, count = count / computed, V_low = V_low, v_start = series * {4.1, 'V'}, ...
            T_start = T_start, K_v = lift_K_v, R_line = lift_R_line, V_0 = lift_V_0, I_0 = lift_I_0, I_motor = lift_I_motor, ...
            poles = lift_poles, motor_mass = lift_motor_mass, diameter = lift_diameter, advance = lift_advance, ...
            C_T = lift_C_T, C_P = lift_C_P, blade_inertia = lift_blade_inertia, I_most = lift_I_most);  % at(2, 3 + k)
    end
    connections
        connect(pack.p, lift_drive(k).p);
        connect(pack.n, lift_drive(k).n);
        connect(outside.B, lift_drive(k).H);
        connect(climb, lift_drive(k).speed);
        connect(air.density, lift_drive(k).density);
        connect(air.sound, lift_drive(k).sound);
    end
end

if follows == goal.thrust
    inputs
        lift_demand = {0, 'N'};    % Thrust of all drives that lift, Fz:left
        cruise_demand = {0, 'N'};  % Thrust of the drive for cruise, F:left
    end
    components
        part = foundation.signal.arithmetic.gain(K = 1 / computed);  % at(0, 1)
    end
    connections
        connect(lift_demand, part.u);
        connect(cruise_demand, cruise_drive.demand);
    end
    for k = 1:computed
        connections
            connect(part.y, lift_drive(k).demand);
        end
    end
else
    inputs
        lift_throttle = 0;    % Throttle of all drives that lift from 0 to 1, uz:left
        cruise_throttle = 0;  % Throttle of the drive for cruise from 0 to 1, u:left
    end
    connections
        connect(cruise_throttle, cruise_drive.throttle);
    end
    for k = 1:computed
        connections
            connect(lift_throttle, lift_drive(k).throttle);
        end
    end
end

connections
    connect(pack.p, cruise_drive.p);
    connect(pack.n, cruise_drive.n);
    connect(outside.B, cruise_drive.H);
    connect(speed, cruise_drive.speed);
    connect(air.density, cruise_drive.density);
    connect(air.sound, cruise_drive.sound);
end

equations
    assert(count >= 1 && count == round(count), 'count must be a whole number of 1 or more');
    lift == sum([lift_drive(1:computed).thrust]);
    cruise == cruise_drive.thrust;
    missing == sum([lift_drive(1:computed).missing]) + cruise_drive.missing;
    T_motor == max([lift_drive(1:computed).T_motor, cruise_drive.T_motor]);
    T_controller == max([lift_drive(1:computed).T_controller, cruise_drive.T_controller]);
    losses == sum(reshape([lift_drive(1:computed).losses], 9, computed), 2)' + cruise_drive.losses;
    P_lift == sum([lift_drive(1:computed).power]);
    P_cruise == cruise_drive.power;
end
```
