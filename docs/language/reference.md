# How models are written

This page explains what the parts of a model file mean. The exact form of every construct is in [grammar.md](grammar.md), and the functions that expressions can use are in [functions.md](functions.md).

A model states what is true of a thing, not how to compute it. The compiler works out which equation gives which variable.

```scape
component thermometer
% A small body that warms up to the temperature around it
  parameters
    delay_time = {30, 's'};
    around = {80, 'degC'};
  end
  variables
    T = {value = {20, 'degC'}, priority = priority.high};
  end
  equations
    delay_time*der(T) == around - T;
  end
end
```

The page describes what works today. Parts of the language that are recognised but not translated yet are listed [at the end](#not-supported-yet); each gives an error at its place.

## Files and names

Each file defines one thing: a component or a domain. The definition has the name of the file, so `gear.scape` contains `component gear`.

Directories are namespaces. With the root `models`, the file `models/pumps/gear.scape` defines `pumps.gear`. A directory may also be written `+pumps`; the sign is not part of the name. Hidden directories and files of other kinds are skipped.

| Ending | Meaning |
|---|---|
| `.scape` | The whole language |
| `.ssc` | Only what Simscape files may contain; native additions are an error |

Names below `foundation` belong to the built-in library. It is this project's own work and contains only a few items so far: the electrical domain with a resistor, capacitor, inductor, constant voltage source and reference, and the translational and rotational mechanical domains, each with a base component for elements with two ports. Any other name below `foundation` is an error that says the item is not available yet.

A file refers to other definitions by their full names, or imports them:

```scape
import foundation.electrical.electrical;
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage as battery;

component torch
  parameters
    filament = {15, 'Ohm'};
  end
  nodes
    contact = electrical;
  end
  components
    cell = battery(v0 = {3, 'V'});
    lamp = resistor(R = filament);
  end
  connections
    connect(cell.p, contact, lamp.p);
    connect(cell.n, lamp.n, *);
  end
end
```

A name is looked up in this order:

1. names from `let` and loops, innermost first;
2. members of the component, including those it inherits;
3. built-in functions, `time` and `pi`;
4. imports of the file;
5. names at the roots.

If two imports supply different things with one name, that is an error only where the name is used, and the message lists both. Files next to each other do not see each other without the full name or an import. Files may import each other; a component that contains or extends itself is an error.

## Members

| Section | Contains |
|---|---|
| `parameters` | Values that stay the same during a run |
| `variables` | Values that change |
| `nodes` | Connection points |
| `inputs`, `outputs` | Signals with a direction |
| `intermediates` | Named expressions |
| `components` | Other components |

Members may be used before they are declared, in any order.

### Units and sizes

`{4.7, 'kOhm'}` is a value with a unit. A parameter or variable has the unit and size of its declared value. Later values may have any unit of the same kind and are converted. Adding metres to seconds is an error, as is a plain number in the place of a quantity.

A value may be an array, as in `{[1, 2, 3], 'm'}`. In results the elements have names of their own: `x(1)`, or `x(2,1)` in a matrix.

Temperatures in `degC` and `degF` are absolute, so `{20, 'degC'}` is 293.15 K. A parameter section with `Conversion = relative` reads them as differences.

### Parameters

A default may depend on other parameters:

```scape
component pipe_section
  parameters
    diameter = {25, 'mm'};
    len = {2, 'm'};
    area = pi*diameter^2/4;
    volume = area*len;
    [rows, columns] = size([1, 2; 3, 4; 5, 6]);
    material = 'copper';
    insulated = false;
  end
  outputs
    contents = {0, 'l'};
  end
  equations
    contents == volume;
  end
end
```

Changing `diameter` from outside changes `area` and `volume` too.

Most parameters stay adjustable in a finished model. Those that decide its structure do not: a parameter used in a size, an index, the range of a loop or the condition of a section is *structural*, and another value means building the model again. The compiler finds them without being told. Text and logical parameters are always fixed.

### Variables

A variable has a value and settings for the start of a run:

```scape
component dropped_ball
  parameters
    gravity = {9.81, 'm/s^2'};
  end
  variables
    height = {value = {2, 'm'}, priority = priority.high, nominal = {1, 'm'}, imin = {0, 'm'}};
    speed = {value = {0, 'm/s'}, priority = priority.high};
  end
  variables (Event = true)
    bounces = 0;
  end
  equations
    der(height) == speed;
    der(speed) == -gravity;
  end
end
```

| Setting | Meaning |
|---|---|
| `value` | Value at the start; also gives size and unit |
| `priority` | `priority.high` is met if at all possible, `priority.low` if it does not disturb the others, `priority.none` is only a first guess |
| `nominal` | Typical size, used to judge accuracy |
| `imin`, `imax` | Limits of the value at the start |

A plain value such as `x = {0, 'm'}` is a first guess. With `Event = true` a variable changes only at events.

### Access

| `Access` | Who can use the member |
|---|---|
| `public` (default) | Everyone |
| `protected` | The component and those that extend it |
| `private` | Only the component |

`ExternalAccess` limits what the user of a finished model may change: only members with `modify` can be set, not those with `observe` or `none`. Members that are not public cannot be set in any case.

| Attribute | Of | Effect |
|---|---|---|
| `Access`, `ExternalAccess` | members | see above |
| `Conversion` | parameters, variables, signals | `relative` reads temperatures as differences |
| `Event` | variables | changes only at events |
| `Balancing` | variables of a domain | adds up to zero in a junction |
| `Initial` | equations | holds only at the start |
| `Hidden` | component, domain | not offered as a model |
| `Propagation` | component | `blocks` keeps domain parameters from passing |
| `CompileReuse`, `MATLABEvaluation`, `Size` | | accepted with a note, without effect |

## Domains, branches and references

A domain describes a kind of connection. Values that are equal at connected nodes are ordinary variables; flows that add up to zero have `Balancing = true`.

```scape
domain shaft
% Rotating shaft
  parameters
    grease = {0.1, 'N*m*s'};
  end
  variables
    w = {value = {0, 'rad/s'}, nominal = {100, 'rad/s'}};
  end
  variables (Balancing = true)
    t = {0, 'N*m'};
  end
  intermediates
    drag = grease*w;
  end
end
```

A domain may also have equations between its own variables. A domain with `nodes` instead bundles other domains: a node of `pair` with the parts `a` and `b` is connected as a whole, or by `x.a` and `x.b`.

In a component, equations use a node's variables, parameters and intermediates as `node.name`. Flows can be used only in `branches`, where a variable of the component flows from one node to another. `*` is the reference, a place that takes any flow.

```scape
component flywheel
  parameters
    inertia = {0.2, 'kg*m^2'};
  end
  nodes
    rim = foundation.mechanical.rotational.rotational;
  end
  variables
    t = {0, 'N*m'};
    w = {value = {10, 'rad/s'}, priority = priority.high};
  end
  branches
    t : rim.t -> *;
  end
  equations
    w == rim.w;
    t == inertia*der(w);
  end
end
```

A domain parameter has one value in each network. A node supplies another value than the default with `rim = shaft(grease = {0.3, 'N*m*s'})`. The value passes through all components, except those with `Propagation = blocks`.

## Equations

`==` states that two sides are equal. `v == i*R` and `i == v/R` mean the same. If one side is an array, the equation holds for each element, and a single value on the other side counts for all.

| Form | Meaning |
|---|---|
| `der(x)` | Rate of change |
| `time` | Time since the start of the run, in seconds |
| `nozc(x)` | `x`, without looking for the exact time of its jumps |
| `let ... in ... end` | Names for parts of the equations |
| `if ... else ... end` | Different equations or values under conditions |

```scape
component motor_brake
  parameters
    limit = {5, 'N*m'};
    slope = {0.4, 'N*m*s/rad'};
  end
  inputs
    w = {20, 'rad/s'};
  end
  outputs
    t = {0, 'N*m'};
    heat = {0, 'W'};
  end
  intermediates
    wanted = slope*w;
  end
  equations
    let
      power = t*w;
      share = if w > {0, 'rad/s'}, 0.9 else 1 end;
    in
      heat == share*power;
    end
    if wanted > limit
      t == limit;
    else
      t == wanted;
    end
  end
end
```

Definitions in `let` may stand in any order and are visible only inside. Intermediates are the same for a whole component; other components can use them, but they are not among the results of a run.

An `if` between equations needs an `else`, and each branch must have the same number of equations, where an array counts once for each element. If they differ, the error lists the number of every branch. A condition that depends only on structural parameters chooses its branch when the model is built, and only that branch has to fit the unknowns.

`(Initial = true)` marks equations that hold only at the start. Each takes the place of an initial value:

```scape
component settling_tank
  variables
    level = {0, 'm'};
    outflow = {0, 'm/s'};
  end
  equations
    der(level) == -outflow;
    outflow == level*{0.1, '1/s'};
  end
  equations (Initial = true)
    outflow == {5, 'cm/s'};
  end
end
```

Functions marked in [functions.md](functions.md) work on values that change; the others need values known before the run. Two values that change continuously cannot be compared with `==`, because they are hardly ever exactly equal.

## Components in components

`name = definition(parameter = value, ...)` adds a component. Values may be expressions of the parent's parameters. The start of a variable is set with `x = {value = ..., priority = ...}`, or with `x.value` and `x.priority`.

`connect` joins nodes of the same domain, any number at once. It also joins signals: the first is the source, which is an input of this component or an output of a part, and the others receive its value, converted to their unit. An input has one source. An input or output declared without a value takes the size and unit of what it is connected to.

```scape
component filter_chain
  parameters
    stages = 4;
    R = {1, 'kOhm'};
    C = {100, 'nF'};
    grounded = true;
  end
  components
    source = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
  end
  for k = 1:stages
    components
      r(k) = foundation.electrical.elements.resistor(R = R);
      c(k) = foundation.electrical.elements.capacitor(c = C*k, vc = {value = {0, 'V'}, priority = priority.high});
    end
    connections
      connect(r(k).n, c(k).p);
      connect(c(k).n, source.n);
    end
  end
  for k = 1:stages-1
    connections
      connect(r(k).n, r(k+1).p);
    end
  end
  connections
    connect(source.p, r(1).p);
  end
  if grounded
    connections
      connect(source.n, *);
    end
  end
  variables
    highest = {0, 'V'};
  end
  equations
    highest == max([c.vc]);
  end
end
```

A loop repeats components and connections. The elements of an array must be complete, from 1 on. `r(2).i` is a member of one element, and `[c.vc]` collects one member from all.

A section under `if` exists only if its condition holds. That way a parameter can add a port, or replace one set of equations by another.

A parent can use members of its parts, but not the parts of its parts.

### Extending a component

`component name < base` starts with everything that `base` has: members, branches, equations and connections.

```scape
component diode_like < foundation.electrical.branch
% Conducts well in one direction
  parameters
    on = {0.1, 'Ohm'};
    off = {1e6, 'Ohm'};
  end
  equations
    v == if v > {0, 'V'}, on*i else off*i end;
  end
end
```

This component has the terminals `p` and `n` and the variables `i` and `v` of its base. Private members of the base stay out of sight, and their names are free. An inherited member cannot be declared again.

## Using models from Rust

```rust
use rustscape_lang::model::Project;

let project = Project::new().root("models");
for message in project.check() {
    eprintln!("{message}");
}
let model = project.model("pumps.gear", &[("displacement", "12 cm^3/rev")]);
```

`check` compiles every component with its default values and returns all mistakes. `model` builds one component with everything in it; the result is ready for `rustscape-compile`. Values given to `model` are a number with a unit, or any constant expression. A `name.value` or `name.priority` sets the start of a variable.

## Messages

Every message has a code, a file, line and column, and the source line. Independent mistakes are reported together. Codes of the parser are in [grammar.md](grammar.md#errors); these come from the meaning of a model:

| Code | Meaning |
|---|---|
| `access` | A member may not be used or set here |
| `ambiguous-name` | A name can mean several things |
| `argument-count` | Too many or too few arguments or values |
| `bundle` | A bundle stands where a single node is needed |
| `conflicting-sources` | A signal has several sources |
| `continuous-equality` | Values that change continuously are compared with `==` |
| `cyclic-composition` | A definition contains itself |
| `cyclic-import` | Files import each other; only a note |
| `cyclic-inheritance` | A component extends itself |
| `cyclic-value` | A value depends on itself |
| `domain-mismatch` | Things of different kinds are connected |
| `duplicate-name` | A name is declared or set twice |
| `equation-count` | Branches have different numbers of equations |
| `file-name` | A definition and its file have different names |
| `index-out-of-range` | An index is not between 1 and the size |
| `internal` | A mistake in rustscape itself; please report it |
| `invalid-attribute` | An attribute has an unknown value |
| `invalid-bounds` | The lower limit is above the upper one |
| `invalid-connection` | A signal is connected against its direction |
| `invalid-exponent` | A quantity has an exponent it cannot have |
| `invalid-name` | Something else than a name is declared |
| `invalid-nominal` | A typical size is not positive |
| `invalid-override` | A value given from outside is not an expression |
| `invalid-range` | A loop does not run over whole numbers |
| `invalid-unit` | A unit is not known or cannot be used here |
| `invalid-value` | An operation is not possible with this value |
| `misplaced` | Something stands where it has no meaning |
| `misplaced-function` | A function stands inside a component |
| `missing-element` | An array of components is incomplete |
| `no-derivative` | A value that jumps has no rate of change |
| `no-effect` | An attribute is accepted but changes nothing |
| `no-reference` | An electrical or mechanical network has no reference |
| `no-value` | A member needs a value |
| `not-a-variable` | A variable is needed here |
| `not-available` | The built-in library does not have this item yet |
| `not-fixed` | A value must be known before the run |
| `not-supported` | A part of the language that is still missing |
| `obsolete` | A `setup` function; the advice depends on what it does |
| `size-mismatch` | Sizes do not fit together |
| `suspicious-value` | A temperature is probably meant as a difference; a warning |
| `time-dependent` | An operator depends on time in a declaration |
| `too-complex` | Definitions depend on each other through too many steps |
| `type-mismatch` | A thing of another kind is needed |
| `unit-mismatch` | Units do not fit together |
| `unit-too-large` | A unit has an exponent beyond the limits |
| `unknown-attribute` | An attribute does not exist here |
| `unknown-function` | A function does not exist |
| `unknown-name` | A name means nothing here |
| `unreadable` | A file or directory cannot be read |

## Not supported yet

These are recognised, and give the error `not-supported` where they are used:

- `events` and the functions `edge` and `initialevent`;
- mode charts;
- `delay`, `integ`, `tablelookup` and `scatteredlookup`;
- `assert`;
- functions and enumerations written by users;
- the element-wise conditional `.if`;
- changes to inherited members, as in `component a < b (R = 1)`;
- arrays of nodes;
- annotations other than `ExternalAccess`;
- setting `nominal`, `imin` or `imax` of a part from its parent.
