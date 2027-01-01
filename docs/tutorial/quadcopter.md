# Tutorial: a quadcopter, from data sheets to the flight time

How long does a quadcopter of 2 kg fly, what becomes of the energy in its battery, and how warm do its motors get? This page answers this from the numbers that data sheets have. It takes about 40 minutes. You should know the first part of the [tutorial](README.md); what you need of electric drives is explained here.

**The data sheets are made up.** All numbers on them are our own and belong to no product. They are of a size that is usual for such an aircraft.

Work in a copy of this directory. Lines with `$` are what you type. Numbers are rounded, and `...` stands for lines left out. `quad/rustscape.toml` names the package with the parts:

```toml
[package]
name = "quad"
version = "0.1.0"
models = "."

[dependencies]
propulsion = { version = "0.1", path = "../../../packs/propulsion" }
```

If your copy is not in `docs/tutorial` of the source, change the path. Then install the package, which brings those that it needs:

```sh
rustscape package install --project quad
```

## 1. The data sheets

| Motor | |
|---|---|
| Speed for each volt without load, `K_v` | 650 rpm/V |
| Resistance between two of its three wires | 90 mOhm |
| Current without load | 0.5 A at 10 V, 0.7 A at 20 V |
| Largest current for a long time | 22 A |
| Magnets | 14 |
| Mass | 85 g |

| Battery | |
|---|---|
| Cells | 4 in series, lithium polymer |
| Charge | 6 A\*hr |
| Largest current | 25 times the charge in one hour, so 150 A |

| Speed controller | |
|---|---|
| Largest current | 30 A |
| Resistance of a closed switch | 3 mOhm |
| Battery voltage below which it reduces the power | 13.2 V, which is 3.3 V for each cell |

The propeller has a diameter of 305 mm, 12 inches, and a table. The advance ratio `J` is the speed of the flight divided by turns per second and diameter, so it is 0 in a hover:

| `J` | 0 | 0.1 | 0.2 | 0.3 | 0.4 | 0.5 | 0.6 |
|---|---|---|---|---|---|---|---|
| Thrust, `C_T` | 0.105 | 0.098 | 0.087 | 0.073 | 0.054 | 0.032 | 0.006 |
| Power, `C_P` | 0.042 | 0.043 | 0.042 | 0.039 | 0.033 | 0.024 | 0.011 |

Many sheets give thrust and power at some speed instead. With `n` in turns per second, the density `rho` of the air and the diameter `D`, the coefficients are `C_T = thrust/(rho n^2 D^4)` and `C_P = power/(rho n^3 D^5)`. This propeller gives 7.73 N and takes 78.6 W at 5000 rpm in air of 1.225 kg/m^3.

## 2. Motor, controller and battery

A detailed motor needs more than a data sheet has, such as the losses in its iron and its inductance. The function [`data_sheet`](../../packs/propulsion/reference/propulsion.motors.md) computes what follows from the numbers and takes typical values for the rest. `quad/powertrain.scape` gives them to a motor, and puts a controller before it. The controller needs some of the same numbers, because its limits use them:

