<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Mechanical parts

Motion along a line and around an axis.

- A force or torque is positive if it acts from the first port, `R`, to the second, `C`. The velocity or speed is that of `R` relative to `C`. Their product is therefore the power that flows *into* the part.

## `foundation.mechanical.rotational`

### `rotational.rotational`

**Mechanical rotation.** Connected shafts turn together, and the torques on them add up to zero.

| Variable | Kind | Unit |
|---|---|---|
| `w` | potential | `rad/s` |
| `t` | flow | `N*m` |

## `foundation.mechanical.translational`

### `translational.translational`

**Mechanical translation.** Connected points move together, and the forces on them add up to zero.

| Variable | Kind | Unit |
|---|---|---|
| `v` | potential | `m/s` |
| `f` | flow | `N` |
