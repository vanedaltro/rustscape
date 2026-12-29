# Designing radio circuits

Three circuits from the model to the numbers of a data sheet: a matching network, a small amplifier and a mixer, each on the command line and in Python. [Radio circuits](radio.md) explains the analysis of S-parameters and noise, and [states that repeat](periodic.md) the one of large signals.

The commands run in a folder with the files shown here and the package [rf](../packs/rf/docs/start.md), which has the ports. All numbers on this page come from tests that run its commands and programs.

## A matching network

A coil in series and a capacitor across the larger resistance match 50 ohms to 200 ohms. For 100 MHz the formulas ask for 137.8 nH and 13.78 pF. What do parts that can be bought do, with their losses?

```scape
component matching
    % From 50 Ohm to 200 Ohm at 100 MHz
    parameters
        L = {150, 'nH'};
        C = {12, 'pF'};
    end
    components
        input = rf.port(port_number = 1);
        coil = foundation.electrical.elements.inductor(l = L, r = {2.4, 'Ohm'});
        capacitor = foundation.electrical.elements.capacitor(c = C, r = {0.3, 'Ohm'});
        output = rf.port(port_number = 2, R = {200, 'Ohm'});
    end
    connections
        connect(input.p, coil.p);
        connect(coil.n, capacitor.p, output.p);
        connect(input.n, capacitor.n, output.n, *);
    end
end
```

```console
$ rustscape radio matching.scape --library packs/rf/models --from 80MHz --to 120MHz --points 5 --noise
ports: 1 `input` (50 Ohm), 2 `output` (200 Ohm)
MHz   S11 dB  S21 dB  S12 dB   S22 dB      K     mu  MAG dB  MSG dB  NF dB  NFmin dB
 80  -10.448  -0.546  -0.546  -11.296  1.000  1.002  -0.044   0.000  0.211     0.044
 90  -13.813  -0.342  -0.342  -15.407  1.000  1.002  -0.050   0.000  0.215     0.050
100  -18.331  -0.246  -0.246  -22.213  1.000  1.002  -0.056   0.000  0.220     0.056
110  -16.236  -0.313  -0.313  -17.041  1.000  1.002  -0.061   0.000  0.227     0.061
120  -11.149  -0.585  -0.585  -11.115  1.000  1.002  -0.067   0.000  0.235     0.067
```

- **S11** is what comes back to the source. At 100 MHz it is about 18 dB below what arrives, so only 1.5 % of the power is lost that way.
- **S21** contains this and the losses. **MAG** is what would be left if both sides were matched perfectly: the losses alone.
- The **noise figure** of a passive circuit at 290 K is what it loses, as seen from its output.

With the other pair of standard values the input fits better, and the output worse:

```console
$ rustscape radio matching.scape --library packs/rf/models --at 100MHz --noise --set "L = 120 nH" --set "C = 15 pF"
ports: 1 `input` (50 Ohm), 2 `output` (200 Ohm)
MHz   S11 dB  S21 dB  S12 dB   S22 dB      K     mu  MAG dB  MSG dB  NF dB  NFmin dB
100  -21.615  -0.283  -0.283  -18.534  1.000  1.002  -0.069   0.000  0.222     0.069
```

Python has the same analysis, here to compare both pairs over the band:

```python
from rustscape import Drive, Project

band = [80e6, 90e6, 100e6, 110e6, 120e6]
project = Project("matching.scape")
project.add_library("packs/rf/models")
for values in ({"L": "150 nH", "C": "12 pF"}, {"L": "120 nH", "C": "15 pF"}):
    circuit = project.model("matching", values).compile().simulate()
    network = circuit.operating_point().simulation.s_parameters(band)
    worst = max(network.decibels(2, 2))
    print(f"{values['L']}, {values['C']}: at most {worst:.1f} dB come back at the output")
    network.save(f"matching {values['L']}.s2p", version="2")
```

