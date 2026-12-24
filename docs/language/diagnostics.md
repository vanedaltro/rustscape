# Messages

Every message has a severity, a code, a text and the places involved, each with a file, line and column. The code names the kind of problem. It stays the same when the text changes, so scripts and searches can rely on it. `rustscape` shows it in brackets:

```text
error[unit-mismatch]: cannot equate `V` and `A`
  bench.scape:12:9: has unit V
```

An error prevents the use of a model or ends a run. A warning says that something is probably wrong, and a note how something was handled. A code can occur in several places of this list, if a mistake can be found in several ways.

## Syntax

The parser finds these in the text of a file.

| Code | Meaning |
|---|---|
| `ambiguous-equation` | An equation has several comparisons |
| `invalid-character` | A character has no meaning in the language |
| `invalid-encoding` | The file is not UTF-8 text |
| `invalid-name` | A name has a character that names cannot have |
| `invalid-number` | A number cannot be read |
| `invalid-target` | The left side of `=` cannot be given a value |
| `misplaced` | Something stands where it is not allowed |
| `missing-else` | A conditional value or equation has no `else` |
| `missing-end` | A block has no `end` |
| `missing-expression` | A value is missing |
| `not-an-equation` | A statement in `equations` is not an equation |
| `scape-only` | A native addition in a compatible file |
| `stray-end` | An `end` closes nothing |
| `too-deep` | A limit is exceeded |
| `unclosed-bracket` | A bracket is never closed |
| `unexpected` | Something else was expected here |
| `unknown-edition` | This version does not know the edition |
| `unknown-section` | A word is not the name of a section |
| `unsupported` | MATLAB syntax that the language does not have |
| `unterminated` | A text or block comment never ends |
| `wrong-equals` | `=` stands for `==`, or the reverse |

## Meaning of a model

These come from putting the definitions together.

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
| `foreign-mode` | A chart uses a mode of another chart |
| `foreign-name` | A name belongs to another component |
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
| `misplaced` | Something stands where it has no meaning |
| `misplaced-attribute` | An attribute has no meaning for this component |
| `misplaced-function` | A function stands inside a component |
| `misplaced-previous` | The value from before an event is used elsewhere |
| `missing-element` | An array of components or nodes is incomplete |
| `more-messages` | There are more messages than are shown; a note |
| `no-derivative` | A value has no known rate of change, for example because it jumps |
| `no-effect` | An attribute is accepted but changes nothing |
| `no-reference` | An electrical or mechanical network has no reference |
| `no-value` | A member or parameter needs a value |
| `not-a-variable` | A variable is needed here |
| `not-an-event` | `when` needs a moment, not a condition |
| `not-assignable` | The active mode of a chart cannot be assigned |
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
| `unbalanced-domain` | The equations of a domain do not fit its variables |
| `undefined-result` | A function does not define one of its results |
| `unit-ignored` | Units are not converted for a signal without a unit; a warning |
| `unit-mismatch` | Units do not fit together |
| `unit-too-large` | A unit has an exponent beyond the limits |
| `unknown-attribute` | An attribute does not exist here |
| `unknown-function` | A function does not exist |
| `unknown-name` | A name means nothing here, or a pattern matches nothing |
| `unreadable` | A file, directory or recorded result cannot be read |

## Solving the equations

These concern a complete model. The places are the equations and components that take part.

| Code | Meaning |
|---|---|
| `contradiction` | An equation contradicts others, whatever the values are |
| `invalid-history` | The history of a delay uses a table that ends at its data |
| `invalid-setting` | A setting of the compiler or solver makes no sense, such as a tolerance of zero |
| `not-adjustable` | A parameter cannot be changed without building the model again |
| `open-flows` | Parallel paths without resistance leave open how a flow divides. A note if it was divided evenly, otherwise an error |
| `redundant-equation` | An equation only repeats others, so something else is not determined |
| `too-large` | The variables have more values than can be compiled |
| `too-few-equations` | Nothing determines some of the variables; often a connection or a reference is missing |
| `too-many-equations` | Parts of the model have more equations than unknowns; often two ideal sources are in conflict |
| `unsolvable` | The equations cannot be solved in any order, or no states determine the rest |

