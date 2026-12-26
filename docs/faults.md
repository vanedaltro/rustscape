# Faults

A part can say in what ways it fails. A model that uses it can then run with some of these faults, one at a time or together, and a study compares many of them. Besides, the wire at any node can open, and any two nodes of the same kind can touch, without a word about it in the model.

Nothing of this is in a model until somebody chooses it. A model without a chosen fault has the same equations, steps and results as one whose faults were deleted from the file.

The parts of the [library](library/README.md) and of the packages state their usual faults, which their reference pages list. [Two studies](fault-studies.md) use them: a motor that loses a phase, and a hydraulic power unit whose cooling fails.

The examples on this page are complete, and the tests run them. Tools in other languages have [the same functions](bindings.md#faults).

## A part that fails

```scape
component bulb
% A lamp whose resistance does not change with its temperature
  nodes
    p = foundation.electrical.electrical; % +
    n = foundation.electrical.electrical; % -
  end
  parameters
    R = {4, 'Ohm'}; % Resistance
  end
  variables (ExternalAccess = observe)
    v = {0, 'V'};
    i = {0, 'A'};
  end
  branches
    i : p.i -> n.i;
  end
  equations
    v == p.v - n.v;
    law : v == i*R;
  end
  faults
    fault burnt
    % The filament breaks
      parameters
        G = {1e-9, 'S'}; % What still conducts
      end
      equations
        law : i == G*v;
      end
    end
    fault worn
    % The filament gets thinner
      parameters
        factor = 3; % How many times as high the resistance is at the end
      end
      changes
        R = R*(1 + (factor - 1)*severity);
      end
    end
    fault stuck
    % The current stays as it is
      equations
        law : i == frozen(i);
      end
    end
  end
end
```

A name in front of an equation, as in `law : v == i*R`, lets a fault refer to it. While the fault `burnt` is active, its equation `law` takes the place of the one with this name. The fault `worn` leaves the equations alone and changes a parameter instead.

This circuit uses the lamp together with a coil:

```scape
component circuit
  components (ExternalAccess = observe)
    source = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
    coil = foundation.electrical.elements.inductor(l = {10, 'mH'});
    lamp = bulb;
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(source.p, coil.p);
    connect(coil.n, lamp.p);
    connect(lamp.n, source.n, ground.V);
  end
end
```

The parts say what can go wrong:

```console
$ rustscape faults . circuit --list
coil.open                                   The winding is interrupted. Its energy ends in the interruption, which has no arc.
    resistance = max({1e6, 'Ohm'}, 1000*r)  What is left of the way through it
coil.shorted                                Some turns touch each other. Their own current, which holds the field for a moment, is neglected; the energy of the lost field counts as lost.
    share = 0.1                             Share of the turns that is bridged
lamp.burnt                                  The filament breaks
    G = {1e-9, 'S'}                         What still conducts
lamp.worn                                   The filament gets thinner
    factor = 3                              How many times as high the resistance is at the end
    growth                                  it can grow slowly, over this time
lamp.stuck                                  The current stays as it is
```

A run can have one of these faults, or several:

```console
$ rustscape run . circuit --stop "8 ms" --record lamp.i --interval "2 ms" --fault "lamp.worn(factor = 2, from = 3 ms)"
time [s],lamp.worn,lamp.i [A]
0.0,healthy,4.934324553889826e-36
0.002,healthy,1.6520130509561277
0.004,faulty,1.7679876307281994
0.006,faulty,1.5541061415270718
0.008,faulty,1.5109239236337242
note: the fault `lamp.worn` began at 0.0030000000118733713 s
```

The column with the name of the fault says in which mode it is: `healthy`, `faulty` or, after its end, `ended`. [Calls](#choosing-faults) can add a fourth mode, `spent`.

## Choosing faults

The text that chooses a fault is its name with that of its part, and what differs from the defaults in brackets:

| Text | Fault |
|---|---|
| `lamp.burnt` | From the start to the end of the run |
| `lamp.worn(factor = 5, from = 2 ms)` | With another parameter, from a time on |
| `lamp.burnt(from = coil.i > {2, 'A'})` | When a condition becomes true |
| `lamp.burnt(from = 2 ms, until = 5 ms)` | Until a time. `until` can also be a condition |
| `lamp.worn(from = 2 ms, growth = 10 ms)` | Becomes complete slowly |
| `lamp.burnt(from = call)` | When the program asks for it |
| `drive.motor.stuck`, `cell(2).short`, `grid(1,3).short` | Of a part in a part, and of one element of an array |
| `open(coil.p)` | The wire at a node opens |
| `touch(lamp.p, lamp.n, resistance = 0.1 Ohm)` | Two nodes touch |

Values are written as on the [command line](command-line.md#values-for-parameters). A name that does not exist is an error that lists what there is.

**When.** A fault without `from` is there from the start: the model starts from the initial values of the faulty equations. With `from`, it is an event like any other. The solver ends a step at this moment, finds values that fit the new equations and goes on. States keep their values, such as the current of a coil and the speed of a mass.

**Conditions** can use every variable, input and parameter of the whole model, with the names that the results have. The fault begins at the moment at which the condition becomes true, which the run reports, and not at the next step. It stays from then on, even if the condition becomes false again; `until` ends it. A fault begins once, also if its condition becomes true again after the end; only a call can repeat it. If `until` holds already when the fault begins, it ends at the same moment. The moment is found within 1e-10 s, never too early.

**Calls.** With `from = call`, the model has one more input, such as `lamp.burnt.call`. The program calls `start_fault` and `end_fault`, as often as it likes; an input of a [mixed model](language/mixed-signal.md) or of an [FMI unit](fmi.md) works too. If `until` ends the fault first, its mode is `spent` until the program calls `end_fault`; then it can be called again. Only faults that were chosen can be called, because a fault that was not chosen is not in the model.

**Several faults** of one model are independent. If two of them change the same parameter, the one that was chosen first is applied first, and the next sees the changed value. If two replace the same equation, the first chosen of those that are active is in force.

## Writing faults

A section `faults` holds any number of `fault NAME ... end`. The comment below the name, or next to it, is the description that tools show. Inside, there are three kinds of sections, and at least one of the last two:

| Section | Says |
|---|---|
| `parameters` | What the user can choose. The names `from`, `until`, `growth` and `call` have a meaning in every fault |
| `equations` | Statements with a name. Each replaces the statement of the component with the same name. It must have as many equations, and it can use everything that the component can. An [`assert`](language/reference.md#checks) needs no name and counts only while the fault is active. If it is only about parameters, it counts from the start, so a wrong value is reported before the run |
| `changes` | `NAME = value;` for parameters and intermediates of the component, which have this value while the fault is active |

In `equations` and `changes` there are two more names:

- `severity` is the size of the fault. Without `growth`, it is 1 from the begin. With `growth = 10 ms`, it goes from 0 to 1 in this time at a constant rate and stays there. Only a fault whose text uses `severity` accepts `growth`. After the end of the fault it has no effect.
- `frozen(x)` is the value that `x` had at the moment before the fault began. This describes a valve that jams or a sensor that repeats its last value.

A statement with a name can be any of those in `equations`, also a whole `if ... end`. Initial equations cannot be replaced. A fault cannot change a parameter that decides which equations and parts there are, such as the size of an array.

A component that [extends](language/reference.md#extending-a-component) another one has its faults too, and can replace its named equations in faults of its own. In a [mechanism](language/mechanisms.md), a fault cannot change what the bodies and joints are made of, such as their masses and dampings; the parts at its ports can have such faults. Faults are an addition of this project, so files in the compatible language (`.ssc`) cannot state any. Their parts can still have open and touching connections.

`rustscape check` also compiles each stated fault once with its defaults, so a mistake in one shows without choosing it. The [reference pages](packages.md#reference-pages) of a package list the faults of each component. [Diagrams](packages.md#diagrams) show the healthy model.

## Wires

`open(coil.p)` separates the node `coil.p` from everything that is connected to it. `touch(a.p, b.n)` connects two nodes, which must belong to the same domain; it need not be an electrical one. Nodes have the names that they have in the model, with the parts around them.

A real break is not perfect, and neither is a real contact. So something remains:

| Domain | Open, `leakage` | Touching, `resistance` |
|---|---|---|
| Electrical | 1 nS | 1 mOhm |
| Others | a billionth of the ratio of the usual flow to the usual difference of the domain | a thousandth of the ratio of the usual difference to the usual flow; a millionth for what a flow carries along, such as the energy of a gas |

Both can be chosen, as in `open(coil.p, leakage = 1 uS)`. In a domain with several pairs of variables, each has its own, such as `leakage_Phi`. A wire that closes again after `until` is a contact with `resistance`.

**Coils.** The current of a coil cannot stop at once. If the wire next to it opens, the current goes on through the leakage, and the voltage is what this takes: a few amperes through 1 nS are billions of volts for a moment. Real contacts draw an arc instead. The energy of the coil ends in the leakage in both cases, and what happens elsewhere afterwards is the same. Whoever wants to see the voltage chooses a `leakage` that fits the contact, or models the arc.

With 10 mH and 1 nS, the current ends within some 1e-11 s. Late in a long run, times do not have enough digits for steps as short as this, and the run stops with `step-too-small` and the name of the fault. A larger `leakage`, such as 1 uS, avoids this.

```console
$ rustscape run . circuit --stop "8 ms" --record coil.i --record "coil.v" --interval "2 ms" --fault "open(coil.p, from = 5 ms, leakage = 0.01 S)"
time [s],coil.v [V],coil.i [A],open(coil.p)
0.0,12.0,4.93432455388963e-36,healthy
0.002,5.391947796175489,1.6520130509561277,healthy
0.004,2.4227587119486067,2.3943103220128474,healthy
0.006,-0.007847185808714187,0.11546006909431457,faulty
0.008,7.877618149451203e-11,0.11538461538385791,faulty
note: the fault `open(coil.p)` began at 0.005000000011873375 s
```

**Loose parts.** If the last connection between a part of a network and its reference opens, no equation says what its potential is. The leakage does: it holds the loose part at the potential of the other side of the gap, with hardly any flow. So such a model runs. A model that has no reference even while it is healthy is refused as before.

**Contacts that contradict.** Two ideal voltage sources that touch have a very high current, and not an error, for the same reason.

## Studies

A study runs a model without faults and then with each of several cases, and compares some values:

```console
$ rustscape faults . circuit --stop "20 ms" --show lamp.i --show "max(coil.v)" --fault lamp.burnt --fault "lamp.worn(from = coil.i > {2.5, 'A'}, growth = 5 ms)" --fault "touch(lamp.p, lamp.n, from = 10 ms) + open(coil.p, from = 15 ms, leakage = 1 mS)"
fault                                                                                   began  ended  lamp.i [A]  max(coil.v) [V]
(none)                                                                                      -      -     2.99899               12
lamp.burnt                                                                                0 s      -      1.2e-8               12
lamp.worn(from = coil.i > {2.5, 'A'}, growth = 5 ms)                              0.0044794 s      -           1               12
touch(lamp.p, lamp.n, from = 10 ms) + open(coil.p, from = 15 ms, leakage = 1 mS)       0.01 s      -  2.99925e-6               12
```

`--show` names variables, whose values at the end are compared, or `max(NAME)` and `min(NAME)` for the largest and smallest value of the whole run. Without it, the study shows the outputs of the model. Without `--fault`, it has one case for each fault that the parts state. `-o table.csv` and `-o table.json` write files, and `--format csv` prints the same.

The first run is always the healthy one. Runs go on all cores at the same time. Neither the order nor a digit of the table depends on their number.

A run that fails does not end the study. Its line has `failed`, the reason stands below, and the exit code is 1:

```scape
component fuse_test
  outputs
    left = {0, 'V'}; % Voltage at the end
  end
  parameters
    tau = {1, 'ms'};
  end
  variables
    v = {value = {5, 'V'}, priority = priority.high};
  end
  equations
    left == v;
    law : tau*der(v) == -v;
  end
  faults
    fault fast % It takes a tenth of the time
      changes
        tau = tau/10;
      end
    end
    fault reversed % Below 1 V the law has no solution
      equations
        law : tau*der(v) == -{1, 'V'}*sqrt(v/{1, 'V'} - 1);
      end
    end
  end
end
```

```console
$ rustscape faults . fuse_test --stop "20 ms"
fault     began  ended      left [V]
(none)        -      -     1.0414e-8
fast        0 s      -  -3.50894e-42
reversed    0 s      -        failed

reversed failed: [step-too-small] at 0.004000008864718751 s: the simulation cannot continue at 0.004000008864718751 s; its steps became too small
1 of 3 runs failed
```

A mistake in the study itself, such as a fault that does not exist, ends it before the table.

In JSON, `outputs` has the names and units of the compared values. `cases` has an object for each run: the chosen `fault`, the `status` (`done` or `failed`), the `values` in the order of the outputs, the `changes` with the fault, the time in seconds and `began` or `ended`, and `errors`, which is `null` or a list of messages.

## What else knows about faults

| | |
|---|---|
| Results | A column with the mode of each chosen fault, whatever else is recorded, and the [mode changes](language/events.md#mode-charts) with their times |
| Errors | If a run with faults fails, the message names each chosen fault and whether it was active |
| [Energy accounts](language/reference.md#energy) | They cover faults. What flows through an open or touching connection is an account of its own, with losses. A fault that replaces an equation is judged like the rest of the component: if it creates energy, the balance shows it. |
| Snapshots | Contain the state of the faults. A run can go back to before a fault |
| Adjustable parameters | `lamp.worn.factor`, `lamp.worn.from`, `lamp.worn.until` and `lamp.worn.growth` can be adjustable, if they were given or have a default. Sweeps, fits and sensitivities use them like others. |
| Operating points, linear models | They have the faults that are active at the present time. Without a run, these are those without `from` |
| [Phasors](phasors.md) | Faults change the amplitudes. They can begin at a time, on a call, or on a condition about something that does not alternate, such as a temperature or a speed. A condition about an alternating quantity is refused with a message |
| [Steps with a fixed cost](realtime.md), C source | They contain the chosen faults. A fault begins at the first step at or after its time, as other events do there. Calls are inputs of the C code |
| [FMI units](fmi.md) | A unit contains the faults that were chosen when it was written. Calls are inputs of the unit |
| [Mixed signals](language/mixed-signal.md) | A model in Scape can have faults, and a digital signal can call them. Programs in Verilog-AMS state none, so choosing one is refused |
| [Verilog-A](language/verilog-a.md), [netlists](spice.md) | A module or subcircuit as a part of a model in Scape states no faults, but its connections can open and touch. Alone, such a program is refused |

## Why it is like this

Faults are often written as a second set of branches in every equation, or by parts with switches between the real ones. The first makes healthy models hard to read, and the second changes them. Here the healthy equations stay as they are. The name in front of an equation is the only trace of a fault, and it helps a reader too.

A replaced equation and a changed parameter cover the usual ways to fail: something breaks (`burnt`), moves away (`worn`), sticks (`stuck`), leaks or loses its strength. The number of equations stays the same, which is checked when the model is built.

Choosing happens before compiling because a model with every possible fault in it would be larger and slower, and would no longer be the healthy one. The price is that a study compiles each case, which it does on all cores.
