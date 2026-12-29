# Power from waves

A buoy or a flap moves in the waves, and a power take-off turns this motion into electricity. This package has generators, hydraulics, brakes and control for that, built from the library and from the packages `electrical` and `fluid_power`.

```toml
[dependencies]
marine = { version = "0.1", path = "../marine" }
```

`rustscape package install` also installs the other two. The tutorial `docs/tutorial/wave-energy.md` builds a whole converter with this package, from the wave to the grid.

## A buoy with a generator

```sh
rustscape run packs/marine/examples/buoy_with_generator.scape --stop "40 s" --record float.z --record meter.mean -o buoy.csv
```

A float of 270 t heaves in a wave that is 2 m high and comes every 8 s. A linear generator brakes it and feeds a resistor. After some waves, the resistor gets 76 kW on average, and the float moves by 0.62 m up and down.

All examples end in a `meter` with the mean of the power, and all run in a few seconds:

| Example | Shows | Mean power |
|---|---|---|
| `buoy_with_generator` | The best resistor for a regular wave, 2 m high | 76 kW |
| `buoy_with_hydraulics` | The same wave with a cylinder, accumulators and a motor | 81 kW |
| `buoy_in_a_sea` | The hydraulics in an irregular sea with a significant height of 2 m | 30 kW |
| `reactive_buoy` | A converter that moves the float closer to resonance, in a wave 0.8 m high | 44 kW |
| `latched_buoy` | A brake that holds the float at each end of its way, in a wave 1 m high | 52 kW |
| `flap_with_generator`, `flap_with_hydraulics` | A flap on a hinge | 87 kW, 78 kW |

Do not compare the rows with each other: most waves differ, and power grows with the square of their height. The first two have the same wave, and there the hydraulics deliver more than the best resistor. That is no mistake: the pressure pushes back with an almost constant force, so the float stops at each end of its way until the wave is strong enough. This works a little like latching, below.

## The parts

