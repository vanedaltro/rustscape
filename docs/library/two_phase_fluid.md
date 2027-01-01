<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Two-phase fluid parts

Fluids that are liquid, vapour or a mixture of both, such as the water of a boiler or the refrigerant of a heat pump.

- Pressures and temperatures are absolute. Flows are positive from `A` to `B`.
- The state of a fluid is its pressure and its specific internal energy, because the temperature does not change while a fluid evaporates.
- The energy flow `Phi` is the enthalpy that the fluid carries plus the heat it conducts. It is itself a power, which energy accounts count. `FluidMeter` also accounts for the mass.
- Every network needs something that stores fluid, such as a chamber, a pipe or a reservoir.
- A network contains water unless `utilities.r134a`, or `utilities.properties` with your own tables, is connected to it. Water covers 1 kPa to 20 MPa and up to 3.6 MJ/kg, R134a 10 kPa to 3.6 MPa. Neither reaches the critical point.
- Outside the range the simulation stops and names the part, the value and the limit. Set `range_check` in the parts below `utilities` to be warned instead.
- Around saturation all properties change gradually over `smoothing`, 0.01 % of the energy of evaporation.
- A segment of a pipe that is full of liquid reacts within microseconds. Models with many such segments that boil suddenly or whose flow reverses take many steps.
- Sources leave the enthalpy as it is and do no work, unlike those of the other domains, because a mixture has no single law of compression. `elements.pump` and `elements.compressor` do work. A volume flow is measured where the fluid enters.
- The signal `S` of a controlled reservoir is its temperature, and `SH` its superheat. `sensors.state` shows them as `T` and `SH`. The `S` of `sensors.pressure` is a pressure difference.
- A valve between two places without volume may not find a start if it is nearly closed. A chamber or a pipe on one side of it helps.
- [refrigeration cycle](#a-refrigerator-with-r134a) is a whole system.

## `foundation.two_phase_fluid`

### `two_phase_fluid`

**Two-phase fluid.** A fluid that is liquid, vapour or a mixture of both. Connected ports have one absolute pressure and one specific internal energy, and the mass flows and the energy flows into a junction add up to zero. An energy flow is the enthalpy that the fluid carries plus the heat it conducts; it is itself a power, and pressure times mass flow is not one. The values describe water until something below \`foundation.two\_phase\_fluid.utilities\` in the same network gives others.

The properties are tables over \`log\_p\`, the natural logarithm of the pressure in Pa, and a normalised energy. It is x\_liquid = (u - u\_liquid)/(u\_liquid - u\_min) in the liquid, from -1 to 0, and x\_vapour = 1 + (u - u\_vapour)/(u\_max - u\_vapour) in the vapour, from 1 to 2. The table of \`pv\_vapour\` is the pressure times the specific volume. The volume of the liquid is \`v\_curve\`, that of boiling liquid with the same energy, less \`c\_liquid\` for each pascal above its pressure exp(log\_p\_curve). Mixtures follow from the states of saturation.

| Variable | Kind | Unit |
|---|---|---|
| `p` | potential |  |
| `u` | potential |  |
| `mdot` | flow |  |
| `Phi` | flow |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `smoothing` | `1e-4` |  | Share of vapour over which properties pass smoothly into another phase |
| `properties_range_check` | `1` |  | 1 stops outside the range, 2 warns, 3 does neither |

## `foundation.two_phase_fluid.elements`

### `elements.cap`

**Cap.** Closes a port. Nothing flows through it.

**Assumptions:** tight, and a perfect insulator.

**Equations:** mass flow and energy flow are zero, as at every port without connection. Mass: none passes through it. Energy: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |

Example: [Feed pump](#feed-pump)

### `elements.compressor`

**Compressor.** A reciprocating compressor with valves, which moves vapour from A to B in whichever direction it turns.

**Assumptions:** the valves have no losses and never leak; the clearance expands and the vapour is compressed along p \* v^n = constant with the same n; all losses heat the fluid; the pulses of single strokes are averaged; the compressor stores no fluid, and does not work as an engine if p\_B is below p\_A.

**Equations:** with r = p\_B / p\_A, but not below 1, the volumetric efficiency is eta = 1 - clearance \* (r^(1/n) - 1), but not below 0; mdot = eta \* displacement \* \|w\| / v\_A; the torque is eta \* displacement \* p\_A \* n / (n - 1) \* (r^((n - 1)/n) - 1) / efficiency; the energy flow out of B is that into A plus torque \* w. Mass: passes on all of it. Energy: passes on all of it, and adds the work of the shaft.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |
| `w_slow` | `0.1` | `rad/s` | Speed below which the flow passes smoothly through zero |
| `displacement` | `5e-6` | `m^3/rad` | Volume swept for each radian |
| `clearance` | `0.04` |  | Volume left at the end of a stroke over the swept volume |
| `polytropic_index` | `1.1` |  | Polytropic index n |
| `efficiency` | `0.8` |  | Work of the ideal compression over the work of the shaft |

Example: [Refrigerant compressor](#refrigerant-compressor)

### `elements.condenser`

**Condenser.** A tube with a wall that gives heat to H and condenses the fluid that flows from A to B.

**Assumptions:** those of \`elements.pipe\`; the wall has one temperature and one heat capacity; the heat transfer outside does not depend on the temperature.

**Equations:** those of \`elements.pipe\` and, for the wall, wall\_mass \* wall\_sp\_heat \* rate of T = outside\_conductance \* (T\_H - T) - Q, where Q is the heat into the fluid. The output \`subcooling\` is how much colder the fluid in the last segment is than saturation; it is 0 for a mixture. Mass: stores the fluid in the segments. Energy: stores the energy of the fluid and the heat of the wall.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `H` | node | `foundation.thermal.thermal` |
| `subcooling` | output | `K` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `segments` | `3` |  | Number of segments |
| `length` | `10` | `m` | Length of the tube |
| `diameter` | `8` | `mm` | Inner diameter |
| `roughness` | `1.5e-6` | `m` | Height of the roughness of the wall |
| `added_length` | `0` | `m` | Length of straight tube with the friction of bends |
| `wall_mass` | `1` | `kg` | Mass of the wall and its fins |
| `wall_sp_heat` | `385` | `J/(kg*K)` | Specific heat of the wall |
| `outside_conductance` | `200` | `W/K` | Heat flow from H to the wall for each kelvin |
| `T_wall_start` | `293.15` | `K` | Temperature of the wall at the start |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `start` | `foundation.enum.start_of_fluid.temperature` |  | Which of the next four values holds at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `quality_start` | `0.5` |  | Share of vapour in the mass at the start |
| `superheat_start` | `5` | `K` | Temperature above saturation at the start; liquid if negative |
| `u_start` | `5e5` | `J/kg` | Specific internal energy at the start |

Example: [Cooled condenser](#cooled-condenser)

### `elements.constant_volume_chamber`

**Constant volume chamber.** A rigid vessel with liquid, vapour or both, such as a boiler. Its wall can take up or give off heat.

**Assumptions:** the phases are in equilibrium and evenly mixed, so what leaves has the energy of the whole content; the speed of the fluid is negligible; the heat transfer does not depend on the state.

**Equations:** mass = volume / v(p, u); rate of the mass = mass flow at A; rate of mass \* u = energy flow at A + Q; Q = conductance \* (T\_H - T). Mass: stores volume / v(p, u). Energy: stores mass \* u.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `H` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `start` | `foundation.enum.start_of_fluid.temperature` |  | Which of the next four values holds at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `quality_start` | `0.5` |  | Share of vapour in the mass at the start |
| `superheat_start` | `5` | `K` | Temperature above saturation at the start; liquid if negative |
| `u_start` | `5e5` | `J/kg` | Specific internal energy at the start |
| `volume` | `1e-3` | `m^3` | Volume |
| `conductance` | `1e3` | `W/K` | Heat flow into the fluid for each kelvin |

Example: [Heated vessel](#heated-vessel)

### `elements.controlled_reservoir`

**Controlled reservoir.** A supply whose pressure and temperature, share of vapour, superheat or energy follow signals.

**Assumptions:** the reservoir is so large that flows do not change its state.

**Equations:** p = P; the energy follows from the signal S, X, SH or U, whichever \`given\` selects. Mass: gives and takes any amount. Energy: gives and takes any amount.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `P` | input | `Pa` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `given` | `foundation.enum.start_of_fluid.temperature` |  | Which signal says the energy |

Example: [Controlled supply](#controlled-supply)

### `elements.evaporator`

**Evaporator.** A tube with a wall that takes heat from H and evaporates the fluid that flows from A to B.

**Assumptions:** those of \`elements.pipe\`; the wall has one temperature and one heat capacity; the heat transfer outside does not depend on the temperature.

**Equations:** those of \`elements.pipe\` and, for the wall, wall\_mass \* wall\_sp\_heat \* rate of T = outside\_conductance \* (T\_H - T) - Q, where Q is the heat into the fluid. The output \`superheat\` is how much warmer the fluid in the last segment is than saturation; it is 0 for a mixture. Mass: stores the fluid in the segments. Energy: stores the energy of the fluid and the heat of the wall.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `H` | node | `foundation.thermal.thermal` |
| `superheat` | output | `K` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `segments` | `3` |  | Number of segments |
| `length` | `10` | `m` | Length of the tube |
| `diameter` | `8` | `mm` | Inner diameter |
| `roughness` | `1.5e-6` | `m` | Height of the roughness of the wall |
| `added_length` | `0` | `m` | Length of straight tube with the friction of bends |
| `wall_mass` | `1` | `kg` | Mass of the wall and its fins |
| `wall_sp_heat` | `385` | `J/(kg*K)` | Specific heat of the wall |
| `outside_conductance` | `200` | `W/K` | Heat flow from H to the wall for each kelvin |
| `T_wall_start` | `293.15` | `K` | Temperature of the wall at the start |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `start` | `foundation.enum.start_of_fluid.temperature` |  | Which of the next four values holds at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `quality_start` | `0.5` |  | Share of vapour in the mass at the start |
| `superheat_start` | `5` | `K` | Temperature above saturation at the start; liquid if negative |
| `u_start` | `5e5` | `J/kg` | Specific internal energy at the start |

Example: [Heated evaporator](#heated-evaporator)

### `elements.flow_resistance`

**Flow resistance.** A pressure loss given by one measured point. It grows with the square of the flow, and in proportion to it near zero.

**Assumptions:** the loss does not depend on the density, no heat enters, and the fluid in the element is part of the volumes next to it.

**Equations:** dp = K \* mdot \* sqrt(mdot^2 + (laminar\_fraction \* mdot\_nominal)^2), with K such that delta\_p\_nominal belongs to mdot\_nominal; the energy flow is the mass flow times the enthalpy upstream, and diffusion near zero flow. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |
| `mdot_nominal` | `1e-2` | `kg/s` | Mass flow of the known point |
| `delta_p_nominal` | `1e4` | `Pa` | Pressure loss of the known point |
| `laminar_fraction` | `0.01` |  | Share of mdot\_nominal below which the loss is linear |

Example: [Controlled sources](#controlled-sources)

### `elements.local_restriction`

**Local restriction.** An orifice or nozzle, such as a fixed expansion device. Liquid that loses enough pressure in it leaves as a mixture.

**Assumptions:** the density upstream holds for the whole restriction, and the flow never chokes, so flows with much evaporation inside are too large; pressure behind the narrowest place is not recovered; no heat enters.

**Equations:** mdot = Cd \* area \* sqrt(2 \* dp / (v \* (1 - (area / port\_area)^2))) with the specific volume v upstream, and in proportion to dp below dp\_laminar; the energy flow is the mass flow times the enthalpy upstream. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `dp_laminar` | `100` | `Pa` | Pressure difference below which the flow is proportional to it |
| `area` | `1e-6` | `m^2` | Area of the narrowest place |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `clogged` | | | Dirt narrows the opening |
| `clogged.share` | `0.2` |  | Area that is left, as a share |

Example: [Absolute pressure](#absolute-pressure)

### `elements.pipe`

**Pipe.** A pipe with a chosen number of segments, in which the fluid can evaporate or condense. More segments follow the state along the pipe better.

**Assumptions:** each segment has one state, its phases are in equilibrium and move together; the wall is rigid and has one temperature; the inertia, the height and the speed of the fluid have no effect on the pressure.

**Equations:** rate of volume / v(p, u) = sum of the mass flows; rate of mass \* u = sum of the energy flows + Q; half of the friction acts on each side of a segment, dp = f \* L \* v \* mdot \* \|mdot\| / (4 \* diameter \* area^2), with the friction factor f of Churchill and the viscosity of McAdams; Q = coefficient \* wall area \* (T\_H - T) with the coefficient of Gnielinski for one phase and of Cavallini and Zecchin for a mixture. Mass: stores the volume / v(p, u) of each segment. Energy: stores mass \* u of each segment.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `H` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `segments` | `1` |  | Number of segments |
| `length` | `5` | `m` | Length of the pipe |
| `diameter` | `10` | `mm` | Inner diameter |
| `roughness` | `15e-6` | `m` | Height of the roughness of the wall |
| `added_length` | `0` | `m` | Length of straight pipe with the friction of bends and fittings |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `start` | `foundation.enum.start_of_fluid.temperature` |  | Which of the next four values holds at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `quality_start` | `0.5` |  | Share of vapour in the mass at the start |
| `superheat_start` | `5` | `K` | Temperature above saturation at the start; liquid if negative |
| `u_start` | `5e5` | `J/kg` | Specific internal energy at the start |

Example: [Steam pipe](#steam-pipe)

### `elements.pump`

**Pump.** A machine such as a gear pump that moves the same volume with each turn, forwards or backwards. A flow that is driven through it turns the shaft.

**Assumptions:** the pump does not leak, has no friction and stores no fluid; the density does not change inside, so it is meant for liquid.

**Equations:** mdot = displacement \* w / v with the specific volume v on the side that the fluid comes from; torque = displacement \* (p\_B - p\_A); the energy flow out of B is that into A plus torque \* w. Mass: passes on all of it. Energy: passes on all of it, and adds the work of the shaft.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |
| `w_slow` | `0.1` | `rad/s` | Speed below which the flow passes smoothly through zero |
| `displacement` | `1e-6` | `m^3/rad` | Volume moved for each radian |

Example: [Feed pump](#feed-pump)

### `elements.reference`

**Absolute zero of pressure.** Gives sensors a port at 0 Pa, so that they show absolute pressures.

**Assumptions:** none.

**Equations:** p = 0 and u = 0. Mass: takes whatever arrives. Connect it to sensors, not to vessels or pipes. Energy: takes whatever arrives.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |

Example: [Absolute pressure](#absolute-pressure)

### `elements.reservoir`

**Reservoir.** A supply so large that its state does not change, whatever flows.

**Assumptions:** the state is constant.

**Equations:** p = p0; the energy follows from the temperature, the share of vapour, the superheat or the energy itself. Mass: gives and takes any amount. Energy: gives and takes any amount.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `p0` | `101325` | `Pa` | Pressure |
| `given` | `foundation.enum.start_of_fluid.temperature` |  | Which of the next four values holds |
| `T0` | `293.15` | `K` | Temperature |
| `quality0` | `0.5` |  | Share of vapour in the mass |
| `superheat0` | `5` | `K` | Temperature above saturation; liquid if negative |
| `u0` | `5e5` | `J/kg` | Specific internal energy |

Example: [Absolute pressure](#absolute-pressure)

### `elements.rotational_mechanical_converter`

**Rotational mechanical converter.** A chamber whose fluid turns a shaft with a vane or gear, and is moved by it. A pressure above that of the environment pushes R in positive direction.

**Assumptions:** the fluid has one state and its phases are in equilibrium; the vane does not leak and has no friction; the heat transfer does not depend on the state.

**Equations:** volume = dead\_volume + displacement \* angle; t = -(p - p\_environment) \* displacement; rate of the mass = mass flow at A; rate of mass \* u = energy flow at A + Q - p \* rate of the volume; Q = conductance \* (T\_H - T). Mass: stores volume / v(p, u). Energy: stores mass \* u, and p\_environment \* volume in the environment.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `H` | node | `foundation.thermal.thermal` |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `start` | `foundation.enum.start_of_fluid.temperature` |  | Which of the next four values holds at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `quality_start` | `0.5` |  | Share of vapour in the mass at the start |
| `superheat_start` | `5` | `K` | Temperature above saturation at the start; liquid if negative |
| `u_start` | `5e5` | `J/kg` | Specific internal energy at the start |
| `displacement` | `1e-5` | `m^3/rad` | Volume swept for each radian |
| `dead_volume` | `1e-4` | `m^3` | Volume at angle = 0 |
| `p_environment` | `101325` | `Pa` | Pressure of the environment on the other side |
| `conductance` | `1` | `W/K` | Heat flow into the fluid for each kelvin |

Example: [Condensation at constant pressure](#condensation-at-constant-pressure)

### `elements.thermostatic_expansion_valve`

**Thermostatic expansion valve.** Throttles the liquid of a refrigeration circuit from A to B so far that the vapour behind the evaporator, at S, has a chosen superheat. More superheat opens it.

**Assumptions:** those of \`elements.local\_restriction\`; the bulb takes no heat and lags behind the fluid at S with one time constant; the area grows in proportion to the superheat.

**Equations:** bulb\_time \* rate of T\_bulb = T\_S - T\_bulb; superheat = T\_bulb - T\_sat(p\_S); the area rises from area\_min at static\_superheat to area\_max at static\_superheat + opening\_superheat; the flow is that of \`elements.local\_restriction\`. Mass: passes on all of it from A to B, and takes none at S. Energy: passes on all of it from A to B, and takes none at S.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `S` | node | `foundation.two_phase_fluid.two_phase_fluid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `dp_laminar` | `100` | `Pa` | Pressure difference below which the flow is proportional to it |
| `area_min` | `1e-9` | `m^2` | Area of the closed valve, which is its leakage |
| `area_max` | `2e-6` | `m^2` | Area of the open valve |
| `static_superheat` | `3` | `K` | Superheat at which the valve starts to open |
| `opening_superheat` | `6` | `K` | Further superheat until it is open |
| `bulb_time` | `5` | `s` | Time constant of the bulb |

Example: [Superheat control](#superheat-control)

### `elements.translational_mechanical_converter`

**Translational mechanical converter.** A chamber whose fluid moves a piston, and is moved by it. A pressure above that of the environment pushes R in positive direction.

**Assumptions:** the fluid has one state and its phases are in equilibrium; the piston does not leak and has no friction; the heat transfer does not depend on the state.

**Equations:** volume = dead\_volume + area \* x; f = -(p - p\_environment) \* area; rate of the mass = mass flow at A; rate of mass \* u = energy flow at A + Q - p \* rate of the volume; Q = conductance \* (T\_H - T). Mass: stores volume / v(p, u). Energy: stores mass \* u, and p\_environment \* volume in the environment.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `H` | node | `foundation.thermal.thermal` |
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `start` | `foundation.enum.start_of_fluid.temperature` |  | Which of the next four values holds at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |
| `quality_start` | `0.5` |  | Share of vapour in the mass at the start |
| `superheat_start` | `5` | `K` | Temperature above saturation at the start; liquid if negative |
| `u_start` | `5e5` | `J/kg` | Specific internal energy at the start |
| `area` | `1e-3` | `m^2` | Area of the piston |
| `dead_volume` | `1e-4` | `m^3` | Volume at x = 0 |
| `p_environment` | `101325` | `Pa` | Pressure of the environment on the other side |
| `conductance` | `1` | `W/K` | Heat flow into the fluid for each kelvin |

Example: [Boiling at constant pressure](#boiling-at-constant-pressure)

### `elements.variable_local_restriction`

**Variable local restriction.** A valve whose area follows a signal, such as an electronic expansion valve.

**Assumptions:** those of \`elements.local\_restriction\`; outside its limits the signal has no effect.

**Equations:** those of \`elements.local\_restriction\`, with the area S between area\_min and area\_max. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `S` | input | `m^2` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `dp_laminar` | `100` | `Pa` | Pressure difference below which the flow is proportional to it |
| `area_min` | `1e-10` | `m^2` | Area if the valve is closed, which is its leakage |
| `area_max` | `1e-5` | `m^2` | Area if the valve is open |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `stuck` | | | The valve does not move any more |
| `leaking` | | | Dirt or wear leaves a gap, also if the valve is closed |
| `leaking.gap` | `1e-7` | `m^2` | Area of the gap |

Example: [Controlled supply](#controlled-supply)

## `foundation.two_phase_fluid.sensors`

### `sensors.flow`

**Flow sensor.** Shows the flows from A to B.

**Assumptions:** the sensor stores no fluid and has no pressure loss, and A and B are one point of the network.

**Equations:** p\_A = p\_B; u\_A = u\_B; M = mass flow; V = M \* v, the volume flow; E = energy flow, which is the enthalpy that the fluid carries and the heat that it conducts. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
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

Example: [Controlled sources](#controlled-sources)

### `sensors.pressure`

**Pressure sensor.** Shows how much higher the pressure of A is than that of B. With B at \`elements.reference\`, or from \`sensors.state\`, it is the absolute pressure of A.

**Assumptions:** the sensor takes no fluid.

**Equations:** S = p\_A - p\_B. Mass: exchanges none. Energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `S` | output | `Pa` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `Pa` | Added to it |

Example: [Absolute pressure](#absolute-pressure)

### `sensors.state`

**State sensor.** Shows the state of the fluid at a point.

**Assumptions:** the sensor takes no fluid and no heat.

**Equations:** P = p; T = T(p, u); X = (u - u\_liquid)/(u\_vapour - u\_liquid), from 0 to 1; SH = T - T\_sat(p), which is negative in the liquid; U = u. Mass: exchanges none. Energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `P` | output | `Pa` |
| `T` | output | `K` |
| `X` | output |  |
| `SH` | output | `K` |
| `U` | output | `J/kg` |

Example: [Heated vessel](#heated-vessel)

## `foundation.two_phase_fluid.sources`

### `sources.constant_mass_flow`

**Constant mass flow source.** Moves a fixed mass flow from A to B against any pressure.

**Assumptions:** the source leaves the enthalpy of the fluid as it is, so it adds no work; use \`elements.pump\` or \`elements.compressor\` where the work counts.

**Equations:** mdot = mdot0; the energy flow is the mass flow times the enthalpy upstream, and diffusion near zero flow. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |
| `mdot0` | `1e-2` | `kg/s` | Mass flow |

Example: [Flashing liquid](#flashing-liquid)

### `sources.constant_pressure`

**Constant pressure source.** Holds the pressure of B above that of A by a fixed amount at any flow.

**Assumptions:** the source leaves the enthalpy of the fluid as it is, so it adds no work; use \`elements.pump\` or \`elements.compressor\` where the work counts.

**Equations:** p\_B - p\_A = p0; the energy flow is the mass flow times the enthalpy upstream, and diffusion near zero flow. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |
| `p0` | `1e5` | `Pa` | Pressure of B above A |

Example: [Flashing liquid](#flashing-liquid)

### `sources.constant_volume_flow`

**Constant volume flow source.** Moves a fixed volume flow from A to B, measured where the fluid enters.

**Assumptions:** the source leaves the enthalpy of the fluid as it is, so it adds no work; use \`elements.pump\` or \`elements.compressor\` where the work counts.

**Equations:** mdot = q0 / v with the specific volume v at the inlet; the energy flow is the mass flow times the enthalpy upstream, and diffusion near zero flow. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |
| `q0` | `1e-5` | `m^3/s` | Volume flow from A to B |

Example: [Feed pump](#feed-pump)

### `sources.mass_flow`

**Mass flow source.** Moves a mass flow given by a signal from A to B against any pressure.

**Assumptions:** the source leaves the enthalpy of the fluid as it is, so it adds no work; use \`elements.pump\` or \`elements.compressor\` where the work counts.

**Equations:** mdot = S; the energy flow is the mass flow times the enthalpy upstream, and diffusion near zero flow. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `S` | input | `kg/s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |

Example: [Controlled sources](#controlled-sources)

### `sources.pressure`

**Pressure source.** Holds the pressure of B above that of A by a signal at any flow.

**Assumptions:** the source leaves the enthalpy of the fluid as it is, so it adds no work; use \`elements.pump\` or \`elements.compressor\` where the work counts.

**Equations:** p\_B - p\_A = S; the energy flow is the mass flow times the enthalpy upstream, and diffusion near zero flow. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `S` | input | `Pa` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |

Example: [Controlled sources](#controlled-sources)

### `sources.volume_flow`

**Volume flow source.** Moves a volume flow that follows a signal from A to B, measured where the fluid enters.

**Assumptions:** the source leaves the enthalpy of the fluid as it is, so it adds no work; use \`elements.pump\` or \`elements.compressor\` where the work counts.

**Equations:** mdot = S / v with the specific volume v at the inlet; the energy flow is the mass flow times the enthalpy upstream, and diffusion near zero flow. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `B` | node | `foundation.two_phase_fluid.two_phase_fluid` |
| `S` | input | `m^3/s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which energy diffuses between the ports |

Example: [Feed pump](#feed-pump)

## `foundation.two_phase_fluid.utilities`

### `utilities.properties`

**Two-phase fluid properties.** Makes a fluid with your own tables the fluid of the network that it is connected to. Other networks keep theirs. Every table that you do not give is that of water, so give all of them.

**Assumptions:** the tables are over \`log\_p\`, the natural logarithm of the pressure in Pa, and over \`x\_liquid\` from -1 at u\_min to 0 at saturation or \`x\_vapour\` from 1 at saturation to 2 at u\_max. Each row belongs to one pressure. \`v\_curve\` and \`log\_p\_curve\` are the specific volume and the logarithm of the pressure of the liquid that boils with the energies \`u\_curve\`, and \`c\_liquid\` says by how much less volume the liquid has for each pascal above that pressure. The tables have to be consistent: the slopes of the saturation energies must match the volumes, or evaporation takes up another heat than the enthalpies say. Boiling liquid counts as holding 3/32 \* smoothing of vapour, and dry vapour just as much liquid. At low pressures a little vapour takes much room: with the default, water boiling at 1 bar has 1.5 % more volume than its liquid, and 14 % more at 0.1 bar.

**Equations:** none; see \`foundation.two\_phase\_fluid.state\`. Mass: none passes through it. Energy: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `smoothing` | `1e-4` |  | Share of vapour over which properties pass smoothly into another phase |
| `range_check` | `foundation.enum.range_check.error` |  | What happens outside the range |

Example: [Fluid with your own tables](#fluid-with-your-own-tables)

### `utilities.r134a`

**R134a properties.** Makes the refrigerant R134a the fluid of the network that it is connected to. Other networks keep theirs.

**Assumptions:** the ranges and sources are those of the tables, \`foundation.two\_phase\_fluid.media.r134a\`; outside them the tables go on in a straight line, but the energies of saturation stay as they are at the last pressure. Boiling liquid counts as holding 3/32 \* smoothing of vapour, and dry vapour just as much liquid. At low pressures a little vapour takes much room: with the default, water boiling at 1 bar has 1.5 % more volume than its liquid, and 14 % more at 0.1 bar.

**Equations:** none; see \`foundation.two\_phase\_fluid.state\`. Mass: none passes through it. Energy: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `smoothing` | `1e-4` |  | Share of vapour over which properties pass smoothly into another phase |
| `range_check` | `foundation.enum.range_check.error` |  | What happens outside the range |

Example: [Superheat control](#superheat-control)

### `utilities.water`

**Water properties.** Makes water the fluid of the network that it is connected to. Other networks keep theirs.

**Assumptions:** the ranges and sources are those of the tables, \`foundation.two\_phase\_fluid.media.water\`; outside them the tables go on in a straight line, but the energies of saturation stay as they are at the last pressure. Boiling liquid counts as holding 3/32 \* smoothing of vapour, and dry vapour just as much liquid. At low pressures a little vapour takes much room: with the default, water boiling at 1 bar has 1.5 % more volume than its liquid, and 14 % more at 0.1 bar.

**Equations:** none; see \`foundation.two\_phase\_fluid.state\`. Mass: none passes through it. Energy: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.two_phase_fluid.two_phase_fluid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `smoothing` | `1e-4` |  | Share of vapour over which properties pass smoothly into another phase |
| `range_check` | `foundation.enum.range_check.error` |  | What happens outside the range |

Example: [Boiling at constant pressure](#boiling-at-constant-pressure)

## Examples

### Absolute pressure

```scape
import foundation.two_phase_fluid.*;

component absolute_pressure
% Absolute pressure
% The pressure of a reservoir above that of another one, and above zero.
  components
    high = elements.reservoir(p0 = {3, 'bar'});
    low = elements.reservoir(p0 = {1, 'bar'});
    orifice = elements.local_restriction;
    difference = sensors.pressure;
    absolute = sensors.pressure;
    zero = elements.reference;
  end
  connections
    connect(high.A, orifice.A, difference.A, absolute.A);
    connect(low.A, orifice.B, difference.B);
    connect(absolute.B, zero.A);
  end
end
```

After 1 s, `difference.S` is 2 bar and `absolute.S` is 3 bar.

### Boiling at constant pressure

```scape
import foundation.two_phase_fluid.*;

component boiling_water
% Boiling at constant pressure
% Water in a cylinder with a free piston takes up 500 J at the pressure of the air. The
% share of vapour rises by the heat over the mass and the 2256.5 kJ/kg of evaporation that
% IAPWS R6-95 gives, from 0.1 to 0.4728, and the piston moves by 0.3705 m.
  components
    cylinder = elements.translational_mechanical_converter(start = foundation.enum.start_of_fluid.quality, ...
        quality_start = 0.1);
    water = utilities.water;
    rod = foundation.mechanical.translational.free_end;
    wall = foundation.mechanical.translational.reference;
    heater = foundation.thermal.sources.constant_heat_flow(Q0 = {5, 'W'});
    cold = foundation.thermal.elements.reference;
  end
  connections
    connect(cylinder.A, water.A);
    connect(cylinder.R, rod.V);
    connect(cylinder.C, wall.V);
    connect(cold.H, heater.A);
    connect(heater.B, cylinder.H);
  end
end
```

After 100 s, `cylinder.quality` is 0.4728 1 and `cylinder.x` is 0.3705 m and `cylinder.T` is 373.12 K.

### Condensation at constant pressure

```scape
import foundation.two_phase_fluid.*;

component condensing_refrigerant
% Condensation at constant pressure
% R134a behind a vane that turns freely against 5 bar loses 2000 J. The share of vapour
% falls by the heat over the mass and the enthalpy of evaporation, from 0.9 to 0.5011, and
% the vane turns back by 43.36 rad.
  components
    housing = elements.rotational_mechanical_converter(displacement = {1e-5, 'm^3/rad'}, ...
        dead_volume = {1e-3, 'm^3'}, p_environment = {5, 'bar'}, p.value = {5, 'bar'}, ...
        start = foundation.enum.start_of_fluid.quality, quality_start = 0.9);
    refrigerant = utilities.r134a;
    shaft = foundation.mechanical.rotational.free_end;
    frame = foundation.mechanical.rotational.reference;
    heater = foundation.thermal.sources.constant_heat_flow(Q0 = {-20, 'W'});
    cold = foundation.thermal.elements.reference;
  end
  connections
    connect(housing.A, refrigerant.A);
    connect(housing.R, shaft.W);
    connect(housing.C, frame.W);
    connect(cold.H, heater.A);
    connect(heater.B, housing.H);
  end
end
```

After 100 s, `housing.quality` is 0.5011 1 and `housing.angle` is -43.36 rad.

### Controlled sources

```scape
import foundation.two_phase_fluid.*;

component controlled_loop
% Controlled sources
% A signal lifts the pressure by 10 kPa. The resistance behind loses that at 10 g/s,
% of which another source takes 4 g/s, so 6 g/s are left.
  components
    tank = elements.reservoir;
    lift = sources.pressure;
    resistance = elements.flow_resistance;
    left = sensors.flow;
    branch = sources.mass_flow;
    drain = elements.reservoir;
    pressure = foundation.signal.sources.constant(c = {10, 'kPa'});
    flow = foundation.signal.sources.constant(c = {4, 'g/s'});
  end
  connections
    connect(pressure.y, lift.S);
    connect(flow.y, branch.S);
    connect(tank.A, lift.A);
    connect(lift.B, resistance.A);
    connect(resistance.B, left.A, branch.A);
    connect(left.B, branch.B, drain.A);
  end
end
```

After 1 s, `resistance.mdot` is 0.01 kg/s and `left.M` is 0.006 kg/s.

### Controlled supply

```scape
import foundation.two_phase_fluid.*;

component controlled_supply
% Controlled supply
% Signals set a supply to 5 bar and 300 K and a valve to 2 mm^2. Water of 996.74 kg/m^3
% leaves through the valve and through a fixed orifice of the same size, 0.03131 kg/s in
% each.
  components
    supply = elements.controlled_reservoir;
    valve = elements.variable_local_restriction;
    orifice = elements.local_restriction(area = {2, 'mm^2'});
    drain = elements.reservoir(p0 = {2, 'bar'});
    pressure = foundation.signal.sources.constant(c = {5, 'bar'});
    temperature = foundation.signal.sources.constant(c = {300, 'K'});
    opening = foundation.signal.sources.constant(c = {2, 'mm^2'});
  end
  connections
    connect(pressure.y, supply.P);
    connect(temperature.y, supply.S);
    connect(opening.y, valve.S);
    connect(supply.A, valve.A, orifice.A);
    connect(valve.B, orifice.B, drain.A);
  end
end
```

After 1 s, `valve.mdot` is 0.03131 kg/s and `orifice.mdot` is 0.03131 kg/s.

### Cooled condenser

```scape
import foundation.two_phase_fluid.*;

component cooled_condenser
% Cooled condenser
% 5 g/s of R134a enter at 10 bar with 20 K of superheat. They condense at 312.5 K and leave
% after 20 m almost as cold as the outside with 300 K, so with a subcooling of 12 K. Down to
% 300 K they would give off 1.019 kW.
  components
    supply = elements.reservoir(p0 = {10, 'bar'}, ...
        given = foundation.enum.start_of_fluid.superheat, superheat0 = {20, 'K'});
    refrigerant = utilities.r134a;
    flow = sources.constant_mass_flow(mdot0 = {5, 'g/s'});
    condenser = elements.condenser(segments = 3, length = {20, 'm'}, p_start = {10, 'bar'}, ...
        T_start = {300, 'K'}, T_wall_start = {300, 'K'}, outside_conductance = {1e4, 'W/K'});
    drain = elements.reservoir(p0 = {10, 'bar'}, T0 = {300, 'K'});
    outside = foundation.thermal.sources.constant_temperature(T0 = {300, 'K'});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(supply.A, refrigerant.A, flow.A);
    connect(flow.B, condenser.A);
    connect(condenser.B, drain.A);
    connect(zero.H, outside.A);
    connect(outside.B, condenser.H);
  end
end
```

After 150 s, `condenser.subcooling` is 12 K and `condenser.tube.Q` is -1.02 kW.

### Feed pump

```scape
import foundation.two_phase_fluid.*;

component feed_pump
% Feed pump
% A pump that moves 2 ml per radian turns with 100 rad/s and lifts water of 300 K and
% 996.56 kg/m^3 from 1 to 10 bar. It moves 0.1993 kg/s and takes 180 W. A dosing
% source moves a volume of 0.2 l/s, which is as much, and another one 50 ml/s.
  components
    supply = elements.reservoir(p0 = {1, 'bar'}, T0 = {300, 'K'});
    pump = elements.pump(displacement = {2e-6, 'm^3/rad'});
    boiler = elements.reservoir(p0 = {10, 'bar'}, T0 = {300, 'K'});
    motor = foundation.mechanical.sources.constant_angular_velocity(w0 = {100, 'rad/s'});
    dosing = sources.constant_volume_flow(q0 = {0.2, 'l/s'});
    command = foundation.signal.sources.constant(c = {50, 'ml/s'});
    follower = sources.volume_flow;
    plug = elements.cap;
    frame = foundation.mechanical.rotational.reference;
  end
  connections
    connect(supply.A, pump.A, dosing.A, follower.A, plug.A);
    connect(command.y, follower.S);
    connect(pump.B, boiler.A, dosing.B, follower.B);
    connect(motor.R, pump.R);
    connect(motor.C, pump.C, frame.W);
  end
end
```

After 1 s, `pump.mdot` is 0.1993 kg/s and `pump.work` is 180 W and `dosing.mdot` is 0.1993 kg/s and `follower.mdot` is 0.04983 kg/s.

### Flashing liquid

```scape
import foundation.two_phase_fluid.*;

component flashing_liquid
% Flashing liquid
% Liquid R134a, 5 K below saturation at 10 bar, drops to 3 bar without heat or work. It keeps
% its enthalpy, so a share of 0.2382 evaporates and the rest cools down to 273.82 K.
  components
    supply = elements.reservoir(p0 = {10, 'bar'}, ...
        given = foundation.enum.start_of_fluid.superheat, superheat0 = {-5, 'K'});
    refrigerant = utilities.r134a;
    drop = sources.constant_pressure(p0 = {-7, 'bar'});
    state = sensors.state;
    difference = sensors.pressure;
    flow = sources.constant_mass_flow(mdot0 = {10, 'g/s'});
    drain = elements.reservoir(p0 = {3, 'bar'}, ...
        given = foundation.enum.start_of_fluid.quality);
  end
  connections
    connect(supply.A, refrigerant.A, drop.A, difference.A);
    connect(drop.B, state.A, difference.B, flow.A);
    connect(flow.B, drain.A);
  end
end
```

After 1 s, `state.X` is 0.2382 1 and `state.T` is 273.82 K and `difference.S` is 700000 Pa.

### Heated evaporator

```scape
import foundation.two_phase_fluid.*;

component heated_evaporator
% Heated evaporator
% 5 g/s of R134a enter at 3.5 bar with a quality of 0.2. Evaporating the rest and heating
% the vapour by 10 K takes 824.5 W.
  components
    supply = elements.reservoir(p0 = {3.5, 'bar'}, ...
        given = foundation.enum.start_of_fluid.quality, quality0 = 0.2);
    refrigerant = utilities.r134a;
    flow = sources.constant_mass_flow(mdot0 = {5, 'g/s'});
    evaporator = elements.evaporator(segments = 2, length = {1.5, 'm'}, diameter = {12, 'mm'}, ...
        p_start = {3.5, 'bar'}, start = foundation.enum.start_of_fluid.quality, quality_start = 0.8, ...
        wall_mass = {0.1, 'kg'});
    drain = elements.reservoir(p0 = {3.5, 'bar'}, ...
        given = foundation.enum.start_of_fluid.quality);
    heater = foundation.thermal.sources.constant_heat_flow(Q0 = {824.5, 'W'});
    cold = foundation.thermal.elements.reference;
  end
  connections
    connect(supply.A, refrigerant.A, flow.A);
    connect(flow.B, evaporator.A);
    connect(evaporator.B, drain.A);
    connect(cold.H, heater.A);
    connect(heater.B, evaporator.H);
  end
end
```

After 100 s, `evaporator.superheat` is 10.0 K.

### Heated vessel

```scape
import foundation.two_phase_fluid.*;

component heated_vessel
% Heated vessel
% A closed vessel of 1 litre holds 5.871 g of water at 1 bar, a tenth of it vapour. With
% 3 kJ more, energy and density belong to 3.101 bar, 407.8 K and a quality of 0.2888.
  components
    vessel = elements.constant_volume_chamber(p.value = {1, 'bar'}, ...
        start = foundation.enum.start_of_fluid.quality, quality_start = 0.1);
    state = sensors.state;
    heater = foundation.thermal.sources.constant_heat_flow(Q0 = {100, 'W'});
    cold = foundation.thermal.elements.reference;
  end
  connections
    connect(vessel.A, state.A);
    connect(cold.H, heater.A);
    connect(heater.B, vessel.H);
  end
end
```

After 30 s, `vessel.p` is 3.101 bar and `vessel.T` is 407.8 K and `state.X` is 0.2888 1.

### Fluid with your own tables

```scape
import foundation.two_phase_fluid.*;

component own_fluid
% Fluid with your own tables
% A fluid whose liquid has 800 kg/m^3 and whose vapour has p * v = 50 kJ/kg everywhere. At
% 2 bar a mixture with half vapour has 0.125625 m^3/kg, so 1 litre holds 7.9602 g.
  components
    vessel = elements.constant_volume_chamber(p.value = {2, 'bar'}, ...
        start = foundation.enum.start_of_fluid.quality, quality_start = 0.5);
    fluid = utilities.properties(p_min = {1, 'bar'}, p_max = {4, 'bar'}, ...
        u_min = {1e5, 'J/kg'}, u_max = {6e5, 'J/kg'}, p_critical = {40, 'bar'}, ...
        log_p = log([1e5, 2e5, 4e5]), x_liquid = [-1, -0.5, 0], x_vapour = [1, 1.5, 2], ...
        u_liquid = {[1.8e5, 2e5, 2.2e5], 'J/kg'}, u_vapour = {[3.9e5, 4e5, 4.1e5], 'J/kg'}, ...
        u_curve = {[1e5, 1.8e5, 2e5, 2.2e5], 'J/kg'}, v_curve = {ones(1, 4)/800, 'm^3/kg'}, ...
        log_p_curve = log([1e4, 1e5, 2e5, 4e5]), c_liquid = {ones(3, 3)*1e-12, 'm^3/(kg*Pa)'}, ...
        pv_vapour = {ones(3, 3)*5e4, 'J/kg'}, ...
        T_liquid = {[290, 310, 330; 290, 320, 350; 290, 330, 370], 'K'}, ...
        T_vapour = {[330, 380, 430; 350, 400, 450; 370, 420, 470], 'K'}, ...
        mu_liquid = {ones(3, 3)*1e-3, 'Pa*s'}, mu_vapour = {ones(3, 3)*1e-5, 'Pa*s'}, ...
        k_liquid = {ones(3, 3)*0.1, 'W/(m*K)'}, k_vapour = {ones(3, 3)*0.01, 'W/(m*K)'}, ...
        Pr_liquid = ones(3, 3)*5, Pr_vapour = ones(3, 3));
  end
  connections
    connect(vessel.A, fluid.A);
  end
end
```

After 1 s, `vessel.mass` is 0.0079602 kg and `vessel.T` is 350 K.

### Refrigerant compressor

```scape
import foundation.two_phase_fluid.*;

component refrigerant_compressor
% Refrigerant compressor
% Vapour of R134a is compressed from 3 to 8 bar. The specific volume of 0.071165 m^3/kg at
% 10 K of superheat, a volumetric efficiency of 0.94243 and the work of a polytropic
% compression give 9.933 g/s and 271.92 W.
  components
    suction = elements.reservoir(p0 = {3, 'bar'}, ...
        given = foundation.enum.start_of_fluid.superheat, superheat0 = {10, 'K'});
    refrigerant = utilities.r134a;
    compressor = elements.compressor;
    discharge = elements.reservoir(p0 = {8, 'bar'}, ...
        given = foundation.enum.start_of_fluid.superheat, superheat0 = {30, 'K'});
    motor = foundation.mechanical.sources.constant_angular_velocity(w0 = {150, 'rad/s'});
    frame = foundation.mechanical.rotational.reference;
  end
  connections
    connect(suction.A, refrigerant.A, compressor.A);
    connect(compressor.B, discharge.A);
    connect(motor.R, compressor.R);
    connect(motor.C, compressor.C, frame.W);
  end
end
```

After 1 s, `compressor.volumetric_efficiency` is 0.94243 1 and `compressor.mdot` is 0.009933 kg/s and `compressor.work` is 271.9 W.

### A refrigerator with R134a

```scape
import foundation.two_phase_fluid.*;

component refrigeration_cycle
% A refrigerator with R134a
% A compressor, a condenser, an expansion valve and an evaporator in a closed circuit. It
% takes heat from a room at 20 degC and gives it to the outside at 30 degC. The valve keeps
% the vapour behind the evaporator superheated. What the condenser gives off is the heat from
% the room and the work of the compressor. The results are the steady state that another
% program finds with the state of R134a of CoolProp and the same mass in the circuit.
  components
    compressor = elements.compressor(displacement = {3, 'cm^3/rad'});
    condenser = elements.condenser(segments = 2, outside_conductance = {150, 'W/K'}, ...
        T_wall_start = {32, 'degC'}, p_start = {8, 'bar'}, ...
        start = foundation.enum.start_of_fluid.quality, quality_start = 0.12);
    valve = elements.thermostatic_expansion_valve;
    evaporator = elements.evaporator(segments = 2, outside_conductance = {150, 'W/K'}, ...
        T_wall_start = {12, 'degC'}, p_start = {3.5, 'bar'}, ...
        start = foundation.enum.start_of_fluid.quality, quality_start = 0.5);
    refrigerant = utilities.r134a;
    motor = foundation.mechanical.sources.constant_angular_velocity(w0 = {150, 'rad/s'});
    frame = foundation.mechanical.rotational.reference;
    room = foundation.thermal.sources.constant_temperature(T0 = {20, 'degC'});
    outside = foundation.thermal.sources.constant_temperature(T0 = {30, 'degC'});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(compressor.B, condenser.A, refrigerant.A);
    connect(condenser.B, valve.A);
    connect(valve.B, evaporator.A);
    connect(evaporator.B, compressor.A, valve.S);
    connect(motor.R, compressor.R);
    connect(motor.C, compressor.C, frame.W);
    connect(zero.H, room.A, outside.A);
    connect(room.B, evaporator.H);
    connect(outside.B, condenser.H);
  end
end
```

After 600 s, `evaporator.tube.Q` is 1.02 kW and `compressor.work` is 216 W and `condenser.tube.Q` is -1.234 kW and `valve.superheat` is 4.44 K.

### Steam pipe

```scape
import foundation.two_phase_fluid.*;

component steam_pipe
% Steam pipe
% 10 g/s of water at 4 bar and 400 K take up 15 kW in a pipe with 2 segments. The energy
% flow at the outlet is that at the inlet, 5330.6 W, plus the heat.
  components
    supply = elements.reservoir(p0 = {4, 'bar'}, T0 = {400, 'K'});
    pump = sources.constant_mass_flow(mdot0 = {10, 'g/s'});
    pipe = elements.pipe(segments = 2, p_start = {4, 'bar'}, ...
        start = foundation.enum.start_of_fluid.quality, quality_start = 0.3);
    flow = sensors.flow;
    drain = elements.reservoir(p0 = {4, 'bar'}, ...
        given = foundation.enum.start_of_fluid.quality);
    heater = foundation.thermal.sources.constant_heat_flow(Q0 = {15000, 'W'});
    cold = foundation.thermal.elements.reference;
  end
  connections
    connect(supply.A, pump.A);
    connect(pump.B, pipe.A);
    connect(pipe.B, flow.A);
    connect(flow.B, drain.A);
    connect(cold.H, heater.A);
    connect(heater.B, pipe.H);
  end
end
```

After 60 s, `flow.M` is 0.01 kg/s and `flow.E` is 20330.6 W.

### Superheat control

```scape
import foundation.two_phase_fluid.*;

component superheat_control
% Superheat control
% A valve feels a superheat of 6 K, which is half of its range from 3 to 9 K, and opens to
% half of its area. Liquid of 1170.9 kg/m^3 flows through it with 25.93 g/s.
  components
    condenser = elements.reservoir(p0 = {10, 'bar'}, ...
        given = foundation.enum.start_of_fluid.superheat, superheat0 = {-5, 'K'});
    refrigerant = utilities.r134a;
    valve = elements.thermostatic_expansion_valve;
    evaporator = elements.reservoir(p0 = {3, 'bar'}, ...
        given = foundation.enum.start_of_fluid.quality);
    suction = elements.reservoir(p0 = {3, 'bar'}, ...
        given = foundation.enum.start_of_fluid.superheat, superheat0 = {6, 'K'});
  end
  connections
    connect(condenser.A, refrigerant.A, valve.A);
    connect(valve.B, evaporator.A);
    connect(suction.A, valve.S);
  end
end
```

After 20 s, `valve.superheat` is 6 K and `valve.mdot` is 0.02593 kg/s.