## Runs

These occur while a model is simulated, and name the time.

| Code | Meaning |
|---|---|
| `approximate-start` | The initial values cannot all be met; a warning |
| `assertion` | An `assert` of the model does not hold; a warning if it says so |
| `endless-events` | Events follow each other without end at one moment |
| `gradual-ramp` | A signal that should jump changes gradually; a warning |
| `host-function-failed` | A function that the program supplied returned an error, which comes with the message |
| `impossible-point` | Values that were fixed for an operating point cannot be held |
| `imprecise-value` | A value was met only roughly, because the typical size of its variable is far off |
| `interrupted` | The program asked for the end of the work, for example because of Ctrl-C |
| `invalid-delay` | A delay or window is not positive, longer than its maximum, or changes too fast |
| `invalid-argument` | A program in another language gave something of the wrong kind, such as the name of a choice that does not exist |
| `invalid-request` | A function of the solver was called with arguments that do not fit together |
| `invalid-shape` | The delay, rise time or rate of a shaped signal is negative or not finite |
| `missing-host-function` | The model needs a function that the program did not supply |
| `never-settles` | Conditions, delays or event variables that depend on each other keep changing at one moment |
| `no-operating-point` | No operating point with the wanted values was found |
| `no-sensitivity` | The influence of a parameter cannot be computed here |
| `no-solution` | The equations have no solution that the solver can find at this time |
| `no-start` | No consistent values were found to start from |
| `not-started` | A variable was asked for before the run started |
| `not-supported` | Sensitivities cannot be followed in this model or from this start |
| `outside-table` | A table that ends at its data was used beyond them |
| `step-too-small` | The solver cannot go on, however small its steps are |
| `unbalanced-impulse` | Momentum or charge could not be kept in a jump; a warning |
| `uncertain-sensitivity` | Sensitivities may be wrong after an event; a warning |
| `unknown-at-start` | An initial equation uses a rate of change that nothing determines |
| `unused-value` | A saved value does not fit the model; a warning |
| `wrong-snapshot` | A snapshot belongs to another model or run |

## Steps with a fixed cost

| Code | Meaning |
|---|---|
| `accuracy-not-reached` | No allowed step keeps the error within the goal |
| `constrained-motion` | The trapezoidal rule cannot be used, because an equation limits positions |
| `invalid-c-name` | The name for generated files is not a name in C, or one of its headers has it, such as `math` |
| `no-fixed-cost` | A part of the model, such as a delay, cannot run at a fixed cost |
| `not-determined` | The equations leave a variable open in the mode at the start |
| `not-representable` | Generated code in single precision cannot hold a number of the model |
| `not-split` | Why a model stays in one part; a note |

## Units for other tools

| Code | Meaning |
|---|---|
| `no-runtime` | No runtime library for units is installed or named |
| `not-exchangeable` | A model cannot be used with the solver of another tool |
| `not-exportable` | A model calls functions of the program, which a unit cannot contain |
| `unsuitable-runtime` | A file is not the runtime library of this version, is there twice for a platform, or contains personal paths |

## Units of other tools

| Code | Meaning |
|---|---|
| `invalid-fmu` | A unit is damaged or does not follow the standard |
| `needs-other-tool` | A unit works only if the tool that made it is installed; a warning |
| `no-linear-equivalent` | A linear model cannot contain an influence that acts through a unit; a warning for the outputs of units with a solver inside |
| `unit-cannot-return` | A run should go back, but a unit in it cannot save its state |
| `unit-ended` | A unit asked for the end of the run |
| `unit-failed` | A unit reported an error, crashed or gave no answer |
| `unknown-unit` | A unit of measurement in a description cannot be read; a warning |
| `unsupported-fmu` | A unit needs something that rustscape does not have |
| `unused-port` | A port of a unit has a type that equations cannot use; a warning |

## Results

| Code | Meaning |
|---|---|
| `not-in-memory` | Values were asked for without a copy, but older ones have moved to a file |
| `nothing-to-record` | The patterns leave no variable to record |
| `unwritable` | Results cannot be written |

## Other languages

| Code | Meaning |
|---|---|
| `invalid-argument` | A function of a binding was called with a wrong type, object or name of an option |
