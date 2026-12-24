# SPICE netlists

rustscape reads SPICE netlists, runs the analyses that they ask for, and offers their circuits and subcircuits as components of its equation model. The syntax is that of ngspice; [dialects](#dialects) choose where other programs give the same text another meaning.

```sh
rustscape run filter.cir --analysis ac --record "v(out)" -o response.csv
```

```rust
use rustscape::session::{Computed, Netlist};

let netlist = Netlist::open("filter.cir", &Default::default())?;
for analysis in netlist.analyses() {
    match netlist.run(analysis, &netlist.options(analysis))? {
        Computed::Table(table) => table.save("response.csv")?,
        Computed::Run(results) => println!("{} steps", results.len()),
        _ => {}
    }
}
```

Nothing is dropped silently. What could change the circuit and is not supported is an error; what could not is a warning. Both name the directive or element and its line. Semiconductors are not supported yet.

Circuits with resistors, capacitors, inductors, couplings, all sources, switches and lines are compared with ngspice 47 in the tests. The results agree within 0.1 percent.

## Text

| Feature | Read |
|---|---|
| Title | The first line, whatever it contains; `.title` replaces it |
| Continuation | Lines that begin with `+`, also after comments and empty lines |
| Comments | Lines that begin with `*`, and the rest after `;`. With ngspice also after `$` that follows a blank or comma, and after `//` |
| Letters | Capital and small letters are the same, except in names of files |
| End | Everything after `.end` is ignored |
| Numbers | `t g meg k m u n p f a` and `mil`, with any unit after them: `10kOhm`, `4.7uF`. `µ` is `u`. `1mil` is 25.4e-6 |
| Expressions | In `{ }` or `' '`; after `=` also without. A single word such as `2*r` needs no brackets |
| Other encodings | A file that is not UTF-8 is read as Latin-1 |

## Directives

| Directive | Read |
|---|---|
| `.subckt`, `.macro`, `.ends`, `.eom` | With default parameters, with or without `params:`. Definitions can be nested and are then local. A use can stand before the definition |
| `.param`, `.params`, `.parameter` | Several in a line, in any order; the last definition of a name counts |
| `.func`, `.function` | `.func f(x, y) {x + y}` |
| `.model` | With and without brackets. Types: `r`, `res`, `c`, `cap`, `l`, `ind`, `sw`, `vswitch`, `csw`, `iswitch` |
| `.include`, `.inc`, `.incl` | One file |
| `.lib` | A file and a section, or a section of a library with `.endl` |
| `.global` | Nodes that are the same in all subcircuits |
| `.ic` | `v(node)=value`: held while the operating point before a run is searched. With `uic`, the voltage at the start |
| `.nodeset` | A first guess for an operating point |
| `.temp` | One temperature in degrees Celsius |
| `.options`, `.option`, `.opt` | `temp`, `tnom`, `reltol`; others are ignored with a warning |
| `.op` | An operating point |
| `.dc` | One or two quantities: a source or resistor of the circuit, a parameter, or `temp`. The first changes fastest |
| `.ac` | `dec`, `oct`, `lin` |
| `.tran` | `step stop [start [longest step]] [uic]` |
| `.title`, `.end` | See above |

These are ignored with a warning, because they only choose other output or other analyses: `.print`, `.plot`, `.save`, `.probe`, `.meas`, `.measure`, `.four`, `.fourier`, `.noise`, `.sens`, `.tf`, `.pz`, `.disto`, `.sp`, `.hb`, `.pss`, `.width`, `.step`, `.mc`, `.wcase`, `.wave`, `.backanno`, `.net`, `.savebias`, `.loadbias`, `.csparam`, `.machine`, `.tf2`, `.view`, `.watch`, `.stimlib`, `.text`, and everything from `.control` to `.endc`. Every other directive is an error.

## Elements

| Letter | Element | Read |
|---|---|---|
| `R` | Resistor | A value, also an expression of voltages, currents and `time`; or a model with `rsh`, `l`, `w`, `defl`, `defw`, `narrow`, `short`. `tc1`, `tc2`, `tc=a,b`, `m`, `scale`, `temp`, `dtemp` |
| `C` | Capacitor | A value or a model with `cap` or `cj`, `cjsw`, `l`, `w`, `defl`, `defw`, `narrow`, `short`. `ic` and the options of `R` |
| `L` | Inductor | A value or a model with `ind`. `ic` and the options of `R` |
| `K` | Coupling | Two or more inductors and a factor from -1 to 1. With 1 between all of them, the transformer has no leakage |
| `V`, `I` | Independent source | `dc`, `ac size phase`, and the waveforms below; `m` for `I` |
| `E`, `G` | Source controlled by a voltage | A gain, `poly(n)`, `value={}`, `vol=`, `cur=`, `table {x} = (x, y) ...`; `m` for `G` |
| `F`, `H` | Source controlled by a current | A gain, `poly(n)`, `value={}`; `m` for `F` |
| `B` | Behavioural source | `v=` or `i=` with `tc1`, `tc2`, `m`, `temp`, `dtemp` |
| `S`, `W` | Switch controlled by a voltage or current | `on` and `off`; models `sw` with `vt`, `vh` and `csw` with `it`, `ih`, both with `ron`, `roff`. `vswitch` and `iswitch` with `von`, `voff` or `ion`, `ioff` change gradually, as in PSpice |
| `T` | Line without losses | `z0` with `td`, or with `f` and `nl` |
| `X` | Subcircuit | Nodes, name, and parameters with or without `params:` |

`D`, `Q`, `J`, `M`, `Z`, `O`, `U`, `A`, `N`, `P` and `Y` give the error `unsupported-element`. So do options that are not in this table, with the code `unsupported`.

| Waveform | Values |
|---|---|
| `pulse` | Two levels, delay, rise, fall, width, period, number of pulses |
| `sin` | Middle, size, frequency, delay, damping, phase |
| `exp` | Two levels, begin and time constant of the rise, the same for the fall |
| `sffm` | Middle, size, carrier, modulation index, signal frequency, delay, two phases |
| `am` | Middle, size, modulation, signal frequency, carrier, delay, two phases |
| `pwl` | Pairs of time and value, with `r` for the time from which they repeat and `td` for a delay |

Missing values have the defaults of ngspice, which depend on the step and end of `.tran`.

## Expressions

Operators, from strong to weak: `**` and `^`; `-`, `+` and `!` before a value; `*`, `/`, `\` (whole part of a quotient), `%`; `+`, `-`; comparisons; `&&`; `||`; `? :`.

| | |
|---|---|
| Functions | `sin cos tan asin acos atan arctan sinh cosh tanh asinh acosh atanh exp ln log log10 abs sqrt floor ceil sgn int nint round min max limit pow pwr atan2 hypot u stp u2 uramp if ternary_fcn table tbl pwl`, and those of `.func` |
| Constants | `pi e c boltz echarge planck kelvin`; `temper` is the temperature in degrees Celsius |
| Only in elements | `v(a)`, `v(a,b)`, `i(v1)` also of other elements, `time`, `ddt()` |

`log` is the natural logarithm. In elements, a power of a negative number with a broken exponent is zero; in parameters, a power is one of the absolute value. `v(x1.out)` and `i(x1.r2)` look into a subcircuit.

A name that a subcircuit does not define comes from where the subcircuit is used, as in ngspice.

Random functions such as `gauss` and `agauss` are errors, because the same netlist always has the same result.

## Dialects

| | `ngspice` | `ltspice` | `pspice` |
|---|---|---|---|
| `a^b` | Power | Exactly one of both is true | Power |
| `4k7` | Error | 4700 | Error |
| `$` and `//` | Begin a comment | No comment | No comment |
| `.tran 1m` | Error | The end of the run | Error |
| `.tran 0 1m` | Error | A step is chosen | A step is chosen |
| `temp` in expressions | No name | The temperature | The temperature |
| `.lib file` | A section, unless in quotes | Reads the file | Reads the file |

A dialect changes only these points. It does not make all netlists of the program readable.

## Results

| SPICE | Name in rustscape |
|---|---|
| `v(out)` | `out.v` |
| `v(x1.out)` | `x1.out.v` |
| `i(r1)`, `i(x1.r1)` | `r1.i`, `x1.r1.i` |
| The voltage over `r1` | `r1.v` |

Both ways of writing can be used to choose what is recorded. A node with a name that a variable cannot have gets a similar one: `+5v` becomes `n_5v`. The current of an element enters at its first node.

`.op` gives one row, `.dc` one for each value, with the changed quantities in front. `.ac` gives one row for each frequency, with `.re` and `.im` for the real and imaginary part. It adds the responses to all sources with an `ac` value.

`.tran` gives a row for each step of the solver. The longest step is that of the directive, otherwise the smaller one of the printed step and a fiftieth of the time. With a start other than zero, the first row is that of the first step after it.

## Differences from ngspice

- A switch changes at the exact moment at which its control crosses the threshold. In ngspice, this moment depends on the steps.
- `table` is made of straight lines; ngspice rounds its corners slightly.
- `u(0)` is 0, not 0.5.
- `ddt()` follows the derivative of the solution, without the delay of a step.
- Between the values of a `.dc`, only switches remember their state. Each operating point is searched anew.
- A node without a connection to the reference is allowed if capacitors determine its voltage. A pin that nothing is connected to gets 1e12 Ohm to node 0.

## Limits

| | |
|---|---|
| All files together | 16 MiB, 2 000 files, 500 000 statements |
| Files in files | 32 levels |
| Definitions in definitions | 20 levels |
| Subcircuits in subcircuits | 50 levels |
| Elements of the finished circuit | 100 000 |
| Coupled inductors | 100 in a group |
| Expressions | 300 levels, 60 brackets, 20 million operations for a netlist |
| Values of a sweep, frequencies | 10 million, and 50 million numbers in the table |
| Messages | 100 errors and 100 warnings |

A netlist can include files only from its own directory, those below it, and directories that were named with `--library` or `Options::libraries`. Links that lead elsewhere are refused.
