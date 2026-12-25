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
