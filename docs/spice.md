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

C, C++, Python and Lua have [the same operations](bindings.md#netlists).

Nothing is dropped silently. What could change the circuit and is not supported is an error; what could not is a warning. Both name the directive or element and its line.

All elements are compared with ngspice 47 in the tests, and the results agree within 0.1 percent. For each kind of diode and transistor, that covers currents and small signals in all regions at several temperatures, more than 900 curves together; [some points](#differences-from-ngspice) differ on purpose. A subcircuit can also be [a part of a model in Scape](#subcircuits-in-scape).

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
| `.model` | With and without brackets. Types: `r`, `res`, `c`, `cap`, `l`, `ind`, `sw`, `vswitch`, `csw`, `iswitch`, `d`, `npn`, `pnp`, `njf`, `pjf`, `nmos`, `pmos` |
| `.include`, `.inc`, `.incl` | One file |
| `.lib` | A file and a section, or a section of a library with `.endl` |
| `.global` | Nodes that are the same in all subcircuits |
| `.ic` | `v(node)=value`: held while the operating point before a run is searched. With `uic`, the voltage at the start |
| `.nodeset` | A first guess for an operating point: nodes of the circuit itself are held at these voltages until a point is found, then released. This chooses between several solutions |
| `.temp` | One temperature in degrees Celsius |
| `.options`, `.option`, `.opt` | `temp`, `tnom`, `reltol`, and `gmin`, the conductance across each junction (1e-12 S); others are ignored with a warning |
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
| `D` | Diode | Anode, cathode, model, and an area; `area`, `pj` |
| `Q` | Bipolar transistor | Collector, base, emitter, a substrate if there is one, model, and an area; `area` |
| `J` | Junction field-effect transistor | Drain, gate, source, model, and an area; `area` |
| `M` | MOS field-effect transistor | Drain, gate, source, bulk, model of level 1, 2 or 3; `l`, `w`, `ad`, `as`, `pd`, `ps`, `nrd`, `nrs` |
| `T` | Line without losses | `z0` with `td`, or with `f` and `nl` |
| `X` | Subcircuit | Nodes, name, and parameters with or without `params:` |

`A`, `N`, `O`, `P`, `U`, `Y` and `Z` give the error `unsupported-element`. So do options that are not in this table, with the code `unsupported`.

| Waveform | Values |
|---|---|
| `pulse` | Two levels, delay, rise, fall, width, period, number of pulses |
| `sin` | Middle, size, frequency, delay, damping, phase |
| `exp` | Two levels, begin and time constant of the rise, the same for the fall |
| `sffm` | Middle, size, carrier, modulation index, signal frequency, delay, two phases |
| `am` | Middle, size, modulation, signal frequency, carrier, delay, two phases |
| `pwl` | Pairs of time and value, with `r` for the time from which they repeat and `td` for a delay |

Missing values have the defaults of ngspice, which depend on the step and end of `.tran`.

## Diodes and transistors

All four also take `m` for devices in parallel, `temp` or `dtemp` for the temperature, and `ic` for voltages at the start of a run with `uic`. `off` is read, but the search for an operating point does not need it.

| Type | Read, with other names in brackets | Ignored with a warning, among others |
|---|---|---|
| `d` | `is` (`js`), `jsw`, `n`, `ns`, `rs`, `trs1` (`trs`, `tc1`), `trs2` (`tc2`), `tt`, `ttt1`, `ttt2`, `cjo` (`cj0`, `cj`), `vj` (`pb`), `m` (`mj`), `tm1`, `tm2`, `cjp` (`cjsw`), `php`, `mjsw`, `fc`, `fcs`, `ikf` (`ik`), `ikr`, `eg`, `xti`, `isr`, `nr`, `bv`, `ibv`, `nbv`, `tcv` (`tbv1`), `kf`, `af` | `tlev`, `tlevc`, `cta`, `ctp`, `tpb`, `tphp`, `vp`, `rsw`, `lm`, `lp`, `wm`, `wp`, `xom`, `xoi`, `xm`, `xp`, `jtun`, `jtunsw`, `ntun`, `xtitun`, `keg`, `fv_max`, `bv_max`, `id_max`, `te_max`, `pd_max`, `rth0`, `cth0` |
| `npn`, `pnp` | `is`, `bf`, `nf`, `vaf` (`va`), `ikf` (`ik`), `ise`, `ne`, `br`, `nr`, `var` (`vb`), `ikr`, `isc`, `nc`, `nkf` (`nk`), `rb`, `irb`, `rbm`, `re`, `rc`, `cje`, `vje` (`pe`), `mje` (`me`), `tf`, `xtf`, `vtf`, `itf`, `cjc`, `vjc` (`pc`), `mjc` (`mc`), `xcjc`, `tr`, `cjs` (`ccs`, `csub`), `vjs` (`ps`), `mjs` (`ms`), `iss`, `ns`, `subs`, `xtb`, `eg`, `xti` (`pt`), `fc`, `trb1` (`trb`), `trb2`, `trm1` (`trm`), `trm2`, `trc1` (`trc`), `trc2`, `tre1` (`tre`), `tre2`, `kf`, `af` | `ptf`, `vo`, `gamma`, `qco`, `vceo`, `quasimod`, `nepi`, `rco`, `tlev`, `tlevc`, `tvje`, `tvjc`, `tvjs`, `tikf1`, `tikf2`, `tikr1`, `tikr2`, `tbf1`, `tbf2`, `tbr1`, `tbr2`, `tvaf1`, `tvar1`, `tnf1`, `tnr1`, `tis1`, `tis2`, `tise1`, `tisc1`, `tmje1`, `tmjc1`, `tmjs1`, `cbcp`, `cbep`, `ccsp` |
| `njf`, `pjf` | `vto` (`vt0`), `beta`, `lambda`, `rd`, `rs`, `cgs`, `cgd`, `pb`, `is`, `n`, `fc`, `b`, `tcv`, `vtotc`, `bex`, `betatce`, `xti`, `eg`, `m`, `kf`, `af` | `alpha`, `vk`, `nr`, `isr`, `bv`, `nlev`, `gdsnoi`, `lfac`, `hfeta`, `vbi` |
| `nmos`, `pmos`, all levels | `vto` (`vt0`), `kp`, `gamma`, `phi`, `tox`, `nsub`, `nss`, `tpg`, `uo` (`u0`), `ld`, `rd`, `rs`, `rsh`, `cbd`, `cbs`, `is`, `js`, `pb`, `cj`, `mj`, `cjsw`, `fc`, `cgso`, `cgdo`, `cgbo`, `kf`, `af`, `nlev` | `gdsnoi`, `xqc`, `tnoi`, `acm`, `hdif`, `rdc`, `rsc`, `xt`, `tlev` |
| only level 1 | `lambda`, `mjsw` | `delta`, `nfs`, `vmax`, `xj`, `ucrit`, `uexp`, `theta`, `eta`, `kappa` |
| only level 2 | `lambda`, `mjsw`, `delta`, `uexp`, `ucrit`, `vmax`, `xj`, `neff`, `nfs` | `utra`, `eta`, `theta`, `kappa`, `xl`, `wd`, `xw` |
| only level 3 | `mjsw`, `delta`, `vmax`, `xj`, `nfs`, `eta`, `theta`, `kappa`, `xl`, `wd`, `xw` | `lambda`, `uexp`, `ucrit`, `neff`, `utra` |

A level that is not in the table is an error, because its equations are others. A parameter that is not read is ignored with a warning that names it, whether or not it is in the last column. Values that are impossible, such as a negative capacitance, are errors.

The parameters of noise, `kf`, `af` and `nlev`, are read without a warning, but nothing uses them: parts of a netlist have no noise in the [analysis of noise](bindings.md#analyses).

Equations are smooth, or limited far outside the region in which a device can work, so that an operating point is found from a cold start. If there is none at the first attempt, junctions get a conductance that is then taken away in steps.

## Expressions

Operators, from strong to weak: `**` and `^`; `-`, `+` and `!` before a value; `*`, `/`, `\` (whole part of a quotient), `%`; `+`, `-`; comparisons; `&&`; `||`; `? :`.

| | |
|---|---|
| Functions | `sin cos tan asin acos atan arctan sinh cosh tanh asinh acosh atanh exp ln log log10 abs sqrt floor ceil sgn int nint round min max limit pow pwr atan2 hypot u stp u2 uramp if ternary_fcn table tbl pwl`, and those of `.func` |
| Constants | `pi e c boltz echarge planck kelvin`; `temper` is the temperature in degrees Celsius |
| Only in elements | `v(a)`, `v(a,b)`, `i(v1)` also of other elements, `time`, `ddt()` |

`log` is the natural logarithm. In the formula of a behavioural source, a power of a negative number with a broken exponent is zero. In parameters and in all other values between braces, `a^b` and `pwr(a, b)` are powers of the absolute value, and `pow(a, b)` keeps the sign. `v(x1.out)` and `i(x1.r2)` look into a subcircuit.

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

## Subcircuits in Scape

A netlist in the directory of a project, or one that is named as a library, is a namespace for models in [Scape](language/reference.md). Its subcircuits are components: `.subckt bipolar` in `parts/amps.cir` is `parts.amps.bipolar`.

```spice
* Operational amplifiers for control loops
.subckt bipolar inp inn vcc vee out params: gain=2e5 cc=30p
...
.ends
```

```scape
component loop
  components
    amp = parts.amps.bipolar(gain = 1e5);
    ...
  end
  connections
    connect(wanted.p, amp.inp);
    connect(memory.n, amp.out, motor.p);
    ...
  end
end
```

- The pins are nodes of `foundation.electrical.electrical`. Global nodes of the netlist are pins too, because each part has its own.
- The parameters of the subcircuit have no unit. A value with one is converted where it is given: `amps.lowpass(r = value(R, 'Ohm'))`. `--set amp.gain=5e4` changes one from outside.
- `temper` is a parameter of every part, the temperature in degrees Celsius. Its default comes from `.temp` or `.options temp` of the netlist, otherwise it is 27.
- Names have small letters. `_` stands for every other character, `n` comes before a digit, and `_` follows a word with a meaning in Scape: the pins `1`, `v+` and `end` are `n1`, `v_` and `end_`.
- Node 0 is the reference of the model, as in SPICE. So a model with such a part may need no other one.
- The rest of the netlist, with its analyses and its initial values, does not count. Waveforms follow the time of the model. A waveform whose missing values would depend on `.tran` is the error `missing-value`.
- `rustscape check` finds mistakes in these netlists too. A file without `.subckt`, `.macro`, `.include` or `.lib` is not looked at.
- `--dialect`, or `Project::set_dialect`, says for which program all netlists of a project were written. [Not every command](command-line.md) has this option; those without it read netlists in the dialect of ngspice.
- A netlist can include files from its own directory and from the directories of the project and its libraries.

`crates/rustscape/tests/netlists/drive` has the complete loop: a bipolar amplifier as controller of a motor.

In Rust, `Netlist::interfaces` and `Netlist::subcircuit` of `rustscape::spice` do the same for components that are built with `ComponentBuilder`.

## Parts in Verilog

Modules in [Verilog-A](language/verilog-a.md) and the analog side of programs in [Verilog-AMS](language/mixed-signal.md) can use primitives, models and subcircuits as Annex E of the manual describes:

```verilog
`include "disciplines.vams"
module follower;
    electrical vcc, vee, in, out, gnd; ground gnd;
    vsine #(.dc(12)) v1(vcc, gnd), v2(gnd, vee);
    vsine #(.offset(1), .ampl(0.5), .freq(1k)) v3(in, gnd);
    bipolar #(.gain(1e5)) amp(.inp(in), .inn(out), .vcc(vcc), .vee(vee), .out(out));
    resistor #(.r(10k)) load(out, gnd);
endmodule
```

Here `bipolar` is a subcircuit of a netlist that belongs to the project: name the file with `--library amps.cir` on the command line, or with `Project::add_library`. Netlists in a directory are not searched, since their names count for all modules. In a project with files in Scape, a module can also use the name of the subcircuit there, such as `\parts.amps.bipolar `.

| Part | Ports in their order | Parameters in their order |
|---|---|---|
| `resistor` | `p`, `n` | `r`, `tc1`, `tc2` |
| `capacitor` | `p`, `n` | `c`, `ic` |
| `inductor` | `p`, `n` | `l`, `ic` |
| `vexp`, `iexp` | `p`, `n` | `dc`, `mag`, `phase`, `val0`, `val1`, `td0`, `tau0`, `td1`, `tau1` |
| `vpulse`, `ipulse` | `p`, `n` | `dc`, `mag`, `phase`, `val0`, `val1`, `td`, `rise`, `fall`, `width`, `period` |
| `vpwl`, `ipwl` | `p`, `n` | `dc`, `mag`, `phase`, `wave`: pairs of time and value, as in `'{0,0, 1m,5}` |
| `vsine`, `isine` | `p`, `n` | `dc`, `mag`, `phase`, `offset`, `ampl`, `freq`, `td`, `damp`, `sinephase`, `ammodindex`, `ammodfreq`, `ammodphase`, `fmmodindex`, `fmmodfreq` |
| `tline` | `t1`, `b1`, `t2`, `b2` | `z0`, `td`, `f`, `nl` |
| `vccs` | `sink`, `src`, `ps`, `ns` | `gm` |
| `vcvs` | `p`, `n`, `ps`, `ns` | `gain` |
| `diode` | `a`, `c` | `area`, then those of a model card by name |
| `bjt` | `c`, `b`, `e`, `s` | `area`, `type`, then those of a model card by name |
| `mosfet` | `d`, `g`, `s`, `b` | `w`, `l`, `ad`, `as`, `pd`, `ps`, `nrd`, `nrs`, `type`, then those of a model card by name |
| `jfet` | `d`, `g`, `s` | `area`, `type`, then those of a model card by name |
| A `.model` of a diode or transistor outside of subcircuits | As above | As above without `type` and the card |
| A `.model` of the types `r`, `c`, `l` | `p`, `n` | `r`, `c` or `l`; `l` and `w` for the first two |
| A `.model` of the type `sw` | `p`, `n`, `ps`, `ns` | |
| A `.subckt` outside of others | Its pins, with the names that Scape sees, such as `n1` for `1` | Those of the subcircuit |

- A module, paramset or digital primitive of the program with exactly the same name comes first. Otherwise upper and lower case are the same, also for ports and parameters of netlists. Only `defparam` needs the small letters that Scape sees for the parameters of netlists.
- A model or subcircuit named `diode`, `bjt`, `mosfet` or `jfet` replaces that primitive. The other primitives come before a netlist, and if several netlists define a name, the first counts. There is a warning if a used name hides a part of a netlist in one of these ways, also if a module does so whose name differs only in case.
- Primitives also work at nets of other disciplines, such as a `resistor` as a damper. The attribute `port_discipline` at the instance or at a connection decides, then the discipline of the net or of other instances at it, then `electrical`. Instances in one statement need the same disciplines. In a paramset, and for everything of a netlist, the discipline is `electrical`.
- Sources have the value `dc` in all analyses but a run in time. Without `dc`, the first value of the waveform counts. `mag` and `phase` are for small signals. All phases are in degrees.
- A sine is that of SPICE: `offset + ampl*sin(...)*exp(-damp*(t - td))`, and before `td` its first value. The table in the manual has a cosine and a linear damping. The modulation is that of the table. `vexp` begins with `val0`, where the table has `dc`.
- A pulse without `width` stays, and one without `period` comes once. Edges of no duration are jumps.
- `ic` holds the voltage or current while the operating point of a run in time is searched.
- `type` is 1 for `npn`, `nmos` and `njf`, and -1 for the other kind.
- The substrate `s` of a transistor can be left open and is then at node 0.
- `$mfactor` counts equal devices in parallel, also for a whole subcircuit.
- Parts of netlists have the parameter `temper`, their temperature in degrees Celsius. Without a value, it is that of the netlist, or that of the program if this runs at another one than 27 degrees.
- `ccvs`, `cccs` and coupled inductors are not possible, because they name another element. They work within a subcircuit. `mesfet` is not supported.

## Differences from ngspice

- A switch changes at the exact moment at which its control crosses the threshold. In ngspice, this moment depends on the steps.
- `table` is made of straight lines; ngspice rounds its corners slightly.
- `u(0)` is 0, not 0.5.
- `ddt()` follows the derivative of the solution, without the delay of a step.
- Each point of a `.dc` is searched near the one before, so that a circuit with hysteresis stays on its branch, as in ngspice.
- The small signals of transistors follow the slope of their currents. Those of ngspice differ from the slope of its own currents in some cases: a base resistance that depends on the current, `isr` of a diode, `iss` of a bipolar transistor, a MOS transistor of level 2 or 3, and one of level 1 whose bulk conducts.
- The area of a bipolar transistor scales the junction to the collector once. ngspice 47 scales it twice unless the model has `areab=1 areac=1`.
- Diode: with `ikr`, the current is continuous; that of ngspice jumps at a small reverse voltage. With `bv` and `rs`, the leakage of picoamperes can differ by 0.2 percent. With `bv` and `jsw`, but without `ns`, the current at `bv` is `ibv`; that of ngspice is smaller by the part of the area in the saturation current.
- MOS transistor: with `vmax` and without `nfs`, level 2 has no current below the threshold; that of ngspice can even flow backwards there. With `rd`, `rs` or `rsh`, a ten-thousandth of the capacitance of the oxide lies between the gate and each end of the channel, because the charge of the nodes behind the resistances would otherwise vanish. The charge that ngspice moves at such edges depends on its steps. The leakage of the bulk differs slightly near -0.2 V at high temperatures.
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
