# One scenario for every language

Each binding computes this scenario with its own functions and writes the
numbers to a file. On one machine, the files of all languages must be the same to
the last bit. The models are the files in this directory. The Rust version is
`crates/rustscape/examples/scenario.rs`; follow it if this text leaves a doubt.

```sh
just scenario                  # writes target/scenario/rust.txt
just scenario-compare          # compares all files in target/scenario
just scenario-compare A B ...  # compares the named files with the first of them
```

The comparison names the first difference, with its section, column, row and
both values.

## Rules

- All numbers without a unit are in SI units, and all numbers in the file are.
- The input functions use only `+`, `-`, `*` and `/`, in the order written here,
  with one rounding for each. C and C++ compilers may join a product and a sum
  into one operation, which gives other bits: compile with `-ffp-contract=off`
  (`/fp:precise` for MSVC).
- Do not convert units yourself where a section names one; give it to the binding.

## Tests of models

The folder `tests` has tests of a model for `rustscape test`. Some of them fail,
and one cannot run, on purpose. A binding that runs tests must give the report in
`tests/report.json` when it runs those in `.` from this folder. Only the last digits
of numbers may differ on another computer.

## File

Text in UTF-8, one item on each line, ending with a line feed:

```text
rustscape-scenario 1
section NAME
column NAME COUNT            followed by COUNT lines, each one number
value NAME NUMBER
text NAME TEXT
end
```

A NUMBER is the 64-bit IEEE 754 value as 16 lowercase hexadecimal digits, the
sign and exponent first: 1.0 is `3ff0000000000000`. In C, copy the `double` into
a `uint64_t` and print it with `%016" PRIx64`; in Python use
`struct.pack(">d", x).hex()`; in Lua 5.3 and later (LuaJIT needs its `ffi`)
`string.format("%016x", (string.unpack("<i8", string.pack("<d", x))))`.

## Preparation

Open `boiler.scape` as a project. Build its only component with the override
`C` = `8 kJ/K`. Compile it with the adjustable parameter `G`.

"The options" are: `stop` 300, `rtol` 1e-7, `atol` 1e-10, `max_step` 5, `record`
`T`, `on` and `loss`. All others keep their defaults.

## Sections

1. **`run`** Make a simulation with the options. Two functions supply inputs:
   - `draw(t) = 100 + 2*t` in W, sampled every 10 s,
   - `room(t) = 20 + p*(1 - p)` with `p = t/300`, in the unit `degC`, continuous.

   Advance to 60 s and take a snapshot. Set `G` to `8/1000` in the unit `kW/K`.
   Run to the stop time. Write the columns `time`, `T`, `on` and `loss`, then the
   present value of `T` in `degC` as the value `T`. The thermostat switches
   off, on and off again during the run.
2. **`other`** Restore the snapshot, set `G` to `6/1000` `kW/K`, run to the stop
   time, and write the same items.
3. **`again`** Restore the snapshot, set `G` to `8/1000` `kW/K`, run to the stop
   time, and write the same items. They equal those of `run`.
4. **`steps`** Make a new simulation with the options and start it. Do 40 times:
   set `draw` to 500 (first, third, ...) or 1500 (second, fourth, ...), advance by
   0.25 s, and note the time and `T`. Write the columns `time` and `T`.
5. **`rest`** Make a new simulation with the options, but `stop` 100. Set `draw` to
   `1.8` in `kW`. Find the operating point. Write its values `T` and `loss`.
6. **`linear`** Linearise at this operating point from `draw` to `T`. For each pole
   write the values `pole.real` and `pole.imaginary`. Write the response at 0, 1e-4
   and 1e-3 Hz as the columns `real` and `imaginary`.
7. **`sweep`** Sweep the simulation of section 5 on two threads over a grid: `G` =
   4, 8 and `draw` = 1000, 1500, the last changing fastest. Write the values of `T`
   at the end as the column `T`.
