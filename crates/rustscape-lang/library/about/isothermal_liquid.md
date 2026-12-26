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
