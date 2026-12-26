# Simulation against a deadline

A controller under test, or a model on a small computer, needs each result on time. The solver of `rustscape run` cannot promise that: it takes shorter steps and more iterations where a model is difficult. `rustscape::realtime` computes steps of constant length instead, each with the same number of operations and without allocating memory.

## Choosing the settings

`rustscape realtime` compares constant steps with an accurate run and recommends settings:

```sh
rustscape realtime docs/tutorial/circuit/rc.scape --stop "10 ms" --accuracy 1%
```

It prints the error for each step it tried, then the longest step that reaches the accuracy, the fewest iterations that do, and how many operations a step takes.

- **The error** is that of the worst variable, relative to its largest value in the run. Without `--variable`, all variables that are integrated count.
- **The run** should contain everything that matters: `--stop` must be long enough for every kind of event and load.
- **Events** may come one step late. Within one step of an event, every value counts as right that lies between those that the accurate run has there. The run must reach these values too, so a step that misses a pulse is not recommended. Nor is one with which more than half of the run is that close to events; its error is shown as `unknown`.
- **If no step is good enough**, the exit code is 1 and the message has the best one. Often a few variables are enough, or `--method trapezoidal` helps.

From Rust, `realtime::advise` does the same and also takes inputs, adjustable parameters and a start.

## Running

```rust
let settings = Settings { newton_iterations: 2, ..Settings::new(1e-4) };
let plan = prepare(&model, &settings, &Initial::default())?;
let mut run = Stepper::new(Arc::new(plan));
loop {
    run.set_input("u", measured)?;
    let status = run.step();
    // Use run.value("motor.w") and status here.
}
```

Inputs and adjustable parameters can change between steps. A new input is that at the end of the next step. After an input jumped, `restart` keeps the trapezoidal rule from ringing.

| Setting | Limits |
|---|---|
| `step` | Length of a step |
| `method` | `BackwardEuler`, the default, damps everything faster than a step and stays bounded with any step in stiff circuits. Its error is proportional to the step. `Trapezoidal` has an error proportional to its square, but does not damp |
| `newton_iterations` | Iterations for each solution of the equations; one is enough for linear ones |
| `mode_iterations` | Solutions in a step, each with the conditions, such as `if v > 0`, that follow from the one before |
| `event_iterations` | Events and changes of mode that follow each other at the end of a step |
| `impulse_iterations` | Iterations for each solution that looks for the values after a jump. Each of these events takes `mode_iterations` such solutions |

## C source

`rustscape generate` writes the steps as C99, for a small computer or another program:

```sh
rustscape generate docs/tutorial/circuit/rc.scape --step "50 us" --tunable R -o build
```

This makes `build/rc.c` and `build/rc.h`. They need only the mathematics library of C, allocate nothing and call no operating system. The header explains every function and names the variables, inputs and parameters.

```c
static rc_model model;

rc_init(&model);
for (;;) {
    unsigned int flags = rc_step(&model);
    /* Use rc_value(&model, rc_v_store_vc) and the flags. */
}
```

- **Several instances** are several variables of the type `rc_model`.
- **Parameters** become numbers in the code, except those given with `--tunable`. `rc_set_parameter` changes these while the model runs.
- **The code can be read.** Comments name the component and the source line of each equation. Small systems of equations have a line for each operation, large ones have loops over tables.
- **The numbers** are `double`, and the results agree with `realtime::Stepper` within 1e-9, as long as both use the same mathematical functions. The engine brings its own, and the code calls those of your system, such as `exp`, whose last digits can differ. In stiff models such a digit can grow: on macOS, 3 of 205 models differed by more than 1e-9 with backward Euler, the worst by 2e-6. Compile without `-ffast-math`; for GCC, also use `-std=c99` or `-ffp-contract=off`.

`--number single` uses `float` everywhere, for processors that calculate only with 32-bit numbers in hardware, such as the ESP32. Results are then about 1e-6 off between events. Check these points:

- Rounding can move an event by one step, and what follows from it. Sharp edges of sources should not fall on the ends of steps, because rounding would then decide every time.
- Rates of change, and what depends on them, can be off by up to a tenth in the step of an event.
- `NOT_CONVERGED` uses a tolerance of at least 1e-4.
- After about 8 million steps, `time` can no longer tell them apart. Call `rc_init` again before, or use `double`, if anything depends on the time.
- Random numbers and constants that a `float` cannot hold are refused with `not-representable`.

[Steps on boards](realtime-boards.md) describes how to measure the time of a step.

## When a step was too difficult

A step always ends in time, with the best values it has. Its status says what was missing, and the run goes on.