8. **`sensitivities`** With the same simulation, find how `T` depends on `G` and
   `draw` at 50 s and 100 s. Write the values of `T` as the column `T` and both
   derivatives as the columns `G` and `draw`.
9. **`fit`** With the same simulation, find `G` between 1 and 20 from its present
   value on, with the default options, from these measurements of `T`: 320.25 at
   25 s, 320.5 at 50 s, 320.625 at 75 s and 320.75 at 100 s. Write the values `G`,
   `deviation` and `sum_of_squares`.
10. **`function-error`** Make a new simulation with the options. `draw` is a
    function, sampled every 10 s, that returns 1000 up to 25 s and then fails with
    an error that carries the number 42. Run it, which must fail. Write the code of
    the error as the text `code`, its time as the value `time`, and the number that
    came back with the original error as the text `original`. Write the columns
    `time` and `T` of what was recorded until then.
11. **`model-error`** Build the only component of the text of `wrong.scape`, given
    as text with this name, which must fail. Write the texts `code`, `file`, `line`
    and `column` of the error.
12. **`trim`** With the simulation of section 5, find the `draw` between 0 and 2000
    at which everything rests while `T` is 330. Write the values `draw` and `loss`
    of this point.
13. **`state-space`** Linearise at the point of section 12 from `draw` and `room` to
    `T` and `loss`. Write the matrices row by row as the columns `a`, `b`, `c` and
    `d`, and for each zero from `room` to `loss` the values `zero.real` and
    `zero.imaginary`.
14. **`descriptor`** Write the matrices of the descriptor form of the same linear
    model as the columns `e`, `a`, `b`, `c` and `d`.
15. **`random`** Sweep the simulation of section 5 on two threads over 6 random
    samples with the seed 7: first `G`, normal with the mean 5 and the deviation
    1 within 4 and 6, then `draw`, uniform between 1000 and 1500. Write the samples
    as the columns `G` and `draw`, and `T` at the end as the column `T`.
16. **`study`** Call a function for each sample of a list, with the simulation of
    section 5 as the pattern: `G`, `draw` = 5, 1800; 8, 1700; 10, 1600. If `G` is 8, the
    function fails with an error that carries the number 42. Otherwise it finds
    the operating point and returns `T` and `loss`. Write both as columns for the
    samples that succeeded, then the number from the error of the other as the
    text `original`.
17. **`equation-function`** Open `sail.scape` and declare the function `push` with
    arguments in `s` and `m/s` and a result in `m/s`. Simulate with `stop` 4, `rtol`
    1e-7 and `atol` 1e-10. `push(t, v)` is `3*v - t`, and fails after 3 s with an
    error that carries the number 42. Advance to 2 s and write `v` as the value
    `v`. Run on, which must fail. Write the texts `code` and `original` and the value
    `time` of the error, then the columns `time` and `v`.
18. **`verilog-a`** Open `bench.scape`, add `filter.va` as Verilog-A, and simulate
    with `stop` 0.01, recording `stage.b.v`. Run twice. After each, write how it
    ended as the text `ended` (`paused`, then `finished`) and the value `time`. Finish
    the run and take the messages. For each, write the value `message.time` and
    the text `message` with its level (`output`, `info`, ...), a space and what it
    says without line breaks at the end. Then write the columns `time` and
    `stage.b.v`.
19. **`noise`** With a new simulation of this model, find the operating point for
    noise. Write the density at `stage.b.v` for 1, 100 and 10000 Hz as the column
    `density`, and what each source adds as a column with its label. Then write
    the noise between 1 and 1000 Hz as the value `rms`, and what each source adds
    to its square as the column `powers`.
20. **`stimulated`** With the same simulation, find the operating point for
    frequency analysis. Write what the stimuli named `ac` cause at `stage.b.v` for 0
    and 100 Hz as the columns `real` and `imaginary`.
