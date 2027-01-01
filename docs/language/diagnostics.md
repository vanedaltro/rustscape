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
| `reserved-name` | A part from another file, such as a robot, has a name that belongs to the language |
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
| `empty-fault` | A fault changes nothing |
| `equation-count` | Branches or modes have different numbers of equations, or a fault replaces one by another number |
| `fault-annotation` | The annotation `Faults` has no effect; only a note |
| `fault-domain` | A node cannot open, or two nodes cannot touch, because their domain has no pair of variables for it |
| `fault-place` | A connection to open or touch is not named by a node, or the nodes do not fit together |
| `file-name` | A definition and its file have different names |
| `fixed-parameter` | A fault changes a parameter that decides the structure of the model, a network one whose default decided how its domain was built, or a bundle of domains one of its parts |
| `foreign-mode` | A chart uses a mode of another chart |
| `foreign-name` | A name belongs to another component |
| `incomplete-energy` | A component says what it stores or what it loses, but not both |
| `index-out-of-range` | An index is not between 1 and the size |
| `internal` | A mistake in rustscape itself; please report it |
| `invalid-attribute` | An attribute has an unknown value |
| `invalid-bounds` | The lower limit is above the upper one |
| `invalid-connection` | A signal is connected against its direction |
| `invalid-exponent` | A quantity has an exponent it cannot have |
| `invalid-fault` | The text that chooses a fault cannot be read, or chooses it in an impossible way |
| `invalid-filter` | The coefficients of a filter are impossible, such as a denominator of zero, a value without limit, or a need for future samples |
| `invalid-name` | Something else than a name is declared |
| `invalid-noise` | A table of noise densities is empty or has impossible values |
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
| `no-volume` | Nothing in a network of a fluid can store it |
| `not-a-parameter` | A fault changes something that is no parameter or intermediate |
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
| `unknown-fault` | No part has the chosen fault; the message lists those that there are |
| `unknown-function` | A function does not exist |
| `unknown-name` | A name means nothing here, or a pattern matches nothing |
| `unnamed-equation` | An equation in a fault does not say which one it replaces |
| `unpaired-root` | A complex pole or zero of a filter has no conjugate |
| `unreadable` | A file, directory or recorded result cannot be read |
| `unsupported` | The program that reads the file cannot build mechanisms. All programs of rustscape can |
| `unused-node` | A node of a mechanism has no item in `ports`, so it acts on nothing; a warning |

## Solving the equations

These concern a complete model. The places are the equations and components that take part.

