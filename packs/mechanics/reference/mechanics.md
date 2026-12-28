<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# mechanics

## `contact_energy`

Energy that an elastic contact holds
Integral of the spring force of foundation.mechanical.contact\_force over the depth.

```scape
energy = contact_energy(depth, stiffness, soft)
```

## `contact_loss`

Power that an elastic contact loses
That of the damper of foundation.mechanical.contact\_force.

```scape
power = contact_loss(depth, rate, damping, soft)
```
