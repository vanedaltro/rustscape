<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Signal blocks

Calculations with a direction, for control and measurement. A signal goes from one output to any number of inputs.

- **Units** come from what is connected. A block without a unit in its table, marked *any*, works with every signal: 1 V through a gain in `A/V` gives a current. What does not fit together, such as the sum of a voltage and a current, is an error.
- `unit(u)` in a table is the unit of the signal or parameter `u`. The limits of a block for a voltage are voltages.
- **Truth values** are the numbers 1 and 0. An input counts as true above 0.5.
- **Several signals** for one input are joined in the connection, as in `connect([a.y, b.y], total.u)`.
- **Sampled blocks** act only at `t_start`, `t_start + T`, `t_start + 2*T` and so on. All blocks that act at the same moment read the values from just before it. If one block feeds another with the same period, the second therefore receives each value one period later. The order of the blocks never matters, and instants of different periods coincide in spite of rounding.
- **Jumps** of a block, such as those of a relay, are located exactly.

## `foundation.signal.arithmetic`

### `arithmetic.add`

**Sum of two signals.** Adds two signals of the same kind.

**Assumptions:** none. Arrays are added element by element.

**Equations:** y = u1 + u2

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `y` | output | any |

Example: [Power, resistance and conductance](#power-resistance-and-conductance)

### `arithmetic.divide`

**Quotient of two signals.** Divides the first signal by the second, and also their units.

**Assumptions:** the second signal is never zero. Arrays are divided element by element.

**Equations:** y = u1/u2

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `y` | output | any |

Example: [Power, resistance and conductance](#power-resistance-and-conductance)

### `arithmetic.gain`

**Gain.** Multiplies a signal by a constant. The unit of the constant changes that of the signal: a gain in A/V turns a voltage into a current.

**Assumptions:** none.

**Equations:** y = K u

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `K` | `1` | any | Factor |

Example: [Power, resistance and conductance](#power-resistance-and-conductance)

### `arithmetic.multiply`

**Product of two signals.** Multiplies two signals and their units.

**Assumptions:** none. Arrays are multiplied element by element.

**Equations:** y = u1 u2

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `y` | output | any |

Example: [Power, resistance and conductance](#power-resistance-and-conductance)

### `arithmetic.subtract`

**Difference of two signals.** Takes the second signal from the first, for example a measured value from the wanted one.

**Assumptions:** none. Arrays are subtracted element by element.

**Equations:** y = u1 - u2

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `y` | output | any |

Example: [Control of a position](#control-of-a-position)

### `arithmetic.weighted_sum`

**Sum of several signals.** Adds any number of signals of the same kind, each with a weight. They are joined when they are connected, as in connect(\[a.y, b.y, c.y\], total.u).

**Assumptions:** there is one weight for each signal, or one for all.

**Equations:** y = w(1) u(1) + w(2) u(2) + ...

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `w` | `1` |  | Weights, for example \[1, 1, -1\] |

Example: [Sum of several waveforms](#sum-of-several-waveforms)

## `foundation.signal.continuous`

### `continuous.filtered_derivative`

**Rate of change.** Approximates the derivative of a signal. The filter keeps steps and noise from giving very large values.

**Assumptions:** changes that are slow compared with T are followed well. The output is zero at the start.

**Equations:** T dx/dt = u - x and y = (u - x)/T

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T` | `1` | `ms` | Time constant of the filter |

Example: [Linear systems](#linear-systems)

### `continuous.first_order`

**First-order lag.** Follows a signal with a delay, like the temperature of a small body or the voltage behind a resistor and a capacitor.

**Assumptions:** none.

**Equations:** T dy/dt = K u - y

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `K` | `1` | any | Gain |
| `T` | `1` | `s` | Time constant |
| `start` | `0*unit(K)*unit(u)` | `unit(K)*unit(u)` | Value of the output at the start |

Example: [Noisy measurement](#noisy-measurement)

### `continuous.integrator`

**Integrator.** Adds up a signal over time. It can be limited, and starts again whenever the signal r becomes greater than 0.5.

**Assumptions:** at a limit the integrator waits; as soon as the signal turns round, the output follows it without delay.

**Equations:** dy/dt = u, but dy/dt = 0 while y is at a limit and u points outwards. y = start at the beginning and at every reset

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `r` | input |  |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `start` | `0*unit(u)*{1, 's'}` | `unit(u)*s` | Value at the start and after a reset |
| `lower` | `-inf*unit(u)*{1, 's'}` | `unit(u)*s` | Smallest value of the output |
| `upper` | `inf*unit(u)*{1, 's'}` | `unit(u)*s` | Largest value of the output |

Example: [Linear systems](#linear-systems)

### `continuous.pi_controller`

**PI controller.** Corrects an error in proportion to its size and to its integral, so that a constant error disappears. The output can be limited.

**Assumptions:** while the output is at a limit, the integral is led back with the time constant Tt, so that it does not wind up.

**Equations:** v = Kp u + x, y = v within lower and upper, and dx/dt = Kp u/Ti + (y - v)/Tt

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `Kp` | `1` | any | Gain |
| `Ti` | `1` | `s` | Time in which the integral part repeats the proportional one |
| `Tt` | `Ti` | `s` | Time constant of the way back from a limit |
| `start` | `0*unit(Kp)*unit(u)` | `unit(Kp)*unit(u)` | Integral part at the start |
| `lower` | `-inf*unit(Kp)*unit(u)` | `unit(Kp)*unit(u)` | Smallest output |
| `upper` | `inf*unit(Kp)*unit(u)` | `unit(Kp)*unit(u)` | Largest output |

Example: [Control of a speed](#control-of-a-speed)

### `continuous.pid_controller`

**PID controller.** Corrects an error in proportion to its size, to its integral and to its rate of change. The output can be limited.

**Assumptions:** the rate of change is filtered with the time constant Tf and is zero at the start. While the output is at a limit, the integral is led back with the time constant Tt, so that it does not wind up.

**Equations:** v = Kp (u + Td (u - z)/Tf) + x, y = v within lower and upper, Tf dz/dt = u - z and dx/dt = Kp u/Ti + (y - v)/Tt

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `Kp` | `1` | any | Gain |
| `Ti` | `1` | `s` | Time in which the integral part repeats the proportional one |
| `Td` | `0.1` | `s` | Time by which the rate of change looks ahead |
| `Tf` | `10` | `ms` | Time constant of the filter for the rate of change |
| `Tt` | `Ti` | `s` | Time constant of the way back from a limit |
| `start` | `0*unit(Kp)*unit(u)` | `unit(Kp)*unit(u)` | Integral part at the start |
| `lower` | `-inf*unit(Kp)*unit(u)` | `unit(Kp)*unit(u)` | Smallest output |
| `upper` | `inf*unit(Kp)*unit(u)` | `unit(Kp)*unit(u)` | Largest output |

Example: [Control of a position](#control-of-a-position)

### `continuous.second_order`

**Second-order system.** Follows a signal like a mass on a spring with a damper.

**Assumptions:** the output is at rest at the start.

**Equations:** d2y/dt2 + 2 zeta w0 dy/dt + w0^2 y = w0^2 K u

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `K` | `1` | any | Gain |
| `w0` | `1` | `rad/s` | Natural angular frequency without damping |
| `zeta` | `1` |  | Damping ratio; 1 is the least without overshoot |
| `start` | `0*unit(K)*unit(u)` | `unit(K)*unit(u)` | Value of the output at the start |

Example: [Control of a position](#control-of-a-position)

### `continuous.state_space`

**State-space system.** Linear system given by four matrices, with any number of inputs and outputs. States and outputs have the unit of the input; gains can change it.

**Assumptions:** time is measured in s. Several inputs form a column, as in connect(\[a.y; b.y\], system.u).

**Equations:** dx/dt = A x + B u and y = C x + D u

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `A` | `-1` |  | Effect of the states on themselves |
| `B` | `1` |  | Effect of the inputs on the states |
| `C` | `1` |  | Effect of the states on the outputs |
| `D` | `zeros(size(C, 1), size(B, 2))` |  | Direct effect of the inputs |
| `start` | `zeros(size(A, 1), 1)*unit(u)` | `unit(u)` | States at the start, in a column |

Example: [Linear systems](#linear-systems)

### `continuous.transfer_function`

**Transfer function.** Linear system given by two polynomials in s. The output has the unit of the input; a gain can change it.

**Assumptions:** s is measured in 1/s. The degree of num is at most that of den, and den has at least degree 1. All states are zero at the start.

**Equations:** y = num(s)/den(s) u, in controllable canonical form: the first of the states x is driven by u, and each other one by the state before it

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `num` | `1` |  | Coefficients of the numerator, highest power first |
| `den` | `[1, 1]` |  | Coefficients of the denominator, highest power first |

Example: [Linear systems](#linear-systems)

## `foundation.signal.delays`

### `delays.transport_delay`

**Delay by a constant time.** Supplies the value that a signal had some time ago, like a conveyor belt.

**Assumptions:** none.

**Equations:** y(t) = u(t - t\_delay), and y = start while t \< t\_delay

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `t_delay` | `1` | `s` | Time by which the signal is late |
| `start` | `0*unit(u)` | `unit(u)` | Output until the signal arrives |

Example: [Conveyor belt](#conveyor-belt)

### `delays.variable_delay`

**Delay by a varying time.** Supplies the value that a signal had some time ago. The time is a signal too.

**Assumptions:** the delay is always greater than zero and at most t\_max. A run stops if it is not.

**Equations:** y(t) = u(t - d), and y = start while t \< d

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `d` | input | `s` |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `t_max` | `10` | `s` | Longest delay |
| `start` | `0*unit(u)` | `unit(u)` | Output until the signal arrives |

Example: [Conveyor belt](#conveyor-belt)

## `foundation.signal.discrete`

### `discrete.counter`

**Counter.** Counts how often a signal becomes greater than 0.5. It starts again after the last number, and whenever the signal r becomes greater than 0.5.

**Assumptions:** a reset at the moment of a count wins.

**Equations:** y = first at the beginning and after a reset. Every time u becomes true, y grows by 1, or returns to first if it was last

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input |  |
| `r` | input |  |
| `y` | output |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `first` | `0` |  | First number |
| `last` | `inf` |  | Last number |

Example: [Samples on demand](#samples-on-demand)

### `discrete.discrete_integrator`

**Integrator with samples.** Adds up samples of a signal, each for one period. It can be limited, and starts again at an instant at which the signal r is greater than 0.5.

**Assumptions:** at its instants the block reads the value that the signal has just before.

**Equations:** y(k) = y(k - 1) + T u(k) within lower and upper, or y(k) = start if r is greater than 0.5

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `r` | input |  |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T` | `1` | `ms` | Time from one sampling instant to the next |
| `t_start` | `0` | `s` | First sampling instant |
| `start` | `0*unit(u)*{1, 's'}` | `unit(u)*s` | Value at the start and after a reset |
| `lower` | `-inf*unit(u)*{1, 's'}` | `unit(u)*s` | Smallest value of the output |
| `upper` | `inf*unit(u)*{1, 's'}` | `unit(u)*s` | Largest value of the output |

Example: [Control by a computer](#control-by-a-computer)

### `discrete.discrete_transfer_function`

**Transfer function with samples.** Linear filter given by two polynomials in 1/z, where 1/z is a delay by one sample. The output has the unit of the input; a gain can change it.

**Assumptions:** at its instants the block reads the value that the signal has just before. Everything before the first instant is zero.

**Equations:** den(1) y(k) = num(1) u(k) + num(2) u(k - 1) + ... - den(2) y(k - 1) - den(3) y(k - 2) - ...

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T` | `1` | `ms` | Time from one sampling instant to the next |
| `t_start` | `0` | `s` | First sampling instant |
| `num` | `1` |  | Coefficients of u(k), u(k - 1) and so on |
| `den` | `[1, -0.5]` |  | Coefficients of y(k), y(k - 1) and so on |

Example: [Control by a computer](#control-by-a-computer)

### `discrete.sample_and_hold`

**Sample and hold.** Reads a signal at regular moments and keeps the value in between.

**Assumptions:** at its instants the block reads the value that the signal has just before.

**Equations:** y = u(t\_start + k T) from this moment until the next one

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T` | `1` | `ms` | Time from one sampling instant to the next |
| `t_start` | `0` | `s` | First sampling instant |
| `start` | `0*unit(u)` | `unit(u)` | Value before the first instant |

Example: [Control by a computer](#control-by-a-computer)

### `discrete.triggered_sample`

**Sample on demand.** Reads a signal whenever the signal c becomes greater than 0.5, and keeps the value in between.

**Assumptions:** the block reads the value that the signal has at the moment. If the signal jumps together with c, this is the value after the jump.

**Equations:** y = u at the latest moment at which c became true

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `c` | input |  |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `start` | `0*unit(u)` | `unit(u)` | Value before the first moment |

Example: [Samples on demand](#samples-on-demand)

### `discrete.unit_delay`

**Delay by one sample.** Supplies the value that a signal had one sampling instant ago.

**Assumptions:** at its instants the block reads the value that the signal has just before.

**Equations:** y(k) = u(k - 1), where k counts the sampling instants

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T` | `1` | `ms` | Time from one sampling instant to the next |
| `t_start` | `0` | `s` | First sampling instant |
| `start` | `0*unit(u)` | `unit(u)` | Value until the second instant |

Example: [Control by a computer](#control-by-a-computer)

## `foundation.signal.functions`

### `functions.absolute`

**Absolute value.** Removes the sign.

**Assumptions:** none.

**Equations:** y = \|u\|

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

Example: [Functions of signals](#functions-of-signals)

### `functions.angle_of`

**Angle of a point.** Direction of the point (x, y) as seen from the origin.

**Assumptions:** the point is not the origin itself.

**Equations:** a = atan2(y, x), from -pi to pi

| Port | Kind | Domain or unit |
|---|---|---|
| `y` | input | any |
| `x` | input | any |
| `a` | output | `rad` |

Example: [Angle from its sine and cosine](#angle-from-its-sine-and-cosine)

### `functions.cosine_of`

**Cosine of an angle.** Turns an angle into its cosine.

**Assumptions:** none.

**Equations:** y = cos(u)

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

Example: [Angle from its sine and cosine](#angle-from-its-sine-and-cosine)

### `functions.exponential`

**Exponential function.** Raises e to the power of a signal without a unit.

**Assumptions:** none.

**Equations:** y = exp(u)

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

Example: [Functions of signals](#functions-of-signals)

### `functions.larger`

**Larger of two signals.** Passes on the signal that has the larger value.

**Assumptions:** none. Arrays are compared element by element.

**Equations:** y = max(u1, u2)

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `y` | output | any |

Example: [Limits for a signal](#limits-for-a-signal)

### `functions.natural_logarithm`

**Natural logarithm.** Logarithm to base e of a signal without a unit.

**Assumptions:** the signal is positive; a run stops if it is not.

**Equations:** y = ln(u)

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

Example: [Functions of signals](#functions-of-signals)

### `functions.polynomial`

**Polynomial.** Computes a polynomial of a signal without a unit.

**Assumptions:** the coefficients have no unit, the highest power comes first.

**Equations:** y = p(1) u^n + ... + p(n) u + p(n + 1)

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `p` | `[1, 0]` |  | Coefficients, highest power first |

Example: [Functions of signals](#functions-of-signals)

### `functions.power_of`

**Power.** Raises a signal and its unit to a constant power.

**Assumptions:** the signal is not negative, unless the exponent is a whole number.

**Equations:** y = u^exponent

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `exponent` | `2` |  | Exponent |

Example: [Functions of signals](#functions-of-signals)

### `functions.sign_of`

**Sign.** Tells whether a signal is positive, zero or negative.

**Assumptions:** none.

**Equations:** y = 1 if u \> 0, y = -1 if u \< 0, otherwise y = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

Example: [Functions of signals](#functions-of-signals)

### `functions.sine_of`

**Sine of an angle.** Turns an angle into its sine.

**Assumptions:** none.

**Equations:** y = sin(u)

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

Example: [Angle from its sine and cosine](#angle-from-its-sine-and-cosine)

### `functions.smaller`

**Smaller of two signals.** Passes on the signal that has the smaller value.

**Assumptions:** none. Arrays are compared element by element.

**Equations:** y = min(u1, u2)

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `y` | output | any |

Example: [Limits for a signal](#limits-for-a-signal)

### `functions.square_root`

**Square root.** Takes the root of a signal and of its unit.

**Assumptions:** the signal is not negative; a run stops if it is.

**Equations:** y = sqrt(u)

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

Example: [Functions of signals](#functions-of-signals)

## `foundation.signal.logic`

### `logic.and_gate`

**Logical and.** True while both signals are true.

**Assumptions:** a signal counts as true above 0.5.

**Equations:** y = 1 if u1 and u2 are true, otherwise y = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input |  |
| `u2` | input |  |
| `y` | output |  |

Example: [Alarm of a tank](#alarm-of-a-tank)

### `logic.is_between`

**Range check.** Tells whether a signal is in a range. Without values for the limits every value is.

**Assumptions:** the limits belong to the range.

**Equations:** y = 1 if lower \<= u \<= upper, otherwise y = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `lower` | `-inf*unit(u)` | `unit(u)` | Smallest value of the range |
| `upper` | `inf*unit(u)` | `unit(u)` | Largest value of the range |

Example: [Thermostat](#thermostat)

### `logic.is_greater`

**Greater than.** Tells whether the first signal is greater than the second.

**Assumptions:** none. The moment of the change is located exactly.

**Equations:** y = 1 if u1 \> u2, otherwise y = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `y` | output |  |

Example: [Alarm of a tank](#alarm-of-a-tank)

### `logic.is_less`

**Less than.** Tells whether the first signal is less than the second.

**Assumptions:** none. The moment of the change is located exactly.

**Equations:** y = 1 if u1 \< u2, otherwise y = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `y` | output |  |

Example: [Alarm of a tank](#alarm-of-a-tank)

### `logic.latch`

**Memory for one truth value.** Becomes true when s does, and false when r does. If both happen at the same moment, r wins.

**Assumptions:** a signal counts as true above 0.5. Only the moments at which it becomes true matter.

**Equations:** y = 1 from the moment at which s becomes true until r does, otherwise y = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `s` | input |  |
| `r` | input |  |
| `y` | output |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `starts_on` | `false` |  | Whether the output is true at the start |

Example: [Alarm of a tank](#alarm-of-a-tank)

### `logic.not_gate`

**Logical not.** True while the signal is false.

**Assumptions:** a signal counts as true above 0.5.

**Equations:** y = 0 if u is true, otherwise y = 1

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input |  |
| `y` | output |  |

Example: [Alarm of a tank](#alarm-of-a-tank)

### `logic.or_gate`

**Logical or.** True while at least one signal is true.

**Assumptions:** a signal counts as true above 0.5.

**Equations:** y = 1 if u1 or u2 is true, otherwise y = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input |  |
| `u2` | input |  |
| `y` | output |  |

Example: [Alarm of a tank](#alarm-of-a-tank)

### `logic.select_by_condition`

**Selection between two signals.** Passes on the first signal while a control signal is above a threshold, and otherwise the second.

**Assumptions:** the change takes no time.

**Equations:** y = u1 if c \> threshold, otherwise y = u2

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `c` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `threshold` | `0.5*unit(c)` | `unit(c)` | Level of the control signal |

Example: [Choice among sensors](#choice-among-sensors)

### `logic.select_by_number`

**Selection among several signals.** Passes on one of several signals of the same kind. They are joined when they are connected, as in connect(\[a.y, b.y, c.y\], choice.u).

**Assumptions:** k is rounded to a whole number, halves upwards. A run stops if there is no signal with this number.

**Equations:** y = u(k), with k from 1 on

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `k` | input |  |
| `y` | output | any |

Example: [Choice among sensors](#choice-among-sensors)

### `logic.xor_gate`

**Exclusive or.** True while exactly one signal is true.

**Assumptions:** a signal counts as true above 0.5.

**Equations:** y = 1 if one of u1 and u2 is true and the other is not, otherwise y = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input |  |
| `u2` | input |  |
| `y` | output |  |

Example: [Alarm of a tank](#alarm-of-a-tank)

## `foundation.signal.lookup`

### `lookup.scattered_table`

**Table of scattered points.** Reads a value from measured points in any place and order.

**Assumptions:** the plane between the points is divided into triangles, on which the value changes linearly.

**Equations:** y = f(u1, u2), where f goes through the points

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `u1_table` | `[0, 1, 0, 1]` | any | First coordinate of each point |
| `u2_table` | `[0, 0, 1, 1]` | any | Second coordinate of each point |
| `y_table` | `[0, 1, 1, 2]` | any | Value at each point |
| `extrapolation` | `simscape.enum.extrapolation.nearest` |  | Outside the points |

Example: [Tables of measured values](#tables-of-measured-values)

### `lookup.table_1d`

**Table with one coordinate.** Reads a value from measured points, with lines or curves between them.

**Assumptions:** the coordinates rise or fall all the way.

**Equations:** y = f(u), where f goes through the points

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `u_table` | `[0, 1]` | any | Coordinates of the points |
| `y_table` | `[0, 1]` | any | Values at the points |
| `interpolation` | `simscape.enum.interpolation.linear` |  | Between points |
| `extrapolation` | `simscape.enum.extrapolation.nearest` |  | Outside the points |

Example: [Tables of measured values](#tables-of-measured-values)

### `lookup.table_2d`

**Table with two coordinates.** Reads a value from a grid of measured points.

**Assumptions:** the coordinates rise or fall all the way. The rows of y\_table belong to u1\_table and its columns to u2\_table.

**Equations:** y = f(u1, u2), where f goes through the points

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `u1_table` | `[0, 1]` | any | First coordinates |
| `u2_table` | `[0, 1]` | any | Second coordinates |
| `y_table` | `[0, 1; 1, 2]` | any | Values at the points |
| `interpolation` | `simscape.enum.interpolation.linear` |  | Between points |
| `extrapolation` | `simscape.enum.extrapolation.nearest` |  | Outside the points |

Example: [Tables of measured values](#tables-of-measured-values)

### `lookup.table_3d`

**Table with three coordinates.** Reads a value from a grid of measured points in space.

**Assumptions:** the coordinates rise or fall all the way. The dimensions of y\_table belong to u1\_table, u2\_table and u3\_table in this order.

**Equations:** y = f(u1, u2, u3), where f goes through the points

| Port | Kind | Domain or unit |
|---|---|---|
| `u1` | input | any |
| `u2` | input | any |
| `u3` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `u1_table` | `[0, 1]` | any | First coordinates |
| `u2_table` | `[0, 1]` | any | Second coordinates |
| `u3_table` | `[0, 1]` | any | Third coordinates |
| `y_table` | `cat(3, [0, 1; 1, 2], [1, 2; 2, 3])` | any | Values at the points |
| `interpolation` | `simscape.enum.interpolation.linear` |  | Between points |
| `extrapolation` | `simscape.enum.extrapolation.nearest` |  | Outside the points |

Example: [Tables of measured values](#tables-of-measured-values)

## `foundation.signal.nonlinear`

### `nonlinear.dead_zone`

**Dead zone.** Gives zero while a signal is in a range, and outside the distance to it.

**Assumptions:** none.

**Equations:** y = u - lower if u \< lower, y = u - upper if u \> upper, otherwise y = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `lower` | `0*unit(u)` | `unit(u)` | Lower end of the zone |
| `upper` | `0*unit(u)` | `unit(u)` | Upper end of the zone |

Example: [Limits for a signal](#limits-for-a-signal)

### `nonlinear.quantizer`

**Quantiser.** Rounds a signal to whole multiples of an interval.

**Assumptions:** halves are rounded away from zero.

**Equations:** y = interval round(u/interval)

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `interval` | `1*unit(u)` | `unit(u)` | Distance between neighbouring output values |

Example: [Limits for a signal](#limits-for-a-signal)

### `nonlinear.rate_limiter`

**Rate limiter.** Follows a signal, but changes no faster than allowed.

**Assumptions:** also slow changes arrive with a short lag T, because the output is a filter whose speed is limited. It starts at the value of the signal.

**Equations:** dy/dt = (u - y)/T, but at most rise and at least -fall

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `rise` | `inf*unit(u)/{1, 's'}` | `unit(u)/s` | Fastest rise |
| `fall` | `inf*unit(u)/{1, 's'}` | `unit(u)/s` | Fastest fall, as a positive number |
| `T` | `1` | `ms` | Lag for slow changes |

Example: [Limits for a signal](#limits-for-a-signal)

### `nonlinear.relay`

**Relay with hysteresis.** Switches on when a signal reaches one level and off when it falls to a lower one. Between them it stays as it is.

**Assumptions:** switching takes no time. A signal between the levels at the start finds the relay off.

**Equations:** y = on\_value from the moment at which u rises to on\_level until it falls to off\_level, otherwise y = off\_value

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `on_level` | `1*unit(u)` | `unit(u)` | Level that switches on |
| `off_level` | `0*unit(u)` | `unit(u)` | Level that switches off |
| `off_value` | `0*unit(on_value)` | `unit(on_value)` | Output when off |
| `on_value` | `1` | any | Output when on; its unit is that of the output |

Example: [Thermostat](#thermostat)

### `nonlinear.saturation`

**Saturation.** Limits a signal to a range. Without values for the limits it changes nothing.

**Assumptions:** none.

**Equations:** y = lower if u \< lower, y = upper if u \> upper, otherwise y = u

| Port | Kind | Domain or unit |
|---|---|---|
| `u` | input | any |
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `lower` | `-inf*unit(u)` | `unit(u)` | Smallest value of the output |
| `upper` | `inf*unit(u)` | `unit(u)` | Largest value of the output |

Example: [Limits for a signal](#limits-for-a-signal)

## `foundation.signal.periodic_operators`

### `periodic_operators.RMS`

**Effective value.** Root of the mean square of a signal over the latest period.

**Assumptions:** the signal repeats with the frequency f0. The first period counts what came before the start as zero.

**Equations:** O = sqrt(f0 A), where A is the integral of I^2 over the latest period 1/f0

| Port | Kind | Domain or unit |
|---|---|---|
| `I` | input | any |
| `O` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `f0` | `50` | `Hz` | Frequency with which the signal repeats |

Example: [Mean and effective value](#mean-and-effective-value)

### `periodic_operators.average`

**Mean value.** Mean of a signal over the latest period.

**Assumptions:** the signal repeats with the frequency f0. The first period counts what came before the start as zero.

**Equations:** O = f0 A, where A is the integral of I over the latest period 1/f0

| Port | Kind | Domain or unit |
|---|---|---|
| `I` | input | any |
| `O` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `f0` | `50` | `Hz` | Frequency with which the signal repeats |

Example: [Mean and effective value](#mean-and-effective-value)

## `foundation.signal.sources`

### `sources.clock`

**Time.** Supplies the time since a chosen moment.

**Assumptions:** none.

**Equations:** y = time - t\_start

| Port | Kind | Domain or unit |
|---|---|---|
| `y` | output | `s` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `t_start` | `0` | `s` | Moment that counts as zero |

Example: [Sum of several waveforms](#sum-of-several-waveforms)

### `sources.constant`

**Constant signal.** Supplies one value during the whole run.

**Assumptions:** none.

**Equations:** y = c

| Port | Kind | Domain or unit |
|---|---|---|
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `c` | `1` | any | Value; its unit is that of the signal |

Example: [Angle from its sine and cosine](#angle-from-its-sine-and-cosine)

### `sources.normal_noise`

**Normally distributed noise.** Supplies a new random value at every sampling instant and holds it until the next. Runs with the same seed give the same values.

**Assumptions:** the values are independent and normally distributed.

**Equations:** y = average + deviation sqrt(-2 log(a)) cos(2 pi b), where a and b are random numbers between 0 and 1 (Box and Muller, Annals of Mathematical Statistics 29, 610, 1958)

| Port | Kind | Domain or unit |
|---|---|---|
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T` | `1` | `ms` | Time from one sampling instant to the next |
| `t_start` | `0` | `s` | First sampling instant |
| `seed` | `1` |  | Whole number that selects the sequence |
| `deviation` | `1` | any | Standard deviation; its unit is that of the signal |
| `average` | `0*unit(deviation)` | `unit(deviation)` | Mean value |

Example: [Noisy measurement](#noisy-measurement)

### `sources.pulse_train`

**Rectangular pulses.** Switches between two values, over and over. Every edge is located exactly, also if a step of the solver would be longer than a pulse.

**Assumptions:** the edges take no time.

**Equations:** y = high from t\_delay + k t\_period on for the time t\_width, with k = 0, 1, 2 and so on, otherwise y = low

| Port | Kind | Domain or unit |
|---|---|---|
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `high` | `1` | any | Value during a pulse; its unit is that of the signal |
| `low` | `0*unit(high)` | `unit(high)` | Value between pulses |
| `t_delay` | `0` | `s` | Time of the first pulse |
| `t_width` | `0.5` | `s` | Duration of a pulse |
| `t_period` | `1` | `s` | Time from one pulse to the next |

Example: [Samples on demand](#samples-on-demand)

### `sources.ramp`

**Ramp.** Rises or falls evenly between two moments and is constant otherwise.

**Assumptions:** none.

**Equations:** y = start + slope (t - t\_start), where t is the time, but at least t\_start and at most t\_stop

| Port | Kind | Domain or unit |
|---|---|---|
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `slope` | `1` | any | Change per time |
| `start` | `0*unit(slope)*{1, 's'}` | `unit(slope)*s` | Value before the ramp |
| `t_start` | `0` | `s` | Time at which the ramp begins |
| `t_stop` | `inf` | `s` | Time at which the ramp ends |

Example: [Samples on demand](#samples-on-demand)

### `sources.sine`

**Sine wave.** Oscillates around a constant value.

**Assumptions:** none.

**Equations:** y = offset + amp sin(2 pi frequency time + shift)

| Port | Kind | Domain or unit |
|---|---|---|
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `amp` | `1` | any | Amplitude; its unit is that of the signal |
| `offset` | `0*unit(amp)` | `unit(amp)` | Mean value |
| `frequency` | `1` | `Hz` | Frequency |
| `shift` | `0` | `rad` | Phase at time zero |

Example: [Mean and effective value](#mean-and-effective-value)

### `sources.step`

**Step.** Changes from one value to another at one moment.

**Assumptions:** the change takes no time.

**Equations:** y = before while time \< t\_step, then y = after

| Port | Kind | Domain or unit |
|---|---|---|
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `after` | `1` | any | Value from the step on; its unit is that of the signal |
| `before` | `0*unit(after)` | `unit(after)` | Value before the step |
| `t_step` | `1` | `s` | Time of the step |

Example: [Choice among sensors](#choice-among-sensors)

### `sources.time_table`

**Table over time.** Reads the signal from points in time, with lines or curves between them. A step of the solver ends at every point, so that a short peak after a long rest is not missed.

**Assumptions:** the times rise all the way.

**Equations:** y = f(time), where f goes through the points. With repeats = true, the time starts again at the first point after the last one.

| Port | Kind | Domain or unit |
|---|---|---|
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `t_table` | `[0, 1]` | `s` | Times |
| `interpolation` | `simscape.enum.interpolation.linear` |  | Between points |
| `extrapolation` | `simscape.enum.extrapolation.nearest` |  | Outside the points |
| `repeats` | `false` |  | Whether it starts again after the last point |
| `y_table` | `[0, 1]` | any | Values; their unit is that of the signal |

Example: [Sum of several waveforms](#sum-of-several-waveforms)

### `sources.uniform_noise`

**Evenly distributed noise.** Supplies a new random value at every sampling instant and holds it until the next. Runs with the same seed give the same values.

**Assumptions:** the values are independent and evenly distributed.

**Equations:** y = lower + (upper - lower) d, where d is a random number between 0 and 1

| Port | Kind | Domain or unit |
|---|---|---|
| `y` | output | any |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `T` | `1` | `ms` | Time from one sampling instant to the next |
| `t_start` | `0` | `s` | First sampling instant |
| `seed` | `1` |  | Whole number that selects the sequence |
| `upper` | `1` | any | Largest value; its unit is that of the signal |
| `lower` | `-upper` | `unit(upper)` | Smallest value |

Example: [Noisy measurement](#noisy-measurement)

## Examples

### Angle from its sine and cosine

```scape
import foundation.signal.functions.*;
import foundation.signal.sources.constant;

component angle_from_parts
% Angle from its sine and cosine
% Two sensors at right angles measure the sine and the cosine of an angle.
% Their quotient gives it back in all four quarters.
  components
    turn = constant(c = {150, 'deg'});
    sine = sine_of;
    cosine = cosine_of;
    angle = angle_of;
  end
  connections
    connect(turn.y, sine.u, cosine.u);
    connect(sine.y, angle.y);
    connect(cosine.y, angle.x);
  end
end
```

After 1 s, `angle.a` is 150.0 deg and `sine.y` is 0.500.

### Functions of signals

```scape
import foundation.signal.functions.*;
import foundation.signal.sources.constant;

component calculations
% Functions of signals
% Several calculations with the numbers -2 and 9, two of which undo each
% other.
  components
    a = constant(c = {-2, 'V'});
    b = constant(c = 9);
    size = absolute;
    direction = sign_of;
    root = square_root;
    cube = power_of(exponent = 3);
    logarithm = natural_logarithm;
    again = exponential;
    curve = polynomial(p = [2, 1, 1]);
  end
  connections
    connect(a.y, size.u, direction.u, cube.u);
    connect(b.y, root.u, logarithm.u, curve.u);
    connect(logarithm.y, again.u);
  end
end
```

After 1 s, `size.y` is 2.000 V and `direction.y` is -1 and `root.y` is 3.000 and `cube.y` is -8.00 V^3 and `again.y` is 9.000 and `curve.y` is 172.0.

### Choice among sensors

```scape
import foundation.signal.logic.*;
import foundation.signal.sources.*;

component choice_of_sensor
% Choice among sensors
% A number selects one of three sensors. After 2 s a spare one takes over.
  components
    first = constant(c = {19, 'K'});
    second = constant(c = {21, 'K'});
    third = constant(c = {25, 'K'});
    number = constant(c = 2);
    chosen = select_by_number;
    spare = constant(c = {20, 'K'});
    failure = step(t_step = {2, 's'});
    used = select_by_condition;
  end
  connections
    connect([first.y, second.y, third.y], chosen.u);
    connect(number.y, chosen.k);
    connect(spare.y, used.u1);
    connect(chosen.y, used.u2);
    connect(failure.y, used.c);
  end
end
```

After 3 s, `chosen.y` is 21.0 K and `used.y` is 20.0 K.

### Conveyor belt

```scape
import foundation.signal.delays.*;
import foundation.signal.sources.*;

component conveyor_belt
% Conveyor belt
% What falls onto a belt arrives 2 s later. A second belt gets slower, and its
% delay grows by 0.5 s in each second.
  components
    falls = ramp(slope = {1, 'kg/s^2'});
    arrives = transport_delay(t_delay = {2, 's'});
    needed = ramp(slope = 0.5, start = {1, 's'});
    late = variable_delay(t_max = {10, 's'});
  end
  connections
    connect(falls.y, arrives.u, late.u);
    connect(needed.y, late.d);
  end
end
```

After 5 s, `arrives.y` is 3.00 kg/s and `late.y` is 1.50 kg/s.

### Mean and effective value

```scape
import foundation.signal.periodic_operators.*;
import foundation.signal.sources.sine;

component effective_value
% Mean and effective value
% A direct voltage of 3 V with an alternating one of 10 V on top. The
% effective value is the root of 3^2 + 10^2/2.
  components
    wave = sine(amp = {10, 'V'}, offset = {3, 'V'}, frequency = {50, 'Hz'});
    effective = RMS(f0 = {50, 'Hz'});
    mean = average(f0 = {50, 'Hz'});
  end
  connections
    connect(wave.y, effective.I, mean.I);
  end
end
```

After 60 ms, `effective.O` is 7.681 V and `mean.O` is 3.000 V.

### Limits for a signal

```scape
import foundation.signal.functions.*;
import foundation.signal.nonlinear.*;
import foundation.signal.sources.ramp;

component limited_signals
% Limits for a signal
% A ramp reaches 3 V after 3 s. Blocks cut it off, round it, slow it down, or
% react only beyond a threshold.
  components
    rise = ramp(slope = {1, 'V/s'});
    cut = saturation(lower = {-2, 'V'}, upper = {2, 'V'});
    beyond = dead_zone(lower = {-2, 'V'}, upper = {2, 'V'});
    rounded = quantizer(interval = {0.8, 'V'});
    slow = rate_limiter(rise = {0.5, 'V/s'}, T = {0.1, 'ms'});
    lower = smaller;
    upper = larger;
  end
  connections
    connect(rise.y, cut.u, beyond.u, rounded.u, slow.u);
    connect(rise.y, lower.u1, upper.u1);
    connect(cut.y, lower.u2, upper.u2);
  end
end
```

After 3 s, `cut.y` is 2.00 V and `beyond.y` is 1.00 V and `rounded.y` is 3.2 V and `slow.y` is 1.50 V and `lower.y` is 2.00 V and `upper.y` is 3.00 V.

### Linear systems

```scape
import foundation.signal.continuous.*;
import foundation.signal.sources.*;

component linear_systems
% Linear systems
% The same lag as a transfer function and as a state-space system, a signal
% and its integral, and the rate of change of a ramp.
  components
    input = constant(c = {1, 'V'});
    by_function = transfer_function(num = 1, den = [1, 1]);
    by_states = state_space(A = -1, B = 1, C = 1);
    area = integrator;
    way = ramp(slope = {3, 'm/s'});
    rate = filtered_derivative(T = {1, 'ms'});
  end
  connections
    connect(input.y, by_function.u, by_states.u, area.u);
    connect(way.y, rate.u);
  end
end
```

After 2 s, `by_function.y` is 0.8647 V and `by_states.y` is 0.8647 V and `area.y` is 2.000 V*s and `rate.y` is 3.000 m/s.

### Tables of measured values

```scape
import foundation.signal.lookup.*;
import foundation.signal.sources.constant;

component measured_tables
% Tables of measured values
% Values between measured points with one, two and three coordinates, and from
% points that form no grid.
  components
    flow = constant(c = {1.5, 'l/s'});
    speed = constant(c = {150, 'rad/s'});
    share = constant(c = 0.5);
    half = constant(c = 0.8);
    curve = table_1d(u_table = {[0, 1, 2], 'l/s'}, y_table = {[0, 10, 20], 'kPa'});
    map = table_2d(u1_table = {[0, 1, 2], 'l/s'}, u2_table = {[100, 200], 'rad/s'}, y_table = [0, 0; 0.4, 0.6; 0.5, 0.7]);
    volume = table_3d;
    cloud = scattered_table(y_table = {[0, 1, 1, 2], 'K'});
  end
  connections
    connect(flow.y, curve.u, map.u1);
    connect(speed.y, map.u2);
    connect(share.y, volume.u1, volume.u2, volume.u3, cloud.u1);
    connect(half.y, cloud.u2);
  end
end
```

After 1 s, `curve.y` is 15.0 kPa and `map.y` is 0.550 and `volume.y` is 1.500 and `cloud.y` is 1.300 K.

### Noisy measurement

```scape
import foundation.signal.arithmetic.weighted_sum;
import foundation.signal.continuous.first_order;
import foundation.signal.sources.*;

component noisy_measurement
% Noisy measurement
% Two kinds of noise on a voltage of 5 V. A slow filter brings back the
% voltage. The seeds make every run the same.
  components
    truth = constant(c = {5, 'V'});
    even = uniform_noise(T = {10, 'ms'}, upper = {0.5, 'V'}, seed = 3);
    normal = normal_noise(T = {10, 'ms'}, deviation = {0.2, 'V'}, seed = 4);
    measured = weighted_sum;
    filtered = first_order(T = {2, 's'});
  end
  connections
    connect([truth.y, even.y, normal.y], measured.u);
    connect(measured.y, filtered.u);
  end
end
```

After 20 s, `filtered.y` is 5.0 V.

### Control of a position

```scape
import foundation.signal.arithmetic.subtract;
import foundation.signal.continuous.*;
import foundation.signal.sources.constant;

component position_control
% Control of a position
% A PID controller moves a mass on a spring. The spring alone would give 1 mm
% for each newton.
  components
    wanted = constant(c = {5, 'mm'});
    error = subtract;
    control = pid_controller(Kp = {4, 'N/mm'}, Ti = {0.5, 's'}, Td = {0.1, 's'}, Tf = {5, 'ms'});
    mass = second_order(K = {1, 'mm/N'}, w0 = {10, 'rad/s'}, zeta = 0.1);
  end
  connections
    connect(wanted.y, error.u1);
    connect(mass.y, error.u2);
    connect(error.y, control.u);
    connect(control.y, mass.u);
  end
end
```

After 10 s, `mass.y` is 5.00 mm and `control.y` is 5.00 N.

### Power, resistance and conductance

```scape
import foundation.signal.arithmetic.*;
import foundation.signal.sources.constant;

component power_from_current
% Power, resistance and conductance
% A voltage of 12 V becomes a current in a gain of 0.5 A/V. The product of
% both is a power and their quotient a resistance. A second current is added.
  components
    voltage = constant(c = {12, 'V'});
    conductance = gain(K = {0.5, 'A/V'});
    power = multiply;
    resistance = divide;
    more = constant(c = {250, 'mA'});
    total = add;
  end
  connections
    connect(voltage.y, conductance.u, power.u1, resistance.u1);
    connect(conductance.y, power.u2, resistance.u2, total.u1);
    connect(more.y, total.u2);
  end
end
```

After 1 s, `power.y` is 72.0 W and `resistance.y` is 2.00 Ohm and `total.y` is 6.25 A.

### Control by a computer

```scape
import foundation.signal.arithmetic.*;
import foundation.signal.continuous.first_order;
import foundation.signal.discrete.*;
import foundation.signal.sources.constant;

component sampled_control
% Control by a computer
% A controller that acts every 10 ms. It holds the measured value, filters the
% error and adds it up. The plant itself changes all the time.
  components
    wanted = constant(c = {1, 'V'});
    measured = sample_and_hold(T = {10, 'ms'});
    error = subtract;
    filtered = discrete_transfer_function(T = {10, 'ms'}, num = 0.5, den = [1, -0.5]);
    sum = discrete_integrator(T = {10, 'ms'});
    strength = gain(K = {2, '1/s'});
    plant = first_order(T = {0.2, 's'});
    before = unit_delay(T = {10, 'ms'});
  end
  connections
    connect(wanted.y, error.u1);
    connect(measured.y, error.u2);
    connect(error.y, filtered.u);
    connect(filtered.y, sum.u);
    connect(sum.y, strength.u);
    connect(strength.y, plant.u);
    connect(plant.y, measured.u, before.u);
  end
end
```

After 5 s, `plant.y` is 1.000 V and `before.y` is 1.000 V.

### Samples on demand

```scape
import foundation.signal.discrete.*;
import foundation.signal.sources.*;

component samples_on_demand
% Samples on demand
% A pulse every 0.4 s, the first after 0.2 s, takes a value of a ramp. A
% counter knows how many there were.
  components
    way = ramp(slope = {1, 'm/s'});
    trigger = pulse_train(t_delay = {0.2, 's'}, t_width = {0.05, 's'}, t_period = {0.4, 's'});
    latest = triggered_sample;
    count = counter;
  end
  connections
    connect(way.y, latest.u);
    connect(trigger.y, latest.c, count.u);
  end
end
```

After 1.5 s, `latest.y` is 1.40 m and `count.y` is 4.

### Control of a speed

```scape
import foundation.signal.arithmetic.subtract;
import foundation.signal.continuous.*;
import foundation.signal.sources.step;

component speed_control
% Control of a speed
% A PI controller sets the voltage of a drive, which follows like a first-
% order lag. The controller reaches its limit, but does not wind up.
  components
    wanted = step(after = {100, 'rad/s'}, t_step = {1, 's'});
    error = subtract;
    control = pi_controller(Kp = {0.4, 'V*s/rad'}, Ti = {0.3, 's'}, lower = {0, 'V'}, upper = {24, 'V'});
    drive = first_order(K = {10, 'rad/s/V'}, T = {0.5, 's'});
  end
  connections
    connect(wanted.y, error.u1);
    connect(drive.y, error.u2);
    connect(error.y, control.u);
    connect(control.y, drive.u);
  end
end
```

After 6 s, `drive.y` is 100.0 rad/s and `control.y` is 10.00 V.

### Alarm of a tank

```scape
import foundation.signal.discrete.counter;
import foundation.signal.logic.*;
import foundation.signal.sources.*;

component tank_alarm
% Alarm of a tank
% The alarm starts when the level rises above 2 m while the pump runs, and
% stays until somebody presses the button at 5 s. Other blocks report normal
% and unusual states.
  components
    level = ramp(slope = {0.5, 'm/s'});
    limit = constant(c = {2, 'm'});
    pump = constant(c = 1);
    button = step(t_step = {5, 's'});
    full = is_greater;
    low = is_less;
    danger = and_gate;
    either = or_gate;
    unusual = xor_gate;
    idle = not_gate;
    alarm = latch;
    times = counter;
  end
  connections
    connect(level.y, full.u1, low.u1);
    connect(limit.y, full.u2, low.u2);
    connect(full.y, danger.u1, either.u1, unusual.u1);
    connect(pump.y, danger.u2, either.u2, unusual.u2, idle.u);
    connect(danger.y, alarm.s);
    connect(button.y, alarm.r);
    connect(alarm.y, times.u);
  end
end
```

After 6 s, `alarm.y` is 0 and `full.y` is 1 and `idle.y` is 0 and `unusual.y` is 0 and `either.y` is 1 and `low.y` is 0 and `times.y` is 1.

### Thermostat

```scape
import foundation.signal.arithmetic.subtract;
import foundation.signal.continuous.first_order;
import foundation.signal.logic.is_between;
import foundation.signal.nonlinear.relay;
import foundation.signal.sources.constant;

component thermostat
% Thermostat
% The heating switches on when the room is 1 K too cold and off when it is 1 K
% too warm. In between nothing changes, so that it does not switch all the
% time.
  components
    wanted = constant(c = {20, 'K'});
    error = subtract;
    heating = relay(on_level = {1, 'K'}, off_level = {-1, 'K'}, on_value = {2, 'kW'});
    room = first_order(K = {20, 'K/kW'}, T = {10, 'min'});
    comfortable = is_between(lower = {18.9, 'K'}, upper = {21.1, 'K'});
  end
  connections
    connect(wanted.y, error.u1);
    connect(room.y, error.u2);
    connect(error.y, heating.u);
    connect(heating.y, room.u);
    connect(room.y, comfortable.u);
  end
end
```

After 60 min, `comfortable.y` is 1.

### Sum of several waveforms

```scape
import foundation.signal.arithmetic.weighted_sum;
import foundation.signal.sources.*;

component waveforms
% Sum of several waveforms
% A sine wave, pulses, a ramp and points of a table are added with weights: 2
% V + 1 V + 1.125 V - 0.5 V.
  components
    wave = sine(amp = {2, 'V'});
    pulses = pulse_train(high = {1, 'V'});
    rise = ramp(slope = {0.5, 'V/s'});
    points = time_table(t_table = {[0, 2, 3], 's'}, y_table = {[0, 0, 2], 'V'});
    total = weighted_sum(w = [1, 1, 1, -1]);
    since = clock(t_start = {1, 's'});
  end
  connections
    connect([wave.y, pulses.y, rise.y, points.y], total.u);
  end
end
```

After 2.25 s, `total.y` is 3.625 V and `since.y` is 1.25 s.
