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
