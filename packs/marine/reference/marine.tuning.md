<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# marine.tuning

## `hold_time`

First value for the time for which a latch holds a body
The arguments are those of marine.tuning.passive\_damping.

**Equations:** half of what the period of the wave is longer than that of the body, (2 pi/w - 2 pi
sqrt(inertia/stiffness))/2. Then the velocity is in step with the force of the wave.

```scape
time_held = hold_time(w, inertia, stiffness)
```

## `load_resistance`

Resistor with which a generator has a wanted damping
For marine.generators.linear\_generator, or the rotary one, in waves that are slow against L/R of the circuit.

**Equations:** damping = K^2 (1/R\_iron + 1/(R\_winding + R\_load)).

```scape
R_load = load_resistance(damping, K, R_winding, R_iron)
```

## `memory_at`

Added mass and damping of a memory at one frequency
For the matrices that `rustscape waves write` puts into a body. added comes on top of the added mass at infinite
frequency.

**Equations:** with x' = change x + feel v and the force give x, the answer to v = exp(i w t) is
give (i w - change)^-1 feel = damping + i w added.

```scape
[added, damping] = memory_at(w, change, feel, give)
```

## `most_power`

Largest mean power that one body can take from a regular wave
force is the amplitude of the force of the wave.

**Equations:** power = force^2/(8 radiated). No control of a linear body can do better.

```scape
power = most_power(force, radiated)
```

## `passive_damping`

Best damping of a take-off that only brakes, for one body in one regular wave
inertia is the mass with the added mass at the frequency w, stiffness that of the buoyancy and radiated the
damping by the waves that the body makes.

**Equations:** damping = sqrt(radiated^2 + (w inertia - stiffness/w)^2), the size of the impedance of the body.

```scape
damping = passive_damping(w, inertia, stiffness, radiated)
```

## `reactive`

Best damping and stiffness of a take-off without losses, for one body in one regular wave
The arguments are those of marine.tuning.passive\_damping.

**Equations:** damping = radiated and own\_stiffness = w^2 inertia - stiffness, so that the body is in resonance. A
take-off with losses needs less stiffness and more damping. Search these with `rustscape optimise`.

```scape
[damping, own_stiffness] = reactive(w, inertia, stiffness, radiated)
```
