# Find out what a model does

## Why a model does not start

Every variable can have a value that it should start from. If they do not suit the equations, a run begins with a warning and other values, or not at all. `rustscape explain` finds the reason:

```console
$ rustscape explain lever.scape
warning[conflicting-targets]: the initial values of `a`, `b` and `c` cannot all hold
  lever.scape:3:5: `a` should be 1 m; the closest is 1.66667 m
    |     a = {value = {1, 'm'}, priority = priority.high};
    |     ^
  lever.scape:4:5: `b` should be 2 m; the closest is 2.66667 m
  lever.scape:5:5: `c` should be 5 m; the closest is 4.33333 m
  lever.scape:8:5: `lever`: c = a + b
  help: remove one of these initial values, or give it a low priority
```

It names only the initial values that take part in the conflict, and the equations and bounds that link them. The closest values are those that meet all equations with the smallest changes in total.

| Message | Meaning |
|---|---|
| `conflicting-targets` | Initial values with high priority contradict each other. The run would start from other values |
| `conflicting-equations` | The equations contradict each other or leave the bounds of a variable, whatever the initial values are |
| `undefined-value` | An equation has no value there, such as the logarithm of zero |
| `hard-start` | No values were found, although nothing is known to conflict. An initial value near the solution can help |

Models with too few or too many equations are not run at all; the message of `run` explains why, and so does `rustscape check --model NAME`. Without `--model`, `check` does not count equations.

## Where the time goes

`rustscape run --profile` shows which components cause the work of a run. This plant has a valve that opens and closes all the time:

```console
$ rustscape run tank plant --stop 20 --profile -o plant.csv
     steps  rejected  iterations    events  component
      1803         0           0        95  `outlet`
        18         0        1750         1  `bell`
         0         0          99         0  `basin`
        32         0         197         0  limits, and events from outside
causes of events:
  48 x the event on `outlet.level > 1.1` in `outlet` (tank/valve.scape:12:15)
  47 x the event on `outlet.level < 0.9` in `outlet` (tank/valve.scape:14:19)
  1 x the condition `bell.x > 0.5` in `bell` (tank/alarm.scape:9:7)
```

| Column | Belongs to the component |
|---|---|
| steps | whose variable has the largest error and so limits the step, or whose event the solver still recovers from |
| rejected | whose variable made the solver throw a step away |
| iterations | whose variable changed most in this iteration of Newton's method |
| events | whose condition caused the event |

The last row has what no component is to blame for, such as steps that `--max-step` or the end of the run cut short. The numbers of the columns add up to those of `--summary`. A profile does not change results.

A last table, left out here, says how many seconds each kind of work took, such as equations, factorisation and events. These times differ from run to run.

A component with many steps usually has events in quick succession, or a time constant far below the others. A distance between the thresholds for opening and closing, or a smooth transition, often makes the difference.

In a large network every step takes long, whoever causes it. [Large networks](large-networks.md) says what helps then.

`rustscape why` says more about one stretch of a run, and also [why a variable has its value or changes](why.md).

## In Rust

`rustscape::session` has `Simulation::explain_start`, and `Simulation::profile` after a run with `Options::profile`. Both give plain data besides the text. With the same option, `Simulation::times` tells how long the run spent on equations, factorisation, events and other kinds of work.
