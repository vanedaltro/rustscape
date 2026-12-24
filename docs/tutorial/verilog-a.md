# Tutorial for users of Verilog-A

This page is for people who know Verilog-A. It simulates a program, uses a module of it in a circuit of Scape, and uses parts of the library in a module. The [tutorial](README.md) introduces Scape itself. Work in a copy of this directory, which contains all the files; lines with `$` are what you type, and numbers are rounded.

## 1. A program

A diode charges a capacitor from an alternating voltage. This is `verilog/rectifier.va`:

```verilog
`include "disciplines.vams"
`include "constants.vams"

module junction(a, c);
    inout a, c;
    electrical a, c;
    (* desc = "saturation current", units = "A" *)
    parameter real is = 10f from (0:inf);
    (* desc = "emission coefficient" *)
    parameter real n = 1 from [0.5:10];
    (* desc = "capacitance without a voltage", units = "F" *)
    parameter real cj = 5p from [0:inf);

    analog begin
        I(a, c) <+ is * (limexp(V(a, c) / (n * $vt)) - 1);
        I(a, c) <+ ddt(cj * V(a, c));
    end
endmodule

module rectifier;
    electrical in, out, gnd;
    ground gnd;
    parameter real height = 5;
    parameter real load = 1k from (0:inf);

    junction d(in, out);
    analog begin
        V(in, gnd) <+ height * sin(2 * `M_PI * 50 * $abstime);
        I(out, gnd) <+ V(out, gnd) / load;
        I(out, gnd) <+ ddt(100u * V(out, gnd));
    end
endmodule
```

The standard files are always there. Look for mistakes, then simulate three periods:

```console
$ rustscape check verilog/rectifier.va
1 file, 0 errors, 0 warnings or notes
$ rustscape run verilog/rectifier.va rectifier --stop "60 ms" --interval "20 ms" --record out.V
time [s],out.V [V]
0.0,0.00000785
0.02,3.7078
0.04,3.7078
0.06,3.7078
```

There is no netlist: the uppermost module is the circuit, and its nets have their access function in the name. The file has two modules, but its name is that of one of them, so `rectifier` could be left out.

Values are written as in the language, and those of instances have their path in front. A range is checked:

```console
$ rustscape run verilog/rectifier.va --stop "60 ms" --interval "20 ms" --record out.V --set load=100 --set d.n=2
time [s],out.V [V]
0.0,0.000000785
0.02,0.83135
0.04,0.83135
0.06,0.83135
$ rustscape run verilog/rectifier.va --set d.n=0
error[parameter-range]: the parameter `n` of `overridden.top.d` cannot be 0.0, only a value from [0.5:10]
...
```

## 2. A module in a circuit of Scape

Give the file with `--verilog`, and its modules are components, with their ports as nodes. `verilog/supply.scape` has the same circuit, but all parts except the diode come from the library:

```scape
import foundation.electrical.elements.*;

component supply
    % The same circuit with the parts of the library
    parameters
        height = {5, 'V'};
        load = {1, 'kOhm'};
    end
    components
        source = foundation.electrical.sources.ac_voltage(amp = height, frequency = {50, 'Hz'});
        d = junction(is = {1e-14, 'A'}, cj = {5, 'pF'});
        store = capacitor(c = {100, 'uF'});
        lamp = resistor(R = load);
        ground = reference;
    end
    connections
        connect(source.p, d.a);
        connect(d.c, store.p, lamp.p);
        connect(source.n, store.n, lamp.n, ground.V);
    end
end
```

The attribute `units` of a parameter says what it is measured in, so that values are converted: 5 pF arrive as 5e-12. A plain number is taken in that unit. The result is the same:

```console
$ rustscape run verilog/supply.scape --verilog verilog/rectifier.va --stop "60 ms" --interval "20 ms" --record store.vc
time [s],store.vc [V]
0.0,0.0
0.02,3.7078
0.04,3.7078
0.06,3.7078
```

A value with a wrong unit is an error, which shows both places:

```console
$ rustscape run verilog/supply.scape --verilog verilog/rectifier.va --set "d.is=2 mV"
error[unit-mismatch]: cannot set `is` in `A` to a value in `mV`
  override of `d.is`:1:1: is a number with unit mV
    | 2 mV
    | ^
  verilog/rectifier.va:8:20: is declared here
```

## 3. Parts of the library in a module

The reverse works as well. The names of the library contain points, so they are written as escaped names, with a space at the end. This is `verilog/filter.va`:

```verilog
`include "disciplines.vams"

module filter;
    electrical in, out, gnd;
    ground gnd;

    \foundation.electrical.sources.dc_voltage #(.v0(5)) source(.p(in), .n(gnd));
    \foundation.electrical.elements.resistor #(.R(2k)) series(.p(in), .n(out));
    \foundation.electrical.elements.capacitor #(.c(1u)) store(.p(out), .n(gnd));
endmodule
```

Values for parts in Scape are in SI units. The program needs a project around it, here the directory with the other file:

```console
$ rustscape run verilog filter --verilog verilog/filter.va --stop "4 ms" --interval "2 ms" --record out.v
time [s],out.v [V]
0.0,0.0
0.002,3.1606
0.004,4.3233
```

The voltage of a net is `out.v` here instead of `out.V`, because it is shared with components of Scape.

## 4. A discipline of your own

`electrical`, `magnetic`, `thermal`, `kinematic`, `kinematic_v`, `rotational` and `rotational_omega` have a domain in the library. For any other discipline, name the domain: `--discipline hydraulic=pumps.fluid`.

## What next

- [Verilog-A](../language/verilog-a.md) lists what is supported, clause by clause, and how both languages work together.
- [The command line](../command-line.md) describes exit codes and output for scripts.
