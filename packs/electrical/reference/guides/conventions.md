# Conventions

What all parts of this package have in common. Each page of a part has its equations, its assumptions and what it does not cover.

## Signs

- A device or load counts current and power positive if they enter it. A machine is a motor while its power is positive, and a generator otherwise.
- A three-phase voltage without further words is the effective value between two phases, as on a type plate. `amp` of a sine wave is its peak.
- Reactive power is positive for a current that lags behind its voltage.
- Heat leaves a part through `H`. What enters the electrical and mechanical ports and is not stored is exactly what leaves there. Connect `H` to a [thermal network](../electrical.thermal.md#cauer_network) or to a constant temperature.
- The torque `t_e` of a machine drives its rotor `R` forward against its case `C`.

## The frame of the rotor

Machines, and the signals that control them, use one transform, that of [rotor_from_phases](../electrical.frames.md#rotor_from_phases):

```text
d =  sqrt(2/3) (x_1 cos(theta) + x_2 cos(theta - 2 pi/3) + x_3 cos(theta + 2 pi/3))
q = -sqrt(2/3) (x_1 sin(theta) + x_2 sin(theta - 2 pi/3) + x_3 sin(theta + 2 pi/3))
0 = (x_1 + x_2 + x_3)/sqrt(3)
```

It keeps power the same, so no formula has a factor of 3/2. Balanced phases with the peak X become a vector of the length sqrt(3/2) X. Many books use another scale, in which this vector has the length X: their currents and voltages are those of this package times sqrt(2/3), and their torque has the factor 3/2. Resistances, inductances and the flux `psi_m` of a phase, which is a peak, are the same in both.

The d axis points along the flux of the magnets or of the field winding, and the q axis is a quarter of an electrical turn ahead of it. `theta` is the electrical angle of the d axis ahead of phase 1.

## One converter, three degrees of detail

The full bridge and the bridges with two and three levels have the same ports in all forms, and `model` chooses how they work:

| [fidelity](../electrical.converters.md#fidelity) | Shows | Costs |
|---|---|---|
| `averaged` | Averages over a period of the carrier, and the average losses | Large steps |
| `switching` | Every pulse, its harmonics and the losses of each edge | Some steps for each edge |
| `detailed` | Single devices with dead time, tail and recovery currents | Steps below a microsecond |

The first two differ by less than 2 % over a period of the output. The third gives a lower voltage by about `t_dead*f_sw` of the direct voltage. Use it for some periods of the carrier.

The [modular multilevel converter](../electrical.converters.md#modular_multilevel) has the first two. The dual active bridge has them as two parts with the same ports. The other isolated converters and those with thyristors have only pulses, and their switches change at once. [Choose a converter](choose-a-converter.md) says which one suits what.

Connect one point of the direct voltage, or the neutral point on the side of the phases, to ground. A capacitor between converter and load needs no ground of its own if the grid has one.

The tables have voltages and energies as a datasheet has them. A MOSFET whose channel conducts backwards has the same table for `V_switch` and `V_diode`, with voltages in proportion to the current; the example `motor_drive` does this.

## Start

A machine starts at rest, and an ideal drive that holds its speed contradicts this. Give the machine the speed of its drive, as in `m = electrical.machines.induction(w_rotor.value = {150, 'rad/s'});`. Otherwise the start is a compromise, and a warning says so.

## Networks

The networks calculate waves. After the start they settle into sine waves, and [effective](../electrical.networks.md#effective), [ahead](../electrical.networks.md#ahead) and [power_meter](../electrical.networks.md#power_meter) read constant values from them without waiting for a period. A load flow is therefore a run until nothing changes.

Loads, lines, machines and transformers contain nothing that depends on the time itself. Their reactances belong to a parameter `frequency`, so the same parts suit a calculation with phasors. Only sources know the time.

A line with capacitance swings with its inductance, faster the shorter it is. Set `B` to zero for short lines.

## Defaults

The default values are typical of a class of products that each page names. They describe no product of a manufacturer. Replace them with those of your datasheet.
