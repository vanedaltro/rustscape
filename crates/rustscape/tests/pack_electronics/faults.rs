//! Faults of small motors, drivers, relays, lights, sensors and circuits against closed forms.

use crate::faulty::{Case, case, check_package, study};

const IMPORTS: &str = "import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.mechanical.rotational.inertia;
import foundation.mechanical.sources.constant_angular_velocity;
import foundation.signal.sources.*;";

/// A motor turned with 100 rad/s, or 400 rad/s of its field, by the angle `degrees`
/// after one turn of this, with a resistor at each winding.
fn motor(fault: &str, choice: &str, load: f64, degrees: f64) -> Case {
    case(
        &format!("electronics.motors.brushless.{fault}"),
        &format!(
            "a = constant_angular_velocity(w0 = {{100, 'rad/s'}}); still = foundation.mechanical.rotational.reference;
             x = electronics.motors.brushless(w_rotor.value = {{100, 'rad/s'}});
             load = three_phase_star_load(R = {{{load}, 'Ohm'}}); g = reference;"
        ),
        "a.R x.R; a.C x.C still.W; x.s load.p; load.n g.V",
        choice,
        (360.0 + degrees).to_radians() / 400.0,
    )
}

fn motors() -> Vec<Case> {
    // A trapezoid with a flat top from 30 to 150 degrees, 2.08 V high at this speed.
    let step = |on: &str| {
        format!("s = dc_voltage(v0 = {{2, 'V'}}); g = reference; x = electronics.motors.stepper({on});
        a = constant_angular_velocity(w0 = {{0, 'rad/s'}}); still = foundation.mechanical.rotational.reference;")
    };
    vec![
        // At 60 degrees the voltages are 1, -1 and 0 times this.
        motor("weakened", "x.weakened(from = 1 ms)", 1000.0, 60.0).is(
            "x.i_1",
            -0.8 * 2.08 / 1000.3,
            1e-6,
        ),
        // At 100 degrees they are 1, -2/3 and -1 times this, and only two windings are left.
        motor(
            "lost_phase",
            "x.lost_phase(from = 1 ms, phase = 2, resistance = 1 MOhm)",
            10.0,
            100.0,
        )
        .is("x.I(2)", 0.0, 1e-5)
        .is("x.I(1)", -2.0 * 2.08 / 20.6, 1e-5),
        motor(
            "lost_phase",
            "x.lost_phase(from = 1 ms, phase = 3, resistance = 1 MOhm)",
            10.0,
            220.0,
        )
        .is("x.I(3)", 0.0, 1e-5)
        .is("x.I(1)", 2.0 * 2.08 / 20.6, 1e-5),
        motor("lost_sensor", "x.lost_sensor(from = 1 ms, sensor = 2)", 10.0, 200.0)
            .is("x.h(1)", 1.0, 0.0)
            .is("x.h(2)", 0.0, 0.0)
            .is("x.h(3)", 0.0, 0.0),
        // 1 A in the first winding, a quarter of a step or 0.5 rad of 50 teeth away.
        case(
            "electronics.motors.stepper.weakened",
            &step("angle.value = {0.01, 'rad'}"),
            "s.p x.a_p; s.n x.a_n x.b_p x.b_n g.V; a.R x.R; a.C x.C still.W",
            "x.weakened(from = 0.05 s)",
            0.1,
        )
        .is("x.t_e", -0.8 * 0.19 * f64::sin(0.5) - 0.64 * 0.015 * f64::sin(2.0), 1e-9),
    ]
}

fn circuits() -> Vec<Case> {
    let leg = |load: &str, stop: f64| {
        case(
            "electronics.drivers.phase_leg.dead",
            &format!("s = dc_voltage(v0 = {{24, 'V'}}); g = reference; x = electronics.drivers.phase_leg; {load}
                hand = constant(c = 0.5); enable = constant(c = 1);"),
            if load.contains("coil") {
                "s.p x.p; s.n x.n g.V r1.n; x.a coil.p; coil.n r1.p; hand.y x.share; enable.y x.on"
            } else {
                "s.p x.p; s.n x.n g.V r1.n; x.a r1.p; hand.y x.share; enable.y x.on"
            },
            "x.dead(from = 20 ms)",
            stop,
        )
    };
    let relay = |fault: &str, choice: &str| {
        case(
            &format!("electronics.protection.relay.{fault}"),
            "coil = pulse_voltage(v_high = {12, 'V'}, t_width = {50, 'ms'}, t_period = {1, 's'}); s = dc_voltage(v0 = {5, 'V'});
             r1 = resistor(R = {10, 'Ohm'}); g = reference; x = electronics.protection.relay;",
            "coil.p x.p; coil.n x.n s.n r1.n g.V; s.p x.c; x.no r1.p",
            choice,
            if fault == "welded" { 0.1 } else { 0.04 },
        )
    };
    let series = |fault: &str, part: &str, volts: f64, ohms: f64, choice: &str| {
        case(
            &format!("electronics.{fault}"),
            &format!(
                "s = dc_voltage(v0 = {{{volts}, 'V'}}); r1 = resistor(R = {{{ohms}, 'Ohm'}}); g = reference; x = electronics.{part};"
            ),
            "s.p r1.p; r1.n x.p; x.n s.n g.V",
            choice,
            2e-3,
        )
    };
    let fed = |fault: &str, part: &str, amps: f64, choice: &str| {
        case(
            &format!("electronics.{fault}"),
            &format!(
                "s = dc_current(i0 = {{{amps}, 'A'}}); g = reference; x = electronics.{part};"
            ),
            "s.n x.p; x.n s.p g.V",
            choice,
            4e-3,
        )
    };
    let warm = |fault: &str, choice: &str, current: f64, tolerance: f64| {
        case(
            &format!("electronics.sensors.thermistor.{fault}"),
            "s = dc_voltage(v0 = {1, 'V'}); r1 = resistor(R = {1e4, 'Ohm'}); g = reference; zero = foundation.thermal.elements.reference;
             air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'}); x = electronics.sensors.thermistor(G_th = {100, 'W/K'});",
            "s.p r1.p; r1.n x.p; x.n s.n g.V; air.A zero.H; air.B x.H",
            choice,
            2e-3,
        )
        .is("x.i", current, tolerance)
    };
    // 10 mH with 12 V behind 10.1 Ohm, then through the lower diode with 0.7 V.
    let ending = 0.7 / 10.05;
    let coasting = (12.0 / 10.1 + ending) * f64::exp(-0.5 * 1.005) - ending;
    vec![
        leg("r1 = resistor(R = {10, 'Ohm'});", 0.03).is("r1.v", 2.4e-4 / 1.00002, 1e-10),
        leg("r1 = resistor(R = {10, 'Ohm'}); coil = inductor(l = {10, 'mH'});", 0.0205)
            .is("coil.i", coasting, 1e-4),
        relay("welded", "x.welded(from = 30 ms)").is("r1.i", 5.0 / 10.02, 1e-9),
        relay("dirty", "x.dirty(from = 30 ms)").is("r1.i", 5e-9, 1e-15),
        fed("protection.varistor.aged", "protection.varistor", 1e-3, "x.aged(from = 1 ms)").is(
            "x.v",
            19.8 + 2e-5,
            1e-6,
        ),
        series("lights.led.open", "lights.led", 5.0, 100.0, "x.open(from = 1 ms)")
            .is("x.i", 5e-9, 1e-13)
            .is("x.light", 5e-9 * 0.9, 1e-13),
        series("lights.led.shorted", "lights.led", 5.0, 100.0, "x.shorted(from = 1 ms)")
            .is("x.i", 5.0 / 108.001, 1e-9)
            .is("x.light", 0.0, 0.0)
            .is("x.intensity", 0.0, 0.0),
        fed("lights.led.dimmed", "lights.led", 0.01, "x.dimmed(from = 1 ms)")
            .is("x.light", 0.7 * 9e-3, 1e-12)
            .is("x.intensity", 0.7 * 4.0, 1e-9),
        warm("open", "x.open(from = 1 ms)", 1e-9, 2e-14),
        warm("shorted", "x.shorted(from = 1 ms)", 1.0 / 10_000.001, 1e-12),
        warm("drifted", "x.drifted(from = 1 ms)", 1.0 / 22_000.0, 1e-10),
    ]
}

fn sensors() -> Vec<Case> {
    let hall = |fault: &str| {
        case(
            &format!("electronics.sensors.hall_switch.{fault}"),
            "hand = step(before = {10, 'mT'}, after = {0, 'mT'}, t_step = {2, 'ms'}); x = electronics.sensors.hall_switch;
             s = dc_voltage; r1 = resistor; g = reference;",
            "hand.y x.B; s.p r1.p; s.n r1.n g.V",
            &format!("x.{fault}(from = 1 ms)"),
            if fault == "stuck" { 3e-3 } else { 1.5e-3 },
        )
    };
    // The signal rises by 0.1 in a second, and is read each 10 ms.
    let readout = |fault: &str, choice: &str| {
        case(
            &format!("electronics.sensors.readout.{fault}"),
            "hand = ramp(slope = {0.1, '1/s'}, start = 0.1); x = electronics.sensors.readout(T = {10, 'ms'});
             twin = electronics.sensors.readout(T = {10, 'ms'}, noise = 0.05); s = dc_voltage; r1 = resistor; g = reference;",
            "hand.y x.u twin.u; s.p r1.p; s.n r1.n g.V",
            choice,
            2.005,
        )
    };
    vec![
        hall("no_signal").is("x.y", 0.0, 0.0),
        hall("stuck").is("x.y", 1.0, 0.0),
        readout("no_signal", "x.no_signal(from = 1.005 s)").is("x.y", 0.0, 0.0),
        readout("stuck", "x.stuck(from = 1.005 s)").is("x.y", 0.2, 1e-12),
        readout("biased", "x.biased(from = 1.005 s, gain = 1.2, added = 0.5)")
            .is("x.y", 0.86, 1e-12),
        // The same numbers of chance as in a readout that has this noise from the start.
        readout("noisy", "x.noisy(from = 1.005 s, deviation = 0.05)").same("x.y", "twin.y", 1e-12),
    ]
}

/// Parts of circuit boards.
fn boards() -> Vec<Case> {
    // Half of 5 mA for the transistor, less what the voltage of 4.75 V leaves of it.
    let knee = -0.15 / f64::ln(1.0 - 1.0 / 5.0);
    let collector = (0..50).fold(2.5e-3, |current, _| {
        let volts = 5.0 - 100.0 * current;
        2.5e-3 * (1.0 - f64::exp(-volts / knee)) + 1e-9 * volts
    });
    // The input r of a reference takes 2 uA at 2.495 V, besides the leakage.
    let reference = 1e-9 + 2e-6 / 2.495;
    vec![
// What is left are the conductance of the fault and G_off.
case("electronics.semiconductors.field_effect_transistor.stuck_open", "s = dc_voltage(v0 = {12, 'V'}); r1 = resistor(R = {1000, 'Ohm'}); v = dc_voltage(v0 = {5, 'V'}); x = electronics.semiconductors.field_effect_transistor; g = reference;", "s.p r1.p; r1.n x.d; v.p x.g; s.n v.n x.s g.V", "x.stuck_open(from = 1 ms)", 0.002).is("r1.i", 12.0 * 1.1e-8 / (1.0 + 1.1e-5), 1e-12),
case("electronics.semiconductors.field_effect_transistor.shorted", "s = dc_voltage(v0 = {12, 'V'}); r1 = resistor(R = {10, 'Ohm'}); v = dc_voltage(v0 = {0, 'V'}); x = electronics.semiconductors.field_effect_transistor; g = reference;", "s.p r1.p; r1.n x.d; v.p x.g; s.n v.n x.s g.V", "x.shorted(from = 1 ms)", 0.002).is("r1.i", 12.0 / 10.01, 1e-07),
// 1 Ohm of the fault and 10 Ohm of the diode.
case("electronics.semiconductors.zener_diode.shorted", "s = dc_voltage(v0 = {12, 'V'}); r1 = resistor(R = {100, 'Ohm'}); x = electronics.semiconductors.zener_diode; g = reference;", "s.p r1.p; r1.n x.n; x.p s.n g.V", "x.shorted(from = 1 ms)", 0.002).is("r1.i", 12.0 / 111.0, 1e-08),
case("electronics.semiconductors.thyristor.not_fired", "s = dc_voltage(v0 = {12, 'V'}); r1 = resistor(R = {10, 'Ohm'}); r2 = resistor(R = {100, 'Ohm'}); v = pulse_voltage(v_high = {5, 'V'}, t_delay = {2, 'ms'}, t_width = {1, 'ms'}, t_period = {1, 's'}); x = electronics.semiconductors.thyristor; g = reference;", "s.p r1.p; r1.n x.a; v.p r2.p; r2.n x.g; s.n v.n x.k g.V", "x.not_fired(from = 1 ms)", 0.004).is("r1.i", 12.0 * 1e-7 / (1.0 + 1e-6), 1e-12),
case("electronics.semiconductors.optocoupler.aged", "s = dc_voltage(v0 = {5, 'V'}); r1 = resistor(R = {100, 'Ohm'}); v = dc_current(i0 = {5, 'mA'}); x = electronics.semiconductors.optocoupler; g = reference;", "s.p r1.p; r1.n x.c; s.n x.e x.n v.p g.V; v.n x.p", "x.aged(from = 1 ms)", 0.002).is("r1.i", collector, 1e-08),
// 10 mA give 1 V in 1 ms, and 2 V more with half of the capacitance. 104 mOhm are in series.
case("electronics.passive.real_capacitor.worn", "v = dc_current(i0 = {10, 'mA'}); x = electronics.passive.real_capacitor(R_leak = {1e6, 'MOhm'}); r1 = resistor(R = {1000000000.0, 'Ohm'}); g = reference;", "v.n x.p r1.p; v.p x.n r1.n g.V", "x.worn(from = 1 ms)", 0.002).is("x.v", 3.0 + 0.01 * 0.104, 2e-05),
case("electronics.transducers.loudspeaker.burnt", "s = dc_voltage(v0 = {1, 'V'}); r1 = resistor(R = {1, 'Ohm'}); x = electronics.transducers.loudspeaker; g = reference;", "s.p r1.p; r1.n x.p; x.n s.n g.V", "x.burnt(from = 10 ms)", 0.02).is("r1.i", 1.0 / 1_000_001.0, 1e-12),
case("electronics.sensors.thermocouple.open", "r1 = resistor(R = {1000, 'Ohm'}); x = electronics.sensors.thermocouple(T = {373.15, 'K'}); zero = foundation.thermal.elements.reference; hot = foundation.thermal.sources.constant_temperature(T0 = {373.15, 'K'}); cold = foundation.thermal.sources.constant_temperature(T0 = {273.15, 'K'}); g = reference;", "x.p r1.p; x.n r1.n g.V; hot.B x.H; cold.B x.C; hot.A cold.A zero.H", "x.open(from = 1 ms)", 0.002).is("r1.i", 0.0, 1e-15),
case("electronics.analog.output_stage.broken", "s = dc_voltage(v0 = {5, 'V'}); r1 = resistor(R = {1000, 'Ohm'}); v = dc_voltage(v0 = {1, 'V'}); x = electronics.analog.instrumentation_amplifier; g = reference;", "s.p x.p; v.p x.r; x.o r1.p; s.n v.n x.n x.a x.b r1.n g.V", "x.broken(from = 1 ms)", 0.002).is("r1.v", 0.0, 1e-09),
case("electronics.analog.voltage_reference.open", "s = dc_voltage(v0 = {12, 'V'}); r1 = resistor(R = {1000, 'Ohm'}); x = electronics.analog.voltage_reference; g = reference;", "s.p r1.p; r1.n x.k x.r; x.a s.n g.V", "x.open(from = 1 ms)", 0.002).is("r1.i", 12.0 * reference / (1.0 + 1000.0 * reference), 1e-11),
case("electronics.digital.input_pin.stuck", "s = dc_voltage(v0 = {5, 'V'}); r1 = resistor(R = {1000, 'Ohm'}); x = electronics.digital.input_pin; g = reference;", "s.p x.p r1.p; s.n x.n x.a r1.n g.V", "x.stuck(from = 1 ms)", 0.002).is("x.level", 1.0, 0.0),
case("electronics.digital.output_pin.broken", "s = dc_voltage(v0 = {5, 'V'}); r1 = resistor(R = {1000, 'Ohm'}); hand = constant(c = 1); x = electronics.digital.output_pin; g = reference;", "s.p x.p; s.n x.n r1.n g.V; x.y r1.p; hand.y x.level", "x.broken(from = 1 ms)", 0.002).is("r1.v", 0.0, 1e-12),
// 0.5 V of 1.024 V were read after 5 ms.
case("electronics.digital.analog_to_digital.stuck", "s = controlled_voltage; hand = ramp(slope = {100, 'V/s'}, start = {0.5, 'mV'}); v = dc_voltage(v0 = {1.024, 'V'}); x = electronics.digital.analog_to_digital; g = reference;", "hand.y s.vT; s.p x.a; v.p x.r; s.n v.n x.g g.V", "x.stuck(from = 5.05 ms)", 0.008).is("x.code", 500.0, 0.0),
    ]
}

fn cases() -> Vec<Case> {
    motors().into_iter().chain(circuits()).chain(sensors()).chain(boards()).collect()
}

#[test]
fn faults_of_electronic_parts_do_what_they_say() {
    check_package("electronics", "battery driveline electrical", IMPORTS, &cases());
}

/// The study of the guide. Each step of the bridge gives a torque of K (12 V - 2 K w)
/// times two over the resistance of two windings and two switches. With a lost phase
/// this holds for a third of the time, which the mass of the fan hardly notices.
#[test]
fn a_fan_without_a_phase_turns_as_fast_as_two_steps_of_six_allow() {
    let (k, r, drag) = (0.0208, 0.8, 1e-3);
    let speed = |k: f64, part: f64| part * 2.0 * k * 12.0 / r / (part * 4.0 * k * k / r + drag);
    let faults = [
        "motor.lost_phase(from = 1 s)",
        "bridge.leg_1.dead(from = 1 s)",
        "motor.weakened(from = 1 s)",
        "motor.lost_phase(phase = 2)",
        "motor.lost_phase(phase = 3)",
    ];
    let runs = study(
        "electronics battery driveline electrical",
        "drive_loses_a_phase",
        &faults,
        &["speed"],
        6.0,
    );
    let found: Vec<f64> = runs.into_iter().map(|run| run.unwrap()[0]).collect();
    // Building up the currents, which the calculation leaves out, takes 3 % of a step.
    let expected = [speed(k, 1.0), speed(k, 1.0 / 3.0), speed(k, 1.0 / 3.0), speed(0.8 * k, 1.0)];
    for (found, expected) in found.iter().zip(expected) {
        assert!((found / expected - 1.0).abs() < 0.03, "{found} {expected}");
    }
    assert!(found[4].abs() < 0.01 && found[5].abs() < 0.01, "{found:?}");
}