```scape
component powertrain
    % One motor with its speed controller, filled from the data sheet
    nodes
        p = foundation.electrical.electrical;             % +:left
        n = foundation.electrical.electrical;             % -:left
        R = foundation.mechanical.rotational.rotational;  % R:right
        H = foundation.thermal.thermal;                   % H:bottom
    end
    inputs
        throttle = 0;  % u:left
    end
    outputs
        w = {0, 'rad/s'};    % Speed, w:right
        current = {0, 'A'};  % Current of the motor, i:right
    end
    parameters
        K_v = {650, 'rpm/V'};     % Speed for each volt
        R_line = {90, 'mOhm'};    % Resistance between two wires of the motor
        T_start = {298.15, 'K'};  % Temperature at the start
        C_body = {20, 'J/K'};     % Heat capacity of the controller
        slower = 1;               % Makes the motor warm up so many times slower
    end
    parameters(Access = private)
        [pole_pairs, R_s, L_s, K, t_hysteresis, k_eddy, t_bearing, J, C_winding, C_case, R_winding, R_case] = ...
            propulsion.motors.data_sheet(K_v, R_line, {[10, 20], 'V'}, {[0.5, 0.7], 'A'}, {22, 'A'}, 14, {85, 'g'});
    end
    components
        controller = propulsion.controllers.speed_controller(I_most = {30, 'A'}, V_low = {13.2, 'V'}, ...
            R_on = {3, 'mOhm'}, C_body = slower * C_body, pole_pairs = pole_pairs, K_v = K_v, R_line = R_line, L_line = 2 * L_s, ...
            T_start = T_start);  % at(1, 1)
        motor = propulsion.motors.brushless(pole_pairs = pole_pairs, R_s = R_s, L_s = L_s, K = K, ...
            t_hysteresis = t_hysteresis, k_eddy = k_eddy, t_bearing = t_bearing, J = J, C_winding = slower * C_winding, ...
            C_case = slower * C_case, R_winding = R_winding, R_case = R_case, T_start = T_start);  % at(2, 1)
    end
    connections
        connect(p, controller.p);
        connect(n, controller.n);
        connect(throttle, controller.throttle);
        connect(controller.s, motor.s);
        connect(motor.h, controller.h);
        connect(motor.R, R);
        connect(motor.C, *);
        connect(controller.H, motor.H, H);
        connect(motor.w, w);
        connect(controller.current, current);
    end
end
```

**What was assumed.** The sheet says nothing about the inductance, how the heat leaves the motor, and how its mass is divided. The function assumes, for example, that 22 A heat the winding to 120 °C. Its description lists all of this, and says that such a value can be wrong by a factor of two. If you have measured one, use yours.

The battery needs only three numbers. Its resistance follows from the largest current, its mass from the charge. `quad/four_cells.scape`:

```scape
component four_cells < propulsion.batteries.polymer_pack(series = 4, capacity = {6, 'A*hr'}, discharge_rate = 25)
    % The battery, filled from the data sheet
end
```

## 3. One drive at one throttle

Before you fly, check one drive. `quad/one_drive.scape` puts a propeller on the motor. It stands in air at 25 °C, and the throttle is at 50 %:

```scape
component one_drive
    % One of the four drives at one throttle
    components
        pack = four_cells(soc_start = 0.9);                               % at(1, 1)
        wire = foundation.electrical.elements.resistor(R = {3, 'mOhm'});  % at(2, 0)
        throttle = foundation.signal.sources.constant(c = 0.5);           % at(2, 2)
        drive = powertrain;                                               % at(3, 1)
        propeller = propulsion.air.propeller(diameter = {305, 'mm'}, ...
            advance = [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6], ...
            C_T = [0.105, 0.098, 0.087, 0.073, 0.054, 0.032, 0.006], ...
            C_P = [0.042, 0.043, 0.042, 0.039, 0.033, 0.024, 0.011]);                   % at(4, 1)
        blades = foundation.mechanical.rotational.inertia(inertia = {9e-5, 'kg*m^2'});  % at(4, 0)
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});      % at(3, 2)
    end
    connections
        connect(pack.p, wire.p);
        connect(wire.n, drive.p);
        connect(pack.n, drive.n, *);
        connect(throttle.y, drive.throttle);
        connect(drive.R, blades.I, propeller.A);
        connect(propeller.P, *);
        connect(pack.H, drive.H, air.B);
        connect(air.A, *);
    end
end
```

```console
$ rustscape run quad one_drive --stop "1 s" --interval "0.5 s" --record pack.current --record pack.v --record drive.w --record drive.current --record propeller.thrust
time [s],pack.current [A],pack.v [V],drive.w [rad/s],drive.current [A],propeller.thrust [N]
0.0,0.0,16.4400,0.0,0.0,0.0
0.5,4.3175,16.4037,476.042,8.9592,6.3893
1.0,4.3151,16.4022,475.989,8.9539,6.3879
```

**Check it by hand.** Take only the speed from the run, 476 rad/s or 4545 rpm, and compute the rest from the data sheets:

