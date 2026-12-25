<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# energy 0.1.0

Solar cells, fuel cells, electrolysers, supercapacitors, wind turbines and generator sets, up to the supply of a house

Licence: MIT

Uses: battery 0.1.0, driveline 0.1.0, electrical 0.1.0

## Guides

- [Energy](guides/start.md)

## [energy.converters](energy.converters.md)

| Name | Meaning |
| --- | --- |
| [`inverter`](energy.converters.md#inverter) | Inverter that supplies a three-phase grid |
| [`loss`](energy.converters.md#loss) | Loss of a converter that gives away the power P\_out |
| [`perturb_observe`](energy.converters.md#perturb_observe) | Tracking of the point of most power |
| [`solar_converter`](energy.converters.md#solar_converter) | Solar converter with tracking of the point of most power |
| [`variable_load`](energy.converters.md#variable_load) | Three-phase load that follows a signal |
| [`voltage_stage`](energy.converters.md#voltage_stage) | Direct-voltage converter that holds its input voltage |

## [energy.data\_sheets](energy.data_sheets.md)

| Name | Meaning |
| --- | --- |
| [`converter_losses`](energy.data_sheets.md#converter_losses) | Losses of a converter from three points of its efficiency |
| [`electrolyser`](energy.data_sheets.md#electrolyser) | Electrolyser from three points of its curve |
| [`fuel_cell`](energy.data_sheets.md#fuel_cell) | Fuel cell from three points of its curve |
| [`solar_module`](energy.data_sheets.md#solar_module) | Solar module with one diode from the numbers of its data sheet |
| [`solar_module_two_diodes`](energy.data_sheets.md#solar_module_two_diodes) | Solar module with two diodes from the numbers of its data sheet |
| [`straight_and_log`](energy.data_sheets.md#straight_and_log) | Curve y = a log(x) + b + r x through three points |
| [`supercapacitor`](energy.data_sheets.md#supercapacitor) | Supercapacitor from the numbers of its data sheet |
| [`wind_turbine`](energy.data_sheets.md#wind_turbine) | Wind rotor from the numbers of a data sheet |

## [energy.generators](energy.generators.md)

| Name | Meaning |
| --- | --- |
| [`generator_set`](energy.generators.md#generator_set) | Generator set |
| [`governor`](energy.generators.md#governor) | Governor of an engine |
| [`voltage_control`](energy.generators.md#voltage_control) | Voltage control of a generator |

## [energy.hydrogen](energy.hydrogen.md)

| Name | Meaning |
| --- | --- |
| [`electrolyser`](energy.hydrogen.md#electrolyser) | Electrolyser |
| [`fuel_cell`](energy.hydrogen.md#fuel_cell) | Fuel cell |
| [`hydrogen_gas`](energy.hydrogen.md#hydrogen_gas) | Hydrogen |
| [`limited`](energy.hydrogen.md#limited) | The function 1 - exp(-x), which goes on as a straight line above 25 |
| [`oxygen_gas`](energy.hydrogen.md#oxygen_gas) | Oxygen |

## [energy.solar](energy.solar.md)

| Name | Meaning |
| --- | --- |
| [`array`](energy.solar.md#array) | Solar array |
| [`cell`](energy.solar.md#cell) | Solar cell |
| [`growth`](energy.solar.md#growth) | Exponential function that goes on as a straight line above 80 |
| [`module`](energy.solar.md#module) | Solar module |
| [`nominal_temperature`](energy.solar.md#nominal_temperature) | Temperature of solar cells in the open air |

## [energy.storage](energy.storage.md)

| Name | Meaning |
| --- | --- |
| [`supercapacitor`](energy.storage.md#supercapacitor) | Supercapacitor |

## [energy.sun](energy.sun.md)

| Name | Meaning |
| --- | --- |
| [`clear_sky`](energy.sun.md#clear_sky) | Light of the sky |
| [`days_since_2000`](energy.sun.md#days_since_2000) | Days since noon of 1 January 2000 |
| [`position`](energy.sun.md#position) | Position of the sun |
| [`tilted_plane`](energy.sun.md#tilted_plane) | Light on a tilted plane |

## [energy.systems](energy.systems.md)

| Name | Meaning |
| --- | --- |
| [`electricity_meter`](energy.systems.md#electricity_meter) | Electricity meter |
| [`house`](energy.systems.md#house) | House with solar modules, a battery and a connection to the grid |
| [`house_control`](energy.systems.md#house_control) | Control of a house with solar modules and a battery |

## [energy.wind](energy.wind.md)

| Name | Meaning |
| --- | --- |
| [`pitch_control`](energy.wind.md#pitch_control) | Control of the pitch of a wind rotor |
| [`power_coefficient`](energy.wind.md#power_coefficient) | Power coefficient of a wind rotor |
| [`turbine`](energy.wind.md#turbine) | Wind rotor |

## [Examples](examples.md)

- [Tracking of the point of most power](examples.md#tracking-of-the-point-of-most-power)
- [Fuel cell from three points of its curve](examples.md#fuel-cell-from-three-points-of-its-curve)
- [Generator set whose load doubles](examples.md#generator-set-whose-load-doubles)
- [House with solar modules and a battery](examples.md#house-with-solar-modules-and-a-battery)
- [Electrolyser that fills a tank](examples.md#electrolyser-that-fills-a-tank)
- [Sun and light on a roof](examples.md#sun-and-light-on-a-roof)
- [Solar module at its point of most power](examples.md#solar-module-at-its-point-of-most-power)
- [Parts from the numbers of data sheets](examples.md#parts-from-the-numbers-of-data-sheets)
- [Solar array with a shadow](examples.md#solar-array-with-a-shadow)
- [Small wind turbine from its data sheet](examples.md#small-wind-turbine-from-its-data-sheet)
- [Supercapacitor after a quick charge](examples.md#supercapacitor-after-a-quick-charge)
