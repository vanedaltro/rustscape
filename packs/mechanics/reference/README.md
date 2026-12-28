<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# mechanics 0.1.0

Springs, dampers, mounts, linkages, cams, ropes, guides and stops

Licence: MIT

Uses: driveline 0.1.0

## Guides

- [Springs, linkages, ropes and guides](guides/start.md)

## [mechanics](mechanics.md)

| Name | Meaning |
| --- | --- |
| [`contact_energy`](mechanics.md#contact_energy) | Energy that an elastic contact holds |
| [`contact_loss`](mechanics.md#contact_loss) | Power that an elastic contact loses |
| [`contact_push`](mechanics.md#contact_push) | Force of an elastic contact that never pulls |

## [mechanics.dampers](mechanics.dampers.md)

| Name | Meaning |
| --- | --- |
| [`shock_absorber`](mechanics.dampers.md#shock_absorber) | Shock absorber |

## [mechanics.data\_sheets](mechanics.data_sheets.md)

| Name | Meaning |
| --- | --- |
| [`coil_spring`](mechanics.data_sheets.md#coil_spring) | Rate and stress of a coil spring from its size |
| [`damped_stop`](mechanics.data_sheets.md#damped_stop) | Damping of a stop for a mass that arrives |
| [`gas_spring`](mechanics.data_sheets.md#gas_spring) | Force, friction and gas of a gas spring from the forces of its data sheet |
| [`rubber_mount`](mechanics.data_sheets.md#rubber_mount) | Further stiffness and relaxation of a rubber mount from its dynamic values |
| [`torsion_spring`](mechanics.data_sheets.md#torsion_spring) | Rate and stress of a coil spring that is twisted by its legs |
| [`tuned_damper`](mechanics.data_sheets.md#tuned_damper) | Best frequency and damping of a tuned damper |

## [mechanics.guides](mechanics.guides.md)

| Name | Meaning |
| --- | --- |
| [`damped_stop`](mechanics.guides.md#damped_stop) | Damped stop |
| [`linear_guide`](mechanics.guides.md#linear_guide) | Linear guide |

## [mechanics.linkages](mechanics.linkages.md)

| Name | Meaning |
| --- | --- |
| [`cam`](mechanics.linkages.md#cam) | Cam with follower |
| [`four_bar`](mechanics.linkages.md#four_bar) | Four-bar linkage |
| [`geneva`](mechanics.linkages.md#geneva) | Geneva drive |
| [`motion`](mechanics.linkages.md#motion) | How a cam lifts its follower |
| [`ratchet`](mechanics.linkages.md#ratchet) | Ratchet |
| [`scotch_yoke`](mechanics.linkages.md#scotch_yoke) | Scotch yoke |
| [`slider_crank`](mechanics.linkages.md#slider_crank) | Slider crank |
| [`toggle`](mechanics.linkages.md#toggle) | Toggle |

## [mechanics.mounts](mechanics.mounts.md)

| Name | Meaning |
| --- | --- |
| [`rubber_mount`](mechanics.mounts.md#rubber_mount) | Rubber mount |
| [`tuned_damper`](mechanics.mounts.md#tuned_damper) | Tuned damper |

## [mechanics.ropes](mechanics.ropes.md)

| Name | Meaning |
| --- | --- |
| [`capstan`](mechanics.ropes.md#capstan) | Capstan |
| [`counterweight`](mechanics.ropes.md#counterweight) | Counterweight |
| [`pulley_block`](mechanics.ropes.md#pulley_block) | Pulley block |
| [`rope`](mechanics.ropes.md#rope) | Rope |
| [`tension`](mechanics.ropes.md#tension) | Force of a rope that is stretched by x |

## [mechanics.springs](mechanics.springs.md)

| Name | Meaning |
| --- | --- |
| [`coil_spring`](mechanics.springs.md#coil_spring) | Coil spring |
| [`constant_force_spring`](mechanics.springs.md#constant_force_spring) | Constant-force spring |
| [`curve_spring`](mechanics.springs.md#curve_spring) | Spring with a measured curve |
| [`disc_spring`](mechanics.springs.md#disc_spring) | Disc springs |
| [`gas_spring`](mechanics.springs.md#gas_spring) | Gas spring |
| [`leaf_spring`](mechanics.springs.md#leaf_spring) | Leaf spring |
| [`preloaded_spring`](mechanics.springs.md#preloaded_spring) | Preloaded spring |
| [`wound_wire`](mechanics.springs.md#wound_wire) | Rate of a coil spring, and its shear stress for each newton |

## [mechanics.systems](mechanics.systems.md)

| Name | Meaning |
| --- | --- |
| [`press`](mechanics.systems.md#press) | Press with a feeding table |

## [Examples](examples.md)

- [Press with a feeding table](examples.md#press-with-a-feeding-table)
- [Crank that passes its dead points](examples.md#crank-that-passes-its-dead-points)
- [Pulley block that lifts 100 kg](examples.md#pulley-block-that-lifts-100-kg)
- [Table that turns in steps](examples.md#table-that-turns-in-steps)
- [Load on a gas spring](examples.md#load-on-a-gas-spring)
- [Lift with a counterweight](examples.md#lift-with-a-counterweight)
- [Capstan that draws a load](examples.md#capstan-that-draws-a-load)
- [Machine that a tuned damper calms](examples.md#machine-that-a-tuned-damper-calms)
- [Slide that is stopped softly](examples.md#slide-that-is-stopped-softly)
- [Clamp with a toggle](examples.md#clamp-with-a-toggle)
- [Valve on a cam](examples.md#valve-on-a-cam)
- [Ratchet that holds a load](examples.md#ratchet-that-holds-a-load)
- [Wiper with a four-bar linkage](examples.md#wiper-with-a-four-bar-linkage)