21. **`digital`** Open `counter.v` and build its only module with the override
    `LAST` = `6`. Make a run with `stop` 60e-9, recording `counter.*`, and set
    `counter.enable` to 1. Run twice, and write `ended` and `time` as in section 18.
    Take the messages and write them in the same way. Write the recorded times
    and values of `counter.count` as the columns `time` and `count`, and its last
    bits as the text `count`. Set `counter.enable` to 0 and `counter.bus` to the bits
    `01xz`, advance by 0, and write the bits of `counter.bus` as the text `bus` and
    those of `counter.level` as the text `level`.
22. **`mixed`** Open `charge.vams` and build its only module with the override `r1.r` =
    `1900` and two links: from the pin `go` to the net `charge.go`, and from the
    variable `out.V` above 2.5 to the pin `half`. For each converter write the text
    `converter` with its path, module and the net above it, separated by spaces.
    Write the names of the pins, separated by spaces, as the text `pins`. Make a run
    with `stop` 8e-3, `rtol` 1e-8 and `atol` 1e-10, recording `out.V`, and record
    `charge.*` of the digital part.
    - Exchange up to 2,000,000,000 ps with a rise of the first pin at 1,000,000,000
      ps. Take the messages and write them as in section 18. Take a snapshot.
      Exchange up to 6,000,000,000 ps without changes. Write each change that both
      calls gave as the text `edge` with the position of the pin from 0, the time in
      picoseconds, and 1 or 0. Write the values `out.V` and `changes`, the number in
      `charge.changes`.
    - Restore the snapshot. Exchange up to 5,000,000,000 ps with a fall of the first
      pin at 2,500,000,000 ps and write the changes. Run, and write `ended`, `time`
      and the messages as in section 18. Write the columns `time` and `out.V`, the
      recorded times of `charge.go` as the column `go.time` and its bits, separated by
      spaces, as the text `go`. Write the level of the second pin as the text `level`,
      1 or 0.
23. **`coupled`** Join the model of `lag.scape` with the design of `relay.v` by three
    links: from the net `relay.on` to the input `u` with the levels 0 and 1, from the
    variable `v`, rising at 0.6 and falling at 0.4, to the net `relay.high`, and from
    `relay.on` to the pin `on`. Make a run with `stop` 3e-3, `rtol` 1e-8 and `atol`
    1e-10. Exchange up to 2,000,000,000 ps and write the changes as in section 22.
    Write the values `v` and `switched`, the number in `relay.switched`. Set the bits
    of `relay.on` to `0`, advance by 1e-4 s, and write `v` as the value `v.later` and
    the bits of `relay.on` as the text `on`.
24. **`netlist`** Open `filter.cir` as a netlist in the dialect `ltspice` with the
    parameter `c` = `2u`. For each analysis write its name as the text `analysis`, and
    compute it, recording `out.v`. Write each column of a table with the name of the
    analysis, a point and its own name; for `tran`, write the columns `tran.time` and
    `tran.out.v`.
25. **`robot`** Open `swing.scape` and add the robot in `arm.urdf`. Run with `stop` 2,
    recording `robot.hinge.q`, and write the columns `time` and `robot.hinge.q`.
26. **`simulator-value`** Open `probe.scape`, add `leak.va` as Verilog-A, and set the
    value `gmin` of the simulator to 0.001. Start a run with the default options and
    write the value `source.i`.
27. **`phasor`** Open `feeder.scape` and compile it with `phasor` = `50 Hz`, given as
    a text if the language allows it, and `rotating` = `theta`. Make a run with
    `stop` 0.5, recording everything. Write the columns `time`, `i.re`, `T` and `P`.
    Write the amplitude of `i` in `mA` as the column `amplitude`, its phase as the
    column `phase`, and its waveform in `mA` at 0, 0.001, 0.25 and 0.5 s as the column
    `waveform`. Write `phasor_frequency` as the value `frequency`.
28. **`mechanism`** Open the directory `reach` and build the component `reach`,
    which uses a mechanism. Run with `stop` 1, recording `arm.**`. Write the columns `time`,
    `arm.shoulder.q`, `arm.elbow.effort` and `arm.bearing.fz`, and the value
    `arm.tip.x` of the run at its end in `mm`.
