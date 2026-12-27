<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Electrical parts

Networks of voltages and currents, with one conductor or three phases, and the converters that join them to moving machines.

- The current is positive if it enters at the first port: `p`, `p1` or `R`. The voltage is that of the first port relative to the second. Their product is therefore the power that flows *into* the part, and it is negative for a source that supplies.
- A current source drives its current from `p` to `n` *through itself*, so the current enters the rest of the circuit at `n`.
- A value that makes no physical sense is an error. The message has the name of the parameter and the valid range.
- Every separate circuit needs a reference.
- Parts with sudden changes exist in two forms. The first changes at an event, whose time is found exactly. The other, whose name begins with `smooth_`, changes gradually and has no events. The smooth form of `diode` is `exponential_diode`.
- A signal that changes a capacitance or an inductance does work on the field. A signal carries no energy, so in energy accounts this work appears as a loss or a gain of the part.

A copy of a file of the library works in a project of your own and can be changed there.

## `foundation.electrical`

### `electrical`

**Electrical.** Voltage drives current. Connected terminals share one potential, and the currents into a junction add up to zero.

| Variable | Kind | Unit |
|---|---|---|
| `v` | potential | `V` |
| `i` | flow | `A` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `Temperature` | `300.15` | `K` | Device temperature |
| `GMIN` | `1e-12` | `1/Ohm` | Smallest conductance of a junction |

### `three_phase`

**Three-phase electrical.** One connection carries three conductors. Each phase has a potential of its own, and in each phase the currents into a junction add up to zero. The phases are numbered 1, 2 and 3 in both arrays.

| Variable | Kind | Unit |
|---|---|---|
| `V` | potential | `V` |
| `I` | flow | `A` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `Temperature` | `300.15` | `K` | Device temperature |
| `GMIN` | `1e-12` | `1/Ohm` | Smallest conductance of a junction |

## `foundation.electrical.couplers`

### `couplers.split_capacitor`

