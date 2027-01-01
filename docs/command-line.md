# The command line

`rustscape` checks, runs, explains, exports and formats models, shows simulation units, recommends settings for steps with a fixed cost, makes mechanisms from CAD files, analyses radio circuits, and installs and describes packages of models. The [tutorial](tutorial/README.md) introduces it; `rustscape --help` and `rustscape COMMAND --help` list all options. This page describes what scripts can rely on.

| Command | Does |
|---|---|
| `rustscape check [PATH ...]` | Looks for mistakes without simulating |
| `rustscape run PATH [COMPONENT]` | Simulates a model and writes a table, or runs [digital Verilog](language/verilog.md) and writes waveforms |
| `rustscape test [PATH ...]` | Runs [the tests that stand beside models](model-tests.md) |
| `rustscape faults PATH [COMPONENT]` | Compares a model with and without [faults](faults.md#studies), or lists them with `--list` |
| `rustscape fit PATH [COMPONENT]` | Finds [parameters with which a model follows measurements](#parameters-from-measurements) |
| `rustscape optimise PATH [COMPONENT]` | Searches [the best values of parameters](#the-best-design) while limits hold |
| `rustscape explain PATH [COMPONENT]` | Says [why a model does not start](debugging.md#why-a-model-does-not-start) from the wanted values |
| `rustscape why PATH [COMPONENT]` | Says [why a run did what it did](#why-a-run-did-what-it-did): what is behind a value, a change or a slow stretch |
| `rustscape realtime PATH [COMPONENT]` | Recommends step size and iterations for [steps with a fixed cost](realtime.md) |
| `rustscape generate PATH [COMPONENT]` | Writes [C source](realtime.md#c-source) for steps with a fixed cost |
| `rustscape export PATH [COMPONENT]` | Writes an [FMI 3.0 unit](fmi.md) for other simulation tools |
| `rustscape unit FILE` | Shows the inputs, outputs and parameters of an [FMI unit](fmi.md#import) |
| `rustscape osdi FILE` | Loads a library of [compiled compact models](osdi.md) and shows its models |
| `rustscape cad parts\|write\|joints\|update FILE` | Lists the parts of a STEP file, and makes [a mechanism](#mechanisms-from-step-files) from them or brings it up to date |
| `rustscape waves check\|memory\|write FILE` | Reads [bodies in water waves](water.md) from WEC-Sim, Capytaine, NEMOH, WAMIT or Aqwa, and makes a component or a mechanism from one |
| `rustscape waves moor FILE` | Makes the text of a [mooring](water.md#lines-from-a-table) from a table of lines |
| `rustscape site PATH [COMPONENT]` | Computes [the energy of a year](#the-energy-of-a-year) of a device in waves, and the best settings for a site |
| `rustscape radio PATH [COMPONENT]` | Computes [S-parameters, stability and noise figures](#radio-circuits) of a circuit with ports |
| `rustscape touchstone show\|convert\|model FILE` | Shows and converts [files with S-parameters](#radio-circuits), and makes a component of one |
| `rustscape line KIND` | Computes [cables and strips on boards](#radio-circuits), the strip for an impedance, and a component of a piece |
| `rustscape periodic PATH [COMPONENT]` | Looks for [states that repeat](#states-that-repeat): compression, intercept, mixers and oscillators |
| `rustscape fmt [PATH ...]` | Writes files in the standard style |
| `rustscape package install\|update\|list` | Installs and lists the [packages](packages.md) that a project uses |
| `rustscape doc [DIRECTORY]` | Writes [reference pages](packages.md#reference-pages) for a package |
| `rustscape diagram PATH [COMPONENT]` | Draws the parts and connections of a component [as SVG](packages.md#diagrams) |
| `rustscape diff OLD NEW [COMPONENT]` | Shows [what differs](model-tests.md#two-versions-of-a-model) between two versions of a model, also between commits |

A path is a model file or a directory. A directory is the root of the names in it: with `rustscape run models pumps.gear`, the model is in `models/pumps/gear.scape`. Definitions elsewhere are found with `--library DIRECTORY`.

If a path lies in a directory with `rustscape.toml`, the packages that this file names can be used as well, once they are installed. The directory itself stands for the models in it.

Except for `fmt`, `doc`, `diagram`, `diff` and `export`, the commands for models also take files in [Verilog-A](language/verilog-a.md), which end in `.va`. Each is a program of its own. `COMPONENT` is then a module, `--library` a directory for included files, and what the program displays in `run` goes to standard error.

Modules in Verilog-A that belong to a project are given with `--verilog FILE.va`, also several times. Then components can use them, and `COMPONENT` can be a module. `export` and `site` do not have this option. `--discipline NAME=DOMAIN` names the domain for a discipline that has none of its own. [Both languages in one project](language/verilog-a.md#both-languages-in-one-project) has the rules.

A robot in URDF is given with `--robot FILE.urdf`, also several times. Components can use it under the name of the robot, with [a port for each driven joint](multibody.md#robots-from-files). `--meshes FOLDER` says where the files of its meshes are; without it, they are left out.

`run --view FILE.html` writes [a page that shows the motion](multibody.md#a-page-with-the-motion) of the mechanisms in a model, with plots of what `--plot PATTERN` names. The table is then written only if `--output` asks for it, where `-` is standard output.

`run --watch` shows [the run while it goes on](live-view.md#from-the-command-line) in your browser, at the speed that `--pace` says. Inputs, and parameters that `--tunable` names, can be changed there. `--save-changes` writes when that happened, and `--changes` repeats it exactly.

`check` and `run` also take programs in [digital Verilog](language/verilog.md), which end in `.v`. Further files of the program are given with `--verilog FILE.v`. A run goes on until the program ends it, nothing is left to do, or `--stop` is reached. `--output` ends in `.vcd` or `.fst` and gets the nets and variables that `--record` and `--without` choose; without it, the program itself can write such files below the current directory. Options about equations and tables are refused.

Files in Verilog-AMS with a digital and an analog part end in `.vams`. `run` writes the analog variables as a table and, with `--waves FILE`, the digital ones as `.vcd` or `.fst`; `--converters` lists the inserted converters. With `--digital FILE.v` and `--link`, a model in Scape runs together with digital Verilog. [Mixed signals](language/mixed-signal.md) has the rules.
`run` and `check` use simulation units of other tools with `--unit [NAME=]FILE`, as described in [fmi.md](fmi.md#import).

`run` and `check` use [compiled compact models](osdi.md) with `--osdi FILE`. The file is native code and [runs with your rights](osdi.md#libraries-from-others); without this option, none is ever loaded. `--simulator-value NAME=NUMBER` answers models that ask for `$simparam("NAME")`, compiled or in Verilog-A.

`run`, `explain`, `export`, `generate` and `realtime` use a model with [faults](faults.md) that `--fault TEXT` chooses, also several times. In `faults`, each `--fault` is a run of its own; ` + ` joins faults for the same run.

With `--phasor "50 Hz"`, `run` and `export` compute [amplitudes](phasors.md) instead of waves, and `--rotating NAME` names angles that turn with the network, also several times. A column `load.i` becomes `load.i.re` and `load.i.im`.

`rustscape run` also takes a [SPICE netlist](spice.md): a file that ends in `.cir`, `.ckt`, `.net`, `.sp`, `.spi`, `.spice` or `.cki`. It runs the analysis of the netlist, or the one that `--analysis` names, by its kind (`op`, `dc`, `ac`, `tran`) or its number. `--dialect` says which program it was written for, `--set load=4.7k` changes a parameter of `.param` or the temperature `temp`, and `--library` allows including files from a directory.

For all commands, the subcircuits of netlists below a directory, or of a netlist given with `--library`, are [components for models](spice.md#subcircuits-in-scape). `--dialect` counts for them too in `run`, `check`, `faults`, `optimise`, `fit`, `radio`, `periodic`, `realtime` and `generate`. The other commands read them in the dialect of ngspice.

`run --watch` serves its page [to this computer only](live-view.md#who-can-see-the-page). Only `rustscape package install` and `update` use the network, and only if a package is on it; `--offline` prevents that. Programs can do the same with the same options from [several languages](bindings.md).

## Bodies in water waves

`rustscape waves` reads a file of a program for floating bodies. [Its page](water.md) says which.

| Command | Does |
|---|---|
| `waves check FILE` | Says what the file has, and lists values that no body can have. The exit code is 1 if there are any |
| `waves memory FILE` | Finds equations for the memory of the water, for the bodies and motions of `--body` and `--motions` |
| `waves write FILE` | Makes a component of a body in heave, or with `--mechanism` a mechanism of all bodies, with `--sea` in waves |
| `waves moor FILE` | Reads a table of mooring lines and makes a `mooring`, or with `--reach` a `mooring_table` for each line. `--depth` is needed, `--body` names the body, and `--rest` says where its origin rests. The table has [these columns](water.md#lines-from-a-table) |

With `--format json`, `check` gives `source`, `density`, `gravity`, `depth` (`null` if there is no bottom), `frequencies`, `directions`, `bodies` and `findings`. A finding has `kind`, `force`, `motion`, `from`, `to`, `size` and `text`. `memory` gives `motions`, `added_mass_infinite`, `state`, `input`, `passive`, `reached` and `errors`. All numbers are in SI units and radians.

### The energy of a year

`rustscape site` runs a model in each sea of a table and adds up mean power times hours. [The guide on bodies in water](water.md#the-energy-of-a-year) shows an example and says what the numbers mean.

| Option | Does |
|---|---|
| `--table FILE` | The states: a row for each with height, period and hours, and perhaps the direction |
| `--column "height = column 2"` | Says what a column is if its name does not |
| `--reading CHOICE=VALUE` | How to read the table, as for [`fit`](#tables) |
| `--sea`, `--sharpness`, `--count` | `regular`, `pierson-moskowitz` or `jonswap` (default), the peak of the last one, and how many waves make a sea |
| `--seeds`, `--seed` | How many seas each state has, 5 if nothing is said, and the seed of the first |
| `--soft-start`, `--skip`, `--length` | How long the waves grow, what each mean leaves out, and over how long it is taken |
| `--coefficients [PART=]FILE`, `--body`, `--density`, `--until` | For a body from `waves write`: the file that it was written from, since each sea pushes it with other forces |
| `--absorbed`, `--delivered` | The variables with the power, if they are not called so |
| `--vary`, `--goal`, `--limit`, `--starts`, `--runs`, `--tolerance` | Search the best settings. `--vary` and `--limit` are as for [`optimise`](#the-best-design), and `--goal` is `absorbed` or `delivered` |
| `--threads` | How many runs at the same time. The answer does not depend on it |

`--format csv` writes a line for each state, with powers in W and energies in kWh. `result` is `known`, `failed` or `no hours`. After a search these are the states with the best design. `--format json` writes one object:

| Field | Content |
|---|---|
| `version`, `units` | The version of this format, and the units of all numbers |
| `hours` | The sum of the hours of the table |
| `soft_start`, `skipped` | How long the waves grow, and what each mean leaves out |
| `absorbed`, `delivered` | `variable`, `energy`, `margin`, the `hours` that are in the energy, and the `mean` power in them. `null` if the model has no such variable or no state is known |
| `failed` | The numbers of the states that failed, beginning with 1 |
| `states` | `height`, `period`, `direction`, `hours`, `line` of the table, `seeds`, the time `averaged`, `errors`, `warnings`, and for both powers `mean`, `deviation` between the seas, `margin` with 95 %, and `change` along the run |
| `notes` | What to know about the answer, as [diagnostics](#json) |

With `--vary`, the object has `goal`, `design` as [`optimise`](#the-best-design) writes it, and three of the objects above: `before` with the values of the model, `best` with the best design, and `other_seas` with this design in seas that the search did not see, or `null` in regular waves.

## Radio circuits

[Designing radio circuits](radio-design.md) uses these commands for whole circuits, and [radio circuits](radio.md) says what the numbers mean. `rustscape radio` finds the operating point first and analyses small signals around it, at frequencies from `--at`, from a range with `--from` and `--to`, or from another file with `--like`.

| Options | Do |
|---|---|
| `--file PART=FILE`, `--hold PART` | Let a part such as `rf.two_port` do what a Touchstone file says. Between its frequencies, values lie on straight lines, with a warning. Beyond them the command fails, unless `--hold` takes the values at the ends |
| `--noise`, `--temperature [PART=]KELVIN` | Noise figures, and the temperature of parts with losses |
| `--group-delay` | The delay of groups of waves |
| `--parameter`, `--reference` | Other matrices than S, and other references of the ports |
| `--output FILE` | A Touchstone file, or a table if the name ends in `.csv` or `.json`. A file of version 1 has one reference, so ports that differ need `--touchstone 2` or `--reference` |

For a strip of 50 ohms on a board 1.6 mm thick:

```console
$ rustscape line microstrip --impedance 50 --permittivity 4.3 --height "1.6 mm" --loss-tangent 0.02 --conductivity 5.8e7 --thickness "35 um" --frequency 2.4GHz
microstrip at 2.4 GHz
  width         3.0719 mm
  open end      0.6477 mm longer than it is
  impedance     50.000 Ohm
  permittivity  3.2900, effective
  loss          0.4653 dB/m by the metal, 7.1875 dB/m by the dielectric
  wavelength    68.8671 mm
```

With `--length` and frequencies, `line` gives the S-parameters of a piece, and with `--component NAME` a component for runs over time. `touchstone model` makes such a component of a file; both are refused with a reason if none is close enough. `--output` names its file, which is replaced only with `--overwrite`.

With `--format json`, `radio`, `touchstone show` and `line` for a piece give `ports`, `references`, `frequencies`, `parameter` and `elements`, whose lists have the real and the imaginary part for each frequency. Two ports also have `k`, `delta`, `mu`, `mu_source`, `available_gain_db` and `stable_gain_db`, and `noise` with `frequencies`, `noise_figure_db`, `least_noise_figure_db`, `best_source.re`, `best_source.im` and `noise_resistance`. `line` without a length gives `kind`, `frequency`, `width`, `gap`, `open_end` and `waves`, each with `impedance`, `permittivity`, `conductor` and `dielectric` (losses in nepers per metre), and `wavelength`. All numbers are in SI units, and `null` stands for one that does not exist, such as the largest gain of a circuit that may oscillate.

## States that repeat

`rustscape periodic` looks for [the state that repeats](periodic.md) with one `--tone` or two, or with `--oscillation NAME` for that of an oscillator near the tone. The [design of an amplifier and of a mixer](radio-design.md#compression) shows it at work.

| Options | Do |
|---|---|
| `--drive "NAME = 0.1 at 1 GHz"` | Let an input follow a cosine. `2 + 0.1 at 1 GHz, 90 deg` has a mean and a phase too. Several for one input are added |
| `--harmonics`, `--order` | How many are kept, for all tones or for each as in `1,16`, and the products of both |
| `--show NAME`, `--power ACROSS,THROUGH` | A spectrum, and the power at each frequency. Without these and `--gain`, only the tones and the accuracy are shown |
| `--gain "OUT@1,-1 / IN@1,0"` | The ratio of two amplitudes, each at a product of the tones: here `f1 - f2` and `f1` |
| `--waves FILE` | One period of what `--show` names, as a table |
| `--follow PERIODS` | Start a run over time in the state, and say how far it moves away |

The sources of a netlist, or of parts such as `foundation.signal.sources.sine`, count without `--drive`. `--format json` gives `tones`, `products`, `spectra`, `powers`, `gains`, `accuracy`, `followed` and `warnings`, with amplitudes as peak values in SI units.

The solver for this command can be left out of a build with `cargo install rustscape-cli --no-default-features`. The command then ends with the code `not-in-this-build`.

## Mechanisms from STEP files

`rustscape cad` makes a [mechanism from an assembly](cad.md#on-the-command-line) in a file that ends in `.step` or `.stp`.

| Command | Does |
|---|---|
| `cad parts FILE [PART ...]` | Lists parts with volume, mass, centre, inertia and features |
| `cad write FILE` | Makes a text in which every part keeps its place |
| `cad joints FILE` | Lists the joints that the shapes suggest, with numbers from 1 |
| `cad joints FILE TEXT --accept NUMBER[:KIND][=NAME]` | Puts joints into the text; `--accept-clear` takes all that are clear |
| `cad update FILE TEXT` | Brings the text up to date with a file that has changed |

A new text goes to standard output. `--output TEXT` writes it into a file that must not exist yet, and `--overwrite` replaces one: that of `--output`, or without it the old text. What changed and what needs a look goes to standard error before anything is written. If an update finds nothing to change, `--overwrite` leaves the file alone.

The text names the STEP file by its path from the folder of the text, which it cannot leave. If the file is elsewhere, the command refuses, unless `--file` says where it will be.

## The best design

`rustscape optimise` searches the values of parameters and inputs that make a measure of a run as small or as large as possible while limits hold. This load is pulled to its place by a spring with a damper:

```scape
component positioner
  parameters
    damping = {2, 'N*s/m'};
    stiffness = {100, 'N/m'};
    load = {1, 'kg'};
  end
  variables
    x = {value = {0, 'm'}, priority = priority.high};
    v = {value = {0, 'm/s'}, priority = priority.high};
  end
  equations
    der(x) == v;
    load*der(v) == stiffness*({1, 'm'} - x) - damping*v;
  end
end
```

It should reach 0.9 m as early as possible, and never pass 1.05 m:

```console
$ rustscape optimise positioner.scape --stop "3 s" --vary "damping = 1 .. 40 N*s/m" --goal "smallest reaches(x, 0.9 m)" --limit "max(x) <= 1.05 m"
The best design that keeps all limits:
  damping = 13.8021 N*s/m

Goal:
  smallest reaches(x, 0.9 m): 0.260037 s

Limits:
  max(x) <= 1.05 m: 1.05 m, decides

If something changes:
  damping by 1 N*s/m more: goal +0.0153235 s
  max(x) <= 1.05 m, with 1 m more: goal -0.739534 s

How it was found:
  searched, so a better design can exist
  8 of 8 searches ended at a design as good as this
  the search ended because nothing better was near
  54 runs, of which 0 failed
```

A limit that decides is one without which the goal would be better. The [tutorial with a robot arm](tutorial/robot-arm.md) explains such an answer line by line. The answer is the same for any number of cores.

| Option | Says |
|---|---|
| `--vary "R = 1 .. 40 kOhm"` | Any value in this range |
| `--vary "R = 1, 2.2, 4.7 kOhm"` | One of these values |
| `--vary "teeth = whole 12 .. 40"` | A whole number, for a parameter without a unit. It may decide the shape of the model, such as the size of an array |
| `--vary "R = 1 .. 40 kOhm from 5 kOhm"` | Where the first search starts, instead of the value in the model |
| `--goal "smallest MEASURE"`, `--goal "largest MEASURE"` | What the design is for. With two goals, the answer is a curve of designs of which none is better than another in both |
| `--limit "MEASURE <= 3 m"`, with `>=`, `=` or `= 1 .. 3 m` | What must hold. ` within 1 mm` after it says how far a measure may be beyond |
| `--case "heavy: load = 5 kg"` | A situation in which the design has to work. Limits hold in all of them, and a goal counts in the worst, unless ` in heavy` or, for a goal, ` on average` follows |

A measure is one of these. All of them see the whole run, also between the steps that are recorded.

| Measure | Is |
|---|---|
| `x` | The value at the end of the run |
| `max(x)`, `min(x)`, `mean(x)`, `integral(x)` | The largest, smallest or mean value during the run, or the integral over time |
| `reaches(x, 3 m)` | The time at which `x` first meets this value; `rises` and `falls` count only one direction |

Values need units, unless what they belong to has none. A larger problem stands in a file with the same texts. Only there, one can choose among parts, each with several values:

```json
{
  "vary": [
    "damping = 1 .. 40 N*s/m",
    {
      "name": "spring",
      "parts": [
        { "name": "soft", "values": { "stiffness": "50 N/m" } },
        { "name": "stiff", "values": { "stiffness": "200 N/m" } }
      ]
    }
  ],
  "goals": ["smallest reaches(x, 0.9 m)"],
  "limits": ["max(x) <= 1.05 m", "x = 0.99 .. 1.01 m in heavy"],
  "cases": ["light: load = 1 kg", "heavy: load = 1.5 kg"]
}
```

```console
$ rustscape optimise positioner.scape --stop "3 s" --problem problem.json
The best design that keeps all limits:
  damping = 23.906 N*s/m
  spring = stiff

Goal:
  smallest reaches(x, 0.9 m): 0.225199 s in heavy

Limits:
  max(x) <= 1.05 m: 1.05 m in heavy, decides
  x = 0.99 .. 1.01 m in heavy: 1 m in heavy

If something changes:
  damping by 1 N*s/m more: goal +0.00766175 s
  spring = soft: goal 1.04326 s
  max(x) <= 1.05 m, with 1 m more: goal -0.640455 s

How it was found:
  searched for each of 2 combinations
  8 of 16 searches ended at a design as good as this
  the search ended because nothing better was near
  202 runs, of which 0 failed
```

`"from"` beside `"parts"` names the part with which the search starts. A value that is no number with a unit, such as a member of an enumeration, is written as for `--set`. Options add to what the file says.

If no design keeps all limits, the answer is the one that comes closest, with the limits that cannot be kept together, and the exit code is 1.

`--format csv` writes a line for each design with its parameters, its goals, the measure of each limit where it is closest to its value, `kept`, and in `decides` the limits that decide. `--format json` writes one object with everything that is known. Units are those of the declarations, or SI units with `--si`.

| Field | Content |
|---|---|
| `version` | The version of this format, as for `check` |
| `kept` | Whether the best design keeps all limits |
| `ending` | `complete` if every combination was computed, `settled` if nothing better was near, `runs-used` or `stopped` |
| `coverage` | `kind` is `all` if all of `count` combinations were computed, so that no better one exists, `each` if the ranges were searched for each combination, or `searched` if a better design can exist |
| `starts`, `reached` | How many searches there were, and how many ended at a design as good as this |
| `runs`, `failed` | How many runs there were, and how many of them failed |
| `cases` | The names of the cases. `case` in other fields is a position in this list, beginning with 0, or `null` for a mean. Without cases there is one, without a name |
| `conflict` | The positions of limits that cannot be kept together |
| `designs` | The best design, or those of the curve, each with `kept`, `parameters`, `goals` and `limits` |
| `failures` | Some of the designs that failed, with `values`, `case` and `errors` |
| `notes` | What to know about the answer, as [diagnostics](#json) |

| Of | Field | Content |
|---|---|---|
| `parameters` | `name`, `unit`, `value`, `part` | What was chosen. For a part, `value` is its position |
| | `at` | `lowest` or `highest` if it is at an end of its range, or `null` |
| | `slopes` | How much each goal changes for one unit more; empty for lists, whole numbers and parts, and if a goal is a time that never came |
| | `neighbours` | What the nearest other choices, or all other parts, would give: `value`, `part`, `goals` (empty if there is no result) and `kept` |
| `goals` | `goal`, `unit`, `value`, `case`, `readings` | The value, the case that it comes from, and the measure in each case with its `time`. `null` is a time that never came |
| `limits` | `limit`, `unit`, `kept`, `readings` | As for goals |
| | `case`, `margin` | Where the measure is closest to its value, and how far it is from there; below zero if it is beyond |
| | `decides`, `price` | Whether the goal would be better without the limit, and how much the first goal changes if the value of the limit grows by one unit, or `null` if this is not known |

## Parameters from measurements

`rustscape fit` finds the values of parameters with which a model follows measurements, and says how certain they are. [A tutorial](tutorial/measurement.md) does this with a public measurement of battery cells, and the [model editor](model-editor.md#fit-to-measurements) has the same with curves and without a command. Here a spreadsheet has written the temperatures of a pot of tea and of the room, with decimal commas and one gap:

```csv
Zeit (min);Tee (°C);Raum
0;80,1;21,0
1;70,7;21,0
2;63,4;21,0
3;57,0;21,0
4;;21,0
5;46,7;21,0
6;42,5;21,4
7;39,4;21,4
8;36,8;21,4
9;34,1;21,4
10;32,2;21,4
```

```scape
component tea
  inputs
    room = {20, 'degC'};
  end
  parameters
    tau = {10, 'min'};      % heat capacity times resistance
    start = {90, 'degC'};
  end
  variables
    T = {value = start, priority = priority.high};
  end
  equations
    tau*der(T) == room - T;
  end
end
```

`--preview` shows how a table is understood. It needs no model:

```console
$ rustscape fit --preview --data measured.csv
measured.csv: 3 columns and 11 rows in UTF-8
  separator: `;`
  decimals begin with: `,`
  names: line 1
  first row: line 2
     column  unit  values
  1  Zeit    min   from 0 to 10
  2  Tee     degC  from 32.2 to 80.1, 1 missing
  3  Raum    -     from 21 to 21.4
```

`--column` says what a column is: `time`, a variable of the model that is to follow it, or an input that takes its values from it.

```console
$ rustscape fit tea.scape --data measured.csv --column "time = Zeit" --column "T = Tee" --column "room = Raum in degC" --vary "tau = 1 .. 60 min" --vary "start = 40 .. 100 degC" --check "8 .. 10 min"
Parameters:
  tau = 5.98794 min, between 5.897 and 6.07888 min
  start = 80.0459 degC, between 79.6572 and 80.4345 degC

Measurements:
  measured.csv
    T: 7 values fitted, error 0.164 K, at most 0.264 K, 1 missing
    T: 3 values for checking, error 0.164 K, at most 0.212 K

How it was found:
  the search ended at a minimum after 5 computations of all runs
  each interval has the true value in 95 % of all cases
```

### Tables

A table is a text whose first lines can have names, units and remarks. The command finds out what separates the columns (`;`, a tab, `,`, `|` or spaces) and what begins the decimals, reads UTF-8, UTF-16 and Windows-1252, and knows quoted fields and the line ends of all systems. Lines that begin with `#`, `%` or `//` are remarks; the last one before the rows can have the names. A file of a spreadsheet such as `.xlsx` has to be saved as CSV first.

- **Two meanings.** `1,234` can be 1.234 or 1234. If no other cell of the file decides it, the command says so and stops. The same holds for dates such as `01/02/2026` or `26-01-02`, for times such as `10:30`, and for separators. `--reading` answers: `decimal=,`, `separator=tab`, `dates=day first` (or `month first`, `year first`), `clock=mm:ss` (or `h:mm`). `names=3` chooses the line of the names, and `names=0` says that there are none.
- **Names.** Write a column with its name, with all that stands at its head, or by its number, as in `T = column 3`.
- **Units.** A unit in brackets, or in a line of its own, is used. Others, as in `voltage_V`, are only a proposal, which the preview shows with a question mark. Write such units out, as in `v = voltage_V in V`. A unit of another dimension than the variable is an error. `1/min` or `Hz` at the head of a column can count turns or radians, so for a variable in `rad/s` the command asks for `rpm` or another unit. A number without a unit is right only for something without a unit.
- **Times** are numbers with a unit, times of the clock such as `23:59:58.5`, or dates with times. After midnight, a clock without dates goes on with the next day. Times must not decrease.
- **Gaps.** An empty cell, `NaN`, `N/A`, `-` or `null` is a missing value. `--reading missing=-999` adds a text. The other values of the row are used, and the answer counts the missing ones. If only spaces divide the columns, nobody can say which value of a short row is missing, so such rows are left out with a warning. A cell that cannot be read stops the command, which names its line.

### The question

`--vary "R = 1 .. 40 kOhm"` finds a value in a range. `from 5 kOhm` after it says where to begin, which matters if there are several minima; without it, the search begins at the value of the model. `--vary R` alone allows any value, also below zero.

`+- 0.5 K` after a column says how large its errors are. If several variables are measured, say it for each of them: it decides how much each counts. Without it, an error counts relative to the largest value of its variable, which for temperatures is one in kelvin.

A run begins at time 0 of the table, or at its first row if it has times of the clock. If the times begin below zero or long after it, `--start` has to say when: `first`, or a time such as `100 s` or `12:30:00`. The values with which the model begins do not follow from the table. Set them, or find them too, as above.

`--leave-out "10 .. 20 s"` leaves a span out. `--check "8 .. 10 min"` uses it only to check the answer, and so does `--check-data` for a whole table. Each span is in the time of the table, includes both ends, and can be open at one, as in `60 s ..`.

A measured input follows straight lines between its values, keeps the first and the last one outside, and passes over gaps, which the answer counts. **What happened between two values is lost**: if the true input changed faster than it was measured, as a switched voltage does, the parameters take the error. Each value also ends a step of the solver. With thousands of them, choose a smaller `--rtol`, such as `1e-6`.

### A file with the question

`--problem FILE` reads the question from a file in JSON. Here two tables are one question, each with values of its own. The names of files are relative to the folder of the question:

```json
{
  "vary": ["tau = 1 .. 60 min"],
  "trials": [
    {
      "file": "measured.csv",
      "columns": ["time = Zeit", "T = Tee +- 0.2 K", "room = Raum in degC"],
      "set": ["start = 80 degC"],
      "leave_out": ["0 .. 1 min"]
    },
    {
      "name": "again",
      "file": "measured.csv",
      "use": "check",
      "reading": { "decimal": "," },
      "columns": ["time = Zeit", "T = Tee", "room = Raum in degC"],
      "start": "2 min",
      "set": ["start = 63.4 degC"]
    }
  ]
}
```

```console
$ rustscape fit tea.scape --problem problem.json --format csv
parameter,unit,value,deviation,low,high,state
tau,min,5.9904970760038685,0.01885580511670117,5.94591018194161,6.035083970066128,found
```

A trial can also have `check` with spans, like `--check`. The same question always has the same answer, and the function `fit` of the [other languages](bindings.md#analyses) has it to the last bit, if it gets the same values.

### How certain the answer is

An interval contains the true value with the probability of `--confidence`, if errors are random and the model is right. The command looks for signs that this is not so:

| Code | What it means |
|---|---|
| `not-determined` | The measurements do not determine a parameter, which then has no interval. If several are named together, only a combination of them matters, and they hide each other |
| `too-few-values` | There are not more values than parameters, so nothing is known about errors |
| `at-bound` | A parameter ended at the end of its range |
| `uncertain` | An interval is so wide that it says little; a note |
| `not-random` | Neighbouring differences between measurement and model are alike. The model does not follow the measurement, or its errors depend on each other. This needs at least 16 values, and stays silent for fewer |
| `check-failed` | The error in the data that only check is more than twice that in the fitted data, and larger than by chance, or the run fails there |
| `search-stopped` | The search ended before it was at a minimum; the exit code is 1 |

No warning does not mean that the model is right. Look at the curves: `--curves FILE` writes each measured value with what the model computes, their difference, and what it was used for (`fit`, `check` or `none`).

### The answer for programs

`--format csv` has a line for each parameter: `parameter`, `unit`, `value`, `deviation`, `low`, `high` and `state` (`found`, `at-bound` or `not-determined`). `--format json` writes one object. Units are those of the declarations, or SI units with `--si`.

| Field | Content |
|---|---|
| `version` | The version of this format, as for `check` |
| `converged`, `evaluations` | Whether the search ended at a minimum, and how often all runs were computed |
| `sum_of_squares` | The sum of squares of all differences, each divided by the deviation of its variable |
| `confidence` | The probability of the intervals |
| `parameters` | Each with `name`, `unit`, `value`, `deviation`, `low`, `high` and `state`. What is not determined is `null` |
| `covariance` | A row for each parameter, in the units of the parameters |
| `undetermined` | Lists of names of parameters that hide each other, or of one that has no influence |
| `trials` | Each with `name`, `file`, `stop` (the length of the run in seconds), `failed`, `inputs` and `variables` |
| `notes` | What to know about the answer, as [diagnostics](#json) |

Each of `variables` has `name`, `unit`, `column` (from 1), `missing` (how many rows have no value), `fitted` and `checked` (with `count`, the root of the mean square `mean`, and `largest`, or `null`), `fails_check`, and `correlation` if what is left is not random. Each of `inputs` has `name`, `column` and `missing`. Differences of temperatures have no offset.

With `--preview`, `--format json` writes `version` and `tables`. Each has `file`, `encoding`, `separator`, `decimal`, `names_line`, `units_line`, `first_line`, `last_line`, `rows`, `columns`, `questions` and `notes`. A column has `name`, `title`, `unit`, `unit_is_stated`, `kind` (`numbers`, `clock`, `text` or `empty`), `lowest`, `highest`, `missing`, `unreadable` and the first cells in `shown`. A question has the `choice` for `--reading`, possible `answers`, the numbers of the `columns` that depend on it, and a `message`.

## Why a run did what it did

`rustscape why` makes the same run as `rustscape run` and answers one question about it. [Its guide](why.md) finds three faults this way and says what the answers mean.

| Options | Question |
|---|---|
| `--of NAME`, with `--at TIME` or at the end of the run | Which equation gives the variable its value, and what is each term? |
| `--of NAME --from TIME --to TIME` | What does the change come from? Without `--from` from the start, without `--to` to the end |
| `--from TIME --to TIME` | What made this stretch slow? |

The model and the solver get the same options as in `run`, such as `--set`, `--stop`, `--rtol` and `--fault`. `--changes FILE` changes inputs as [a saved list](live-view.md#the-same-run-again) says. Give the same `--stop` as in `run`, since steps can depend on where a run ends; without it, the run ends at the last time of the question. If the run fails, what happened before that is explained all the same, with exit code 1.

`--format json` writes one object. All values are in SI units, and `null` stands for a number that is missing:

| Field | Is |
|---|---|
| `question` | `value`, `change` or `slow` |
| `name`, `component`, `unit`, `si_unit` | The variable, where it belongs to, its declared unit and that of the values |
| `determination` | For a value: `equation`, `group`, `state`, `event`, `input`, `parameter` or `signal` |
| `from`, `to` | The span, or twice the moment |
| `before`, `after` | The values at both ends. For a slow stretch, the mean step before it and in it |
| `remainder`, `doubtful` | What the reasons leave of the change, and whether that is more than a tenth. For a value, what the terms leave of it |
| `solved` | Whether the terms add up to the value. If the equation cannot be solved for the variable, they add up to zero |
| `reasons` | See below; for each kind the largest comes first |
| `text` | The answer as people read it |

A reason has `kind`, `name`, `component`, `value`, `time` and `count`, its place as `place`, `file`, `line` and `column`, and `variables` to ask about next. `level` is more than 0 for what is behind a `rate`.

| Question | Kinds |
|---|---|
| `value` | `equation`, its `term` and `condition`; the `variable` and `share` of a group; the `event` that set the value; the `rate` of a state |
| `change` | `state`, `input`, `parameter`, `event`, `signal`, `time` |
| `slow` | `work` (steps, rejected steps, iterations, events), `limit`, `event`, `failed`, `component` |

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success. Warnings and notes do not change this |
| 1 | A model has errors, a component, parameter or variable that was named does not exist or cannot have the value, a run failed, `realtime` found no step with the accuracy, `generate` found something without a fixed cost, `explain` found a reason, a run of `faults` failed, `optimise` or `site` found no design that keeps all limits, a state of `site` failed, `fit` found no minimum or a table that it cannot read for certain, `export` cannot make the wanted kind of unit or use a library named by `--runtime`, packages do not fit together or are not what they were, `doc` found a broken link, a failing example or, with `--check`, a page that is not up to date, a test of `test` failed, `cad` got a damaged file, a part that cannot be computed, or the name of a part or body that is not there, or `fmt` found a file with syntax errors or, with `--check`, one to be formatted |
| 2 | The command could not do its work: wrong arguments, a missing file, no installed library for `export`, no density for a part in `cad`, no test for `test`, or an output that cannot be written |
| 3 | In `test`, no test failed, but at least one could not run |

With code 2, the reason is on standard error.

## Output

| | Standard output | Standard error |
|---|---|---|
| `check` | What was found | The number of files and mistakes |
| `run` | The table, as CSV | Errors and warnings; the tables of `--summary`, `--energy` and [`--profile`](debugging.md#where-the-time-goes) |
| `run` with digital Verilog | What the program displays | Errors and warnings |
| `run` with both parts | The table, or with `--output` what `--converters` lists | Errors, warnings and what the program displays |
| `run --output FILE` | The same tables | Errors and warnings |
| `run --split` | The table | Errors and warnings; the [pieces and the error of each coupler](large-networks.md#pieces) |
| `run --places` | Where [a coupler would help](large-networks.md#finding-places), and nothing else | Errors and warnings |
| `faults` | The table and the reasons of runs that failed, or with `--list` the faults | Errors and warnings; the number of runs that failed |
| `optimise` | The answer | Errors and warnings; notes about the search, the reason of the first run that failed, and whether no design keeps all limits |
| `fit` | The answer, or with `--preview` how the tables were understood | Errors and warnings; notes about the measurements and the answer; with `--progress` a line for each computation |
| `explain` | The explanation | Mistakes that prevent any run |
| `why` | The answer | Errors and warnings |
| `realtime` | The error for each step size and the recommendation; with `--split` also the parts | Errors and warnings |
| `generate` | The files that were written | Errors and warnings |
| `export` | The file that was written, what it is for, the platforms on which it runs, and the states for Model Exchange | Errors, warnings and notes |
| `unit` | What the unit offers, or its component with `--source` | Errors and warnings |
| `cad` | The list, or the new text, or the name of the file that was written | Errors, warnings and notes; what changed in the file |
| `waves` | What was found, or the new text, or the name of the file that was written | Errors and warnings; what `--repair` replaced, and the errors of the memory; for `moor` the pull of the lines at rest |
| `site` | The answer | Errors and warnings; what was read from the table, and the reason why a state failed |
| `fmt` | The files that were changed, or would be with `--check` | Errors |
| `package` | The packages with versions and sources | Errors; packages with native code |
| `doc` | The number of files, or with `--check` those not up to date | Errors, warnings and links to the web |
| `diagram` | The picture, without `--output` | Errors |
| `test` | The report, or the names with `--list` | |
| `diff` | The differences, or the picture with `--output -` | Errors |

`run --energy` prints what each part supplied, stored and dissipated, and what left as heat through thermal ports. [What ports carry](language/reference.md#energy) tells which ports count. If a part has no ports for power, as a mechanism alone, it is in no account: the command says so, and names the variables called `energy` or `power` that the results have of it. It also warns if what a component [says about its energy](language/reference.md#energy) does not agree with its equations.

`run --fault` says on standard error when each fault began and ended, or that it did not begin. The table has a column with its name.

`faults --format csv` has a line for each run: `fault`, `began [s]`, `ended [s]`, `status` (`done` or `failed`), the values with their units, and `reason`. `--format json` is described in [faults.md](faults.md#studies). `--output` chooses the format by the ending `.csv` or `.json`.

If a run fails, the results up to that moment are written. It is no error if the reader of standard output stops early, as with `| head`.

The results of a netlist have one row for `.op`, one for each value for `.dc`, and one for each frequency for `.ac`. These three can be written only as CSV.

In CSV, the first line has the names of the variables with their units, as in `time [s],motor.i [A]`. Times are in seconds. Numbers have all their digits. Without `--interval`, there is a row for each step of the solver, and at an event one just before and one just after it.

## Values for parameters

`--set NAME=VALUE` can be given several times.

| Example | Changes |
|---|---|
| `R=4.7 kOhm` | A parameter |
| `gear.motor.R=2 Ohm` | A parameter of a part |
| `cell(2).R=2 Ohm`, `cell.R=2 Ohm` | One element of an array of parts, or all of them |
| `x=3 mm`, `x.value=3 mm` | The start of a variable |
| `x.priority=high` | How important that start is: `high`, `low` or `none` |
| `rest=valves.position.open` | A member of an enumeration, by its full name |

A value is a number with a unit or a constant expression, such as `{[1, 2], 'V'}`.

## JSON

`rustscape check --format json` writes one object to standard output:

```json
{
  "version": 1,
  "diagnostics": [
    {
      "severity": "error",
      "code": "unknown-name",
      "message": "nothing is called `suply` here",
      "labels": [
        { "file": "rc.scape", "line": 12, "column": 35, "text": "is not known" }
      ],
      "excerpt": "        battery = dc_voltage(v0 = suply);",
      "help": null
    }
  ]
}
```

| Field | Content |
|---|---|
| `version` | The version of this format. It grows if a field changes its meaning or is removed, not if one is added |
| `severity` | `error`, `warning` or `note` |
| `code` | The kind of problem, from the [list of messages](language/diagnostics.md). It stays the same when the wording of a message changes |
| `message` | What is wrong |
| `labels` | The places involved, the most important first; can be empty |
| `file`, `line`, `column` | A place; lines and columns count from one, and columns count characters. All are `null` for something that the compiler made, such as the balance of currents in a junction |
| `text` | What is at this place |
| `excerpt` | The source line of the first place, or `null` |
| `help` | Advice, or `null` |

With exit code 2, nothing is written to standard output.

`rustscape cad ... --format json` writes an object with `version`, `diagnostics` as above, and one of these. All numbers are in SI units, and what is not known is `null`.

| Command | Fields |
|---|---|
| `parts` | `parts`, a list with `name`, `bodies`, `solids`, `volume`, `volume_error`, `mass`, `centre`, `inertia` (a matrix about the centre), `features` (each with `kind`, `position`, `axis`, `radius`, `length` and `area`) and `problem`, one of the diagnostics or `null` |
| `joints` | `joints`, a list with `number`, `kind`, `others`, `confidence`, `clear`, `bodies`, `position`, `axis` and `reason` |
| those that make a text | `text`, `changed` (whether it differs from the old text), `changes` (each with `kind`, `bodies` and `text`), and `written`, the name of the file or `null` |

If a file cannot be read at all, `cad` writes the errors to standard error in both formats, and nothing to standard output.

`rustscape test --format json` writes an object with `version`, `status` (`passed`, `failed` or `broken`), the numbers `passed`, `failed` and `broken` of tests, and `files`. A test that could not run is `broken`.

| Part | Fields |
|---|---|
| `files` | `path`, `tests`, `messages` (diagnostics as above, if the file has mistakes) and `unused`, the stored curves that no test uses |
| `tests` | `name`, `case` or `null`, `line`, `column`, `status`, `checks` and `messages` |
| `checks` | `kind` (`limit`, `curve` or `error`), `text`, `line`, `column`, `status`, `variable`, `unit`, `message` in words, and `updated`, whether a curve was stored |
| | For limits: `lower` and `upper`, one of which can be `null`, the `value` that came and its `time` |
| | For curves: `first` and `largest`, where the run left the band, each with `time`, `stored`, `value` and `difference`, and `ends`, the last times of the stored curve and of the run if they differ |

Times are in seconds, other numbers in `unit`.

`rustscape diff --format json` writes an object with `version`, `same`, `old` and `new` (the names of the component, or `null` for a version that lacks it), and these lists. `same` is true if nothing differs, or parts were only `moved`.

| List | Fields |
|---|---|
| `parts` | `name`, `old_name`, `kind` (`part` or `port`), `changes` (some of `new`, `removed`, `changed`, `renamed`, `moved`), `component`, `old_component`, `values` (each with `name`, `old`, `new`; `null` if it is not set), `definition` (whether a definition behind the part differs), `old_position` and `new_position` (`place` and `turn`), `old_line` and `new_line` |
| `connections` | `change` (`new`, `removed` or `changed`), `carrier` (the domain or `signal`), `ends` that stay, `added`, `removed`, `old_lines` and `new_lines` |
| `others` | `section`, `name` or `null`, `old` and `new` (`text` and `line`, or `null`) |
| `definitions` | Names of other definitions in the project that the component uses and that differ |
| `unread` | Names of parts in other languages, which are not compared |
