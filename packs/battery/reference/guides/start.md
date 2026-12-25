# Batteries

Cells, modules and packs that show voltage, charge, temperature and wear.

```toml
[dependencies]
battery = { version = "0.1", path = "../battery" }
```

## Conventions

- A positive current enters at `p` and charges the battery.
- The state of charge is 1 when a cell is full. It refers to the capacity that is left.
- Capacities are written in `A*hr`, as in `{5, 'A*hr'}`.
- Defaults are typical values and not those of a product.

## Which part to take

| For | Take |
|---|---|
| One cell, or a battery whose cells are all alike | [`cell`](../battery.cells.md#cell), with `series` and `parallel` |
| Cells that differ, heat between them, balancing | [`module`](../battery.packs.md#module) |
| Several modules on cooled plates | [`pack`](../battery.packs.md#pack) |
| Charging and discharging as in a laboratory | [`cycler`](../battery.testing.md#cycler) |

## Parameters from a datasheet

A datasheet has the capacity, the highest and the lowest voltage, and curves of the voltage for several currents. The curve for the smallest current, plus the current times the resistance, is `ocv`. The difference between two curves at the same charge, divided by the difference of the currents, is the resistance `R0 + R1 + R2`. How it is divided, and `C1` and `C2`, can be read from the voltage after a step of the current: `R0` acts at once, `R1*C1` is typically some ten seconds, and `R2*C2` some minutes. If the datasheet has no curves for other temperatures, note that the resistance of most cells doubles or triples between 25 and -10 degC.

## How it was checked

The tests in `crates/rustscape/tests/pack_battery` use closed forms for voltage, heat and wear. Charge and energy are balanced over 100 cycles.

They also compare a cell with measured discharges of three cells. The parameters come from one cell, and the discharges of the two others are predicted. The data are those of C.-H. Chen et al., J. Electrochem. Soc. 167, 080534 (2020), [published](https://doi.org/10.5281/zenodo.4032561) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The mean error of the voltage is between 7 and 15 mV in the seven predicted discharges with C/2, 1C and 1.5C, and the charge down to 2.5 V is right within 0.7 %. The temperature at the end is up to 6 K too low; the measured cells differ by as much among themselves. This says nothing about other temperatures of the surroundings, charging or old cells, for which these data have no discharges.

## What is missing

Hysteresis of the voltage, temperature differences within a cell, damage from cold charging, wear that depends on the depth of the cycles or the current, and thermal runaway.