**Capacitor that splits a network.** A capacitor from a junction to the ground. It separates the parts of a network at its two ports: what one side does reaches the other a time \`delay\_time\` later, so that both can be computed separately, each with its own steps.

**Assumptions:** it is a line in which waves travel, so that it also has a small inductance 4\*delay\_time^2/c between its ports. That is the error of this coupler. It grows with the square of \`delay\_time\`, never adds energy, and shows as \`gap\`, the difference between the voltage of one port now and that of the other a time \`delay\_time\` ago. Without the error, both would be equal. If it exceeds \`limit\`, the run stops.

**Equations:** v1 - z\*i1 = s1 and delay\_time\*der(s1) = v2(t - delay\_time) + z\*i2(t - delay\_time) - s1, and the same with 1 and 2 exchanged, where z = 2\*delay\_time/c. The lag of s1 is half of the way of a wave, and smooths jumps so that they do not go to and fro.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `c` | `1` | `uF` | Capacitance |
| `delay_time` | `1` | `us` | Time after which one side feels the other |
| `limit` | `inf` | `V` | Largest error that is permitted |
| `v_start` | `0` | `V` | Voltage at the start |

Example: [A supply and a load that can be computed apart](#a-supply-and-a-load-that-can-be-computed-apart)

### `couplers.split_inductor`

**Inductor that splits a network.** An inductor between two parts of a network. It separates the parts of a network on its two sides: what one side does reaches the other a time \`delay\_time\` later, so that both can be computed separately, each with its own steps.

**Assumptions:** it is a line in which waves travel, so that it also has a small capacitance 4\*delay\_time^2/l to the ground. That is the error of this coupler. It grows with the square of \`delay\_time\`, never adds energy, and shows as \`gap\`, the current that is on its way: without the error, what enters at one end would leave at the other at once. If it exceeds \`limit\`, the run stops.

**Equations:** v1 - z\*i1 = s1 and delay\_time\*der(s1) = v2(t - delay\_time) + z\*i2(t - delay\_time) - s1, and the same with 1 and 2 exchanged, where z = l/(2\*delay\_time). The lag of s1 is half of the way of a wave, and smooths jumps so that they do not go to and fro.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `l` | `1` | `mH` | Inductance |
| `delay_time` | `1` | `us` | Time after which one side feels the other |
| `limit` | `inf` | `A` | Largest error that is permitted |
| `v_start` | `0` | `V` | Voltage above the ground at the start |
| `i_start` | `0` | `A` | Current from p to n at the start |

Example: [A supply and a load that can be computed apart](#a-supply-and-a-load-that-can-be-computed-apart)

### `couplers.wave_line`

**Line in which waves travel.** A line between two parts of a network, with the ground as its return. A wave that enters at one end arrives at the other a time sqrt(l\*c) later. Until then, neither end knows what happens at the other, so that the parts on both sides can be computed separately, each with its own steps.

**Assumptions:** inductance and capacitance are spread evenly. One half of the resistance is at each end. Voltages are those above the ground.

**Equations:** with z = sqrt(l/c) and the inner voltage u = v - r/2\*i at each end, u1(t) - z\*i1(t) = u2(t - delay) + z\*i2(t - delay), and the same with 1 and 2 exchanged.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `l` | `1` | `mH` | Inductance of the whole line |
| `c` | `1` | `uF` | Capacitance of the whole line |
| `r` | `0` | `Ohm` | Resistance of the whole line |
| `v_start` | `0` | `V` | Voltage of the line at the start |
| `i_start` | `0` | `A` | Current from p to n at the start |

Example: [A supply and a load that can be computed apart](#a-supply-and-a-load-that-can-be-computed-apart)

## `foundation.electrical.elements`

### `elements.band_limited_op_amp`

**Operational amplifier with finite gain, bandwidth and output limits.** The output follows the amplified input with a lag of first order. At a limit it stops, and it leaves the limit as soon as the input asks for less. The moments at which this happens are located exactly.

**Assumptions:** one dominant pole. The output is measured against the reference. The supply is not part of the circuit, so the amplifier may bring in energy.

**Equations:** v = R\_in i\_in, v\_out = x + R\_out i, and between the limits dx/dt = 2 pi bandwidth (gain v - x).

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `out` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `gain` | `1e5` |  | Gain for constant voltages |
| `R_in` | `1` | `MOhm` | Resistance between the inputs |
| `R_out` | `100` | `Ohm` | Resistance of the output |
| `bandwidth` | `10` | `Hz` | Frequency at which the open gain has dropped by 3 dB |
| `v_min` | `-15` | `V` | Lowest voltage before the output resistance |
| `v_max` | `15` | `V` | Highest voltage before the output resistance |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `stuck` | | | The output keeps one voltage, whatever the inputs do |
| `stuck.voltage` | `v_max` | `V` | Voltage before the output resistance |
| `dead` | | | It has no supply. The output only loads the circuit, by no more than the leakage. |
| `dead.leakage` | `1e-9` | `1/Ohm` | What still conducts |

Example: [Three amplifiers with a gain of ten](#three-amplifiers-with-a-gain-of-ten)

### `elements.capacitor`

**Capacitor.** Stores charge between two plates. A resistance in series and a conductance in parallel stand for the losses of a real part.

**Assumptions:** the capacitance is constant. The conductance bridges the plates only, not the series resistance.

**Equations:** i = c dvc/dt + g vc and v = vc + r i. The energy is c vc^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `c` | `1` | `uF` | Capacitance |
| `r` | `0` | `Ohm` | Series resistance |
| `g` | `0` | `1/Ohm` | Parallel conductance |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `open` | | | A connection inside is interrupted. The plates keep their charge, apart from what flows through g and the interruption. |
| `open.resistance` | `max({1e6, 'Ohm'}, 1000*r)` | `Ohm` | What is left of the way through it |
| `shorted` | | | The plates touch, and their energy becomes heat at once |
| `shorted.resistance` | `1` | `mOhm` | Resistance of the short circuit |
| `dried` | | | The electrolyte dries out. The voltage of the plates stays, and the energy of the lost part counts as lost. |
| `dried.share` | `0.5` |  | Capacitance that is left, as a share |
| `dried.added` | `0.1` | `Ohm` | Growth of the series resistance |

Example: [Filter for a pulsed supply](#filter-for-a-pulsed-supply)

### `elements.controlled_switch`

**Switch controlled by a signal.** Closed while the signal vT is above the threshold. The moment of the change is located exactly, and the resistance changes at once.

**Assumptions:** a closed switch keeps a small resistance and an open one a small conductance, so that no part of the circuit loses its connection.

**Equations:** v = R\_closed i while vT \> threshold, otherwise i = G\_open v.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `vT` | input | `V` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `R_closed` | `0.01` | `Ohm` | Resistance when closed |
| `G_open` | `1e-8` | `1/Ohm` | Conductance when open |
| `threshold` | `0.5` | `V` | Level of the signal above which it is closed |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `stuck_open` | | | It does not close any more |
| `stuck_closed` | | | It does not open any more |
| `worn` | | | The contacts are burnt. The resistance does not depend on the current. |
| `worn.factor` | `10` |  | Resistance of the closed switch relative to that before |

Example: [Lamps behind switches](#lamps-behind-switches)

### `elements.diode`

**Diode, piecewise linear.** Conducts above the forward voltage and almost blocks below it. The moment of the change is located exactly. The current does not jump.

**Assumptions:** no charge is stored and there is no reverse breakdown. For a characteristic without corners use exponential\_diode.

**Equations:** i = G\_off v up to v = Vf, and beyond that i = G\_off Vf + (v - Vf)/R\_on.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `Vf` | `0.6` | `V` | Forward voltage |
| `R_on` | `0.3` | `Ohm` | Resistance when conducting |
| `G_off` | `1e-8` | `1/Ohm` | Conductance when blocking |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `open` | | | It never conducts |
| `open.leakage` | `1e-9` | `1/Ohm` | What still conducts |
| `shorted` | | | It conducts in both directions |
| `shorted.resistance` | `1` | `mOhm` | Resistance of the short circuit |

Example: [Lamp behind a diode](#lamp-behind-a-diode)

### `elements.exponential_diode`

**Diode, exponential.** A p-n junction with a series resistance. The characteristic has no corners, so it is the smooth form of diode.

**Assumptions:** the junction has the temperature of the electrical network and stores no charge. There is no reverse breakdown. Above 80 thermal voltages, where the series resistance decides, the exponential goes on as a straight line, so that numbers stay finite.

**Equations:** i = I\_s (exp(v\_j/(n\_e v\_t)) - 1) + GMIN v\_j, v = v\_j + R\_s i and v\_t = k T/q (Shockley, Bell System Technical Journal 28, 1949).

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `I_s` | `1e-14` | `A` | Saturation current |
| `n_e` | `1` |  | Emission coefficient |
| `R_s` | `0.1` | `Ohm` | Series resistance |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `open` | | | It never conducts |
| `open.leakage` | `1e-9` | `1/Ohm` | What still conducts |
| `shorted` | | | It conducts in both directions, with R\_s in series |
| `shorted.resistance` | `1` | `mOhm` | Resistance of the short circuit |

Example: [Lamps behind switches](#lamps-behind-switches)

### `elements.gyrator`

**Gyrator.** The voltage on one side sets the current on the other. A capacitor on one side therefore looks like an inductor from the other side.

**Assumptions:** no losses.

**Equations:** i1 = g v2 and i2 = -g v1

| Port | Kind | Domain or unit |
|---|---|---|
| `p1` | node | `foundation.electrical.electrical` |
| `n1` | node | `foundation.electrical.electrical` |
| `p2` | node | `foundation.electrical.electrical` |
| `n2` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `g` | `1` | `1/Ohm` | Gyration conductance |

Example: [Three ways to couple circuits](#three-ways-to-couple-circuits)

### `elements.ideal_transformer`

**Ideal transformer.** Changes voltage and current in opposite proportion, so that the power that enters one side leaves the other.

**Assumptions:** no losses, no leakage and no magnetising current. For this reason it transforms constant voltages too, unlike a real transformer.

**Equations:** v1 = n v2 and i2 = -n i1

| Port | Kind | Domain or unit |
|---|---|---|
| `p1` | node | `foundation.electrical.electrical` |
| `n1` | node | `foundation.electrical.electrical` |
| `p2` | node | `foundation.electrical.electrical` |
| `n2` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `n` | `1` |  | Turns of the first winding for each turn of the second |

Example: [Three ways to couple circuits](#three-ways-to-couple-circuits)

### `elements.inductor`

**Inductor.** Stores energy in a magnetic field. A resistance in series and a conductance in parallel stand for the losses of a real part.

**Assumptions:** the inductance is constant. The conductance bridges the whole winding with its resistance.

**Equations:** v = l di\_L/dt + r i\_L and i = i\_L + g v. The energy is l i\_L^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `l` | `1` | `mH` | Inductance |
| `r` | `0` | `Ohm` | Series resistance |
| `g` | `0` | `1/Ohm` | Parallel conductance |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `open` | | | The winding is interrupted. Its energy ends in the interruption, which has no arc. |
| `open.resistance` | `max({1e6, 'Ohm'}, 1000*r)` | `Ohm` | What is left of the way through it |
| `shorted` | | | Some turns touch each other. Their own current, which holds the field for a moment, is neglected; the energy of the lost field counts as lost. |
| `shorted.share` | `0.1` |  | Share of the turns that is bridged |

Example: [Filter for a pulsed supply](#filter-for-a-pulsed-supply)

### `elements.mutual_inductor`

**Mutual inductor.** Two windings whose magnetic fields partly pass through each other. Current entering at p1 and current entering at p2 magnetise in the same direction if the coupling is positive.

**Assumptions:** no losses and no saturation. Windings with perfect coupling have dependent currents; use ideal\_transformer for them.

**Equations:** v1 = l1 di1/dt + M di2/dt, v2 = M di1/dt + l2 di2/dt and M = k sqrt(l1 l2). The energy is l1 i1^2 / 2 + l2 i2^2 / 2 + M i1 i2.

| Port | Kind | Domain or unit |
|---|---|---|
| `p1` | node | `foundation.electrical.electrical` |
| `n1` | node | `foundation.electrical.electrical` |
| `p2` | node | `foundation.electrical.electrical` |
| `n2` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `l1` | `10` | `mH` | Inductance of the first winding |
| `l2` | `10` | `mH` | Inductance of the second winding |
| `k` | `0.9` |  | Coupling |

Example: [Three ways to couple circuits](#three-ways-to-couple-circuits)

### `elements.op_amp`

**Operational amplifier, ideal.** Supplies whatever current at the output keeps both inputs at one potential. It works only in a circuit that leads the output back to the input n.

**Assumptions:** infinite gain and bandwidth, no input current, no output resistance and no limit of the output. The power of the output comes from a supply that is not part of the circuit.

**Equations:** v\_p = v\_n

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `out` | node | `foundation.electrical.electrical` |

Example: [Three amplifiers with a gain of ten](#three-amplifiers-with-a-gain-of-ten)

### `elements.open_circuit`

**Open circuit.** Closes off a terminal through which no current shall flow, and shows the voltage that appears there.

**Assumptions:** the insulation is perfect. Something else must fix the potential of both terminals.

**Equations:** i = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

Example: [Four controlled sources in a row](#four-controlled-sources-in-a-row)

### `elements.phase_splitter`

**Phase splitter.** Leads the three phases of one connection to three single terminals.

**Assumptions:** perfect connections without losses.

**Equations:** the potentials of a, b and c are V\_1, V\_2 and V\_3, and the current of each phase continues in its terminal.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.three_phase` |
| `a` | node | `foundation.electrical.electrical` |
| `b` | node | `foundation.electrical.electrical` |
| `c` | node | `foundation.electrical.electrical` |