| | By hand | By hand | Run |
|---|---|---|---|
| Thrust | `C_T rho n^2 D^4` | 6.39 N | 6.39 N |
| Torque | `C_P rho n^2 D^5/(2 pi)` | 0.124 N m | 0.124 N m |
| Current of the motor | Torque times `K_v`, and 0.44 A without load at 7 V | 8.88 A | 8.95 A |
| Voltage of the motor | Speed divided by `K_v`, and 8.95 A through 96 mOhm | 7.85 V | 8.19 V, half of 16.39 V |

`K_v` has to be in rad/s for each volt here: 650 rpm/V are 68.1 rad/(V s). The 96 mOhm are the motor and two switches. The first three rows agree. **In the last one, 0.34 V are missing by hand.** The current has to change from one winding to the next six times in each turn of the field, and the inductance of the windings takes a part of the voltage for it. Simple calculations leave this out, and so do simple models; [step 8](#8-numbers-for-a-flight-simulator) comes back to it.

The battery gives 70.8 W, and the propeller takes 59.0 W of them: 83 %.

**How much is there at most?** With full throttle for five minutes:

```console
$ rustscape run quad one_drive --set throttle.c=1 --stop "300 s" --interval "100 s" --record pack.current --record propeller.thrust --record drive.motor.T_winding
time [s],pack.current [A],drive.motor.T_winding [K],propeller.thrust [N]
0.0,0.0,298.15,0.0
100.0,21.192,380.18,17.140
200.0,20.699,382.32,16.696
300.0,20.295,378.63,16.339
```

One drive gives 17.1 N, and a quarter of the weight of 2 kg is 4.9 N. That is 3.5 times as much, enough to climb and to steer. The winding gets 110 °C warm. This drive has a battery for itself; in the aircraft, four of them pull the voltage down further and give less.

## 4. A flight from a table

The package has the four drives of a quadcopter with their battery. `quad/drives.scape` gives them the numbers of the data sheets, and 8 W for the other equipment:

```scape
component drives < propulsion.drives.quadcopter( ...
    K_v = {650, 'rpm/V'}, R_line = {90, 'mOhm'}, V_0 = {[10, 20], 'V'}, I_0 = {[0.5, 0.7], 'A'}, ...
    I_motor = {22, 'A'}, poles = 14, motor_mass = {85, 'g'}, I_most = {30, 'A'}, ...
    diameter = {305, 'mm'}, blade_inertia = {9e-5, 'kg*m^2'}, ...
    advance = [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6], ...
    C_T = [0.105, 0.098, 0.087, 0.073, 0.054, 0.032, 0.006], ...
    C_P = [0.042, 0.043, 0.042, 0.039, 0.033, 0.024, 0.011], ...
    series = 4, capacity = {6, 'A*hr'}, discharge_rate = 25, P_equipment = {8, 'W'})
    % The drives of our quadcopter, with the numbers of the data sheets
end
```

Nothing here computes how the aircraft moves. A flight is a table of what it needs: the thrust of all drives, the speed of the air along the axes of the propellers, and the height. 2 kg need 19.6 N to hover. `quad/mission.scape` climbs to 60 m with 3 m/s, which needs about 1 N more against the air, stays there, and lands after 20 minutes:

```scape
component mission
    % Climb to 60 m, work there until the 19th minute, and land
    components
        plan = propulsion.flights.flight(times = {[0, 2, 4, 24, 26, 1140, 1142, 1200, 1202], 's'}, ...
            thrust_points = {[0, 19.6, 20.6, 20.6, 19.6, 19.6, 19, 19, 0], 'N'}, ...
            speed_points = {[0, 0, 3, 3, 0, 0, 0, 0, 0], 'm/s'}, ...
            height_points = {[0, 0, 3, 57, 60, 60, 59, 1, 0], 'm'});  % at(1, 1)
        craft = drives;                                               % at(2, 1)
    end
    connections
        connect(plan.thrust, craft.demand);
        connect(plan.speed, craft.speed);
        connect(plan.height, craft.height);
    end
end
```

```console
$ rustscape run quad mission --stop "1210 s" --interval "300 s" --record craft.thrust --record craft.current --record craft.voltage --record craft.soc --record craft.missing
time [s],craft.missing [N],craft.current [A],craft.voltage [V],craft.soc [1],craft.thrust [N]
0.0,0.0,0.4775,16.7553,1.0000,0.0
300.0,0.0,12.3367,16.0823,0.8283,19.600
600.0,0.0,12.7141,15.6032,0.6544,19.600
900.0,0.0,13.0868,15.1575,0.4751,19.600
1200.0,0.0,12.7488,14.8451,0.2930,19.000
```

`craft.soc` is the charge that is left: 29 %. `craft.missing` is the thrust that the drives could not give. It stays at zero, and the run would warn otherwise. The current grows although the thrust stays the same, because the voltage falls and the power does not.

## 5. Where the energy goes

The variables that begin with `E_` are an account of the whole flight:

```console
$ rustscape run quad mission --stop "1210 s" --interval "1210 s" --record "craft.E_*"
time [s],craft.E_cells [W*hr],craft.E_battery [W*hr],craft.E_equipment [W*hr],craft.E_wires [W*hr],craft.E_conduction [W*hr],craft.E_switching [W*hr],craft.E_buffer [W*hr],craft.E_winding [W*hr],craft.E_iron [W*hr],craft.E_bearings [W*hr],craft.E_pull [W*hr],craft.E_wake [W*hr],craft.E_open [W*hr],craft.E_terminals [W*hr]
0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0
1210.0,67.19,0.87,2.69,0.04,0.57,0.53,0.00,5.87,2.84,0.61,0.38,52.80,0.00,66.32
```

Its last line, sorted. `E_open` is what the account does not explain, and is zero. `E_terminals` is what left the battery, so it is no loss:

| | W\*hr | Share |
|---|---|---|
| From the cells, `E_cells` | 67.19 | 100 % |
| Air behind the propellers, `E_wake` | 52.80 | 78.6 % |
| Windings of the motors, `E_winding` | 5.87 | 8.7 % |
| Iron and bearings of the motors, `E_iron` and `E_bearings` | 3.45 | 5.1 % |
| Other equipment, `E_equipment` | 2.69 | 4.0 % |
| Controllers and wires, `E_conduction`, `E_switching` and `E_wires` | 1.13 | 1.7 % |
| Battery, `E_battery` | 0.87 | 1.3 % |
| Work of the climb, `E_pull` | 0.38 | 0.6 % |

**Most of it is in the air behind the propellers.** That is no fault of the drive: whoever hovers has to push air down. Motors without any losses would save 14 % of the energy. 10 % less weight does about as much: with 17.64 N instead of 19.6 N, the hover of [step 6](#6-the-end-of-the-battery) lasts 1875 s and not 1610 s. Of the rest, the windings take the most.

The temperatures, at their highest in this flight:

| | Highest | Where the limit is |
|---|---|---|
| Winding of the motors, `craft.T_motor` | 22.4 °C | 120 °C |
| Controllers, `craft.T_controller` | 19.5 °C | |
| Battery, `craft.T_battery` | 17.1 °C | 60 °C |

The air has 15 °C, as in the standard atmosphere at sea level. All stays cool, because a motor carries only 7 A of its 22 A. `--set "craft.offset=20 K"` makes the day 20 K warmer, and the motors reach 43 °C.

## 6. The end of the battery

`quad/hover.scape` stays at 60 m until nothing is left:

```scape
component hover
    % Hover at 60 m until the battery is empty, and a little longer
    components
        plan = propulsion.flights.flight(times = {[0, 2], 's'}, thrust_points = {[0, 19.6], 'N'}, ...
            height_points = {[60, 60], 'm'});  % at(1, 1)
        craft = drives;                        % at(2, 1)
    end
    connections
        connect(plan.thrust, craft.demand);
        connect(plan.speed, craft.speed);
        connect(plan.height, craft.height);
    end
end
```

```console
$ rustscape run quad hover --stop "1700 s" --interval "100 s" --record craft.voltage --record craft.current --record craft.thrust --record craft.missing --record craft.time_left
time [s],craft.missing [N],craft.current [A],craft.voltage [V],craft.time_left [s],craft.thrust [N]
0.0,0.0,0.4775,16.7553,43877.5,0.0
100.0,0.0,12.0929,16.4048,1621.7,19.600
...
900.0,0.0,13.0804,15.1650,729.1,19.600
...
1500.0,0.0,13.7896,14.3825,109.0,19.599
1600.0,0.0,14.8517,13.3426,5.2,19.590
1700.0,17.274,1.4530,12.3797,0.0,2.326
warning[assertion]: assertion violated at 1605.8 s: the cell is below its lowest voltage
...
warning[assertion]: assertion violated at 1620.8 s: the drive cannot give the wanted thrust; seen is how much has been missing for the time t_seen
...
```

**The flight ends after 1610 s,** in the output `craft.flight_time`. This is when the voltage of the battery, without its short changes, falls below 13.2 V. Simple estimates promise more:

| Estimate | Flight time |
|---|---|
| Charge divided by the current after 100 s: 6 A\*hr/12.09 A | 1786 s |
| `time_left` after 100 s | 1722 s |
| `time_left` after 900 s | 1629 s |
| Run | 1610 s |

The first one forgets that the last of the charge cannot be used, and all of them forget that the current will still grow.

**What happens then.** The voltage of the cells falls faster and faster, and the current rises with it. At 13.2 V the controllers begin to reduce the power, so that the battery is not ruined. The first warning of the run comes after 1606 s from a cell below 3.3 V, the second after 1621 s from the drives, which cannot give the thrust any more. After 1700 s, 17.3 N of 19.6 N are missing. The model goes on, but the aircraft would have fallen long before. So plan with a reserve: the mission of step 4 had 29 %.

## 7. A weak cell

What if one of the four cells is old? The fault `weak` leaves 80 % of its capacity and gives it 1.5 times the resistance. `separate_cells` computes each cell for itself, so that one can differ:

```console
$ rustscape faults quad hover --set craft.separate_cells=true --stop "1700 s" --show craft.flight_time --show "min(craft.pack.cell_v)" --fault "craft.pack.cell(3).weak"
fault                    began  ended  craft.flight_time [s]  min(craft.pack.cell_v) [V]
(none)                       -      -                1609.84                     3.09547
craft.pack.cell(3).weak    0 s      -                1299.31                     1.52266
```

The flight is 19 % shorter, although the battery has lost only 5 % of its charge: the weakest cell decides. And nothing protects that cell. The controllers see only the voltage of the whole battery, so the others keep it up while the weak one falls to 1.5 V, which would ruin it. The mission of step 4 would still land, but with 11 % in the weakest cell instead of 29 %.

`rustscape faults quad hover --list` shows all faults, such as a controller that fails or a broken blade. The page of the [package](../../packs/propulsion/docs/start.md#let-something-fail) has examples. There is no flight control here that would make up for a lost drive.

## 8. Numbers for a flight simulator

A flight simulator steps its drives many thousand times in a second. It takes a motor as three numbers and a battery as a straight line. Those of the data sheet are not the best ones. Let the detailed drive run through a test stand, and fit the simple one to it.

`quad/motor_map.scape` holds the motor at 54 pairs of throttle and speed. It stays at 40 °C because `slower` makes its heat capacity very large:

```scape
component motor_map
    % Motor and controller at 54 pairs of throttle and speed, as on a test stand
    outputs
        throttle = 0;          % u:right
        voltage = {0, 'V'};    % v:right
        speed = {0, 'rad/s'};  % w:right
        current = {0, 'A'};    % Current from the supply, i:right
        torque = {0, 'N*m'};   % t:right
    end
    components
        points = propulsion.tables.motor_points(K_v = {650, 'rpm/V'}, voltage = {14.8, 'V'});  % at(0, 1)
        supply = foundation.electrical.sources.dc_voltage(v0 = {14.8, 'V'});                   % at(1, 1)
        drive = powertrain(T_start = {313.15, 'K'}, slower = 1e8);                             % at(2, 1)
        brake = foundation.mechanical.sources.angular_velocity;                                % at(3, 1)
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});             % at(2, 2)
    end
    connections
        connect(supply.p, drive.p);
        connect(supply.n, drive.n, *);
        connect(points.throttle, drive.throttle, throttle);
        connect(points.speed, brake.S, speed);
        connect(drive.R, brake.R);
        connect(brake.C, *);
        connect(drive.H, air.B);
        connect(air.A, *);
    end
    equations
        voltage == supply.v;
        current == -supply.i;
        torque == brake.t;
    end
end
```

`quad/simple_motor.scape` is the simple motor at the same points:

```scape
component simple_motor
    % The motor of a flight simulator at the points of a table
    parameters
        K_v = {650, 'rpm/V'};
        resistance = {90, 'mOhm'};
        I_0 = {0.5, 'A'};
    end
    inputs
        throttle = 0.5;          % u:left
        voltage = {14.8, 'V'};   % v:left
        torque = {0.12, 'N*m'};  % t:left
    end
    outputs
        speed = {0, 'rad/s'};  % w:right
        current = {0, 'A'};    % Current from the supply, i:right
    end
    components
        supply = foundation.electrical.sources.controlled_voltage;                       % at(1, 1)
        motor = propulsion.simple.motor(K_v = K_v, resistance = resistance, I_0 = I_0);  % at(2, 1)
        brake = foundation.mechanical.sources.torque;                                    % at(3, 1)
    end
    connections
        connect(voltage, supply.vT);
        connect(supply.p, motor.p);
        connect(supply.n, motor.n, *);
        connect(throttle, motor.throttle);
        connect(motor.R, brake.C);
        connect(motor.C, brake.R, *);
        connect(torque, brake.S);
        connect(motor.current, current);
    end
    equations
        speed == motor.w;
    end
end
```

```console
$ rustscape run quad motor_map --stop "54 s" --interval "1 s" --record throttle --record voltage --record speed --record current --record torque -o motor.csv
$ rustscape fit quad simple_motor --data motor.csv --column "time = time" --column "throttle = throttle" --column "voltage = voltage" --column "torque = torque" --column "speed = speed" --column "current = current" --start "1 s" --vary "K_v = 300 .. 2000 rpm/V" --vary "resistance = 10 .. 500 mOhm" --vary "I_0 = 0 .. 3 A"
Parameters:
  K_v = 631.01 rpm/V, between 625.751 and 636.269 rpm/V
  resistance = 139.851 mOhm, between 132.854 and 146.848 mOhm
  I_0 = 0.0935831 A, between -0.0487297 and 0.235896 A

Measurements:
  motor.csv
    speed: 54 values fitted, error 11.7 rad/s, at most 27.1 rad/s
    current: 54 values fitted, error 0.314 A, at most 1.23 A
...
note[uncertain]: the measurements hardly tell `I_0` from zero
...
warning[not-random]: what is left of `speed` is not random
...
```

`--start "1 s"` leaves out the first row, in which the motor stands still.

The same for the battery: `quad/discharge.scape` takes two currents in turn, and `quad/simple_battery.scape` is the straight line.

```scape
component discharge
    % The battery gives 6 A and 24 A in turn, until a tenth of its charge is left
    outputs
        current = {0, 'A'};  % i:right
        voltage = {0, 'V'};  % v:right
    end
    components
        pulses = propulsion.tables.load_pulses(low = {6, 'A'}, high = {24, 'A'});   % at(0, 1)
        load = foundation.electrical.sources.controlled_current;                    % at(1, 1)
        pack = four_cells;                                                          % at(2, 1)
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});  % at(2, 2)
    end
    connections
        connect(pulses.current, load.iT, current);
        connect(pack.p, load.p);
        connect(pack.n, load.n, *);
        connect(pack.H, air.B);
        connect(air.A, *);
    end
    equations
        voltage == pack.v;
    end
end
```

```scape
component simple_battery
    % The battery of a flight simulator with the current of a table
    parameters
        full_voltage = {16.8, 'V'};
        empty_voltage = {12.8, 'V'};
        resistance = {12, 'mOhm'};
    end
    inputs
        current = {12, 'A'};  % i:left
    end
    outputs
        voltage = {0, 'V'};  % v:right
    end
    components
        load = foundation.electrical.sources.controlled_current;  % at(1, 1)
        pack = propulsion.simple.battery(full_voltage = full_voltage, empty_voltage = empty_voltage, ...
            capacity = {6, 'A*hr'}, resistance = resistance);  % at(2, 1)
    end
    connections
        connect(current, load.iT);
        connect(pack.p, load.p);
        connect(pack.n, load.n, *);
    end
    equations
        voltage == pack.v;
    end
end
```

```console
$ rustscape run quad discharge --stop "1296 s" --interval "6 s" --record current --record voltage -o battery.csv
$ rustscape fit quad simple_battery --data battery.csv --column "time = time" --column "current = current" --column "voltage = voltage" --vary "resistance = 1 .. 100 mOhm" --vary "full_voltage = 14 .. 18 V" --vary "empty_voltage = 10 .. 16 V"
Parameters:
  resistance = 10.5745 mOhm, between 9.72098 and 11.428 mOhm
  full_voltage = 16.6314 V, between 16.6121 and 16.6506 V
  empty_voltage = 14.2877 V, between 14.2649 and 14.3105 V

Measurements:
  battery.csv
    voltage: 217 values fitted, error 0.0571 V, at most 0.129 V
...
```

| | Data sheet | Found |
|---|---|---|
| `K_v` | 650 rpm/V | 631 rpm/V |
| Resistance of motor and controller | 90 mOhm | 140 mOhm |
| Current without load | 0.5 A | 0.09 A, hardly known |
| Battery, full and empty | | 16.63 V and 14.29 V |
| Resistance of the battery | | 10.6 mOhm |

The larger resistance stands for the voltage that was missing in step 3. Solve the equations of the simple motor for the drive of step 3, at half throttle and 16.39 V: with the numbers of the data sheet it gives 6.99 N, which is 9.5 % too much, and with those found 6.16 N, which is 3.5 % too little. The detailed drive gives 6.39 N.

**Do not read the current without load as a property of the motor.** Its interval reaches below zero. The three numbers belong together, and to this range of throttles and currents. The warnings say that the errors are not random: a simple motor cannot follow the detailed one everywhere.

A flight simulator also needs the propeller, and that is the table of step 1. The [page about simple models](../../packs/propulsion/docs/simple-models.md) shows how to write the files, and compares a whole flight in such a simulator with the detailed drive.

## 9. In the model editor

The [model editor](../model-editor.md) has the package, so nothing has to be installed. Choose **File**, then **Open**, and take `mission.scape` and `drives.scape` together. Set the end of the run to 1210 s, and run it. Among the **Examples** is a similar flight with the usual values of the package.

## 10. What this does not tell

- **Nothing here was compared with a real aircraft.** The package compared a battery cell and propellers with measurements, but [no motor, no controller and no whole drive](../../packs/propulsion/docs/start.md#how-it-was-checked). Before you trust a flight time, measure the current of your aircraft in a hover and compare it.
- What the data sheets leave out was assumed: inductance, paths of heat, and the shares of iron and bearings.
- The thrust in the table is your own estimate. Wind, forward flight, steering and turbulence need more than a calm hover.
- The propellers do not influence each other, and there is no frame behind them. Wind from the side is not in their curves.
- The cooling of a motor does not depend on the speed of its propeller, and the sun does not warm anything.
- The cells are new and equal unless you say otherwise. Their values for cold weather were not compared with a measurement.
- Averages over the turns leave out the ripple and every pulse. [Two closer models](../../packs/propulsion/docs/start.md#how-closely-the-drive-is-modelled) show these for some hundredths of a second.

## What next

- [Electric propulsion](../../packs/propulsion/docs/start.md) describes the package, with an aeroplane and a VTOL aircraft.
- [The best design](../command-line.md#the-best-design) searches values, such as the propeller that flies longest.
- [Faults](../faults.md) explains how faults begin and how several are compared.
