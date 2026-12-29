<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# marine.systems

## `driven_generator`

Direct power take-off with a converter
A linear generator whose force a converter sets. With a damping it only takes power from the body. With a stiffness besides, the
converter gives some of it back during a part of each wave, and gets back more later.

**Assumptions:** those of its parts.

**Equations:** the force on the rod is damping v + stiffness x, and a small part besides from the iron. x is zero in the middle.
Energy: the body gives absorbed, and delivered leaves at P and N; both are negative while power flows back. heat is the
power of all losses, without that of the stops.
What the control knows: position and velocity of the rod. The numbers damping and stiffness must be chosen for the waves of
the hour.
Limits: P and N need a source or a store that can also give power.
The default values are round numbers for marine.bodies.round\_float in waves of 8 s.

![Parts and connections of `driven_generator`](diagrams/marine.systems.driven_generator.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |
| `P` | `foundation.electrical.electrical` | P |
| `N` | `foundation.electrical.electrical` | N |

| Output | Unit | Meaning |
| --- | --- | --- |
| `x` | `m` | Position of the rod, x |
| `absorbed` | `W` | Power that the body gives to the rod, Pm |
| `delivered` | `W` | Power that leaves at P and N, Pe |
| `heat` | `W` | Power of the losses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `damping` | `700` | `kN*s/m` | Force for each velocity |
| `stiffness` | `0` | `kN/m` | Force for each displacement; negative for a body with a shorter period than that of the waves |
| `F_max` | `1000` | `kN` | Largest force |
| `K` | `2000` | `V*s/m` | Volts of the generator for each metre per second, or newtons for each ampere |
| `R_winding` | `0.1` | `Ohm` | Resistance of its winding |
| `L` | `10` | `mH` | Inductance of its winding |
| `R_iron` | `300` | `Ohm` | Resistance that stands for the losses in its iron |
| `travel` | `2.5` | `m` | Way from the middle to each stop |
| `P_fixed` | `200` | `W` | Loss of the converter without current |
| `V_drop` | `2` | `V` | Its loss in proportion to the current |
| `R_on` | `5` | `mOhm` | Its loss in proportion to the square of the current |
| `x_start` | `0` | `m` | Position at the start |

| Part | Component | Meaning |
| --- | --- | --- |
| `generator` | [`marine.generators.linear_generator`](marine.generators.md#linear_generator) | at(1, 2) |
| `law` | [`marine.control.damping_and_stiffness`](marine.control.md#damping_and_stiffness) | at(1, 1) |
| `converter` | [`marine.converters.force_converter`](marine.converters.md#force_converter) | at(2, 2) |

Equations:

```scape
connections
    connect(R, generator.R);
    connect(C, generator.C);
    connect(generator.x, law.x, x);
    connect(generator.v, law.v);
    connect(law.F, converter.F);
    connect(generator.p, converter.p);
    connect(generator.n, converter.n, converter.N, N);
    connect(converter.P, P);
    connect(generator.absorbed, absorbed);
    connect(converter.delivered, delivered);
end

equations
    heat == generator.heat + converter.heat;
end
```
