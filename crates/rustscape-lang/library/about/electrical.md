# Electrical parts

Networks of voltages and currents, with one conductor or three phases, and the converters that join them to moving machines.

- The current is positive if it enters at the first port: `p`, `p1` or `R`. The voltage is that of the first port relative to the second. Their product is therefore the power that flows *into* the part, and it is negative for a source that supplies.
- A current source drives its current from `p` to `n` *through itself*, so the current enters the rest of the circuit at `n`.
- A value that makes no physical sense is an error. The message has the name of the parameter and the valid range.
- Every separate circuit needs a reference.
- Parts with sudden changes exist in two forms. The first changes at an event, whose time is found exactly. The other, whose name begins with `smooth_`, changes gradually and has no events. The smooth form of `diode` is `exponential_diode`.
- A signal that changes a capacitance or an inductance does work on the field. A signal carries no energy, so in energy accounts this work appears as a loss or a gain of the part.

A copy of a file of the library works in a project of your own and can be changed there.
