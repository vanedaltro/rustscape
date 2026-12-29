# Tutorial: a wave energy converter, from the wave to the grid

A float rides on the waves and slides up and down on a spar that hardly moves. A generator between them makes electricity. This page builds that machine step by step: the sea, the bodies, a damper as the first take-off, moorings, a generator with its converters up to a grid of 20 kV, and the energy of a year. It takes about an hour. You should know mechanics; what you need of rustscape is in the first part of the [tutorial](README.md).

The machine is RM3, a public reference design that [WEC-Sim](https://github.com/WEC-Sim/WEC-Sim) has as an example. Its shape and the numbers of the water are from there. **The generator, the chains, the grid connection and the site are our own round numbers** and belong to no real project.

Work in a copy of this directory. Lines with `$` are what you type. Numbers are rounded, and `...` stands for lines left out. `rm3/rustscape.toml` names the packages with ready parts:

```toml
[package]
name = "rm3"
version = "0.1.0"
models = "."

[dependencies]
electrical = { version = "0.1", path = "../../../packs/electrical" }
energy = { version = "0.1", path = "../../../packs/energy" }
marine = { version = "0.1", path = "../../../packs/marine" }
```

If your copy is not in `docs/tutorial` of the source, change the three paths. Then install the packages:

```sh
rustscape package install --project rm3
```

## 1. The bodies and the water

A body in waves feels four forces from the water:

| Force | Depends on |
|---|---|
| Buoyancy | How deep the body is |
| Force of the waves | The waves that arrive, as if the body were held |
| Added mass | The acceleration, because water has to move along |
| Memory | Past speeds, because waves that the body made carry energy away and still push it |

Programs such as WAMIT, NEMOH and Capytaine compute them from the shape, for one frequency after the other. rustscape does not compute them; it reads their files. `rm3/rm3.h5` has them for RM3. WAMIT computed them, and WEC-Sim publishes them under the Apache License 2.0. The file here is a shorter one, with every second frequency. `rm3/ORIGIN.txt` says what was changed, and `rm3/LICENSE` is the licence.

Look at the file before you trust it:

```console
$ rustscape waves check rm3/rm3.h5
from WAMIT, by WEC-Sim, water of 1000 kg/m^3, of any depth
130 frequencies from 0.0400 to 5.2000 rad/s
directions of the waves in degrees: 0.0
body 1: float (surge, sway, heave, roll, pitch, yaw)
  displaces 725.833000 m^3
  stiffness in heave 2.800951e6 N/m
body 2: spar (surge, sway, heave, roll, pitch, yaw)
  displaces 886.687000 m^3
  stiffness in heave 2.770148e5 N/m
...
heave of float: the damping is below zero at 5.200 rad/s (down to -0.3 % of its largest value)
...
surge of float and pitch of spar: the matrices are not symmetric between 0.040 and 5.200 rad/s: the two values differ by up to 49.0 %
...
```

The complaints matter, and the exit code is 1. A damping below zero would give out energy, so `--repair` has to replace it. And what surge does to pitch differs by up to 49 % from what pitch does to surge, though both must be the same. Up and down (`heave`), the table is good. So this page trusts heave, and uses the other motions only for the [moorings](#4-moorings).

This command turns the table into equations, and puts the bodies into a wave that is 2.5 m high from trough to crest and comes every 8 s. The wave grows over 40 s, so that it does not hit bodies at rest:

```console
$ rustscape waves write rm3/rm3.h5 --mechanism --motions heave --repair --sea regular --height "2.5 m" --period "8 s" --soft-start "40 s" -o rm3/water.scape
...
18 states, never gives out energy
error of the damping: 2.02 % on average, 2.93 % at most
...
```

`rm3/water.scape` is text, and you can read it. The [guide on bodies in water](../water.md) explains its parts and all options.

## 2. A damper between the bodies

The simplest take-off is a damper: its force is a constant times the speed. In `rm3/water.scape`, both bodies slide along the vertical, and nothing joins them. `rm3/two_bodies.scape` adds a rod between a point in the spar and the float above it. `<` means that it has all of `water`, whatever sea that is:

```scape
mechanism two_bodies < water
    % The float and the spar, with a rod between them for a take-off
    nodes
        rod = foundation.mechanical.translational.translational;  % rod:right
    end
    ports
        rod = line(spar, float, on_first = {[0 0 11.29], 'm'}, on_second = {[0 0 0], 'm'});
    end
end
```

`rm3/plain_damper.scape` is the damper. RM3 in WEC-Sim has 1200 kN s/m. The two sections with `Energy` say what it stores and loses, for the account below:

```scape
component plain_damper
    % A take-off that is only a damper
    parameters
        damping = {1200, 'kN*s/m'};  % Force for each velocity
    end
    outputs
        absorbed = {0, 'kW'};  % Power that the rod gives, P:bottom
        work = {0, 'MJ'};      % Its sum since the start, W:bottom
    end
    nodes
        R = foundation.mechanical.translational.translational;  % R:left
    end
    variables
        f = {0, 'N'};
    end
    branches
        f : R.f -> *;
    end
    intermediates(Energy = stored)
        nothing = {0, 'J'};
    end
    intermediates(Energy = lost)
        warmth = absorbed;
    end
    equations
        f == damping * R.v;
        absorbed == f * R.v;
        work == integ(absorbed);
    end
end
```

`rm3/damped.scape` joins them:

```scape
component damped
    % RM3 with a damper between its bodies
    components
        bodies = two_bodies;
        brake = plain_damper;
    end
    connections
        connect(bodies.rod, brake.R);
    end
end
```

Run it for 21 waves, and print the work at the end of each:

```console
$ rustscape run rm3 damped --stop "168 s" --interval "8 s" --record brake.work --energy
time [s],brake.work [MJ]
0.0,0.0
...
152.0,35.8706
160.0,38.1642
168.0,40.4577
...
component    supplied/J      stored/J  dissipated/J  unresolved/J
bodies        4.18197e7     1.36198e6     0.00000e0     0.00000e0
brake         0.00000e0     0.00000e0     4.04577e7     0.00000e0
total         4.18197e7     1.36198e6     4.04577e7     0.00000e0
...
```

Each wave now gives 2.294 MJ in 8 s, which is **286.7 kW**. The float moves by 1.02 m up and down, and the spar by 0.16 m. The equation of motion for this single frequency, solved straight from the table, gives 1.02 m, 0.16 m and 286.2 kW.

**Where the power comes from.** `bodies.sea.power` is what the waves give to the bodies, and `bodies.wake.power` what the bodies give back to the water by making waves of their own. Averaged over the last two waves:

| Power | kW |
|---|---|
| From the waves to the bodies | 453.8 |
| Back into the water, as waves that the bodies make | 167.1 |
| Into the damper | 286.7 |

A body that takes power from waves has to make waves; without them it would take nothing. For comparison: a wave of this height and period carries 47.9 kW through each metre of its front in deep water, `rho g^2 H^2 T/(32 pi)`. RM3 takes what passes through 6.0 m.

**The run warns** that the float moves by more than a fifth of its size. The theory is linear: it takes the motion as small. The float goes 1 m up and down, and the program estimates its size as 5 m. Up to here that is a small excess. In higher waves it is not; see the [limits](#9-what-this-does-not-tell).

## 3. A real sea

A real sea is a sum of many waves. This one has a significant height of 2.5 m, about the mean of the highest third of the waves, and most energy at a period of 8.5 s. JONSWAP is the usual spectrum for a sea that wind still drives:

```console
$ rustscape waves write rm3/rm3.h5 --mechanism --motions heave --repair --sea jonswap --height "2.5 m" --period "8.5 s" --count 60 --soft-start "60 s" -o rm3/water.scape --overwrite
...
```

`--count` is the number of waves in the sum. 60 keep this page fast; without it there are 200. The phases are random, but the same `--seed` always gives the same sea. The model stays as it is:

```console
$ rustscape run rm3 damped --stop "660 s" --interval "120 s" --record brake.work
time [s],brake.work [MJ]
0.0,0.0
120.0,7.4626
240.0,20.0598
360.0,33.4967
480.0,56.8591
600.0,69.9294
...
```

Between 120 s and 600 s that is 130.1 kW on average, less than half of the regular wave with the same height. Such a wave carries twice the energy of a sea with this significant height. The power also comes in bursts: 105 kW in one interval of two minutes, 195 kW in another, and up to 1.3 MW for a moment. So one short run says little about a sea, and step 7 asks how sure a mean is.

The soft start matters here too. Judge a run only after it.

## 4. Moorings

So far the bodies could only go up and down. A real float is also pushed to the side and tilts, and something has to hold it. `rm3/lines.csv` describes three chains of 256 m from the seabed, 70 m deep, to the spar:

```csv
anchor x [m],anchor y [m],anchor z [m],end x [m],end y [m],end z [m],length [m],weight [N/m],stiffness [N]
-243,0,-70,-3,0,0,256,490,2.5e8
121.5,210.44,-70,1.5,2.6,0,256,490,2.5e8
121.5,-210.44,-70,1.5,-2.6,0,256,490,2.5e8
```

`waves moor` turns them into a stiffness about the position at rest:

```console
$ rustscape waves moor rm3/lines.csv --depth 70 --body spar --rest "0 0 -21.29"
    mooring_lines = mooring(spar, ...
...
along x, y and z, the lines pull at rest with -89, 0, -304313 N, and their stiffness there is 26906, 26889, 8367 N/m
```

The chains pull down with 304 kN, the weight of 31 t. So the spar has to be 31 t lighter than the water that it displaces, or it would sink deeper: 855.7 t instead of 886.7 t. Write the bodies again with this mass, in the same sea, and in three motions: along the waves (`surge`), up and down, and tilting (`pitch`). Bodies that tilt need moments of inertia, which no file has; these are rounded from the example of WEC-Sim:

```console
$ rustscape waves write rm3/rm3.h5 --mechanism --motions surge,heave,pitch --repair --mass spar=855666 --inertia "float=2.09e7 2.13e7 3.71e7" --inertia "spar=9.44e7 9.44e7 2.85e7" --sea jonswap --height "2.5 m" --period "8.5 s" --count 60 --soft-start "60 s" -o rm3/plane.scape
...
note: nothing brings a floating body back in surge, so what pushes it at the start moves it away for good; hold it with a `mooring` in `contacts`, and let the waves grow slowly
...
```

`rm3/moored.scape` does that. The float slides on the spar, and the text of the command before stands under `contacts`:

```scape
mechanism moored < plane
    % The float slides on the spar, and three chains hold the spar
    nodes
        rod = foundation.mechanical.translational.translational;  % rod:right
    end
    constraints
        guide = prismatic(spar, float, [0 0 1], on_parent = {[0 0 20.57], 'm'});
    end
    ports
        rod = line(spar, float, on_first = {[0 0 11.29], 'm'}, on_second = {[0 0 0], 'm'});
    end
    contacts
        mooring_lines = mooring(spar, ...
            stiffness = {[26905.86620444784 0.0 3.6239545507196453; ...
                0.0 26889.060243964435 0.0; ...
                3.6239545507196453 0.0 8367.390763433355], 'N/m'}, ...
            coupling = {[0.0 599240.465846478 0.0; ...
                -598890.5710503494 0.0 -30.24131196030021; ...
                0.0 79.72332115197787 0.0], 'N/rad'}, ...
            turning = {[7470339.535634347 2.9103830456733704e-11 1573.6238499335595; ...
                2.9103830456733704e-11 7477413.649681658 0.0; ...
                1573.6238499335595 0.0 1211915.2633410874], 'N*m/rad'}, ...
            force = {[-88.84548974843347 0.0 -304313.46554617956], 'N'}, ...
            moment = {[0.0 -1984.4902070895769 0.0], 'N*m'}, ...
            rest = {[0.0 0.0 -21.29], 'm'});
    end
end
```

`rm3/moored_damper.scape` has the same damper:

```scape
component moored_damper
    % RM3 on its chains, with a damper between its bodies
    components
        bodies = moored;
        brake = plain_damper;
    end
    connections
        connect(bodies.rod, brake.R);
    end
end
```

```console
$ rustscape run rm3 moored_damper --stop "660 s" --interval "120 s" --record brake.work
time [s],brake.work [MJ]
0.0,0.0
120.0,7.4378
240.0,19.9322
360.0,33.3202
480.0,56.5890
600.0,69.5889
...
```

The work after 600 s is 0.5 % less than without moorings. The spar goes up to 1.07 m along the waves and comes back, and it tilts by up to 4.1 degrees. A note says that some reactions of the slide are not unique, because the bodies already stay in one plane; that does no harm.

Do not read more into this than it shows. The table contradicts itself in just these motions, the slow forces that push a real float away are [not in the model](../water.md#drift), and a matrix is right for small motions only. It says how to hold the bodies, and not how strong the chains have to be. For that there are [chains that move](../water.md#moorings). The rest of this page goes on with heave alone.

## 5. A generator instead of the damper

The package [marine](../../packs/marine/docs/start.md) has take-offs with losses: generators that a body drives directly, and hydraulics with a cylinder, accumulators and a motor. This page takes the generator. `driven_generator` has a winding, iron, end stops, and a converter that sets the force and delivers to a line for direct voltage. `rm3/device.scape`:

```scape
component device
    % RM3 with a generator and its converter, up to a line for direct voltage
    parameters
        damping = {1200, 'kN*s/m'};  % Force of the generator for each velocity
    end
    outputs
        absorbed = {0, 'kW'};   % Power that the bodies give, Pm:bottom
        delivered = {0, 'kW'};  % Power that leaves at P and N, Pe:bottom
    end
    nodes
        P = foundation.electrical.electrical;  % P:right
        N = foundation.electrical.electrical;  % N:right
    end
    components
        bodies = two_bodies;
        take_off = marine.systems.driven_generator(damping = damping, F_max = {3000, 'kN'}, ...
            K = {3000, 'V*s/m'}, R_winding = {0.1, 'Ohm'}, L = {20, 'mH'}, R_iron = {400, 'Ohm'}, ...
            travel = {3, 'm'}, P_fixed = {1, 'kW'}, V_drop = {4, 'V'}, R_on = {5, 'mOhm'});
    end
    connections
        connect(bodies.rod, take_off.R);
        connect(take_off.C, *);
        connect(take_off.P, P);
        connect(take_off.N, N);
        connect(take_off.absorbed, absorbed);
        connect(take_off.delivered, delivered);
    end
end
```

The force is again a damping times the speed, but at most 3000 kN. `K` says that the generator has 3000 V at 1 m/s, and needs 1000 A for 3000 kN. The line has to stay above this voltage, and the run would warn otherwise.

The hydraulics connect in the same way, with `R` and `C`. Their usual sizes are for a float of 270 t, so cylinder and accumulators would have to be chosen again for RM3. That is not done here.

## 6. Up to the grid

The power of the generator goes to zero twice in each wave, and a grid does not want that. `rm3/bank.scape` is a store of capacitors on the line. It tells the inverter to take the energy above a lowest voltage within about 15 s, which evens out the waves:

```scape
component bank
    % Capacitors that even out the power, and what the inverter shall take from them
    nodes
        p = foundation.electrical.electrical;  % +:top
        n = foundation.electrical.electrical;  % -:bottom
    end
    parameters
        C = {4, 'F'};           % Capacitance
        R = {20, 'mOhm'};       % Resistance of the capacitors
        u_low = {2700, 'V'};    % Voltage below which the inverter takes nothing
        T = {15, 's'};          % Time in which it takes what is above that
        u_start = {2880, 'V'};  % Voltage at the start
    end
    outputs
        wanted = {0, 'W'};  % Power for the inverter, P:right
        heat = {0, 'W'};    % Loss, heat:right
    end
    variables
        u = {value = u_start, priority = priority.high};  % Voltage of the capacitance
        i = {0, 'A'};
    end
    branches
        i : p.i -> n.i;
    end
    intermediates(Energy = stored)
        inside = C * u^2 / 2;
    end
    intermediates(Energy = lost)
        warmth = heat;
    end
    equations
        i == C * der(u);
        p.v - n.v == u + R * i;
        heat == R * i^2;
        wanted == max(C / 2 * (u^2 - u_low^2), {0, 'J'}) / T;
    end
end
```

`rm3/to_grid.scape` puts everything together, with an inverter for 600 kW, a transformer to 20 kV, a meter, and the grid:

```scape
component to_grid
    % RM3 from the waves to a grid of 20 kV
    components
        converter = device;
        store = bank;
        inverter = energy.converters.inverter(P_n = {600, 'kW'}, V_n = {1700, 'V'}, V_min = {1200, 'V'});
        no_reactive = foundation.signal.sources.constant(c = {0, 'var'});
        transformer = electrical.networks.transformer(S_n = {800, 'kVA'}, V_1 = {20, 'kV'}, V_2 = {1.7, 'kV'});
        meter = energy.systems.electricity_meter;
        grid = electrical.networks.grid(V_n = {20, 'kV'}, S_k = {50, 'MVA'});
    end
    connections
        connect(converter.P, store.p, inverter.p);
        connect(converter.N, store.n, inverter.n, *);
        connect(store.wanted, inverter.P);
        connect(no_reactive.y, inverter.Q);
        connect(inverter.a, transformer.s);
        connect(transformer.p, meter.p);
        connect(meter.n, grid.p);
        connect(transformer.n2, grid.n, *);
    end
end
```

The grid swings 50 times in a second and the sea once in 8 s. With `--phasor`, the solver follows the [amplitudes](../phasors.md) of the 50 Hz instead of each swing:

```console
$ rustscape run rm3 to_grid --phasor "50 Hz" --stop "360 s" --interval "60 s" --record store.u --record meter.energy --energy
time [s],store.u [V],meter.energy [kW*hr]
0.0,2880.0,0.0
60.0,2749.75,0.6918
120.0,2780.08,2.1599
180.0,2781.98,3.1632
240.0,3067.60,4.4543
300.0,2787.25,8.1624
360.0,2740.39,8.9184
...
component                               supplied/J      stored/J  dissipated/J  unresolved/J
converter.bodies                         3.38740e7     8.08390e4     0.00000e0     0.00000e0
converter.take_off.converter             0.00000e0     0.00000e0     5.02619e5     0.00000e0
...
converter.take_off.generator.iron        0.00000e0     0.00000e0     6.21955e5     0.00000e0
converter.take_off.generator.winding     0.00000e0     1.17857e2     4.42288e5     0.00000e0
grid                                     0.00000e0    2.54259e-2     3.21061e7     0.00000e0
inverter                                 0.00000e0     0.00000e0     1.17756e6     0.00000e0
...
store                                    0.00000e0    -1.56934e6     1.53751e4     0.00000e0
transformer                              0.00000e0     6.14088e0     4.96503e5     0.00000e0
total                                    3.38740e7    -1.48838e6     3.53624e7     0.00000e0
...
```

This is the account of the energy, from the bodies to the grid. `unresolved` would show a part that does not say where its energy goes. In these 360 s:

| Energy | MJ | Share |
|---|---|---|
| Taken from the bodies by the generator | 33.79 | |
| Given by the capacitors, which end lower than they began | 1.57 | |
| **Sum** | **35.36** | **100 %** |
| Lost in the iron of the generator | 0.62 | 1.8 % |
| Lost in its winding | 0.44 | 1.3 % |
| Lost in its converter | 0.50 | 1.4 % |
| Lost in the capacitors | 0.02 | 0.0 % |
| Lost in the inverter | 1.18 | 3.3 % |
| Lost in the transformer | 0.50 | 1.4 % |
| **Given to the grid** | **32.11** | **90.8 %** |

The program warns that amplitudes neglect a pulsation if the three phases are not balanced. They are here. You can test it: the same model with every swing of the 50 Hz takes much longer, and over 20 s the meter shows the same energy.

```console
$ rustscape run rm3 to_grid --phasor "50 Hz" --stop "20 s" --interval "20 s" --record meter.energy
time [s],meter.energy [kW*hr]
0.0,0.0
20.0,0.394152
...
$ rustscape run rm3 to_grid --stop "20 s" --interval "20 s" --record meter.energy
time [s],meter.energy [kW*hr]
0.0,0.0
20.0,0.394152
...
```

## 7. The energy of a year

A site is a table of its seas, with the hours of a year that each lasts. **`rm3/made_up_site.csv` is made up.** It describes no place:

```csv
Hs [m],Tp [s],hours [h]
1,6.5,2500
1.5,7.5,2700
2.5,8.5,2200
3.5,10,1000
4.5,11.5,360
```

A study of a year needs many runs. They end at the line for direct voltage, which `rm3/on_a_line.scape` holds at 3000 V, so inverter and transformer are not in it:

```scape
component on_a_line
    % The device on a line whose voltage somebody else holds
    components
        converter = device;
        line = foundation.electrical.sources.dc_voltage(v0 = {3000, 'V'});
    end
    connections
        connect(converter.P, line.p);
        connect(converter.N, line.n, *);
    end
end
```

`rustscape site` puts each sea of the table in the place of the one in the model. The forces depend on the frequency, so it needs the file with the coefficients again:

```console
$ rustscape site rm3 on_a_line --table rm3/made_up_site.csv --coefficients converter.bodies=rm3/rm3.h5 --count 30 --seeds 3 --length "100 s"
absorbed: `converter.absorbed`, the power taken from the waves by the take-off
delivered: `converter.delivered`, the power delivered, after the losses that the model has

  state  height [m]  period [s]  hours  absorbed [kW]  scatter  energy [MWh]  delivered [kW]  scatter  energy [MWh]
      1           1         6.5   2500    18.61 +- 12     27 %         46.54     16.87 +- 12     29 %         42.17
      2         1.5         7.5   2700    38.93 +- 23     24 %         105.1     36.45 +- 22     25 %         98.42
      3         2.5         8.5   2200      111 +- 42     15 %         244.1       106 +- 41     15 %         233.2
      4         3.5          10   1000   173.2 +- 140     33 %         173.2    166.2 +- 140     34 %         166.2
      5         4.5        11.5    360    219.5 +- 93     17 %         79.03     210.9 +- 90     17 %         75.94

energy absorbed in 8760 h: 648 +- 110 MWh, on average 73.98 kW
energy delivered in 8760 h: 616 +- 110 MWh, on average 70.32 kW
...
```

Each energy is mean power times hours. The numbers after `+-` say how sure the means are: three short seas for each state are few. Without the last three options, each state has 5 seas of 200 waves, and each mean is over 1150 s. That took three minutes on a laptop. We ran it by hand, and no test repeats it:

| Height | Period of the peak | Hours | Absorbed | Delivered | Energy delivered |
|---|---|---|---|---|---|
| 1 m | 6.5 s | 2500 | 18 ± 0.98 kW | 16.3 ± 0.94 kW | 41 MWh |
| 1.5 m | 7.5 s | 2700 | 44.5 ± 4.7 kW | 41.9 ± 4.5 kW | 113 MWh |
| 2.5 m | 8.5 s | 2200 | 128 ± 20 kW | 123 ± 20 kW | 270 MWh |
| 3.5 m | 10 s | 1000 | 182 ± 21 kW | 175 ± 21 kW | 175 MWh |
| 4.5 m | 11.5 s | 360 | 251 ± 21 kW | 242 ± 20 kW | 87 MWh |
| **Year** | | **8760** | | **78.3 kW** | **686 ± 43 MWh** |

The rare high seas count for much: the last two states have 16 % of the hours and 38 % of the energy. They are also the ones in which linear theory is worst.

## 8. The best setting

1200 kN s/m was only the value of the example. With `--vary`, the command searches the damping with the most energy in a year. Try it first with the plain damper and with regular waves, which takes seconds:

```console
$ rustscape site rm3 damped --table rm3/made_up_site.csv --coefficients bodies=rm3/rm3.h5 --sea regular --vary "brake.damping = 1000 .. 10000 kN*s/m" --starts 1 --tolerance 0.01
The best design:
  brake.damping = 6322.36 kN*s/m
...
Energy of `brake.absorbed` in a year:
  with the values of the model: 1455 MWh
  with the best design: 2506 MWh
...
```

**Neither number is one for the site.** A regular wave with the significant height carries twice the energy of the sea, and it has a single period, while a sea also has the shorter waves that want less damping. This search shows the direction: more than 1200 kN s/m. Without `--sea regular`, the command searches in irregular seas and computes the best design again in others that the search did not see. That takes much longer.

For the generator with its losses we ran the year of step 7 with the usual long seas for five dampings, again by hand, about three minutes each. All of them met the same seas:

| `converter.damping` | Absorbed | Delivered |
|---|---|---|
| 1200 kN s/m | 721 MWh | 686 MWh |
| 2000 kN s/m | 875 MWh | 832 MWh |
| 3000 kN s/m | 958 MWh | 904 MWh |
| **4000 kN s/m** | 983 MWh | **919 MWh** |
| 5000 kN s/m | 981 MWh | 907 MWh |

So the best damping is near 4000 kN s/m, and 3000 kN s/m gives only 1.6 % less, with less force. That is the more sensible choice: a smaller force needs a smaller generator, and nothing here counts its price. To run one of them, add `--set "converter.damping=3000 kN*s/m"` to the command of step 7.

This is one damping for the whole year. The best one differs from sea to sea: state by state, of these five, 1200 kN s/m is the best in the lowest waves, and 5000 kN s/m in the highest. A machine that adapts gets more. Control can also bring a body closer to resonance; the [guide of marine](../../packs/marine/docs/start.md) shows how, and why linear theory then promises too much.

## 9. What this does not tell

**What was compared with another program.** WEC-Sim stores results for RM3 with the damper of 1200 kN s/m, in heave. In a regular wave and an irregular sea, the float differs from them by at most 0.8 % of its largest motion, the spar by 1.3 % and the force by 1.4 %. For these cases the forces from one body to the other were left out, as WEC-Sim did. This page has them, and with them the spar moves about a third more. The [guide](../water.md#compared-with-wec-sim) has all numbers, also for two cases with a coarser memory, which are 3 % away for a known reason.

The comparison used the whole file of coefficients, and not the shorter one of this page.

**What was not compared.** Everything else: the seas of this page, the moored bodies, the generator, the grid, and the energy of a year. Their numbers follow from the equations, and the accounts of energy close, but no measurement or other program stands behind them. No real converter was measured.

**What is missing in the physics:**

- Large motions. In the higher seas the float moves by much more than a fifth of its size. The command warns in four of the five states of the long study. The true power there is likely less.
- Friction and eddies in the water. The plate at the foot of the spar makes many, and they take energy. `drag` in a [mechanism](../multibody.md#waves-currents-and-drag) can add them, but needs a coefficient that we do not have.
- Storms. A real machine stops above some height, and this one never does.
- The moment when it fails, repairs, the cable to the shore, and all costs.
- In the year, inverter and transformer. In step 6, what comes after the line lost 5.0 % of what they got, in one sea. In low seas the share is larger, because a part of the losses is always there.

So take the energy of the year as the answer to "which design is better", and not as a forecast.

## What next

- [Bodies in water waves](../water.md) has all options, other files of coefficients, the pressure on the real shape, and chains.
- [Power from waves](../../packs/marine/docs/start.md) has hydraulics, and reactive and latching control.
- [The best design](../command-line.md#the-best-design) explains what a search can do.
