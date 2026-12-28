//! Converters with coils against the closed forms of state-space averaging, pulses against
//! averages, and the regulator and the charger that use them.

use crate::board::{circuit, circuit_with, integrals, passes, run_with};
use crate::{bench, near, usual};

const PULSES: &str = "model = electronics.drivers.detail.pulses";
const AVERAGES: &str = "model = electronics.drivers.detail.averages";

/// A converter from 12 V with a load and a capacitor that starts with `start` volts.
fn stage(kind: &str, more: &str, duty: f64, load: f64, start: f64) -> String {
    let back = if kind == "flyback" { "x.n x.m" } else { "x.n" };
    circuit_with(
        &integrals(&[("sum", "V*us", "r.v"), ("charge", "A*us", "s.i")]),
        &[
            ("x", &format!("electronics.converters.{kind}({more})")),
            ("d", &format!("foundation.signal.sources.constant(c = {duty})")),
            ("s", "V 12"),
            (
                "c",
                &format!(
                    "foundation.electrical.elements.capacitor(c = {{100, 'uF'}}, r = {{0, 'Ohm'}}, vc.value = {{{start}, 'V'}})"
                ),
            ),
            ("r", &format!("R {load}")),
        ],
        &format!("d.y x.duty; s.p x.p; x.o c.p r.p; s.n {back} c.n r.n 0"),
    )
}

/// The output while the current does not end: the mean voltage of the coil is zero.
/// Volts and ohms are the defaults of the parts.
fn continuous(kind: &str, d: f64, load: f64) -> f64 {
    let e = 1.0 - d;
    let (r_l, r_on, r_d, v_d) = (0.05, 0.08, 0.05, 0.4);
    let ways = r_l + d * r_on + e * r_d;
    match kind {
        "step_down" => (d * 12.0 - e * v_d) / (1.0 + ways / load),
        "step_up" => (12.0 - e * v_d) / (e + ways / (load * e)),
        "step_up_down" => (d * 12.0 - e * v_d) / (e + ways / (load * e)),
        // Both windings with 0.1 and 0.05 Ohm, half as many turns at the output.
        "flyback" => {
            let n = 0.5;
            let ways = d * (r_on + 0.1) + e * (r_d + 0.05) / (n * n);
            (d * 12.0 - e * v_d / n) / (e / n + ways * n / (load * e))
        }
        _ => unreachable!(),
    }
}

#[test]
fn averages_give_the_mean_voltage_of_state_space_averaging() {
    for (kind, duty, load) in [
        ("step_down", 0.5, 5.0),
        ("step_up", 0.5, 20.0),
        ("step_up_down", 0.4, 20.0),
        ("flyback", 0.4, 5.0),
    ] {
        let expected = continuous(kind, duty, load);
        let mut run = bench(&stage(kind, AVERAGES, duty, load, expected));
        run.to(60e-3);
        near(run.value("r.v"), expected, 1e-6);
        run.audit(&["s"]);
    }
}

/// Without losses, for a current that ends in each period.
fn ending(kind: &str, d: f64, load: f64, coil: f64) -> f64 {
    let lf = coil * 200e3;
    match kind {
        "step_down" => 24.0 / (1.0 + f64::sqrt(1.0 + 8.0 * lf / (load * d * d))),
        "step_up" => 6.0 * (1.0 + f64::sqrt(1.0 + 2.0 * d * d * load / lf)),
        _ => 12.0 * d * f64::sqrt(load / (2.0 * lf)),
    }
}

const LOSSLESS: &str =
    "R_L = {0, 'Ohm'}, R_on = {1e-6, 'Ohm'}, R_diode = {1e-6, 'Ohm'}, V_diode = {0, 'V'}";

#[test]
fn a_current_that_ends_gives_the_voltage_of_the_text_book() {
    for (kind, duty, load, coil) in [
        ("step_down", 0.5, 200.0, 22e-6),
        ("step_up", 0.3, 1000.0, 22e-6),
        ("step_up_down", 0.4, 500.0, 22e-6),
        ("flyback", 0.4, 200.0, 100e-6),
    ] {
        let expected = ending(kind, duty, load, coil);
        let none = if kind == "flyback" { ", R_1 = {0, 'Ohm'}, R_2 = {0, 'Ohm'}" } else { "" };
        let own = LOSSLESS.replace(
            "R_L = {0, 'Ohm'}, ",
            if kind == "flyback" { "" } else { "R_L = {0, 'Ohm'}, " },
        );
        let mut run =
            bench(&stage(kind, &format!("{AVERAGES}, {own}{none}"), duty, load, expected * 1.02));
        run.to(0.5);
        near(run.value("r.v"), expected, 2e-5);
        // Without losses everything arrives.
        near(run.value("s.i").abs() * 12.0, expected * expected / load, 1e-4);
    }
}

