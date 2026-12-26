<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Moist air parts

Air with water vapour, a trace gas such as carbon dioxide, and droplets of water.

- Pressures and temperatures are absolute. Flows are positive from `A` to `B`.
- The mass flow counts all gases but no droplets. Water vapour, trace gas and droplets have flows and balances of their own.
- The energy flow `Phi` is the enthalpy that everything carries plus the heat that is conducted. It is itself a power, which energy accounts count. The water that drains out at `W` takes its enthalpy along, which they show as dissipated, or as supplied if it is negative.
- Every network needs something that stores air, such as a chamber, a pipe or a reservoir.
- Water condenses in volumes when their air is saturated, and on the cold walls of pipes. The heat of condensation goes to the air or to the wall. The output `W` is the water that drains out.
- `utilities.properties` chooses what is followed of the trace gas, switches droplets on, and takes tables of other gases. Without it there is no trace gas and no droplet.
- Humidity is given as relative or specific humidity, mole fraction or humidity ratio; `humidity_spec` says which.
- Sources of moisture and trace gas connect to `A` of a volume.
- Sources do the work of an ideal compressor. `work_model = foundation.enum.source_work.none` leaves it out. A volume flow is measured where the air enters.

## `foundation.moist_air`

### `moist_air`

**Moist air.** A mixture of dry air, water vapour and one trace gas, which may carry droplets of water. The mass flows and the energy flows into a junction add up to zero, and so do the flows of water vapour, trace gas and droplets. mdot counts all gases but no droplets. An energy flow is the enthalpy that gases and droplets carry plus the heat that is conducted; it is itself a power, and pressure times mass flow is not one. \`foundation.moist\_air.utilities.properties\` in the same network changes the properties. A node also has the intermediates R, rho, h, cp, kappa, mu, k, p\_ws, RH, y\_w, y\_g and others: the properties of the mixture there.

| Variable | Kind | Unit |
|---|---|---|
| `p` | potential |  |
| `T` | potential |  |
| `x_w` | potential |  |
| `x_g` | potential |  |
| `r_d` | potential |  |
| `mdot` | flow |  |
| `Phi` | flow |  |
| `mdot_w` | flow |  |
| `mdot_g` | flow |  |
| `mdot_d` | flow |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `trace_gas_model` | `0` |  | 0 no trace gas, 1 its share only, 2 also its properties |
| `enable_droplets` | `0` |  | 1 if the air can carry droplets |
| `R_a` | `287.117` | `J/(kg*K)` | Gas constant of dry air |
| `R_w` | `461.518` | `J/(kg*K)` | Gas constant of water vapour |
| `R_g` | `188.924` | `J/(kg*K)` | Gas constant of the trace gas |
| `D_w` | `2.475e-5` | `m^2/s` | Diffusivity of water vapour in air at 20 degC and 1 atm |
| `D_g` | `1.569e-5` | `m^2/s` | Diffusivity of the trace gas in air at 20 degC and 1 atm |
| `T_min` | `223.15` | `K` | Lowest temperature of the range |
| `T_max` | `473.15` | `K` | Highest temperature of the range |
| `p_min` | `1e3` | `Pa` | Lowest pressure of the range |
| `p_max` | `2e6` | `Pa` | Highest pressure of the range |
| `properties_range_check` | `1` |  | 1 stops outside the range, 2 warns, 3 does neither |

## `foundation.moist_air.elements`

### `elements.cap`

**Cap.** Closes a port. Nothing flows through it.

**Assumptions:** tight, and a perfect insulator.

**Equations:** all flows are zero, as at every port without connection. Mass: none passes through it. Energy: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |

Example: [Sources of moist air](#sources-of-moist-air)

### `elements.constant_volume_chamber`

**Constant volume chamber.** A rigid vessel with moist air that exchanges heat with a wall at H. W is the water that drains out of it.

**Assumptions:** the air is well mixed, the wall has the temperature of the air, and liquid water takes no space. Vapour above the relative humidity RH\_ws condenses within a time of tau; a shorter one takes longer to simulate. Without droplets all of it leaves at once through W. With them the share \`fraction\` stays in the air, and evaporates again below RH\_ws. Water is liquid also below 0 degC.

**Equations:** mass = volume \* density. fog = volume \* (p\_w - RH\_ws \* p\_ws) / (R\_w \* T) / tau if that is positive. The heat of condensation is h\_w - h\_d. Mass: stores volume \* density, and the droplets. W takes water out. Energy: stores mass \* h + mass\_d \* h\_d - p \* volume. W takes W \* h\_d out.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `H` | node | `foundation.thermal.thermal` |
| `W` | output |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `humidity_spec` | `foundation.enum.humidity_spec.relative_humidity` |  | Which of the next four counts |
| `RH0` | `0.5` |  | Relative humidity |
| `x_w0` | `0.01` |  | Specific humidity |
| `y_w0` | `0.01` |  | Mole fraction of water vapour |
| `W0` | `0.01` |  | Humidity ratio |
| `x_g0` | `0` |  | Mass fraction of the trace gas |
| `r_d0` | `0` |  | Mass of droplets per mass of moist air |
| `RH_ws` | `1` |  | Relative humidity at which water condenses |
| `tau` | `0.1` | `s` | Time constant of condensation and evaporation |
| `fraction` | `1` |  | Share of the condensate that becomes droplets, if there are any |
| `volume` | `1e-3` | `m^3` | Volume |

Example: [A closed vessel of humid air that cools down](#a-closed-vessel-of-humid-air-that-cools-down)

### `elements.controlled_reservoir`

**Controlled reservoir.** A supply of moist air of any size whose state follows signals.

**Assumptions:** any amount of air can enter or leave. It carries no droplets.

**Equations:** p = P and T = S. U is the amount of water vapour, as the quantity that humidity\_spec chooses, and G the mass fraction of the trace gas. Mass: supplies or takes whatever flows. Energy: supplies or takes whatever flows.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `P` | input | `Pa` |
| `S` | input | `K` |
| `U` | input |  |
| `G` | input |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `humidity_spec` | `foundation.enum.humidity_spec.relative_humidity` |  | What U means |

Example: [Sources of moist air](#sources-of-moist-air)

### `elements.flow_resistance`

**Flow resistance.** A pressure loss given by one measured point. It grows with the square of the flow, and in proportion to it near zero.

**Assumptions:** the loss does not depend on the density, the flow is far from the speed of sound, no heat enters, and the air in the element is part of the volumes next to it.

**Equations:** dp = K \* mdot \* sqrt(mdot^2 + (laminar\_fraction \* mdot\_nominal)^2), with K such that delta\_p\_nominal belongs to mdot\_nominal; the energy flow is the mass flow times the enthalpy upstream. Heat conduction and diffusion take over near zero flow. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat and gases spread between the ports |
| `mdot_nominal` | `0.01` | `kg/s` | Mass flow of the known point |
| `delta_p_nominal` | `100` | `Pa` | Pressure loss of the known point |
| `laminar_fraction` | `0.01` |  | Share of mdot\_nominal below which the loss is linear |

Example: [Water and carbon dioxide that people add to the air of a small room](#water-and-carbon-dioxide-that-people-add-to-the-air-of-a-small-room)

### `elements.local_restriction`

**Local restriction.** A fixed opening, such as an orifice or a nozzle. If the pressure behind it is below about half of that in front, the flow is choked: it no longer depends on the pressure behind.

**Assumptions:** the air reaches the opening without loss or heat exchange, its speed at the ports is negligible, and its kinetic energy behind the opening turns into heat. The isentropic exponent stays that of the air in front. Nothing condenses on the way, droplets travel along without a share in the pressure loss, and the element holds no air.

**Equations:** mdot = Cd \* area \* sqrt(2 \* kappa / (kappa - 1) \* p \* rho \* (r^(2/kappa) - r^((kappa+1)/kappa))) with p and rho in front and r the ratio of the pressures, but at least (2/(kappa+1))^(kappa/(kappa-1)); see \`foundation.fluid.nozzle\`. Mass: passes on all of it, water, trace gas and droplets included. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat and gases spread between the ports |
| `area` | `1e-5` | `m^2` | Area of the opening |
| `Cd` | `0.64` |  | Discharge coefficient |
| `laminar_ratio` | `0.999` |  | Ratio of the pressures above which the flow is linear |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `clogged` | | | Dirt narrows the opening |
| `clogged.share` | `0.2` |  | Area that is left, as a share |

Example: [Two nozzles that blow humid compressed air into the room](#two-nozzles-that-blow-humid-compressed-air-into-the-room)

### `elements.pipe`

**Pipe.** A rigid pipe of constant section with friction, stored moist air and heat exchange with its wall at H. Water condenses on a cold wall and in air above saturation. W is the water that drains out of it.

**Assumptions:** horizontal pipe, developed flow, rigid walls, one temperature of the wall. The air is slow: its inertia and kinetic energy are left out, and the flow does not choke. Above 0.3 times the speed of sound there is a warning; put a \`foundation.moist\_air.elements.local\_restriction\` where a flow may choke. More segments resolve temperatures and pressures better. The film of water is thin and drains at the temperature of the air; it neither evaporates again nor hinders the flow.

**Equations:** each segment has a volume in its middle, and the flow between two middles follows from the loss of \`foundation.fluid.wall\_friction\`: Darcy and Weisbach with the mean density, shape\_factor / Re in laminar and Haaland's factor in turbulent flow. The heat flow of a segment is Nu \* k / diameter \* its share of wall\_area \* (T\_H - T), where Nu is Nu\_laminar or follows from Gnielinski; see \`foundation.fluid.wall\_heat\_transfer\`. Vapour goes to the wall as heat does, by the analogy of Chilton and Colburn: film = heat transfer coefficient / (cp \* Le^(2/3)) \* wall\_area \* (R / R\_w) \* (p\_w - p\_ws(T\_H)) / p if that is positive. Its heat of condensation goes to the wall. Condensation in the air follows \`foundation.moist\_air.elements.constant\_volume\_chamber\`. Mass: stores area \* length \* density, and the droplets. W takes water out. Energy: stores mass \* h + mass\_d \* h\_d - p \* volume. W takes W \* h\_d out.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |
| `H` | node | `foundation.thermal.thermal` |
| `W` | output | `kg/s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `length` | `1` | `m` | Length |
| `diameter` | `0.01` | `m` | Hydraulic diameter |
| `area` | `pi*diameter^2/4` | `m` | Area of the flow |
| `roughness` | `15e-6` | `m` | Height of the roughness of the wall |
| `wall_area` | `4*area/diameter*length` | `m/m*m` | Area that exchanges heat |
| `Nu_laminar` | `3.66` |  | Nusselt number in laminar flow |
| `shape_factor` | `64` |  | Friction factor times Reynolds number in laminar flow |
| `Re_laminar` | `2000` |  | Largest Reynolds number of laminar flow |
| `Re_turbulent` | `4000` |  | Smallest Reynolds number of turbulent flow |
| `segments` | `1` |  | Number of segments |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `humidity_spec` | `foundation.enum.humidity_spec.relative_humidity` |  | Which of the next four counts |
| `RH0` | `0.5` |  | Relative humidity at the start |
| `x_w0` | `0.01` |  | Specific humidity at the start |
| `y_w0` | `0.01` |  | Mole fraction of water vapour at the start |
| `W0` | `0.01` |  | Humidity ratio at the start |
| `x_g0` | `0` |  | Mass fraction of the trace gas at the start |
| `r_d0` | `0` |  | Mass of droplets per mass of moist air at the start |
| `RH_ws` | `1` |  | Relative humidity at which water condenses |
| `tau` | `0.1` | `s` | Time constant of condensation and evaporation |
| `fraction` | `1` |  | Share of the condensate that becomes droplets, if there are any |

