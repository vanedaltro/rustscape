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
- **The numbers** are `double`, and the results agree with `realtime::Stepper` within 1e-9. Compile without `-ffast-math`; for GCC, also use `-std=c99` or `-ffp-contract=off`.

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

## What constant steps mean for events

An event happens at the end of the step in which its condition becomes true.

- It is up to one step late. The error of what it changes is proportional to the step, also with the trapezoidal rule. Where one event decides when the next one comes, as with a bouncing ball or a thermostat, these errors add up.
- A condition that becomes true and false again within a step causes no event. Pulses must be longer than a step.
- The actions of an event read the values at the end of the step. If a source jumps within the same step, they see the value after the jump.
- Bounces that become shorter than a step cannot be followed. A chart needs a mode for resting contact, as the `modechart` model of the library's hard stops has.
- Jumps keep momentum and charge, as with `--conserve-impulses`.
- An exponential without limit, such as `exp(v/{30, 'mV'})` for a diode, overflows when an event hands it the current of a coil, and more iterations do not help. The status then has `JUMP_NOT_CONVERGED` and `NOT_FINITE`, and the coil has lost its current. Continue the exponential as a straight line above some voltage, as `exponential_diode` of the library does.
- Where a constraint limits positions, as in a pendulum or a rigid stop, forces can be wrong in the first two steps after a jump and after the start.

## What cannot run at a fixed cost

The message `no-fixed-cost` names the part. It concerns delays, integrals over a moving window, signals with ramps or a limited rate made by these operators, tables of scattered points, and functions of the host. The trapezoidal rule also refuses models in which a constraint limits positions.

Single operations are not equally fast for all numbers: a division, a power or `sin` can take a little longer for some. Measure the longest step on the computer that has to keep the deadline.
