<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# battery 0.1.0

Battery cells, modules and packs with heat, balancing and ageing

Licence: MIT

## Guides

- [Batteries](guides/start.md)

## [battery.balancing](battery.balancing.md)

| Name | Meaning |
| --- | --- |
| [`bleed_resistor`](battery.balancing.md#bleed_resistor) | Bleed resistor for balancing |
| [`extremes`](battery.balancing.md#extremes) | Lowest and highest of several signals |

## [battery.cells](battery.cells.md)

| Name | Meaning |
| --- | --- |
| [`area_below`](battery.cells.md#area_below) | Integral of a table |
| [`cell`](battery.cells.md#cell) | Battery cell |
| [`fade`](battery.cells.md#fade) | Wear relative to that at the end of life |
| [`lfp_cell`](battery.cells.md#lfp_cell) | Battery cell with iron phosphate |

## [battery.packs](battery.packs.md)

| Name | Meaning |
| --- | --- |
| [`module`](battery.packs.md#module) | Battery module |
| [`pack`](battery.packs.md#pack) | Battery pack |

## [battery.testing](battery.testing.md)

| Name | Meaning |
| --- | --- |
| [`cycler`](battery.testing.md#cycler) | Battery cycler |

## [Examples](examples.md)

- [Balancing of a module with resistors](examples.md#balancing-of-a-module-with-resistors)
- [A pack of two modules with a coolant](examples.md#a-pack-of-two-modules-with-a-coolant)
- [A cell that ages over ten cycles](examples.md#a-cell-that-ages-over-ten-cycles)
- [A cell after half an hour with 5 A](examples.md#a-cell-after-half-an-hour-with-5-a)
- [A cell with iron phosphate that warms up](examples.md#a-cell-with-iron-phosphate-that-warms-up)
- [A module with one weak cell](examples.md#a-module-with-one-weak-cell)
