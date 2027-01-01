# Grammar of the Scape language

This page describes the text of `.ssc` and `.scape` files: which files are well formed and how they are read. What the parts mean, such as which attributes exist and which units fit together, is checked by later passes and described elsewhere.

Every block marked `ssc` or `scape` on this page is a complete file that the tests parse and format.

## A first file

```ssc
component leaky_capacitor
% Leaky capacitor
% A capacitor in parallel with a resistor.

  parameters
    C = {1, 'uF'};      % Capacitance
    R = {10, 'MOhm'};   % Leakage resistance
  end

  nodes
    n = foundation.electrical.electrical; % Minus:right
    p = foundation.electrical.electrical; % Plus:left
  end

  variables
    i = {0, 'A'};                                            % Current
    v = {value = {0, 'V'}, priority = priority.high};        % Voltage
  end

  branches
    i : p.i -> n.i;
  end

  equations
    assert(C > {0, 'F'}, 'The capacitance must be positive');
    v == p.v - n.v;
    i == C*der(v) + v/R;
  end
end
```

## Profiles

One parser reads both kinds of files.

| Extension | Profile | Accepts |
|---|---|---|
| `.ssc` | compatible | The Simscape language only |
| `.m` | compatible | The same; meant for files that define an enumeration as a class |
| `.scape` | native | The same, and the additions below |

An addition in a compatible file is the error `scape-only`, and its message suggests renaming the file to `.scape`. Six additions change the grammar; they follow here. Some attributes, functions and options are also only for `.scape` files, and [the reference](reference.md) and [the functions](functions.md) say so where they describe them.

**Edition.** The first line can state the edition of the language, so that later editions can change rules without breaking existing files. The only edition so far is 2026.

**Names for imports.** `import a.b.motor as drive` gives the imported item another name in this file, for example because two libraries use the same one.

**Enumeration definitions.** The compatible form of an enumeration is a MATLAB class in a file of its own, which needs a second language for one short list. The native form needs only the names. A member without `=` has no number; members stand on separate lines or are separated by `,` or `;`.

**Local enumerations.** An enumeration that only one component uses can follow it in the same file, as local functions do.

**Mechanisms.** `mechanism` in place of `component` starts a definition with rigid bodies and joints; [mechanisms.md](mechanisms.md) lists its words.

**Faults.** The section `faults` and the names in front of equations describe [how a component fails](../faults.md).

```scape
edition 2026

component valve_drive
% Valve drive
  parameters
    rest = position.closed;   % Position without a signal
  end
  outputs
    opening = 0;
  end
  equations
    opening == if rest == position.closed, 0 else 1 end;
  end
end

enumeration position
  closed = 0   % Closed
  open = 1     % Open
end
```

## Characters, lines and comments

Files are UTF-8 text. Lines end in a line feed, a carriage return, or both. A byte order mark at the start is ignored. Characters outside of ASCII can appear only in comments and in quoted text.

| Text | Meaning |
|---|---|
| `% text` | A comment up to the end of the line |
| `%{` and `%}`, each alone on a line | A comment of several lines; such comments nest |
| `... text` | The statement continues on the next line; the rest of this line is a comment |

A comment right after the header of a definition describes it: the first line is its title. A comment after a member on the same line is the name that tools show for it. An empty comment, `%` alone, gives it no such name.

## Tokens

**Names** consist of the letters `A` to `Z` in either case, digits and underscores, and start with a letter. Capital and small letters differ.

**Reserved words** cannot be names: `else`, `elseif`, `end`, `for`, `function`, `if`, `let`, and the other keywords of MATLAB, such as `while` and `return`. All other words, among them `nodes`, `in`, `when` and `mode`, have a meaning only in certain places and are otherwise ordinary names. One case is ambiguous: the name of a section, such as `nodes`, alone on a line inside another block begins that section. For an input of that name without a value, write `;` after it.

**Numbers** are decimal, with an optional fraction and exponent: `7`, `0.5`, `.5`, `2.`, `1e-3`. `d` can stand for `e` in the exponent. In `2.*x` and similar the point belongs to the operator.

**Text** stands in single or double quotes on one line. The quote itself is doubled inside: `'it''s'`.

**A single quote** directly after a name, a number, a closing bracket, `end` as an index, or another transpose is the transpose operator. Everywhere else it begins text. Inside `[ ]` and `{ }`, a quote after white space begins text as well.