| Part | Does |
|---|---|
| [`linear_generator`](../marine.generators.md#linear_generator), [`rotary_generator`](../marine.generators.md#rotary_generator) | A machine without a gear, for a buoy and for a flap: winding, iron losses and end stops |
| [`force_converter`](../marine.converters.md#force_converter) | Gives such a machine the force that is wanted, with power in both directions |
| [`driven_generator`](../marine.systems.md#driven_generator) | Generator, converter and control in one part |
| [`take_off`](../marine.hydraulics.md#take_off) | Cylinder, check valves, two accumulators, relief valve, motor and generator |
| [`damping_and_stiffness`](../marine.control.md#damping_and_stiffness) | The force from velocity and position |
| [`latch`](../marine.brakes.md#latch) | The brake that holds a body, with three rules for letting go |
| [`power_meter`](../marine.sensors.md#power_meter) | Power, and its mean over a window |
| [`round_float`](../marine.bodies.md#round_float) | A round body with its waves, for a first try |

All take-offs have a translational port `R` and a case `C`, or rotational ones for `rotary_generator`. Connect `C` to the ground with `connect(x.C, *)`, or to the other body. The outputs `absorbed`, `delivered` and `heat` are powers.

## Your own body

`round_float` belongs to no real shape. For a real one, compute coefficients and let rustscape write the body, as the guide on bodies in water (`docs/water.md`) explains:

```sh
rustscape waves write docs/examples/water/sphere --repair --error 0.03 --sea jonswap --height "2 m" --period "8 s" --soft-start "16 s" -o ball.scape
```

`ball` has the same port `R`. A mechanism (`docs/multibody.md`) works as well: `joint` makes a port of a slide or a hinge, and `line` one between two points, such as a cylinder that a flap pushes. Then `x_start` of the take-off has to fit the body at the start.

The [functions in `tuning`](../marine.tuning.md#passive_damping) need the added mass and the damping at the frequency of the wave. [`memory_at`](../marine.tuning.md#memory_at) computes both from the matrices `change`, `feel` and `give` in the text of `ball`. Add its first result to `mass + added`.

A body that `rustscape waves write` makes says what it stores and what the waves give and take, so `rustscape run --energy` accounts for all energy from the waves to the load. Without `--soft-start` the waves begin at once, and the first swings are those of a push that no sea has.

## Which control

**Passive.** The force is a damping times the velocity. In one regular wave, the best damping is `sqrt(R^2 + (w (m + A) - k/w)^2)`, where `R` is the damping by the waves that the body makes. `passive_damping` has this formula, and `load_resistance` finds the resistor that gives a generator this damping.

**Reactive.** The force also has a negative stiffness, which brings the body closer to resonance. Without losses the limit is `F^2/(8 R)` for the force `F` of the wave, and no control of a linear body gets more. Real machines get less, because power flows back and forth and each ampere heats the winding. In the example, the best damping alone delivers 12 kW, and reactive control 44 kW. The float then moves by 1.0 m in a wave with an amplitude of 0.4 m, so this is for small waves only.

**Latching.** A brake holds the body when its velocity crosses zero, and lets go later. It helps when the waves are longer than the period of the body, 4.8 s here, and needs no power. In a regular wave of 8 s, the float gives 2.9 times what it gives with the best damping.

The formulas are for one regular wave. For losses, limits and irregular seas, search instead:

```sh
rustscape optimise packs/marine/examples/reactive_buoy.scape --stop "80 s" --vary "take_off.damping = 60 .. 600 kN*s/m from 150 kN*s/m" --vary "take_off.stiffness = -600 .. 0 kN/m from -430 kN/m" --goal "largest meter.mean" --limit "max(float.z) <= 1.4 m" --starts 1
```

This takes some seconds and finds 55 kW, with the float at the limit.

## The energy of a year

One sea says little about a site. Put its seas into a table, with height, period and hours in a year, and let `rustscape site` compute the mean power in each and the energy of the year:

```sh
rustscape site packs/marine/examples/reactive_buoy.scape --table docs/examples/water/site.csv --sea regular
```

It lists `absorbed`, which is taken from the waves, and `delivered` for each state. With `--vary` it searches the settings with the most energy in a year. Regular waves are for a quick look: they carry twice the energy of a sea with the same significant height. For the real seas leave out `--sea regular`; that takes much longer, because each state gets several long runs. The guide on bodies in water (`docs/water.md`) says how sure the means are.

### What the control knows

A real control does not know the waves that have not arrived yet. No part of this package looks at them:

| Control | Uses while it runs | Somebody has to choose before |
|---|---|---|
| `damping_and_stiffness` | Position and velocity of the rod | Damping and stiffness |
| `latch`, rule `after_time` | The velocity and a clock | `hold_time` |
| `latch`, rule `at_force` | The velocity and the force on the brake | `release_force` |
| `latch`, rule `by_signal` | The velocity and your signal | Your rule |

But **the numbers chosen before know the sea of the run**. The best damping for a wave of 8 s is found by somebody who knows that 8 s are coming, and a search over a whole irregular sea has seen all of it. Choose the numbers from one sea and judge them in another, for example with another `--seed`. A signal for `by_signal` that comes from the future of the waves needs a forecast that no buoy has.

In one irregular sea of 1.2 m and 8 s, one fixed `hold_time` of 1.2 s gave 1.6 times the power of the best resistor. Both numbers were chosen for this sea, so expect less.

## Traps

- The hydraulics hold the body like dry friction. In small waves the cylinder does not move at all, and no power comes out. Lower `p_high_start` and `p_gas_high` for these, or raise `load`.
- The low accumulator has to hold the oil that the high one takes up. With a `p_low_start` close to `p_gas_low` it runs empty. The run warns then, and what comes after is wrong.
- The accumulators need a minute or more to find their pressure. A shorter run still shows some of `p_high_start`.
- With the rule `at_force`, a `release_force` above the largest force of the waves holds the body for ever.
- The end stops protect the machine. A run warns when they are met, and what comes after is only roughly right.
- A `constant_force` or a wave that begins at full height gives a jump at the start. Use `soft_start`.
- `driven_generator` needs a line that also gives power, such as a battery or a grid, and not a resistor.

## What linear theory does not cover

The bodies here follow linear theory: small waves and small motions around the position at rest. **Control brings a body into large motions, where this theory is worst.** The power of a reactive or latched body is therefore more likely too high than too low.

Not covered are

- the shape of the body above and below the surface, once it moves by more than a fifth of its size: the run warns then,
- friction and eddies of the water, which grow with the square of the velocity. A mechanism can have drag,
- waves that break, slam or wash over the body, and a body that leaves the water,
- slow forces that push a body away. The bodies here move up and down only, so nothing has to hold them. A mechanism that floats freely can have moorings, also chains that move by themselves: the guide on bodies in water (`docs/water.md`) has an example,
- other bodies nearby, unless their coefficients were computed together.

## How it was checked

The tests are in `crates/rustscape/tests/pack_marine`.

- In every example, what the take-off absorbs equals what it delivers, loses and stores, within 0.1 % of the absorbed energy. The same holds for a sphere from NEMOH in an irregular sea, for its take-offs.
- A search by `rustscape optimise` finds the best damping in waves of 4, 5.5 and 8 s within 1 % of the formula. For the generator with a converter, the formula contains the small mass that the controller of the current adds, 1.6 t.
- Reactive control without losses reaches `F^2/(8 R)` within 0.1 %, and other numbers get less.
- Latching agrees with a separate program that integrates the same equations from event to event, within 0.01 % of the power.
- Speed and pressure of the hydraulic motor in a steady cycle follow from the balance of flow and torque within 0.5 %, and the ripple of the pressure from the volume of the gas within 3 %.
- The power that the hydraulics take from the float agrees within 1 % with a separate program for cylinder, valves and gas. It is more than the best damper gets.
- The hydraulics start without help from all positions and pressures that were tried. The check valves open gradually and make no events.
- A mechanism with a port and the component move alike.

This compares calculations with each other. No real converter was measured, and the defaults are round numbers and not those of a product.

## What is missing

Three phases and pulses in the generators: `electrical.converters.full_bridge` and the machines of the package `electrical` have them. The mass of the moving magnets, which you add to the body. Forces that pull the magnets to the teeth, iron that saturates, and temperatures of windings and oil. Bubbles in oil at low pressure: a run stops with an error when a cylinder moves faster than the check valves can fill it. Control with a forecast of the waves, turbines in air, and pumps for water.
