# Isothermal liquid parts

Liquids whose temperature does not matter, as in hydraulics.

- Pressures are absolute, and flows are mass flows. A flow is positive from `A` to `B`.
- Every network needs something that stores liquid, such as a chamber, because a liquid has no reference pressure of its own.
- A network contains water at 20 degC unless `utilities.properties` is connected to it.
- Pressure times mass flow is not a power, so energy accounts leave these ports out. `FluidMeter` accounts for the mass.