#[test]
fn pulses_and_averages_agree() {
    for (kind, more, duty, load) in [
        ("step_down", "", 0.5, 5.0),
        ("step_down", "", 0.5, 200.0),
        ("step_down", ", synchronous = true", 0.5, 20.0),
        ("step_up", "", 0.5, 20.0),
        ("step_up", "", 0.3, 500.0),
        ("step_up_down", ", inverted = true", 0.4, 20.0),
        ("step_up_down", "", 0.4, 200.0),
        ("flyback", "", 0.4, 5.0),
        ("flyback", "", 0.3, 100.0),
    ] {
        let mut mean = bench(&stage(kind, &format!("{AVERAGES}{more}"), duty, load, 0.0));
        let end = mean.to(0.2).value("r.v");
        let own = mean.value("s.i").abs();
        let mut run = bench(&stage(kind, &format!("{PULSES}{more}"), duty, load, end));
        run.to(2e-3);
        let (volts, taken) = (run.value("sum"), run.value("charge"));
        run.to(2.5e-3);
        near((run.value("sum") - volts) / 0.5e-3, end, 3e-3);
        near((run.value("charge") - taken).abs() / 0.5e-3, own, 0.02);
        run.audit(&["s"]);
    }
}

#[test]
fn the_current_of_the_coil_rises_and_falls_as_its_voltages_say() {
    let lossless = stage("step_down", &format!("{PULSES}, {LOSSLESS}"), 0.5, 5.0, 6.0);
    let mut run = run_with(usual(), &lossless);
    // The period begins at whole multiples of 5 us.
    let low = run.to(15e-3 + 1e-9).value("x.i_L");
    let high = run.to(15e-3 + 2.5e-6 - 1e-9).value("x.i_L");
    near(high - low, (12.0 - 6.0) * 2.5e-6 / 22e-6, 5e-3);
}

#[test]
fn a_converter_at_its_limits() {
    for model in [AVERAGES, PULSES] {
        let run = |kind: &str, more: &str, duty: f64| {
            let mut run = bench(&stage(kind, &format!("{model}{more}"), duty, 10.0, 0.0));
            let volts = run.to(20e-3).value("r.v");
            // Without any current there is no energy to compare.
            if volts.abs() > 0.1 {
                run.audit(&["s"]);
            }
            volts
        };
        // Never on, and always on. More than 1 counts as 1 and less than 0 as 0.
        assert!(run("step_down", "", 0.0).abs() < 1e-9);
        assert!(run("step_down", "", -1.0).abs() < 1e-9);
        assert!(run("flyback", "", 0.0).abs() < 1e-9);
        for duty in [1.0, 1.5] {
            near(run("step_down", "", duty), 12.0 * 10.0 / 10.13, 1e-3);
        }
        // Coil and diode join input and output of a converter that steps up.
        near(run("step_up", "", 0.0), 11.6 * 10.0 / 10.1, 1e-4);
        // The averages count 0.0001 as 0.001: this is nearly nothing.
        assert!(run("step_down", "", 1e-4).abs() < 0.1);
    }
}

#[test]
fn a_converter_without_a_supply_takes_nothing_from_its_output() {
    // 5 V at the output and nothing at the input: the diode of a step-down converter blocks.
    for model in [AVERAGES, PULSES] {
        for duty in ["0", "0.5"] {
            let mut run = run_with(
                usual(),
                &circuit(
                    &[
                        ("x", &format!("electronics.converters.step_down({model})")),
                        ("d", &format!("foundation.signal.sources.constant(c = {duty})")),
                        ("s", "V 0"),
                        ("b", "V 5"),
                        ("r", "R 1"),
                        ("c", "C 1e-6"),
                    ],
                    "d.y x.duty; s.p x.p; x.o c.p r.p; r.n b.p; s.n b.n c.n x.n 0",
                ),
            );
            run.to(1e-3);
            assert!(run.value("x.i_L").abs() < 1e-9, "{}", run.value("x.i_L"));
            assert!((run.value("r.v")).abs() < 1e-6, "{}", run.value("r.v"));
        }
    }
    // With two switches the current can go back, and a load that drives does this.
    let mut run = run_with(
        usual(),
        &circuit(
            &[
                ("x", &format!("electronics.converters.step_down({AVERAGES}, synchronous = true)")),
                ("d", "foundation.signal.sources.constant(c = 0.5)"),
                ("s", "V 12"),
                ("b", "V 8"),
                ("r", "R 1"),
                ("c", "C 1e-6"),
            ],
            "d.y x.duty; s.p x.p; x.o c.p r.p; r.n b.p; s.n b.n c.n x.n 0",
        ),
    );
    run.to(5e-3);
    near(run.value("x.i_L"), -2.0 / 1.13, 1e-5);
    run.audit(&["s", "b"]);
}

