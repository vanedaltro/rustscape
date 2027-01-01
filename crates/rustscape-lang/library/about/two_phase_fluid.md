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
