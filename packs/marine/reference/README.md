<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# marine 0.1.0

Power take-off of wave energy converters: linear and rotary generators, hydraulics, and their control

Licence: MIT

Uses: electrical 0.1.0, fluid\_power 0.1.0

## Guides

- [Power from waves](guides/start.md)

## [marine.bodies](marine.bodies.md)

| Name | Meaning |
| --- | --- |
| [`radiation`](marine.bodies.md#radiation) | Damping and added mass of a round float by the waves that it makes |
| [`round_float`](marine.bodies.md#round_float) | Round body that heaves in deep water, with its waves |

## [marine.brakes](marine.brakes.md)

| Name | Meaning |
| --- | --- |
| [`latch`](marine.brakes.md#latch) | Brake that latches a body |

## [marine.control](marine.control.md)

| Name | Meaning |
| --- | --- |
| [`damping_and_stiffness`](marine.control.md#damping_and_stiffness) | Force in proportion to velocity and position |
| [`release_rule`](marine.control.md#release_rule) | When a latch lets a body go |

## [marine.converters](marine.converters.md)

| Name | Meaning |
| --- | --- |
| [`force_converter`](marine.converters.md#force_converter) | Converter that makes a generator brake with a wanted force |

## [marine.generators](marine.generators.md)

| Name | Meaning |
| --- | --- |
| [`linear_generator`](marine.generators.md#linear_generator) | Linear generator |
| [`rotary_generator`](marine.generators.md#rotary_generator) | Slow rotary generator |

## [marine.hydraulics](marine.hydraulics.md)

| Name | Meaning |
| --- | --- |
| [`take_off`](marine.hydraulics.md#take_off) | Hydraulic power take-off |

## [marine.sensors](marine.sensors.md)

| Name | Meaning |
| --- | --- |
| [`power_meter`](marine.sensors.md#power_meter) | Power that passes a line, and its mean |

## [marine.systems](marine.systems.md)

| Name | Meaning |
| --- | --- |
| [`driven_generator`](marine.systems.md#driven_generator) | Direct power take-off with a converter |

## [marine.tuning](marine.tuning.md)

| Name | Meaning |
| --- | --- |
| [`hold_time`](marine.tuning.md#hold_time) | First value for the time for which a latch holds a body |
| [`load_resistance`](marine.tuning.md#load_resistance) | Resistor with which a generator has a wanted damping |
| [`memory_at`](marine.tuning.md#memory_at) | Added mass and damping of a memory at one frequency |
| [`most_power`](marine.tuning.md#most_power) | Largest mean power that one body can take from a regular wave |
| [`passive_damping`](marine.tuning.md#passive_damping) | Best damping of a take-off that only brakes, for one body in one regular wave |
| [`reactive`](marine.tuning.md#reactive) | Best damping and stiffness of a take-off without losses, for one body in one regular wave |

## [marine.waves](marine.waves.md)

| Name | Meaning |
| --- | --- |
| [`force`](marine.waves.md#force) | Force of a wave of 1 m amplitude on a round body in heave |
| [`sea`](marine.waves.md#sea) | Waves of an irregular sea after Pierson and Moskowitz |

## [Examples](examples.md)

- [Hydraulics in an irregular sea](examples.md#hydraulics-in-an-irregular-sea)
- [A buoy with a linear generator and a resistor](examples.md#a-buoy-with-a-linear-generator-and-a-resistor)
- [A buoy with cylinder, accumulators and motor](examples.md#a-buoy-with-cylinder-accumulators-and-motor)
- [A flap on a hinge with a rotary generator](examples.md#a-flap-on-a-hinge-with-a-rotary-generator)
- [A flap that pushes a cylinder](examples.md#a-flap-that-pushes-a-cylinder)
- [A buoy that a brake holds for a part of each wave](examples.md#a-buoy-that-a-brake-holds-for-a-part-of-each-wave)
- [A buoy that its generator brings closer to resonance](examples.md#a-buoy-that-its-generator-brings-closer-to-resonance)