## Statements

A statement ends at the end of the line, at `;` or at `,`. Inside parentheses, line ends have no meaning. So all of these hold:

```ssc
component statements
  parameters
    a = 1; b = 2, c = 3
    d = min(a,
            b);
    e = a + ...
        b;
  end
end
```

## Arrays and white space

Inside `[ ]` and `{ }`, white space separates elements like a comma, and line ends separate rows like `;`. White space around an operator matters:

| Text | Elements |
|---|---|
| `[1 - 2]`, `[1-2]`, `[1- 2]` | one: the difference |
| `[1 -2]` | two: `1` and `-2` |
| `[a' b']` | two transposed values |
| `[a 'b']` | a value and a text |
| `[f(1)]` | one: `f` with an argument |
| `[f (1)]` | two: `f` and `1` |

Inside parentheses within an array the ordinary rules hold again, so `[f(1 -2)]` calls `f` with one number.

Braces have three uses:

| Text | Meaning |
|---|---|
| `{value, unit}` or `{value unit}` | A value with a unit |
| `{name = value, ...}` | Named fields, as in the initial target of a variable; every element needs a name |
| Any other content | A cell array; the parser accepts it, later passes use it only where it has a meaning |

## Expressions

From the strongest binding to the weakest; operators in one row have equal strength and group from the left:

| Operators | Meaning |
|---|---|
| `x.name`, `f(...)` | Member, call or index |
| `^` `.^` `'` `.'` | Power and transpose |
| `+` `-` `~` before an operand | Sign and negation |
| `*` `/` `\` `.*` `./` `.\` | Product and quotient |
| `+` `-` | Sum and difference |
| `:` | Range |
| `==` `~=` `<` `<=` `>` `>=` | Comparison |
| `&` | And, for each element |
| <code>&#124;</code> | Or, for each element |
| `&&` | And |
| <code>&#124;&#124;</code> | Or |

So `-a^2` is `-(a^2)`, and an exponent can have a sign: `a^-1`.

```text
expression  = operand { operator operand }
operand     = number | text | name | "(" expression ")" | array | braces
            | prefix operand | operand "'" | operand "." name
            | operand "(" [ argument { "," argument } ] ")"
            | if-expression | let-expression
argument    = [ path "=" ] ( expression | ":" )
range       = expression ":" [ expression ":" ] expression
```

As an index, `:` alone selects everything and `end` is the last position.

A conditional expression has a list of values in each branch and always an `else`. `.if` chooses separately for each element of an array and ends in `.end`. `let` gives names to parts of an expression.

```ssc
component expressions
  inputs
    u = 0;
    w = [0 0 0];
  end
  outputs
    y = 0;
    z = [0 0 0];
  end
  equations
    let
      gain = 2;
      [low, high] = if u > 0, 0; gain else -gain; 0 end;
    in
      y == min(max(gain*u, low), high);
    end
    z == .if w > 1, 1; .elseif w < -1, -1; .else w; .end;
  end
end
```

## Files

```text
file        = [ edition ] { import } definition { function | enumeration }
import      = "import" path [ ".*" | "as" name ]
definition  = component | mechanism | domain | function | enumeration | class
```

`edition`, `mechanism` and `enumeration` are native additions. A file holds one definition; functions after it can be used only inside the file.

```text
component   = "component" [ attributes ] name [ "<" path [ "(" arguments ")" ] ] { section } "end"
mechanism   = "mechanism" [ attributes ] name [ "<" path [ "(" arguments ")" ] ] { section | parts } "end"
domain      = "domain" [ attributes ] name { section } "end"
attributes  = "(" name "=" expression { "," name "=" expression } ")"
```

`<` names the component that this one extends. The list after it overrides members of the base, also single fields of them:

```ssc
import foundation.electrical.*;

component (Hidden = true) charged_branch < branch(v.value = {5, 'V'}, v.priority = priority.high)
  equations
    i == {1, 'mS'}*v;
  end
end
```

A domain can have the sections `equations`, `intermediates`, `nodes`, `parameters` and `variables`. A domain with `nodes` bundles others.

```ssc
domain shaft
% Rotating shaft
  parameters
    stiffness = {1e4, 'N*m/rad'};
  end
  variables
    angle = {0, 'rad'};
    speed = {0, 'rad/s'};
  end
  variables (Balancing = true)
    torque = {0, 'N*m'};
  end
  equations
    speed == der(angle);
  end