| Flag | Meaning |
|---|---|
| `NOT_CONVERGED` | One more iteration would have changed a variable by more than `tolerance`. `residual` has the largest error of an equation and `worst` says which one |
| `CONDITIONS_OPEN` | Conditions of the equations still changed |
| `EVENTS_OPEN` | More events are due; they follow after the next step |
| `JUMP_NOT_CONVERGED` | The values after a jump are not exact |
| `SINGULAR` | The equations leave something open at present, such as how a current divides between two ideal switches; it keeps its value. Parameters far from those with which the plan was prepared can also cause it; then prepare a new plan |
| `NOT_FINITE` | A value is infinite or not a number. Unknowns of the equations keep their last finite values; what is computed from others or set by an event does not |
| `VIOLATED` | An assertion does not hold; `violated` says which one |
| `PARTS_DIFFER` | In a [split](#splitting-a-model) model, a value that was continued from the step before was wrong by more than allowed |

## Splitting a model

One nonlinear part makes every equation take part in all iterations. `prepare_split` cuts the equations into parts that are solved one after the other in each step, each only as often as it needs:

```rust
let plan = Arc::new(prepare_split(&model, &settings, &Initial::default(), &SplitSettings::default())?);
println!("{plan}");
let mut run = Stepper::split(plan);
```

```text
part 1: 4 unknowns, linear in each mode, of `drive`
  factors for 4 of 4 modes at 2 step lengths, 960 bytes
part 2: 1 unknown, nonlinear, of `drive`
...
part 1 uses `out` of part 3, continued from the step before; 0.00 % of an error return
part 3 uses `il` of part 1
operations in a step: 5144, at most 6726; 22194 without a split
```

With `--split`, the command shows this report for the recommended settings, and by how much the split changes the results:

```sh
rustscape realtime models drive --stop "10 ms" --split
```

**Where it cuts.** Only where one part uses an integrated variable of another, such as a speed or the voltage of a capacitor, and only as far as this saves work. If two parts need each other, the one that is solved first uses a value continued from the step before along a straight line. That is allowed if at most a tenth of an error in it comes back within the step (`feedback`), in all modes and with parameters around those of the start, and if the run stays as stable as without a split, so that for example an oscillation without damping does not grow over millions of steps. Both are examined for the values at the start and for those of the first 1000 steps (fewer for very large models). Conditions never use a continued value.

A model that later goes far away from these values, or that gets parameters far from those of the start, can still become inaccurate or unstable in parts. Fast changes then set `PARTS_DIFFER`, but slow growth does not. So `compare` a run that is as long and goes as far as the real one.

**What it costs.** `continued` values add an error. It shrinks with the square of the step, and is usually much smaller than that of the steps themselves. `compare` runs both and gives the largest difference; the inputs keep their first values in it. With steps about as long as the fastest changes in the model, the added error can be as large as that of the steps. `Stepper::deviation` says after each step how wrong a continued value was. Above 5 % (`deviation`), as after a jump of an input, the step gets the flag `PARTS_DIFFER`.

Without continued values the results are the same but for rounding, with one exception: if a condition changes within a step, the trapezoidal rule gives way to backward Euler only from that part on, while without a split it does so everywhere.

**Memory for factors.** The matrix of a linear part depends only on its mode, on the length of the step and on parameters. Its factors are kept, in at most `memory` bytes (64 KiB unless set, 1 GiB at most) that are allocated before the first step. If all modes fit, they are computed before the run, and every step takes the same number of operations. Otherwise a step also computes the factors it does not find. `effort.most` is the number of operations if it finds none; no step takes more. After `set_parameter`, all factors are computed anew when they are needed.

**If a split is not suitable,** there is one part, and `reason` says why: which variable is coupled too strongly, moves others at once or is too fast, which components need each other at the same moment, or that a split would save nothing. The one part still keeps its factors and leaves out iterations that linear equations do not need.

What a split saves depends on the model. These are times for a step of the interpreter with backward Euler and the default settings, on an Apple M-series computer with eight cores that was busy with other work. Each is the best of 30 runs of 5000 steps, with the variants taking turns; the medians were 7 to 41 % longer. The last column is for these 5000 steps, relative to the largest value of the variable.

| Model | Unknowns | Operations | Time | Largest change of an integrated variable |
|---|---|---|---|---|
| Converter, filter with 3 sections, motor, 4 masses that become warm | 17 | 22,194 → 5,144 | 55 µs → 14 µs | 0.004 % |
| The same with 20 sections and 30 masses | 77 | 102,054 → 17,504 | 287 µs → 49 µs | 0.001 % |
| Example `motor_drive` of the library | 7 | 615 → 287 | 1.2 µs → 0.5 µs | 0.1 %, in the first step, which is flagged |
| Five rectifiers with one capacitor | 14 | 19,224 → 5,981 | 44 µs → 21 µs | none |

## What constant steps mean for events

An event happens at the end of the step in which its condition becomes true.

- It is up to one step late. The error of what it changes is proportional to the step, also with the trapezoidal rule. Where one event decides when the next one comes, as with a bouncing ball or a thermostat, these errors add up.
- A condition that becomes true and false again within a step causes no event. Pulses must be longer than a step.
- The actions of an event read the values at the end of the step. If a source jumps within the same step, they see the value after the jump.
- Bounces that become shorter than a step cannot be followed. A chart needs a mode for resting contact, as the `modechart` model of the library's hard stops has.
- Jumps keep momentum and charge, as with `--conserve-impulses`.
- An exponential without limit, such as `exp(v/{30, 'mV'})` for a diode, overflows when an event hands it the current of a coil, and more iterations do not help. The status then has `JUMP_NOT_CONVERGED` and `NOT_FINITE`, and the coil has lost its current. Continue the exponential as a straight line above some voltage, as `exponential_diode` of the library does.
- Liquids and fluids that boil or condense can be too stiff for the few iterations of a step. Of the examples in the library, this concerns a cooling loop, water through valves, condensers, evaporators and a steam pipe. The status of the steps says so, and the values can then be far off: check the status, and use variable steps for these models. Many models with fluids also need double precision.
- Where a constraint limits positions, as in a pendulum or a rigid stop, forces can be wrong in the first two steps after a jump and after the start.

## What cannot run at a fixed cost

The message `no-fixed-cost` names the part. It concerns delays, integrals over a moving window, signals with ramps or a limited rate made by these operators, tables of scattered points or of lines with breakpoints of their own, random numbers, and functions of the host. In [Verilog-A](language/verilog-a.md), it also concerns events at crossings, at given times and at the end, messages, `$stop` and `$finish` during the run, filters of samples, and `$bound_step`. The trapezoidal rule also refuses models in which a constraint limits positions.

Single operations are not equally fast for all numbers: a division, a power or `sin` can take a little longer for some. Measure the longest step on the computer that has to keep the deadline.
