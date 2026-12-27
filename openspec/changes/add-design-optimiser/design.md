# Design

## Context

`sensitivities` integrates the derivatives of variables together with the model, with initial values and events. `fit` uses them for sums of squares. Both are for parameters that are adjustable without a new compilation. Models that remember their past, such as with delays, have derivatives from pairs of runs.

## Goals / Non-Goals

**Goals:**

- An engineer states a question about a design in a few lines, and trusts the answer.
- A problem that has no answer is explained, not just refused.

**Non-Goals:**

- Adjoint derivatives, which gain only with very many parameters. They stay in the backlog.
- Changes of the structure of a model, except the choice among values and parts that the user lists.
- A proof that no better design exists anywhere.

## Decisions

- **Measures instead of free programs.** Goals and limits are the end, the largest or smallest value, the mean, the integral of a variable, or the time when it reaches a value. Their derivatives are known then. Rust and Python can also give a function of a finished run, which is searched without derivatives.
- **The largest value is taken at its own moment,** found between the steps, and not on a grid. A limit along the whole run is a limit of the largest value.
- **A gradient search for continuous parameters,** with limits kept by a sequence of quadratic problems, from several starts that run in parallel. The method is written from published descriptions, without a new dependency.
- **A search without derivatives** where parameters are whole numbers or lists, or a goal jumps. It works on the design as a population and uses the seeded random numbers of the sweeps.
- **The same answer for every number of threads.** Starts and populations are compared in a fixed order.
- **A design counts only after an ordinary run.** The values that are reported come from a run with the settings of the user, not from the model of the search.
- **Failed runs are no end.** The search steps back and notes them. Only a failure at all starts ends it.

## Risks / Trade-offs

- Goals can have several best places. Several starts help, and the answer says how many of them reached it.
- Parameters that are fixed when a model is compiled need a compilation for each value. They are allowed in lists, and the documentation says what that costs.
- Derivatives across events can jump. The search notices that a step does not bring what was expected, and changes to the search without derivatives, with a note.
