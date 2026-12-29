<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# marine.bodies

## `radiation`

Damping and added mass of a round float by the waves that it makes
For marine.bodies.round\_float. more comes on top of the added mass at infinite frequency, and radiated is the
damping. w can be a row of frequencies.

**Equations:** radiated = peak (width w)^2/D and more = peak width (w\_peak^2 - w^2)/D with D = (w\_peak^2 - w^2)^2 + (width w)^2.

```scape
[more, radiated] = radiation(w, peak, w_peak, width)
```

## `round_float`

Round body that heaves in deep water, with its waves
A buoy of some 10 m that floats half under water, for a first try of a take-off. It moves only up and down.

**Assumptions:** linear theory, so the motion and the waves are small against the body. The water is deep, and the body
sends its waves evenly to all sides, so the force of the waves follows from its damping. The crest of a wave and its force come at the same
moment, as if the body were small against the length of the wave.

**Equations:** (mass + added) dv/dt = force of the waves - stiffness z - q + force at R. The memory q of the water follows
dq/dt = width (peak v - q) - w\_peak^2 s and ds/dt = q. Its damping has the value peak at w\_peak and falls on both sides;
marine.bodies.radiation has the formula. marine.waves.force has the force of each wave.
Energy: stores that of the motion, of the lift and of the memory. What the waves give counts as a gain, and what goes
away with the waves of the body as a loss.
Limits: the default values are round numbers that belong to no real shape. For a real body, compute coefficients and
let `rustscape waves write` make the component; it has the same port. With the default values, the force
of waves below 0.2 rad/s is larger than stiffness times their height, which is not possible, so do not use these waves.
The run warns when the body moves by more than a fifth of size.
marine.waves.sea gives the numbers of an irregular sea.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.translational.translational` | R |

| Output | Unit | Meaning |
| --- | --- | --- |
| `z` | `m` | Height above the position at rest, z |
| `surface` | `m` | Height of the waves, sea |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `mass` | `270` | `t` | Mass of the body |
| `added` | `130` | `t` | Added mass at infinite frequency |
| `stiffness` | `800` | `kN/m` | Buoyancy by depth |
| `size` | `7` | `m` | Size for the warning about large motions |
| `peak` | `100` | `kN*s/m` | Largest damping by the waves that the body makes |
| `w_peak` | `1.2` | `rad/s` | Frequency at which it is largest |
| `width` | `1.2` | `1/s` | Range of frequencies around it |
| `heights` | `1` | `m` | Amplitude of each wave |
| `frequencies` | `0.7853981633974483` | `rad/s` | Its angular frequency |
| `phases` | `0` | `rad` | Its phase at the start |
| `soft_start` | `0` | `s` | Time over which the waves grow |
| `rho` | `1025` | `kg/m^3` | Density of the water |
| `gravity` | `9.80665` | `m/s^2` | Acceleration of gravity |
| `z_start` | `0` | `m` | Height at the start |
| `forces` | `marine.waves.force(frequencies, radiated, rho, gravity) .* heights` | `kg*m*s^-2` | Amplitude of its force |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `h` | `z_start` | `m` | Height above the position at rest |
| `v` | `0` | `m/s` | Velocity, up |
| `q` | `0` | `N` | Force of the memory of the water |
| `s` | `0` | `N*s` | Its integral |
| `wave` | `0` | `N` | Force of the waves |
| `f` | `0` | `N` | Force at R |

Equations:

```scape
events
    when edge(abs(h) > size / 5)
        far = 1;
    end
end

branches
    f : R.f -> *;
end

intermediates(Access = private)
    grown = if time < soft_start, 0.5 - 0.5 * cos({pi, 'rad'} * time / max(soft_start, {1, 'us'})) else 1 end;
end

intermediates(Access = private, Energy = stored)
    moving = (mass + added) * v^2 / 2 + stiffness * h^2 / 2;
    remembered = (q^2 + w_peak^2 * s^2) / (2 * peak * width);
end

intermediates(Access = private, Energy = lost)
    sent = q^2 / peak - wave * v;
end

equations
    assert(mass > {0, 'kg'} && added >= {0, 'kg'}, 'mass must be greater than 0 kg, and added not less than 0 kg');
    assert(stiffness > {0, 'N/m'}, 'stiffness must be greater than 0 N/m');
    assert(size > {0, 'm'}, 'size must be greater than 0 m');
    assert(peak > {0, 'N*s/m'} && w_peak > {0, 'rad/s'} && width > {0, '1/s'}, 'peak, w_peak and width must be greater than 0');
    assert(all(frequencies > {0, 'rad/s'}), 'frequencies must be greater than 0 rad/s');
    assert(numel(heights) == numel(frequencies) && numel(phases) == numel(frequencies), 'heights, frequencies and phases must have the same number of values');
    assert(soft_start >= {0, 's'}, 'soft_start must be 0 s or more');
    assert(rho > {0, 'kg/m^3'} && gravity > {0, 'm/s^2'}, 'rho and gravity must be greater than 0');
    assert(abs(z_start) <= size / 5 && far < 1, ['The body moves by more than a fifth of ', ...
        'its size; the linear theory is for small motions'], Action = simscape.enum.assert.action.warn);
    v == R.v;
    v == der(h);
    der(q) == width * (peak * v - q) - w_peak^2 * s;
    der(s) == q;
    surface == grown * sum(heights .* cos(frequencies * time + phases));
    wave == grown * sum(forces .* cos(frequencies * time + phases));
    f == (mass + added) * der(v) + stiffness * h + q - wave;
    z == h;
end
```
