# Tutorial

This tutorial builds three models: a circuit from ready parts, a charger with a component of its own and an event, and a cup of tea in a domain that does not exist yet. It takes about half an hour.

Install the `rustscape` command first, from its [source](../install.md#from-the-source), and work in a copy of this directory, which contains all the files. Lines with `$` are what you type. The numbers shown here are rounded, and `...` stands for lines left out.

## 1. A circuit

A capacitor is charged through a resistor. This is `circuit/rc.scape`:

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;

component rc
    % A capacitor that is charged through a resistor
    parameters
        R = {2, 'kOhm'};    % Resistance in series
        C = {1, 'uF'};      % Capacitance
        supply = {9, 'V'};  % Voltage of the source
    end
    components
        battery = dc_voltage(v0 = supply);
        series = resistor(R = R);
        store = capacitor(c = C);
        ground = reference;
    end
    connections
        connect(battery.p, series.p);
        connect(series.n, store.p);
        connect(store.n, battery.n, ground.V);
    end
end
```

The parts come from the built-in library. `connect` joins their terminals, and `reference` is the point at zero volts that every circuit needs.

Look for mistakes, without simulating yet:

```console
$ rustscape check circuit
1 file, 0 errors, 0 warnings or notes
```

Then simulate 10 ms and show the voltage of the capacitor every 2 ms:

```console
$ rustscape run circuit/rc.scape --stop "10 ms" --interval "2 ms" --record store.vc
time [s],store.vc [V]
0.0,0.0
0.002,5.6891
0.004,7.7820
0.006,8.5519
0.008,8.8352
0.01,8.9394
```

The time constant is 2 kOhm times 1 uF, which is 2 ms. After that time the voltage has reached 1 - 1/e of 9 V, or 5.689 V. Without `--record`, the table has all variables; without `--interval`, a row for each step of the solver.

### Other values

A model can be run with other values without changing its file. Each value has a unit:

```console
$ rustscape run circuit/rc.scape --stop "10 ms" --interval "5 ms" --record store.vc --set "R=4.7 kOhm"
time [s],store.vc [V]
0.0,0.0
0.005,5.8938
0.01,7.9280
```

Parts of the model are reached with a point. Here the capacitor starts with 4 V and has a small resistance in series:

```console
$ rustscape run circuit/rc.scape --stop "10 ms" --interval "5 ms" --record store.vc --set "store.vc=4 V" --set "store.r=100 Ohm"
time [s],store.vc [V]
0.0,4.0
0.005,8.5377
0.01,8.9573
```

A unit that does not fit is an error, not a wrong result:

```console
$ rustscape run circuit/rc.scape --set "R=5 mA"
error[unit-mismatch]: cannot set `R` in `kOhm` to a value in `mA`
  override of `R`:1:1: has unit mA
    | 5 mA
    | ^
  circuit/rc.scape:7:13: is declared with unit kOhm
```

The code in brackets is explained in the [list of messages](../language/diagnostics.md).

### Where the energy goes

Write the whole run to a file, and ask for the energy account:

```console
$ rustscape run circuit/rc.scape --stop "1 s" --output rc.csv --energy
component    supplied/J      stored/J  dissipated/J  unresolved/J
battery      8.10003e-5     0.00000e0     0.00000e0     0.00000e0
series        0.00000e0     0.00000e0    4.05000e-5     0.00000e0
store         0.00000e0    4.05000e-5   2.60333e-10     0.00000e0
total        8.10003e-5    4.05000e-5    4.05003e-5     0.00000e0
```

Half of the energy is lost in the resistor. That does not depend on the resistance; try it with `--set`. The capacitor has no losses. The tiny one in its row is the error of the solver, and it shrinks with `--rtol`. The file `rc.csv` opens in any spreadsheet. With `rc.parquet` instead, tools for data analysis read it with names and units.

## 2. A component of your own, and an event

Now the capacitor is charged from an alternating voltage. That needs a diode. The library has one, `foundation.electrical.elements.diode`, but this one is our own, to show how a component is written. It is called `rectifier`, because `diode` would be ambiguous next to the import of all elements. This is `charger/rectifier.scape`:

```scape
component rectifier < foundation.electrical.branch
    % Lets current pass from p to n above a small voltage
    parameters
        forward = {0.6, 'V'};  % Voltage at which it begins to conduct
        on = {0.1, 'Ohm'};     % Resistance while it conducts
        off = {1, 'MOhm'};     % Resistance while it blocks
    end
    equations
        if v > forward
            v == forward + on * (i - forward / off);
        else
            v == off * i;
        end
    end
end
```

`foundation.electrical.branch` supplies two terminals `p` and `n`, the current `i` and the voltage `v`. Only the relation between `i` and `v` is missing, and it differs on both sides of a threshold. The equations are chosen so that both agree at the threshold; a diode has no sudden jump of current.

The source works in the same way, in `charger/wave.scape`:

```scape
component wave < foundation.electrical.branch
    % A voltage that swings around zero
    parameters
        height = {12, 'V'};      % Highest voltage
        frequency = {50, 'Hz'};  % Swings per second
    end
    equations
        v == height * sin(2 * pi * frequency * time);
    end
end
```

The third component changes at a moment. The lamp in `charger/lamp.scape` is off until its voltage is high enough, and then stays on:

```scape
component lamp < foundation.electrical.branch
    % A lamp that is switched on once the voltage is high enough
    parameters
        level = {10, 'V'};  % Voltage that switches it on
        R = {200, 'Ohm'};   % Resistance when it is on
    end
    variables(Event = true)
        lit = 0;  % 1 when it is on
    end
    events
        when edge(v > level)
            lit = 1;
        end
    end
    equations
        i == lit * v / R;
    end
end
```

`lit` is an event variable: it keeps its value until an event gives it another. `edge(v > level)` is the moment at which the condition becomes true. [Events, modes and the past](../language/events.md) has more about this.

`charger/charger.scape` connects the parts:

```scape
import foundation.electrical.elements.*;

component charger
    % Fills a capacitor from an alternating voltage and lights a lamp
    components
        source = wave;
        valve = rectifier;
        limit = resistor(R = {10, 'Ohm'});
        store = capacitor(c = {470, 'uF'});
        light = lamp;
        ground = reference;
    end
    connections
        connect(source.p, valve.p);
        connect(valve.n, limit.p);
        connect(limit.n, store.p, light.p);
        connect(source.n, store.n, light.n, ground.V);
    end
end
```

The three new components are found because they are in the same directory, the root of the names. As a directory can have several components, `run` needs the name of the one to simulate:

```console
$ rustscape run charger charger --stop "80 ms" --interval "20 ms" --record store.vc --record light.lit
time [s],store.vc [V],light.lit [1]
0.0,0.0,0.0
0.02,7.2418,0.0
0.04,9.2202,0.0
0.06,8.6619,1.0
0.08,8.1906,1.0
```

The lamp went on somewhere between 40 and 60 ms. The solver finds the moment itself. With `--events`, the table has the values just before and just after each event:

```console
$ rustscape run charger charger --stop "60 ms" --interval "20 ms" --events --record store.vc --record light.lit
time [s],store.vc [V],light.lit [1]
...
0.045949,10.0000,0.0
0.045949,10.0000,1.0
...
0.06,8.6619,1.0
```

The other events are those of the diode, which begins and ends to conduct in each period. `--summary` lists what caused the events, which helps to find out why a run is slow:

```console
$ rustscape run charger charger --stop "100 ms" --output charger.csv --summary
...
most frequent causes of events:
  12 x the condition `valve.v > valve.forward` in `valve` (charger/rectifier.scape:10:13)
  1 x the event on `light.v > light.level` in `light` (charger/lamp.scape:11:19)
```

## 3. A domain of your own

A domain says what is shared at a connection. In a circuit, connected terminals have the same voltage, and the currents into a junction add up to zero. Heat works in the same way with temperature and heat flow. This is `cooling/heat.scape`:

```scape
domain heat
    % Heat that flows between things of different temperature
    variables
        T = {value = {20, 'degC'}, nominal = {300, 'K'}};  % Temperature
    end
    variables(Balancing = true)
        q = {0, 'W'};  % Heat flow
    end
end
```

Balancing marks what adds up to zero. Three components use the domain. `cooling/body.scape` stores heat:

```scape
component body
    % Something that stores heat and has the same temperature everywhere
    parameters
        mass = {0.3, 'kg'};
        c = {4.18, 'kJ/(kg*K)'};  % Heat needed for each kilogram and kelvin
    end
    nodes
        surface = heat;
    end
    variables
        T = {value = {90, 'degC'}, priority = priority.high};
        q = {0, 'W'};  % Heat that flows in
    end
    branches
        q : surface.q -> *;
    end
    equations
        T == surface.T;
        q == mass * c * der(T);
    end
end
```

`branches` says where the flow `q` goes: from the terminal `surface` to `*`, which means that it stays in the component. `der(T)` is the rate of change of the temperature. With `priority.high`, the temperature at the start is certainly met.

`cooling/wall.scape` lets heat pass:

```scape
component wall
    % Lets heat pass in proportion to the difference of temperatures
    parameters
        G = {0.5, 'W/K'};  % Heat flow for each kelvin
    end
    nodes
        a = heat;
        b = heat;
    end
    variables
        q = {0, 'W'};  % Heat that flows from a to b
    end
    branches
        q : a.q -> b.q;
    end
    equations
        q == G * (a.T - b.T);
    end
end
```

`cooling/room.scape` keeps its temperature:

```scape
component room
    % Air that keeps its temperature, however much heat arrives
    parameters
        T = {20, 'degC'};
    end
    nodes
        air = heat;
    end
    variables
        q = {0, 'W'};  % Heat that flows in
    end
    branches
        q : air.q -> *;
    end
    equations
        air.T == T;
    end
end
```

And `cooling/cup.scape` is the whole:

```scape
component cup
    % Tea that cools down in a room
    components
        tea = body;
        china = wall;
        kitchen = room;
    end
    connections
        connect(tea.surface, china.a);
        connect(china.b, kitchen.air);
    end
end
```

A check of the files does not show whether a model is complete. With `--model`, the command also builds the whole model and solves for its start:

```console
$ rustscape check cooling --model cup
5 files, 0 errors, 0 warnings or notes
```

A wall alone is no complete model, because nothing determines the temperatures on its sides:

```console
$ rustscape check cooling --model wall
error[too-many-equations]: `a`, `b` have 2 equations for only 1 unknowns: q
...
```

The tea in the cup needs about an hour to be drinkable, or half of it with a thin cup:

```console
$ rustscape run cooling cup --stop "1 hr" --interval "20 min" --record tea.T
time [s],tea.T [degC]
0.0,90.0
1200.0,63.3812
2400.0,46.8847
3600.0,36.6613
$ rustscape run cooling cup --stop "1 hr" --interval "20 min" --record tea.T --set "china.G=1 W/K"
time [s],tea.T [degC]
0.0,90.0
1200.0,46.8847
2400.0,30.3255
3600.0,23.9657
```

## 4. A uniform style

`fmt` arranges files in the standard style. It changes only white space. With `--check` it changes nothing and lists the files that need it; here there are none:

```console
$ rustscape fmt circuit charger cooling --check
```

## What next

- [The tutorial for users of Verilog-A](verilog-a.md) uses modules in Verilog-A, alone and as parts of a circuit.
- [Gears and a controller for a robot arm](robot-arm.md) lets the command find the best design, and explains the answer.
- [Parameters from a measurement](measurement.md) finds the thermal resistance of a battery cell, and what the measurement does not tell.
- [A wave energy converter](wave-energy.md) goes from the sea over two floating bodies and a generator to the grid, and to the energy of a year.
- [A quadcopter](quadcopter.md) goes from the numbers of data sheets to the flight time, the losses, a weak cell, and the numbers for a flight simulator.
- [A crane in a notebook](notebook.md) builds, runs, fits and improves a model in Python, with sliders for a run that goes on.
- [Tests of models](../model-tests.md) keep a model doing what it does; the models of this tutorial have some.
- [How models are written](../language/reference.md) explains the whole language.
- [The command line](../command-line.md) describes exit codes and output for scripts.
- `rustscape run --help` lists all options.
