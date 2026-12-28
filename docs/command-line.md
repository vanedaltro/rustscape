# The command line

`rustscape` checks, runs, explains, exports and formats models, shows simulation units, recommends settings for steps with a fixed cost, makes mechanisms from CAD files, and installs and describes packages of models. The [tutorial](tutorial/README.md) introduces it; `rustscape --help` and `rustscape COMMAND --help` list all options. This page describes what scripts can rely on.

| Command | Does |
|---|---|
| `rustscape check [PATH ...]` | Looks for mistakes without simulating |
| `rustscape run PATH [COMPONENT]` | Simulates a model and writes a table, or runs [digital Verilog](language/verilog.md) and writes waveforms |
| `rustscape faults PATH [COMPONENT]` | Compares a model with and without [faults](faults.md#studies), or lists them with `--list` |
| `rustscape optimise PATH [COMPONENT]` | Searches [the best values of parameters](#the-best-design) while limits hold |
| `rustscape explain PATH [COMPONENT]` | Says [why a model does not start](debugging.md#why-a-model-does-not-start) from the wanted values |
| `rustscape why PATH [COMPONENT]` | Says [why a run did what it did](#why-a-run-did-what-it-did): what is behind a value, a change or a slow stretch |
| `rustscape realtime PATH [COMPONENT]` | Recommends step size and iterations for [steps with a fixed cost](realtime.md) |
| `rustscape generate PATH [COMPONENT]` | Writes [C source](realtime.md#c-source) for steps with a fixed cost |
| `rustscape export PATH [COMPONENT]` | Writes an [FMI 3.0 unit](fmi.md) for other simulation tools |
| `rustscape unit FILE` | Shows the inputs, outputs and parameters of an [FMI unit](fmi.md#import) |
| `rustscape osdi FILE` | Loads a library of [compiled compact models](osdi.md) and shows its models |
| `rustscape cad parts\|write\|joints\|update FILE` | Lists the parts of a STEP file, and makes [a mechanism](#mechanisms-from-step-files) from them or brings it up to date |
| `rustscape fmt [PATH ...]` | Writes files in the standard style |
| `rustscape package install\|update\|list` | Installs and lists the [packages](packages.md) that a project uses |
| `rustscape doc [DIRECTORY]` | Writes [reference pages](packages.md#reference-pages) for a package |
| `rustscape diagram PATH [COMPONENT]` | Draws the parts and connections of a component [as SVG](packages.md#diagrams) |

A path is a model file or a directory. A directory is the root of the names in it: with `rustscape run models pumps.gear`, the model is in `models/pumps/gear.scape`. Definitions elsewhere are found with `--library DIRECTORY`.

If a path lies in a directory with `rustscape.toml`, the packages that this file names can be used as well, once they are installed. The directory itself stands for the models in it.

Except for `fmt`, `doc` and `diagram`, the commands for models also take files in [Verilog-A](language/verilog-a.md), which end in `.va`. Each is a program of its own. `COMPONENT` is then a module, `--library` a directory for included files, and what the program displays in `run` goes to standard error.

Modules in Verilog-A that belong to a project are given with `--verilog FILE.va`, also several times. Then components can use them, and `COMPONENT` can be a module. `--discipline NAME=DOMAIN` names the domain for a discipline that has none of its own. [Both languages in one project](language/verilog-a.md#both-languages-in-one-project) has the rules.

A robot in URDF is given with `--robot FILE.urdf`, also several times. Components can use it under the name of the robot, with [a port for each driven joint](multibody.md#robots-from-files). `--meshes FOLDER` says where the files of its meshes are; without it, they are left out.

`run --view FILE.html` writes [a page that shows the motion](multibody.md#a-page-with-the-motion) of the mechanisms in a model, with plots of what `--plot PATTERN` names. The table is then written only if `--output` asks for it, where `-` is standard output.

`run --watch` shows [the run while it goes on](live-view.md#from-the-command-line) in your browser, at the speed that `--pace` says. Inputs, and parameters that `--tunable` names, can be changed there. `--save-changes` writes when that happened, and `--changes` repeats it exactly.

`check` and `run` also take programs in [digital Verilog](language/verilog.md), which end in `.v`. Further files of the program are given with `--verilog FILE.v`. A run goes on until the program ends it, nothing is left to do, or `--stop` is reached. `--output` ends in `.vcd` or `.fst` and gets the nets and variables that `--record` and `--without` choose; without it, the program itself can write such files below the current directory. Options about equations and tables are refused.

Files in Verilog-AMS with a digital and an analog part end in `.vams`. `run` writes the analog variables as a table and, with `--waves FILE`, the digital ones as `.vcd` or `.fst`; `--converters` lists the inserted converters. With `--digital FILE.v` and `--link`, a model in Scape runs together with digital Verilog. [Mixed signals](language/mixed-signal.md) has the rules.
`run` and `check` use simulation units of other tools with `--unit [NAME=]FILE`, as described in [fmi.md](fmi.md#import).

`run` and `check` use [compiled compact models](osdi.md) with `--osdi FILE`. The file is native code and [runs with your rights](osdi.md#libraries-from-others); without this option, none is ever loaded. `--simulator-value NAME=NUMBER` answers models that ask for `$simparam("NAME")`, compiled or in Verilog-A.

`run`, `explain`, `export`, `generate` and `realtime` use a model with [faults](faults.md) that `--fault TEXT` chooses, also several times. In `faults`, each `--fault` is a run of its own; ` + ` joins faults for the same run.

With `--phasor "50 Hz"`, `run` and `export` compute [amplitudes](phasors.md) instead of waves, and `--rotating NAME` names angles that turn with the network, also several times. A column `load.i` becomes `load.i.re` and `load.i.im`.

`rustscape run` also takes a [SPICE netlist](spice.md): a file that ends in `.cir`, `.ckt`, `.net`, `.sp`, `.spi`, `.spice` or `.cki`. It runs the analysis of the netlist, or the one that `--analysis` names, by its kind (`op`, `dc`, `ac`, `tran`) or its number. `--dialect` says which program it was written for, `--set load=4k7` changes a parameter of `.param` or the temperature `temp`, and `--library` allows including files from a directory.

For all commands, the subcircuits of netlists below a directory, or of a netlist given with `--library`, are [components for models](spice.md#subcircuits-in-scape). `--dialect` counts for them too.

`run --watch` serves its page [to this computer only](live-view.md#who-can-see-the-page). Only `rustscape package install` and `update` use the network, and only if a package is on it; `--offline` prevents that. Programs can do the same with the same options from [several languages](bindings.md).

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
| 1 | A model has errors, a component, parameter or variable that was named does not exist or cannot have the value, a run failed, `realtime` found no step with the accuracy, `generate` found something without a fixed cost, `explain` found a reason, a run of `faults` failed, `optimise` found no design that keeps all limits, `export` cannot make the wanted kind of unit or use a library named by `--runtime`, packages do not fit together or are not what they were, `doc` found a broken link, a failing example or, with `--check`, a page that is not up to date, `cad` got a damaged file, a part that cannot be computed, or the name of a part or body that is not there, or `fmt` found a file with syntax errors or, with `--check`, one to be formatted |
| 2 | The command could not do its work: wrong arguments, a missing file, no installed library for `export`, no density for a part in `cad`, or an output that cannot be written |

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
| `explain` | The explanation | Mistakes that prevent any run |
| `why` | The answer | Errors and warnings |
| `realtime` | The error for each step size and the recommendation; with `--split` also the parts | Errors and warnings |
| `generate` | The files that were written | Errors and warnings |
| `export` | The file that was written, what it is for, the platforms on which it runs, and the states for Model Exchange | Errors, warnings and notes |
| `unit` | What the unit offers, or its component with `--source` | Errors and warnings |
| `cad` | The list, or the new text, or the name of the file that was written | Errors, warnings and notes; what changed in the file |
| `fmt` | The files that were changed, or would be with `--check` | Errors |
| `package` | The packages with versions and sources | Errors; packages with native code |
| `doc` | The number of files, or with `--check` those not up to date | Errors, warnings and links to the web |
| `diagram` | The picture, without `--output` | Errors |

`run --energy` prints what each part supplied, stored and dissipated, and what left as heat through thermal ports. [What ports carry](language/reference.md#energy) tells which ports count. It also warns if what a component [says about its energy](language/reference.md#energy) does not agree with its equations.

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