Example: [A cold pipe that takes water out of humid air](#a-cold-pipe-that-takes-water-out-of-humid-air)

### `elements.reference`

**Absolute zero of pressure and temperature.** Gives sensors a port at 0 Pa and 0 K, so that they show absolute values.

**Assumptions:** none.

**Equations:** p = 0 and T = 0. Mass: takes whatever arrives. Connect it to sensors, not to vessels or pipes.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |

Example: [Two nozzles that blow humid compressed air into the room](#two-nozzles-that-blow-humid-compressed-air-into-the-room)

### `elements.reservoir`

**Reservoir.** A supply of moist air so large that nothing in it changes, such as the atmosphere.

**Assumptions:** any amount of air can enter or leave.

**Equations:** p = p0 and T = T0. The shares of water vapour, trace gas and droplets are those of the parameters; see \`foundation.moist\_air.specific\_humidity\`. Mass: supplies or takes whatever flows. Energy: supplies or takes whatever flows.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `humidity_spec` | `foundation.enum.humidity_spec.relative_humidity` |  | Which of the next four counts |
| `RH0` | `0.5` |  | Relative humidity |
| `x_w0` | `0.01` |  | Specific humidity |
| `y_w0` | `0.01` |  | Mole fraction of water vapour |
| `W0` | `0.01` |  | Humidity ratio |
| `x_g0` | `0` |  | Mass fraction of the trace gas |
| `r_d0` | `0` |  | Mass of droplets per mass of moist air |
| `p0` | `101325` | `Pa` | Absolute pressure |
| `T0` | `293.15` | `K` | Temperature |

Example: [Two nozzles that blow humid compressed air into the room](#two-nozzles-that-blow-humid-compressed-air-into-the-room)

### `elements.rotational_mechanical_converter`

**Rotational mechanical converter.** A chamber with a vane. Pressure turns R forward against C, and the volume grows as R turns forward. Exchange R and C for a chamber on the other side.

**Assumptions:** no friction and no leak at the vane, which has no inertia. Nothing stops it; use a hard stop. The vane must not use up the volume.

**Equations:** volume = dead\_volume + displacement \* angle; mass = volume \* density; t = -(p - p\_environment) \* displacement is the torque from R through the converter to C. Humidity, condensation and droplets follow \`foundation.moist\_air.elements.constant\_volume\_chamber\`. Mass: stores volume \* density, and the droplets. W takes water out. Energy: stores mass \* h + mass\_d \* h\_d - p \* volume, and gives p \* the rate of the volume to the vane and the environment.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `H` | node | `foundation.thermal.thermal` |
| `W` | output |  |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `humidity_spec` | `foundation.enum.humidity_spec.relative_humidity` |  | Which of the next four counts |
| `RH0` | `0.5` |  | Relative humidity |
| `x_w0` | `0.01` |  | Specific humidity |
| `y_w0` | `0.01` |  | Mole fraction of water vapour |
| `W0` | `0.01` |  | Humidity ratio |
| `x_g0` | `0` |  | Mass fraction of the trace gas |
| `r_d0` | `0` |  | Mass of droplets per mass of moist air |
| `RH_ws` | `1` |  | Relative humidity at which water condenses |
| `tau` | `0.1` | `s` | Time constant of condensation and evaporation |
| `fraction` | `1` |  | Share of the condensate that becomes droplets, if there are any |
| `displacement` | `1e-4` | `m^3/rad` | Volume swept for each radian |
| `dead_volume` | `1e-5` | `m^3` | Volume at an angle of zero |
| `p_environment` | `101325` | `Pa` | Pressure behind the vane |

Example: [A humid pneumatic cylinder and a vane that press against springs](#a-humid-pneumatic-cylinder-and-a-vane-that-press-against-springs)

### `elements.translational_mechanical_converter`

**Translational mechanical converter.** A cylinder with a piston. Pressure pushes R forward against C, and the volume grows as R moves forward. Exchange R and C for a chamber on the other side.

**Assumptions:** no friction and no leak at the piston, which has no mass. Nothing stops it; use a hard stop. The piston must not use up the volume.

**Equations:** volume = dead\_volume + area \* x; mass = volume \* density; f = -(p - p\_environment) \* area is the force from R through the converter to C. Humidity, condensation and droplets follow \`foundation.moist\_air.elements.constant\_volume\_chamber\`. Mass: stores volume \* density, and the droplets. W takes water out. Energy: stores mass \* h + mass\_d \* h\_d - p \* volume, and gives p \* the rate of the volume to the piston and the environment.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `H` | node | `foundation.thermal.thermal` |
| `W` | output |  |
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `humidity_spec` | `foundation.enum.humidity_spec.relative_humidity` |  | Which of the next four counts |
| `RH0` | `0.5` |  | Relative humidity |
| `x_w0` | `0.01` |  | Specific humidity |
| `y_w0` | `0.01` |  | Mole fraction of water vapour |
| `W0` | `0.01` |  | Humidity ratio |
| `x_g0` | `0` |  | Mass fraction of the trace gas |
| `r_d0` | `0` |  | Mass of droplets per mass of moist air |
| `RH_ws` | `1` |  | Relative humidity at which water condenses |
| `tau` | `0.1` | `s` | Time constant of condensation and evaporation |
| `fraction` | `1` |  | Share of the condensate that becomes droplets, if there are any |
| `area` | `1e-3` | `m^2` | Area of the piston |
| `dead_volume` | `1e-5` | `m^3` | Volume at x = 0 |
| `p_environment` | `101325` | `Pa` | Pressure behind the piston |

Example: [A humid pneumatic cylinder and a vane that press against springs](#a-humid-pneumatic-cylinder-and-a-vane-that-press-against-springs)

### `elements.variable_local_restriction`

**Variable local restriction.** An opening whose area follows a signal, such as a valve. If the pressure behind it is below about half of that in front, the flow is choked: it no longer depends on the pressure behind.

**Assumptions:** those of \`foundation.moist\_air.elements.local\_restriction\`. The signal is held between area\_min and area\_max.

**Equations:** those of \`foundation.moist\_air.elements.local\_restriction\`, with the area S. Mass: passes on all of it, water, trace gas and droplets included. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |
| `S` | input | `m^2` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat and gases spread between the ports |
| `area_min` | `1e-10` | `m^2` | Area of the leak when closed |
| `area_max` | `1e-5` | `m^2` | Area when fully open |
| `Cd` | `0.64` |  | Discharge coefficient |
| `laminar_ratio` | `0.999` |  | Ratio of the pressures above which the flow is linear |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `stuck` | | | The valve does not move any more |
| `leaking` | | | Dirt or wear leaves a gap, also if the valve is closed |
| `leaking.gap` | `1e-6` | `m^2` | Area of the gap |
| `clogged` | | | Dirt narrows the opening |
| `clogged.share` | `0.2` |  | Area that is left, as a share |

Example: [Two nozzles that blow humid compressed air into the room](#two-nozzles-that-blow-humid-compressed-air-into-the-room)

## `foundation.moist_air.sensors`

### `sensors.flow`

**Flow sensor.** Shows the flows from A to B.

**Assumptions:** the sensor causes no loss.

**Equations:** M is the mass flow of all gases, V = M / density their volume flow and E the energy flow. MW, MG and MD are the mass flows of water vapour, trace gas and droplets. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |
| `M` | output | `kg/s` |
| `V` | output | `m^3/s` |
| `E` | output | `W` |
| `MW` | output | `kg/s` |
| `MG` | output | `kg/s` |
| `MD` | output | `kg/s` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signals are zero, as with a broken wire |
| `stuck` | | | The signals are as before, whatever happens |
| `biased` | | | M has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `kg/s` | Added to it |

Example: [Two nozzles that blow humid compressed air into the room](#two-nozzles-that-blow-humid-compressed-air-into-the-room)

### `sensors.moisture`

**Moisture and trace gas sensor.** Shows how much water and trace gas the air at a port contains.

**Assumptions:** nothing flows into the sensor.

**Equations:** RH is the partial pressure of water vapour over that of saturated vapour above liquid water, X the specific humidity, Y the mole fraction of water vapour and W its mass per mass of the other gases. XG and YG are the mass and mole fraction of the trace gas, and D is the mass of droplets per mass of moist air. Mass and energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `RH` | output |  |
| `X` | output |  |
| `Y` | output |  |
| `W` | output |  |
| `XG` | output |  |
| `YG` | output |  |
| `D` | output |  |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signals are zero, as with a broken wire |
| `stuck` | | | The signals are as before, whatever happens |
| `biased` | | | RH has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` |  | Added to it |

Example: [Water and carbon dioxide that people add to the air of a small room](#water-and-carbon-dioxide-that-people-add-to-the-air-of-a-small-room)

### `sensors.pressure`

**Pressure sensor.** Shows how far the pressure of A is above that of B.

**Assumptions:** nothing flows through the sensor.

**Equations:** S = p\_A - p\_B. If B is at a \`foundation.moist\_air.elements.reference\`, this is the absolute pressure of A. Mass and energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |
| `S` | output | `Pa` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `Pa` | Added to it |

Example: [Two nozzles that blow humid compressed air into the room](#two-nozzles-that-blow-humid-compressed-air-into-the-room)

### `sensors.properties`

**Moist air properties sensor.** Shows the properties of the mixture of gases at a port, without droplets.

**Assumptions:** nothing flows into the sensor.

**Equations:** those of the air in the network; see \`foundation.moist\_air.utilities.properties\`. Mass and energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `RHO` | output | `kg/m^3` |
| `H` | output | `J/kg` |
| `CP` | output | `J/(kg*K)` |
| `C` | output | `m/s` |
| `MU` | output | `Pa*s` |
| `K` | output | `W/(m*K)` |

Example: [Sources of moist air](#sources-of-moist-air)

### `sensors.temperature`

**Temperature sensor.** Shows the absolute temperature at a port.

**Assumptions:** nothing flows into the sensor. Between elements without volume, it shows the temperature of the mixture that flows by.

**Equations:** S = T\_A. Mass and energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `S` | output | `K` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `K` | Added to it |

Example: [Sources of moist air](#sources-of-moist-air)

## `foundation.moist_air.sources`

### `sources.constant_mass_flow`

**Constant mass flow source.** Moves a fixed mass flow from A to B.

**Assumptions:** the source is strong enough for any load and holds no air. With work\_model = isentropic it is an ideal compressor or turbine without losses, in which no water condenses.

**Equations:** mdot = mdot0. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat and gases spread between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the air |
| `mdot0` | `1e-3` | `kg/s` | Mass flow from A to B |

Example: [A cold pipe that takes water out of humid air](#a-cold-pipe-that-takes-water-out-of-humid-air)

### `sources.constant_moisture`

**Constant moisture source.** Adds a fixed flow of water to the air at A.

**Assumptions:** it mixes at once. Connect it to a volume. A negative flow takes it out of the air at the temperature there.

**Equations:** mdot = mdot0, and what enters has the enthalpy of water vapour or of liquid water at T0. Liquid water turns into vapour at once, which cools the air. Mass: adds mdot0. Energy: adds mdot0 times the enthalpy.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mdot0` | `1e-5` | `kg/s` | Mass flow into the air |
| `T0` | `293.15` | `K` | Temperature of what enters |
| `phase` | `foundation.enum.moisture_phase.vapour` |  | Whether vapour or liquid water enters |

Example: [Water and carbon dioxide that people add to the air of a small room](#water-and-carbon-dioxide-that-people-add-to-the-air-of-a-small-room)

### `sources.constant_pressure`

**Constant pressure source.** Holds B above A by a fixed pressure.

**Assumptions:** the source is strong enough for any load and holds no air. With work\_model = isentropic it is an ideal compressor or turbine without losses, in which no water condenses.

**Equations:** p\_B - p\_A = p0. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat and gases spread between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the air |
| `p0` | `1e4` | `Pa` | Pressure of B above A |

Example: [Sources of moist air](#sources-of-moist-air)

### `sources.constant_trace_gas`

**Constant trace gas source.** Adds a fixed flow of trace gas to the air at A.

**Assumptions:** it mixes at once. Connect it to a volume. A negative flow takes it out of the air at the temperature there.

**Equations:** mdot = mdot0, and what enters has the enthalpy of the trace gas at T0. Mass: adds mdot0. Energy: adds mdot0 times the enthalpy.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mdot0` | `1e-5` | `kg/s` | Mass flow into the air |
| `T0` | `293.15` | `K` | Temperature of what enters |

Example: [Water and carbon dioxide that people add to the air of a small room](#water-and-carbon-dioxide-that-people-add-to-the-air-of-a-small-room)

### `sources.constant_volume_flow`

**Constant volume flow source.** Moves a fixed volume flow from A to B, measured where the air enters.

**Assumptions:** the source is strong enough for any load and holds no air. With work\_model = isentropic it is an ideal compressor or turbine without losses, in which no water condenses.

**Equations:** mdot = density \* q0, with the density at the inlet. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat and gases spread between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the air |
| `q0` | `1e-3` | `m^3/s` | Volume flow from A to B |

Example: [Sources of moist air](#sources-of-moist-air)

### `sources.mass_flow`

**Mass flow source.** Moves a mass flow that follows a signal from A to B.

**Assumptions:** the source is strong enough for any load and holds no air. With work\_model = isentropic it is an ideal compressor or turbine without losses, in which no water condenses.

**Equations:** mdot = S. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |
| `S` | input | `kg/s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat and gases spread between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the air |

Example: [Sources of moist air](#sources-of-moist-air)

### `sources.moisture`

**Moisture source.** Adds a flow of water that follows a signal to the air at A.

**Assumptions:** it mixes at once. Connect it to a volume. A negative flow takes it out of the air at the temperature there.

**Equations:** mdot = S, and what enters has the enthalpy of water vapour or of liquid water at T0. Liquid water turns into vapour at once, which cools the air. Mass: adds S. Energy: adds S times the enthalpy.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `S` | input | `kg/s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T0` | `293.15` | `K` | Temperature of what enters |
| `phase` | `foundation.enum.moisture_phase.vapour` |  | Whether vapour or liquid water enters |

Example: [Water and carbon dioxide that people add to the air of a small room](#water-and-carbon-dioxide-that-people-add-to-the-air-of-a-small-room)

### `sources.pressure`

**Pressure source.** Holds B above A by a pressure that follows a signal.

**Assumptions:** the source is strong enough for any load and holds no air. With work\_model = isentropic it is an ideal compressor or turbine without losses, in which no water condenses.

**Equations:** p\_B - p\_A = S. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |
| `S` | input | `Pa` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat and gases spread between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the air |

Example: [Sources of moist air](#sources-of-moist-air)

### `sources.trace_gas`

**Trace gas source.** Adds a flow of trace gas that follows a signal to the air at A.

**Assumptions:** it mixes at once. Connect it to a volume. A negative flow takes it out of the air at the temperature there.

**Equations:** mdot = S, and what enters has the enthalpy of the trace gas at T0. Mass: adds S. Energy: adds S times the enthalpy.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `S` | input | `kg/s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T0` | `293.15` | `K` | Temperature of what enters |

Example: [Water and carbon dioxide that people add to the air of a small room](#water-and-carbon-dioxide-that-people-add-to-the-air-of-a-small-room)

### `sources.volume_flow`

**Volume flow source.** Moves a volume flow that follows a signal from A to B, measured where the air enters.

**Assumptions:** the source is strong enough for any load and holds no air. With work\_model = isentropic it is an ideal compressor or turbine without losses, in which no water condenses.

**Equations:** mdot = density \* S, with the density at the inlet. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |
| `B` | node | `foundation.moist_air.moist_air` |
| `S` | input | `m^3/s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat and gases spread between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the air |

Example: [Sources of moist air](#sources-of-moist-air)

## `foundation.moist_air.utilities`

### `utilities.properties`

**Moist air properties.** Sets the air of the network that it is connected to. Other networks keep theirs. The tables describe dry air, water vapour, carbon dioxide and liquid water until others are given.

**Assumptions:** a mixture of ideal gases whose specific heats depend on the temperature. Viscosity and conductivity are means by mass, which is close for the small shares of water and trace gas in air. Vapour and other gases do not change each other's saturation. The supplied tables hold from -50 to 200 degC, for liquid water also below 0 degC.

**Equations:** density = p / (R \* T) with R = x\_a \* R\_a + x\_w \* R\_w + x\_g \* R\_g, and the same mean for enthalpy and specific heat. RH = y\_w \* p / p\_ws(T). All enthalpies of water must count from one zero, because h\_w - h\_d is the heat of condensation. The diffusivities grow with T^1.81 / p. Mass: none passes through it. Energy: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.moist_air.moist_air` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `trace_gas_model` | `foundation.enum.trace_gas_model.none` |  | What is followed of a trace gas |
| `enable_droplets` | `0` |  | 1 if the air can carry droplets of water, otherwise 0 |
| `R_a` | `287.117` | `J/(kg*K)` | Gas constant of dry air |
| `R_w` | `461.518` | `J/(kg*K)` | Gas constant of water vapour |
| `R_g` | `188.924` | `J/(kg*K)` | Gas constant of the trace gas |
| `D_w` | `2.475e-5` | `m^2/s` | Diffusivity of water vapour in air at 20 degC and 1 atm |
| `D_g` | `1.569e-5` | `m^2/s` | Diffusivity of the trace gas in air at 20 degC and 1 atm |
| `T_TLU` | `own_T` |  | Temperatures of the tables, a row |
| `h_a_T` | `own_h_a` |  | Specific enthalpy of dry air over T\_TLU |
| `cp_a_T` | `own_cp_a` |  | Specific heat of dry air over T\_TLU |
| `mu_a_T` | `own_mu_a` |  | Dynamic viscosity of dry air over T\_TLU |
| `k_a_T` | `own_k_a` |  | Thermal conductivity of dry air over T\_TLU |
| `h_w_T` | `own_h_w` |  | Specific enthalpy of water vapour over T\_TLU |
| `cp_w_T` | `own_cp_w` |  | Specific heat of water vapour over T\_TLU |
| `mu_w_T` | `own_mu_w` |  | Dynamic viscosity of water vapour over T\_TLU |
| `k_w_T` | `own_k_w` |  | Thermal conductivity of water vapour over T\_TLU |
| `h_g_T` | `own_h_g` |  | Specific enthalpy of the trace gas over T\_TLU |
| `cp_g_T` | `own_cp_g` |  | Specific heat of the trace gas over T\_TLU |
| `mu_g_T` | `own_mu_g` |  | Dynamic viscosity of the trace gas over T\_TLU |
| `k_g_T` | `own_k_g` |  | Thermal conductivity of the trace gas over T\_TLU |
| `p_ws_T` | `own_p_ws` |  | Pressure of saturated water vapour over T\_TLU |
| `h_d_T` | `own_h_d` |  | Specific enthalpy of liquid water over T\_TLU |
| `T_min` | `223.15` | `K` | Lowest temperature of the range |
| `T_max` | `473.15` | `K` | Highest temperature of the range |
| `p_min` | `1e3` | `Pa` | Lowest pressure of the range |
| `p_max` | `2e6` | `Pa` | Highest pressure of the range |
| `range_check` | `foundation.enum.range_check.error` |  | What happens outside the range |

Example: [Water and carbon dioxide that people add to the air of a small room](#water-and-carbon-dioxide-that-people-add-to-the-air-of-a-small-room)

## Examples

### Sources of moist air

```scape
import foundation.moist_air.elements.*;
import foundation.moist_air.sources.*;

component air_supply
% Sources of moist air
% The supply follows signals: 2 bar, 320 K and 40 % relative humidity. A compressor
% without losses takes air from 1 to 2 bar and heats it from 300 K to 365 K.
  components
    pressure_command = foundation.signal.sources.constant(c = {2, 'bar'});
    temperature_command = foundation.signal.sources.constant(c = {320, 'K'});
    humidity_command = foundation.signal.sources.constant(c = 0.4);
    supply = controlled_reservoir;
    air = foundation.moist_air.sensors.properties;
    volume_command = foundation.signal.sources.constant(c = {1, 'l/s'});
    by_volume = volume_flow;
    mass_command = foundation.signal.sources.constant(c = {3, 'g/s'});
    by_mass = mass_flow;
    rise = foundation.signal.sources.constant(c = {1, 'bar'});
    booster = pressure;
    line = constant_volume_chamber(p.value = {3, 'bar'}, RH0 = 0.2);
    stopper = cap;
    room = reservoir(p0 = {1, 'bar'}, T0 = {300, 'K'}, RH0 = 0.3);
    compressor = constant_pressure(p0 = {1, 'bar'});
    outlet = foundation.moist_air.sensors.temperature;
    leak = local_restriction;
    fan = constant_volume_flow(q0 = {2, 'l/s'});
  end
  connections
    connect(pressure_command.y, supply.P);
    connect(temperature_command.y, supply.S);
    connect(humidity_command.y, supply.U);
    connect(volume_command.y, by_volume.S);
    connect(mass_command.y, by_mass.S);
    connect(rise.y, booster.S);
    connect(supply.A, air.A, by_volume.A, by_mass.A, booster.A);
    connect(booster.B, line.A, stopper.A);
    connect(by_volume.B, by_mass.B, room.A, compressor.A, leak.B, fan.A, fan.B);
    connect(compressor.B, outlet.A, leak.A);
  end
end
```

After 1 s, `by_volume.mdot` is 0.0021595 kg/s and `by_mass.mdot` is 0.003 kg/s and `air.RHO` is 2.1595 kg/m^3 and `line.p` is 300000 Pa and `outlet.S` is 365.4 K and `fan.mdot` is 0.0023126 kg/s.

### Two nozzles that blow humid compressed air into the room

```scape
import foundation.moist_air.elements.*;

component blown_humid_air
% Two nozzles that blow humid compressed air into the room
% The flow is choked, so it depends only on the line and the opening. The water that
% each kilogram of air contains goes with it.
  components
    line = reservoir(p0 = {6, 'bar'}, RH0 = 0.2);
    meter = foundation.moist_air.sensors.flow;
    nozzle = local_restriction(area = {1, 'mm^2'}, Cd = 0.8);
    command = foundation.signal.sources.constant(c = {0.5, 'mm^2'});
    valve = variable_local_restriction(Cd = 0.8);
    room = reservoir;
    gauge = foundation.moist_air.sensors.pressure;
    vacuum = reference;
  end
  connections
    connect(line.A, meter.A, valve.A, gauge.A);
    connect(gauge.B, vacuum.A);
    connect(meter.B, nozzle.A);
    connect(command.y, valve.S);
    connect(nozzle.B, valve.B, room.A);
  end
end
```

After 1 s, `meter.M` is 0.0011327 kg/s and `meter.MW` is 5.50e-7 kg/s and `valve.mdot` is 0.00056637 kg/s and `gauge.S` is 600000 Pa.

### A cold pipe that takes water out of humid air

```scape
import foundation.moist_air.elements.*;

component cooling_coil
% A cold pipe that takes water out of humid air
% The air enters at 40 degC with 80 % relative humidity. The balances of energy and
% water of the one segment, with Nu = 3.66, give its temperature and the condensate.
  components
    hot = reservoir(T0 = {313.15, 'K'}, RH0 = 0.8);
    fan = foundation.moist_air.sources.constant_mass_flow(mdot0 = {2e-5, 'kg/s'}, ...
        work_model = foundation.enum.source_work.none);
    coil = pipe(length = {0.1, 'm'}, T_start = {313.15, 'K'});
    room = reservoir;
    cold = foundation.thermal.sources.constant_temperature(T0 = {293.15, 'K'});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(hot.A, fan.A);
    connect(fan.B, coil.A);
    connect(coil.B, room.A);
    connect(cold.B, coil.H);
    connect(cold.A, zero.H);
  end
end
```

After 200 s, `coil.cell.T` is 301.32 K and `coil.W` is 2.836e-7 kg/s and `cold.Q` is -0.936 J/s.

### A closed vessel of humid air that cools down

```scape
import foundation.moist_air.elements.*;

component misty_vessel
% A closed vessel of humid air that cools down
% At 280 K the air holds only the vapour of saturated air: its pressure of 991.8 Pa
% times the volume over 461.518 J/(kg*K) * 280 K. The rest has become water.
  components
    vessel = constant_volume_chamber(volume = {1, 'm^3'}, RH0 = 0.9);
    wall = foundation.thermal.elements.resistance(resistance = {0.1, 'K/W'});
    ice = foundation.thermal.sources.constant_temperature(T0 = {280, 'K'});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(vessel.H, wall.A);
    connect(wall.B, ice.B);
    connect(ice.A, zero.H);
  end
end
```

After 4000 s, `vessel.mass_w` is 0.0077 kg and `vessel.T` is 280.0 K.

### A humid pneumatic cylinder and a vane that press against springs

```scape
import foundation.moist_air.elements.*;

component moist_drives
% A humid pneumatic cylinder and a vane that press against springs
% At rest the force of the cylinder is the pressure above that of the room times the
% area of the piston, and the torque of the vane that pressure times its displacement.
  components
    line = reservoir(RH0 = 0.1, p0 = {5, 'bar'});
    valve = local_restriction;
    throttle = local_restriction;
    cylinder = translational_mechanical_converter(area = {1e-3, 'm^2'});
    load = foundation.mechanical.translational.mass(mass = {2, 'kg'});
    press = foundation.mechanical.translational.spring(spr_rate = {1e4, 'N/m'});
    slide = foundation.mechanical.translational.damper(D = {200, 'N*s/m'});
    frame = foundation.mechanical.translational.reference;
    vane = rotational_mechanical_converter(displacement = {1e-4, 'm^3/rad'});
    twist = foundation.mechanical.rotational.spring(spr_rate = {50, 'N*m/rad'});
    bearing = foundation.mechanical.rotational.damper(D = {5, 'N*m*s/rad'});
    base = foundation.mechanical.rotational.reference;
  end
  connections
    connect(line.A, valve.A, throttle.A);
    connect(valve.B, cylinder.A);
    connect(cylinder.R, load.M, press.R, slide.R);
    connect(cylinder.C, press.C, slide.C, frame.V);
    connect(throttle.B, vane.A);
    connect(vane.R, twist.R, bearing.R);
    connect(vane.C, twist.C, bearing.C, base.W);
  end
end
```

After 5 s, `cylinder.x` is 0.03987 m and `vane.angle` is 0.797 rad.

### Water and carbon dioxide that people add to the air of a small room

```scape
import foundation.moist_air.elements.*;
import foundation.moist_air.sources.*;

component people_in_a_room
% Water and carbon dioxide that people add to the air of a small room
% The outdoor air enters at 10 g/s. In the end the room has the mean composition of all
% that enters: 30 mg/s of carbon dioxide and as much water vapour besides the air. The
% filter behind the fan loses the 100 Pa that it is known to lose at this flow.
  components
    outdoors = reservoir;
    fan = constant_mass_flow(mdot0 = {0.01, 'kg/s'});
    filter = flow_resistance;
    room = constant_volume_chamber(volume = {1, 'm^3'});
    breath = constant_moisture(mdot0 = {1e-5, 'kg/s'}, T0 = {308.15, 'K'});
    steam = moisture;
    exhaled = constant_trace_gas(mdot0 = {2e-5, 'kg/s'}, T0 = {308.15, 'K'});
    flame = trace_gas;
    kettle = foundation.signal.sources.constant(c = {20, 'mg/s'});
    candle = foundation.signal.sources.constant(c = {10, 'mg/s'});
    window = local_restriction(area = {20, 'cm^2'});
    shares = foundation.moist_air.sensors.moisture;
    air = foundation.moist_air.utilities.properties(...
        trace_gas_model = foundation.enum.trace_gas_model.track_properties);
  end
  connections
    connect(outdoors.A, fan.A, air.A, window.B);
    connect(kettle.y, steam.S);
    connect(candle.y, flame.S);
    connect(fan.B, filter.A);
    connect(filter.B, room.A, breath.A, steam.A, exhaled.A, flame.A, window.A, shares.A);
  end
end
```

After 3000 s, `shares.XG` is 0.002982 and `shares.YG` is 0.001952 and `shares.X` is 0.01015 and `filter.dp` is 100.0 Pa.
