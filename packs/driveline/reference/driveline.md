<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline

## `contact`

Two parts with play that touch on either side
x is the position of one part relative to the other, zero in the middle of the play, and v its rate. The push
is positive if x is above the play. Within the play it is zero; beyond it each side is a spring
with a damper, foundation.mechanical.contact\_force. stored is the energy of the springs, and lost the
power of the dampers.

```scape
[push, stored, lost] = contact(x, v, play, stiffness, damping, soft)
```

## `excess`

Largest value of x \* y - z along curves with straight lines
y and z are curves over x. Between two points the product of x and y bends upward if y falls, so it can be larger
there than at both of them. Parts use this to refuse curves that would give more power than they take.

```scape
most = excess(x, y, z)
```
