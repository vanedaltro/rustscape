# Electric propulsion

Electric drives for aircraft: battery, speed controller, brushless motor and propeller, in air whose density depends on the height. The package is built from the packages `battery`, `driveline`, `electrical`, `electronics` and `vehicle`.

```toml
[dependencies]
propulsion = { version = "0.1", path = "../propulsion" }
```

`rustscape package install` also installs the others.

## Run a drive

`drive_at_constant_throttle` has one of each part. Four cells feed a motor of 60 g, which turns a propeller of 10 inches with 60 % throttle:

```sh
rustscape run packs/propulsion/examples/drive_at_constant_throttle.scape --stop "1 s" --interval "10 ms" -o drive.csv
```

After a second the motor turns at 725 rad/s and the propeller pushes with 7.47 N. The battery gives 6.83 A.

The motor can be filled with the numbers of a data sheet: speed for each volt, resistance, current without load, largest current, number of magnets and mass. The example `motor_warms_up` shows how [`data_sheet`](../propulsion.motors.md#data_sheet) does this. Give the controller the same `K_v`, `pole_pairs`, `R_line` and `L_line`, because its limits use them.

## The parts

| Part | Does |
|---|---|
| [`polymer_pack`](../propulsion.batteries.md#polymer_pack), [`polymer_cell`](../propulsion.batteries.md#polymer_cell) | Lithium polymer cells for high currents, all equal |
| [`separate_cells`](../propulsion.batteries.md#separate_cells) | A pack whose cells differ |
| [`speed_controller`](../propulsion.controllers.md#speed_controller) | Feeds a motor with six steps, with limits, braking and losses |
| [`sine_drive`](../propulsion.controllers.md#sine_drive) | The same with sine waves, and its motor |
| [`brushless`](../propulsion.motors.md#brushless) | Motor with losses in winding, iron and bearings, and two temperatures |
| [`data_sheet`](../propulsion.motors.md#data_sheet) | Finds the parameters of the motor |
| [`propeller`](../propulsion.air.md#propeller) | Thrust and torque from curves, which can also depend on the speed of the tips |
| [`atmosphere`](../propulsion.air.md#atmosphere) | The standard atmosphere, with an offset of the temperature |

`H` is the air that cools a part. `T_most` and `I_most` are the largest temperature and current of each part. All losses are outputs in watts.

## How closely the drive is modelled

| Controller `model` | Motor `model` | Shows | Use it for |
|---|---|---|---|
| `averages` | `turns` | Averages over a turn of the field | Whole flights |
| `commutation` | `windings` | The current of each winding | Tenths of a second |
| `pulses` | `windings` | Every pulse | Hundredths of a second |

Both must fit. A controller with averages stops the run if the motor has windings, and the other two warn if it has only averages. `sine_drive` contains its motor and needs only one choice.

With six steps, commutation differs from averages by less than 0.3 % in the thrust and in the power of the battery, at throttles from 0.4 to 1. Pulses differ by less than 2.5 % in the thrust and 2 % in the power at the throttles that were compared, 0.3, 0.6 and 0.7. With sine waves the differences are less than 0.2 % and 1 % at the throttles 0.3 and 0.7, and with pulses less than 2 % and 2.5 % at full throttle.

With `commutation` and `pulses`, put some tenths of a microhenry between battery and controller, as the example does. Without it, the pulses drive current back into the battery.

## Where the energy goes

In the example, 50 ms after the start and with light blades:

| | Averages | Commutation | Pulses |
|---|---|---|---|
| Power at the terminals of the battery | 112.2 W | 112.0 W | 110.3 W |
| Air | 90.0 W | 89.8 W | 87.0 W |
| Winding | 15.6 W | 15.7 W | 15.8 W |
| Iron | 3.5 W | 3.5 W | 3.5 W |
| Switches while they conduct | 1.6 W | 1.6 W | 1.6 W |
| Edges and dead time | 0.7 W | 0.7 W | 0.7 W |
| Capacitor of the controller | 0 | 0.1 W | 0.9 W |
| Bearings | 0.6 W | 0.6 W | 0.6 W |
| Wires | 0.1 W | 0.2 W | 0.2 W |

The cells and their leads lose another 0.4 W to 0.5 W before the terminals.

## How it was checked

The tests in `crates/rustscape/tests/pack_propulsion` compare the parts with closed forms and with calculations of their own.

- **Motor:** without load, speed and current are those of the data sheet within 0.01 %, and within 0.5 % with three windings. The steady temperature at a constant current is that of the closed form within 0.01 %.
- **Averages of six steps:** the change from one winding to the next is compared with a separate integration of the currents within a step. At constant speeds and 14 A to 44 A, torque and current of the supply differ by less than 1 %. While braking with 3 A to 20 A they differ by less than 1.5 %.
- **Limits:** after a jump of the throttle from rest, the largest mean current over any 5 ms stays 1 % below the limit, in all depths. It also holds while the motor brakes, turns backward, or is hot.
- **End of the throttle:** in flights with averages, the throttle falls to zero with blades of several weights, ramps and starts, and the run goes on to a standstill.
- **Battery:** voltage, heat, charge and temperatures of equal and unequal cells follow closed forms. The charge that is left is compared with the time until a cell reaches its lowest voltage.
- **Air:** the atmosphere agrees with the printed table of the U.S. Standard Atmosphere 1976 to its last digit, apart from one rounding at 15,000 m. Thrust at 3000 m and at sea level has the ratio of the densities in that table, within 0.01 %.
- **Whole drive:** the energy from the cells equals the work in the air, all losses and what is stored, within 0.01 % in the three depths. In a flight of one hour at 7 N, with averages, less than 1 J of 245 kJ is missing after the terminals. The current rises while the voltage falls. At 13.2 V, after 39 minutes, the controller begins to take power away.

**No whole drive was compared with a measurement, and no single part either.** All of this compares calculations with each other. The defaults are typical values of our own and belong to no product.

## What is missing

- Losses in the iron that grow with the current, magnets that become weaker when they are hot, and inductance that falls at high currents.
- A start without sensors, and changing the windings early.
- The resistance of a closed switch does not change with its temperature.
- Cells have no hysteresis. They neither switch off nor are damaged, and only warn outside of their range.
- Propellers have no wind from the side, no influence on each other and none from the body behind them. A propeller that stands does not start in the wind.
- Drives for whole aircraft, flights from a table of thrust and height, and faults of motor, controller and propeller. Only a cell can age.
