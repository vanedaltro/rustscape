# Energy

Solar cells and the sun, converters that find the point of most power, fuel cells and electrolysers, supercapacitors, a wind rotor, a generator set, and a house that joins them over a day. Most parameters are the numbers of a data sheet.

```toml
[dependencies]
energy = { version = "0.1", path = "../energy" }
```

The package needs the packages `electrical`, `battery` and `driveline`, which it takes its machines, networks, cells and engine from.

## Which part to take

| You want to | Take |
|---|---|
| Turn light into power | [module](../energy.solar.md#module) for modules in the same light, [array](../energy.solar.md#array) where shadows differ, [cell](../energy.solar.md#cell) for one or two diodes without bypass diodes |
| Know where the sun is and how much light arrives | [position](../energy.sun.md#position), [clear_sky](../energy.sun.md#clear_sky), [tilted_plane](../energy.sun.md#tilted_plane) |
| Know how warm the cells are | [nominal_temperature](../energy.solar.md#nominal_temperature), or `thermal_port = true` with the thermal parts of the library |
| Charge a battery with the most power | [solar_converter](../energy.converters.md#solar_converter), made of [perturb_observe](../energy.converters.md#perturb_observe) and [voltage_stage](../energy.converters.md#voltage_stage) |
| Supply or load a three-phase grid | [inverter](../energy.converters.md#inverter), [variable_load](../energy.converters.md#variable_load), [electricity_meter](../energy.systems.md#electricity_meter) |
| Use or make hydrogen | [fuel_cell](../energy.hydrogen.md#fuel_cell), [electrolyser](../energy.hydrogen.md#electrolyser), with [hydrogen_gas](../energy.hydrogen.md#hydrogen_gas) and [oxygen_gas](../energy.hydrogen.md#oxygen_gas) in the networks of the gases |
| Store energy for seconds | [supercapacitor](../energy.storage.md#supercapacitor); for hours, the cells of the package `battery` |
| Take power from the wind | [turbine](../energy.wind.md#turbine) with [pitch_control](../energy.wind.md#pitch_control) and a machine of the package `electrical` |
| Run without a grid | [generator_set](../energy.generators.md#generator_set), or its [governor](../energy.generators.md#governor) and [voltage_control](../energy.generators.md#voltage_control) with your own machine |
| Look at a whole house | [house](../energy.systems.md#house) with its [house_control](../energy.systems.md#house_control) |

## A house over a day

The example `house_day` puts a house on a grid. Its waves have 50 Hz, so a day needs amplitudes instead:

```sh
rustscape run examples/house_day.scape --set home.hour=0 --phasor "50 Hz" --stop "24 hr"
```

On 21 June, 12 modules give 22.4 kWh behind the converter. The house uses 11.1 kWh of them, 8.9 kWh go to the grid, and the battery ends with 56 % instead of 40 %. The run warns that some products use the mean of something that may pulsate with twice the frequency. That is so in unbalanced phases only, and the phases of the house are balanced.

The generator set has a rotor that turns with the network. Name its angle: `--phasor "50 Hz" --rotating set.machine.theta`.

## Conventions

- Current counts from `p` to `n`, as in the library. It is negative in a cell or module that gives power away, and positive in an electrolyser and in a supercapacitor that is being charged. The output `power` is positive when a part gives power.
- `series` and `parallel` make one part stand for many equal ones and cost no time.
- `I_ph`, `R_s`, `R_sh` and the other values of the diodes belong to one cell, also in a module.
- Hours are universal time, and angles of direction count from north over east.
- The solar parts need their temperature at the input `T`, or a connection to the port `H`.
- Defaults are typical values and not those of a product.

## Numbers from data sheets

```matlab
parameters (Access = protected)
  [I_ph, I_01, n_1, R_s, R_sh] = energy.data_sheets.solar_module({38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, ...
      {4.5, 'mA/K'}, {-118, 'mV/K'}, 60);
  [k_0, k_1, k_2] = energy.data_sheets.converter_losses([0.1, 0.5, 1], [0.92, 0.965, 0.96]);
end
```

There are functions for modules with [one](../energy.data_sheets.md#solar_module) and [two diodes](../energy.data_sheets.md#solar_module_two_diodes), the [losses of a converter](../energy.data_sheets.md#converter_losses), a [fuel cell](../energy.data_sheets.md#fuel_cell) and an [electrolyser](../energy.data_sheets.md#electrolyser) from three points of the curve, a [supercapacitor](../energy.data_sheets.md#supercapacitor) and a [wind turbine](../energy.data_sheets.md#wind_turbine). Numbers that contradict each other are refused with their names, such as a wind turbine that takes more than 16/27 of the power of the wind.

## Traps

- A real shadow on one cell counts for its whole group of cells with one bypass diode.
- Under partial shade there are several maxima, and the search stays at the one it finds first. With `T_sweep` above 0 s, [solar_converter](../energy.converters.md#solar_converter) goes through its whole range every so often and continues from the best of its `points`; meanwhile it takes less power.
- The search needs a module that has settled before its next step. Choose `T` longer than the time constants around the module.
- A solar converter alone does not stop when the battery is full. With `limited = true` it takes no more than its input `P_max`. The house uses that: it sends to the grid what the inverter can take, and holds back the rest once the battery is full. When the battery is empty, the grid also supplies the standby power of the converters.
- The converters cannot start into an empty output, and say so. Begin with a charged battery or supercapacitor.
- The inverter follows a grid. It cannot run alone, also not beside a generator set that has stopped.
- Without a gas of its own, a network contains air. Connect `hydrogen_gas` to that of `H2`, and `oxygen_gas` to that of `O2` unless it is air. The two networks may hold different gases.
- A wind rotor does not start from rest. Give its shaft a speed.
- For a generator set of another size, scale `torque_map` too.

## How it was checked

The tests in `crates/rustscape/tests/pack_energy` compare the position of the sun, the light of a clear sky, the light on a tilted plane and the curves of a module with the program pvlib, and the position also with the example in the paper of Reda and Andreas. Shaded modules and strings agree with a separate solution of all diodes. The voltages, gases and heat of the hydrogen cells follow from their equations and the law of Faraday, the pressure in a tank from the law of perfect gases, and the supercapacitor agrees with a separate integration. The wind rotor has the curve of the paper it comes from, and the generator set uses the fuel that its torque and losses demand. The energy that the house gets from the sun over a day is within half a per cent of what pvlib finds for modules that are always at their best point. No part was compared with a measurement of a real one.

## What is missing

Breakdown of shaded cells, the colour of the light, dawn, snow and dirt, the time in which a module becomes warm in the house, an excess of air in fuel cells, their humidity and flooding, the charge of their surfaces, the pumps and coolers around the stacks, ageing, the start of a wind rotor and of an engine, gusts within the rotor, a search for the highest of several maxima, and the heat of the engine.
