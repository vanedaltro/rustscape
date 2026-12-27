<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Isothermal liquid parts

Liquids whose temperature does not matter, as in hydraulics.

- Pressures are absolute, and flows are mass flows. A flow is positive from `A` to `B`.
- Every network needs something that stores liquid, such as a chamber, a pipe or a reservoir, because a liquid has no reference pressure of its own.
- A network contains water at 20 degC unless `utilities.properties` is connected to it.
- Pressure times mass flow is not a power. Each port has the work `w` in J/kg beside its pressure, the integral of dp/density from `p_atm` to `p`, and mass flow times `w` is the flow of energy in accounts. A chamber stores what its liquid can give back by expanding. What friction takes leaves the network, because the liquid keeps its temperature.
- Pumps and motors turn forward if `R` turns forward against `C`. Pistons push `R` away from `C`; exchange the two for the other side of a piston.
- A pressure below the range of the liquid stops the run at every junction, also between parts that store nothing, such as at the inlet of a pump. `range_check` of `utilities.properties` changes this. No choice allows an absolute pressure of 0 Pa or less.
- A source with a fixed flow needs a volume between it and a motor, because both would decide the speed at once.
- A volume flow is measured at the mean density of both sides.

## `foundation.isothermal_liquid`

### `isothermal_liquid`

