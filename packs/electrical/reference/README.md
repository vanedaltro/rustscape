<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electrical 0.1.0

Power semiconductors, converters, machines and three-phase networks

Licence: MIT

## Guides

- [Choose a converter](guides/choose-a-converter.md)
- [Conventions](guides/conventions.md)

## [electrical.converters](electrical.converters.md)

| Name | Meaning |
| --- | --- |
| [`averaged_cell_arm`](electrical.converters.md#averaged_cell_arm) | Arm with cells, averaged |
| [`averaged_dual_active_bridge`](electrical.converters.md#averaged_dual_active_bridge) | Dual active bridge, averaged |
| [`averaged_half_bridge`](electrical.converters.md#averaged_half_bridge) | Half bridge, averaged |
| [`averaged_three_level_leg`](electrical.converters.md#averaged_three_level_leg) | Leg with three levels, averaged |
| [`cell_balance`](electrical.converters.md#cell_balance) | Which cells of an arm are inserted |
| [`cell_pulses`](electrical.converters.md#cell_pulses) | How the number of inserted cells follows a signal |
| [`detailed_half_bridge`](electrical.converters.md#detailed_half_bridge) | Half bridge from single devices |
| [`detailed_three_level_leg`](electrical.converters.md#detailed_three_level_leg) | Leg with three levels from single devices |
| [`fidelity`](electrical.converters.md#fidelity) | How closely a converter is modelled |
| [`full_bridge`](electrical.converters.md#full_bridge) | Full bridge |
| [`llc_converter`](electrical.converters.md#llc_converter) | Resonant converter with two coils and a capacitor (LLC) |
| [`modular_multilevel`](electrical.converters.md#modular_multilevel) | Modular multilevel converter |
| [`multilevel_leg`](electrical.converters.md#multilevel_leg) | Leg of a modular multilevel converter |
| [`phase_shifted_full_bridge`](electrical.converters.md#phase_shifted_full_bridge) | Full bridge with shifted phases, transformer and rectifier |
| [`pulse_generator`](electrical.converters.md#pulse_generator) | Pulses for the two switches of a half bridge |
| [`switching_cell_arm`](electrical.converters.md#switching_cell_arm) | Arm with cells and pulses |
| [`switching_dual_active_bridge`](electrical.converters.md#switching_dual_active_bridge) | Dual active bridge with pulses |
| [`switching_half_bridge`](electrical.converters.md#switching_half_bridge) | Half bridge with pulses |
| [`switching_three_level_leg`](electrical.converters.md#switching_three_level_leg) | Leg with three levels and pulses |
| [`three_level`](electrical.converters.md#three_level) | Three-phase bridge with three levels |
| [`thyristor_bridge`](electrical.converters.md#thyristor_bridge) | Thyristor bridge with six pulses |
| [`twelve_pulse_bridge`](electrical.converters.md#twelve_pulse_bridge) | Thyristor bridge with twelve pulses |
| [`two_level`](electrical.converters.md#two_level) | Three-phase bridge with two levels |

## [electrical.frames](electrical.frames.md)

| Name | Meaning |
| --- | --- |
| [`phases_from_rotor`](electrical.frames.md#phases_from_rotor) | Power-invariant transform from the frame of a rotor to three phases |
| [`rotor_from_phases`](electrical.frames.md#rotor_from_phases) | Power-invariant transform from three phases to the frame of a rotor |

## [electrical.machines](electrical.machines.md)

| Name | Meaning |
| --- | --- |
| [`dc_permanent_magnet`](electrical.machines.md#dc_permanent_magnet) | Direct-current machine with permanent magnets |
| [`dc_wound`](electrical.machines.md#dc_wound) | Direct-current machine with a field winding |
| [`induction`](electrical.machines.md#induction) | Induction machine |
| [`permanent_magnet_synchronous`](electrical.machines.md#permanent_magnet_synchronous) | Permanent-magnet synchronous machine |
| [`synchronous`](electrical.machines.md#synchronous) | Synchronous machine with field winding and dampers |

## [electrical.networks](electrical.networks.md)

| Name | Meaning |
| --- | --- |
| [`ahead`](electrical.networks.md#ahead) | Angle by which one three-phase voltage is ahead of another |
| [`breaker`](electrical.networks.md#breaker) | Three-phase breaker |
| [`droop_source`](electrical.networks.md#droop_source) | Voltage source that shares power by droop |
| [`effective`](electrical.networks.md#effective) | Effective voltage between phases |
| [`fault`](electrical.networks.md#fault) | Short circuit to ground |
| [`grid`](electrical.networks.md#grid) | Three-phase grid behind an impedance |
| [`impedance_load`](electrical.networks.md#impedance_load) | Load with constant impedance |
| [`line`](electrical.networks.md#line) | Three-phase line |
| [`power_load`](electrical.networks.md#power_load) | Load with constant power |
| [`power_meter`](electrical.networks.md#power_meter) | Meter for power, voltage and current |
| [`transformer`](electrical.networks.md#transformer) | Three-phase transformer with two windings |
| [`winding`](electrical.networks.md#winding) | How the three windings on one side of a transformer are connected |

## [electrical.semiconductors](electrical.semiconductors.md)

| Name | Meaning |
| --- | --- |
| [`diode`](electrical.semiconductors.md#diode) | Power diode |
| [`igbt`](electrical.semiconductors.md#igbt) | IGBT with antiparallel diode |
| [`mosfet`](electrical.semiconductors.md#mosfet) | MOSFET with body diode |

## [electrical.signals](electrical.signals.md)

| Name | Meaning |
| --- | --- |
| [`from_rotor_frame`](electrical.signals.md#from_rotor_frame) | Three phases from values along the axes of a rotor |
| [`three_phase_sine`](electrical.signals.md#three_phase_sine) | Three sine waves |
| [`to_rotor_frame`](electrical.signals.md#to_rotor_frame) | Three phases seen from a rotor |

## [electrical.thermal](electrical.thermal.md)

| Name | Meaning |
| --- | --- |
| [`cauer_network`](electrical.thermal.md#cauer_network) | Layers between a chip and its case |
| [`foster_network`](electrical.thermal.md#foster_network) | Thermal impedance from a datasheet |

## [Examples](examples.md)

- [Cells of an arm with and without balance](examples.md#cells-of-an-arm-with-and-without-balance)
- [Buck converter with the temperature of its chips](examples.md#buck-converter-with-the-temperature-of-its-chips)
- [Charger that also takes power back from a battery](examples.md#charger-that-also-takes-power-back-from-a-battery)
- [Chopper with one switch](examples.md#chopper-with-one-switch)
- [A diode that heats itself](examples.md#a-diode-that-heats-itself)
- [Synchronous generator that gets a load](examples.md#synchronous-generator-that-gets-a-load)
- [Generator with magnets and three resistors](examples.md#generator-with-magnets-and-three-resistors)
- [Load flow of the IEEE network with 14 buses](examples.md#load-flow-of-the-ieee-network-with-14-buses)
- [Induction machine at an inverter](examples.md#induction-machine-at-an-inverter)
- [Modular multilevel inverter with a load](examples.md#modular-multilevel-inverter-with-a-load)
- [Direct-current motor at a full bridge](examples.md#direct-current-motor-at-a-full-bridge)
- [Pulses against single devices](examples.md#pulses-against-single-devices)
- [Resonant supply of 1 kW that starts gently](examples.md#resonant-supply-of-1-kw-that-starts-gently)
- [Three phases seen from a rotor](examples.md#three-phases-seen-from-a-rotor)
- [Short circuit at the end of a cable](examples.md#short-circuit-at-the-end-of-a-cable)
- [Motor with its field winding in parallel](examples.md#motor-with-its-field-winding-in-parallel)
- [Supply of 3 kW from 400 V to some 50 V, isolated](examples.md#supply-of-3-kw-from-400-v-to-some-50-v-isolated)
- [Step-down converter with two MOSFETs](examples.md#step-down-converter-with-two-mosfets)
- [Three-level inverter with a load](examples.md#three-level-inverter-with-a-load)
- [One phase of a three-level converter in three ways](examples.md#one-phase-of-a-three-level-converter-in-three-ways)
- [Rectifier with thyristors](examples.md#rectifier-with-thyristors)
- [Inverter with twelve pulses](examples.md#inverter-with-twelve-pulses)
