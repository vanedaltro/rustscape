//! Comparators, amplifiers, references, timers, logic and converters between analog and
//! digital against closed forms.

use crate::bench::account;
use crate::board::{circuit, passes, run_with};
use crate::{bench, near, usual};

const A: &str = "electronics.analog";
const D: &str = "electronics.digital";

/// A voltage that follows straight lines between points in seconds and volts.
fn lines(points: &[(f64, f64)]) -> [String; 2] {
    let list = |k: fn(&(f64, f64)) -> f64| {
        points.iter().map(|point| k(point).to_string()).collect::<Vec<_>>().join(", ")
    };
    [
        "foundation.electrical.sources.controlled_voltage".to_owned(),
        format!(
            "foundation.signal.sources.time_table(t_table = {{[{}], 's'}}, y_table = {{[{}], 'V'}})",
            list(|point| point.0),
            list(|point| point.1)
        ),
    ]
}

#[test]
fn a_comparator_changes_at_its_thresholds_after_its_delay() {
    let [source, wave] = lines(&[(0.0, 0.0), (1e-3, 2.0), (2e-3, 0.0)]);
    for (drain, load, high) in [("false", "R 1e5", 5.0 * 1e5 / 100_060.0), ("true", "R 1e4", 3.0)] {
        // An open drain is pulled up to another supply.
        let up = if drain == "true" { "V 3" } else { "V 0" };
        let part = format!(
            "{A}.comparator(V_hys = {{20, 'mV'}}, V_os = {{1, 'mV'}}, open_drain = {drain})"
        );
        let mut run = bench(&circuit(
            &[
                ("x", &part),
                ("s", "V 5"),
                ("a", &source),
                ("w", &wave),
                ("b", "V 1"),
                ("r", load),
                ("u", up),
            ],
            "w.y a.vT; a.p x.a; b.p x.b; s.p x.p; x.y r.p; r.n u.p; s.n x.n a.n b.n u.n 0",
        ));
        run.to(0.1e-3);
        let low = run.value("x.y.v");
        assert!(low < 0.02, "{low}");
        // 2 V/ms reach 1 V + 10 mV - 1 mV after 504.5 us, and fall to 1 V - 11 mV at 2 ms - 494.5 us.
        let rise = passes(&mut run, "x.stage.shown", 0.5, 0.0, 1e-7);
        assert!((rise - 505.5e-6).abs() < 1.1e-7, "{rise}");
        run.to(1e-3).is("x.y.v", high, 1e-3);
        let fall = passes(&mut run, "x.stage.shown", 0.5, 0.0, 1e-7);
        assert!((fall - 1506.5e-6).abs() < 1.1e-7, "{fall}");
        run.to(2e-3).audit(&["s", "a", "b", "u"]);
    }
}

#[test]
fn a_comparator_oscillates_with_its_feedback() {
    // Half of the output is fed back, so the capacitor swings between 1/4 and 3/4 of the supply:
    // the period is 2 R C log 3, and twice the delay is lost at each turn.
    let mut run = bench(&circuit(
        &[
            (
                "x",
                &format!(
                    "{A}.comparator(R_high = {{1, 'mOhm'}}, R_low = {{1, 'mOhm'}}, t_delay = {{10, 'ns'}}, V_hys = {{0.1, 'mV'}})"
                ),
            ),
            ("s", "V 4"),
            ("r1", "R 1e6"),
            ("r2", "R 1e6"),
            ("r3", "R 1e6"),
            ("r", "R 1e5"),
            ("c", "C 1e-9"),
        ],
        "s.p x.p r1.p; r1.n r2.p x.a r3.p; r3.n x.y r.p; r.n c.p x.b; s.n x.n r2.n c.n 0",
    ));
    // The three resistors give 1/3 and 2/3 instead: log 2.
    let first = passes(&mut run, "x.stage.shown", 0.5, 1e-3, 1e-6);
    let second = passes(&mut run, "x.stage.shown", 0.5, first + 1e-6, 1e-6);
    let third = passes(&mut run, "x.stage.shown", 0.5, second + 1e-6, 1e-6);
    near(third - first, 2.0 * 1e-4 * f64::ln(2.0), 0.01);
    run.audit(&["s"]);
}

