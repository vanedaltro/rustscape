# Choose a converter

| You want to | Take |
|---|---|
| Feed a motor or another load from a direct voltage, or the other way round | [full_bridge](../electrical.converters.md#full_bridge) for one phase, [two_level](../electrical.converters.md#two_level) and [three_level](../electrical.converters.md#three_level) for three |
| Supply a direct voltage that is isolated from the input, with a fixed frequency | [phase_shifted_full_bridge](../electrical.converters.md#phase_shifted_full_bridge) |
| The same with a nearly fixed ratio and small losses | [llc_converter](../electrical.converters.md#llc_converter) |
| Move power in both directions between two direct voltages, such as a line and a battery | [averaged_dual_active_bridge](../electrical.converters.md#averaged_dual_active_bridge) or [switching_dual_active_bridge](../electrical.converters.md#switching_dual_active_bridge) |
| Rectify the mains, or feed a large direct current back into them | [thyristor_bridge](../electrical.converters.md#thyristor_bridge) |
| The same with much power and fewer harmonics | [twelve_pulse_bridge](../electrical.converters.md#twelve_pulse_bridge) |
| Convert between a high direct voltage and alternating voltages | [modular_multilevel](../electrical.converters.md#modular_multilevel) for three phases, [multilevel_leg](../electrical.converters.md#multilevel_leg) for one |

Small converters for circuit boards, with their voltage control, are in the package `electronics`.

## Converters with an isolated output

- The output has no connection to the input. Connect one point of it, usually `m`, to ground with `*`.
- All of them need a capacitor between `o` and `m`, also the one with averages. Only the [llc_converter](../electrical.converters.md#llc_converter) has its own, `C_o`.
- The capacitances of the switches, dead time and the ringing that they cause are left out. An edge is found to 0.1 ns, which can change a power by some 2e-5 and a current by 1e-4 at 100 kHz. For more digits, a run from Rust can set `event_tolerance` in the settings of the solver to 1e-12 s or less.

**Full bridge with shifted phases.** The input `d` is the shift as a share of half a period. Expect less voltage than `N v_1 d`, because the leakage takes `4 N i_o L_s f/v_1` away from `d`. This holds for a large `L_o`; with much ripple the voltage is a little higher. To start near the working point, give `i_o` a start value and leave `i_p` at 0, as in the example `supply_with_shifted_phases`. For steps of a fixed length and for generated C, take about a thousandth of half a period: a hundredth gives some 4 % less voltage.

**Dual active bridge.** Take the averages for control and long runs; in a steady state they are exact, also with resistance. Take the pulses for the ripple, the peaks, and the direct current that stays for a while after a sudden change of the shift. Both have the same ports. `I_1` and `I_2` show whether the edges of each bridge can be soft: they can while the value is positive. An example is `charger_in_both_directions`.

**LLC.** The input is the frequency. At `1/(2 pi sqrt(L_r C_r))` the ratio does not depend on the load. Start with two to three times this frequency and come down, as in the example `resonant_supply`. To continue an earlier run, give `i_r`, `i_m`, `v_c` and `v_o` their last values with high priority, and begin at the start of a period.

## Converters with thyristors

- Put the coil that limits the commutation in front of the bridge, as a [line](../electrical.networks.md#line) or a [transformer](../electrical.networks.md#transformer), and give the same values as `L_mains` and `R_mains`. The angle `alpha` then counts from the mains. The [twelve_pulse_bridge](../electrical.converters.md#twelve_pulse_bridge) contains its transformers and knows them.
- With `alpha = 0`, which is the default, the bridge works like one of diodes and needs no `L_mains`.
- As an inverter, keep `alpha` plus the overlap below 180 degrees less `360 degrees * frequency * t_q`. Beyond that the commutation fails, as in reality.
- The formula for the mean voltage holds while the overlap is below 60 degrees. The parts are also right beyond that, where the voltage falls faster.
- For a load above some kOhm, set `G_off` to the leakage of your thyristors, because it then decides the direct voltage.
- The phases must follow each other in the order 1, 2, 3. Another order is not noticed.
- Connect one point of the direct voltage of the bridge with twelve pulses to ground.
- If a run takes many small steps, try a looser `--atol` such as 1e-8 first. With steps of a fixed length, begin with about 10 us at 50 Hz.

The examples are `thyristor_rectifier` and `twelve_pulse_inverter`.

## Converters with many levels

- `model = fidelity.averaged` suits networks, controls and long runs: its time does not depend on the number of cells. It shows the ripple of the arms and the current that circulates, but no single cells. `model = fidelity.switching` shows levels, pulses and the balance of the cells. Up to about 20 cells in each arm cost little more than a few.
- `pulses = cell_pulses.carrier` suits few cells. `cell_pulses.nearest` suits many, and then `f_sw` only says how often the cells are sorted.
- `doubled = true` gives 2 N + 1 levels instead of N + 1, with more ripple in the coils. It needs the carrier and has no effect with `cell_pulses.nearest`.
- With sorting, the cells stay within about `I/(f_sw C)` of each other, for the peak `I` of the current of an arm. The example `balance_of_cells` shows what happens with `cell_balance.fixed`.
- Choose coils and capacitors so that the angular frequency is well above `sqrt(N (3 + 2 M^2)/(48 L_arm C))`, or a large current with twice the frequency circulates. `R_arm` damps it. There is no control of this current.
- No capacitor between `p` and `n` is needed, and the direct voltage needs no ground if the grid has one.
- If the load starts with a current, give the coils of the arms currents that fit to it. Otherwise the start is a compromise, and a warning says so.
- The cells have no diodes, so the converter cannot be blocked, and there are no losses of switching. For three levels with these losses, take [three_level](../electrical.converters.md#three_level).
- Single arms, [averaged_cell_arm](../electrical.converters.md#averaged_cell_arm) and [switching_cell_arm](../electrical.converters.md#switching_cell_arm), are for converters of your own. Without a carrier, set `threshold` a little above 0.5 in one arm of a leg and as much below in the other, as [multilevel_leg](../electrical.converters.md#multilevel_leg) does. Otherwise both can round the same way, and a large current circulates.
- With steps of a fixed length, choose them much shorter than a period of the carrier.

The example `modular_multilevel_inverter` feeds a load with three phases.