end
```

## Sections with members

```text
section     = members | branches | connections | equations | events | modecharts
            | faults | annotations | conditional-section | for-section | setup
members     = class [ attributes ] { member } "end"
class       = "parameters" | "variables" | "inputs" | "outputs" | "nodes"
            | "intermediates" | "components"
parts       = ( "bodies" | "joints" | "constraints" | "contacts" | "ports" | "sensors" )
              { name "=" expression } "end"
member      = target [ "=" expression ]
target      = name | name "(" index { "," index } ")" | "[" name { "," name } "]"
```

The sections in `parts` belong to a mechanism, which has no section `components`. Their names are no reserved words, so a component can still have a parameter `joints`.

Only inputs and outputs can go without a value. A list of names receives the results of a function in order; `~` skips one.

```ssc
component members
  inputs
    command;                                      % u:left
  end
  parameters (Access = private)
    [largest, ~] = limits([3 8 5]);
  end
  variables
    level = {value = {1, 'm'}, priority = priority.high, ...
             nominal = {1, 'm'}, imin = {0, 'm'}, imax = {4, 'm'}};
  end
  variables (Event = true, Access = private)
    count = int32(0);
  end
  intermediates
    volume = level*{2, 'm^2'};                    % Volume
  end
end
```

## Structure

```text
branches      = "branches" { expression ":" flow "->" flow } "end"
flow          = expression | "*"
connections   = "connections" { "connect" "(" port { "," port } ")" } "end"
conditional-section = "if" expression { section }
                      { "elseif" expression { section } } [ "else" { section } ] "end"
for-section   = "for" name "=" range { section } "end"
```

`*` is the reference. A `for` section can hold only `components`, `connections` and `nodes` sections and other `for` sections. It cannot hold a conditional section; put the loop inside the condition.

```ssc
component chain
% Chain of masses
  parameters
    N = 4;           % Number of masses
    grounded = true; % Fix the far end?
  end
  nodes
    R = foundation.mechanical.translational.translational;
  end
  for k = 1:N
    components (ExternalAccess = none)
      mass(k) = parts.mass(m = {k, 'kg'});
      spring(k) = parts.spring(rate = (if k == 1, {5, 'N/m'} else {9, 'N/m'} end));
    end
    connections
      connect(mass(k).R, spring(k).R);
    end
  end
  for k = 1:N-1
    connections
      connect(spring(k).C, mass(k + 1).R);
    end
  end
  connections
    connect(R, mass(1).R);
  end
  if grounded
    connections
      connect(spring(N).C, *);
    end
  end
end
```

## Equations

```text
equations   = "equations" [ attributes ] { statement } "end"
statement   = [ name ":" ] unnamed
unnamed     = expression "==" expression
            | "assert" "(" arguments ")"
            | "if" expression { statement }
              { "elseif" expression { statement } } "else" { statement } "end"
            | "let" { definition } "in" { statement } "end"
definition  = target "=" expression | "if" ... with definitions in each branch
```

An equation has exactly one `==` outside of parentheses. To use the result of a comparison as a value, put the comparison in parentheses: `(a > b) == c`. A conditional must have `else`, because every case needs the same number of equations. `equations (Initial = true)` holds only at the start of a run. Only the statements directly in a section `equations` can have a name.

## Events

```text
events      = "events" { when } "end"
when        = "when" expression { assignment }
              { "elsewhen" expression { assignment } } "end"
```

`when` has no `else`. `edge(condition)` and `initialevent` are ordinary expressions to the parser.

```ssc
component counter
  inputs
    pulse = 0;
  end
  outputs
    total = 0;
  end
  variables (Event = true, Access = private)
    seen = 0;
  end
  events
    when initialevent
      seen = 0;
    elsewhen edge(pulse > 0.5)
      seen = seen + 1;
    end
  end
  equations
    total == delay(seen, {10, 'ms'}, History = 0, MaximumDelay = {1, 's'});
  end
end
```

## Mode charts

```text
modecharts  = "modecharts" [ attributes ] { name "=" "modechart" { chart-part } "end" } "end"
chart-part  = "modes" { mode } "end"
            | "transitions" { transition } "end"
            | "initial" { name ":" expression } "end"
