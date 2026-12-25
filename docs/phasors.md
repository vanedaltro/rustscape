# Amplitudes at one frequency

A network at 50 Hz makes the solver take many steps in each period, although often only the size and phase of the waves matter: how voltages sag in a fault, or how a generator swings after it. With a nominal frequency, the compiler rewrites the equations of the same model around it. Each quantity that alternates becomes a complex amplitude that changes slowly, and steps can be much longer than a period. No part has to be written twice.

```sh
rustscape run network.scape --phasor "50 Hz" --stop 60 -o run.csv
rustscape run plant.scape --phasor "50 Hz" --rotating generator.theta --stop 60 -o run.csv
```

```rust
use rustscape::session::{CompileOptions, Options, Phasor, Project};

let model = Project::open("network.scape")?.model(None, &[])?;
let options = CompileOptions { phasor: Some(Phasor::new(50.0)), ..CompileOptions::default() };
let mut run = model.compile(&options)?.simulate(&Options::until(60.0))?;
run.run()?;
let size = run.results().amplitude("load.i", Some("A"))?;
```

`rustscape export` has the same options, so a unit for other tools can compute amplitudes too. C, C++, Python and Lua have the options `phasor` and `rotating` for compiling, and `amplitude`, `phase`, `waveform` and `phasor_frequency` on results; [bindings.md](bindings.md#compiling) lists them.

## Results

A variable `x` of the model becomes

```text
x(t) = x.mean + x.re sin(w t) + x.im cos(w t)        w = 2 pi f
```

| Name | Stands for |
|---|---|
| `x` | A quantity that does not alternate, such as a speed, a temperature or a control signal. It is an ordinary variable |
| `x.re`, `x.im` | The amplitude of one that alternates. `sin(w t)` has `re` 1 and `im` 0 |
| `x.mean` | What such a variable has besides, if its equations allow any |
| `x.offset` | An angle that turns with the network, less an even rotation |

Amplitudes are peak values, as those of the sources in the library. An effective value is smaller by the square root of 2. The size is `sqrt(re^2 + im^2)` and the phase `atan2(im, re)`, which is the parameter `shift` of a source.

The [session](../crates/rustscape/src/session/results.rs) has `amplitude(name, unit)`, `phase(name)` and `waveform(name, times, unit)` for names of the original model. `waveform` interpolates the recorded amplitudes linearly and adds the oscillation. With long steps, choose an `interval` for recording that shows the changes of the amplitude.

Patterns such as `load.i` or `load.*` also choose the parts. Energy accounts use the mean power, and the means of what a component [says about its energy](language/reference.md#energy).

## What is computed

### Sums and derivatives

Write a quantity as the real part of a complex amplitude `X(t)` in a frame that turns with `w`:

```text
x(t) = Re( X(t) exp(j a) )        X = re + j im,   a = w t - pi/2
```

The quarter turn makes the sine the reference. Sums and constant factors apply to the amplitudes as they are. The derivative is

```text
dx/dt = Re( (dX/dt + j w X) exp(j a) )
```

So `v == L*der(i)` becomes two equations:

```text
v.re == L*(der(i.re) - w*i.im)
v.im == L*(der(i.im) + w*i.re)
```

The derivatives of the amplitudes stay. This is what distinguishes amplitudes that move from the constant ones of steady alternating current. **For a linear network nothing is lost by it:** the waveform is that of the ordinary simulation, also right after a fault, including the offset that decays. In the turning frame, this offset is an oscillation with the nominal frequency. While it lasts, steps are not longer than a part of a period; then they grow.

At a steady point, all derivatives of amplitudes are zero. An operating point of a model with phasors is therefore the steady state of the alternating network.

### Products

A product of two waves has a mean and a part with twice the frequency, the pulsation:

```text
a(t) b(t) = 1/2 Re(A B*) + 1/2 Re( A B exp(2 j a) )
```

`B*` is the conjugate. The first term is the active power if the factors are a voltage and a current. Products of a slow quantity `m` and a wave have the amplitude `m A`. Inside an expression, products are computed with all their harmonics, so `sin(w t)^2 * sin(w t)` is right. **Equations keep the mean and the nominal frequency, and neglect the pulsation.**

In balanced three-phase networks, the pulsations of the phases cancel, so nothing is neglected in their power, in the torque of machines and in rotor frames. A power of one phase, or of unbalanced ones, appears as its mean. What follows such a power through a large inertia, a heat capacity or a slow filter sees nearly the same.

The result is only approximate if something else uses such a mean:

- a function that is not linear, such as a square root, or a condition, such as `p > limit`;
- a product with a wave or with another mean that pulsates. If `R` depends on `i^2`, the current in `R*i` meets a pulsating resistance, which changes the amplitude.

The run warns if the pulsation there exceeds a tenth of the mean. The compiler follows it for this through other variables, through linear equations and, as an estimate, through integrals. If it cannot tell the size, it gives the warning `phasor-pulsation`. **A synchronous machine in a network that is not balanced is such a case:** currents of the negative sequence make those of the rotor frame pulsate, and what they induce back into the stator is missing. In a test with a fault of one phase at its terminals, currents were wrong by as much as their own size. Simulate such cases without phasors. An induction machine in the frame of the stator has no such products with waves; only the pulsation of its torque is missing.

### Offsets that decay

In the turning frame, an offset `D` that decays after a fault is a wave as well, `D exp(-j a)`. Its square belongs half to the mean and half to the pulsation, and there the two rotations cancel, so nothing pulsates. The mean alone would make the losses of the offset, and the energy of a capacitor that discharges, too small by half.

So the compiler does not neglect all of a pulsation `Re(P exp(2 j a))`. For any slow `Q`, the function `s = Re(Q exp(2 j a)/(2 j w))` oscillates around zero, and `p - ds/dt` has the same integral as the product `p` except for this bounded oscillation. If `Q` follows `P` with `dQ/dt = k (P - Q)`,

```text
p - ds/dt = mean + Re( (1 + j k/(2 w)) (P - Q) exp(2 j a) )
```

holds exactly. At rest, `Q` equals `P` and the mean is left. An offset passes in full. The step is applied four times with `k = 1.5 w`, so that an amplitude that swings slowly leaves next to nothing. This has consequences:

- **Heat and energy after a fault are right** once some periods have passed. In the first periods after a sudden change, the power itself oscillates around its mean; its integral differs from the ordinary one by no more than a part of a period of the pulsation.
- **An average, or an effective value, has all of an offset.** An integral over whole periods loses not only pulsations but also waves of the nominal frequency: an offset itself, and its product with a direct current. The same step is taken for these, with `w` in the place of `2 w`.
- The model gets states for `Q` where a product of waves can change and its pulsations do not cancel in an obvious way. Their names contain `#`, so they are not recorded. A linear model has poles at `-1.5 w` for them, or at `-0.75 w` for waves in an integral over whole periods, which cancel in a steady network.
- Where a function that is not linear, a condition or another product with a wave uses the mean, the equation keeps the plain mean, because the corrected power can fall below zero for a moment. The run then warns, with the name of the part, as soon as the missing part exceeds a tenth of the waves' product. That can also happen just after a sudden change. A network at rest gives no such warning. An effective value from an integral over a whole number of periods is right.

Energy accounts count offsets in full too, also beside a direct current, without additional states. In the first periods after a sudden change, a part that only loses energy can show a small gain (`gained`), because the mean power oscillates there.

### Which quantities alternate

The compiler finds this out from the equations, for each variable:

1. A sine or cosine is a source of waves if its argument grows with about `w`. The argument can be `2*pi*f*time + shift`, a variable that such an equation defines, or a variable named as rotating. Up to 5 % away from the nominal frequency, the amplitude turns slowly. Up to a tenth of the nominal frequency, a sine counts as slow.
2. Quantities that are added in an equation have the same parts. If one alternates, all do.
3. Products pass on what their factors have, by the rule above. If an equation alternates and has a product such as `R*i` with a resistance that varies, the current alternates.
4. Everything else is slow: positions, speeds and temperatures, control signals, and always variables of events and inputs. **Mechanics and control therefore stay ordinary equations**, coupled by mean torques and powers.

A part that remembers the past is transformed as well. A delay `T` multiplies the amplitude by `exp(-j w T)`. An integral over a window is the difference of two integrals. If the window is a whole number of periods, as in an average or effective value, its result is an ordinary signal. This holds only if all sources have the nominal frequency; near it, something is left of the wave in an average, and it alternates. While an amplitude changes, a bounded oscillation is missing in it.

### Angles of machines

An angle such as that of a synchronous rotor grows without end. Its even rotation is taken out:

```text
theta(t) = theta.offset + r t
```

The rate `r` is `w` divided by the factor with which the angle stands in a sine or cosine, such as the number of pole pairs. An equation `der(theta) == speed` does not say that the speed will be near the nominal one, so such an angle must be named: `--rotating generator.theta`, or `rotating` in `Phasor`. Without that, a message points out the angle.

With `theta` rotating, the transformation to the rotor frame gives slow quantities, and the equations of the machine in this frame stay as they are. Write a machine so that the voltages of the frame follow from those of the phases, and the currents of the phases from those of the frame:

```text
vd == sqrt(2/3)*sum(cos(a).*V)
I == sqrt(2/3)*(cos(a)*id - sin(a)*iq)        a = theta - [0, 2*pi/3, 4*pi/3]
```

The factor `sqrt(2/3)` in both directions keeps the power. The opposite, currents of the frame as products with those of the phases, leaves open the amplitudes of the phases, because two mean values do not determine six numbers.

An induction machine can be written in the frame of the stator, where all currents alternate and no angle occurs.

### Start

A variable that alternates and has no mean starts with its initial value as `im`, the value of the wave at time zero, and `re` 0. With a mean, the initial value is the mean. The waveform then starts as in the ordinary simulation. Use an operating point to start in the steady state.

Initial equations hold for the mean and the amplitude. A number in them belongs to `im` if there is no mean.

## What is refused

Compiling fails if amplitudes cannot describe the model. The messages name the part:

| Code | Reason | Instead |
|---|---|---|
| `phasor-frequency` | Sources have other frequencies, or one that changes in a way the compiler does not know. All are listed. Or nothing alternates | One nominal frequency; name the angle of a source with a controlled frequency as rotating |
| `phasor-switching` | A condition or an event depends on a wave, as in a diode, or the network is switched faster than its frequency, as by pulse-width modulation | An averaged model: a source whose amplitude is the degree of modulation times half the direct voltage |
| `phasor-nonlinear` | A function of a wave is not linear, as in a saturated inductor. A harmonic would be needed | A linear part for the amplitude |
| `phasor-undetermined` | Products leave the amplitudes open, as in a load `P == v*i` | An impedance or a current for the load; a machine as shown above |
| `phasor-angle` | A name in `rotating` is not the angle of a sine or cosine | |
| `phasor-unsupported` | Noise, sources for an analysis over frequency, limited arguments and sampled filters of Verilog-A | |

Switching that a signal decides is fine: breakers, faults and tap changers, and controllers that sample slow signals, however fast. A check with `assert` about a wave is left out with the warning `phasor-unchecked`.

For an angle named as rotating, the compiler cannot compare the nominal frequency with that of a source. If the angle turns more than twice as fast or slow at the start, or the frequency is above 100 kHz and the speed at the start is not known, compiling warns with `phasor-frequency`: with `1e6 Hz` in the place of `50 Hz`, each step is shorter than a microsecond and the run seems to stand still.

There is one nominal frequency, and no harmonics beside it. Networks that are joined by converters with different frequencies cannot be transformed together. The frequency of a source has to be a number when compiling, so it cannot be an adjustable parameter.

## Accuracy and time

Tests compare models with the ordinary simulation of the same text. With narrow tolerances for both, waveforms of a balanced load step agree within 0.01 % of the largest value, and those of faults in one and three phases and the swing of a synchronous machine, also after a fault of all phases close to it, within 0.1 %.

Measured in December 2026 on an Apple M2 with other programs running, with default tolerances and an interval of 0.1 s for recording:

| Model | Simulated | Steps, ordinary | Steps, amplitudes | Time, ordinary | Time, amplitudes |
|---|---|---|---|---|---|
| Three-phase line, cable and load with a lasting fault | 60 s | 276,489 | 5,944 | 1.86 s | 0.08 s |
| Synchronous machine at a line, step of torque | 60 s | 301,000 | 4,069 | 12.4 s | 0.18 s |
| Chain of 20 lines with 20 loads, from rest | 1 s | 5,062 | 198 | 1.98 s | 0.23 s |

The numbers are from before offsets counted in full. A synchronous machine like the second one then took 4,127 steps instead of 4,062, and a load of one phase, which has to be followed after each change, up to 1.8 times as many.

These are medians of three runs. The model with amplitudes has twice as many equations for the network, so a run in which waves must be followed closely all the time gains nothing. Finding the values for the start also takes longer: for a chain of 100 such lines, 8 s instead of 0.4 s.

## Sources

The equations above were derived for this project. The idea is known as dynamic phasors, time-varying phasors or generalised averaging; these papers introduced it and applied it to machines and networks. Only their bibliographic records and abstracts were consulted:

- S. R. Sanders, J. M. Noworolski, X. Z. Liu, G. C. Verghese, "Generalized averaging method for power conversion circuits", *IEEE Transactions on Power Electronics* 6(2), 1991, pp. 251-259, [doi:10.1109/63.76811](https://doi.org/10.1109/63.76811)
- V. Venkatasubramanian, H. Schättler, J. Zaborszky, "Fast time-varying phasor analysis in the balanced three-phase large electric power system", *IEEE Transactions on Automatic Control* 40(11), 1995, pp. 1975-1982, [doi:10.1109/9.471228](https://doi.org/10.1109/9.471228)
- A. M. Stanković, S. R. Sanders, T. Aydin, "Dynamic phasors in modeling and analysis of unbalanced polyphase AC machines", *IEEE Transactions on Energy Conversion* 17(1), 2002, pp. 107-113, [doi:10.1109/60.986446](https://doi.org/10.1109/60.986446)
