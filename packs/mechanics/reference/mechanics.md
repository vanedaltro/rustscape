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
What mechanics.contact\_push takes up and does not store. Where something leaves so quickly that the force is
zero, the contact keeps nothing of its energy, so that counts as lost too.

```scape
power = contact_loss(depth, rate, stiffness, damping, soft)
```

## `contact_push`

Force of an elastic contact that never pulls
That of foundation.mechanical.contact\_force, but zero where its damper would hold back what leaves the contact
quickly.

```scape
push = contact_push(depth, rate, stiffness, damping, soft)
```