**Isothermal liquid.** A liquid of constant temperature that may contain some undissolved gas. Connected ports have one absolute pressure, and the mass flows into a junction add up to zero. Mass flow times the work \`w\` is a power: what the liquid could do by expanding to p\_atm. The values describe water at 20 degC until \`foundation.isothermal\_liquid.utilities.properties\` in the same network gives others.

| Variable | Kind | Unit |
|---|---|---|
| `p` | potential |  |
| `w` | potential |  |
| `mdot` | flow |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `rho_L_atm` | `998.21` | `kg/m^3` | Density of the liquid at p\_atm |
| `beta_L_atm` | `2.179e9` | `Pa` | Bulk modulus of the liquid at p\_atm |
| `beta_gain` | `0` |  | Increase of the bulk modulus with pressure |
| `nu_atm` | `1.0034e-6` | `m^2/s` | Kinematic viscosity |
| `air_fraction` | `0` |  | Volume of gas in the whole volume at p\_atm |
| `rho_g_atm` | `1.2` | `kg/m^3` | Density of the gas at p\_atm |
| `polytropic_index` | `1` |  | Polytropic index of the gas |
| `p_atm` | `101325` | `Pa` | Pressure at which the values hold |
| `p_min` | `100` | `Pa` | Lowest pressure of the range |
| `properties_range_check` | `1` |  | 1 stops outside the range, 2 warns, 3 does neither |

## `foundation.isothermal_liquid.elements`

### `elements.cap`

**Cap.** Closes a port. Nothing flows through it.

**Assumptions:** tight.

**Equations:** the mass flow is zero, as at every port without connection. Mass: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |

Example: [Two vessels that share their pressure](#two-vessels-that-share-their-pressure)

### `elements.check_valve`

**Check valve.** Lets liquid pass from A to B and holds back what would return.

**Assumptions:** the kinetic energy of the jet is lost, and the element holds no liquid. The density is that at the mean pressure. The valve has no mass and follows the pressure at once.

**Equations:** the area grows from area\_leak at dp\_crack to area\_max at dp\_open by the polynomial 3\*s^2 - 2\*s^3; the flow is that of \`local\_restriction\`. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `dp_crack` | `1e4` | `Pa` | Pressure of A above B at which it starts to open |
| `dp_open` | `5e4` | `Pa` | Pressure of A above B at which it is fully open |
| `area_max` | `1e-4` | `m^2` | Area when fully open |
| `area_leak` | `1e-10` | `m^2` | Area of the leak when closed |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `stuck` | | | The valve does not move any more |
| `stuck_shut` | | | It does not open any more |
| `leaking` | | | Dirt or wear leaves a gap, also if the valve is closed |
| `leaking.gap` | `1e-6` | `m^2` | Area of the gap |

Example: [Water that leaves a vessel at 6 bar in four ways](#water-that-leaves-a-vessel-at-6-bar-in-four-ways)

### `elements.constant_volume_chamber`

**Constant volume chamber.** A rigid vessel full of liquid. More liquid in the same volume raises the pressure.

**Assumptions:** the walls are rigid, the pressure is the same everywhere in the chamber, and the liquid keeps its temperature. At an absolute pressure of 0 Pa the simulation stops, whatever the range check is.

**Equations:** mass = volume \* density(p); mass flow at A = volume \* derivative of the density by the pressure \* rate of the pressure. Mass: stores volume \* density(p).

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `volume` | `1e-3` | `m^3` | Volume |

Example: [Two vessels that share their pressure](#two-vessels-that-share-their-pressure)

### `elements.controlled_reservoir`

**Controlled reservoir.** A supply of any size whose pressure follows a signal.

**Assumptions:** any amount of liquid can enter or leave.

**Equations:** p = P. Mass: supplies or takes whatever flows.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `P` | input | `Pa` |

Example: [Water that leaves a vessel at 6 bar in four ways](#water-that-leaves-a-vessel-at-6-bar-in-four-ways)

### `elements.double_acting_cylinder`

**Double-acting cylinder.** A cylinder with liquid on both sides of its piston. Pressure at A pushes the rod R out against the case C, and pressure at B pulls it in.

**Assumptions:** no friction and no leak; add them outside. The piston has no mass.

**Equations:** two \`translational\_mechanical\_converter\` and a smooth hard stop at both ends of the stroke. Mass: stores what is in both chambers.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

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
| `x_start` | `0` | `m` | Position at the start, 0 with A empty |

Example: [A cylinder, a vane and four kinds of sources](#a-cylinder-a-vane-and-four-kinds-of-sources)

### `elements.fixed_displacement_motor`

**Fixed-displacement motor.** Liquid that flows from A to B turns R forward against C.

**Assumptions:** the leak is laminar and does not depend on the viscosity; the machine holds no liquid and has no inertia. The density is that at the mean pressure.

**Equations:** mdot = density \* displacement \* (w + slip \* w\_nominal \* dp / dp\_nominal) and t = friction - displacement \* dp, where dp is the pressure of A above B, w the speed of R relative to C and t the torque from R to C. The friction consists of no\_load\_torque and a share in proportion to the pressure. Slip is 1 / efficiency\_volumetric - 1, and friction at the nominal point is (1 - efficiency\_mechanical) \* displacement \* dp\_nominal. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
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

Example: [A pump that turns a motor](#a-pump-that-turns-a-motor)

### `elements.fixed_displacement_pump`

**Fixed-displacement pump.** Moves the same volume from A to B with each forward turn of R against C.

**Assumptions:** the leak is laminar and does not depend on the viscosity; the machine holds no liquid and has no inertia. The density is that at the mean pressure.

**Equations:** mdot = density \* displacement \* (w + slip \* w\_nominal \* dp / dp\_nominal) and t = friction - displacement \* dp, where dp is the pressure of A above B, w the speed of R relative to C and t the torque from R to C. The friction consists of no\_load\_torque and a share in proportion to the pressure. Slip is 1 - efficiency\_volumetric, and friction at the nominal point is (1 / efficiency\_mechanical - 1) \* displacement \* dp\_nominal. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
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

Example: [A pump that turns a motor](#a-pump-that-turns-a-motor)

### `elements.flow_resistance`

**Flow resistance.** A pressure loss given by one measured point. It grows with the square of the flow, and in proportion to it near zero.

**Assumptions:** the loss does not depend on the density, and the liquid in the element is part of the volumes next to it.

**Equations:** dp = K \* mdot \* sqrt(mdot^2 + (laminar\_fraction \* mdot\_nominal)^2), with K such that delta\_p\_nominal belongs to mdot\_nominal. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mdot_nominal` | `0.1` | `kg/s` | Mass flow of the known point |
| `delta_p_nominal` | `1e4` | `Pa` | Pressure loss of the known point |
| `laminar_fraction` | `0.01` |  | Share of mdot\_nominal below which the loss is linear |

