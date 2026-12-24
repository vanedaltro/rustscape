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

Events, mode charts and delays have a page of their own, [events.md](events.md). What Simscape files may contain, and what is different here, is in [compatibility.md](../compatibility.md).

## Files and names

Each file defines one thing: a component, a domain, a function or an enumeration. The definition has the name of the file, so `gear.scape` contains `component gear`.

Directories are namespaces. With the root `models`, the file `models/pumps/gear.scape` defines `pumps.gear`. A directory may also be written `+pumps`; the sign is not part of the name. Hidden directories and files of other kinds are skipped.

| Ending | Meaning |
|---|---|
| `.scape` | The whole language |
| `.ssc` | Only what Simscape files may contain; native additions are an error |

Names below `foundation` belong to the built-in library. It is this project's own work. So far it contains the electrical, three-phase and magnetic domains with their elements, sources, sensors and converters, the signal blocks, and the translational and rotational mechanical domains, each with a base component for elements with two ports. [The library](../library/README.md) describes every part. Any other name below `foundation` is an error that says the item is not available yet. Names below `simscape` belong to the built-in options, such as `simscape.enum.interpolation.linear`.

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
3. functions and enumerations that follow in the same file;
4. built-in functions, `time` and `pi`;
5. imports of the file;
6. names at the roots.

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

Temperatures in `degC` and `degF` are absolute, so `{20, 'degC'}` is 293.15 K. A section of parameters, variables or signals with `Conversion = relative` reads them as differences, so `{20, 'degC'}` is 20 K. This holds for values, limits and typical sizes, whether they come from the declaration, a parent or the user.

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

In a section `parameters (Unit = any)` the unit belongs to the value: whoever sets such a parameter can choose another unit than the default has. `unit(x)` is the number 1 in the unit of `x`. It is known before the run, even if `x` is a signal. Together they allow components that work with any signal. Both are native additions.

```scape
component filtered_gain
  parameters (Unit = any)
    K = 1;
  end
  parameters
    T = {1, 's'};
    start = 0*unit(K)*unit(u);
  end
  inputs
    u;
  end
  outputs
    y;
  end
  variables
    x = {value = start, priority = priority.high};
  end
  equations
    T*der(x) == K*u - x;
    y == x;
  end
end
```

With an input in volts and `K = {2, 'A/V'}`, the output is a current, and `start` must be one too.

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