#[test]
fn an_instrumentation_amplifier_amplifies_the_difference() {
    let run = |more: &str, a: f64, b: f64, supply: f64, load: &str| {
        let part = format!("{A}.instrumentation_amplifier(V_os = {{0, 'V'}}{more})");
        let mut run = bench(&circuit(
            &[
                ("x", &part),
                ("s", &format!("V {supply}")),
                ("a", &format!("V {a}")),
                ("b", &format!("V {b}")),
                ("r", "V 1"),
                ("l", load),
            ],
            "s.p x.p; a.p x.a; b.p x.b; r.p x.r; x.o l.p; s.n x.n a.n b.n r.n l.n 0",
        ));
        run.to(1e-2).audit(&["s", "a", "b", "r"]);
        (run.value("x.o.v"), run.value("x.i_p"))
    };
    // G = 1 + 50 kOhm/500 Ohm = 101 around 1 V.
    let gain = 1.0 + 50_000.0 / 500.0;
    let (volts, supply) = run("", 2.51, 2.50, 5.0, "R 1e3");
    near(volts, (1.0 + gain * (0.01 + 1.505e-5)) / 1.01, 1e-6);
    // The supply gives the current of the load and its own.
    near(supply, volts / 1e3 + 0.5e-3, 1e-6);
    // What both have in common enters with 1/cmrr, and an error adds.
    let common = run(", cmrr = 1000", 3.0, 3.0, 5.0, "R 1e6").0;
    near(common, 1.0 + gain * 2e-3, 2e-5);
    // The supply limits it on both sides.
    near(run("", 3.0, 2.0, 5.0, "R 1e9").0, 4.98, 1e-6);
    near(run("", 2.0, 3.0, 5.0, "R 1e9").0, 0.02, 1e-5);
    // Without a supply nothing drives the output.
    let (dead, taken) = run("", 0.6, 0.5, 0.0, "R 1e3");
    assert!(dead.abs() < 1e-9 && taken.abs() < 1e-9, "{dead} {taken}");
}

#[test]
fn an_instrumentation_amplifier_has_its_bandwidth() {
    // 12 MHz over a gain of 101 are a time constant of 1.340 us.
    let mut run = bench(&circuit(
        &[
            ("x", &format!("{A}.instrumentation_amplifier(V_os = {{0, 'V'}}, cmrr = 1e9)")),
            ("s", "V 5"),
            ("a", "P 0.02 1e-4 1"),
            ("b", "V 0"),
            ("r", "V 1"),
            ("l", "R 1e6"),
        ],
        "s.p x.p; a.p x.a; b.p x.b; r.p x.r; x.o l.p; s.n x.n a.n b.n r.n l.n 0",
    ));
    let gain = 1.0 + 50_000.0 / 500.0;
    let tau = gain / (2.0 * std::f64::consts::PI * 12e6);
    run.to(1e-4 + 1e-9 + tau);
    near(run.value("x.o.v") - 1.0, gain * 0.02 * (1.0 - f64::exp(-1.0)), 2e-3);
}

#[test]
fn a_reference_holds_its_voltage() {
    // Joined with k: 2.495 V and 0.2 Ohm. The part itself takes 0.3 mA.
    let reference = |more: &str| format!("{A}.voltage_reference{more}");
    for milliamperes in [1.0, 20.0] {
        let mut run = bench(&circuit(
            &[("x", &reference("")), ("i", &format!("I {}", milliamperes * 1e-3))],
            "i.n x.k x.r; i.p x.a 0",
        ));
        let current = milliamperes * 1e-3 - 0.3e-3 - 2e-6;
        run.to(1e-3).is("x.r.v", 2.495 + 0.2 * current, 1e-6);
        run.audit(&["i"]);
    }
    // A divider of 10 kOhm and 10 kOhm doubles it, and 2 uA into r add 20 mV. At 75 degC it has moved by 1.5 parts in a thousand.
    let mut run = bench(&circuit(
        &[
            ("x", &reference("(T_a = {348.15, 'K'})")),
            ("s", "V 12"),
            ("r", "R 1000"),
            ("r1", "R 1e4"),
            ("r2", "R 1e4"),
        ],
        "s.p r.p; r.n x.k r1.p; r1.n r2.p x.r; s.n x.a r2.n 0",
    ));
    let held = 2.495 * (1.0 + 3e-5 * 50.0);
    near(run.to(1e-3).value("x.k.v"), 2.0 * held + 0.02, 1e-3);
    run.audit(&["s"]);
    // Too little current: 100 uA cannot keep it up, and 1 V does not open it.
    let mut run = bench(&circuit(
        &[("x", &reference("")), ("s", "V 1"), ("r", "R 1000")],
        "s.p r.p; r.n x.k x.r; s.n x.a 0",
    ));
    assert!(run.to(1e-3).value("x.r.v") < 1.0);
}

