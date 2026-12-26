<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Thermal liquid parts

Liquids that carry heat, as in cooling and heating circuits.

- Pressures and temperatures are absolute. Flows are positive from `A` to `B`.
- The energy flow `Phi` is the enthalpy that the liquid carries plus the heat it conducts. It is itself a power, which energy accounts count. `FluidMeter` also accounts for the mass.
- Every network needs something that stores liquid, such as a chamber, a pipe or a reservoir.
- A network contains water from 0 to 100 degC and up to 500 bar unless a component below `utilities` is connected to it. The table comes from the equations of IAPWS. At 1500 random places between its points, the largest relative errors against them were 3.3e-5 for the density, 5e-5 for heat capacity and conductivity and 1.1e-3 for the viscosity.
- A liquid without dissolved or undissolved gas is stiff: a closed vessel gains 5 bar for each kelvin. Real circuits have an expansion vessel, for which a reservoir behind a resistance can stand.
- `elements.isothermal_interface` joins a network of `foundation.isothermal_liquid`.
- Leaving the range of pressure or temperature stops the run at every junction, also between parts that store nothing. `range_check` of the parts below `utilities` changes this. Volumes, pumps and motors also check that the liquid does not boil; other parts do not.
- At rest, heat passes through an element by conduction alone, in proportion to the difference of the temperatures.
- Sources do the work of an ideal pump, mass flow * pressure rise / density. A volume flow is measured at the mean density of both sides.
- A source with a fixed flow needs a volume between it and a motor, because both would decide the speed at once.
- [hydraulic actuator](#a-cylinder-that-pushes-a-load-out-and-pulls-it-back) and [cooling loop](#a-pump-a-heater-and-a-radiator) are whole systems.

## `foundation.thermal_liquid`

### `thermal_liquid`

**Thermal liquid.** A liquid with an absolute pressure and a temperature. The mass flows and the energy flows into a junction add up to zero. An energy flow is the enthalpy that the liquid carries plus the heat it conducts; it is itself a power, and pressure times mass flow is not one. Properties are tables with a row for each temperature and a column for each pressure: density rho\_TLU, specific internal energy u\_TLU, kinematic viscosity nu\_TLU, specific heat cp\_TLU and conductivity k\_TLU at the temperatures T\_TLU and pressures p\_TLU, and the vapour pressure p\_vapor\_TLU at the temperatures. For components of users there are also bulk modulus beta\_TLU, thermal expansion alpha\_TLU, dynamic viscosity mu\_TLU and Prandtl number Pr\_TLU. They describe water until a component below \`foundation.thermal\_liquid.utilities\` in the same network gives others.

| Variable | Kind | Unit |
|---|---|---|
| `p` | potential |  |
| `T` | potential |  |
| `mdot` | flow |  |
| `Phi` | flow |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T_min` | `273.16` | `K` | Lowest temperature of the range |
| `T_max` | `373.16` | `K` | Highest temperature of the range |
| `p_min` | `1e4` | `Pa` | Lowest pressure of the range |
| `p_max` | `5e7` | `Pa` | Highest pressure of the range |
| `properties_range_check` | `1` |  | 1 stops outside the range, 2 warns, 3 does neither |

## `foundation.thermal_liquid.elements`

### `elements.cap`

**Cap.** Closes a port. Nothing flows through it.

**Assumptions:** tight, and a perfect insulator.

**Equations:** mass flow and energy flow are zero, as at every port without connection. Mass: none passes through it. Energy: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |

Example: [Water that becomes warmer as it loses pressure](#water-that-becomes-warmer-as-it-loses-pressure)

### `elements.check_valve`

**Check valve.** Lets liquid pass from A to B and holds back what would return.

**Assumptions:** the kinetic energy of the jet is lost, and the element holds no liquid. The density is that at the mean pressure and temperature. The valve has no mass and follows the pressure at once.

**Equations:** the area grows from area\_leak at dp\_crack to area\_max at dp\_open by the polynomial 3\*s^2 - 2\*s^3; the flow is that of \`local\_restriction\`. Mass: passes on all of it. Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `dp_crack` | `1e4` | `Pa` | Pressure of A above B at which it starts to open |
| `dp_open` | `5e4` | `Pa` | Pressure of A above B at which it is fully open |
| `area_max` | `1e-4` | `m^2` | Area when fully open |
| `area_leak` | `1e-10` | `m^2` | Area of the leak when closed |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `stuck` | | | The valve does not move any more |
| `stuck_shut` | | | It does not open any more |
| `leaking` | | | Dirt or wear leaves a gap, also if the valve is closed |
| `leaking.gap` | `1e-6` | `m^2` | Area of the gap |

Example: [Water that becomes warmer as it loses pressure](#water-that-becomes-warmer-as-it-loses-pressure)

### `elements.constant_volume_chamber`

**Constant volume chamber.** A rigid vessel full of liquid, whose wall can take up or give off heat.

**Assumptions:** the walls are rigid; pressure and temperature are the same everywhere in the chamber; the speed of the liquid in it is negligible. At an absolute pressure of 0 Pa the simulation stops, whatever the range check is.

**Equations:** mass = volume \* density(T, p); energy = mass \* u(T, p); rate of the mass = mass flow at A; rate of the energy = energy flow at A + heat flow at H. Mass: stores volume \* density. Energy: stores mass \* u.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `H` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `volume` | `1e-3` | `m^3` | Volume |

Example: [Water that becomes warmer as it loses pressure](#water-that-becomes-warmer-as-it-loses-pressure)

### `elements.controlled_reservoir`

**Controlled reservoir.** A supply of any size whose pressure and temperature follow signals.

**Assumptions:** any amount of liquid can enter or leave.

**Equations:** p = P and T = S. Mass: supplies or takes whatever flows. Energy: supplies or takes whatever flows.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `P` | input | `Pa` |
| `S` | input | `K` |

Example: [Warm and cold water that mix](#warm-and-cold-water-that-mix)

### `elements.double_acting_cylinder`

**Double-acting cylinder.** A cylinder with liquid on both sides of its piston. Pressure at A pushes the rod R out against the case C, and pressure at B pulls it in.

**Assumptions:** no friction and no leak; add them outside. The piston has no mass.

**Equations:** two \`translational\_mechanical\_converter\` and a smooth hard stop at both ends of the stroke. Mass: stores what is in both chambers. Energy: stores that of both chambers; heat enters them at HA and HB.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |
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

Example: [A cylinder, a piston, a vane and a motor](#a-cylinder-a-piston-a-vane-and-a-motor)

### `elements.fixed_displacement_motor`

**Fixed-displacement motor.** Liquid that flows from A to B turns R forward against C.

**Assumptions:** the leak is laminar and does not depend on the viscosity; the machine holds no liquid and has no inertia. The density is that at the mean pressure.

**Equations:** mdot = density \* displacement \* (w + slip \* w\_nominal \* dp / dp\_nominal) and t = friction - displacement \* dp, where dp is the pressure of A above B, w the speed of R relative to C and t the torque from R to C. The friction consists of no\_load\_torque and a share in proportion to the pressure. Slip is 1 / efficiency\_volumetric - 1, and friction at the nominal point is (1 - efficiency\_mechanical) \* displacement \* dp\_nominal. Mass: passes on all of it. Energy: gives the liquid the power t \* w of the shaft, so all losses warm it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `displacement` | `30` | `cm^3/rev` | Volume moved by each turn |
| `dp_nominal` | `1e7` | `Pa` | Pressure difference at which the efficiencies hold |
| `w_nominal` | `1500` | `rpm` | Speed at which the efficiencies hold |
| `efficiency_volumetric` | `0.95` |  | Volumetric efficiency |
| `efficiency_mechanical` | `0.9` |  | Mechanical efficiency |
| `no_load_torque` | `0` | `N*m` | Friction that does not depend on the pressure |
| `w_transition` | `1` | `rpm` | Speed over which the friction changes its sign |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `worn` | | | The gaps have become wider and the surfaces rough. The losses keep their dependence on pressure and speed. |
| `worn.leakage` | `3` |  | Leak relative to that before |
| `worn.friction` | `1` |  | Friction relative to that before |

Example: [A cylinder, a piston, a vane and a motor](#a-cylinder-a-piston-a-vane-and-a-motor)

### `elements.fixed_displacement_pump`

**Fixed-displacement pump.** Moves the same volume from A to B with each forward turn of R against C.

**Assumptions:** the leak is laminar and does not depend on the viscosity; the machine holds no liquid and has no inertia. The density is that at the mean pressure.

**Equations:** mdot = density \* displacement \* (w + slip \* w\_nominal \* dp / dp\_nominal) and t = friction - displacement \* dp, where dp is the pressure of A above B, w the speed of R relative to C and t the torque from R to C. The friction consists of no\_load\_torque and a share in proportion to the pressure. Slip is 1 - efficiency\_volumetric, and friction at the nominal point is (1 / efficiency\_mechanical - 1) \* displacement \* dp\_nominal. Mass: passes on all of it. Energy: gives the liquid the power t \* w of the shaft, so all losses warm it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `displacement` | `30` | `cm^3/rev` | Volume moved by each turn |
| `dp_nominal` | `1e7` | `Pa` | Pressure difference at which the efficiencies hold |
| `w_nominal` | `1500` | `rpm` | Speed at which the efficiencies hold |
| `efficiency_volumetric` | `0.95` |  | Volumetric efficiency |
| `efficiency_mechanical` | `0.9` |  | Mechanical efficiency |
| `no_load_torque` | `0` | `N*m` | Friction that does not depend on the pressure |
| `w_transition` | `1` | `rpm` | Speed over which the friction changes its sign |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `worn` | | | The gaps have become wider and the surfaces rough. The losses keep their dependence on pressure and speed. |
| `worn.leakage` | `3` |  | Leak relative to that before |
| `worn.friction` | `1` |  | Friction relative to that before |

Example: [A pump, a heater and a radiator](#a-pump-a-heater-and-a-radiator)

### `elements.flow_resistance`

**Flow resistance.** A pressure loss given by one measured point. It grows with the square of the flow, and in proportion to it near zero.

**Assumptions:** the loss does not depend on the density, and the liquid in the element is part of the volumes next to it.

**Equations:** dp = K \* mdot \* sqrt(mdot^2 + (laminar\_fraction \* mdot\_nominal)^2), with K such that delta\_p\_nominal belongs to mdot\_nominal. Mass: passes on all of it. Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `mdot_nominal` | `0.1` | `kg/s` | Mass flow of the known point |
| `delta_p_nominal` | `1e4` | `Pa` | Pressure loss of the known point |
| `laminar_fraction` | `0.01` |  | Share of mdot\_nominal below which the loss is linear |

Example: [Warm and cold water that mix](#warm-and-cold-water-that-mix)

### `elements.heat_exchanger`

**Heat exchanger.** Two liquids that flow along both sides of a wall. They may belong to different networks, and to different liquids.

**Assumptions:** those of \`pipe\` on both sides; the wall conducts no heat along the flow, has no resistance across it, and loses none to the surroundings.

**Equations:** those of \`pipe\` on both sides. Segment k of liquid 1 exchanges heat with a piece of the wall, and this with segment segments + 1 - k of liquid 2, or with segment k if opposite is false. With opposite, liquids that both flow from A to B move in opposite directions. Mass: stores the liquid on both sides. Energy: stores that of both liquids and of the wall.

| Port | Kind | Domain or unit |
|---|---|---|
| `A1` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B1` | node | `foundation.thermal_liquid.thermal_liquid` |
| `A2` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B2` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `length` | `5` | `m` | Length of both channels |
| `diameter_1` | `0.01` | `m` | Hydraulic diameter for liquid 1 |
| `area_1` | `pi*diameter_1^2/4` | `m` | Area of the flow of liquid 1 |
| `wall_area_1` | `4*area_1/diameter_1*length` | `m/m*m` | Area that exchanges heat with liquid 1 |
| `p_start_1` | `101325` | `Pa` | Pressure of liquid 1 at the start |
| `T_start_1` | `293.15` | `K` | Temperature of liquid 1 at the start |
| `diameter_2` | `0.01` | `m` | Hydraulic diameter for liquid 2 |
| `area_2` | `pi*diameter_2^2/4` | `m` | Area of the flow of liquid 2 |
| `wall_area_2` | `4*area_2/diameter_2*length` | `m/m*m` | Area that exchanges heat with liquid 2 |
| `p_start_2` | `101325` | `Pa` | Pressure of liquid 2 at the start |
| `T_start_2` | `293.15` | `K` | Temperature of liquid 2 at the start |
| `roughness` | `15e-6` | `m` | Height of the roughness of the wall |
| `Nu_laminar` | `3.66` |  | Nusselt number in laminar flow |
| `shape_factor` | `64` |  | Friction factor times Reynolds number in laminar flow |
| `segments` | `5` |  | Number of segments |
| `opposite` | `true` |  | Whether the liquids flow in opposite directions |
| `wall_mass` | `1` | `kg` | Mass of the wall |
| `wall_sp_heat` | `385` | `J/(kg*K)` | Specific heat of the wall |
| `T_wall_start` | `(T_start_1 + T_start_2)/2` | `K` | Temperature of the wall at the start |

Example: [A heat exchanger with opposite flows](#a-heat-exchanger-with-opposite-flows)

### `elements.isothermal_interface`

**Interface to an isothermal liquid.** Joins a network that ignores temperature to one that has it, such as a hydraulic circuit to its cooler. Both should describe the same liquid.

**Assumptions:** whatever keeps the isothermal liquid at the temperature T0 also supplies or takes the heat for that. Accounts of energy show the difference of what passes A and B as supplied or taken by this element. The element holds no liquid.

**Equations:** both ports have one pressure and one mass flow. Liquid that enters the thermal network brings the enthalpy at T0, and what leaves it takes that at B. Mass: passes on all of it. Energy: what the liquid at A could do by expanding is not that of the enthalpy at B. The difference is created or destroyed here.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T0` | `293.15` | `K` | Temperature of the isothermal liquid |
| `port_area` | `1e-3` | `m^2` | Area of the flow |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted |
| `density_tolerance` | `0.02` |  | Difference of the densities above which there is a warning |

Example: [Warm and cold water that mix](#warm-and-cold-water-that-mix)

### `elements.local_restriction`

**Local restriction.** A fixed opening, such as an orifice or a nozzle.

**Assumptions:** the kinetic energy of the jet is lost, and the element holds no liquid. The density is that at the mean pressure and temperature.

**Equations:** mdot = Cd \* area \* sqrt(2 \* rho \* dp / (1 - (area/port\_area)^2)), and in proportion to dp below Re\_critical; see \`foundation.fluid.liquid\_orifice\`. Mass: passes on all of it. Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `area` | `1e-5` | `m^2` | Area of the opening |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `clogged` | | | Dirt narrows the opening |
| `clogged.share` | `0.2` |  | Area that is left, as a share |

Example: [Water that becomes warmer as it loses pressure](#water-that-becomes-warmer-as-it-loses-pressure)

### `elements.pipe`

**Pipe.** A rigid pipe of constant section with friction, compressible liquid and heat exchange with its wall at H.

**Assumptions:** horizontal pipe, developed flow, rigid walls, one temperature of the wall. Without inertia, the flow follows the pressure at once; with it, pressure waves travel. More segments resolve waves and temperatures better.

**Equations:** each segment has a volume in its middle, and the flow between two middles follows from the loss of \`foundation.fluid.wall\_friction\`: Darcy and Weisbach with shape\_factor / Re in laminar and Haaland's factor in turbulent flow. Inertia adds length / area \* rate of the mass flow. The heat flow of a segment is Nu \* k / diameter \* its share of wall\_area \* (T\_H - T), where Nu is Nu\_laminar or follows from Gnielinski; see \`foundation.fluid.wall\_heat\_transfer\`. Mass: stores area \* length \* density. Energy: stores the mass times u. Friction warms the liquid.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |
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
| `inertia` | `false` |  | Whether the liquid resists acceleration |
| `mdot_start` | `0` | `kg/s` | Mass flow at the start (inertia) |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |

Example: [A pump, a heater and a radiator](#a-pump-a-heater-and-a-radiator)

### `elements.pressure_relief_valve`

**Pressure relief valve.** Opens where the pressure of A above B exceeds a limit.

**Assumptions:** the kinetic energy of the jet is lost, and the element holds no liquid. The density is that at the mean pressure and temperature. The valve has no mass and follows the pressure at once.

**Equations:** the area grows from area\_leak at dp\_set to area\_max at dp\_set + dp\_range by the polynomial 3\*s^2 - 2\*s^3; the flow is that of \`local\_restriction\`. Mass: passes on all of it. Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `dp_set` | `5e6` | `Pa` | Pressure of A above B at which it starts to open |
| `dp_range` | `5e5` | `Pa` | Further pressure until it is fully open |
| `area_max` | `1e-4` | `m^2` | Area when fully open |
| `area_leak` | `1e-10` | `m^2` | Area of the leak when closed |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `stuck` | | | The valve does not move any more |
| `stuck_shut` | | | It does not open any more |
| `leaking` | | | Dirt or wear leaves a gap, also if the valve is closed |
| `leaking.gap` | `1e-6` | `m^2` | Area of the gap |
| `weak_spring` | | | The spring lost a part of its force |
| `weak_spring.share` | `0.8` |  | Opening pressure that is left, as a share |

Example: [Water that becomes warmer as it loses pressure](#water-that-becomes-warmer-as-it-loses-pressure)

### `elements.reference`

**Absolute zero of pressure and temperature.** Gives sensors a port at 0 Pa and 0 K, so that they show absolute values.

**Assumptions:** none.

**Equations:** p = 0 and T = 0. Mass and energy: takes whatever arrives. Connect it to sensors, not to vessels or pipes.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |

Example: [Warm and cold water that mix](#warm-and-cold-water-that-mix)

### `elements.reservoir`

**Reservoir.** A supply so large that its pressure and temperature stay the same.

**Assumptions:** any amount of liquid can enter or leave.

**Equations:** p = p0 and T = T0. Mass: supplies or takes whatever flows. Energy: supplies or takes whatever flows.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `p0` | `101325` | `Pa` | Absolute pressure |
| `T0` | `293.15` | `K` | Temperature |

Example: [Water that becomes warmer as it loses pressure](#water-that-becomes-warmer-as-it-loses-pressure)

### `elements.rotational_mechanical_converter`

**Rotational mechanical converter.** A chamber with a vane. Pressure turns R forward against C, and the volume grows as R turns forward. Exchange R and C for a chamber on the other side.

**Assumptions:** no friction and no leak at the vane, which has no inertia. Heat enters at H without resistance. Nothing stops it; use a hard stop. The vane must not use up the volume.

**Equations:** volume = dead\_volume + displacement \* angle; mass flow = rate of density \* volume; t = -(p - p\_environment) \* displacement is the torque from R through the converter to C. Mass: stores volume \* density(p). Energy: stores mass \* u; gives p \* rate of the volume to the piston and what is behind it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `H` | node | `foundation.thermal.thermal` |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `displacement` | `1e-4` | `m^3/rad` | Volume swept for each radian |
| `dead_volume` | `1e-5` | `m^3` | Volume at an angle of zero |
| `p_environment` | `101325` | `Pa` | Pressure behind the vane |

Example: [A cylinder, a piston, a vane and a motor](#a-cylinder-a-piston-a-vane-and-a-motor)

### `elements.translational_mechanical_converter`

**Translational mechanical converter.** A cylinder with a piston. Pressure pushes R forward against C, and the volume grows as R moves forward. Exchange R and C for a chamber on the other side.

**Assumptions:** no friction and no leak at the piston, which has no mass. Heat enters at H without resistance. Nothing stops it; use a hard stop. The piston must not use up the volume.

**Equations:** volume = dead\_volume + area \* x; mass flow = rate of density \* volume; f = -(p - p\_environment) \* area is the force from R through the converter to C. Mass: stores volume \* density(p). Energy: stores mass \* u; gives p \* rate of the volume to the piston and what is behind it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `H` | node | `foundation.thermal.thermal` |
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area` | `1e-3` | `m^2` | Area of the piston |
| `dead_volume` | `1e-5` | `m^3` | Volume at x = 0 |
| `p_environment` | `101325` | `Pa` | Pressure behind the piston |

Example: [A cylinder, a piston, a vane and a motor](#a-cylinder-a-piston-a-vane-and-a-motor)

### `elements.variable_local_restriction`

**Variable local restriction.** An opening whose area follows a signal, such as a throttle valve.

**Assumptions:** the kinetic energy of the jet is lost, and the element holds no liquid. The density is that at the mean pressure and temperature. The signal is held between area\_min and area\_max.

**Equations:** mdot = Cd \* area \* sqrt(2 \* rho \* dp / (1 - (area/port\_area)^2)), and in proportion to dp below Re\_critical; see \`foundation.fluid.liquid\_orifice\`. Mass: passes on all of it. Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |
| `S` | input | `m^2` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `area_min` | `1e-10` | `m^2` | Area of the leak when closed |
| `area_max` | `1e-5` | `m^2` | Area when fully open |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `stuck` | | | The valve does not move any more |
| `leaking` | | | Dirt or wear leaves a gap, also if the valve is closed |
| `leaking.gap` | `1e-6` | `m^2` | Area of the gap |
| `clogged` | | | Dirt narrows the opening |
| `clogged.share` | `0.2` |  | Area that is left, as a share |

Example: [Water that becomes warmer as it loses pressure](#water-that-becomes-warmer-as-it-loses-pressure)

## `foundation.thermal_liquid.sensors`

### `sensors.flow`

**Flow sensor.** Shows the flows from A to B.

**Assumptions:** the sensor causes no loss.

**Equations:** M is the mass flow, V = M / density the volume flow and E the energy flow, which is the enthalpy that the liquid carries plus conducted heat. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |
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

Example: [Warm and cold water that mix](#warm-and-cold-water-that-mix)

### `sensors.pressure`

**Pressure sensor.** Shows how far the pressure of A is above that of B.

**Assumptions:** nothing flows through the sensor.

**Equations:** S = p\_A - p\_B. If B is at a \`foundation.thermal\_liquid.elements.reference\`, this is the absolute pressure of A. Mass and energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |
| `S` | output | `Pa` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `Pa` | Added to it |

Example: [Warm and cold water that mix](#warm-and-cold-water-that-mix)

### `sensors.temperature`

**Temperature sensor.** Shows the absolute temperature at a port.

**Assumptions:** nothing flows into the sensor. Between elements without volume, it shows the temperature of the mixture that flows by.

**Equations:** S = T\_A. Mass and energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `S` | output | `K` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `K` | Added to it |

Example: [Warm and cold water that mix](#warm-and-cold-water-that-mix)

## `foundation.thermal_liquid.sources`

### `sources.constant_mass_flow`

**Constant mass flow source.** Moves a fixed mass flow from A to B.

**Assumptions:** the source is strong enough for any load and holds no liquid. It warms the liquid no more than an ideal pump, whose losses are zero.

**Equations:** mdot = mdot0. Mass: passes on all of it. Energy: gives the liquid the work of moving it, mdot \* (p\_B - p\_A) / density.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `mdot0` | `0.1` | `kg/s` | Mass flow from A to B |

Example: [A heat exchanger with opposite flows](#a-heat-exchanger-with-opposite-flows)

### `sources.constant_pressure`

**Constant pressure source.** Holds B above A by a fixed pressure.

**Assumptions:** the source is strong enough for any load and holds no liquid. It warms the liquid no more than an ideal pump, whose losses are zero.

**Equations:** p\_B - p\_A = p0. Mass: passes on all of it. Energy: gives the liquid the work of moving it, mdot \* (p\_B - p\_A) / density.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `p0` | `1e5` | `Pa` | Pressure of B above A |

Example: [A cylinder, a piston, a vane and a motor](#a-cylinder-a-piston-a-vane-and-a-motor)

### `sources.constant_volume_flow`

**Constant volume flow source.** Moves a fixed volume flow from A to B.

**Assumptions:** the source is strong enough for any load and holds no liquid. It warms the liquid no more than an ideal pump, whose losses are zero.

**Equations:** mdot = density \* q0, with the density at the mean pressure. Mass: passes on all of it. Energy: gives the liquid the work of moving it, mdot \* (p\_B - p\_A) / density.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `q0` | `1e-4` | `m^3/s` | Volume flow from A to B |

Example: [A cylinder, a piston, a vane and a motor](#a-cylinder-a-piston-a-vane-and-a-motor)

### `sources.mass_flow`

**Mass flow source.** Moves a mass flow that follows a signal from A to B.

**Assumptions:** the source is strong enough for any load and holds no liquid. It warms the liquid no more than an ideal pump, whose losses are zero.

**Equations:** mdot = S. Mass: passes on all of it. Energy: gives the liquid the work of moving it, mdot \* (p\_B - p\_A) / density.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |
| `S` | input | `kg/s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |

Example: [Warm and cold water that mix](#warm-and-cold-water-that-mix)

### `sources.pressure`

**Pressure source.** Holds B above A by a pressure that follows a signal.

**Assumptions:** the source is strong enough for any load and holds no liquid. It warms the liquid no more than an ideal pump, whose losses are zero.

**Equations:** p\_B - p\_A = S. Mass: passes on all of it. Energy: gives the liquid the work of moving it, mdot \* (p\_B - p\_A) / density.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |
| `S` | input | `Pa` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |

Example: [Water that becomes warmer as it loses pressure](#water-that-becomes-warmer-as-it-loses-pressure)

### `sources.volume_flow`

**Volume flow source.** Moves a volume flow that follows a signal from A to B.

**Assumptions:** the source is strong enough for any load and holds no liquid. It warms the liquid no more than an ideal pump, whose losses are zero.

**Equations:** mdot = density \* S, with the density at the mean pressure. Mass: passes on all of it. Energy: gives the liquid the work of moving it, mdot \* (p\_B - p\_A) / density.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |
| `B` | node | `foundation.thermal_liquid.thermal_liquid` |
| `S` | input | `m^3/s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |

Example: [A cylinder, a piston, a vane and a motor](#a-cylinder-a-piston-a-vane-and-a-motor)

## `foundation.thermal_liquid.utilities`

### `utilities.constant_properties`

**Simple thermal liquid.** Gives the network that it is connected to a liquid with constant properties, whose density changes in proportion to pressure and temperature.

**Assumptions:** viscosity, specific heat and conductivity are constant; the liquid does not boil.

**Equations:** density = rho\_ref \* (1 + (p - p\_ref) / beta\_ref - alpha\_ref \* (T - T\_ref)); enthalpy = cp\_ref \* (T - T\_ref) + (1 - alpha\_ref \* T\_ref) \* (p - p\_ref) / rho\_ref. Mass and energy: none pass through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `rho_ref` | `998.21` | `kg/m^3` | Density at T\_ref and p\_ref |
| `beta_ref` | `2.179e9` | `Pa` | Bulk modulus |
| `alpha_ref` | `2.07e-4` | `1/K` | Thermal expansion |
| `nu_ref` | `1.0034e-6` | `m^2/s` | Kinematic viscosity |
| `cp_ref` | `4184` | `J/(kg*K)` | Specific heat at constant pressure |
| `k_ref` | `0.598` | `W/(m*K)` | Thermal conductivity |
| `T_ref` | `293.15` | `K` | Temperature at which the density holds |
| `p_ref` | `101325` | `Pa` | Pressure at which the density holds |
| `T_min` | `273.16` | `K` | Lowest temperature of the range |
| `T_max` | `373.16` | `K` | Highest temperature of the range |
| `p_min` | `1e4` | `Pa` | Lowest pressure of the range |
| `p_max` | `5e7` | `Pa` | Highest pressure of the range |
| `range_check` | `foundation.enum.range_check.error` |  | What happens outside the range |

Example: [A heat exchanger with opposite flows](#a-heat-exchanger-with-opposite-flows)

### `utilities.properties`

**Thermal liquid properties.** Sets the tables of the network that it is connected to. Other networks keep theirs. The parameters T\_TLU and p\_TLU are the temperatures and pressures of the tables. rho\_TLU (density), u\_TLU (specific internal energy), nu\_TLU (kinematic viscosity), cp\_TLU (specific heat) and k\_TLU (conductivity) have a row for each temperature and a column for each pressure, and p\_vapor\_TLU has the vapour pressure for each temperature. Give all of them together, because their sizes belong together. beta\_TLU (bulk modulus) and alpha\_TLU (thermal expansion) follow from the density.

**Assumptions:** the tables describe one liquid. A density that does not rise with the pressure is refused, because such a liquid would not be stable.

**Equations:** smooth interpolation. The enthalpy is u + p / density. Mass and energy: none pass through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.thermal_liquid.thermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mu_TLU` | `rho_TLU.*nu_TLU` |  | Dynamic viscosity, only for components of your own |
| `Pr_TLU` | `mu_TLU.*cp_TLU./k_TLU` |  | Prandtl number, only for components of your own |
| `T_min` | `273.16` | `K` | Lowest temperature of the range |
| `T_max` | `373.16` | `K` | Highest temperature of the range |
| `p_min` | `1e4` | `Pa` | Lowest pressure of the range |
| `p_max` | `5e7` | `Pa` | Highest pressure of the range |
| `range_check` | `foundation.enum.range_check.error` |  | What happens outside the range |

Example: [A pump, a heater and a radiator](#a-pump-a-heater-and-a-radiator)

## Examples

### A pump, a heater and a radiator

```scape
import foundation.thermal_liquid.elements.*;

component cooling_loop
% A pump, a heater and a radiator
% A machine gives 1 kW to the water in a pipe. The radiator gives it off to air at
% 20 degC through fins with 100 W/K, so they are 10 K warmer than the air, and a
% little more because of the work of the pump. The reservoir takes up the water
% that expands.
  components
    pump = fixed_displacement_pump(displacement = {10, 'cm^3/rev'}, dp_nominal = {1, 'bar'});
    engine = foundation.mechanical.sources.constant_angular_velocity(w0 = {1500, 'rpm'});
    ground = foundation.mechanical.rotational.reference;
    machine = foundation.thermal.sources.constant_heat_flow(Q0 = {1, 'kW'});
    jacket = pipe(length = {2, 'm'}, diameter = {15, 'mm'});
    radiator = pipe(length = {10, 'm'}, diameter = {15, 'mm'}, segments = 3);
    fins = foundation.thermal.elements.convection(area = {2, 'm^2'}, heat_tr_coeff = {50, 'W/(m^2*K)'});
    air = foundation.thermal.sources.constant_temperature(T0 = {20, 'degC'});
    zero = foundation.thermal.elements.reference;
    tank = constant_volume_chamber(volume = {2, 'l'});
    expansion = reservoir;
    neck = flow_resistance;
    hot = foundation.thermal_liquid.sensors.temperature;
    water = foundation.thermal_liquid.utilities.properties;
  end
  connections
    connect(tank.A, pump.A, neck.A, water.A);
    connect(neck.B, expansion.A);
    connect(pump.B, jacket.A);
    connect(jacket.B, radiator.A, hot.A);
    connect(radiator.B, tank.A);
    connect(engine.R, pump.R);
    connect(engine.C, pump.C, ground.W);
    connect(zero.H, machine.A, air.A);
    connect(machine.B, jacket.H);
    connect(radiator.H, fins.A);
    connect(fins.B, air.B);
  end
end
```

After 3600 s, `fins.Q` is 1.01 kW and `radiator.H.T` is 30.1 degC.

### A cylinder that pushes a load out and pulls it back

```scape
import foundation.thermal_liquid.elements.*;

component hydraulic_actuator
% A cylinder that pushes a load out and pulls it back
% A pump feeds four openings of a directional valve. For the first second two of them
% push the rod out against 1 kN and a brake. Then all are closed, the rod stays, and the
% oil returns through the relief valve. From 2 s on the other two pull the rod back. The
% results belong to the steady motion back, and follow from the balances of volume, force and
% energy with the equations of the openings and the pump.
  components
    oil = foundation.thermal_liquid.utilities.constant_properties(rho_ref = {870, 'kg/m^3'}, ...
        beta_ref = {1.4e9, 'Pa'}, alpha_ref = {7e-4, '1/K'}, nu_ref = {46, 'mm^2/s'}, ...
        cp_ref = {1900, 'J/(kg*K)'}, k_ref = {0.13, 'W/(m*K)'}, T_ref = {40, 'degC'});
    tank = reservoir(T0 = {40, 'degC'});
    pump = fixed_displacement_pump(displacement = {10, 'cm^3/rev'});
    engine = foundation.mechanical.sources.constant_angular_velocity(w0 = {1500, 'rpm'});
    ground = foundation.mechanical.rotational.reference;
    line = constant_volume_chamber(volume = {50, 'ml'}, T.value = {40, 'degC'});
    relief = pressure_relief_valve(dp_set = {100, 'bar'}, dp_range = {10, 'bar'});
    out = foundation.signal.sources.time_table(t_table = {[0, 0.1, 1, 1.1, 5], 's'}, ...
        y_table = {[0, 15, 15, 0, 0], 'mm^2'});
    back = foundation.signal.sources.time_table(t_table = {[0, 2, 2.1, 5], 's'}, ...
        y_table = {[0, 0, 15, 15], 'mm^2'});
    line_to_a = variable_local_restriction(area_max = {15, 'mm^2'});
    b_to_tank = variable_local_restriction(area_max = {15, 'mm^2'});
    line_to_b = variable_local_restriction(area_max = {15, 'mm^2'});
    a_to_tank = variable_local_restriction(area_max = {15, 'mm^2'});
    cylinder = double_acting_cylinder(area_A = {12.5, 'cm^2'}, area_B = {8.7, 'cm^2'}, ...
        stroke = {0.3, 'm'}, T_start = {40, 'degC'}, p_A_start = {9, 'bar'});
    load = foundation.mechanical.translational.mass(mass = {100, 'kg'});
    weight = foundation.mechanical.sources.constant_force(f0 = {-1, 'kN'});
    brake = foundation.mechanical.translational.damper(D = {5000, 'N*s/m'});
    rod = foundation.mechanical.sensors.translational_motion;
    frame = foundation.mechanical.translational.reference;
  end
  connections
    connect(engine.R, pump.R);
    connect(engine.C, pump.C, ground.W);
    connect(oil.A, tank.A, pump.A, relief.B, b_to_tank.B, a_to_tank.B);
    connect(pump.B, line.A, relief.A, line_to_a.A, line_to_b.A);
    connect(line_to_a.B, cylinder.A, a_to_tank.A);
    connect(line_to_b.B, cylinder.B, b_to_tank.A);
    connect(out.y, line_to_a.S, b_to_tank.S);
    connect(back.y, line_to_b.S, a_to_tank.S);
    connect(cylinder.R, load.M, weight.R, brake.R, rod.R);
    connect(cylinder.C, weight.C, brake.C, rod.C, frame.V);
  end
end
```

After 2.6 s, `rod.v` is -0.285 m/s and `line.p` is 17.40 bar and `cylinder.a.p` is 7.00 bar.

### Warm and cold water that mix

```scape
import foundation.thermal_liquid.*;

component two_streams
% Warm and cold water that mix
% 100 g/s at 20 degC and 50 g/s at 80 degC. The enthalpy of the mixture is their
% mean by mass. A hydraulic circuit without temperatures supplies the cold water.
  components
    circuit = foundation.isothermal_liquid.elements.reservoir;
    pump = foundation.isothermal_liquid.sources.constant_mass_flow(mdot0 = {100, 'g/s'});
    border = elements.isothermal_interface(T0 = {20, 'degC'});
    level = foundation.signal.sources.constant(c = {1, 'atm'});
    warmth = foundation.signal.sources.constant(c = {353.15, 'K'});
    boiler = elements.controlled_reservoir;
    feed = sources.mass_flow;
    share = foundation.signal.sources.constant(c = {50, 'g/s'});
    mixer = elements.constant_volume_chamber;
    mixed = sensors.temperature;
    meter = sensors.flow;
    gauge = sensors.pressure;
    zero = elements.reference;
    line = elements.flow_resistance(mdot_nominal = {150, 'g/s'}, delta_p_nominal = {0.1, 'bar'});
    drain = elements.reservoir;
  end
  connections
    connect(circuit.A, pump.A);
    connect(pump.B, border.A);
    connect(level.y, boiler.P);
    connect(warmth.y, boiler.S);
    connect(share.y, feed.S);
    connect(boiler.A, feed.A);
    connect(border.B, feed.B, mixer.A, meter.A, mixed.A, gauge.A);
    connect(gauge.B, zero.A);
    connect(meter.B, line.A);
    connect(line.B, drain.A);
  end
end
```

After 5 min, `mixed.S` is 40.01 degC and `meter.M` is 150.0 g/s and `meter.E` is 25.15 kW and `gauge.S` is 1.113 bar.

### A heat exchanger with opposite flows

```scape
import foundation.thermal_liquid.*;

component warm_and_cold_side
% A heat exchanger with opposite flows
% 10 g/s enter at 80 degC and 20 g/s at 20 degC. Both flows are laminar, so the
% heat transfer coefficient is 3.66 * conductivity / diameter on each side. The
% result is that of five stirred vessels in a row on both sides.
  components
    simple1 = utilities.constant_properties(nu_ref = {1e-5, 'm^2/s'}, alpha_ref = {0, '1/K'}, ...
        cp_ref = {4180, 'J/(kg*K)'}, k_ref = {0.6, 'W/(m*K)'});
    simple2 = utilities.constant_properties(nu_ref = {1e-5, 'm^2/s'}, alpha_ref = {0, '1/K'}, ...
        cp_ref = {4180, 'J/(kg*K)'}, k_ref = {0.6, 'W/(m*K)'});
    warm = elements.reservoir(T0 = {80, 'degC'});
    pump1 = sources.constant_mass_flow(mdot0 = {10, 'g/s'});
    drain1 = elements.reservoir;
    cold = elements.reservoir;
    pump2 = sources.constant_mass_flow(mdot0 = {20, 'g/s'});
    drain2 = elements.reservoir;
    exchanger = elements.heat_exchanger(length = {20, 'm'}, segments = 5);
  end
  connections
    connect(warm.A, pump1.A, simple1.A);
    connect(pump1.B, exchanger.A1);
    connect(exchanger.B1, drain1.A);
    connect(cold.A, pump2.A, simple2.A);
    connect(pump2.B, exchanger.A2);
    connect(exchanger.B2, drain2.A);
  end
end
```

After 3600 s, `exchanger.side1.cell(5).T` is 40.84 degC and `exchanger.side2.cell(5).T` is 39.58 degC.

### A cylinder, a piston, a vane and a motor

```scape
import foundation.thermal_liquid.*;

component water_at_work
% A cylinder, a piston, a vane and a motor
% The cylinder moves by 0.1 l/s over 10 cm^2. A piston and a vane move until 5 bar
% balance a spring. The motor has no leak and swallows 30 ml with each turn, so
% 0.1 l/s give 3.33 turns per second. A small vessel softens the start.
  components
    tank = elements.reservoir;
    pump = sources.volume_flow;
    flow = foundation.signal.sources.constant(c = {0.1, 'l/s'});
    cylinder = elements.double_acting_cylinder;
    body = foundation.mechanical.translational.mass(v.value = {0.1, 'm/s'});
    frame = foundation.mechanical.translational.reference;
    push = sources.constant_pressure(p0 = {5, 'bar'});
    hose = elements.flow_resistance;
    tube = elements.flow_resistance;
    piston = elements.translational_mechanical_converter;
    coil = foundation.mechanical.translational.spring(spr_rate = {1e5, 'N/m'});
    vane = elements.rotational_mechanical_converter;
    spring = foundation.mechanical.rotational.spring(spr_rate = {100, 'N*m/rad'});
    ground = foundation.mechanical.rotational.reference;
    feed = sources.constant_volume_flow(q0 = {0.1, 'l/s'});
    motor = elements.fixed_displacement_motor(efficiency_volumetric = 1, efficiency_mechanical = 1);
    wheel = foundation.mechanical.rotational.inertia(inertia = {1e-3, 'kg*m^2'});
    brake = foundation.mechanical.rotational.damper(D = {0.1, 'N*m*s/rad'});
    vessel = elements.constant_volume_chamber;
  end
  connections
    connect(flow.y, pump.S);
    connect(tank.A, pump.A, cylinder.B, push.A, feed.A, motor.B);
    connect(pump.B, cylinder.A);
    connect(cylinder.R, body.M);
    connect(cylinder.C, piston.C, coil.C, frame.V);
    connect(push.B, hose.A, tube.A);
    connect(hose.B, vane.A);
    connect(tube.B, piston.A);
    connect(piston.R, coil.R);
    connect(vane.R, spring.R);
    connect(vane.C, spring.C, motor.C, brake.C, ground.W);
    connect(feed.B, vessel.A, motor.A);
    connect(motor.R, wheel.I, brake.R);
  end
end
```

After 1 s, `cylinder.ends.x` is 100.0 mm and `piston.x` is 5.00 mm and `vane.angle` is 0.500 rad and `motor.w` is 20.94 rad/s.

### Water that becomes warmer as it loses pressure

```scape
import foundation.thermal_liquid.elements.*;

component water_through_valves_warms
% Water that becomes warmer as it loses pressure
% An ideal pump raises water from 20 degC by 200 bar, which warms it by 0.31 K. A
% throttle, a check valve and a relief valve let it out again. There, all the work
% of the pump becomes heat.
  components
    tank = reservoir;
    lift = foundation.thermal_liquid.sources.pressure;
    height = foundation.signal.sources.constant(c = {200, 'bar'});
    high = constant_volume_chamber(p.value = {20101325, 'Pa'});
    opening = foundation.signal.sources.constant(c = {5, 'mm^2'});
    throttle = variable_local_restriction;
    check = check_valve(area_max = {5, 'mm^2'});
    relief = pressure_relief_valve(area_max = {5, 'mm^2'});
    low = constant_volume_chamber;
    plug = cap;
    drain = local_restriction(area = {9, 'cm^2'});
  end
  connections
    connect(height.y, lift.S);
    connect(opening.y, throttle.S);
    connect(tank.A, lift.A, drain.B);
    connect(lift.B, high.A, throttle.A, check.A, relief.A);
    connect(low.A, throttle.B, check.B, relief.B, drain.A, plug.A);
  end
end
```

After 10 min, `high.T` is 20.31 degC and `low.T` is 24.77 degC.
