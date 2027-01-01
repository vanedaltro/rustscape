# Simple models for flight simulators

A flight simulator steps its drives many thousand times in a second, so it takes a motor as three numbers and a battery as a straight line. This page makes these numbers and the tables from a detailed drive, says how large the error is that is left, and compares one drive in the flight simulator [rustaerial](https://github.com/vanedaltro/rustaerial) with the detailed one.

Run the commands in a directory of your own. `PACK` is the path to `packs/propulsion`.

## Write the tables

```sh
rustscape run PACK/examples/table_battery.scape --stop "1296 s" --interval "6 s" --record "*" -o battery.csv
rustscape run PACK/examples/table_motor.scape --stop "54 s" --interval "1 s" --record "*" -o motor.csv
rustscape run PACK/examples/table_propeller.scape --stop "9 s" --interval "1 s" --record J --record "C*" -o table_propeller.csv
```

The first line of each table has names and units, and the numbers have all digits, so whoever reads them gets the bits of the run.

| Table | Columns | Made by |
|---|---|---|
| Discharge of a battery | `current`, `voltage`, `soc` | [`load_pulses`](../propulsion.tables.md#load_pulses), which takes two currents in turn |
| Map of a motor with its controller | `throttle`, `voltage`, `speed`, `current` of the supply, `torque` at the shaft | [`motor_points`](../propulsion.tables.md#motor_points), which goes through a grid of throttles and speeds |
| Coefficients of a propeller | `J`, `CT`, `CP` | [`propeller_stand`](../propulsion.tables.md#propeller_stand), which measures any propeller |

Copy an example and put in your own battery, motor or propeller. rustaerial and others read a propeller only without the column of the time and without units. An editor can remove both, or:

```sh
sed -e 's/^[^,]*,//' -e 's/ \[1\]//g' table_propeller.csv > propeller.csv
```

## Find the numbers of a simple motor

[`propulsion.simple.motor`](../propulsion.simple.md#motor) and [`propulsion.simple.battery`](../propulsion.simple.md#battery) have the equations of rustaerial. `rustscape fit` finds their numbers from a table, which can also come from a test stand:

```sh
rustscape fit PACK/examples/simple_motor.scape --data motor.csv \
  --column "time = time" --column "throttle = throttle" --column "voltage = voltage" \
  --column "torque = torque" --column "speed = speed" --column "current = current" --start "1 s" \
  --vary "K_v = 300 .. 3000 rpm/V" --vary "resistance = 0.01 .. 1 Ohm" --vary "I_0 = 0 .. 5 A"
```

`--start "1 s"` begins with the second row. In the first one the motor is at rest and resists with a small torque. The simple motor cannot do this if `I_0` is small, so a search that tries such a value would fail or stop too early.

| | Found | Interval with 95 % | Data sheet |
|---|---|---|---|
| Speed for each volt, `K_v` | 867.1 rpm/V | 857.9 to 876.3 rpm/V | 900 rpm/V |
| `resistance` | 167.5 mOhm | 156.3 to 178.6 mOhm | 100 mOhm |
| Current without load, `I_0` | 0.21 A | 0.07 to 0.35 A | 0.6 A |

**What is left** is an error of 20.9 rad/s in the speed, at most 48.7 rad/s, and of 0.30 A in the current, at most 1.15 A. The map goes up to 1353 rad/s and 18 A. In this answer and on this page, the mean error is the root of the mean square.

`fit` warns that these errors are not random: the simple motor cannot follow the detailed one, so the true uncertainty is larger than the intervals. They hold for the points of this map only. Another choice of points gives other numbers, so let the map cover the throttles and currents of your flight.

The numbers are not those of the data sheet, and should not be. When the current changes from one winding to the next, the inductance takes a part of the voltage, which grows with speed and current. The simple motor knows no inductance, so a larger resistance has to stand for it.

## Find the numbers of a simple battery

```sh
rustscape fit PACK/examples/simple_battery.scape --data battery.csv \
  --column "time = time" --column "current = current" --column "voltage = voltage" \
  --vary "resistance = 1 .. 200 mOhm" --vary "full_voltage = 14 .. 18 V" --vary "empty_voltage = 10 .. 16 V" \
  --rtol 1e-9 --atol 1e-11
```

| | Found | Interval with 95 % |
|---|---|---|
| `resistance` | 10.73 mOhm | 9.70 to 11.76 mOhm |
| `full_voltage` | 16.635 V | 16.62 to 16.65 V |
| `empty_voltage` | 14.293 V | 14.27 to 14.32 V |

The error that is left is 0.057 V, at most 0.126 V. The charge of the battery has to be given: with another one, other ends of the line give the same voltages.

**A file of rustaerial has no choice of the line.** It goes from 4.2 V to 3.2 V for each cell. With only the resistance to find, `fit` ends at the lower end of its range, with an error of 0.62 V, at most 1.27 V, because the cells of this package stay above that line for most of the discharge. That resistance has no meaning, so use the one above.

## When the curves are exact

If a table comes from the simple models themselves, `fit` finds all values again within 1e-6, relative. For the battery this needs the small errors of the solver that the command above asks for with `--rtol 1e-9 --atol 1e-11`: with the default, errors of the solver of about 0.01 mV change the resistance by 3e-5.

`fit` cannot vary everything in a detailed cell. In [`polymer_cell`](../propulsion.batteries.md#polymer_cell), `resistance`, `at_once`, `activation` and other parameters decide the values of a table that is computed before the run, and `fit` refuses them with `not-adjustable`. `growth`, `lead_resistance`, `capacity` and the time constants can be varied, and `growth` multiplies all resistances. The simple battery has no such table, so this does not matter here.

## One flight in two simulators

The example `flight_to_compare` flies an aeroplane with one drive for 1900 s: start, climb to 1500 m, cruise, glide, a second climb and landing. The battery has four cells of 5 A\*hr, the motor 900 rpm/V, and the propeller 10 inches. rustaerial got the same throttle, speed and density of the air at each step, and three sets of numbers:

- **Sheet:** the numbers of the data sheets, 900 rpm/V, 100 mOhm and 0.6 A, and a battery with 12.17 mOhm. This last one is on no data sheet: it follows from the defaults of [`polymer_pack`](../propulsion.batteries.md#polymer_pack), which assumes that each cell loses 0.4 V at its largest current of 150 A, and has 1.5 mOhm of leads.
- **File:** the numbers that `fit` found, in a file of rustaerial.
- **Line:** the same with a battery from 16.635 V to 14.293 V. Only a program can say this to rustaerial.

Differences from the detailed drive, as mean and largest error over every fifth second. The last column also counts only these seconds, so short peaks between them are missing:

| | Sheet | File | Line | Largest value of the detailed drive |
|---|---|---|---|---|
| Thrust | 0.97 N, 4.84 N | 0.38 N, 1.36 N | 0.21 N, 1.17 N | 14.1 N |
| Current | 1.87 A, 10.35 A | 0.69 A, 3.58 A | 0.50 A, 3.28 A | 19.8 A |
| Voltage | 0.81 V, 1.18 V | 0.38 V, 0.59 V | 0.07 V, 0.14 V | 16.5 V |
| Charge at the end, 42.9 % | 32.3 % | 46.4 % | 43.8 % | |

Mean values in parts of the flight, also over every fifth second:

| | Detailed | Sheet | File | Line |
|---|---|---|---|---|
| Full throttle, 5 s to 15 s | 12.5 N, 19.5 A | 17.3 N, 29.7 A | 13.8 N, 23.0 A | 13.6 N, 22.7 A |
| Climb, 20 s to 400 s | 6.08 N, 10.03 A | 7.93 N, 13.49 A | 6.33 N, 10.59 A | 6.38 N, 10.66 A |
| Cruise, 405 s to 1700 s | 2.62 N, 4.53 A | 2.70 N, 4.87 A | 2.23 N, 3.88 A | 2.50 N, 4.22 A |
| Glide, 1705 s to 1850 s | -0.36 N, 0.29 A | -0.68 N, 0.05 A | -0.59 N, 0.00 A | -0.50 N, 0.08 A |

- **With the numbers of the data sheets,** the simulator promises 38 % more thrust at full throttle than the detailed drive, and the battery is emptied faster.
- **With the numbers from `fit`,** the thrust is 9 % too high at full throttle and 5 % too low in cruise, and the charge that was taken is right within 2 %, if the line of the battery fits too.
- **With the line of a file,** the cruise is 15 % too weak, because the voltage is up to 0.6 V too low.

This compares two calculations. Neither was compared with a measurement of a whole drive, so it does not say which of them is closer to a real one. The difference at full throttle depends on the inductance of the motor, which a data sheet seldom states; `data_sheet` assumes a typical value.

### What each of them neglects

| | rustaerial | The detailed drive, with averages |
|---|---|---|
| Inductance and the change of the windings | Neglected | On average |
| Resistance of the winding | Constant | Grows with its temperature, which was 11 °C to 62 °C here |
| Iron and bearings | One constant current | Grow with the speed |
| Wires from the battery to the controller | Neglected, also in the map of the motor and so in its numbers | 3 mOhm |
| Controller | No losses, no limit of voltage or temperature | Losses, limits and a ramp of the throttle |
| Battery | Straight line and one resistance | Curve over the charge, resistance over charge and temperature, two slow parts |
| Propeller | Curves over J | The same curves |
| Pulses and the currents of each winding | Neglected | Neglected |
| Wind from the side, wake, the body behind the propeller | Neglected | Neglected |

### Repeat it

The comparison used rustaerial at commit `332f89c5a871d6ccdeffb77892f16765d38d504d`, version 0.0.0, which has no release yet, and rustscape 0.1.0 with propulsion 0.1.0. `data/rustaerial` in the package has all files: `drive.xml` and `drive_from_sheet.xml` for rustaerial, `propeller.csv` from above, the program `main.rs`, and the result `flight.csv`.

```sh
rustscape run PACK/examples/flight_to_compare.scape --stop "1900 s" --interval "1 s" --record plan.throttle --record plan.speed --record plane.air.density -o flight_in.csv
```

Make a Rust program from `main.rs` whose dependencies are the crates `rustaerial-math`, `rustaerial-model`, `rustaerial-flight`, `rustaerial-dynamics` and `rustaerial-format` of that commit. Then, in `data/rustaerial`:

```sh
fly flight_in.csv drive_from_sheet.xml drive.xml drive.xml:16.635:14.293
```

It writes the rows of `flight.csv` below its heading. The test `reference.rs` of the package compares them with a run of the detailed drive, and with the simple models of this package over the same flight. The latter agree with rustaerial within 0.00002 N, A and V, so the differences above come from the equations and not from the solvers.