A plain value such as `x = {0, 'm'}` is a first guess. With `Event = true` a variable changes only at [events](events.md).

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
| `Unit` | parameters | `any` accepts values in other units than that of the default |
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
| `delay(x, t)`, `integ(x)` | [Values from the past](events.md#values-from-the-past) |
| `tablelookup(...)`, `scatteredlookup(...)` | [Tables](#tables) |
| `assert(condition)` | [A condition that must hold](#checks) |
| `time` | Time since the start of the run, in seconds |
| `nozc(x)` | `x`, without looking for the exact time of its jumps |
| `let ... in ... end` | Names for parts of the equations |
| `if ... else ... end` | Different equations or values under conditions |
| `.if ..., ... .else ... .end` | A value for each element of an array |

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

`.if` chooses separately for each element. Its conditions are arrays of one size, and each branch gives an array of that size or one value for all. It needs an `.else`, and it has a value; equations cannot stand in its branches.

```scape
component limited_actuators
  parameters
    most = {[2, 2, 5], 'V'};
  end
  variables
    wanted = {[0, 0, 0], 'V'};
    given = {[0, 0, 0], 'V'};
  end
  equations
    wanted == {[1, 2, 3], 'V/s'}*time;
    given == .if wanted > most, most .else wanted .end;
  end
end
```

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

### Checks

`assert(condition, 'message')` stands between equations and must hold during the whole run. If it fails, the run stops, and the message has the time, the component and the place in the file. A condition on parameters that are fixed in the finished model is checked when it is compiled.

```scape
import simscape.enum.assert.action;

component leaking_tank
  parameters
    leak = {0.1, 'm/s'};
  end
  variables
    level = {value = {1, 'm'}, priority = priority.high};
  end
  equations
    der(level) == -leak;
    assert(leak >= {0, 'm/s'}, 'a leak cannot fill the tank');
    assert(level > {0.3, 'm'}, 'the tank is nearly empty', Action = action.warn);
  end
end
```

`Action` is a member of `simscape.enum.assert.action`: `error` stops the run, `warn` adds a warning to the results and goes on, `none` switches the check off. `Warn = true` means the same as `warn`. Without a message, the text shows the condition. The condition is a single truth value; `all` and `any` join the elements of an array.

A check in a branch of `if` or in a mode counts only while that part is active. One under `equations (Initial = true)` is made once, at the start. A domain can have checks too; they apply to every node of a network.

### Tables

`tablelookup` reads a value from measured data and fills the gaps between the points:

```scape
component fan_curve
  parameters
    flow = {[0, 10, 20, 30], 'l/s'};
    speed = {[1000, 2000], 'rpm'};
    pressure = {[50, 200; 48, 190; 40, 170; 20, 120], 'Pa'};
  end
  variables
    q = {0, 'l/s'};
    p = {0, 'Pa'};
  end
  equations
    q == {5, 'l/s^2'}*time;
    p == tablelookup(flow, speed, pressure, q, {1500, 'rpm'}, extrapolation = nearest);
  end
end
```

First come the points of each coordinate, then the values, then the place to look at. There can be one to four coordinates. The first runs along the columns of the values, the second along the rows. Points must rise or fall all the way.

`scatteredlookup(x, y, values, at_x, at_y)` takes points in any place and order; the lists have one length. With `z` and `at_z` it works in three dimensions. The space between the points is divided into triangles or tetrahedra, on which the value changes linearly.

| Option | Values | Without it |
|---|---|---|
| `interpolation` | `linear`, `smooth` (only `tablelookup`, needs three points) | `linear` |
| `extrapolation` | `linear`, `nearest`, `error` | `linear` |

`error` stops a run that leaves the data. For `scatteredlookup` it is a native addition, so `.ssc` files cannot use it. An option can also be a parameter with a member of `simscape.enum.interpolation` or `simscape.enum.extrapolation`.

The data become part of the model when it is built. They may be computed from parameters, which are then fixed. A mistake in the data is reported where they are declared.

## Functions

```scape
component heated_pipe
  parameters
    d = {5, 'cm'};
    area = section(d);
    [thinnest, thickest] = range({[3, 1, 2], 'mm'});
  end
  variables
    q = {0, 'm^3/s'};
  end
  equations
    q == section({10, 'cm'})*{2, 'm/s'} + area*{1, 'm/s'}*exp(-time/{1, 's'});
  end
end

function a = section(d)
% Area of a circle
  definitions
    a = pi*d^2/4;
  end
end

function [low, high] = range(x)
  definitions
    low = min(x);
    high = max(x);
  end
end
```

A function gives results that depend only on its arguments. It has one or more results, each defined under `definitions`, possibly with the help of other names and `if`. Definitions may stand in any order. Functions after a component are local to the file; a function in a file of its own can be used everywhere, by its full name or an import.

Units and sizes follow from the arguments at each call, so `section` works for metres and for millimetres. In an equation the function is replaced by its definitions. Such a call can therefore also be solved for its argument.

`[a, b] = f(x)` takes several results, and `~` leaves one out. A call elsewhere has the value of the first. The number of arguments must match.

A function cannot use `time`, `der`, `delay`, `integ` or events, nor members of a component. The error is at that expression, whether the function is called or not. A function that calls itself is an error that lists the circle.

## Enumerations

An enumeration is a list of names for options:

```scape
component mixing_valve
  parameters
    rest = position.half;
  end
  variables
    opening = 0;
  end
  equations
    if rest == position.closed
      opening == 0;
    else
      opening == double(rest)/10;
    end
  end
end

enumeration position
  closed = 0    % Closed
  half = 5      % Half open
  open = 10     % Open
end
```

A member is written `position.half`. It equals only itself, and members of different enumerations cannot be mixed. Each has a whole number, which `double` gives and `position(5)` turns back. Without `=`, it is one more than that of the member before, starting at zero. Members with the same number are the same. An event variable that starts with a member can only be given members of the same enumeration.

In Simscape files an enumeration is a class `position < int32` in a file `position.m`. Both forms mean the same. A wrong name gives an error with the nearest right one.

## Components in components

`name = definition(parameter = value, ...)` adds a component. Values may be expressions of the parent's parameters. The start of a variable is set with `x = {value = ..., priority = ...}`, or with `x.value` and `x.priority`.

`connect` joins nodes of the same domain, any number at once. It also joins signals: the first is the source, which is an input of this component or an output of a part, and the others receive its value, converted to their unit. An input has one source.

An input or output declared without a value takes the size and unit of what it is connected to, and an output that is alone on one side of an equation those of the other side. This also works in loops of components, as in a control loop, if one of them says what the signal is.

A signal declared as a pure number, as in `u = 0`, fits any unit. No conversion takes place: a length of `{3, 'km'}` arrives as 3, and the number 3 becomes 3 mV at a target in millivolts. Several signals with different units can be joined for such a target, as in `connect([a.length, b.time], c.u)`. If a conversion between them would have been possible, as from `km` to `mm`, there is a warning. Angles and percentages are numbers already and are converted.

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

A loop repeats components, nodes and connections. The elements of an array must be complete, from 1 on. `r(2).i` is a member of one element, and `[c.vc]` collects one member from all.

`c = repmat(resistor(R = R), 1, stages)` declares an array without a loop, if all its elements are alike.

### Arrays of nodes

Nodes can form arrays too, declared in a loop or by `repmat`. `connect` joins arrays of one size element by element:

```scape
component cable
  parameters
    wires = 3;
    R = {0.1, 'Ohm'};
  end
  for k = 1:wires
    nodes
      a(k) = foundation.electrical.electrical;
      b(k) = foundation.electrical.electrical;
    end
    components
      wire(k) = foundation.electrical.elements.resistor(R = R);
    end
  end
  connections
    connect(a, [wire.p]);
    connect([wire.n], b);
  end
end
```

Brackets are needed: `[wire.p]` is one array, while `wire.p` alone lists the nodes one by one, so that `connect(wire.p, a(1))` joins all of them in one point. Different sizes are an error that shows both. `repmat(n, 1, wires)` repeats one node to connect it to every element. `reshape`, `cat`, `horzcat`, `vertcat` and `transpose` arrange nodes and components like numbers; `size`, `numel` and `ndims` measure them.

### Optional parts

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

This component has the terminals `p` and `n` and the variables `i` and `v` of its base. Private members of the base stay out of sight, and their names are free. An inherited member cannot be declared again, but the component can give it other values in brackets:

```scape
component cold_lamp < foundation.electrical.elements.resistor(R = {24, 'Ohm'}, i.nominal = {0.2, 'A'})
end
```

For a parameter this is a new default, for a variable a new start or scale, and for an intermediate a new expression, which may use all members of both components. Users and parents can still set the member as before. Private members and access rights cannot be changed.

## Using models from Rust

```rust
use rustscape_lang::model::Project;

let project = Project::new().root("models");
for message in project.check() {
    eprintln!("{message}");
}
let model = project.model("pumps.gear", &[("displacement", "12 cm^3/rev")]);
```

`check` compiles every component with its default values and returns all mistakes. `model` builds one component with everything in it; the result is ready for `rustscape-compile`. Values given to `model` are a number with a unit, or any constant expression. A `name.value` or `name.priority` sets the start of a variable. A member of an enumeration has its full name, as in `valves.position.open`.

## Annotations

`annotations` holds settings for tools that show a model: `Icon`, `Side`, `UILayout`, `UnitDropdown` and `LoggingUnit`. They are kept with the source and change nothing about a run. `a : ExternalAccess = observe` has the meaning described [above](#access). `Faults` gives a note, because faults cannot be triggered from outside yet; the equations run as they are written.

## Messages

Every message has a code, a file, line and column, and the source line. Independent mistakes are reported together. Codes of the parser are in [grammar.md](grammar.md#errors); these come from the meaning of a model:

| Code | Meaning |
|---|---|
| `access` | A member may not be used or set here |
| `ambiguous-name` | A name can mean several things |
| `argument-count` | Too many or too few arguments or values |
| `assigned-twice` | An event gives a variable two values |
| `bundle` | A bundle stands where a single node is needed |
| `conflicting-events` | Independent events assign the same variable |
| `conflicting-sources` | A signal has several sources |
| `continuous-equality` | Values that change continuously are compared with `==` |
| `cyclic-composition` | A definition contains itself |
| `cyclic-import` | Files import each other; only a note |
| `cyclic-inheritance` | A component extends itself |
| `cyclic-value` | A value depends on itself |
| `domain-mismatch` | Things of different kinds are connected |
| `duplicate-name` | A name is declared or set twice |
| `empty-chart` | A mode chart has no modes |
| `equation-count` | Branches or modes have different numbers of equations |
| `fault-annotation` | Faults cannot be triggered; only a note |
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
| `invalid-table` | The data of a table do not fit |
| `invalid-time` | A delay or window is not positive |
| `invalid-unit` | A unit is not known or cannot be used here |
| `invalid-value` | An operation is not possible with this value |
| `misplaced-function` | A function stands inside a component |
| `misplaced` | Something stands where it has no meaning |
| `missing-element` | An array of components or nodes is incomplete |
| `no-derivative` | A value that jumps has no rate of change |
| `no-effect` | An attribute is accepted but changes nothing |
| `no-reference` | An electrical or mechanical network has no reference |
| `no-value` | A member needs a value |
| `not-a-variable` | A variable is needed here |
| `not-an-event` | `when` needs a moment, not a condition |
| `not-available` | The built-in library does not have this item yet |
| `not-discrete` | Only event variables can be assigned |
| `not-fixed` | A value must be known before the run |
| `obsolete` | A `setup` function; the advice depends on what it does |
| `out-of-range` | An enumeration has no whole number left for a member |
| `recursion` | A function calls itself |
| `scape-only` | A native addition in a Simscape file |
| `size-mismatch` | Sizes do not fit together |
| `suspicious-value` | A temperature is probably meant as a difference; a warning |
| `time-dependent` | An operator depends on time in a declaration or function |
| `too-complex` | Definitions depend on each other through too many steps |
| `type-mismatch` | A thing of another kind is needed |
| `undefined-result` | A function does not define one of its results |
| `unit-ignored` | Units are not converted for a signal without a unit; a warning |
| `unit-mismatch` | Units do not fit together |
| `unit-too-large` | A unit has an exponent beyond the limits |
| `unknown-attribute` | An attribute does not exist here |
| `unknown-function` | A function does not exist |
| `unknown-name` | A name means nothing here |
| `unreadable` | A file or directory cannot be read |