Example: [Three-phase supply with two loads](#three-phase-supply-with-two-loads)

### `elements.potentiometer`

**Potentiometer.** A resistor with a sliding contact. The signal x says how far the contact W is from the end n, as a part of the whole way.

**Assumptions:** the track is uniform. A signal outside of 0 to 1 counts as the nearest end. Near an end, the smallest resistance remains.

**Equations:** v\_pW = max(R (1 - x), R\_min) i\_p and v\_Wn = max(R x, R\_min) i\_n, where i\_p flows from p to W and i\_n from W to n.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `W` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `x` | input |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `R` | `10` | `kOhm` | Resistance of the whole track |
| `R_min` | `1` | `Ohm` | Smallest resistance on each side of the contact |

Example: [Parts with a value from a signal](#parts-with-a-value-from-a-signal)

### `elements.reference`

**Electrical reference.** Holds its terminal at zero volts and takes whatever current arrives. Every electrical circuit needs one at any place.

**Assumptions:** a perfect connection to ground.

**Equations:** v = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `V` | node | `foundation.electrical.electrical` |

Example: [Lamp behind a diode](#lamp-behind-a-diode)

### `elements.resistor`

**Resistor.** The voltage is proportional to the current. All power turns into heat.

**Assumptions:** the resistance does not depend on temperature or frequency.

**Equations:** v = R i

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `R` | `1` | `Ohm` | Resistance |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `open` | | | It is interrupted. The arc at that moment is neglected. |
| `open.resistance` | `max({1e6, 'Ohm'}, 1000*R)` | `Ohm` | What is left of the way through it |
| `shorted` | | | Its ends touch |
| `shorted.resistance` | `1` | `mOhm` | Resistance of the short circuit |
| `drifted` | | | The resistance moves away from its value |
| `drifted.factor` | `2` |  | Resistance at the end relative to that before |

Example: [Lamp behind a diode](#lamp-behind-a-diode)

### `elements.rotational_converter`

**Rotational electromechanical converter.** The ideal core of a direct-current machine: current gives torque, and speed gives voltage. A positive current from p to n turns R forward against C.

**Assumptions:** no losses, no inductance and no inertia, which other parts can add. The constant is the same for torque and voltage, as energy demands.

**Equations:** v = K w and t = -K i, where w is the speed of R relative to C and t the torque from R through the converter to C.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `K` | `0.1` | `V*s/rad` | Volts for each radian per second, or newton metres for each ampere |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `weakened` | | | The magnets lost a part of their field |
| `weakened.share` | `0.8` |  | Field that is left, as a share |

Example: [Motor and voice coil](#motor-and-voice-coil)

### `elements.smooth_band_limited_op_amp`

**Operational amplifier with finite gain, bandwidth and smooth output limits.** Like band\_limited\_op\_amp, but without events: near a limit, a feedback that grows steadily holds the output back. It begins at about ten times softness before the limit, and where it balances the input, the output rests. Beyond the limit, the output comes only as far as the voltage between the inputs.

**Assumptions:** as for band\_limited\_op\_amp.

**Equations:** dx/dt = 2 pi bandwidth (gain (v - e(x)) - x) with e(x) = ln(1 + exp((x - v\_max)/w)) - ln(1 + exp((v\_min - x)/w)) volts and w = softness \* 1 V.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `out` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `gain` | `1e5` |  | Gain for constant voltages |
| `R_in` | `1` | `MOhm` | Resistance between the inputs |
| `R_out` | `100` | `Ohm` | Resistance of the output |
| `bandwidth` | `10` | `Hz` | Frequency at which the open gain has dropped by 3 dB |
| `v_min` | `-15` | `V` | Lowest voltage before the output resistance |
| `v_max` | `15` | `V` | Highest voltage before the output resistance |
| `softness` | `0.01` |  | Width of the bend at a limit, in volts |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `stuck` | | | The output keeps one voltage, whatever the inputs do |
| `stuck.voltage` | `v_max` | `V` | Voltage before the output resistance |
| `dead` | | | It has no supply. The output only loads the circuit, by no more than the leakage. |
| `dead.leakage` | `1e-9` | `1/Ohm` | What still conducts |

Example: [Three amplifiers with a gain of ten](#three-amplifiers-with-a-gain-of-ten)

### `elements.smooth_controlled_switch`

**Switch controlled by a signal, smooth.** Like controlled\_switch, but the conductance changes gradually while the signal passes the threshold. There are no events, which suits fixed steps.

**Assumptions:** as for controlled\_switch. The logarithm of the conductance is a smooth function of the signal. At half the width beyond the threshold it has covered 98 percent of the way.

**Equations:** i = G v with ln(G) = (1 - s) ln(G\_open) + s ln(1/R\_closed) and s = (1 + tanh(4 (vT - threshold)/width))/2.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `vT` | input | `V` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `R_closed` | `0.01` | `Ohm` | Resistance when closed |
| `G_open` | `1e-8` | `1/Ohm` | Conductance when open |
| `threshold` | `0.5` | `V` | Level of the signal in the middle of the change |
| `width` | `0.1` | `V` | Range of the signal in which it changes |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `stuck_open` | | | It does not close any more |
| `stuck_closed` | | | It does not open any more |
| `worn` | | | The contacts are burnt. The resistance does not depend on the current. |
| `worn.factor` | `10` |  | Resistance of the closed switch relative to that before |

Example: [Lamps behind switches](#lamps-behind-switches)

### `elements.three_phase_delta_load`

**Three-phase load in delta connection.** Three equal branches join the phases to each other: the first leads from phase 1 to 2, the second from 2 to 3 and the third from 3 to 1. Each has a resistance and, if wanted, an inductance in series.

**Assumptions:** symmetric, and the branches do not influence each other. With an inductance of zero the load has no memory; changing L between zero and more therefore means building the model again.

**Equations:** V = R I\_b + L dI\_b/dt for each branch, with V = \[V\_1 - V\_2, V\_2 - V\_3, V\_3 - V\_1\]. A phase takes the current of the branch that starts there minus that of the one that ends there.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.three_phase` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `R` | `10` | `Ohm` | Resistance of each branch |
| `L` | `0` | `H` | Inductance in series with it |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `lost_branch` | | | One branch is interrupted, without an arc |
| `lost_branch.branch` | `1` |  | Number of the branch, 1, 2 or 3 |
| `lost_branch.resistance` | `1e6` | `Ohm` | What is left of it |

Example: [Three-phase supply with two loads](#three-phase-supply-with-two-loads)

### `elements.three_phase_reference`

**Three-phase reference.** Holds all three phases at zero volts and takes whatever currents arrive.

**Assumptions:** a perfect connection to ground, such as a short circuit of all phases.

**Equations:** V\_1 = V\_2 = V\_3 = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `V` | node | `foundation.electrical.three_phase` |

Example: [Three-phase supply with two loads](#three-phase-supply-with-two-loads)

### `elements.three_phase_star_load`

**Three-phase load in star connection.** Three equal branches lead from the phases to the common terminal n. Each has a resistance and, if wanted, an inductance in series.

**Assumptions:** symmetric, and the branches do not influence each other. With an inductance of zero the load has no memory; changing L between zero and more therefore means building the model again.

**Equations:** V\_k - v\_n = R I\_k + L dI\_k/dt for each phase k, and the currents of all four terminals add up to zero.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.three_phase` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `R` | `10` | `Ohm` | Resistance of each branch |
| `L` | `0` | `H` | Inductance in series with it |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `lost_phase` | | | The way from one phase to the star point is interrupted, without an arc |
| `lost_phase.phase` | `1` |  | Number of the phase, 1, 2 or 3 |
| `lost_phase.resistance` | `1e6` | `Ohm` | What is left of this way |

Example: [Three-phase supply with two loads](#three-phase-supply-with-two-loads)

### `elements.translational_converter`

**Translational electromechanical converter.** The ideal core of a voice coil: current gives force, and velocity gives voltage. A positive current from p to n pushes R forward against C.

**Assumptions:** no losses, no inductance and no mass, which other parts can add. The constant is the same for force and voltage, as energy demands.

**Equations:** v = K u and f = -K i, where u is the velocity of R relative to C and f the force from R through the converter to C.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `K` | `0.1` | `V*s/m` | Volts for each metre per second, or newtons for each ampere |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `weakened` | | | The magnets lost a part of their field |
| `weakened.share` | `0.8` |  | Field that is left, as a share |

Example: [Motor and voice coil](#motor-and-voice-coil)

### `elements.variable_capacitor`

**Variable capacitor.** A capacitor whose capacitance is given by the signal C. The charge is what is kept, so a smaller capacitance at the same charge means a higher voltage.

**Assumptions:** whoever moves the plates does the work that this needs, which is v\_c^2/2 dC/dt taken from the circuit. It appears as a loss or gain in energy accounts, because the signal carries no energy. Below C\_min the capacitance stays at C\_min. If the capacitance jumps, the charge does not. With other capacitors directly in parallel, only the sum of all charges stays, and only if the solver is set to conserve impulses.

**Equations:** i = dq/dt, q = max(C, C\_min) v\_c and v = v\_c + r i. The energy is q^2/(2 C).

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `C` | input | `uF` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `C_min` | `1` | `pF` | Smallest capacitance |
| `r` | `0` | `Ohm` | Series resistance |

Example: [Parts with a value from a signal](#parts-with-a-value-from-a-signal)

### `elements.variable_inductor`

**Variable inductor.** An inductor whose inductance is given by the signal L. The flux linkage is what is kept, so a smaller inductance at the same flux means more current.

**Assumptions:** whoever changes the inductance does the work that this needs, which is i^2/2 dL/dt taken from the circuit. It appears as a loss or gain in energy accounts, because the signal carries no energy. Below L\_min the inductance stays at L\_min. If the inductance jumps, the flux does not. With other inductors directly in series, only the sum of all fluxes stays, and only if the solver is set to conserve impulses.

**Equations:** v = dpsi/dt + r i and psi = max(L, L\_min) i. The energy is psi^2/(2 L).

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `L` | input | `mH` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `L_min` | `1` | `uH` | Smallest inductance |
| `r` | `0` | `Ohm` | Series resistance |

Example: [Parts with a value from a signal](#parts-with-a-value-from-a-signal)

### `elements.variable_resistor`

**Variable resistor.** A resistor whose resistance is given by the signal R.

**Assumptions:** changing the resistance takes no energy. Below R\_min the resistance stays at R\_min.

**Equations:** v = max(R, R\_min) i

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `R` | input | `Ohm` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `R_min` | `1` | `mOhm` | Smallest resistance |

Example: [Parts with a value from a signal](#parts-with-a-value-from-a-signal)

## `foundation.electrical.sensors`

### `sensors.current`

**Current sensor.** The signal I is the current that flows through the sensor from p to n.

**Assumptions:** there is no voltage across the sensor.

**Equations:** v = 0 and I = i

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `I` | output | `A` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `A` | Added to it |

Example: [Lamps behind switches](#lamps-behind-switches)

### `sensors.three_phase`

**Three-phase sensor.** Sits in a three-phase line and measures it: the potentials V of the phases above the reference, the currents I from p to n, and the power P that they carry together in this direction.

**Assumptions:** there is no voltage across the sensor and no current is lost.

**Equations:** V\_p = V\_n = V and P = V\_1 I\_1 + V\_2 I\_2 + V\_3 I\_3

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.three_phase` |
| `n` | node | `foundation.electrical.three_phase` |
| `V` | output | `V` |
| `I` | output | `A` |
| `P` | output | `W` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signals are zero, as with broken wires |
| `stuck` | | | The signals are as before, whatever happens |
| `biased` | | | I has wrong scales and wrong zeros, and P follows it |
| `biased.gain` | `[1.1, 1.1, 1.1]` |  | Factor for each phase |
| `biased.offset` | `[0, 0, 0]` | `A` | Added to each phase |

Example: [Three-phase supply with two loads](#three-phase-supply-with-two-loads)

### `sensors.voltage`

**Voltage sensor.** The signal V is the voltage of p above n.

**Assumptions:** no current flows through the sensor.

**Equations:** i = 0 and V = v

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `V` | output | `V` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `V` | Added to it |

Example: [Lamp behind a diode](#lamp-behind-a-diode)

## `foundation.electrical.sources`

### `sources.ac_current`

**Sinusoidal current source.** Drives a current from p to n through itself that is a sine wave.

**Assumptions:** no inner conductance. The amplitude is the peak, not the effective value.

**Equations:** i = amp sin(2 pi frequency t + shift)

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `amp` | `1` | `A` | Peak current |
| `shift` | `0` | `deg` | Phase at the start of the run |
| `frequency` | `50` | `Hz` | Frequency |

Example: [Sources with and without a signal](#sources-with-and-without-a-signal)

### `sources.ac_voltage`

**Sinusoidal voltage source.** Holds p above n by a voltage that is a sine wave.

**Assumptions:** no inner resistance. The amplitude is the peak, not the effective value.

**Equations:** v = amp sin(2 pi frequency t + shift)

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `amp` | `10` | `V` | Peak voltage |
| `shift` | `0` | `deg` | Phase at the start of the run |
| `frequency` | `50` | `Hz` | Frequency |

Example: [Lamp behind a diode](#lamp-behind-a-diode)

### `sources.controlled_current`

**Current source controlled by a signal.** Drives the current that the signal iT gives from p to n through itself, at any voltage. The current enters the rest of the circuit at n.

**Assumptions:** no inner conductance.

**Equations:** i = iT

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `iT` | input | `A` |

Example: [Sources with and without a signal](#sources-with-and-without-a-signal)

### `sources.controlled_voltage`

**Voltage source controlled by a signal.** Holds p above n by the voltage that the signal vT gives, at any current.

**Assumptions:** no inner resistance.

**Equations:** v = vT

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `vT` | input | `V` |

Example: [Sources with and without a signal](#sources-with-and-without-a-signal)

### `sources.current_controlled_current`

**Current source controlled by a current.** The output side drives a current from p2 to n2 through itself proportional to the current from p1 to n1.

**Assumptions:** the control side p1, n1 causes no voltage, and the output is ideal. The gain may be negative. The power of the output comes from a supply that is not part of the circuit.

**Equations:** v1 = 0 and i2 = K i1

| Port | Kind | Domain or unit |
|---|---|---|
| `p1` | node | `foundation.electrical.electrical` |
| `n1` | node | `foundation.electrical.electrical` |
| `p2` | node | `foundation.electrical.electrical` |
| `n2` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `K` | `1` |  | Gain |

Example: [Four controlled sources in a row](#four-controlled-sources-in-a-row)

### `sources.current_controlled_voltage`

**Voltage source controlled by a current.** The output side holds p2 above n2 by a voltage proportional to the current from p1 to n1.

**Assumptions:** the control side p1, n1 causes no voltage, and the output is ideal. The gain may be negative. The power of the output comes from a supply that is not part of the circuit.

**Equations:** v1 = 0 and v2 = K i1

| Port | Kind | Domain or unit |
|---|---|---|
| `p1` | node | `foundation.electrical.electrical` |
| `n1` | node | `foundation.electrical.electrical` |
| `p2` | node | `foundation.electrical.electrical` |
| `n2` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `K` | `1` | `V/A` | Gain |

Example: [Four controlled sources in a row](#four-controlled-sources-in-a-row)

### `sources.dc_current`

**Constant current source.** Drives a fixed current from p to n through itself at any voltage. The current enters the rest of the circuit at n.

**Assumptions:** no inner conductance. The current may be negative.

**Equations:** i = i0

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `i0` | `1` | `A` | Current |

Example: [Sources with and without a signal](#sources-with-and-without-a-signal)

### `sources.dc_voltage`

**Constant voltage source.** Holds p above n by a fixed voltage at any current.

**Assumptions:** no inner resistance. The voltage may be negative.

**Equations:** v = v0

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `v0` | `1` | `V` | Voltage |

Example: [Lamps behind switches](#lamps-behind-switches)

### `sources.pulse_current`

**Pulse current source.** Switches the current from p to n through itself between two values, over and over.

**Assumptions:** no inner conductance. The edges are straight lines, so the current never jumps.

**Equations:** i = i\_low + (i\_high - i\_low) level, where level follows t\_delay, t\_rise, t\_width, t\_fall and t\_period.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `t_delay` | `0` | `s` | Time before the first pulse |
| `t_rise` | `1` | `us` | Duration of the rising edge |
| `t_width` | `0.5` | `ms` | Duration of the pulse between its edges |
| `t_fall` | `1` | `us` | Duration of the falling edge |
| `t_period` | `1` | `ms` | Time from the start of a pulse to that of the next |
| `i_low` | `0` | `A` | Current between the pulses |
| `i_high` | `1` | `A` | Current during a pulse |

Example: [Sources with and without a signal](#sources-with-and-without-a-signal)

### `sources.pulse_voltage`

**Pulse voltage source.** Switches the voltage of p above n between two values, over and over.

**Assumptions:** no inner resistance. The edges are straight lines, so the voltage never jumps.

**Equations:** v = v\_low + (v\_high - v\_low) level, where level follows t\_delay, t\_rise, t\_width, t\_fall and t\_period.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `t_delay` | `0` | `s` | Time before the first pulse |
| `t_rise` | `1` | `us` | Duration of the rising edge |
| `t_width` | `0.5` | `ms` | Duration of the pulse between its edges |
| `t_fall` | `1` | `us` | Duration of the falling edge |
| `t_period` | `1` | `ms` | Time from the start of a pulse to that of the next |
| `v_low` | `0` | `V` | Voltage between the pulses |
| `v_high` | `1` | `V` | Voltage during a pulse |

Example: [Filter for a pulsed supply](#filter-for-a-pulsed-supply)

### `sources.three_phase_voltage`

**Three-phase voltage source.** Three sine waves of equal size, each a third of a period after the one before, connected in a star around the terminal n.

**Assumptions:** symmetric, without inner impedance. The amplitude is the peak between a phase and n; between two phases it is sqrt(3) times larger.

**Equations:** V\_k - v\_n = amp sin(2 pi frequency t + shift - (k - 1) 2 pi/3) for k = 1, 2, 3, and the currents of all four terminals add up to zero.

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.three_phase` |
| `n` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `amp` | `325` | `V` | Peak voltage of a phase above n |
| `shift` | `0` | `deg` | Phase of the first voltage at the start of the run |
| `frequency` | `50` | `Hz` | Frequency |

Example: [Three-phase supply with two loads](#three-phase-supply-with-two-loads)

### `sources.voltage_controlled_current`

**Current source controlled by a voltage.** The output side drives a current from p2 to n2 through itself proportional to the voltage of p1 above n1.

**Assumptions:** the control side p1, n1 takes no current, and the output is ideal. The gain may be negative. The power of the output comes from a supply that is not part of the circuit.

**Equations:** i1 = 0 and i2 = K v1

| Port | Kind | Domain or unit |
|---|---|---|
| `p1` | node | `foundation.electrical.electrical` |
| `n1` | node | `foundation.electrical.electrical` |
| `p2` | node | `foundation.electrical.electrical` |
| `n2` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `K` | `1` | `A/V` | Gain |

Example: [Four controlled sources in a row](#four-controlled-sources-in-a-row)

### `sources.voltage_controlled_voltage`

**Voltage source controlled by a voltage.** The output side holds p2 above n2 by a voltage proportional to the voltage of p1 above n1.

**Assumptions:** the control side p1, n1 takes no current, and the output is ideal. The gain may be negative. The power of the output comes from a supply that is not part of the circuit.

**Equations:** i1 = 0 and v2 = K v1

| Port | Kind | Domain or unit |
|---|---|---|
| `p1` | node | `foundation.electrical.electrical` |
| `n1` | node | `foundation.electrical.electrical` |
| `p2` | node | `foundation.electrical.electrical` |
| `n2` | node | `foundation.electrical.electrical` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `K` | `1` |  | Gain |

Example: [Four controlled sources in a row](#four-controlled-sources-in-a-row)

## Examples

### Three amplifiers with a gain of ten

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sensors.*;
import foundation.electrical.sources.*;

component amplifiers
% Three amplifiers with a gain of ten
% Operational amplifiers whose output is fed back through a divider: an ideal
% one, one with limits, and one with limits and without events.
  components
    source = dc_voltage(v0 = {0.5, 'V'});
    ideal = op_amp;
    real = band_limited_op_amp;
    gradual = smooth_band_limited_op_amp;
    upper1 = resistor(R = {9, 'kOhm'});
    lower1 = resistor(R = {1, 'kOhm'});
    upper2 = resistor(R = {9, 'kOhm'});
    lower2 = resistor(R = {1, 'kOhm'});
    upper3 = resistor(R = {9, 'kOhm'});
    lower3 = resistor(R = {1, 'kOhm'});
    ideal_meter = voltage;
    real_meter = voltage;
    smooth_meter = voltage;
    ground = reference;
  end
  connections
    connect(source.p, ideal.p, real.p, gradual.p);
    connect(ideal.out, upper1.p, ideal_meter.p);
    connect(real.out, upper2.p, real_meter.p);
    connect(gradual.out, upper3.p, smooth_meter.p);
    connect(upper1.n, lower1.p, ideal.n);
    connect(upper2.n, lower2.p, real.n);
    connect(upper3.n, lower3.p, gradual.n);
    connect(source.n, lower1.n, lower2.n, lower3.n, ground.V);
    connect(ideal_meter.n, real_meter.n, smooth_meter.n, ground.V);
  end
end
```

After 5 ms, `ideal_meter.V` is 5.00 V and `real_meter.V` is 5.00 V and `smooth_meter.V` is 5.0 V.

### Four controlled sources in a row

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sensors.*;
import foundation.electrical.sources.*;

component controlled_sources
% Four controlled sources in a row
% Each source takes its voltage or current from the one before it. Every
% resistor has 1 kOhm.
  components
    first = dc_voltage(v0 = {1, 'V'});
    double = voltage_controlled_voltage(K = 2);
    r1 = resistor(R = {1, 'kOhm'});
    to_current = voltage_controlled_current(K = {1, 'mA/V'});
    r2 = resistor(R = {1, 'kOhm'});
    copy = current_controlled_current(K = 2);
    r3 = resistor(R = {1, 'kOhm'});
    to_voltage = current_controlled_voltage(K = {1, 'V/mA'});
    r4 = resistor(R = {1, 'kOhm'});
    last = voltage;
    unused = open_circuit;
    ground = reference;
  end
  connections
    connect(first.p, double.p1);
    connect(double.p2, r1.p, to_current.p1);
    connect(to_current.p2, r2.p);
    connect(r2.n, copy.p1);
    connect(copy.p2, r3.p);
    connect(r3.n, to_voltage.p1);
    connect(to_voltage.p2, r4.p, last.p, unused.p);
    connect(first.n, double.n1, double.n2, r1.n, to_current.n1, to_current.n2, ground.V);
    connect(copy.n1, copy.n2, to_voltage.n1, to_voltage.n2, r4.n, last.n, unused.n, ground.V);
  end
end
```

After 1 ms, `last.V` is 4.0 V.

### Three ways to couple circuits

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sensors.*;
import foundation.electrical.sources.*;

component coupled_circuits
% Three ways to couple circuits
% A transformer halves the voltage, a gyrator turns it into a current, and two
% coupled windings carry only what changes.
  components
    source = ac_voltage(amp = {10, 'V'}, frequency = {50, 'Hz'});
    transformer = ideal_transformer(n = 2);
    turner = gyrator(g = {0.01, '1/Ohm'});
    windings = mutual_inductor(l1 = {100, 'mH'}, l2 = {25, 'mH'}, k = 0.8);
    r1 = resistor(R = {100, 'Ohm'});
    r2 = resistor(R = {100, 'Ohm'});
    halved = voltage;
    turned = voltage;
    coupled = voltage;
    ground = reference;
  end
  connections
    connect(source.p, transformer.p1, turner.p1, windings.p1);
    connect(transformer.p2, r1.p, halved.p);
    connect(turner.p2, r2.p, turned.p);
    connect(windings.p2, coupled.p);
    connect(source.n, transformer.n1, turner.n1, windings.n1, ground.V);
    connect(transformer.n2, turner.n2, windings.n2, r1.n, r2.n, ground.V);
    connect(halved.n, turned.n, coupled.n, ground.V);
  end
end
```

After 5 ms, `halved.V` is 5.0 V and `turned.V` is 10.0 V and `coupled.V` is 4.0 V.

### Sources with and without a signal

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sensors.*;
import foundation.electrical.sources.*;
import foundation.signal.sources.*;

component driven_sources
% Sources with and without a signal
% Four currents of 1, 2, 3 and 4 A add up in a resistor of 1 Ohm.
  components
    steady = dc_current(i0 = {1, 'A'});
    wave = ac_current(amp = {2, 'A'}, frequency = {50, 'Hz'});
    pulses = pulse_current(i_high = {3, 'A'}, t_delay = {0, 's'}, t_rise = {1, 'us'}, t_width = {8, 'ms'}, t_fall = {1, 'us'}, t_period = {20, 'ms'});
    order = constant(c = {4, 'A'});
    driven = controlled_current;
    level = constant(c = {1, 'V'});
    driver = controlled_voltage;
    series = resistor(R = {1, 'Ohm'});
    shunt = resistor(R = {1, 'Ohm'});
    total = voltage;
    ground = reference;
  end
  connections
    connect(order.y, driven.iT);
    connect(level.y, driver.vT);
    connect(driver.p, series.p);
    connect(shunt.p, total.p, steady.p, wave.p, pulses.p, driven.p);
    connect(shunt.n, total.n, steady.n, wave.n, pulses.n, driven.n, ground.V);
    connect(series.n, driver.n, ground.V);
  end
end
```

After 5 ms, `total.V` is -10.0 V.

### Lamp behind a diode

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sensors.*;
import foundation.electrical.sources.*;

component lamp_dimmer
% Lamp behind a diode
% The lamp gets only the positive half of each wave of the mains.
  components
    mains = ac_voltage(amp = {325, 'V'}, frequency = {50, 'Hz'});
    lamp = resistor(R = {800, 'Ohm'});
    blocker = diode;
    meter = voltage;
    ground = reference;
  end
  connections
    connect(mains.p, blocker.p);
    connect(blocker.n, lamp.p, meter.p);
    connect(lamp.n, meter.n, mains.n, ground.V);
  end
end
```

After 5 ms, `meter.V` is 324.3 V.

### Motor and voice coil

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.*;

component moving_machines
% Motor and voice coil
% The core of a motor turns a flywheel, and that of a voice coil pushes a mass.
% Both reach the speed at which they generate the voltage of the supply.
  components
    supply = dc_voltage(v0 = {12, 'V'});
    r1 = resistor(R = {1, 'Ohm'});
    r2 = resistor(R = {1, 'Ohm'});
    motor = rotational_converter(K = {0.1, 'V*s/rad'});
    coil = translational_converter(K = {5, 'V*s/m'});
    ground = reference;
  end
  nodes (Access = private)
    shaft = foundation.mechanical.rotational.rotational;
    rod = foundation.mechanical.translational.translational;
  end
  variables
    t = {0, 'N*m'};
    f = {0, 'N'};
    w = {value = {0, 'rad/s'}, priority = priority.high};
    v = {value = {0, 'm/s'}, priority = priority.high};
  end
  branches
    t : shaft.t -> *;
    f : rod.f -> *;
  end
  connections
    connect(supply.p, r1.p, r2.p);
    connect(r1.n, motor.p);
    connect(r2.n, coil.p);
    connect(motor.R, shaft);
    connect(coil.R, rod);
    connect(supply.n, motor.n, coil.n, ground.V);
    connect(motor.C, *);
    connect(coil.C, *);
  end
  equations
    % A flywheel and a mass.
    w == shaft.w;
    v == rod.v;
    t == {1e-3, 'kg*m^2'}*der(w);
    f == {1, 'kg'}*der(v);
  end
end
```

After 1 s, `w` is 120 rad/s and `v` is 2.4 m/s.

### Filter for a pulsed supply

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sensors.*;
import foundation.electrical.sources.*;

component ripple_filter
% Filter for a pulsed supply
% An inductor and a capacitor turn pulses into an almost constant voltage: 12 V
% for a quarter of the time are 3 V on average.
  components
    supply = pulse_voltage(v_high = {12, 'V'}, t_delay = {0, 's'}, t_rise = {1, 'us'}, t_width = {24, 'us'}, t_fall = {1, 'us'}, t_period = {100, 'us'});
    coil = inductor(l = {1, 'mH'}, r = {0, 'Ohm'});
    store = capacitor(c = {100, 'uF'}, r = {0, 'Ohm'});
    load = resistor(R = {5, 'Ohm'});
    meter = voltage;
    ground = reference;
  end
  connections
    connect(supply.p, coil.p);
    connect(coil.n, store.p, load.p, meter.p);
    connect(supply.n, store.n, load.n, meter.n, ground.V);
  end
end
```

After 40 ms, `meter.V` is 3.0 V.

### Lamps behind switches

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sensors.*;
import foundation.electrical.sources.*;
import foundation.signal.sources.step;

component switched_lamps
% Lamps behind switches
% One switch closes at an event and the other gradually. A protective diode
% carries almost nothing, because it is connected in reverse.
  components
    battery = dc_voltage(v0 = {12, 'V'});
    command = step(after = {1, 'V'}, t_step = {10, 'ms'});
    contact = controlled_switch;
    gradual = smooth_controlled_switch;
    protection = exponential_diode;
    lamp1 = resistor(R = {100, 'Ohm'});
    lamp2 = resistor(R = {100, 'Ohm'});
    first = current;
    second = current;
    ground = reference;
  end
  connections
    connect(command.y, contact.vT, gradual.vT);
    connect(battery.p, contact.p, gradual.p, protection.n);
    connect(contact.n, first.p);
    connect(gradual.n, second.p);
    connect(first.n, lamp1.p);
    connect(second.n, lamp2.p);
    connect(battery.n, lamp1.n, lamp2.n, protection.p, ground.V);
  end
end
```

After 20 ms, `first.I` is 0.12 A and `second.I` is 0.12 A.

### A supply and a load that can be computed apart

```scape
import foundation.electrical.elements.*;

component three_couplers
    % A supply and a load that can be computed apart
    % A coil, a capacitor and a line separate the parts of this circuit, so that it can also
    % run in four pieces: `rustscape run --split --interval 1e-4`. At the end only the
    % resistances matter: 12 V drive 1 A through 1, 1 and 10 Ohm.
        % Run: 50 ms
    % Expect: meter.V = 10.00 V
    components
        source = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
        inner = resistor(R = {1, 'Ohm'});
        coil = foundation.electrical.couplers.split_inductor(l = {1, 'mH'}, delay_time = {5, 'us'});
        middle = foundation.electrical.couplers.split_capacitor(c = {10, 'uF'}, delay_time = {5, 'us'});
        line = foundation.electrical.couplers.wave_line(l = {0.5, 'mH'}, c = {0.2, 'uF'}, r = {1, 'Ohm'});
        load = resistor(R = {10, 'Ohm'});
        meter = foundation.electrical.sensors.voltage;
        ground = reference;
    end
    connections
        connect(source.p, inner.p);
        connect(inner.n, coil.p);
        connect(coil.n, middle.p);
        connect(middle.n, line.p);
        connect(line.n, load.p, meter.p);
        connect(source.n, load.n, meter.n, ground.V);
    end
end
```

After 50 ms, `meter.V` is 10.00 V.

### Three-phase supply with two loads

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sensors.*;
import foundation.electrical.sources.*;

component three_phase_loads
% Three-phase supply with two loads
% The sum of the powers of the three phases is constant, although each of them
% pulsates: 3/2 325^2/10 W in the star and three times as much in the delta.
% A third load is disconnected and earthed.
  components
    mains = three_phase_voltage(amp = {325, 'V'}, frequency = {50, 'Hz'});
    in_star = three_phase;
    in_delta = three_phase;
    star = three_phase_star_load(R = {10, 'Ohm'}, L = {0, 'H'});
    delta = three_phase_delta_load(R = {10, 'Ohm'}, L = {0, 'H'});
    split = phase_splitter;
    small = resistor(R = {1, 'MOhm'});
    in_idle = three_phase;
    idle = three_phase_delta_load;
    earth = three_phase_reference;
    ground = reference;
  end
  connections
    connect(mains.p, in_star.p, in_delta.p, split.p);
    connect(in_star.n, star.p);
    connect(in_delta.n, delta.p);
    connect(mains.n, star.n, ground.V);
    connect(earth.V, in_idle.p);
    connect(in_idle.n, idle.p);
    connect(split.a, small.p);
    connect(small.n, ground.V);
  end
end
```

After 7 ms, `in_star.P` is 15844 W and `in_delta.P` is 47531 W and `in_idle.P` is 0 W.

### Parts with a value from a signal

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sensors.*;
import foundation.electrical.sources.*;
import foundation.signal.sources.*;

component variable_parts
% Parts with a value from a signal
% A potentiometer divides 10 V, a resistor falls to 50 Ohm, a capacitor is
% charged while its capacitance grows, and the current of an inductor falls as
% its inductance rises.
  components
    supply = dc_voltage(v0 = {10, 'V'});
    travel = constant(c = 0.75);
    divider = potentiometer(R = {1, 'kOhm'}, R_min = {1, 'mOhm'});
    slider = voltage;
    falling = ramp(slope = {-50, 'Ohm/s'}, start = {100, 'Ohm'});
    hot = variable_resistor;
    through = current;
    growing = ramp(slope = {1, 'uF/s'}, start = {1, 'uF'});
    plates = variable_capacitor(r = {1, 'Ohm'});
    stored = voltage;
    rising = ramp(slope = {1, 'H/s'}, start = {1, 'H'});
    heater = variable_inductor(r = {10, 'Ohm'});
    ground = reference;
  end
  connections
    connect(travel.y, divider.x);
    connect(falling.y, hot.R);
    connect(growing.y, plates.C);
    connect(rising.y, heater.L);
    connect(supply.p, divider.p, through.p, plates.p, stored.p, heater.p);
    connect(divider.W, slider.p);
    connect(through.n, hot.p);
    connect(supply.n, divider.n, slider.n, hot.n, plates.n, stored.n, heater.n, ground.V);
  end
end
```

After 1 s, `slider.V` is 7.5 V and `through.I` is 0.200 A and `stored.V` is 10.0 V and `heater.L` is 2 H.
