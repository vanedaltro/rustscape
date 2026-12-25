<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electrical.signals

## `from_rotor_frame`

Three phases from values along the axes of a rotor
The inverse of to\_rotor\_frame, for the control of machines and converters.

**Assumptions:** the transform is the power-invariant one of
electrical.frames.phases\_from\_rotor, which all machines of this package use.
The q axis is a quarter of a turn ahead of the d axis.

**Equations:** x\_k = sqrt(2/3) (d cos(theta\_k) - q sin(theta\_k)) + y\_0/sqrt(3) for
y = \[d, q, 0\], with theta\_k = theta - (k - 1) 2 pi/3

| Input | Unit | Meaning |
| --- | --- | --- |
| `y` | `1 by 3 array` | y |
| `theta` | `rad` | theta |

| Output | Unit | Meaning |
| --- | --- | --- |
| `x` | `1 by 3 array` | x |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `like` | `1` | any | Any value with the unit of the signals, such as {1, 'A'} |

Equations:

```scape
equations
    x == electrical.frames.phases_from_rotor(y, theta);
end
```

## `three_phase_sine`

Three sine waves
Signals for the three phases of a converter, each a third of a period after
the one before.

**Assumptions:** symmetric.

**Equations:** y\_k = amp sin(2 pi frequency t + shift - (k - 1) 2 pi/3)

| Output | Unit | Meaning |
| --- | --- | --- |
| `y` | `1 by 3 array` | y |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `amp` | `0.9` | any | Peak value; its unit is that of the signal |
| `frequency` | `50` | `Hz` | Frequency |
| `shift` | `0` | `deg` | Phase of the first signal at the start of the run |

Equations:

```scape
equations
    assert(frequency >= {0, 'Hz'}, 'frequency must be 0 Hz or more');
    y == amp * sin(2 * pi * frequency * time + shift - [0, 2 * pi / 3, 4 * pi / 3]);
end
```

## `to_rotor_frame`

Three phases seen from a rotor
Turns three phase signals into values along the d and q axes of a rotor and
the value 0 that all phases have in common, for the control of machines and
converters.

**Assumptions:** the transform is the power-invariant one of
electrical.frames.rotor\_from\_phases, which all machines of this package use.
The q axis is a quarter of a turn ahead of the d axis.

**Equations:** y = \[d, q, 0\] with d = sqrt(2/3) sum of x\_k cos(theta\_k),
q = -sqrt(2/3) sum of x\_k sin(theta\_k), 0 = (x\_1 + x\_2 + x\_3)/sqrt(3) and
theta\_k = theta - (k - 1) 2 pi/3. Balanced signals with the peak X have the
length sqrt(3/2) X.

| Input | Unit | Meaning |
| --- | --- | --- |
| `x` | `1 by 3 array` | x |
| `theta` | `rad` | theta |

| Output | Unit | Meaning |
| --- | --- | --- |
| `y` | `1 by 3 array` | y |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `like` | `1` | any | Any value with the unit of the signals, such as {1, 'A'} |

Equations:

```scape
equations
    y == electrical.frames.rotor_from_phases(x, theta);
end
```