mode        = "mode" name { mode-part } "end"
mode-part   = "entry" { assignment } "end" | equations
transition  = name "->" name [ "->" name ] ":" expression
```

The middle mode of a transition with three modes is active only for an instant.

```ssc
component latch
  inputs
    F = {0, 'N'};
  end
  parameters
    hold = {20, 'N'};
    starts_open = false;
  end
  variables
    v = {0, 'm/s'};
  end
  variables (Event = true)
    openings = 0;
  end
  modecharts (ExternalAccess = observe)
    state = modechart
      modes
        mode SHUT
          equations
            v == {0, 'm/s'};
          end
        end
        mode OPEN
          entry
            openings = openings + 1;
          end
          equations
            v == F/{3, 'N*s/m'};
          end
        end
      end
      transitions
        SHUT -> OPEN : abs(F) > hold;
        OPEN -> SHUT : v <= {0, 'm/s'};
      end
      initial
        OPEN : starts_open;
      end
    end
  end
end
```

## Faults

```text
faults      = "faults" { "fault" name { fault-part } "end" } "end"
fault-part  = "parameters" { member } "end" | "changes" { assignment } "end" | equations
```

`severity` and `frozen` have a meaning in faults; elsewhere they are ordinary names. [faults.md](../faults.md) explains what each part does.

## Annotations

```text
annotations = "annotations" { annotation } "end"
annotation  = [ ( name | "[" name { "," name } "]" ) ":" ] setting { "," setting }
setting     = name "=" expression
```

Annotations inform tools; they are kept and have no effect on a simulation.

```ssc
component annotated < foundation.electrical.branch
  parameters
    R = {1, 'Ohm'};
    can_fail = false;
  end
  equations
    v == i*R;
  end
  annotations
    [p, n] : Side = top, ExternalAccess = observe;
    Icon = 'resistor.svg';
    UILayout = [UIGroup("Main", R)
                UIGroup("Fault", can_fail)];
    Faults = Fault(Name = 'Short circuit', Switch = can_fail, Values = {0, 'Ohm'});
  end
end
```

## Functions

```text
function    = "function" results name [ "(" [ name { "," name } ] ")" ]
              "definitions" { definition } "end" "end"
results     = name "=" | "[" name { "," name } "]" "="
```

```ssc
function [y, clipped] = clamp(x, low, high)
  definitions
    clipped = x < low || x > high;
    y = if clipped, middle(low, x, high) else x end;
  end
end

function m = middle(a, b, c)
  definitions
    m = max(min(a, b), min(max(a, b), c));
  end
end
```

The obsolete `function setup` inside a component is parsed, so that a later pass can say what replaces it.

## Enumerations as classes

```text
class       = "classdef" name "<" path { class-part } "end"
class-part  = "enumeration" { name "(" expression ")" } "end"
            | "methods" [ attributes ] { function } "end"
```

The functions in `methods` are ordinary MATLAB assignments; only their text is kept.

```ssc
classdef rotation < int32
  enumeration
    clockwise (1)
    counterclockwise (-1)
  end
end
```

## Limits

| What | Limit |
|---|---|
| Nested brackets, blocks and signs | 100 |
| Operators in one chain such as `a + b + c` | 200 |
| Height of the syntax tree, which grows with both | 500 |

Beyond a limit there is one error, `too-deep`, and no crash. Generated sums that are longer can use `sum` of an array or named parts.

## Errors

The parser reports all independent errors of a file at once, each with a file, line, column, the offending text and, where one is known, a suggestion. The code in front identifies the kind of error; [diagnostics.md](diagnostics.md#syntax) lists them.

## Formatting

The formatter changes only white space. Tokens, comments and line breaks stay as they are, except that:

- each block is indented by four spaces;
- there is one space around most operators and after `,` and `;`, and none around `^`, `.` and the `:` of a range;
- white space that separates array elements stays, so `[1 -2]` keeps its two elements;
- comments at the end of neighbouring lines are aligned;
- several blank lines become one, and spaces at the end of lines are removed;
- every line ends in a line feed alone, and a byte order mark is removed.

Formatting twice gives the same result as formatting once. A file with syntax errors is not formatted.