fn regulator(model: &str, volts: f64, load: &str) -> String {
    circuit(
        &[
            ("s", &format!("V {volts}")),
            ("x", &format!("electronics.supplies.switching_regulator({model})")),
            ("r", load),
        ],
        "s.p x.p; x.o r.p; s.n x.n r.n 0",
    )
}

#[test]
fn a_switching_regulator_holds_its_voltage_and_limits_its_current() {
    let mut run = bench(&regulator(AVERAGES, 12.0, "R 5"));
    // It rises within 2 ms as a straight line.
    near(run.to(1e-3).value("r.v"), 2.5, 0.05);
    run.to(30e-3).is("r.v", 5.0, 1e-5);
    // 1 A at 5 V through 0.13 Ohm.
    let duty = 5.13 / 12.0;
    run.is("x.control.duty", duty, 1e-6);
    near(-run.value("s.i"), duty + 0.2e-3, 1e-5);
    run.audit(&["s"]);
    // With a diode it needs d with d 12 V - (1 - d) 0.4 V - 1 A (0.05 + 0.08 d + 0.05 (1 - d)) Ohm = 5 V.
    let mut run = bench(&regulator(&format!("{AVERAGES}, synchronous = false"), 12.0, "R 5"));
    run.to(30e-3).is("r.v", 5.0, 1e-5).is("x.control.duty", 5.5 / 12.37, 1e-6);
    // A small load, for which the current of the coil ends in each period. The output must neither rise
    // far too high at the start nor swing.
    for load in ["R 50", "R 500"] {
        let mut run = bench(&regulator(&format!("{AVERAGES}, synchronous = false"), 12.0, load));
        let mut most = 0.0_f64;
        for k in 1..=600 {
            most = most.max(run.to(f64::from(k) * 1e-5).value("r.v"));
        }
        assert!(most < 5.0 * 1.04, "{most} with {load}");
        for k in 0..100 {
            run.to(50e-3 + f64::from(k) * 1e-5).is("r.v", 5.0, 1e-3);
        }
    }
    // Nearly nothing to supply, which a control must also survive.
    let mut run = bench(&regulator(AVERAGES, 8.0, "R 2000"));
    run.to(50e-3).is("r.v", 5.0, 1e-4);
    // With 0.05 Ohm the coil gets its limit of 3 A.
    let mut run = bench(&regulator(AVERAGES, 12.0, "R 0.05"));
    run.to(20e-3).is("x.stage.i_L", 3.0, 1e-4);
    // Below 6 V it does not start, and it works again at once without a chatter.
    let mut run = bench(&regulator(AVERAGES, 5.8, "R 5"));
    run.to(5e-3);
    assert!(run.value("r.v").abs() < 1e-6, "{}", run.value("r.v"));
}

#[test]
fn a_switching_regulator_gives_the_same_with_pulses() {
    let mut run = run_with(usual(), &regulator(PULSES, 12.0, "R 5"));
    run.to(8e-3);
    let mut sum = 0.0;
    for k in 1..=50 {
        sum += run.to(8e-3 + f64::from(k) * 1e-7).value("r.v");
    }
    near(sum / 50.0, 5.0, 3e-3);
    let mut run = run_with(usual(), &regulator(PULSES, 12.0, "R 0.05"));
    run.to(5e-3);
    let current = run.value("x.stage.i_L");
    assert!(current > 2.5 && current < 3.5, "{current}");
}

#[test]
fn a_regulator_recovers_from_a_step_of_the_load() {
    // 1 A more for 100 uF and a control up to f/90 = 2.2 kHz: a dip of about I/(2 pi f_v C) = 0.7 V at most.
    let mut run = bench(&circuit(
        &[
            ("s", "V 12"),
            ("x", "electronics.supplies.switching_regulator"),
            ("r", "R 10"),
            (
                "i",
                "foundation.electrical.sources.pulse_current(i_high = {1, 'A'}, t_delay = {10, 'ms'}, t_width = {1, 's'}, t_period = {2, 's'}, t_rise = {1, 'us'}, t_fall = {1, 'us'})",
            ),
        ],
        "s.p x.p; x.o r.p i.p; s.n x.n r.n i.n 0",
    ));
    run.to(10e-3).is("r.v", 5.0, 1e-3);
    let mut least = f64::INFINITY;
    for k in 1..=200 {
        least = least.min(run.to(10e-3 + f64::from(k) * 1e-5).value("r.v"));
    }
    assert!(least > 4.3 && least < 4.95, "{least}");
    run.to(20e-3).is("r.v", 5.0, 5e-3);
}

