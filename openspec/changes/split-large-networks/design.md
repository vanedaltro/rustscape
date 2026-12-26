# Design

## Context

Real-time runs can already split a model where its equations permit it. Ordinary runs cannot. It is not known where the time of a large network goes: into the equations, the factorisation, the number of steps, or the compilation. The plan therefore begins with measurements.

## Goals / Non-Goals

**Goals:**

- A network of a thousand cells is useful for daily work.
- The number of threads never changes a result.

**Non-Goals:**

- Several computers, and graphics cards.
- Faster small models. Threads cost more there than they give.

## Decisions

- **Measure first, and remove waste before adding threads.** If one thread wastes most of the time, more of them only hide it.
- **Two ways that stay apart.** Threads inside one solution change nothing but the time, and can be on by themselves. Splitting with a coupler changes the model, so only the user can ask for it.
- **Couplers have a physical meaning.** A line in which waves travel separates its ends exactly for the time a wave needs. A coupler made of a capacitor or an inductor has a known error, which the system estimates and reports.
- **The same order of operations for every number of threads,** so that sums give the same last digit.
- **Pieces with their own steps** exchange values at common times. An event in one piece does not stop the others unless it reaches them.

## Risks / Trade-offs

- The gain can be small: a network whose parts all touch each other has little to share out. The measurements decide whether the second part goes on, and the documentation says which networks gain.
- Splitting can make a run unstable. The estimate of the error watches for it and ends the run with a message.
- Browsers without shared memory have one thread. Results are the same there.
