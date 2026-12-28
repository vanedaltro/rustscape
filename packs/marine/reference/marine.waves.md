<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# marine.waves

## `force`

Force of a wave of 1 m amplitude on a round body in heave
For deep water, where w^2 depth is more than 3 gravity. radiated is the damping of the body at w.

**Equations:** the relation of Haskind for a body that sends its waves evenly to all sides,
amplitude = sqrt(2 rho gravity^3 radiated/w^3).

```scape
amplitude = force(w, radiated, rho, gravity)
```

## `sea`

Waves of an irregular sea after Pierson and Moskowitz
significant is the significant height, peak the period of the peak and count the number of waves. The results are
amplitudes, angular frequencies and phases.

**Equations:** all waves have the same energy, so each has the amplitude significant/sqrt(8 count). The energy above the frequency w is
the share 1 - exp(-1.25 (w\_peak/w)^4), and each wave stands in the middle of its part.
The phases follow the fractions of the golden ratio. They look random but are always the same.
Limits: this is one sea. For others, with a seed, other spectra and water that is not deep, use
`rustscape waves write --sea`. With few waves the sea soon repeats itself nearly.

```scape
[heights, frequencies, phases] = sea(significant, peak, count)
```
