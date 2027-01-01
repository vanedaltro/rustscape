# Electric propulsion

Electric drives for aircraft: battery, speed controller, brushless motor and propeller, in air whose density depends on the height, alone or joined for a quadcopter, an aeroplane or a VTOL aircraft. The package is built from the packages `battery`, `driveline`, `electrical`, `electronics` and `vehicle`.

```toml
[dependencies]
propulsion = { version = "0.1", path = "../propulsion" }
```

`rustscape package install` also installs the others. The tutorial `docs/tutorial/quadcopter.md` goes from the numbers of data sheets to the flight time of a quadcopter.

## Run a drive

`drive_at_constant_throttle` has one of each part. Four cells feed a motor of 60 g, which turns a propeller of 10 inches with 60 % throttle:

```sh
rustscape run packs/propulsion/examples/drive_at_constant_throttle.scape --stop "1 s" --interval "10 ms" -o drive.csv
```

After a second the motor turns at 725 rad/s and the propeller pushes with 7.47 N. The battery gives 6.83 A.

The motor can be filled with the numbers of a data sheet: speed for each volt, resistance, current without load, largest current, number of magnets and mass. The example `motor_warms_up` shows how [`data_sheet`](../propulsion.motors.md#data_sheet) does this. Give the controller the same `K_v`, `pole_pairs`, `R_line` and `L_line`, because its limits use them.

## Fly from a table

A flight is a table of time, thrust or throttle, speed of the air and height. `flight_quadcopter` climbs to 100 m, hovers and lands after 20 minutes:

```sh
rustscape run packs/propulsion/examples/flight_quadcopter.scape --stop "1210 s" -o flight.csv
```

At the end, the aircraft says where the energy of the cells went, here in W\*hr:

| | Quadcopter, 20 minutes | Aeroplane, 22 minutes | VTOL, 11 minutes |
|---|---|---|---|
| Cells, `E_cells` | 53.4 | 31.7 | 24.3 |
| Thrust times speed of the air, `E_pull` | 0.4 | 17.0 | 9.9 |
| Air behind the propellers, `E_wake` | 41.1 | 7.3 | 9.1 |
| Windings, `E_winding` | 5.3 | 3.3 | 2.7 |
| Iron and bearings, `E_iron` and `E_bearings` | 3.3 | 1.5 | 1.1 |
| Controllers and wires, `E_conduction`, `E_switching` and `E_wires` | 1.0 | 0.6 | 0.5 |
| Battery, `E_battery` | 0.6 | 0.2 | 0.1 |
| Other equipment, `E_equipment` | 1.7 | 1.8 | 0.9 |
| Charge that is left, `soc` | 33 % | 61 % | 82 % |

The others are `flight_aeroplane` and `flight_vtol`. Further outputs are the temperatures, the current and voltage of the battery, and `flight_time`, which stops when the battery is empty. `time_left` assumes that the present current stays. Since the current rises while the voltage falls, it promises too much: after 5 minutes of hovering, it says that the battery is empty after 1783 s, and it is after 1695 s.

- **A thrust that is not possible** gives a warning with the time and with the thrust that is missing, once more than 1 % has been missing for a second. `flight_short_of_thrust` shows it. The output `missing` always has the present value. Only the first shortage of each drive warns.
- **A thrust below zero** is followed only as far as the wind can brake with the propeller. Beyond that, the run warns.
- **The table must suit the aircraft.** Nothing here computes how it moves, and nothing checks that thrust, speed and height belong together.
- **Quick changes** of the thrust, within less than about 0.3 s, are followed with a delay.

One of the equal drives is computed and counted for all. `separate = true` computes each.

## Let something fail

`rustscape faults` compares a flight with and without faults. The comments of the three examples have the commands.

| Example | Fault | What is left |
|---|---|---|
| `fault_one_of_four` | `controller.off` in one of four drives | 11.0 N of 14.7 N |
| `fault_one_of_four` | `controller.stuck` at 30 % in one drive | 13.4 N of 14.7 N |
| `fault_one_of_four` | `propeller.broken_blade` in one drive | All of the thrust, with 7 % more current and a shaking force of 88 N |
| `fault_weak_cell` | `pack.cell(3).weak`, with 80 % of the capacity and 1.5 times the resistance | 1370 s of 1696 s |
| `fault_lost_phase` | `motor.machine.lost_phase` at 60 % throttle | 3.5 N of 6.6 N |

- **One drive of several** can fail alone only with `separate = true`, and one cell only with `separate_cells = true`. Otherwise the fault counts for all.
- **No flight control** makes up for a failed drive. The others go on as before.
- **A lost phase** needs `commutation` or `pulses`. Averages know no single winding and do not offer this fault. With `commutation`, compute one drive for some hundredths of a second, as the example does.
- **A broken blade** is an estimate: each piece of a blade gives thrust and power with the square of its distance from the axis. The shaking force is only shown and acts on nothing.
- **A weak cell** is not protected, because the controllers see only the voltage of the whole battery.

## The parts

| Part | Does |
|---|---|
| [`polymer_pack`](../propulsion.batteries.md#polymer_pack), [`polymer_cell`](../propulsion.batteries.md#polymer_cell) | Lithium polymer cells for high currents, all equal |
| [`separate_cells`](../propulsion.batteries.md#separate_cells) | A pack whose cells differ |
| [`speed_controller`](../propulsion.controllers.md#speed_controller) | Feeds a motor with six steps, with limits, braking and losses |
| [`sine_drive`](../propulsion.controllers.md#sine_drive) | The same with sine waves, and its motor |
| [`brushless`](../propulsion.motors.md#brushless) | Motor with losses in winding, iron and bearings, and two temperatures |
| [`data_sheet`](../propulsion.motors.md#data_sheet) | Finds the parameters of the motor |
| [`quadcopter`](../propulsion.drives.md#quadcopter), [`aeroplane`](../propulsion.drives.md#aeroplane), [`vtol`](../propulsion.drives.md#vtol) | Whole drives with their battery and the account of the energy |
| [`propeller_drive`](../propulsion.drives.md#propeller_drive) | One drive without a battery, which follows a thrust or a throttle |
| [`flight`](../propulsion.flights.md#flight), [`vtol_flight`](../propulsion.flights.md#vtol_flight) | Flights from a table |
| [`propeller`](../propulsion.air.md#propeller) | Thrust and torque from curves, which can also depend on the speed of the tips |
| [`atmosphere`](../propulsion.air.md#atmosphere) | The standard atmosphere, with an offset of the temperature |
| [`motor`](../propulsion.simple.md#motor), [`battery`](../propulsion.simple.md#battery) | A motor and a battery as simple as in flight simulators |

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

## For other simulators

[Simple models for flight simulators](simple-models.md) writes the curves of a battery, a motor and a propeller as tables, finds the numbers of a simple motor and battery with `rustscape fit`, and compares a flight with that of a flight simulator. With these numbers and a battery line that was fitted too, its thrust is 9 % too high at full throttle and 5 % too low in cruise.

## How it was checked

The tests in `crates/rustscape/tests/pack_propulsion` compare the parts with closed forms and with calculations of their own.

- **Motor:** without load, speed and current are those of the data sheet within 0.01 %, and within 0.5 % with three windings. The steady temperature at a constant current is that of the closed form within 0.01 %.
- **Averages of six steps:** the change from one winding to the next is compared with a separate integration of the currents within a step. At constant speeds and 14 A to 44 A, torque and current of the supply differ by less than 1 %. While braking with 3 A to 20 A they differ by less than 1.5 %.
- **Limits:** after a jump of the throttle from rest, the largest mean current over any 5 ms stays 1 % below the limit, in all depths. It also holds while the motor brakes, turns backward, or is hot.
- **End of the throttle:** in flights with averages, the throttle falls to zero with blades of several weights, ramps and starts, and the run goes on to a standstill.
- **Battery:** voltage, heat, charge and temperatures of equal and unequal cells follow closed forms. The charge that is left is compared with the time until a cell reaches its lowest voltage.
- **Air:** the atmosphere agrees with the printed table of the U.S. Standard Atmosphere 1976 to its last digit, apart from one rounding at 15,000 m. Thrust at 3000 m and at sea level has the ratio of the densities in that table, within 0.01 %.
- **Whole drive:** the energy from the cells equals the work in the air, all losses and what is stored, within 0.01 % in the three depths. In a flight of one hour at 7 N, with averages, less than 1 J of 245 kJ is missing after the terminals. The current rises while the voltage falls. At 13.2 V, after 39 minutes, the controller begins to take power away.
- **Flights:** a calculation that goes backwards from the thrust to the battery, without the models, gives the power of hover and cruise within 0.2 %, the time of a hover within 0.6 %, and the largest thrust within 0.1 %. The account of each flight closes within 0.05 %, also in the middle, when the rotors still turn.
- **Faults:** the thrust that is left agrees with separate calculations within 0.4 %, and the time of a flight with a weak cell within 0.7 %.
- **Simple models:** `rustscape fit` finds the values of a simple motor and battery from their own curves within 1e-6, for the battery with smaller tolerances of the solver than the default. Over a flight of 1900 s, both give the thrust, current and voltage of the flight simulator rustaerial within 0.00002 N, A and V.
- **Cell against a measurement:** the values of a lithium polymer cell of 6.5 A\*hr come from its discharges with 0.1, 1 and 5 times its capacity in one hour. The cell then predicts those with 2 and 9.1 times, from which nothing was used. The mean error of the voltage is 5 mV and 14 mV, the largest 14 mV and 49 mV, and the charge down to 3.0 V is right within 0.1 %. The temperature differs by up to 1.4 K from the mean of three places on the surface. The warmest place is about 6 K warmer at the highest current than the model says. All discharges began at about 26.5 °C, so this says nothing about a cold cell, charging or an old cell. The influence of the temperature that was found also contains that of the current, so do not use it for the cold. The default values were not compared: this cell has more than twice the default resistance, and much longer time constants. The data are those of S. Clark, J. C. Guldahl and J. R. Tolchard (2025), [published](https://doi.org/10.5281/zenodo.15553919) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); only some rows and columns were kept.
- **Propeller against measurements:** curves measured in one campaign in a wind tunnel predict the same propeller in another one. At advance ratios from 0.32 to 0.75, thrust and efficiency differ by up to 2.2 %, and power by up to 0.8 %. At 0.96, where little thrust is left, the thrust differs by 8 %. In still air, the coefficients from one speed predict thrust and torque of two other propellers from 4000 to 9300 rpm within 8 %, and within 4 % on average. Curves over the speed, from every second of these speeds, predict the others within 2.1 % on average; the largest error is 8 %, where the measured torque itself jumps. This checks the equations and how well such measurements repeat. It does not predict a propeller whose curves nobody measured, and curves over the Mach number were not compared. The data are those of A. Zanotti et al. (2024), published in [two](https://doi.org/10.5281/zenodo.13939685) [parts](https://doi.org/10.5281/zenodo.13968751), and of A. P. C. Bresciani et al. (2026), [published](https://doi.org/10.5281/zenodo.24371147), all under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); only some rows were kept, and some numbers were rounded.

**No whole drive was compared with a measurement, and neither were motors and controllers.** Apart from the comparisons of a cell and of propellers, all of this compares calculations with each other. The defaults are typical values of our own and belong to no product.

## What is missing

- Losses in the iron that grow with the current, magnets that become weaker when they are hot, and inductance that falls at high currents.
- A start without sensors, and changing the windings early.
- The resistance of a closed switch does not change with its temperature.
- Cells have no hysteresis. They neither switch off nor are damaged, and only warn outside of their range.
- Propellers have no wind from the side, no influence on each other and none from the body behind them. A propeller that stands does not start in the wind.
- The motion of an aircraft, its wings and its body, and flight control.