29. **`faults`** Open the directory `faults`, whose component is `circuit`. For each
    fault that its parts state, write the text `fault` with its name, 1 if it can grow
    or else 0, and its description, separated by spaces, and for each of its
    parameters the text `parameter` with its name and value. Build the model with
    the two faults `lamp.worn(factor = 5, from = coil.i > {2, 'A'}, growth = 1 ms)` and
    `open(coil.p, from = call)`. Run with `stop` 8e-3, `rtol` 1e-8 and `atol` 1e-10,
    recording `coil.i`: advance to 5e-3, start the fault `open(coil.p)`, advance to
    6e-3, end it, and run. Write the columns `time` and `coil.i`. For each begin or
    end of a fault write the text `change` with its name and 1 or 0, and its time as
    the value `change.time`.
30. **`fault-study`** With the same options, compare on two threads the cases
    `lamp.worn`, then `lamp.dark(from = 3 ms) + touch(lamp.p, lamp.n, from = 5 ms, until =
    6 ms)` and `lamp.broken(from = 1 ms)`, showing `coil.i` and `max(lamp.v)`. For each run
    write the text `case` with `done` or `failed`, a space and its faults, then its
    values as the column `values`, and the code of its error, if it has one, as the
    text `code`. Write each line of the table in CSV with the declared units as the
    text `csv`.
31. **`assembly`** Open `robot/arm.step` as an assembly. List its parts with a density
    of 2700 kg/m^3 and the mass `5 g` for the part `weight#1`. For each write its name as
    the text `part`, the values `volume` and `mass`, its centre as the column `centre`,
    and its matrix of inertia row by row as the column `inertia`. For each feature of the
    part `arm` write its kind as the text `feature` and its position as the column
    `position`. For each proposed joint write the text `joint` with its kind, its
    confidence, 1 if it is clear or else 0, and its two bodies, separated by spaces, and
    its position and its axis as the columns `position` and `axis`.
    - Write the mechanism with the same options and the name `arm`. Accept the first
      joint with the name `shoulder`, the second as `fixed`, and the third as `fixed`
      with the name `far_seat`, from the base `stand`. Write each line of the text as the
      text `line`.
    - Open the directory `robot`, add the text with the name `arm.scape` in this
      directory, and build the component `drive`. Run with `stop` 0.3, recording
      `arm.shoulder.w`, and write the columns `time` and `arm.shoulder.w`.
32. **`assembly-update`** Open `robot/arm_new.step`, a newer state of the file, and bring
    the text of section 31 up to date with it, naming the file `arm_new.step`. For each
    change write the text `change` with its kind and its bodies, separated by spaces, and
    then each line of the new text as the text `line`. Run the same model with this text
    and write the same columns.
33. **`watch`** Build `reach` as in section 28, compile it with the adjustable
    parameter `winding.R`, and make a run with `stop` 1, recording `arm.shoulder.q`.
    Watch it with the variable `arm.tip.x` and write each body as the text `body`.
    - Advance to 0.5 with `advance_for` and 0 seconds, as often as it needs. Take
      the latest picture and write its time as the value `time`, its values as the
      column `values`, and its places as the column `places`: for each body the
      position and then the turn.
    - Set `winding.R` to 0.01 in the unit `kOhm` with the watch, advance to 1 in the
      same way, and write the picture again.
    - For each change of the run write the text `change` with its name, and its time
      and value as the values `change.time` and `change.value`.
    - Give the changes, written as a text and read again, to a second run that
      nobody watches. Advance it to 0.5 and to 1, and write its columns `time` and
      `arm.shoulder.q`.