Example: [Two vessels that share their pressure](#two-vessels-that-share-their-pressure)

### `elements.local_restriction`

**Local restriction.** A fixed opening, such as an orifice or a nozzle.

**Assumptions:** the kinetic energy of the jet is lost, and the element holds no liquid. The density is that at the mean pressure.

**Equations:** mdot = Cd \* area \* sqrt(2 \* rho \* dp / (1 - (area/port\_area)^2)), and in proportion to dp below Re\_critical; see \`foundation.fluid.liquid\_orifice\`. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area` | `1e-5` | `m^2` | Area of the opening |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `clogged` | | | Dirt narrows the opening |
| `clogged.share` | `0.2` |  | Area that is left, as a share |

Example: [Water that leaves a vessel at 6 bar in four ways](#water-that-leaves-a-vessel-at-6-bar-in-four-ways)

### `elements.pipe`

**Pipe.** A rigid pipe of constant section with friction and compressible liquid.

**Assumptions:** horizontal pipe, developed flow, rigid walls. Without inertia, the flow follows the pressure at once; with it, pressure waves travel, and more segments resolve them better.

**Equations:** each segment has a volume in its middle, and the flow between two middles follows from the loss of \`foundation.fluid.wall\_friction\`: Darcy and Weisbach with shape\_factor / Re in laminar and Haaland's factor in turbulent flow. Inertia adds length / area \* rate of the mass flow. Mass: stores area \* length \* density.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `length` | `1` | `m` | Length |
| `diameter` | `0.01` | `m` | Hydraulic diameter |
| `area` | `pi*diameter^2/4` | `m` | Area of the flow |
| `roughness` | `15e-6` | `m` | Height of the roughness of the wall |
| `shape_factor` | `64` |  | Friction factor times Reynolds number in laminar flow |
| `Re_laminar` | `2000` |  | Largest Reynolds number of laminar flow |
| `Re_turbulent` | `4000` |  | Smallest Reynolds number of turbulent flow |
| `segments` | `1` |  | Number of segments |
| `inertia` | `false` |  | Whether the liquid resists acceleration |
| `mdot_start` | `0` | `kg/s` | Mass flow at the start (inertia) |
| `p_start` | `101325` | `Pa` | Pressure at the start |

Example: [Oil that flows through a pipe](#oil-that-flows-through-a-pipe)

### `elements.pressure_relief_valve`

**Pressure relief valve.** Opens where the pressure of A above B exceeds a limit.

**Assumptions:** the kinetic energy of the jet is lost, and the element holds no liquid. The density is that at the mean pressure. The valve has no mass and follows the pressure at once.

**Equations:** the area grows from area\_leak at dp\_set to area\_max at dp\_set + dp\_range by the polynomial 3\*s^2 - 2\*s^3; the flow is that of \`local\_restriction\`. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `dp_set` | `5e6` | `Pa` | Pressure of A above B at which it starts to open |
| `dp_range` | `5e5` | `Pa` | Further pressure until it is fully open |
| `area_max` | `1e-4` | `m^2` | Area when fully open |
| `area_leak` | `1e-10` | `m^2` | Area of the leak when closed |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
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

Example: [Water that leaves a vessel at 6 bar in four ways](#water-that-leaves-a-vessel-at-6-bar-in-four-ways)

### `elements.reference`

**Absolute zero of pressure.** Gives sensors a port at 0 Pa, so that they show absolute pressures.

**Assumptions:** none.

**Equations:** p = 0. Mass: takes whatever arrives. Connect it to sensors, not to vessels or pipes.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |

Example: [A small force that makes a large one](#a-small-force-that-makes-a-large-one)

### `elements.reservoir`

**Reservoir.** A supply so large that its pressure stays the same.

**Assumptions:** any amount of liquid can enter or leave.

**Equations:** p = p0. Mass: supplies or takes whatever flows.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `p0` | `101325` | `Pa` | Absolute pressure |

Example: [Oil that flows through a pipe](#oil-that-flows-through-a-pipe)

### `elements.rotational_mechanical_converter`

**Rotational mechanical converter.** A chamber with a vane. Pressure turns R forward against C, and the volume grows as R turns forward. Exchange R and C for a chamber on the other side.

**Assumptions:** no friction and no leak at the vane, which has no inertia. Nothing stops it; use a hard stop. The vane must not use up the volume.

**Equations:** volume = dead\_volume + displacement \* angle; mass flow = rate of density \* volume; t = -(p - p\_environment) \* displacement is the torque from R through the converter to C. Mass: stores volume \* density(p).

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `displacement` | `1e-4` | `m^3/rad` | Volume swept for each radian |
| `dead_volume` | `1e-5` | `m^3` | Volume at an angle of zero |
| `p_environment` | `101325` | `Pa` | Pressure behind the vane |

Example: [A cylinder, a vane and four kinds of sources](#a-cylinder-a-vane-and-four-kinds-of-sources)

### `elements.split_volume`

**Volume of liquid that splits a network.** A rigid vessel full of liquid between two pipes. It separates the parts of a network at its two ports: what one side does reaches the other a time \`delay\_time\` later, so that both can be computed separately, each with its own steps.

**Assumptions:** it is a line in which waves travel, so that it also has a small inertia of the liquid 4\*delay\_time^2\*beta/(volume\*rho). That is the error of this coupler. It grows with the square of \`delay\_time\`, never adds energy, and shows as \`gap\`, the difference between the pressure of one port now and that of the other a time \`delay\_time\` ago. Without the error, both would be equal. If it exceeds \`limit\`, the run stops.

**Equations:** p1 - z\*mdot1 = s1 and delay\_time\*der(s1) = p2(t - delay\_time) + z\*mdot2(t - delay\_time) - s1, and the same with 1 and 2 exchanged, where z = 2\*delay\_time\*beta/(volume\*rho). The lag of s1 is half of the way of a wave, and smooths jumps so that they do not go to and fro. Density rho and bulk modulus beta are those at p\_atm; gas in the liquid is neglected.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `volume` | `1e-3` | `m^3` | Volume |
| `delay_time` | `1` | `us` | Time after which one side feels the other |
| `limit` | `inf` | `Pa` | Largest error that is permitted |
| `p_start` | `101325` | `Pa` | Pressure at the start |

Example: [A vessel that splits a hydraulic circuit](#a-vessel-that-splits-a-hydraulic-circuit)

### `elements.translational_mechanical_converter`

**Translational mechanical converter.** A cylinder with a piston. Pressure pushes R forward against C, and the volume grows as R moves forward. Exchange R and C for a chamber on the other side.

**Assumptions:** no friction and no leak at the piston, which has no mass. Nothing stops it; use a hard stop. The piston must not use up the volume.

**Equations:** volume = dead\_volume + area \* x; mass flow = rate of density \* volume; f = -(p - p\_environment) \* area is the force from R through the converter to C. Mass: stores volume \* density(p).

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area` | `1e-3` | `m^2` | Area of the piston |
| `dead_volume` | `1e-5` | `m^3` | Volume at x = 0 |
| `p_environment` | `101325` | `Pa` | Pressure behind the piston |

Example: [A small force that makes a large one](#a-small-force-that-makes-a-large-one)

### `elements.variable_local_restriction`

**Variable local restriction.** An opening whose area follows a signal, such as a throttle valve.

**Assumptions:** the kinetic energy of the jet is lost, and the element holds no liquid. The density is that at the mean pressure. The signal is held between area\_min and area\_max.

**Equations:** mdot = Cd \* area \* sqrt(2 \* rho \* dp / (1 - (area/port\_area)^2)), and in proportion to dp below Re\_critical; see \`foundation.fluid.liquid\_orifice\`. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `S` | input | `m^2` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area_min` | `1e-10` | `m^2` | Area of the leak when closed |
| `area_max` | `1e-5` | `m^2` | Area when fully open |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `stuck` | | | The valve does not move any more |
| `leaking` | | | Dirt or wear leaves a gap, also if the valve is closed |
| `leaking.gap` | `1e-6` | `m^2` | Area of the gap |
| `clogged` | | | Dirt narrows the opening |
| `clogged.share` | `0.2` |  | Area that is left, as a share |

Example: [Water that leaves a vessel at 6 bar in four ways](#water-that-leaves-a-vessel-at-6-bar-in-four-ways)

## `foundation.isothermal_liquid.sensors`

### `sensors.flow`

**Flow sensor.** Shows the flow from A to B.

**Assumptions:** the sensor causes no loss.

**Equations:** M is the mass flow and V = M / density the volume flow. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `M` | output | `kg/s` |
| `V` | output | `m^3/s` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signals are zero, as with a broken wire |
| `stuck` | | | The signals are as before, whatever happens |
| `biased` | | | M has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `kg/s` | Added to it |

Example: [Oil that flows through a pipe](#oil-that-flows-through-a-pipe)

### `sensors.pressure`

**Pressure sensor.** Shows how far the pressure of A is above that of B.

**Assumptions:** no liquid flows through the sensor.

**Equations:** S = p\_A - p\_B. If B is at a \`foundation.isothermal\_liquid.elements.reference\`, this is the absolute pressure of A. Mass: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `S` | output | `Pa` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `Pa` | Added to it |

Example: [Oil that flows through a pipe](#oil-that-flows-through-a-pipe)

## `foundation.isothermal_liquid.sources`

### `sources.constant_mass_flow`

**Constant mass flow source.** Moves a fixed mass flow from A to B.

**Assumptions:** the source is strong enough for any load and holds no liquid.

**Equations:** mdot = mdot0. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mdot0` | `0.1` | `kg/s` | Mass flow from A to B |

Example: [A vessel that splits a hydraulic circuit](#a-vessel-that-splits-a-hydraulic-circuit)

### `sources.constant_pressure`

**Constant pressure source.** Holds B above A by a fixed pressure.

**Assumptions:** the source is strong enough for any load and holds no liquid.

**Equations:** p\_B - p\_A = p0. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `p0` | `1e5` | `Pa` | Pressure of B above A |

Example: [A cylinder, a vane and four kinds of sources](#a-cylinder-a-vane-and-four-kinds-of-sources)

### `sources.constant_volume_flow`

**Constant volume flow source.** Moves a fixed volume flow from A to B.

**Assumptions:** the source is strong enough for any load and holds no liquid.

**Equations:** mdot = density \* q0, with the density at the mean pressure. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `q0` | `1e-4` | `m^3/s` | Volume flow from A to B |

Example: [Oil that flows through a pipe](#oil-that-flows-through-a-pipe)

### `sources.mass_flow`

**Mass flow source.** Moves a mass flow that follows a signal from A to B.

**Assumptions:** the source is strong enough for any load and holds no liquid.

**Equations:** mdot = S. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `S` | input | `kg/s` |

Example: [A cylinder, a vane and four kinds of sources](#a-cylinder-a-vane-and-four-kinds-of-sources)

### `sources.pressure`

**Pressure source.** Holds B above A by a pressure that follows a signal.

**Assumptions:** the source is strong enough for any load and holds no liquid.

**Equations:** p\_B - p\_A = S. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `S` | input | `Pa` |

Example: [A cylinder, a vane and four kinds of sources](#a-cylinder-a-vane-and-four-kinds-of-sources)

### `sources.volume_flow`

**Volume flow source.** Moves a volume flow that follows a signal from A to B.

**Assumptions:** the source is strong enough for any load and holds no liquid.

**Equations:** mdot = density \* S, with the density at the mean pressure. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `S` | input | `m^3/s` |

Example: [A cylinder, a vane and four kinds of sources](#a-cylinder-a-vane-and-four-kinds-of-sources)

## `foundation.isothermal_liquid.utilities`

### `utilities.properties`

**Isothermal liquid properties.** Sets the liquid of the network that it is connected to. Other networks keep theirs.

**Assumptions:** the temperature is constant, and undissolved gas stays undissolved.

**Equations:** none; see \`foundation.isothermal\_liquid.density\`. Mass: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `rho_L_atm` | `998.21` | `kg/m^3` | Density of the liquid at p\_atm |
| `beta_L_atm` | `2.179e9` | `Pa` | Bulk modulus of the liquid at p\_atm |
| `beta_gain` | `0` |  | Increase of the bulk modulus with pressure |
| `nu_atm` | `1.0034e-6` | `m^2/s` | Kinematic viscosity |
| `air_fraction` | `0` |  | Volume of gas in the whole volume at p\_atm |
| `rho_g_atm` | `1.2` | `kg/m^3` | Density of the gas at p\_atm |
| `polytropic_index` | `1` |  | Polytropic index of the gas |
| `p_atm` | `101325` | `Pa` | Pressure at which the values hold |
| `p_min` | `100` | `Pa` | Lowest pressure of the range |
| `range_check` | `foundation.enum.range_check.error` |  | What happens below p\_min |

Example: [Two vessels that share their pressure](#two-vessels-that-share-their-pressure)

## Examples

### Two vessels that share their pressure

```scape
import foundation.isothermal_liquid.elements.*;

component connected_vessels
% Two vessels that share their pressure
% Both hold water without gas, whose bulk modulus is constant. The density is then
% an exponential function of the pressure, and its mean is kept. The final pressure
% is above the mean of both by their difference squared over eight times the bulk
% modulus.
  components
    high = constant_volume_chamber(p.value = {3, 'bar'});
    low = constant_volume_chamber(p.value = {1, 'bar'});
    pipe = flow_resistance;
    plug = cap;
    water = foundation.isothermal_liquid.utilities.properties;
  end
  connections
    connect(high.A, pipe.A, water.A);
    connect(pipe.B, low.A, plug.A);
  end
end
```

After 1 s, `high.p` is 200002.29 Pa and `low.p` is 200002.29 Pa.

### A small force that makes a large one

```scape
import foundation.isothermal_liquid.elements.*;

component hydraulic_press
% A small force that makes a large one
% A force of 200 N on a piston of 1 cm^2 puts the water 20 bar above the air around.
% A piston of 20 cm^2 presses with 4 kN on a spring.
  components
    hand = foundation.mechanical.sources.constant_force(f0 = {-200, 'N'});
    slow = foundation.mechanical.translational.damper(D = {1000, 'N*s/m'});
    small = translational_mechanical_converter(area = {1, 'cm^2'}, dead_volume = {50, 'ml'});
    hose = flow_resistance;
    large = translational_mechanical_converter(area = {20, 'cm^2'});
    work = foundation.mechanical.translational.spring(spr_rate = {2e6, 'N/m'});
    wall = foundation.mechanical.translational.reference;
    gauge = foundation.isothermal_liquid.sensors.pressure;
    zero = reference;
  end
  connections
    connect(hand.R, slow.R, small.R);
    connect(small.A, hose.A);
    connect(hose.B, large.A, gauge.A);
    connect(gauge.B, zero.A);
    connect(large.R, work.R);
    connect(hand.C, slow.C, small.C, large.C, work.C, wall.V);
  end
end
```

After 5 s, `gauge.S` is 21.013 bar and `work.f` is 4.000 kN and `work.x` is 2.000 mm.

### A pump that turns a motor

```scape
import foundation.isothermal_liquid.elements.*;

component hydrostatic_drive
% A pump that turns a motor
% Pump and motor have the same size. The motor turns a brake that takes 0.5 N*m for
% each radian per second. Leaks make it slower than the pump, and friction makes
% its torque smaller.
  components
    tank = reservoir;
    pump = fixed_displacement_pump;
    line = constant_volume_chamber;
    motor = fixed_displacement_motor;
    engine = foundation.mechanical.sources.constant_angular_velocity(w0 = {1500, 'rpm'});
    brake = foundation.mechanical.rotational.damper(D = {0.5, 'N*m*s/rad'});
    wheel = foundation.mechanical.rotational.inertia(inertia = {0.1, 'kg*m^2'});
    ground = foundation.mechanical.rotational.reference;
  end
  connections
    connect(tank.A, pump.A, motor.B);
    connect(pump.B, line.A, motor.A);
    connect(engine.R, pump.R);
    connect(motor.R, brake.R, wheel.I);
    connect(engine.C, pump.C, motor.C, brake.C, ground.W);
  end
end
```

After 10 s, `line.p` is 154.915 bar and `motor.w` is 132.27 rad/s and `brake.t` is 66.13 N*m and `pump.t` is 81.65 N*m.

### A cylinder, a vane and four kinds of sources

```scape
import foundation.isothermal_liquid.*;

component moved_by_water
% A cylinder, a vane and four kinds of sources
% The cylinder moves by 0.1 l/s over 10 cm^2. The vane turns until 5 bar on 100 ml
% for each radian balance a spring. The other sources move water in a ring.
  components
    tank = elements.reservoir;
    pump = sources.volume_flow;
    flow = foundation.signal.sources.constant(c = {0.1, 'l/s'});
    cylinder = elements.double_acting_cylinder;
    body = foundation.mechanical.translational.mass(v.value = {0.1, 'm/s'});
    frame = foundation.mechanical.translational.reference;
    push = sources.constant_pressure(p0 = {5, 'bar'});
    hose = elements.flow_resistance;
    vane = elements.rotational_mechanical_converter;
    spring = foundation.mechanical.rotational.spring(spr_rate = {100, 'N*m/rad'});
    ground = foundation.mechanical.rotational.reference;
    lift = sources.pressure;
    height = foundation.signal.sources.constant(c = {2, 'bar'});
    vessel = elements.constant_volume_chamber(p.value = {301325, 'Pa'});
    ring = sources.constant_mass_flow(mdot0 = {50, 'g/s'});
    more = sources.mass_flow;
    share = foundation.signal.sources.constant(c = {30, 'g/s'});
    pipe = elements.flow_resistance;
  end
  variables
    total = {0, 'kg/s'};
  end
  equations
    total == ring.mdot + more.mdot;
  end
  connections
    connect(flow.y, pump.S);
    connect(tank.A, pump.A, cylinder.B, push.A);
    connect(pump.B, cylinder.A);
    connect(cylinder.R, body.M);
    connect(cylinder.C, frame.V);
    connect(push.B, hose.A);
    connect(hose.B, vane.A);
    connect(vane.R, spring.R);
    connect(vane.C, spring.C, ground.W);
    connect(height.y, lift.S);
    connect(tank.A, lift.A);
    connect(lift.B, vessel.A, ring.A, more.A, pipe.B);
    connect(ring.B, more.B, pipe.A);
    connect(share.y, more.S);
  end
end
```

After 1 s, `cylinder.ends.x` is 100.00 mm and `vane.angle` is 0.500 rad and `total` is 80.0 g/s and `lift.dp` is -2.00 bar.

### Oil that flows through a pipe

```scape
import foundation.isothermal_liquid.*;

component oil_in_a_pipe
% Oil that flows through a pipe
% The flow is laminar, with a Reynolds number of 692, so Hagen and Poiseuille's law
% gives the loss: 128 * viscosity * length * volume flow / (pi * diameter^4).
  components
    oil = utilities.properties(rho_L_atm = {870, 'kg/m^3'}, beta_L_atm = {1.5e9, 'Pa'}, nu_atm = {46, 'mm^2/s'});
    tank = elements.reservoir;
    pump = sources.constant_volume_flow(q0 = {0.5, 'l/s'});
    line = elements.pipe(length = {10, 'm'}, diameter = {20, 'mm'}, segments = 4);
    meter = sensors.flow;
    gauge = sensors.pressure;
  end
  connections
    connect(tank.A, pump.A, meter.B, gauge.B, oil.A);
    connect(pump.B, line.A, gauge.A);
    connect(line.B, meter.A);
  end
end
```

After 1 s, `gauge.S` is 0.5096 bar and `meter.M` is 0.4350 kg/s and `meter.V` is 0.500 l/s.

### A vessel that splits a hydraulic circuit

```scape
import foundation.isothermal_liquid.*;

component split_circuit
    % A vessel that splits a hydraulic circuit
    % The parts on both sides of the vessel can also be computed apart:
    % `rustscape run --split --interval 1e-3`. At the end the pump drives its whole flow through the
    % outlet, which loses 0.1 bar at this flow.
        % Run: 1 s
    % Expect: gauge.S = 0.1000 bar
    components
        oil = utilities.properties;
        tank = elements.reservoir;
        pump = sources.constant_mass_flow(mdot0 = {0.1, 'kg/s'});
        inlet = elements.constant_volume_chamber(volume = {1, 'l'});
        way = elements.flow_resistance;
        vessel = elements.split_volume(volume = {5, 'l'}, delay_time = {20, 'us'});
        outlet = elements.flow_resistance;
        drain = elements.reservoir;
        gauge = sensors.pressure;
    end
    connections
        connect(tank.A, pump.A, oil.A);
        connect(pump.B, inlet.A, way.A);
        connect(way.B, vessel.A);
        connect(vessel.B, outlet.A, gauge.A);
        connect(outlet.B, gauge.B, drain.A);
    end
end
```

After 1 s, `gauge.S` is 0.1000 bar.

### Water that leaves a vessel at 6 bar in four ways

```scape
import foundation.isothermal_liquid.elements.*;

component water_through_valves
% Water that leaves a vessel at 6 bar in four ways
% A hole of 10 mm^2, a throttle that is opened to 25 mm^2, a check valve that is
% fully open, and a relief valve that has opened by less than a half. Each flow is
% 0.64 * area * sqrt(2 * density * pressure difference), apart from a small effect
% of the speed in the pipe.
  components
    level = foundation.signal.sources.constant(c = {6, 'bar'});
    opening = foundation.signal.sources.constant(c = {25, 'mm^2'});
    supply = controlled_reservoir;
    drain = reservoir;
    hole = local_restriction;
    throttle = variable_local_restriction(area_max = {1, 'cm^2'});
    check = check_valve;
    relief = pressure_relief_valve(dp_set = {4, 'bar'}, dp_range = {2, 'bar'});
  end
  connections
    connect(level.y, supply.P);
    connect(opening.y, throttle.S);
    connect(supply.A, hole.A, throttle.A, check.A, relief.A);
    connect(drain.A, hole.B, throttle.B, check.B, relief.B);
  end
end
```

After 1 s, `hole.mdot` is 0.20196 kg/s and `throttle.mdot` is 0.50503 kg/s and `check.mdot` is 2.0297 kg/s and `relief.mdot` is 0.9909 kg/s.