```text
150 nH, 12 pF: at most -11.1 dB come back at the output
120 nH, 15 pF: at most -10.6 dB come back at the output
```

The files can be used by other programs, and by `rustscape touchstone`. A file of version 1 has one reference for all ports. This network has two, so it needs version 2.

## An amplifier

The transistor is a model in Verilog-A, as manufacturers give them: a curve that bends, three capacitances, and the noise of its channel and of its gate.

```verilog
`include "disciplines.vams"
`include "constants.vams"

module fet(d, g, s);
  inout d, g, s;
  electrical d, g, s, gi;
  parameter real ipk = 30m;    // current at the steepest place, in A
  parameter real vpk = -0.2;   // voltage of the gate there, in V
  parameter real slope = 2.0;  // in 1/V
  parameter real gds = 3m;
  parameter real rg = 3.0;
  parameter real cgs = 0.35p, cgd = 0.03p, cds = 0.08p;
  real u, gm;
  analog begin
    u = tanh(slope * (V(gi, s) - vpk));
    gm = ipk * slope * (1 - u * u);
    I(d, s) <+ ipk * (1 + u) * tanh(3 * V(d, s)) + gds * V(d, s);
    I(d, s) <+ cds * ddt(V(d, s));
    I(g, gi) <+ V(g, gi) / rg;
    I(gi, s) <+ cgs * ddt(V(gi, s));
    I(gi, d) <+ cgd * ddt(V(gi, d));
    I(g, gi) <+ white_noise(4 * `P_K * $temperature / rg, "gate");
    I(d, s) <+ white_noise(4 * `P_K * $temperature * abs(gm), "channel");
  end
endmodule
```

Around it are its supply, a coil that matches the input at 2.4 GHz, and two parts for stability: a small inductance at the source, and a resistor across the coil that feeds the drain.

```scape
component amplifier
    % Amplifier for 2.4 GHz with one transistor
    inputs
        signal = {0, 'V'};
    end
    components(ExternalAccess = observe)
        input = rf.port(port_number = 1);
        block = foundation.electrical.elements.capacitor(c = {10, 'pF'});
        match = foundation.electrical.elements.inductor(l = {10, 'nH'}, r = {2, 'Ohm'});
        leak = foundation.electrical.elements.resistor(R = {2, 'kOhm'});
        bias = foundation.electrical.sources.dc_voltage(v0 = {-0.3, 'V'});
        transistor = fet;
        tail = foundation.electrical.elements.inductor(l = {0.5, 'nH'});
        feed = foundation.electrical.elements.inductor(l = {4, 'nH'});
        damp = foundation.electrical.elements.resistor(R = {100, 'Ohm'});
        supply = foundation.electrical.sources.dc_voltage(v0 = {3, 'V'});
        exit = foundation.electrical.elements.capacitor(c = {1.5, 'pF'});
        output = rf.port(port_number = 2);
        ground = foundation.electrical.elements.reference;
    end
    connections
        connect(signal, input.e);
        connect(input.p, block.p);
        connect(block.n, match.p);
        connect(match.n, transistor.g, leak.p);
        connect(leak.n, bias.p);
        connect(transistor.s, tail.p);
        connect(transistor.d, feed.p, damp.p, exit.p);
        connect(feed.n, damp.n, supply.p);
        connect(exit.n, output.p);
        connect(input.n, bias.n, supply.n, tail.n, output.n, ground.V);
    end
end
```

### Gain, stability and noise

```console
$ rustscape radio amplifier.scape --verilog fet.va --library packs/rf/models --at 0.5GHz --at 1GHz --at 2GHz --at 2.4GHz --at 3GHz --at 6GHz --at 20GHz --at 30GHz --noise
ports: 1 `input` (50 Ohm), 2 `output` (50 Ohm)
GHz   S11 dB   S21 dB   S12 dB   S22 dB      K     mu  MAG dB  MSG dB   NF dB  NFmin dB
0.5   -0.464   -9.487  -65.182   -0.041  2.958  1.004  20.256  27.847   1.974     0.997
  1   -0.725    3.241  -46.321   -0.697  2.308  1.069  18.358  24.781   1.799     1.018
  2   -6.976   13.151  -29.939  -10.504  2.689  2.359  14.398  21.545   1.499     1.102
2.4  -18.383   12.981  -28.262  -21.797  2.920  3.611  13.091  20.621   1.587     1.152
  3   -5.364    9.914  -28.911  -19.070  3.235  5.279  11.411  19.412   2.199     1.242
  6   -0.508   -3.666  -32.994  -17.822  3.724  3.365   6.024  14.664  10.482     1.935
 20   -0.048  -20.470  -26.679   -8.773  1.364  1.502  -0.495   3.105  27.961     5.030
 30   -0.017  -25.310  -26.965   -6.936  0.987  0.978       -   0.828  29.992     4.919
```

The analysis finds the operating point first, and its S-parameters belong to small signals around it.

- **Gain**: S21 at 2.4 GHz.
- **Stability**: where `mu` is above 1, no passive parts at the input and output can make the amplifier oscillate. That must hold at all frequencies, not only where it is used, and here it fails at 30 GHz: this transistor is so simple that it could still amplify there, as `MSG` above 0 dB says. `MAG` exists only where `mu` is above 1.
- **Noise**: `NF` is for a source of 50 ohms, and `NFmin` for the best one. The input is matched for gain here, and the best source for noise is another one.

Which source would give the least noise? In Python, the simulation at the operating point is one of its own:

```python
project = Project("amplifier.scape")
project.add_library("packs/rf/models")
project.add_verilog("fet.va")
amplifier = project.model("amplifier").compile().simulate()

rest = amplifier.operating_point().simulation
network = rest.s_parameters([2.4e9], noise=True)
noise = network.noise()
best = noise.best_source[0]
impedance = 50 * (1 + best) / (1 - best)
print(f"gain {network.decibels(2, 1)[0]:.2f} dB, noise figure {noise.figure[0]:.2f} dB")
print(f"at best {noise.minimum_figure[0]:.2f} dB, from {impedance:.0f} ohm")

wide = rest.s_parameters([0.1e9 * k for k in range(1, 301)])
unstable = [f for f, mu in zip(wide.frequencies, wide.stability().mu) if mu <= 1]
print(f"not stable for certain from {min(unstable) / 1e9:.1f} GHz on")
```

```text
gain 12.98 dB, noise figure 1.59 dB
at best 1.15 dB, from 108-49j ohm
not stable for certain from 29.1 GHz on
```

### Compression

S-parameters know nothing of the size of a signal. For that, the input `signal` gets a wave, and `rustscape periodic` looks for the state that repeats with it. It is the voltage of the source before its 50 ohms, so a peak of `e` can give `e^2/(8*50 Ohm)`: 0.5 V are 0.63 mW, or -2 dBm.

```console
$ rustscape periodic amplifier.scape --verilog fet.va --library packs/rf/models --tone 2.4GHz --harmonics 8 --drive "signal = 0.01 at 2.4GHz" --gain "output.v@1 / signal@1"
repeats with 2.4 GHz, 9 frequencies kept

gain output.v@1 / signal@1: 2.228328, 6.960 dB, 141.43 deg

highest harmonics: 5.0e-15 of the largest; error of the equations: below the tolerance
```

```console
$ rustscape periodic amplifier.scape --verilog fet.va --library packs/rf/models --tone 2.4GHz --harmonics 8 --drive "signal = 0.5 at 2.4GHz" --gain "output.v@1 / signal@1" --power output.v,output.i
repeats with 2.4 GHz, 9 frequencies kept

power of output.v,output.i
product  frequency    power in W   in dBm
      1    2.4 GHz   8.354190e-3    9.219
      2    4.8 GHz   3.926145e-5  -14.060
      3    7.2 GHz   1.036827e-4   -9.843
      4    9.6 GHz   1.847898e-6  -27.333
      5     12 GHz   1.617768e-6  -27.911
      6   14.4 GHz   4.091639e-8  -43.881
      7   16.8 GHz   1.534067e-8  -48.142
      8   19.2 GHz  3.209224e-10  -64.936

gain output.v@1 / signal@1: 1.828025, 5.240 dB, 145.65 deg

highest harmonics: 2.3e-3 of the largest; error of the equations: below the tolerance
```

Half of the voltage of a source arrives at a matched load, so this gain is 6.02 dB below S21. For small signals both agree, and with 0.5 V it has fallen. A series of amplitudes finds where it is 1 dB less:

```python
import math


def dbm(watts):
    return 10 * math.log10(watts / 1e-3)


def available(peak):
    return dbm(peak**2 / (8 * 50))


def answer(peak):
    drive = Drive("signal", peak, 2.4e9)
    state = amplifier.periodic_state(2.4e9, harmonics=8, drives=[drive])
    power = state.power("output.v", "output.i")[state.products.index((1, 0))]
    return dbm(power), dbm(power) - available(peak)


small = answer(1e-3)[1]
low, high = 0.1, 1.0
while high - low > 1e-4:
    middle = (low + high) / 2
    if small - answer(middle)[1] < 1:
        low = middle
    else:
        high = middle
print(f"gain for small signals: {small:.2f} dB")
print(f"1 dB less at {available(low):.2f} dBm in, {answer(low)[0]:.2f} dBm out")
```

```text
gain for small signals: 12.98 dB
1 dB less at -4.24 dBm in, 7.74 dBm out
```

### Intercept of third order

Two signals close to each other give products at `2 f1 - f2` and `2 f2 - f1`, which no filter removes. Two waves for the same input are added:

```console
$ rustscape periodic amplifier.scape --verilog fet.va --library packs/rf/models --tone 2.4GHz --tone 2.41GHz --harmonics 5 --drive "signal = 0.05 at 2.4GHz" --drive "signal = 0.05 at 2.41GHz" --gain "output.v@1,0 / signal@1,0" --gain "output.v@2,-1 / signal@1,0"
repeats with 2.4 GHz and 2.41 GHz, 31 frequencies kept

gain output.v@1,0 / signal@1,0: 2.216947, 6.915 dB, 141.55 deg
gain output.v@2,-1 / signal@1,0: 0.004206, -47.522 dB, -60.48 deg

highest harmonics: 6.1e-5 of the largest; error of the equations: below the tolerance
```

`output.v@2,-1` is the product at 2.39 GHz. It grows three times as fast in decibels as the signals, so on paper both meet half of their distance above the power of one signal. This intercept must be read where the signals are small, so the program tries several sizes:

```python
def intercept(peak):
    drives = [Drive("signal", peak, 2.4e9), Drive("signal", peak, 2.41e9)]
    state = amplifier.periodic_state([2.4e9, 2.41e9], harmonics=5, drives=drives)
    power = state.power("output.v", "output.i")
    signal, product = (dbm(power[state.products.index(own)]) for own in ((1, 0), (2, -1)))
    return signal, product, available(peak) + (signal - product) / 2


for peak in (0.01, 0.02, 0.05, 0.1):
    signal, product, meeting = intercept(peak)
    print(f"{peak} V: {signal:.2f} dBm, {product:.2f} dBm, intercept {meeting:.2f} dBm at the input")
```

```text
0.01 V: -23.04 dBm, -105.52 dBm, intercept 5.22 dBm at the input
0.02 V: -17.03 dBm, -87.45 dBm, intercept 5.21 dBm at the input
0.05 V: -9.11 dBm, -63.54 dBm, intercept 5.18 dBm at the input
0.1 V: -3.22 dBm, -45.37 dBm, intercept 5.05 dBm at the input
```

For a curve whose only bend is a term of third order, the intercept is 9.6 dB above the input at which the gain has lost 1 dB. This transistor comes close to that. With larger signals, terms of higher order join in, and the intercept that they seem to give is wrong.

## A mixer

A diode turns a signal at 2.4 GHz into one at 100 MHz, with an oscillator at 2.3 GHz. Models of diodes often come as SPICE subcircuits, such as this file `diodes.cir`, whose values belong to no real part:

```spice
* diodes.cir
.subckt schottky a k
d1 a k small
.model small d(is=5e-8 rs=6 n=1.05 cjo=0.18p vj=0.35 m=0.5)
.ends
```

Signal and oscillator come through the same port. A coil gives the direct current a way back, and a capacitor and a second coil let only low frequencies through:

```scape
component mixer
    % From 2.4 GHz to 100 MHz with one diode
    inputs
        waves = {0, 'V'}; % the signal and the oscillator
    end
    components(ExternalAccess = observe)
        input = rf.port(port_number = 1);
        back = foundation.electrical.elements.inductor(l = {20, 'nH'});
        diode = diodes.schottky;
        short = foundation.electrical.elements.capacitor(c = {5, 'pF'});
        stop = foundation.electrical.elements.inductor(l = {40, 'nH'});
        output = rf.port(port_number = 2);
        ground = foundation.electrical.elements.reference;
    end
    connections
        connect(waves, input.e);
        connect(input.p, back.p, diode.a);
        connect(diode.k, short.p, stop.p);
        connect(stop.n, output.p);
        connect(input.n, back.n, short.n, output.n, ground.V);
    end
end
```

The oscillator is large and needs many harmonics, the signal is small and needs one:

```console
$ rustscape periodic mixer.scape --library diodes.cir --library packs/rf/models --tone 2.4GHz --tone 2.3GHz --harmonics 1,16 --order 17 --drive "waves = 0.01 at 2.4GHz" --drive "waves = 1 at 2.3GHz" --gain "output.v@1,-1 / waves@1,0" --gain "output.v@0,1 / waves@0,1"
repeats with 2.4 GHz and 2.3 GHz, 50 frequencies kept

gain output.v@1,-1 / waves@1,0: 0.247298, -12.136 dB, -21.13 deg
gain output.v@0,1 / waves@0,1: 0.006749, -43.416 dB, -148.20 deg

highest harmonics: 2.0e-3 of the largest; error of the equations: below the tolerance
```

`output.v@1,-1` is the difference of both frequencies. As both sides have 50 ohms, the gain of power is 6.02 dB more than this ratio of voltages. The second line is the part of the oscillator that still gets to the output. How strong should the oscillator be?

```python
project = Project("mixer.scape")
project.add_library("diodes.cir")
project.add_library("packs/rf/models")
mixer = project.model("mixer").compile().simulate()

for peak in (0.2, 0.5, 1.0, 2.0):
    drives = [Drive("waves", 0.01, 2.4e9), Drive("waves", peak, 2.3e9)]
    state = mixer.periodic_state([2.4e9, 2.3e9], harmonics=[1, 24], order=25, drives=drives)
    gain = state.gain(("output.v", (1, -1)), ("waves", (1, 0)))
    loss = -20 * math.log10(2 * abs(gain))
    print(f"oscillator {available(peak):5.1f} dBm: loss {loss:5.2f} dB")
```

```text
oscillator -10.0 dBm: loss 31.61 dB
oscillator  -2.0 dBm: loss  8.11 dB
oscillator   4.0 dBm: loss  6.12 dB
oscillator  10.0 dBm: loss  5.62 dB
```

A weak oscillator hardly opens the diode, and most of the signal is lost. Above 4 dBm, more of it gains little.

The noise figure of a mixer is not among the answers: `rustscape radio` computes noise around a state of rest, not around one that repeats.

## What is not in these numbers

The parts are as simple as they are written here. A layout adds [lines](radio.md#lines-on-boards), and a coil has a capacitance of its own, which its [Touchstone file](radio.md#touchstone-files) knows.
