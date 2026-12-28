<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# marine.control

## `damping_and_stiffness`

Force in proportion to velocity and position
With a damping alone, a take-off only brakes: this is passive control. A stiffness, mostly a negative one, brings a body
closer to its resonance with the waves: this is reactive control, in which power flows back to the body for a part of each wave.

**Assumptions:** position and velocity are measured without error or delay.

**Equations:** F = damping v + stiffness x, but at most F\_max in either direction.
What it knows: only the present motion of the body. It does not know the waves that come. But its two numbers are
best for one period only, so somebody has to choose them for the sea of the hour.
marine.tuning.passive\_damping and marine.tuning.reactive find them.
Limits: a stiffness below minus that of the buoyancy makes the body unstable at rest.

| Input | Unit | Meaning |
| --- | --- | --- |
| `x` | `m` | Position, zero at rest, x |
| `v` | `m/s` | Velocity, v |

| Output | Unit | Meaning |
| --- | --- | --- |
| `F` | `N` | Force that shall brake the body, F |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `damping` | `700` | `kN*s/m` | Force for each velocity |
| `stiffness` | `0` | `kN/m` | Force for each displacement |
| `F_max` | `1000` | `kN` | Largest force |

Equations:

```scape
equations
    assert(F_max > {0, 'N'}, 'F_max must be greater than 0 N');
    assert(damping >= {0, 'N*s/m'}, 'damping must be 0 N*s/m or more');
    F == nozc(min(max(damping * v + stiffness * x, -F_max), F_max));
end
```

## `release_rule`

When a latch lets a body go

| Choice | Value | Meaning |
| --- | --- | --- |
| `after_time` | `1` | After hold\_time |
| `at_force` | `2` | As soon as the force that it holds reaches release\_force |
| `by_signal` | `3` | As soon as the input release is above 0.5 |