| Code | Meaning |
|---|---|
| `conflicting-equations` | The equations cannot hold together at the start, whatever the initial values are; from the [explanation of a start](../debugging.md#why-a-model-does-not-start) |
| `conflicting-targets` | These initial values cannot all hold, because the listed equations link them; a warning of the same explanation |
| `contradiction` | An equation contradicts others, whatever the values are |
| `hard-start` | The equations for the start are not known to conflict, but no values were found; from the same explanation |
| `invalid-history` | The history of a delay uses a table that ends at its data |
| `cannot-split` | A model cannot run in pieces: it has no coupler, its parts are also connected in another way, or an option is missing; see [large networks](../large-networks.md) |
| `cannot-explain` | The equations do not determine how everything moves in the span of a question about [a change](../why.md), or the variable has no value in it |
| `cannot-repeat` | A question about [why a run did what it did](../why.md#what-it-costs) needs the run again, but it took another course, a function that it used was replaced, or the program did too much with it |
| `invalid-setting` | A setting of the compiler or solver makes no sense, such as a tolerance of zero |
| `not-adjustable` | A parameter cannot be changed without building the model again |
| `open-flows` | Parallel paths without resistance leave open how a flow divides. A note if it was divided evenly, otherwise an error |
| `redundant-equation` | An equation only repeats others, so something else is not determined. If a factor of zero is the cause, as with two shut valves in a row, the message names what nothing determines |
| `too-large` | The model has more parts, or its variables more values, than can be compiled; or a question about [a change](../why.md#what-it-costs) covers more steps than can be kept; or a fit in a page has more measured values than [it takes](../model-editor.md#fit-to-measurements) |
| `too-few-equations` | Nothing determines some of the variables; often a connection or a reference is missing |
| `too-many-equations` | Parts of the model have more equations than unknowns; often two ideal sources are in conflict |
| `unsolvable` | The equations cannot be solved in any order, or no states determine the rest |
| `undefined-value` | An equation has no value at the start, such as the logarithm of zero, or a division by something that has to be zero; from the same explanation |

## Amplitudes at one frequency

A model that is compiled [with phasors](../phasors.md) has to suit them.

| Code | Meaning |
|---|---|
| `phasor-angle` | An angle that was named as rotating is not in a sine or cosine, or one that was not named may have to be; the latter can be a warning |
| `phasor-frequency` | Sources oscillate with other frequencies than the nominal one, or nothing alternates. A warning if an angle named as rotating turns with quite another frequency at the start |
| `phasor-nonlinear` | A function of an alternating quantity is not linear |
| `phasor-pulsation` | Something uses a mean value that may pulsate with twice the frequency, by an amount that is not known; a warning |
| `phasor-switching` | A part switches with an alternating quantity, or faster than the network alternates |
| `phasor-unchecked` | An `assert` about an alternating quantity is left out; a warning |
| `phasor-undetermined` | Equations for products leave open the phase of their factors |
| `phasor-unsupported` | Noise and other requests of Verilog-A have no amplitudes |

## States that repeat

A search for a [state that repeats](../periodic.md) gives these.

| Code | Meaning |
|---|---|
| `doubtful-oscillation` | Over time, the model oscillates in another way than the state that was found; a warning |
| `few-harmonics` | The harmonics that were left out matter by more than about 1 %; a warning |
| `invalid-setting` | A tone, a tolerance or another setting is not possible, or a source has a harmonic beyond those that are kept |
| `no-periodic-form` | The model has something that is no sum of a few harmonics, such as events that change equations, a delay, or a source with another frequency. The message names it |
| `no-periodic-state` | No state was found. There may be one all the same |
| `no-second-opinion` | Ohmic found no operating point or response of this model |
| `periodic-state` | Something else that the solver warns of |
| `unchecked-condition` | A condition such as an `assert` was not checked, because it depends on events, or the model can end a run at one; a warning |

## Runs

These occur while a model is simulated, and name the time.

| Code | Meaning |
|---|---|
| `approximate-start` | The initial values cannot all be met; a warning |
| `assertion` | An `assert` of the model does not hold; a warning if it says so. If a component cannot be built because of a parameter that one of its own assertions excludes, only this is reported |
| `endless-events` | Events follow each other without end at one moment |
| `gradual-ramp` | A signal that should jump changes gradually; a warning |
| `energy-mismatch` | What a component says about its energy does not agree with its equations; a warning |
| `energy-unused` | A component says something about its energy but has no port that carries energy; a warning |
| `host-function-failed` | A function that the program supplied returned an error, which comes with the message |
| `impossible-point` | Values that were fixed for an operating point cannot be held |
| `imprecise-value` | A value was met only roughly, because the typical size of its variable is far off |
| `interrupted` | The program asked for the end of the work, for example because of Ctrl-C |
| `invalid-delay` | A delay or window is not positive, longer than its maximum, or changes too fast |
| `invalid-argument` | A program in another language gave something of the wrong kind, such as the name of a choice that does not exist |
| `invalid-noise` | The density of a noise source is negative or infinite at this point, at this frequency or in a band from 0 Hz |
| `invalid-request` | A function of the solver was called with arguments that do not fit together |
| `invalid-shape` | The delay, rise time or rate of a shaped signal is negative or not finite |
| `invalid-step` | The bound that a model puts on the next step is negative or not a number |
| `invalid-timer` | The time or period of a timer is not a number, or the period is too short |
| `missing-host-function` | The model needs a function that the program did not supply |
| `never-settles` | Conditions, delays or event variables that depend on each other keep changing at one moment, or many events follow each other at a distance near `event_tolerance`. The message then gives this distance |
| `no-operating-point` | No operating point with the wanted values was found |
| `no-sensitivity` | The influence of a parameter cannot be computed here |
| `no-solution` | The equations have no solution that the solver can find at this time. At the start, the message says so if an equation has no value because of something that is certain, as for `no-start` |
| `no-start` | No consistent values were found to start from. If an equation divides by something that has to be zero, such as the voltage of a source, the message says so |
| `not-started` | A variable was asked for before the run started |
| `not-supported` | Sensitivities cannot be followed in this model or from this start |
| `outside-table` | A table that ends at its data was used beyond them, in an equation or in what a component says about its energy |
| `step-too-small` | The solver cannot go on, however small its steps are |
| `stopped-by-model` | The model ended the run with an error, such as `$fatal` or a value that is not possible |
| `too-many-steps` | The steps stay so short that the run would never end. The message names what asks for them |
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
| `not-exportable` | A model calls functions of the program, or contains units or compiled models of others, which a unit cannot contain |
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

## Compiled compact models

[Libraries](../osdi.md) with the interface OSDI.

| Code | Meaning |
|---|---|
| `invalid-library` | What a library says about its models makes no sense |
| `library-failed` | A model could not be set up: it reported an error, or wrote where it must not |
| `not-given` | A model does not regard a parameter as given although it has a value; a warning |
| `not-loaded` | A library lies near the models, but nobody named it; a note |
| `stopped-by-model` | A model reported a fatal error during a run |
| `unknown-limiter` | A model limits steps of the solver with a function that rustscape does not have; a warning |
| `unsupported-version` | A library has another version of the interface than 0.4 and 0.5 |

## Results

| Code | Meaning |
|---|---|
| `not-in-memory` | Values were asked for without a copy, but older ones have moved to a file |
| `not-recorded` | A page needs the position of a joint that was not recorded |
| `nothing-to-record` | The patterns leave no variable to record |
| `nothing-to-show` | A page was asked for, but the model has no mechanism or did not run |
| `not-drawable` | A body is too far away for a page |
| `too-large` | A page would have too many plots or triangles |
| `unwritable` | Results cannot be written |

## The best design

[Questions about a design](../command-line.md#the-best-design) that are written in options or a file have this code, and `unknown-name`, `invalid-unit` and `unit-mismatch` from above:

| Code | Meaning |
|---|---|
| `invalid-question` | A parameter, goal, limit or case is not written like one, or a number needs a unit |

## Tests of models

[Tests](../model-tests.md) also use `invalid-question`, `unknown-name`, `invalid-unit` and `unit-mismatch` from above. These say why a test could not run, except for `failed-test`:

| Code | Meaning |
|---|---|
| `failed-test` | A test ran, and something is not as it was wanted. [Editors](../editors.md#tests-of-models) show this at the line of the limit |
| `invalid-test` | Something in a file with tests has no meaning or is missing |
| `invalid-toml` | A file with tests is not TOML |
| `no-stored-curve` | A curve has not been stored yet, or its file is damaged |
| `no-tests` | No file with tests was found, or none has a test with this name |

## Measurements and fits

[Questions about parameters](../command-line.md#parameters-from-measurements) have `invalid-question` and the codes about names and units from above. Tables have these:

| Code | Meaning |
|---|---|
| `ambiguous-name` | Several columns have this name |
| `ambiguous-table` | Something in a table has two meanings, such as `1,234` |
| `missing-values` | Rows without a time were left out, or an input was not measured during the whole run; a warning |
| `nothing-measured` | A table has no value that the fit can use |
| `table-reading` | How something in a table was understood; a note, or a warning if names were not used |
| `times-decrease` | A row is earlier than the one before it |
| `unknown-start` | It is not clear at which time of a table the run begins |
| `unknown-unit` | A column does not say its unit, or not whether it counts turns or radians |
| `unreadable-cell` | A cell is not like the others of its column; an error if the column is used |
| `unreadable-row` | A line has too many or too few values, or is damaged; a warning |
| `unreadable-table` | A file is no table |

The answer of a fit has these, all of them warnings or notes:

| Code | Meaning |
|---|---|
| `at-bound` | A parameter ended at the end of its range |
| `check-failed` | The model does not follow the data that only check it |
| `not-determined` | The measurements do not determine a parameter, or several hide each other |
| `not-random` | What is left of a measurement is not random |
| `search-stopped` | The search ended before it was at a minimum |
| `too-few-values` | There are too few values to say how certain the parameters are |
| `uncertain` | The interval of a parameter is so wide that it says little |

## Packages and their pages

[Packages](../packages.md) are installed by `rustscape package` and described by `rustscape doc`.

| Code | Meaning |
|---|---|
| `broken-link` | A page or comment links to something that does not exist |
| `cannot-fetch` | An archive or repository cannot be read or downloaded |
| `changed-content` | A package is not what it was when its checksum was written |
| `failed-example` | An example of a package does not run, or gives another result than it promises |
| `invalid-lock` | `rustscape.lock` cannot be understood |
| `invalid-manifest` | `rustscape.toml` has a mistake, or belongs to another package than expected |
| `needs-network` | A package has to be fetched, but the network was not allowed |
| `no-version` | No version of a package is in the range that is needed |
| `not-changeable` | A change of a diagram is not possible. The message says why, for example because the part stands in a loop, is inherited, or is used in an equation |
| `not-drawable` | A component has no diagram, for example because it has mistakes or the picture would have too many parts |
| `not-in-this-build` | The engine was built without the parts for bodies in water, for states that repeat, or for Verilog, SPICE, compiled models and simulation units. In a browser, the page loads an engine with water by itself |
| `not-installed` | A package that the project needs is not there yet |
| `outdated-lock` | `rustscape.lock` does not suit `rustscape.toml` any more |
| `refused-content` | A package has something that is not allowed, such as a link, or a path that leads out of it |
| `source-conflict` | Packages take one package from different places |
| `undocumented` | A public component, port or parameter has no description; a warning |
| `unknown-revision` | A repository has no commit, branch or tag with this name |
| `version-conflict` | No version of a package suits everything that needs it |

## SPICE netlists

[Netlists](../spice.md) also have codes from above, such as `unknown-name` for a node, model or parameter that does not exist, `unsupported` for an option, `no-effect` for one that is ignored, and `too-large` for a limit.

| Code | Meaning |
|---|---|
| `empty-netlist` | The netlist has no elements |
| `failed-subcircuit` | A subcircuit has mistakes, which come before; names its use |
| `missing-value` | An element has no value, a waveform in a part of a model lacks one that `.tran` would give, or no source has a signal for `.ac` |
| `not-allowed` | An included file is outside the directory of the netlist and the libraries |
| `sweep-value` | At which values of a sweep something went wrong; a note |
| `unsupported-directive` | A directive is not supported. A warning if the circuit is the same without it |
| `unsupported-element` | An element of this kind is not supported |
| `wrong-model` | A model has a type that does not fit the element |

## Other languages

| Code | Meaning |
|---|---|
| `invalid-argument` | A function of a binding was called with a wrong type, object or name of an option |

## Verilog-A

The front end for [Verilog-A](verilog-a.md) has these. Several codes have the same name as one above and mean the same kind of problem.

| Code | Meaning |
|---|---|
| `ambiguous-paramset` | Several paramsets with one name fit an instance equally well |
| `conflicting-contributions` | A branch has a direct and an indirect contribution, or several indirect ones |
| `continued-text` | A text goes on in the next line after a backslash, which is not standard; a warning |
| `domain-mismatch` | A net is connected to a node with another domain |
| `double-scaling` | A flow is multiplied by `$mfactor`, which happens by itself; a warning |
| `duplicate-name` | A name is declared twice |
| `duplicate-value` | A parameter or port is given twice, or `case` has two `default`s |
| `endless-loop` | A loop has too many passes |
| `floating-node` | Nothing decides the potential of a net, so it is zero; a warning |
| `hidden-part` | A module, a primitive or another netlist hides a part of a netlist with the same name; a warning |
| `incompatible-disciplines` | Nets of different disciplines are connected |
| `index-range` | An index is missing, not possible here or outside the range |
| `invalid-character` | A character has no meaning in the language |
| `invalid-discipline` | A discipline contradicts itself or cannot be used here |
| `invalid-encoding` | A file is not UTF-8 and was read as Latin-1; a warning |
| `invalid-format` | A format such as `%q` does not exist or does not fit the value |
| `invalid-nature` | A nature lacks an attribute or changes one that it must keep |
| `invalid-number` | A number cannot be read |
| `invalid-range` | The limits of a range make no sense or contradict an earlier declaration |
| `invalid-target` | Something cannot be given a value here |
| `invalid-value` | An operation or argument is not possible with this value |
| `lost-assignment` | An event sets a variable that the statements before it calculate again for every solution; a warning |
| `misplaced` | Something stands where it is not allowed |
| `misplaced-contribution` | A contribution stands where it would not hold at all times |
| `misplaced-operator` | An operator with a memory stands where it would not run at every point |
| `missing-end` | A block or condition has no end |
| `missing-name` | An instance has no name |
| `more-messages` | There are more messages than are shown; a note |
| `needs-mixed-signal` | Something digital stands in a file that ends in `.va`; one that ends in `.vams` can have it |
| `no-direction` | A port has no direction |
| `no-discipline` | A net has no discipline, so it has neither potential nor flow |
| `no-domain` | A net that meets a component in Scape has a discipline without a domain |
| `no-paramset` | None of the paramsets with one name fits an instance |
| `not-available` | This is missing so far, or only a netlist can have it |
| `not-constant` | A value must be known before the simulation |
| `parameter-range` | A parameter has a value that its declaration forbids |
| `recursive-function` | A function calls itself |
| `recursive-macro` | A macro uses itself |
| `recursive-module` | A module or paramset contains itself without end |
| `reserved-name` | A name belongs to the language |
| `same-ends` | A branch between a net and itself, whose potential is always zero; a warning |
| `too-deep` | Blocks, brackets, included files or macros are nested too deep |
| `too-large` | A limit for sizes is exceeded |
| `type-mismatch` | A thing of another kind is needed |
| `unexpected` | Something else was expected here |
| `unknown-attribute` | A nature does not have the attribute |
| `unknown-discipline` | A discipline does not exist |
| `unknown-edition` | `` `begin_keywords `` names no edition of the language |
| `unknown-file` | An included file was not found |
| `unknown-function` | A function or task does not exist |
| `unknown-limiter` | `$limit` names a method that rustscape does not have, so nothing is limited; a warning |
| `unknown-macro` | A macro or directive does not exist |
| `unknown-module` | A module does not exist |
| `unknown-name` | A name means nothing here |
| `unknown-nature` | A nature does not exist, or only later in the program |
| `unknown-parameter` | A module has no parameter with this name that can be set |
| `unknown-port` | A module has no port with this name |
| `unreadable-file` | A file cannot be read |
| `unsupported` | The language has this, but rustscape does not; for digital Verilog, the message names the clause of the standard |
| `unterminated` | A text or comment never ends |
| `unused-override` | A `defparam` names no parameter |
| `wrong-access` | A potential or flow is needed, or does not belong to these nets, or both are read of a branch without a contribution |
| `wrong-arguments` | A call has too many, too few or unsuitable arguments |
| `wrong-size` | Lists, arrays or buses do not have the same size |

## Mixed signals

Programs with [a digital and an analog part](mixed-signal.md), and models that run together with one, also have these.

| Code | Meaning |
|---|---|
| `ambiguous-rule` | Several `connectrules`, or several of their lines, fit |
| `no-connect-rule` | An analog and a digital net are connected, but no rule names a converter for them |
| `unknown-digital-value` | A digital value with unknown bits goes to an input that needs a number |

## Mechanisms

[Mechanisms](../multibody.md) and robots from files have these. A mechanism [in text](mechanisms.md) also has codes from [above](#meaning-of-a-model), such as `unknown-name` for a body that is not listed, `unit-mismatch` and `no-value` for a setting that is wrong or missing. The messages then show the place in the file.

| Code | Meaning |
|---|---|
| `beside-beam` | A place on a beam is far beyond its ends or far from its axis, often because of a wrong unit; a warning |
| `cannot-assemble` | No position of the joints closes all loops; the message names the worst loop and its gap |
| `domain-mismatch` | A port is connected to another kind of node |
| `duplicate-name` | Two parts of a mechanism, or two mechanisms, have the same name |
| `invalid-argument` | A state, time or effort has the wrong size or is not finite |
| `invalid-mechanism` | Something does not fit: a body without a joint or without mass, a second joint for a body, or an impossible number |
| `invalid-mesh` | A file with triangles is broken, or of an unknown kind |
| `invalid-name` | A name is no name of the language |
| `invalid-recording` | A recording cannot be written, for example because it is empty |
| `invalid-shape` | A shape has a size that is not positive, or corners that enclose nothing |
| `invalid-urdf` | A robot description cannot be read, or lacks something that is needed |
| `little-braking` | Two solids touch with so little braking that bounces can add energy; a warning |
| `negative-mass` | The mass of bodies together with that of their [water](../multibody.md#bodies-in-water) is below zero for some motion; the message names the bodies |
| `no-rest` | As a warning: no position was found in which the [mooring lines](../water.md) of a mechanism are at rest, so they start with a motion. Check whether their weights, lengths and floats can be at rest |
| `open-mesh` | The surface of a mesh is not closed or its triangles face different ways, so it has no volume; the message names an edge |
| `over-driven` | Loops or other drives do not let a joint follow its given motion; the message names a drive to leave out |
| `redundant-constraint` | A loop holds something that is held already, so forces in it are not unique; a note |
| `simplified-hull` | A hull has more corners than contact can use; the message says how far the others stood out. A warning |
| `singular-start` | The mechanism starts, or is, where its loops do not decide how it moves |
| `start-not-met` | A loop moved a joint away from its given start; a warning |
| `unknown-name` | A mechanism, joint or variable with this name does not exist |
| `unreadable-file` | A robot description, a mesh or its folder cannot be opened, or lies outside the folder of the model |
| `unsupported-contact` | Two planes cannot touch each other, nor can a hull whose corners lie in one plane touch anything but a plane |
| `urdf-simplified` | Something in a robot description is wrong or inexact and was changed as little as possible; a warning |
| `urdf-mesh` | A mesh of a robot could not be used and was left out; a warning that says why |
| `urdf-unsupported` | Elements of a robot description were left out; a warning |

## Parts from CAD files

Solids of [STEP files](../cad.md) have these, and `invalid-argument`, `unreadable-file` and `invalid-mesh` from above:

| Code | Meaning |
|---|---|
| `ambiguous-feature` | Several features are equally near to the place of a frame; the message lists them |
| `ambiguous-part` | Several parts of a file have the name in a text; the message lists what to write instead. As a warning, several parts with one name moved, and each was taken for the nearest one |
| `invalid-step` | A file is damaged or no STEP file; the message names the line or the record |
| `no-feature` | No feature of this kind is near the place of a frame; the help lists the nearest ones |
| `open-solid` | The faces of a solid do not enclose it, or cannot be divided into triangles; the message names the edge or face |
| `step-incomplete` | A file does not say its unit of length. As a warning, it does not say where a part is in an assembly, or to which part a solid belongs |
| `step-inexact` | The volume of a solid may be wrong by more than 0.1 percent; the message names the face |
| `step-limit` | A file or a solid is larger or needs more computation than is allowed |
| `step-unsupported` | A kind of surface, curve or shape is not known, or a part is used scaled or mirrored. If a shape is no solid, it is left out, and this is a warning |
| `unknown-part` | A file has no part with solids of this name; the message lists those that it has. As a warning, a text still names a part that a changed file does not have |
| `unsupported` | The program that compiles a text cannot read STEP files |

[Mechanisms from assemblies](../cad.md#assemblies) have these too:

| Code | Meaning |
|---|---|
| `ambiguous-joint` | It is not known which of two bodies hangs on the other; name the base. As a note, a pin turns in several parts, and the shapes do not say in which it is fixed |
| `apart` | The two features that were chosen for a joint are not in one line. After a change of the file, as a warning: they are no longer |
| `damaged-mark` | A mark in a comment is damaged or missing, so the item is not compared with the file; a warning |
| `invalid-name` | A name for a joint is used already or cannot be a name |
| `moved-feature` | The hole or pin of a joint is far from its old place and was taken for the only one with its radius; a note |
| `no-joint` | A body has no joint yet, or two parts suggest none; the note says why |
| `not-changeable` | A text cannot be changed as asked, because it is no mechanism from this file, it has parts of several files, two bodies are joined already, or a body is not in it |
| `other-file` | Joints of one STEP file were put into a text with the parts of another one; a warning |
| `other-part` | A part that a text names by a number, such as `bolt#2`, has another shape than when the text was made, so the number may mean another part; a warning |
| `own-mass` | A part has another shape, but its mass is given in the text; a warning |
| `own-place` | A part changed, but the place of a joint on it is your own and was kept; a warning |
| `unknown-density` | A part needs a density, and neither the text nor the caller says one |
| `unused-mass` | A mass was given for a part that an update found in the text already, which says its mass itself; a warning. As a note, no new part needed the density |

## Bodies in water waves

Files with [coefficients of floating bodies](../water.md) have `invalid-argument` and `unreadable-file` from above, and one of their own:

| Code | Meaning |
|---|---|
| `invalid-coefficients` | A file is damaged or lacks something, has something that is not supported, or its table has values that no body can have; the message names the body, the motion and the frequencies |
| `invalid-lines` | The table of [mooring lines](../water.md#lines-from-a-table) lacks a column or a value, or a line cannot hang as it says |
| `invalid-site` | A [question about a site](../water.md#the-energy-of-a-year) cannot be answered: the table lacks a column or a value, the model has no waves that can be set or no variable for the power, or an option makes no sense. As a warning, a part has waves that cannot be set, or a sea does not fit the file or the length of the run |
| `site-hours` | The hours of the states do not add up to a year, which has 8760 to 8784 h, or a state failed and its hours are not in the sum; a warning |
| `site-mean` | A mean says less than it seems: the power still changes along the run in regular waves, or there is only one sea for each state; a note |

`rustscape site` also uses `table-reading`, `invalid-question`, `unknown-name` and `unit-mismatch`.

## Digital Verilog

The front end for [digital Verilog](verilog.md) has the codes of Verilog-A, and these:

| Code | Meaning |
|---|---|
| `never-runs` | A block waits for something that never changes; a warning |
| `several-drivers` | A net of the kind `uwire` or `wreal` has more than one driver |

Its engine can stop a run with these, some of which have the same name as one above:

| Code | Meaning |
|---|---|
| `endless-loop` | Time does not go on: a loop has no delay, or signals change each other without an end |
| `invalid-number` | A file for `$readmemh` or `$readmemb` has something that is no number |
| `out-of-range` | An address in such a file, or in its task, does not belong to the memory |
| `too-deep` | Tasks or functions call each other too deep |
| `too-large` | A design needs more memory, events or processes than it may have |
| `unknown-value` | A number was asked for, but some of the bits are `x` or `z` |
| `unreadable-file` | Such a file cannot be read |

## Radio circuits

These come from [S-parameters, Touchstone files and models of them](../radio.md).

| Code | Meaning |
|---|---|
| `active-network` | A network gives out more power than it gets, so no passive model of it exists; the message names the worst frequency |
| `between-data` | A part has values between or beyond the frequencies of its file; a warning that says how many |
| `ignored-line` | Something in a file was passed over; a warning |
| `impedances-in-comments` | A file has the impedances of its ports only in comments, which are not used; a warning |
| `impossible-noise` | No circuit can have the noise parameters of a file; a warning |
| `invalid-argument` | A number or a size has no meaning here |
| `invalid-noise` | Noise is needed where it cannot be computed, or a density of noise is no positive number |
| `invalid-port` | A model has no ports, or one of them has a number or a reference that none can have |
| `invalid-request` | Something was not computed that is asked for now |
| `invalid-touchstone` | A Touchstone file cannot be read; the message names the line |
| `no-noise-data` | A network has no noise parameters between two ports. As a warning: a part amplifies or has losses, and its model or its file says nothing about its noise |
| `no-noise-figure` | Nothing passes between the two ports, so there is no noise figure |
| `no-passive-model` | No causal and passive model is close enough to the data or the line; the message names the best one and the frequency where it is worst |
| `outside-formula` | A warning: a line on a board has dimensions, or is used at frequencies, for which nobody has shown that its formula holds; or the formula leaves something out |
| `no-such-form` | A network has no such matrix, as an open circuit has no impedances |
| `not-supported` | A file needs something that rustscape cannot do, such as mixed modes |
| `outside-data` | A frequency lies beyond those of a file |
| `unfinished-file` | A file of version 2 has all its numbers but not its last keyword; a warning |
| `unfit-part` | A part stands for a network that was not given, or cannot give way to one with this number of ports |
| `unknown-name` | There is no such port or part |
| `unlikely-ports` | The number of ports in the name of a file does not fit its numbers well; a warning |
| `unreadable`, `unwritable` | A file cannot be opened or written |