34. **`design`** Open `lift.scape` and compile its only component with the adjustable
    parameters `damping`, `stiffness` and `load`. Make a simulation with `stop` 1,
    `rtol` 1e-8 and `atol` 1e-10 and search from it the best design with 2 starts, the
    seed 3 and 2 threads:
    - `damping` is between 1 and 40, guessed as 10, and `stiffness` one of 50, 100 and 200.
    - The time at which `x` reaches 0.9 shall be small.
    - The largest `x` is at most 1.05. `v` at the end is at most 0.2 within 0.001, only in
      the case `heavy`. The integral of `v` is between 0.9 and 1.1.
    - The case `light` has the `load` 1, and the case `heavy` 1.5.

    Write the whole answer. Positions begin with 0, and a number that is missing is -1:
    - The text `found` with how it ended (`complete`, `settled`, `runs-used` or
      `stopped`), what was seen (`all`, `each` or `searched`) and of how many
      combinations (0 for `searched`), and the numbers of starts, of those that reached
      it, of runs and of failed runs. For each limit in conflict, the text `conflict` with
      its position.
    - For each design the text `design` with `kept` or `missed`. For each of its
      parameters the text `parameter` with its name, unit, part, and `lowest` or `highest`
      if it is at such an end of its range, each `-` if there is none; its value as the
      value `value` and its slopes as the column `slopes`. For each neighbour the text
      `neighbour` with its part or `-` and with `kept` or `missed`, the value `value`, and
      its goals as the column `goals`.
    - For each goal the text `goal` with the position of its case or `mean`, the value
      `value`, and the column `readings` with the value and the time in each case.
    - For each limit the text `limit` with its words, the text `state` with `kept` or
      `missed`, `decides` or `-`, and the position of its case, the values `margin` and
      `price`, and the column `readings`.
    - For each design that failed the text `failure` with the position of the case and the
      code of its first error, and its parameters as the column `values`. For each note
      the text `note` with its code or `-`.
35. **`design-curve`** Search with the project itself, for the component `lift` with the
    override `lag` = `4 ms`, the same options for runs, 4 points and 2 threads:
    - `filters` is a whole number from 2 to 3 and `damping` one of 10, 15 and 25. `motor` is
      one of three parts: `broken` with the `price` -1; `small` with the `price` 1 and
      the text `1` for `strength`; `big` with the `price` 2 and the text `2.5`.
    - `cost` at the end shall be small, and the time at which `x` reaches 0.9 from below.
    - The largest `x` is at most 1.05, and `noise` at the end at most 1.5.

    Write the whole answer.
36. **`design-conflict`** Search as in section 34, but `damping` is between 1 and 3 and
    nothing else can be chosen, and the mean of `x`, on average over the cases, shall be
    large. Write the whole answer, in which no design keeps all limits.
37. **`why`** Prepare the boiler again as at the beginning. Make a simulation with
    `stop` 200 and the other options. Set `draw` to 1500, advance to 60, set `G` to 7,
    advance to 120, set `draw` to 400, and run. Then ask why, in this order:
    - `T` has its value at 200, and `loss` its value at 100,
    - `T` changes from 50 to 200,
    - the span from 100 to 200 is slow.

    For each answer write the text `answer` with the question, what determines the
    value or `-`, and 1 or 0 for doubtful and for solved, separated by spaces. Write the
    values `from`, `to`, `before`, `after` and `remainder`. For each reason write the text
    `reason` with its level, kind, count, line, column, component and name, separated by
    spaces, and the values `value` and `time`. For each of its variables write the text
    `variable`. A text that is empty is `-`, and a number that is missing is -1.
