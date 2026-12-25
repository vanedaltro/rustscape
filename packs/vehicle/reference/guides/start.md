# Electric vehicles

A car from the battery to the road, with a driver who follows a drive cycle. This package is built from the packages `battery`, `electrical` and `driveline`, and shows how such parts are joined.

```toml
[dependencies]
vehicle = { version = "0.1", path = "../vehicle" }
```

`rustscape package install` also installs the other three.

## Drive a cycle

`urban_cycle` is an example of the package. It ends after 50 s, but a run can go on until the end of the cycle:

```sh
rustscape run packs/vehicle/examples/urban_cycle.scape --stop "1369 s" --rtol 1e-4 --atol 1e-7 --interval "1 s" --record "car.*" -o city.csv
```

This takes about 10 s. The car covers 12.0 km and uses 1.28 kW*hr, which is 107 W*hr/km at the terminals of the battery.

## The parts

| Part | Does |
|---|---|
| [`electric_car`](../vehicle.cars.md#electric_car) | The whole car; its input is the speed wanted |
| [`urban`](../vehicle.cycles.md#urban) | The urban cycle of the US EPA |
| [`driver`](../vehicle.control.md#driver) | Turns the difference of the speeds into a force |
| [`brake_blending`](../vehicle.control.md#brake_blending) | Divides braking between machine and disk brakes |
| [`current_reference`](../vehicle.control.md#current_reference), [`current_controller`](../vehicle.control.md#current_controller) | Find and control the currents in the frame of the rotor |
| [`traction_drive`](../vehicle.drives.md#traction_drive) | Inverter, machine, control and their heat |
| [`battery_pack`](../vehicle.storage.md#battery_pack) | Equal cells on a cooled plate |

For another cycle, connect a `foundation.signal.sources.time_table` to `wanted`, as the example `braking` does.

## How closely the drive is modelled

| `model` | Shows | Use it for |
|---|---|---|
| `turns` | Averages over a turn of the field | Whole journeys |
| `phases` | Three sine waves | Seconds |
| `pulses` | Every pulse of the inverter | Milliseconds |

`phases` and `pulses` take the inverter and the machine of the package `electrical`. At the highest speed of the cycle, the field turns 470 times in a second, so a cycle with sine waves would need hundreds of millions of steps. `turns` therefore has [an inverter](../vehicle.drives.md#averaged_inverter) and [a machine](../vehicle.drives.md#magnet_machine) of its own, which are joined in the frame of the rotor. They have the same equations and tables, without the angle.

## Where the energy goes

On the urban cycle, with the defaults:

| | Share of the energy at the terminals |
|---|---|
| Tyres | 44 % |
| Air | 22 % |
| Gears | 10 % |
| Everything besides the drive, 300 W | 9 % |
| Inverter | 9 % |
| Machine | 6 % |
| Disk brakes | 0.3 % |

The tyres include their slip. The battery and its cables lose another 64 kJ, or 1.4 %, before the terminals. `rustscape run --energy` shows a similar table for any run, but takes several times as long. It has the losses of gears, tyres, brakes and inverter; body, machine and cells both store and lose energy, and what it cannot tell apart there is in its column `unresolved`.

## How it was checked

The tests in `crates/rustscape/tests/pack_vehicle` drive the whole cycle.

- The speed stays within the range that 40 CFR 1066.425 permits: 2 mph above and below what the cycle has within one second. The driver looks at the present speed only and still keeps a distance of 0.6 m/s from the limits.
- The chemical energy from the cells equals the work at the wheels, all losses and what is stored, within 0.01 %. The same holds for the way from the wheels to the road, and for the heat in the parts and the coolant.
- A separate calculation goes backwards from the speed: forces, torque, the smallest currents, losses, battery. Its consumption is 0.5 % lower, and no loss differs by more than 5 %.
- Averages, sine waves and pulses use the same energy within 2 %.

This compares calculations with each other. No real car was measured, and the defaults are typical values and not those of a product.

## What is missing

A battery management: cells that are full, empty or cold are charged and discharged like all others, and only warn when they leave the range of their voltage. Losses in the iron of the machine, magnets and windings whose values change with temperature, a heat pump or air conditioning, heat that warms the coolant itself, slip control, steering, and hills other than those given by the input `slope`.