fn timer(reset: &str) -> (Vec<(&'static str, String)>, String) {
    (
        vec![
            ("x", format!("{A}.timer")),
            ("s", "V 5".to_owned()),
            ("r1", "R 1e4".to_owned()),
            ("r2", "R 4.7e4".to_owned()),
            ("c", "C 1e-8".to_owned()),
            ("l", "R 1e5".to_owned()),
        ],
        format!(
            "s.p x.p r1.p; r1.n x.discharge r2.p; r2.n x.trigger x.threshold c.p; x.y l.p; s.n x.n c.n l.n 0{reset}"
        ),
    )
}

fn built(parts: &[(&'static str, String)], nets: &str) -> String {
    let parts: Vec<(&str, &str)> =
        parts.iter().map(|(name, part)| (*name, part.as_str())).collect();
    circuit(&parts, nets)
}

#[test]
fn a_timer_oscillates_with_the_period_of_its_resistors() {
    let (parts, nets) = timer("");
    let mut run = bench(&built(&parts, &nets));
    let rises = passes(&mut run, "x.y.v", 2.5, 2e-3, 1e-6);
    let start = if run.value("x.y.v") > 2.5 {
        rises
    } else {
        passes(&mut run, "x.y.v", 2.5, rises + 1e-6, 1e-6)
    };
    let falls = passes(&mut run, "x.y.v", 2.5, start + 1e-6, 1e-6);
    let again = passes(&mut run, "x.y.v", 2.5, falls + 1e-6, 1e-6);
    near(falls - start, f64::ln(2.0) * 57e3 * 1e-8, 5e-3);
    near(again - start, f64::ln(2.0) * 104e3 * 1e-8, 5e-3);
    run.audit(&["s"]);
    // Below its supply it does nothing: the capacitor charges, and y is open.
    let (mut parts, nets) = timer("");
    parts[1].1 = "V 1.5".to_owned();
    let mut run = bench(&built(&parts, &nets));
    run.to(0.02).is("x.y.v", 0.0, 1e-3).is("c.vc", 1.5, 1e-3);
}

#[test]
fn a_timer_makes_one_pulse_and_obeys_its_reset() {
    // log(3) R C = 1.0986 ms after the trigger falls for 10 us, and shorter with a reset.
    for (reset, expected) in [("V 5", f64::ln(3.0) * 1e-3), ("low", 0.4e-3)] {
        let [source, wave] = lines(&[(0.0, 5.0), (0.499e-3, 5.0), (0.5e-3, 0.0), (1.0, 0.0)]);
        let mut parts = vec![
            ("x", format!("{A}.timer")),
            ("s", "V 5".to_owned()),
            ("r", "R 1e5".to_owned()),
            ("c", "C 1e-8".to_owned()),
            ("l", "R 1e5".to_owned()),
            ("t", "P -5 1e-4 1e-5".to_owned()),
            ("lift", "V 5".to_owned()),
        ];
        if reset == "low" {
            parts.extend([("n", source), ("w", wave)]);
        } else {
            parts.push(("n", reset.to_owned()));
        }
        let control = if reset == "low" { "w.y n.vT;" } else { "" };
        let nets = format!(
            "s.p x.p r.p; r.n x.discharge x.threshold c.p; t.p x.trigger; t.n lift.p; n.p x.reset; x.y l.p; {control} s.n x.n c.n l.n lift.n n.n 0"
        );
        let mut run = bench(&built(&parts, &nets));
        run.to(0.9e-4).is("x.y.v", 0.0, 1e-3);
        let start = passes(&mut run, "x.y.v", 2.5, 0.99e-4, 1e-7);
        let ends = passes(&mut run, "x.y.v", 2.5, start + 1e-5, 1e-6);
        assert!((ends - start - expected).abs() < 5e-3 * expected, "{} {expected}", ends - start);
        run.to(ends + 1e-3).is("x.y.v", 0.0, 1e-3);
    }
}

#[test]
fn a_long_trigger_keeps_a_timer_high() {
    // As the common part does, the trigger wins as long as it is low.
    let mut run = bench(&circuit(
        &[
            ("x", &format!("{A}.timer")),
            ("s", "V 5"),
            ("t", "P 5 1e-3 1"),
            ("l", "R 1e5"),
            ("h", "V 4"),
        ],
        "s.p x.p; t.p x.trigger; h.p x.threshold; x.y l.p; s.n t.n h.n x.n l.n 0",
    ));
    run.to(0.9e-3).is("x.y.v", 5.0, 0.01);
    run.to(1.1e-3).is("x.y.v", 0.0, 0.01);
}

#[test]
fn gates_compute_what_their_kind_says() {
    let truth: [(&str, [f64; 4]); 8] = [
        ("and_gate", [0.0, 0.0, 0.0, 1.0]),
        ("or_gate", [0.0, 1.0, 1.0, 1.0]),
        ("nand_gate", [1.0, 1.0, 1.0, 0.0]),
        ("nor_gate", [1.0, 0.0, 0.0, 0.0]),
        ("xor_gate", [0.0, 1.0, 1.0, 0.0]),
        ("xnor_gate", [1.0, 0.0, 0.0, 1.0]),
        ("buffer", [0.0, 1.0, 0.0, 1.0]),
        ("inverter", [1.0, 0.0, 1.0, 0.0]),
    ];
    for (kind, wanted) in truth {
        // a is high in the second and fourth microsecond, and b in the third and fourth.
        let mut run = bench(&circuit(
            &[
                ("x", &format!("{D}.logic_gate(kind = {D}.gate_kind.{kind})")),
                ("s", "V 5"),
                (
                    "a",
                    "foundation.electrical.sources.pulse_voltage(v_high = {5, 'V'}, t_delay = {1, 'us'}, t_width = {1, 'us'}, t_period = {2, 'us'}, t_rise = {1, 'ns'}, t_fall = {1, 'ns'})",
                ),
                ("b", "P 5 2e-6 10e-6"),
                ("l", "R 1000"),
            ],
            "s.p x.p; a.p x.a; b.p x.b; x.y l.p; s.n x.n a.n b.n l.n 0",
        ));
        for (k, level) in wanted.into_iter().enumerate() {
            // Loaded with 5 mA, the output is 40 Ohm away from the supply.
            #[allow(clippy::cast_precision_loss)]
            run.to(0.5e-6 + k as f64 * 1e-6).is("x.y.v", level * 5.0 * 1000.0 / 1040.0, 1e-9);
        }
        run.audit(&["s", "a", "b"]);
    }
}

#[test]
fn a_gate_changes_at_its_thresholds_and_not_between() {
    let [source, wave] = lines(&[(0.0, 0.0), (1e-3, 3.3), (2e-3, 0.0)]);
    let mut run = bench(&circuit(
        &[
            ("x", &format!("{D}.logic_gate(kind = {D}.gate_kind.buffer, t_delay = {{50, 'ns'}})")),
            ("s", "V 3.3"),
            ("a", &source),
            ("w", &wave),
        ],
        "w.y a.vT; s.p x.p; a.p x.a; s.n x.n a.n 0",
    ));
    let rise = passes(&mut run, "x.stage.shown", 0.5, 0.0, 1e-8);
    assert!((rise - 0.7e-3 - 50e-9).abs() < 1.1e-8, "{rise}");
    let fall = passes(&mut run, "x.stage.shown", 0.5, rise + 1e-8, 1e-8);
    assert!((fall - 1.7e-3 - 50e-9).abs() < 1.1e-8, "{fall}");
}

#[test]
fn a_ring_of_three_inverters_has_the_period_of_six_delays() {
    let gate = format!("{D}.logic_gate(kind = {D}.gate_kind.inverter)");
    let mut run = bench(&circuit(
        &[("a", &gate), ("b", &gate), ("c", &gate), ("s", "V 5")],
        "s.p a.p b.p c.p; a.y b.a; b.y c.a; c.y a.a; s.n a.n b.n c.n 0",
    ));
    // At first all outputs rise together, which goes on as a tone of one third or, as here, all in step.
    let one = passes(&mut run, "a.stage.shown", 0.5, 1e-6, 1e-10);
    let two = passes(&mut run, "a.stage.shown", 0.5, one + 1e-10, 1e-10);
    let three = passes(&mut run, "a.stage.shown", 0.5, two + 1e-10, 1e-10);
    let period = three - one;
    assert!((period - 20e-9).abs() < 3e-10 || (period - 60e-9).abs() < 3e-10, "{period}");
    // Without a supply nothing happens.
    let mut run = bench(&circuit(
        &[("a", &gate), ("s", "V 0"), ("l", "R 1e4"), ("h", "V 5")],
        "s.p a.p; h.p l.p; l.n a.y; s.n a.n h.n 0",
    ));
    run.to(1e-6).is("a.y.v", 5.0, 1e-3);
}

#[test]
fn flip_flops_count() {
    // Two of them divide 1 MHz by four; clear stops them.
    let part = format!("{D}.flip_flop");
    let mut run = bench(&circuit(
        &[
            ("f", &part),
            ("g", &part),
            ("s", "V 5"),
            (
                "c",
                "foundation.electrical.sources.pulse_voltage(v_high = {5, 'V'}, t_delay = {0.5, 'us'}, t_width = {0.5, 'us'}, t_period = {1, 'us'}, t_rise = {1, 'ns'}, t_fall = {1, 'ns'})",
            ),
            ("e", "P -5 10.2e-6 1"),
            ("up", "V 5"),
        ],
        "s.p f.p g.p; c.p f.c; f.q_not f.d g.c; g.q_not g.d; e.p f.clear g.clear; e.n up.p; s.n c.n up.n f.n g.n 0",
    ));
    for edges in 1..=10_u32 {
        run.to(f64::from(edges) * 1e-6 - 0.2e-6);
        // The second one advances when q of the first one falls.
        let (first, second) = (edges % 2, (edges / 2) % 2);
        run.is("f.stage.shown", f64::from(first), 0.0).is("g.stage.shown", f64::from(second), 0.0);
    }
    run.to(10.7e-6).is("f.stage.shown", 0.0, 0.0).is("g.stage.shown", 0.0, 0.0);
    run.audit(&["s", "c", "e", "up"]);
}

#[test]
fn converters_between_analog_and_digital_have_equal_steps() {
    // 8 bits of 2.56 V are 10 mV. A slow ramp passes one step in each reading of 1 ms.
    let [source, wave] = lines(&[(0.0, -0.045), (0.3, 2.955)]);
    let mut run = run_with(
        usual(),
        &circuit(
            &[
                ("x", &format!("{D}.analog_to_digital(bits = 8, t_convert = {{0.1, 'ms'}})")),
                ("y", &format!("{D}.digital_to_analog(bits = 8)")),
                ("s", "V 5"),
                ("r", "V 2.56"),
                ("a", &source),
                ("w", &wave),
                ("l", "R 1e6"),
            ],
            "w.y a.vT; a.p x.a; r.p x.r y.r; s.p y.p; y.o l.p; x.code y.code; s.n r.n a.n x.g y.n l.n 0",
        ),
    );
    for k in [2, 5, 17, 130, 259, 280] {
        // Read at k ms: -45 mV + 10 mV k, in the middle of a step.
        run.to(f64::from(k) * 1e-3 + 0.05e-3);
        run.is("x.code", f64::from((k - 6).clamp(0, 255)), 0.0);
        run.to(f64::from(k) * 1e-3 + 0.5e-3);
        let code = f64::from((k - 5).clamp(0, 255));
        run.is("x.code", code, 0.0).is("x.voltage", code * 0.01, 1e-12);
        // The output stage cannot go below 20 mV.
        run.is("y.o.v", f64::max(code * 0.01, 0.02), 4e-5);
    }
    run.audit(&["s", "r", "a"]);
    // Errors of the slope and of the zero.
    let part = format!("{D}.analog_to_digital(bits = 12, gain_error = 0.01, offset = -3)");
    let mut run = bench(&circuit(
        &[("x", &part), ("r", "V 4.096"), ("a", "V 1.0005")],
        "a.p x.a; r.p x.r; a.n r.n x.g 0",
    ));
    run.to(1e-4).is("x.code", f64::floor(1000.5 * 1.01 - 3.0), 0.0);
}

#[test]
fn a_converter_settles_as_stated() {
    // Half a step of 10 bits is left after 5 us.
    let mut run = bench(&circuit(
        &[
            ("y", &format!("{D}.digital_to_analog")),
            ("s", "V 5"),
            ("r", "V 4"),
            (
                "code",
                "foundation.signal.sources.step(before = 100, after = 900, t_step = {1, 'ms'})",
            ),
            ("l", "R 1e7"),
        ],
        "code.y y.code; r.p y.r; s.p y.p; y.o l.p; s.n r.n y.n l.n 0",
    ));
    run.to(1e-3).is("y.o.v", 100.0 / 256.0, 1e-5);
    run.to(1e-3 + 5e-6);
    let left = 900.0 / 256.0 - run.value("y.x");
    near(left, 800.0 / 256.0 / 2048.0, 1e-3);
}

#[test]
fn a_gate_driver_switches_a_gate_and_needs_its_supply() {
    let parts = |supply: &str| {
        circuit(
            &[
                ("x", "electronics.drivers.gate_driver"),
                ("s", supply),
                ("a", "P 3.3 1e-6 2e-6"),
                ("c", "C 1e-8"),
            ],
            "s.p x.p; a.p x.a; x.y c.p; s.n a.n x.g x.n c.n 0",
        )
    };
    // 12 Ohm and 10 nF: 120 ns after 60 ns; 8 Ohm on the way down after 50 ns.
    let mut run = bench(&parts("V 12"));
    run.to(1e-6 + 60e-9 + 120e-9);
    near(run.value("c.vc"), 12.0 * (1.0 - f64::exp(-1.0)), 5e-3);
    // The pulse needs 1 ns to rise and 0.7 ns to fall below the threshold of 0.8 V.
    run.to(3e-6 + 1.7e-9 + 50e-9 + 80e-9);
    near(run.value("c.vc"), 12.0 * f64::exp(-1.0), 0.02);
    let report = run.to(6e-6).audit(&["s", "a"]);
    account(&report, "c", 0.0, 0.0);
    // 8.2 V are not enough to start.
    let mut run = bench(&parts("V 8.2"));
    run.to(2e-6).is("c.vc", 0.0, 1e-3);
}

#[test]
fn two_drivers_make_a_half_bridge_without_a_short_circuit() {
    // The upper driver stands on the output, with a supply of its own. The delays leave 200 ns without any
    // closed switch.
    let driver = "electronics.drivers.gate_driver(t_rise = {250, 'ns'}, t_fall = {50, 'ns'})";
    let fet = "electronics.semiconductors.field_effect_transistor";
    let mut run = run_with(
        usual(),
        &circuit(
            &[
                ("high", driver),
                ("low", driver),
                ("up", "V 12"),
                ("down", "V 12"),
                ("bus", "V 24"),
                ("q1", fet),
                ("q2", fet),
                ("a", "foundation.electrical.sources.pulse_voltage(v_high = {5, 'V'}, t_delay = {5, 'us'}, t_width = {5, 'us'}, t_period = {10, 'us'}, t_rise = {5, 'ns'}, t_fall = {5, 'ns'})"),
                ("five", "V 5"),
                ("l", "foundation.electrical.elements.inductor(l = {100, 'uH'}, r = {4, 'Ohm'})"),
                ("half", "V 6"),
                ("iso", &format!("{D}.logic_gate(kind = {D}.gate_kind.inverter)")),
            ],
            "bus.p q1.d; q1.s q2.d up.n high.n l.p; up.p high.p; high.y q1.g; low.y q2.g; down.p low.p;
             a.p high.a iso.a; five.p iso.p; iso.y low.a; l.n half.p; bus.n q2.s down.n low.n low.g high.g a.n five.n iso.n half.n 0",
        ),
    );
    run.to(200e-6);
    // On average 12 V less 6 V drive 1.5 A through 4 Ohm. While both are open, the diodes keep the current flowing.
    let current = run.value("l.i_L");
    assert!(current > 1.2 && current < 1.7, "{current}");
    let report = run.audit(&["bus", "up", "down", "a", "five", "half"]);
    // A short circuit would take many times more.
    let lost: f64 = ["q1", "q2"].iter().map(|q| report.account(q).unwrap().dissipated).sum();
    let given = report.account("bus").unwrap().supplied;
    assert!(lost < 0.05 * given, "{lost} of {given}");
}

#[test]
fn two_gates_that_hold_each_other_keep_their_level() {
    // Both inputs of a latch rest, so nothing may change by itself. A pulse of 1 us then sets it.
    let gate = |more: &str| format!("{D}.logic_gate(kind = {D}.gate_kind.nor_gate{more})");
    let mut run = bench(&circuit(
        &[
            ("v", "V 5"),
            ("a", &gate(", start = 1")),
            ("b", &gate("")),
            ("set", "P 5 1e-4 1e-6"),
            ("reset", "V 0"),
            ("l", "R 1e4"),
        ],
        "v.p a.p b.p; set.p a.a; reset.p b.a; a.y b.b; b.y a.b l.p; v.n a.n b.n set.n reset.n l.n 0",
    ));
    for k in 1..=99 {
        let low = run.to(f64::from(k) * 1e-6 + 3e-9).value("l.v");
        assert!(low.abs() < 1e-6, "{low} after {k} us");
    }
    let high = 5.0 * 1e4 / 10_040.0;
    run.to(1.005e-4).is("l.v", high, 1e-3);
    run.to(1e-3).is("l.v", high, 1e-3);
}
