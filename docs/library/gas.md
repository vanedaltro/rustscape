<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Gas parts

Gases that carry mass and energy.

- Pressures and temperatures are absolute. Flows are positive from `A` to `B`.
- The energy flow `Phi` is the enthalpy that the gas carries plus the heat it conducts. It is itself a power, which energy accounts count. `FluidMeter` also accounts for the mass.
- Every network needs something that stores gas, such as a chamber, a pipe or a reservoir.
- A network contains dry air as a perfect gas unless `utilities.properties` is connected to it. That part also chooses a semi-perfect gas, whose properties follow the temperature, or a real gas with tables over pressure and temperature. Its default tables are dry air from 200 to 1000 K and up to 10 MPa.
- A flow of gas chokes in a restriction, but not in a pipe. A fast pipe gives a warning.
- Sources do the work of an ideal compressor. `work_model = foundation.enum.source_work.none` leaves it out.
- A volume flow is measured where the gas enters.
- [pneumatic cylinder](#a-cylinder-with-air-on-both-sides-that-moves-a-load-out-and-back) is a whole system.

## `foundation.gas`

### `gas`

**Gas.** A gas with an absolute pressure and a temperature. The mass flows and the energy flows into a junction add up to zero. An energy flow is the enthalpy that the gas carries plus the heat it conducts; it is itself a power, and pressure times mass flow is not one. The values describe dry air as a perfect gas until \`foundation.gas.utilities.properties\` in the same network gives others. A node also has the intermediates Z, rho, h, s, cp, kappa, mu and k, the properties of the gas there.

| Variable | Kind | Unit |
|---|---|---|
| `p` | potential |  |
| `T` | potential |  |
| `mdot` | flow |  |
| `Phi` | flow |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `gas_spec` | `1` |  | 1 perfect, 2 semiperfect, 3 real gas |
| `R_gas` | `287.117` | `J/(kg*K)` | Specific gas constant |
| `T_ref` | `293.15` | `K` | Temperature at which the values hold |
| `h_ref` | `293.4e3` | `J/kg` | Specific enthalpy at T\_ref |
| `cp_ref` | `1004.7` | `J/(kg*K)` | Specific heat at constant pressure |
| `mu_ref` | `18.24e-6` | `Pa*s` | Dynamic viscosity |
| `k_ref` | `25.72e-3` | `W/(m*K)` | Thermal conductivity |
| `T_min` | `200` | `K` | Lowest temperature of the range |
| `T_max` | `1000` | `K` | Highest temperature of the range |
| `p_min` | `1e3` | `Pa` | Lowest pressure of the range |
| `p_max` | `2e6` | `Pa` | Highest pressure of the range |
| `properties_range_check` | `1` |  | 1 stops outside the range, 2 warns, 3 does neither |

## `foundation.gas.elements`

### `elements.cap`

**Cap.** Closes a port. Nothing flows through it.

**Assumptions:** tight, and a perfect insulator.

**Equations:** mass flow and energy flow are zero, as at every port without connection. Mass: none passes through it. Energy: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |

Example: [Sources of gas that follow signals](#sources-of-gas-that-follow-signals)

### `elements.constant_volume_chamber`

**Constant volume chamber.** A rigid vessel full of gas, whose wall can take up or give off heat.

**Assumptions:** pressure and temperature are the same everywhere in the chamber; the speed of the gas in it is negligible.

**Equations:** mass = volume \* density; energy = mass \* h - p \* volume; rate of the mass = mass flow at A; rate of the energy = energy flow at A + heat flow at H. Mass: stores volume \* density. Energy: stores mass \* h - p \* volume.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `H` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `volume` | `1e-3` | `m^3` | Volume |

Example: [Two bottles that share their gas](#two-bottles-that-share-their-gas)

### `elements.controlled_reservoir`

**Controlled reservoir.** A supply of any size whose pressure and temperature follow signals.

**Assumptions:** any amount of gas can enter or leave.

**Equations:** p = P and T = S. Mass: supplies or takes whatever flows. Energy: supplies or takes whatever flows.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `P` | input | `Pa` |
| `S` | input | `K` |

Example: [Sources of gas that follow signals](#sources-of-gas-that-follow-signals)

### `elements.double_acting_cylinder`

**Double-acting cylinder.** A cylinder with gas on both sides of its piston. Pressure at A pushes the rod R out against the case C, and pressure at B pulls it in.

**Assumptions:** no friction and no leak; add them outside. The piston has no mass.

**Equations:** two \`translational\_mechanical\_converter\` and a smooth hard stop at both ends of the stroke. Mass: stores what is in both chambers. Energy: stores that of both chambers; heat enters them at HA and HB.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |
| `HA` | node | `foundation.thermal.thermal` |
| `HB` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area_A` | `1e-3` | `m^2` | Area of the piston on the side of A |
| `area_B` | `7e-4` | `m^2` | Area on the side of B, less that of the rod |
| `stroke` | `0.2` | `m` | Distance between the ends |
| `dead_volume` | `1e-5` | `m^3` | Volume left on each side at its end |
| `p_environment` | `101325` | `Pa` | Pressure around the rod |
| `stiffness` | `1e8` | `N/m` | Stiffness of the ends |
| `damping` | `1e4` | `N*s/m` | Damping of the ends |
| `p_A_start` | `101325` | `Pa` | Pressure on the side of A at the start |
| `p_B_start` | `101325` | `Pa` | Pressure on the side of B at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `x_start` | `0` | `m` | Position at the start, 0 with A empty |

Example: [A cylinder with air on both sides that moves a load out and back](#a-cylinder-with-air-on-both-sides-that-moves-a-load-out-and-back)

### `elements.flow_resistance`

**Flow resistance.** A pressure loss given by one measured point. It grows with the square of the flow, and in proportion to it near zero.

**Assumptions:** the loss does not depend on the density, the flow is far from the speed of sound, no heat enters, and the gas in the element is part of the volumes next to it.

**Equations:** dp = K \* mdot \* sqrt(mdot^2 + (laminar\_fraction \* mdot\_nominal)^2), with K such that delta\_p\_nominal belongs to mdot\_nominal; the energy flow is the mass flow times the enthalpy upstream, and heat conduction near zero flow. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `mdot_nominal` | `1e-3` | `kg/s` | Mass flow of the known point |
| `delta_p_nominal` | `1e4` | `Pa` | Pressure loss of the known point |
| `laminar_fraction` | `0.01` |  | Share of mdot\_nominal below which the loss is linear |

Example: [Two bottles that share their gas](#two-bottles-that-share-their-gas)

### `elements.local_restriction`

**Local restriction.** A fixed opening, such as an orifice or a nozzle. If the pressure behind it is below about half of that in front, the flow is choked: it no longer depends on the pressure behind.

**Assumptions:** the gas reaches the opening without loss or heat exchange, its speed at the ports is negligible, and its kinetic energy behind the opening turns into heat. The isentropic exponent stays that of the gas in front, which is exact for a perfect gas. For real air from 250 to 1000 K the flow is then at most 0.5 % off up to 2 MPa and 1.5 % off up to 8 MPa. The element holds no gas.

**Equations:** mdot = Cd \* area \* sqrt(2 \* kappa / (kappa - 1) \* p \* rho \* (r^(2/kappa) - r^((kappa+1)/kappa))) with p and rho in front and r the ratio of the pressures, but at least (2/(kappa+1))^(kappa/(kappa-1)); see \`foundation.fluid.nozzle\`. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `area` | `1e-5` | `m^2` | Area of the opening |
| `Cd` | `0.64` |  | Discharge coefficient |
| `laminar_ratio` | `0.999` |  | Ratio of the pressures above which the flow is linear |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `clogged` | | | Dirt narrows the opening |
| `clogged.share` | `0.2` |  | Area that is left, as a share |

Example: [An ideal compressor that feeds a nozzle](#an-ideal-compressor-that-feeds-a-nozzle)

### `elements.pipe`

**Pipe.** A rigid pipe of constant section with friction, stored gas and heat exchange with its wall at H.

**Assumptions:** horizontal pipe, developed flow, rigid walls, one temperature of the wall. The gas is slow: its inertia and kinetic energy are left out, and the flow does not choke. Above 0.3 times the speed of sound there is a warning; put a \`foundation.gas.elements.local\_restriction\` where a flow may choke. More segments resolve temperatures and pressures better.

**Equations:** each segment has a volume in its middle, and the flow between two middles follows from the loss of \`foundation.fluid.wall\_friction\`: Darcy and Weisbach with the mean density, shape\_factor / Re in laminar and Haaland's factor in turbulent flow. The heat flow of a segment is Nu \* k / diameter \* its share of wall\_area \* (T\_H - T), where Nu is Nu\_laminar or follows from Gnielinski; see \`foundation.fluid.wall\_heat\_transfer\`. Mass: stores area \* length \* density. Energy: stores mass \* h - p \* volume.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |
| `H` | node | `foundation.thermal.thermal` |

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

Example: [A slow flow of air through a hot pipe](#a-slow-flow-of-air-through-a-hot-pipe)

### `elements.reference`

**Absolute zero of pressure and temperature.** Gives sensors a port at 0 Pa and 0 K, so that they show absolute values.

**Assumptions:** none.

**Equations:** p = 0 and T = 0. Mass: takes whatever arrives. Connect it to sensors, not to vessels or pipes.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |

Example: [Two nozzles that blow compressed air into the room](#two-nozzles-that-blow-compressed-air-into-the-room)

### `elements.reservoir`

**Reservoir.** A supply so large that its pressure and temperature stay the same, such as the atmosphere.

**Assumptions:** any amount of gas can enter or leave.

**Equations:** p = p0 and T = T0. Mass: supplies or takes whatever flows. Energy: supplies or takes whatever flows.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `p0` | `101325` | `Pa` | Absolute pressure |
| `T0` | `293.15` | `K` | Temperature |

Example: [An ideal compressor that feeds a nozzle](#an-ideal-compressor-that-feeds-a-nozzle)

### `elements.rotational_mechanical_converter`

**Rotational mechanical converter.** A chamber with a vane. Pressure turns R forward against C, and the volume grows as R turns forward. Exchange R and C for a chamber on the other side.

**Assumptions:** no friction and no leak at the vane, which has no inertia. Nothing stops it; use a hard stop. The vane must not use up the volume.

**Equations:** volume = dead\_volume + displacement \* angle; mass = volume \* density; t = -(p - p\_environment) \* displacement is the torque from R through the converter to C. Mass: stores volume \* density. Energy: stores mass \* h - p \* volume, and gives p \* the rate of the volume to the vane and the environment.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `H` | node | `foundation.thermal.thermal` |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `displacement` | `1e-4` | `m^3/rad` | Volume swept for each radian |
| `dead_volume` | `1e-5` | `m^3` | Volume at an angle of zero |
| `p_environment` | `101325` | `Pa` | Pressure behind the vane |

Example: [A pneumatic cylinder and a vane that press against springs](#a-pneumatic-cylinder-and-a-vane-that-press-against-springs)

### `elements.translational_mechanical_converter`

**Translational mechanical converter.** A cylinder with a piston. Pressure pushes R forward against C, and the volume grows as R moves forward. Exchange R and C for a chamber on the other side.

**Assumptions:** no friction and no leak at the piston, which has no mass. Nothing stops it; use a hard stop. The piston must not use up the volume.

**Equations:** volume = dead\_volume + area \* x; mass = volume \* density; f = -(p - p\_environment) \* area is the force from R through the converter to C. Mass: stores volume \* density. Energy: stores mass \* h - p \* volume, and gives p \* the rate of the volume to the piston and the environment.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `H` | node | `foundation.thermal.thermal` |
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area` | `1e-3` | `m^2` | Area of the piston |
| `dead_volume` | `1e-5` | `m^3` | Volume at x = 0 |
| `p_environment` | `101325` | `Pa` | Pressure behind the piston |

Example: [A pneumatic cylinder and a vane that press against springs](#a-pneumatic-cylinder-and-a-vane-that-press-against-springs)

### `elements.variable_local_restriction`

**Variable local restriction.** An opening whose area follows a signal, such as a valve. If the pressure behind it is below about half of that in front, the flow is choked: it no longer depends on the pressure behind.

**Assumptions:** those of \`foundation.gas.elements.local\_restriction\`. The signal is held between area\_min and area\_max.

**Equations:** those of \`foundation.gas.elements.local\_restriction\`, with the area S. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |
| `S` | input | `m^2` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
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

Example: [Two nozzles that blow compressed air into the room](#two-nozzles-that-blow-compressed-air-into-the-room)

## `foundation.gas.sensors`

### `sensors.flow`

**Flow sensor.** Shows the flows from A to B.

**Assumptions:** the sensor causes no loss.

**Equations:** M is the mass flow, V = M / density the volume flow and E the energy flow, which is the enthalpy that the gas carries plus conducted heat. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |
| `M` | output | `kg/s` |
| `V` | output | `m^3/s` |
| `E` | output | `W` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signals are zero, as with a broken wire |
| `stuck` | | | The signals are as before, whatever happens |
| `biased` | | | M has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `kg/s` | Added to it |

Example: [Two nozzles that blow compressed air into the room](#two-nozzles-that-blow-compressed-air-into-the-room)

### `sensors.pressure`

**Pressure sensor.** Shows how far the pressure of A is above that of B.

**Assumptions:** nothing flows through the sensor.

**Equations:** S = p\_A - p\_B. If B is at a \`foundation.gas.elements.reference\`, this is the absolute pressure of A. Mass and energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |
| `S` | output | `Pa` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `Pa` | Added to it |

Example: [Two nozzles that blow compressed air into the room](#two-nozzles-that-blow-compressed-air-into-the-room)

### `sensors.properties`

**Gas properties sensor.** Shows the properties of the gas at a port.

**Assumptions:** nothing flows into the sensor.

**Equations:** those of the gas in the network; see \`foundation.gas.utilities.properties\`. Mass and energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `RHO` | output | `kg/m^3` |
| `H` | output | `J/kg` |
| `S` | output | `J/(kg*K)` |
| `CP` | output | `J/(kg*K)` |
| `C` | output | `m/s` |
| `MU` | output | `Pa*s` |
| `K` | output | `W/(m*K)` |

Example: [Sources of gas that follow signals](#sources-of-gas-that-follow-signals)

### `sensors.temperature`

**Temperature sensor.** Shows the absolute temperature at a port.

**Assumptions:** nothing flows into the sensor. Between elements without volume, it shows the temperature of the mixture that flows by.

**Equations:** S = T\_A. Mass and energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `S` | output | `K` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `K` | Added to it |

Example: [An ideal compressor that feeds a nozzle](#an-ideal-compressor-that-feeds-a-nozzle)

## `foundation.gas.sources`

### `sources.constant_mass_flow`

**Constant mass flow source.** Moves a fixed mass flow from A to B.

**Assumptions:** the source is strong enough for any load and holds no gas. With work\_model = isentropic it is an ideal compressor or turbine without losses.

**Equations:** mdot = mdot0. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the gas |
| `mdot0` | `1e-3` | `kg/s` | Mass flow from A to B |

Example: [A slow flow of air through a hot pipe](#a-slow-flow-of-air-through-a-hot-pipe)

### `sources.constant_pressure`

**Constant pressure source.** Holds B above A by a fixed pressure.

**Assumptions:** the source is strong enough for any load and holds no gas. With work\_model = isentropic it is an ideal compressor or turbine without losses.

**Equations:** p\_B - p\_A = p0. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the gas |
| `p0` | `1e4` | `Pa` | Pressure of B above A |

Example: [An ideal compressor that feeds a nozzle](#an-ideal-compressor-that-feeds-a-nozzle)

### `sources.constant_volume_flow`

**Constant volume flow source.** Moves a fixed volume flow from A to B, measured where the gas enters.

**Assumptions:** the source is strong enough for any load and holds no gas. With work\_model = isentropic it is an ideal compressor or turbine without losses.

**Equations:** mdot = density \* q0, with the density at the inlet. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the gas |
| `q0` | `1e-3` | `m^3/s` | Volume flow from A to B |

Example: [An ideal compressor that feeds a nozzle](#an-ideal-compressor-that-feeds-a-nozzle)

### `sources.mass_flow`

**Mass flow source.** Moves a mass flow that follows a signal from A to B.

**Assumptions:** the source is strong enough for any load and holds no gas. With work\_model = isentropic it is an ideal compressor or turbine without losses.

**Equations:** mdot = S. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |
| `S` | input | `kg/s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the gas |

Example: [Sources of gas that follow signals](#sources-of-gas-that-follow-signals)

### `sources.pressure`

**Pressure source.** Holds B above A by a pressure that follows a signal.

**Assumptions:** the source is strong enough for any load and holds no gas. With work\_model = isentropic it is an ideal compressor or turbine without losses.

**Equations:** p\_B - p\_A = S. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |
| `S` | input | `Pa` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the gas |

Example: [Sources of gas that follow signals](#sources-of-gas-that-follow-signals)

### `sources.volume_flow`

**Volume flow source.** Moves a volume flow that follows a signal from A to B, measured where the gas enters.

**Assumptions:** the source is strong enough for any load and holds no gas. With work\_model = isentropic it is an ideal compressor or turbine without losses.

**Equations:** mdot = density \* S, with the density at the inlet. Mass: passes on all of it. Energy: adds the work of a change without heat exchange or friction, or nothing.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |
| `S` | input | `m^3/s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `work_model` | `foundation.enum.source_work.isentropic` |  | Whether the source does work on the gas |

Example: [Sources of gas that follow signals](#sources-of-gas-that-follow-signals)

## `foundation.gas.utilities`

### `utilities.properties`

**Gas properties.** Sets the gas of the network that it is connected to. Other networks keep theirs. The tables describe dry air until others are given; only those of the chosen kind of gas are used, and the others need not fit to T\_TLU and p\_TLU.

**Assumptions:** depend on gas\_spec. perfect\_gas      specific heat, viscosity and conductivity are constant semiperfect\_gas  they depend on the temperature, and p = density \* R\_gas \* T real\_gas         everything depends on pressure and temperature The supplied tables of dry air hold from 200 K to 1000 K and up to 10 MPa. Keep to temperatures above the critical one, because no liquid forms.

**Equations:** density = p / (Z \* R\_gas \* T). For a perfect gas Z = 1 and h = h\_ref + cp\_ref \* (T - T\_ref). Between the points of a table the values are smooth. The dry air of the tables is that of \`foundation.gas.dry\_air\`. Mass: none passes through it. Energy: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `gas_spec` | `foundation.enum.gas_spec.perfect_gas` |  | Kind of gas |
| `R_gas` | `287.117` | `J/(kg*K)` | Specific gas constant |
| `T_ref` | `293.15` | `K` | Temperature at which the values hold (perfect gas) |
| `h_ref` | `293.4e3` | `J/kg` | Specific enthalpy at T\_ref (perfect gas) |
| `cp_ref` | `1004.7` | `J/(kg*K)` | Specific heat at constant pressure (perfect gas) |
| `mu_ref` | `18.24e-6` | `Pa*s` | Dynamic viscosity (perfect gas) |
| `k_ref` | `25.72e-3` | `W/(m*K)` | Thermal conductivity (perfect gas) |
| `T_TLU` | `air_T` |  | Temperatures of the tables, a row |
| `h_T` | `air_h_T` |  | Specific enthalpy over T\_TLU (semiperfect gas) |
| `s_T` | `foundation.gas.table_entropy(T_TLU, used_h_T)` |  | Specific entropy at 1 atm over T\_TLU (semiperfect gas) |
| `cp_T` | `air_cp_T` |  | Specific heat over T\_TLU (semiperfect gas) |
| `mu_T` | `air_mu_T` |  | Dynamic viscosity over T\_TLU (semiperfect gas) |
| `k_T` | `air_k_T` |  | Thermal conductivity over T\_TLU (semiperfect gas) |
| `p_TLU` | `air_p` |  | Pressures of the tables, a column (real gas) |
| `rho_pT` | `air_P./(air_Z_pT.*air_RT)` | `1/J/(kg*K)` | Density, a row for each pressure (real gas) |
| `h_pT` | `air_h_pT` |  | Specific enthalpy (real gas) |
| `s_pT` | `air_sigma_pT - {287.1171, 'J/(kg*K)'}*log(air_P/{101325, 'Pa'})` |  | Specific entropy (real gas) |
| `cp_pT` | `air_cp_pT` |  | Specific heat (real gas) |
| `a_pT` | `sqrt(air_kappa_pT.*air_Z_pT.*air_RT)` |  | Speed of sound (real gas) |
| `mu_pT` | `air_mu_pT` |  | Dynamic viscosity (real gas) |
| `k_pT` | `air_k_pT` |  | Thermal conductivity (real gas) |
| `T_min` | `200` | `K` | Lowest temperature of the range |
| `T_max` | `1000` | `K` | Highest temperature of the range |
| `p_min` | `1e3` | `Pa` | Lowest pressure of the range |
| `p_max` | `2e6` | `Pa` | Highest pressure of the range |
| `range_check` | `foundation.enum.range_check.error` |  | What happens outside the range |

Example: [Two bottles that share their gas](#two-bottles-that-share-their-gas)

## Examples

### Two nozzles that blow compressed air into the room

```scape
import foundation.gas.elements.*;

component choked_nozzles
% Two nozzles that blow compressed air into the room
% The room is far below half of the pressure in the line, so the flow depends only on
% the line and the opening. One nozzle is a valve that is half open.
  components
    line = reservoir(p0 = {6, 'bar'});
    meter = foundation.gas.sensors.flow;
    nozzle = local_restriction(area = {1, 'mm^2'}, Cd = 0.8);
    command = foundation.signal.sources.constant(c = {0.5, 'mm^2'});
    valve = variable_local_restriction(Cd = 0.8);
    room = reservoir;
    gauge = foundation.gas.sensors.pressure;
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

After 1 s, `meter.M` is 0.0011329 kg/s and `valve.mdot` is 0.00056646 kg/s and `gauge.S` is 600000 Pa.

### Sources of gas that follow signals

```scape
import foundation.gas.elements.*;
import foundation.gas.sources.*;

component controlled_flows
% Sources of gas that follow signals
% All of them take air from a supply at 2 bar and 320 K. The pressure source holds a
% closed line 1 bar above the supply.
  components
    pressure_command = foundation.signal.sources.constant(c = {2, 'bar'});
    temperature_command = foundation.signal.sources.constant(c = {320, 'K'});
    supply = controlled_reservoir;
    air = foundation.gas.sensors.properties;
    volume_command = foundation.signal.sources.constant(c = {1, 'l/s'});
    by_volume = volume_flow;
    mass_command = foundation.signal.sources.constant(c = {3, 'g/s'});
    by_mass = mass_flow;
    rise = foundation.signal.sources.constant(c = {1, 'bar'});
    booster = pressure;
    gauge = foundation.gas.sensors.pressure;
    line = constant_volume_chamber(p.value = {3, 'bar'});
    stopper = cap;
    room = reservoir;
  end
  connections
    connect(pressure_command.y, supply.P);
    connect(temperature_command.y, supply.S);
    connect(volume_command.y, by_volume.S);
    connect(mass_command.y, by_mass.S);
    connect(rise.y, booster.S);
    connect(supply.A, air.A, by_volume.A, by_mass.A, booster.A, gauge.B);
    connect(by_volume.B, by_mass.B, room.A);
    connect(booster.B, line.A, stopper.A, gauge.A);
  end
end
```

After 1 s, `by_volume.mdot` is 0.0021768 kg/s and `by_mass.mdot` is 0.003 kg/s and `gauge.S` is 100000 Pa and `air.RHO` is 2.1768 kg/m^3 and `air.C` is 358.66 m/s.

### Two bottles that share their gas

```scape
import foundation.gas.elements.*;

component filled_bottles
% Two bottles that share their gas
% A full bottle is connected to one of the same size that holds air at 1 bar. The
% final pressure is the mean of both, because no heat enters.
  components
    full = constant_volume_chamber(p.value = {3, 'bar'});
    empty = constant_volume_chamber(p.value = {1, 'bar'});
    valve = flow_resistance;
    air = foundation.gas.utilities.properties;
  end
  connections
    connect(full.A, valve.A, air.A);
    connect(valve.B, empty.A);
  end
end
```

After 30 s, `full.p` is 200000 Pa and `empty.p` is 200000 Pa.

### A slow flow of air through a hot pipe

```scape
import foundation.gas.elements.*;

component heated_pipe
% A slow flow of air through a hot pipe
% The flow is laminar, so each of the four segments brings the air closer to the wall
% by the factor 1/(1 + Nu*k*wall_area/(4*diameter*mdot*cp)).
  components
    room = reservoir;
    pump = foundation.gas.sources.constant_mass_flow(mdot0 = {2e-5, 'kg/s'}, ...
        work_model = foundation.enum.source_work.none);
    hot = pipe(length = {0.2, 'm'}, segments = 4);
    wall = foundation.thermal.sources.constant_temperature(T0 = {400, 'K'});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(room.A, pump.A, hot.B);
    connect(pump.B, hot.A);
    connect(wall.B, hot.H);
    connect(wall.A, zero.H);
  end
end
```

After 200 s, `hot.cell(4).T` is 388.2 K and `wall.Q` is 1.91 J/s.

### An ideal compressor that feeds a nozzle

```scape
import foundation.gas.elements.*;

component hot_compressor
% An ideal compressor that feeds a nozzle
% It raises the pressure from 1 to 5 bar, which heats the air from 300 K to 475 K. A
% fan moves a fixed volume of the same air.
  components
    room = reservoir(p0 = {1, 'bar'}, T0 = {300, 'K'});
    compressor = foundation.gas.sources.constant_pressure(p0 = {4, 'bar'});
    outlet = foundation.gas.sensors.temperature;
    nozzle = local_restriction(area = {2, 'mm^2'}, Cd = 0.64);
    fan = foundation.gas.sources.constant_volume_flow(q0 = {2, 'l/s'});
  end
  connections
    connect(room.A, compressor.A, nozzle.B, fan.A, fan.B);
    connect(compressor.B, outlet.A, nozzle.A);
  end
end
```

After 1 s, `outlet.S` is 475.19 K and `compressor.work` is 208.8 W and `fan.mdot` is 0.0023219 kg/s.

### A cylinder with air on both sides that moves a load out and back

```scape
import foundation.gas.elements.*;

component pneumatic_cylinder
% A cylinder with air on both sides that moves a load out and back
% Four openings of a directional valve connect a supply of 7 bar and the room to a
% cylinder of 32 mm that moves 5 kg against 100 N and a brake. The valve pushes the rod
% out at first and pulls it back from 0.5 s on. The walls keep the air at 20 degC, so
% p * V = m * R * T gives the pressures. The results, on the way back, come from another
% program that integrates the flows through the openings and the motion.
  components
    supply = reservoir(p0 = {7, 'bar'});
    room = reservoir;
    out = foundation.signal.sources.time_table(t_table = {[0, 0.01, 0.5, 0.51, 9], 's'}, ...
        y_table = {[0, 5, 5, 0, 0], 'mm^2'});
    back = foundation.signal.sources.time_table(t_table = {[0, 0.5, 0.51, 9], 's'}, ...
        y_table = {[0, 0, 5, 5], 'mm^2'});
    supply_to_a = variable_local_restriction;
    b_to_room = variable_local_restriction;
    supply_to_b = variable_local_restriction;
    a_to_room = variable_local_restriction;
    cylinder = double_acting_cylinder(area_A = {8.04, 'cm^2'}, area_B = {6.91, 'cm^2'}, ...
        stroke = {0.1, 'm'});
    walls = foundation.thermal.sources.constant_temperature(T0 = {20, 'degC'});
    zero = foundation.thermal.elements.reference;
    load = foundation.mechanical.translational.mass(mass = {5, 'kg'});
    weight = foundation.mechanical.sources.constant_force(f0 = {-100, 'N'});
    brake = foundation.mechanical.translational.damper(D = {200, 'N*s/m'});
    rod = foundation.mechanical.sensors.translational_motion;
    frame = foundation.mechanical.translational.reference;
  end
  connections
    connect(supply.A, supply_to_a.A, supply_to_b.A);
    connect(room.A, a_to_room.B, b_to_room.B);
    connect(supply_to_a.B, cylinder.A, a_to_room.A);
    connect(supply_to_b.B, cylinder.B, b_to_room.A);
    connect(out.y, supply_to_a.S, b_to_room.S);
    connect(back.y, supply_to_b.S, a_to_room.S);
    connect(zero.H, walls.A);
    connect(walls.B, cylinder.HA, cylinder.HB);
    connect(cylinder.R, load.M, weight.R, brake.R, rod.R);
    connect(cylinder.C, weight.C, brake.C, rod.C, frame.V);
  end
end
```

After 0.6 s, `rod.x` is 0.0629 m and `rod.v` is -0.691 m/s.

### A pneumatic cylinder and a vane that press against springs

```scape
import foundation.gas.elements.*;

component pneumatic_drives
% A pneumatic cylinder and a vane that press against springs
% At rest the force of the cylinder is the pressure above that of the room times the
% area of the piston, and the torque of the vane that pressure times its displacement.
  components
    line = reservoir(p0 = {5, 'bar'});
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
