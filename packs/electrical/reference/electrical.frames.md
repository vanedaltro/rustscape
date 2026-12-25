<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electrical.frames

## `phases_from_rotor`

Power-invariant transform from the frame of a rotor to three phases
The inverse of electrical.frames.rotor\_from\_phases: y is \[d, q, 0\], theta the
electrical angle of the d axis ahead of the axis of phase 1, and
x\_k = sqrt(2/3) (d cos(theta\_k) - q sin(theta\_k)) + y\_0/sqrt(3)
with theta\_k = theta - (k - 1) 2 pi/3.

```scape
x = phases_from_rotor(y, theta)
```

## `rotor_from_phases`

Power-invariant transform from three phases to the frame of a rotor
x has one value for each phase and theta is the electrical angle of the d axis
of the rotor ahead of the axis of phase 1. The result is \[d, q, 0\], where the
q axis is a quarter of a turn ahead of the d axis:
d = sqrt(2/3) (x\_1 cos(theta) + x\_2 cos(theta - 2 pi/3) + x\_3 cos(theta + 2 pi/3))
q = -sqrt(2/3) (x\_1 sin(theta) + x\_2 sin(theta - 2 pi/3) + x\_3 sin(theta + 2 pi/3))
0 = (x\_1 + x\_2 + x\_3)/sqrt(3)
The transform is a rotation: lengths and power stay the same, so
v\_d i\_d + v\_q i\_q + v\_0 i\_0 = v\_1 i\_1 + v\_2 i\_2 + v\_3 i\_3 without a factor of
3/2. Balanced phases with the peak X have the length sqrt(3/2) X, which is the
effective value between two phases.

```scape
y = rotor_from_phases(x, theta)
```
