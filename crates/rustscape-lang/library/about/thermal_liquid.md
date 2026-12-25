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