38. **`radio`** Open the folder `radio` and compile its component `front` with default
    options. Make a simulation with `stop` 1 and take the one of its operating point.
    Read the network `radio/filter.s2p`. Compute the S-parameters at 0.5, 1.25, 3 and
    5 GHz, where the part `filter` does what that network says, also beyond its
    frequencies, with noise and group delays, at 300 K, and with `amplifier.entry` at
    77 K. Write:
    - the text `port` with the name of each port, and the references,
    - for `to` 1 and 2, and for `from` 1 and 2 in each, the element of S,
    - the columns `decibels` and `delay` from port 1 to port 2, and `gains` with the
      largest gains,
    - the columns `k`, `delta`, `mu`, `mu_source`, `available` and `stable` about the
      stability, with -1 for a gain that is missing,
    - about the noise from port 1 to port 2 the columns `figure`, `minimum_figure` and
      `minimum`, the reflection of the best source as `best`, and the column
      `resistance`,
    - the text `warning` with the code of each warning,
    - as `Y` the element of the admittances from port 2 to port 1,
    - the network as the text of a Touchstone file of version 2 with `MA`, `MHz` and 9
      digits,
    - as `other` the element of S from port 1 to port 2 for the reference 60 + 10j at both
      ports, and as `chain` the same for the network of the file with itself behind it,
    - the text `error` with the code of the error when the element from port 1 to port 3
      is wanted.

    Complex numbers are two columns, such as `S.real` and `S.imaginary`; the references are
    `references.real` and `references.imaginary`. Of a text with several lines, each line
    that is not empty is a text `line`, as it is.
39. **`network-file`** Make a component `filter` for runs over time from the network
    `radio/filter.s2p`, with an error of 0.001 and up to 12 poles. Write its text, the
    values `error`, `worst` and `states`, and the column `delays`.
40. **`line`** On a board with the permittivity 4.3, 1.6 mm high, with metal 35 um thick,
    the loss tangent 0.02, the conductivity 5.8e7 S/m and a roughness of 1 um, find the
    microstrip with 50 ohms at 2 GHz. Give lengths in metres, as `0.0016`, `35e-6` and
    `1e-6`. Write its values `width` and `open_end`, and for each of its waves at 2 GHz the
    column `wave` with the impedance, permittivity, both losses (metal first) and the
    wavelength. Compute 0.03 m of it at 1, 2 and 20 GHz with the references 50 and 75 and
    write the elements from port 1 to 1 and to 2. Write the codes of the warnings between
    0.1 and 50 GHz, and like in section 39 the component `strip` of this piece up to
    10 GHz, as it is at 2 GHz, with an error of 0.002 and up to 20 poles.

    Then take two strips of the kind `coupled-stripline` with a width of 0.001 m and a gap
    of 0.0003 m, on a board without losses with the permittivity 2.2 and the height
    0.001 m. Write their waves at 2 GHz. Last, take the uniform line with the impedances 60
    and 42, the permittivities 3.2 and 2.8, a resistance of 5, a skin effect of 0.001, a
    conductance of 0.0001 and a loss tangent of 0.01 at 2 GHz. Write its waves at 1 GHz,
    and for 0.1 m at 1 GHz with 50 ohms everywhere the element from port 1 to port 4.
41. **`periodic`** Compile the component `mixer` of the folder `radio` and make a
    simulation with `stop` 1. Find the state with the tones 1 and 1.1 GHz, 5 harmonics,
    the order 6 and a tolerance of 1e-10, where `signal` has the amplitude 0.01 at 1 GHz
    and `carrier` 0.5 at 1.1 GHz with the phase 0.25 and the mean 0.02. Write:
    - the column `tones`, and the columns `a`, `b` and `frequency` of the products,
    - of `output.v` the text `unit`, the spectrum in mV as `spectrum`, the product -1, 2 as
      the values `amplitude.real` and `amplitude.imaginary`, the value at 1e-10 s as
      `value`, and 7 points of the wave as the columns `times` and `values`,
    - the column `power` of `output.v` and `output.i`,
    - as `gain.real` and `gain.imaginary` the product -1, 2 in `output.v` for the product
      1, 0 in `signal`,
    - `omitted`, `truncation`, `aliasing` and `highest` of the accuracy, each as a value and
      a text with the name of the variable, or -1 and `-` if it is missing, and the value
      `residual`,
    - the codes of the warnings,
    - `first` and `last`, in the same way, of a run that follows the state for 2 periods,
    - the text `error` with the code of the error when the unit of `nothing` is wanted.

    Then find the oscillation of the component `beat`, seen in `x` and guessed at 150 kHz,
    and write its tone and the spectrum of `x`.

`rustscape optimise` computes the sections about designs too. A test of the command compares
what it writes in JSON with the Rust version.
