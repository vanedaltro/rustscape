<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# piping 0.1.0

Pumps, fans, valves, pipes, tanks and heating circuits for water and air

Licence: MIT

## Guides

- [Piping and heating](guides/start.md)

## [piping.air](piping.air.md)

| Name | Meaning |
| --- | --- |
| [`damper`](piping.air.md#damper) | Damper |
| [`duct`](piping.air.md#duct) | Rectangular duct |
| [`fan`](piping.air.md#fan) | Fan |
| [`fitting`](piping.air.md#fitting) | Fitting of a duct with a loss coefficient |
| [`safety_valve`](piping.air.md#safety_valve) | Safety valve for gases |

## [piping.data\_sheets](piping.data_sheets.md)

| Name | Meaning |
| --- | --- |
| [`bend_loss`](piping.data_sheets.md#bend_loss) | Loss coefficient of a smooth round bend |
| [`expansion_vessel`](piping.data_sheets.md#expansion_vessel) | Size of an expansion vessel |
| [`floor_resistance`](piping.data_sheets.md#floor_resistance) | Resistance between pipe and screed of a heated floor from its data sheet |
| [`kv_from_flow`](piping.data_sheets.md#kv_from_flow) | Flow coefficient of a valve from one flow |
| [`power_curve`](piping.data_sheets.md#power_curve) | Power of a pump or fan from points |
| [`pump_curve`](piping.data_sheets.md#pump_curve) | Curve of a pump or fan from points |
| [`radiator`](piping.data_sheets.md#radiator) | Heat flow and exponent of a radiator from two points |
| [`wave_speed`](piping.data_sheets.md#wave_speed) | Speed of pressure waves in a pipe |

## [piping.fittings](piping.fittings.md)

| Name | Meaning |
| --- | --- |
| [`bend`](piping.fittings.md#bend) | Bend |
| [`elevation`](piping.fittings.md#elevation) | Difference in height |
| [`fitting`](piping.fittings.md#fitting) | Fitting with a loss coefficient |
| [`loss`](piping.fittings.md#loss) | Pressure loss of a fitting from its loss coefficient |
| [`sudden_change`](piping.fittings.md#sudden_change) | Sudden change of area |
| [`tee`](piping.fittings.md#tee) | Tee |
| [`tee_losses`](piping.fittings.md#tee_losses) | Losses in a tee, in units of 1/(2 rho area^2) with the area of the run |

## [piping.heating](piping.heating.md)

| Name | Meaning |
| --- | --- |
| [`boiler`](piping.heating.md#boiler) | Boiler |
| [`floor_heating`](piping.heating.md#floor_heating) | Floor heating |
| [`heating_curve`](piping.heating.md#heating_curve) | Heating curve |
| [`radiator`](piping.heating.md#radiator) | Radiator |
| [`room`](piping.heating.md#room) | Heated room |
| [`solar_collector`](piping.heating.md#solar_collector) | Solar collector for heat |

## [piping.pipes](piping.pipes.md)

| Name | Meaning |
| --- | --- |
| [`buried_pipe`](piping.pipes.md#buried_pipe) | Buried pipe |
| [`insulated_pipe`](piping.pipes.md#insulated_pipe) | Insulated pipe |
| [`wave_pipe`](piping.pipes.md#wave_pipe) | Long pipe with pressure waves |

## [piping.pumps](piping.pumps.md)

| Name | Meaning |
| --- | --- |
| [`centrifugal_pump`](piping.pumps.md#centrifugal_pump) | Centrifugal pump |
| [`circulator`](piping.pumps.md#circulator) | Circulator |
| [`circulator_mode`](piping.pumps.md#circulator_mode) | What a circulator keeps |
| [`impeller`](piping.pumps.md#impeller) | Rise and torque of an impeller at any speed and flow |
| [`jet_pump`](piping.pumps.md#jet_pump) | Jet pump |

## [piping.storage](piping.storage.md)

| Name | Meaning |
| --- | --- |
| [`buffer_tank`](piping.storage.md#buffer_tank) | Buffer tank with layers |
| [`closed_tank`](piping.storage.md#closed_tank) | Closed tank with a cushion of gas |
| [`expansion_vessel`](piping.storage.md#expansion_vessel) | Expansion vessel |
| [`open_tank`](piping.storage.md#open_tank) | Open tank |

## [piping.systems](piping.systems.md)

| Name | Meaning |
| --- | --- |
| [`heating_circuit`](piping.systems.md#heating_circuit) | Heating of a flat over a day |

## [piping.valves](piping.valves.md)

| Name | Meaning |
| --- | --- |
| [`balancing_valve`](piping.valves.md#balancing_valve) | Balancing valve |
| [`characteristic`](piping.valves.md#characteristic) | How the flow coefficient of a valve follows its opening |
| [`control_valve`](piping.valves.md#control_valve) | Control valve |
| [`flow_limiter`](piping.valves.md#flow_limiter) | Automatic flow limiter |
| [`inherent`](piping.valves.md#inherent) | Flow coefficient of a valve as a share of the largest, from its opening |
| [`kv_flow`](piping.valves.md#kv_flow) | Mass flow of a liquid through a valve from its flow coefficient |
| [`kv_loss`](piping.valves.md#kv_loss) | Pressure difference of a liquid at a valve from its flow coefficient |
| [`mixing_valve`](piping.valves.md#mixing_valve) | Mixing valve with three ways |
| [`safety_valve`](piping.valves.md#safety_valve) | Safety valve for liquids |
| [`shut_off_kind`](piping.valves.md#shut_off_kind) | How a shut-off valve closes |
| [`shut_off_share`](piping.valves.md#shut_off_share) | Flow that a partly open shut-off valve lets pass, as a share |
| [`shut_off_valve`](piping.valves.md#shut_off_valve) | Gate, ball or butterfly valve |
| [`thermostatic_valve`](piping.valves.md#thermostatic_valve) | Thermostatic valve |

## [Examples](examples.md)

- [Balance the branches of a circuit](examples.md#balance-the-branches-of-a-circuit)
- [Hot water boils in a valve](examples.md#hot-water-boils-in-a-valve)
- [A flat over a winter day](examples.md#a-flat-over-a-winter-day)
- [Jet pump lifts water](examples.md#jet-pump-lifts-water)
- [Pump and pipe](examples.md#pump-and-pipe)
- [Parts from the numbers of data sheets](examples.md#parts-from-the-numbers-of-data-sheets)
- [Radiator with a thermostatic valve](examples.md#radiator-with-a-thermostatic-valve)
- [Safety valve of a heated vessel](examples.md#safety-valve-of-a-heated-vessel)
- [Solar heat for a store](examples.md#solar-heat-for-a-store)
- [A tank runs empty](examples.md#a-tank-runs-empty)
- [Two pumps in series and in parallel](examples.md#two-pumps-in-series-and-in-parallel)
- [Fan, duct and damper](examples.md#fan-duct-and-damper)
- [Water hammer](examples.md#water-hammer)