fn charger(model: &str, start: f64) -> String {
    circuit(
        &[
            ("s", "V 9"),
            ("x", &format!("electronics.supplies.battery_charger({model})")),
            ("b", &format!("electronics.supplies.battery_holder(cells = 1, soc_start = {start})")),
        ],
        "s.p x.p; x.o b.p; s.n x.n b.n 0",
    )
}

#[test]
fn a_charger_charges_with_a_current_and_then_with_a_voltage() {
    let mut run = run_with(usual(), &charger(AVERAGES, 0.3));
    run.to(10.0);
    let first = run.value("b.level");
    run.to(1000.0);
    run.is("x.stage.i_L", 1.25, 1e-3);
    // 1.25 A for 990 s into 2.5 A*hr are 13.75 %.
    near(run.value("b.level") - first, 1.25 * 990.0 / 9000.0, 2e-3);
    run.to(5000.0).is("x.output.V", 4.2, 1e-4);
    let less = run.value("x.stage.i_L");
    assert!(less > 0.125 && less < 1.0, "{less}");
    run.to(12_000.0);
    assert!(run.value("b.level") > 0.97, "{}", run.value("b.level"));
    assert!(run.value("x.stage.i_L").abs() < 1e-4);
    run.audit(&["s", "b.row.store"]);
    // With pulses it charges with the same current.
    let mut run = run_with(usual(), &charger(PULSES, 0.3));
    run.to(4e-3);
    let mut sum = 0.0;
    for k in 1..=40 {
        sum += run.to(4e-3 + f64::from(k) * 5e-8).value("x.stage.i_L");
    }
    near(sum / 40.0, 1.25, 0.05);
}

#[test]
fn the_logic_of_a_charger_goes_through_its_steps() {
    let mut run = bench(&circuit(
        &[
            ("x", "electronics.supplies.charge_logic"),
            (
                "v",
                "foundation.signal.sources.time_table(t_table = {[0, 1, 2, 3, 4, 5, 6], 's'}, y_table = {[2.5, 2.9, 3.1, 4.2, 4.2, 4.2, 4.0], 'V'})",
            ),
            (
                "i",
                "foundation.signal.sources.time_table(t_table = {[0, 4, 4.5, 6], 's'}, y_table = {[1.25, 1.25, 0.05, 0.05], 'A'})",
            ),
            ("s", "V 1"),
            ("r", "R 1"),
        ],
        "v.y x.v; i.y x.i; s.p r.p; s.n r.n 0",
    ));
    run.to(1.4).is("x.limit", 0.125, 0.0).is("x.enable", 1.0, 0.0);
    // 3 V are reached after 1.5 s, and 0.125 A after 4 s + 0.5 s*1.125/1.2 = 4.46875 s.
    run.to(1.6).is("x.limit", 1.25, 0.0);
    let ends = passes(&mut run, "x.enable", 0.5, 4.4, 1e-4);
    assert!((ends - 4.518_75).abs() < 2e-4, "{ends}");
    run.to(5.7).is("x.limit", 0.0, 0.0);
    // 4.05 V come back after 5.75 s.
    run.to(5.76).is("x.enable", 1.0, 0.0).is("x.limit", 1.25, 0.0);
}

#[test]
fn a_charger_is_careful_again_with_a_battery_that_was_emptied() {
    // At 2.85 V, 5 % below 3 V, the current falls back to that for an empty battery.
    let mut run = bench(&circuit(
        &[
            ("x", "electronics.supplies.charge_logic"),
            (
                "v",
                "foundation.signal.sources.time_table(t_table = {[0, 1, 2, 3], 's'}, y_table = {[3.5, 3.5, 2.5, 3.5], 'V'})",
            ),
            ("i", "foundation.signal.sources.constant(c = {1, 'A'})"),
            ("s", "V 1"),
            ("r", "R 1"),
        ],
        "v.y x.v; i.y x.i; s.p r.p; s.n r.n 0",
    ));
    run.to(1.64).is("x.limit", 1.25, 0.0);
    run.to(1.66).is("x.limit", 0.125, 0.0);
    run.to(2.49).is("x.limit", 0.125, 0.0);
    run.to(2.51).is("x.limit", 1.25, 0.0);
}
