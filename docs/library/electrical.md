# Electrical and magnetic parts

These parts belong to the built-in library. Their source is in `crates/rustscape-lang/library/foundation`; every file says what the part assumes and which equations it has. A copy of a file works in a project of your own and can be changed there.

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.*;

component lamp_dimmer
  components
    mains = ac_voltage(amp = {325, 'V'}, frequency = {50, 'Hz'});
    lamp = resistor(R = {800, 'Ohm'});
    blocker = diode;
    ground = reference;
  end
  connections
    connect(mains.p, blocker.p);
    connect(blocker.n, lamp.p);
    connect(lamp.n, mains.n, ground.V);
  end
end
```

## Rules for all parts

- A current, flux, torque or force is positive if it enters at the first port: `p`, `p1`, `N` or `R`. The voltage, potential or speed is that of the first port relative to the second. Their product is therefore the power that flows *into* the part, and it is negative for a source that supplies.
- A current source drives its current from `p` to `n` *through itself*, so the current enters the rest of the circuit at `n`. The same holds for flux sources with `N` and `S`.
- A value that makes no physical sense is an error. The message has the name of the parameter and the valid range.
- Every separate electrical or magnetic circuit needs a reference.
- Parts with sudden changes exist in two forms. The first changes at an event, whose time is found exactly. The other, whose name begins with `smooth_`, changes gradually and has no events. The smooth form of `diode` is `exponential_diode`.

## Domains

| Name | Potential | Flow |
|---|---|---|
| `foundation.electrical.electrical` | voltage `v` | current `i` |
| `foundation.electrical.three_phase` | three voltages `V` | three currents `I` |
| `foundation.magnetic.magnetic` | magnetomotive force `mmf` | flux `phi` |

Magnetic potential times flux is an energy and not a power. Energy accounts therefore leave magnetic ports out and show the energy that enters a winding as unresolved. It is found again in the field and in what an actuator does.

## `foundation.electrical.elements`

| Name | Ports | Parameters | Part |
|---|---|---|---|
| `resistor` | `p`, `n` | `R` | Resistor |
| `capacitor` | `p`, `n` | `c`, `r`, `g` | Capacitor with losses |
| `inductor` | `p`, `n` | `l`, `r`, `g` | Inductor with losses |
| `mutual_inductor` | `p1`, `n1`, `p2`, `n2` | `l1`, `l2`, `k` | Two coupled windings |
| `ideal_transformer` | `p1`, `n1`, `p2`, `n2` | `n` | Transformer without losses and magnetising current |
| `gyrator` | `p1`, `n1`, `p2`, `n2` | `g` | Turns voltage into current |
| `op_amp` | `p`, `n`, `out` | | Ideal operational amplifier |
| `band_limited_op_amp` | `p`, `n`, `out` | `gain`, `R_in`, `R_out`, `bandwidth`, `v_min`, `v_max` | Amplifier with finite gain, bandwidth and output |
| `smooth_band_limited_op_amp` | `p`, `n`, `out` | the same and `softness` | The same without events |
| `diode` | `p`, `n` | `Vf`, `R_on`, `G_off` | Diode of two straight lines |
| `exponential_diode` | `p`, `n` | `I_s`, `n_e`, `R_s` | Junction at the temperature of the network |
| `controlled_switch` | `p`, `n`, signal `vT` | `R_closed`, `G_open`, `threshold` | Switch |
| `smooth_controlled_switch` | `p`, `n`, signal `vT` | the same and `width` | Switch without events |
| `open_circuit` | `p`, `n` | | Closes off a terminal |
| `reference` | `V` | | Zero volts |
| `potentiometer` | `p`, `W`, `n`, signal `x` | `R`, `R_min` | Resistor with a sliding contact |
| `variable_resistor` | `p`, `n`, signal `R` | `R_min` | Resistance from a signal |
| `variable_capacitor` | `p`, `n`, signal `C` | `C_min`, `r` | Capacitance from a signal |
| `variable_inductor` | `p`, `n`, signal `L` | `L_min`, `r` | Inductance from a signal |
| `rotational_converter` | `p`, `n`, `R`, `C` | `K` | Core of a direct-current machine |
| `translational_converter` | `p`, `n`, `R`, `C` | `K` | Core of a voice coil |
| `three_phase_star_load` | three-phase `p`, `n` | `R`, `L` | Load in star connection |
| `three_phase_delta_load` | three-phase `p` | `R`, `L` | Load in delta connection |
| `three_phase_reference` | three-phase `V` | | All phases at zero volts |
| `phase_splitter` | three-phase `p`, `a`, `b`, `c` | | Three phases to three terminals |

A signal that changes a capacitance or an inductance does work on the field. A signal carries no energy, so in energy accounts this work appears as a loss or a gain of the part.

## `foundation.electrical.sources`

| Name | Ports | Parameters | Part |
|---|---|---|---|
| `dc_voltage` | `p`, `n` | `v0` | Constant voltage |
| `dc_current` | `p`, `n` | `i0` | Constant current |
| `ac_voltage` | `p`, `n` | `amp`, `shift`, `frequency` | Sinusoidal voltage |
| `ac_current` | `p`, `n` | `amp`, `shift`, `frequency` | Sinusoidal current |
| `pulse_voltage` | `p`, `n` | `v_low`, `v_high`, `t_delay`, `t_rise`, `t_width`, `t_fall`, `t_period` | Voltage pulses |
| `pulse_current` | `p`, `n` | `i_low`, `i_high`, and the same times | Current pulses |
| `controlled_voltage` | `p`, `n`, signal `vT` | | Voltage from a signal |
| `controlled_current` | `p`, `n`, signal `iT` | | Current from a signal |
| `voltage_controlled_voltage` | `p1`, `n1`, `p2`, `n2` | `K` | Side 1 controls side 2 |
| `voltage_controlled_current` | `p1`, `n1`, `p2`, `n2` | `K` | Side 1 controls side 2 |
| `current_controlled_voltage` | `p1`, `n1`, `p2`, `n2` | `K` | Side 1 controls side 2 |
| `current_controlled_current` | `p1`, `n1`, `p2`, `n2` | `K` | Side 1 controls side 2 |
| `three_phase_voltage` | three-phase `p`, `n` | `amp`, `shift`, `frequency` | Three-phase supply |

## `foundation.electrical.sensors`

| Name | Ports | Signals | Part |
|---|---|---|---|
| `voltage` | `p`, `n` | `V` | Voltage of `p` above `n` |
| `current` | `p`, `n` | `I` | Current from `p` to `n` |
| `three_phase` | three-phase `p`, `n` | `V`, `I`, `P` | Potentials, currents and power in a line |

## `foundation.magnetic.elements`

| Name | Ports | Parameters | Part |
|---|---|---|---|
| `fundamental_reluctance` | `N`, `S` | `R` | Reluctance with a given value |
| `reluctance` | `N`, `S` | `len`, `area`, `mu_r` | Piece of material or air gap |
| `variable_reluctance` | `N`, `S`, signal `x` | `len_min`, `area`, `mu_r` | Air gap with a length from a signal |
| `saturating_reluctance` | `N`, `S` | `len`, `area`, `H_table`, `B_table` | Material that saturates |
| `reluctance_force_actuator` | `N`, `S`, `R`, `C` | `area`, `mu_r`, `x_min` | Air gap that pulls its sides together |
| `smooth_reluctance_force_actuator` | `N`, `S`, `R`, `C` | the same and `w` | The same without events |
| `electromagnetic_converter` | `p`, `n`, `N`, `S` | `n_turns` | Winding |
| `reference` | `N` | | Magnetic potential zero |

## `foundation.magnetic.sources` and `foundation.magnetic.sensors`

| Name | Ports | Parameters or signals | Part |
|---|---|---|---|
| `mmf` | `N`, `S` | `mmf0` as a source, signal `MMF` as a sensor | Magnetomotive force |
| `flux` | `N`, `S` | `phi0` as a source, signal `PHI` as a sensor | Flux |
| `controlled_mmf` | `N`, `S`, signal `mmfT` | | Magnetomotive force from a signal |
| `controlled_flux` | `N`, `S`, signal `phiT` | | Flux from a signal |
