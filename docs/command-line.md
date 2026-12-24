# The command line

`rustscape` checks, runs, exports and formats models, shows simulation units, and recommends settings for steps with a fixed cost. The [tutorial](tutorial/README.md) introduces it; `rustscape --help` and `rustscape COMMAND --help` list all options. This page describes what scripts can rely on.

| Command | Does |
|---|---|
| `rustscape check [PATH ...]` | Looks for mistakes without simulating |
| `rustscape run PATH [COMPONENT]` | Simulates a model and writes a table |
| `rustscape realtime PATH [COMPONENT]` | Recommends step size and iterations for [steps with a fixed cost](realtime.md) |
| `rustscape generate PATH [COMPONENT]` | Writes [C source](realtime.md#c-source) for steps with a fixed cost |
| `rustscape export PATH [COMPONENT]` | Writes an [FMI 3.0 unit](fmi.md) for other simulation tools |
| `rustscape unit FILE` | Shows the inputs, outputs and parameters of an [FMI unit](fmi.md#import) |
| `rustscape fmt [PATH ...]` | Writes files in the standard style |

A path is a model file or a directory. A directory is the root of the names in it: with `rustscape run models pumps.gear`, the model is in `models/pumps/gear.scape`. Definitions elsewhere are found with `--library DIRECTORY`.

`run` and `check` use simulation units of other tools with `--unit [NAME=]FILE`, as described in [fmi.md](fmi.md#import).

The command never uses the network. Programs can do the same with the same options from [several languages](bindings.md).

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success. Warnings and notes do not change this |
| 1 | A model has errors, a component, parameter or variable that was named does not exist or cannot have the value, a run failed, `realtime` found no step with the accuracy, `generate` found something without a fixed cost, `export` cannot make the wanted kind of unit or use a library named by `--runtime`, or `fmt` found a file with syntax errors or, with `--check`, one to be formatted |
| 2 | The command could not do its work: wrong arguments, a missing file, no installed library for `export`, or an output that cannot be written |

With code 2, the reason is on standard error.

## Output

| | Standard output | Standard error |
|---|---|---|
| `check` | What was found | The number of files and mistakes |
| `run` | The table, as CSV | Errors and warnings; the tables of `--summary` and `--energy` |
| `run --output FILE` | The tables of `--summary` and `--energy` | Errors and warnings |
| `realtime` | The error for each step size and the recommendation; with `--split` also the parts | Errors and warnings |
| `generate` | The files that were written | Errors and warnings |
| `export` | The file that was written, what it is for, the platforms on which it runs, and the states for Model Exchange | Errors, warnings and notes |
| `unit` | What the unit offers, or its component with `--source` | Errors and warnings |
| `fmt` | The files that were changed, or would be with `--check` | Errors |

If a run fails, the results up to that moment are written. It is no error if the reader of standard output stops early, as with `| head`.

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
