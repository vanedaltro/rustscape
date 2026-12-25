//! Devices of compiled libraries in circuits.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod common;

use common::agree::Bench;
use common::{
    circuit, close, devices, good, library, path, prepared, project, scape, show, source,
};
use rustscape_analysis::{Analysis, noise, small_signal_point, stimulated};
use rustscape_lang::model::Project;
use rustscape_osdi::Devices;
use rustscape_solve::{Progress, Simulator, Start};
use rustscape_vams::{Modules, Project as VerilogA};

/// The voltage equivalent of a temperature.
fn thermal(temperature: f64) -> f64 {
    1.380_649e-23 * temperature / 1.602_176_634e-19
}

/// The current through a diode with a resistance in series, found by halving.
fn diode_current(supply: f64, resistance: f64, [is, n, temperature]: [f64; 3]) -> f64 {
    let law = |v: f64| is * (v / (n * thermal(temperature))).exp_m1() + 1e-12 * v;
    let (mut low, mut high) = (supply.min(0.0), supply.max(0.0));
    for _ in 0..200 {
        let middle = f64::midpoint(low, high);
        let more = middle + resistance * law(middle) > supply;
        *(if more { &mut high } else { &mut low }) = middle;
    }
    law(low)
}

#[test]
fn a_diode_follows_its_law() {
    for minor in [4, 5] {
        let devices = devices(minor);
        let cases = [
            ("", 1000.0, 1.0, [1e-14, 1.0, 300.15]),
            ("rs = 20", 1020.0, 1.0, [1e-14, 1.0, 300.15]),
            ("is = 2e-13, n = 1.5", 1000.0, 1.0, [2e-13, 1.5, 300.15]),
            ("temperature = {400, 'K'}", 1000.0, 1.0, [1e-14, 1.0, 400.0]),
            // Three devices with a third of the current each.
            ("m = 3, rs = 30", 3030.0, 3.0, [1e-14, 1.0, 300.15]),
        ];
        for (parameters, resistance, many, law) in cases {
            for supply in [5.0, 0.3, -2.0] {
                let text = scape(
                    &format!(
                        "s = source({supply}); r = resistor(1000); d = diode({parameters}); g = ground"
                    ),
                    "s.p, r.p; r.n, d.a; d.c, g.V; s.n, g.V",
                );
                let mut run = circuit(&devices, &text, &[]).run();
                good(run.start(&Start::Steady));
                let expected = many * diode_current(supply, resistance, law);
                close(run.value("r.i").unwrap(), expected, 1e-6);
            }
        }
    }
}

fn diode() -> Bench {
    let parameters = "is = 2e-14, n = 1.05, rs = 5, cj = 2e-12, tt = 5e-9, kf = 1e-12";
    Bench {
        devices: [format!("diode({parameters})"), format!("own_diode({parameters})")],
        sources: vec![("a", -4.0, 0.9, 20), ("c", 0.0, 0.4, 2)],
        least: 1e-12,
        ground: None,
        grounded: &[],
        input: "a",
        output: "c",
        supply: 0.0,
        levels: [1.5, -2.0],
        resistance: [1e3, 1e3],
        load: 1e-12,
        span: 400e-9,
        frequencies: [1e3, 1e10],
    }
}

fn transistor() -> Bench {
    let parameters = "w = {2, 'um'}, l = {0.2, 'um'}, vto = {0.45, 'V'}, cox = 0.01";
    Bench {
        devices: [
            format!("transistor({parameters})"),
            "own_transistor(w = 2e-6, l = 2e-7, vto = 0.45, cox = 0.01)".to_owned(),
        ],
        sources: vec![("d", 0.0, 1.2, 12), ("g", 0.0, 1.2, 6), ("b", -0.2, 0.0, 0)],
        least: 1e-12,
        ground: Some("s"),
        grounded: &["s", "b"],
        input: "g",
        output: "d",
        supply: 1.2,
        levels: [0.5, 1.2],
        resistance: [1e3, 2e3],
        load: 1e-14,
        span: 2e-9,
        frequencies: [1e6, 1e12],
    }
}

/// The two implementations differ only by rounding, and the runs in time by the
/// steps that the solver chooses.
#[test]
fn compiled_and_native_devices_agree() {
    for bench in [diode(), transistor()] {
        let native = bench.native(&source("models.va"));
        for minor in [4, 5] {
            let errors = bench.compare(&devices(minor), &native);
            println!("{errors:?}");
            assert!(errors.sweep < 1e-5 && errors.response < 1e-5, "{errors:?}");
            assert!(errors.noise < 1e-5 && errors.time < 1e-4, "{errors:?}");
        }
    }
}

/// A module in Verilog-A can have compiled models as parts, by their names.
#[test]
fn a_module_can_contain_a_compiled_model() {
    let module = "`include \"disciplines.vams\"
module pair(p, n);
    inout p, n;
    electrical p, n, m;
    parameter real r = 1;
    analog I(p, m) <+ V(p, m) / r;
    diode #(.is(2e-13), .n(1.5)) d(m, n);
endmodule
";
    let modules = || Modules::new(VerilogA::new().source("two.va", module));
    let text =
        scape("s = source(3); x = pair(r = 500); g = ground", "s.p, x.p; x.n, g.V; s.n, g.V");
    for minor in [4, 5] {
        let devices = devices(minor);
        let project =
            Project::new().foreign(devices.clone()).foreign(modules()).source("bench.scape", &text);
        let mut run = prepared(good(project.model("bench", &[])), &devices, &[]).run();
        good(run.start(&Start::Steady));
        close(-run.value("s.i").unwrap(), diode_current(3.0, 500.0, [2e-13, 1.5, 300.15]), 1e-6);
    }
}

/// Starts a circuit from rest.
fn started(devices: &Devices, parts: &str, connections: &str) -> Simulator {
    let mut run = circuit(devices, &scape(parts, connections), &[]).run();
    good(run.start(&Start::Steady));
    run
}

#[test]
fn a_node_that_stays_inside_is_an_unknown() {
    let devices = devices(5);
    // The power heats a resistance of 100 Ohm by 1 % for each kelvin.
    let warm = |rth: f64| {
        let power = |rise: f64| 100.0 / (100.0 * (1.0 + 0.01 * rise));
        (0..200).fold(0.0, |rise, _| f64::midpoint(rise, rth * power(rise)))
    };
    let mut run = started(
        &devices,
        "s = source(10); x = heater(terminals = 2); g = ground",
        "s.p, x.p; s.n, g.V; x.n, g.V",
    );
    close(run.value("x.dt").unwrap(), warm(50.0), 1e-6);
    close(-run.value("s.i").unwrap(), 0.1 / (1.0 + 0.01 * warm(50.0)), 1e-6);
    // It takes no time to say so, but the heat is stored for a while.
    good(run.advance(1.0));
    close(run.value("x.dt").unwrap(), warm(50.0), 1e-6);
    // Connected, it is a thermal port, and the model has no path of its own.
    let run = started(
        &devices,
        "s = source(10); x = heater(); g = ground; \
         r = foundation.thermal.elements.resistance(resistance = {20, 'K/W'}); \
         t = foundation.thermal.elements.reference",
        "s.p, x.p; s.n, g.V; x.n, g.V; x.dt, r.A; r.B, t.H",
    );
    close(run.value("r.T").unwrap(), warm(20.0), 1e-6);
}

/// The value of something at some times.
fn over_time(run: &mut Simulator, name: &str, times: &[f64]) -> Vec<f64> {
    let mut at = |time: &f64| {
        good(run.advance(*time));
        run.value(name).unwrap()
    };
    times.iter().map(&mut at).collect()
}

#[test]
fn an_inductance_and_a_capacitance_follow_their_laws() {
    let devices = devices(4);
    // 1 mH and 10 Ohm: 100 us.
    let mut run = started(
        &devices,
        "s = drive(high = 5, delay = 0.0001, width = 1, slope = 1e-9); r = resistor(10); \
         x = coil(l = {1, 'mH'}); g = ground",
        "s.p, r.p; r.n, x.p; x.n, g.V; s.n, g.V",
    );
    for (value, time) in over_time(&mut run, "r.i", &[2e-4, 5e-4]).iter().zip([1e-4_f64, 4e-4]) {
        close(*value, 0.5 * -(-time / 1e-4).exp_m1(), 1e-4);
    }
    // 1 uF and 1 kOhm: 1 ms. The junction is closed.
    let mut run = started(
        &devices,
        "s = drive(high = -1, delay = 0.001, width = 1, slope = 1e-9); r = resistor(1000); \
         x = diode(cj = {1, 'uF'}, is = 1e-30); g = ground",
        "s.p, r.p; r.n, x.a; x.c, g.V; s.n, g.V",
    );
    for (value, time) in over_time(&mut run, "r.v", &[2e-3, 4e-3]).iter().zip([1.0_f64, 3.0]) {
        close(*value, -(-time).exp(), 1e-4);
    }
}

#[test]
fn shot_noise_follows_its_law() {
    let circuit = circuit(
        &devices(5),
        &scape(
            "s = source(5); r = resistor(1000); d = diode(m = 2); g = ground",
            "s.p, r.p; r.n, d.a; d.c, g.V; s.n, g.V",
        ),
        &[],
    );
    let experiment = circuit.experiment().from_start(Start::Steady);
    let run = good(small_signal_point(&experiment, Analysis::Noise)).run;
    let current = run.value("r.i").unwrap();
    // The junction conducts by i / vt, in parallel with the resistance.
    let conductance = (current + 2e-14) / thermal(300.15) + 1e-3 + 2e-12;
    let found = good(noise(&run, "r.v", None, &[10.0, 1e6])).density();
    for density in found {
        close(density, 2.0 * 1.602_176_634e-19 * current / conductance.powi(2), 1e-5);
    }
}

#[test]
fn results_of_a_model_are_shown_when_wanted() {
    let circuit = |results: &str| {
        let device = format!("s = source(0.6); d = diode({results}); g = ground");
        let connections = "s.p, d.a; d.c, g.V; s.n, g.V";
        good(project(&devices(4), &scape(&device, connections)).model("bench", &[]))
    };
    let run = started(
        &devices(4),
        "s = source(0.6); d = diode(results = 'id'); g = ground",
        "s.p, d.a; d.c, g.V; s.n, g.V",
    );
    let expected = 1e-14 * (0.6 / thermal(300.15)).exp_m1() + 0.6e-12;
    close(run.value("d.id").unwrap(), expected, 1e-9);
    assert!(circuit("").variable("d.id").is_none());
    let error = refused(4, "diode(results = 'ib')");
    assert!(error.contains("names `ib`; the model gives id, evaluations"), "{error}");
}

/// What is wrong with a device between two nodes.
fn refused(minor: u32, device: &str) -> String {
    let text = scape(&format!("s = source(1); x = {device}; g = ground"), "s.n, g.V");
    match project(&devices(minor), &text).model("bench", &[]) {
        Ok(_) => panic!("`{device}` is accepted"),
        Err(errors) => show(&errors),
    }
}

#[test]
fn wrong_parameters_are_refused_by_name() {
    let cases = [
        ("diode(is = -1)", "does not accept the value of `is`"),
        ("diode(n = 20)", "does not accept the value of `n`"),
        ("diode(m = 0)", "does not accept the value of `m`"),
        ("diode(area = 1)", "`area`"),
        ("diode(is = 'much')", "`is`"),
        ("diode(rs = {1, 'V'})", "`rs`"),
        ("diode(temperature = -5)", "absolute zero"),
        ("heater(terminals = 4)", "from 1 to 3"),
        ("heater(terminals = 1.5)", "whole number"),
        ("talker(ends = 0.5)", "whole number"),
        ("talker(mode = 3)", "`mode`"),
        ("talker(factors = [1 2])", "`factors`"),
        ("talker(mode = 'refuse')", "fatal error: there is no such device"),
        ("talker(mode = 'ask')", "unknown $simparam gmin"),
    ];
    for (device, expected) in cases {
        let error = refused(4, device);
        assert!(error.contains(expected), "{device}: {error}");
    }
}

#[test]
fn lists_texts_and_values_of_the_simulator_reach_the_model() {
    let current = |devices: &Devices, parameters: &str| {
        let run = started(
            devices,
            &format!("s = source(2); x = talker({parameters}); g = ground"),
            "s.p, x.p; s.n, g.V; x.n, g.V",
        );
        -run.value("s.i").unwrap()
    };
    let devices = devices(5);
    close(current(&devices, ""), 2e-3, 1e-9);
    close(current(&devices, "g = {0.5, 'S'}, factors = [2 3 0.5]"), 3.0, 1e-9);
    // No model can ask for the first name.
    let known = vec![("a\0b".to_owned(), 7.0), ("gmin".to_owned(), 0.25)];
    let known = Devices::with_simulator_values(vec![library(5)], known);
    close(current(&known, "mode = 'ask'"), 0.5, 1e-9);
}

#[test]
fn a_model_knows_the_analysis() {
    let text = |mode: &str| {
        scape(
            &format!(
                "s = drive(low = 1); r = resistor(1000); x = talker(mode = '{mode}'); g = ground"
            ),
            "s.p, r.p; r.n, x.p; x.n, g.V; s.n, g.V",
        )
    };
    // Twice the conductance for small signals only.
    let small = circuit(&devices(4), &text("small"), &[]);
    let experiment = small.experiment().from_start(Start::Steady);
    let run = good(small_signal_point(&experiment, Analysis::Frequency)).run;
    let response = good(stimulated(&run, "ac", &["r.v"], &[1.0]))[0][0];
    close(response.re, 2.0 / 3.0, 1e-9);
    // And at rest, but not later.
    let mut run = circuit(&devices(4), &text("start"), &[]).run();
    good(run.start(&Start::Steady));
    close(run.value("r.v").unwrap(), 2.0 / 3.0, 1e-9);
    close(over_time(&mut run, "r.v", &[1.0])[0], 0.5, 1e-9);
}

#[test]
fn a_conductance_can_follow_the_time() {
    for minor in [4, 5] {
        let mut run = started(
            &devices(minor),
            "s = source(1); r = resistor(1000); x = talker(mode = 'time'); g = ground",
            "s.p, r.p; r.n, x.p; x.n, g.V; s.n, g.V",
        );
        // With 1 mS for each second.
        for (value, time) in over_time(&mut run, "r.v", &[0.5, 3.0]).iter().zip([0.5, 3.0]) {
            close(*value, time / (1.0 + time), 1e-6);
        }
    }
}

/// When a device is examined, it does not show what it does later or in another
/// analysis.
#[test]
fn what_begins_later_is_not_lost() {
    for minor in [4, 5] {
        let devices = Devices::new(vec![Devices::load(path(minor, &["-DMORE"])).unwrap()]);
        let run = |kind: u32| {
            let parts =
                format!("s = source(1); r = resistor(1000); x = late(kind = {kind}); g = ground");
            started(&devices, &parts, "s.p, r.p; r.n, x.p; x.n, g.V; s.n, g.V")
        };
        let mut later = run(0);
        assert_eq!(over_time(&mut later, "r.i", &[1.0, 4.0]), [0.0, 0.0]);
        close(over_time(&mut later, "r.i", &[6.0])[0], 1e-3, 1e-9);
        let mut moving = run(1);
        close(over_time(&mut moving, "r.i", &[1.0])[0], 1e-3, 1e-9);
        // A charge was taken for a constant. That is said, not ignored.
        let mut charge = run(2);
        good(charge.advance(4.0));
        let error = show(&charge.advance(6.0).err().unwrap());
        assert!(error.contains("the charge of `x` at `p` changes here"), "{error}");
    }
}

/// A slowly growing voltage at a model that watches it.
fn ramp(parameters: &str) -> Simulator {
    started(
        &devices(5),
        &format!(
            "s = drive(high = 1, delay = 0.01, slope = 1, width = 5); x = talker({parameters}); g = ground"
        ),
        "s.p, x.p; s.n, g.V; x.n, g.V",
    )
}

#[test]
fn a_model_can_write_and_end_a_run() {
    let mut run = ramp("loud = 0.5");
    good(run.advance(0.4));
    assert_eq!(run.messages(), []);
    good(run.advance(1.0));
    let messages = run.take_messages();
    assert_ne!(messages, []);
    for message in messages {
        // It says the voltage, which follows the time.
        let volts: f64 = message.text.strip_suffix(" V\n").unwrap().parse().unwrap();
        close(volts, message.time - 0.01, 1e-4);
        assert!(message.time > 0.51 && message.origin.to_string().contains(".osdi"));
    }
    let mut run = ramp("limit = 0.5, ends = 4");
    assert!(matches!(good(run.advance(1.0)), Progress::Finished));
    assert!(run.time() >= 0.51 && run.time() < 1.0);
    let mut run = ramp("limit = 0.5, ends = 8");
    assert!(matches!(good(run.advance(1.0)), Progress::Paused));
    let mut run = ramp("limit = 0.5, ends = 2");
    let errors = show(&run.advance(1.0).err().unwrap());
    assert!(errors.contains("`x` ended the simulation") && errors.contains("V is too much"));
    // At the start, too.
    let text = scape(
        "s = source(1); x = talker(limit = 0.5, ends = 2); g = ground",
        "s.p, x.p; s.n, g.V; x.n, g.V",
    );
    let errors = circuit(&devices(4), &text, &[]).run().start(&Start::Steady);
    assert!(show(&errors.err().unwrap()).contains("1.0 V is too much"));
}

#[test]
fn a_warning_of_the_setup_is_shown() {
    let text = scape(
        "s = source(1); x = talker(mode = 'warm'); g = ground",
        "s.p, x.p; s.n, g.V; x.n, g.V",
    );
    let warnings = show(&circuit(&devices(4), &text, &[]).warnings);
    assert!(warnings.contains("`talker` says: 300.15 K is warm"), "{warnings}");
}

#[test]
fn a_model_can_ask_for_short_steps() {
    let steps = |parameters: &str| {
        let mut run = ramp(parameters);
        good(run.advance(1.0));
        run.statistics().steps
    };
    let (free, short) = (steps(""), steps("step = {5, 'ms'}"));
    assert!((200..250).contains(&short) && free < 100, "{free} and {short}");
}

#[test]
fn a_line_repeats_its_input_later() {
    let mut run = started(
        &devices(5),
        "s = drive(high = 1, delay = 0.001, slope = 0.001, width = 1); \
         x = line(td = {2, 'ms'}); r = resistor(1); g = ground",
        "s.p, x.in; s.n, g.V; x.out, r.p; r.n, g.V",
    );
    // The voltage grows from 1 ms to 2 ms, and half of it is at the output.
    let found = over_time(&mut run, "r.v", &[2.9e-3, 3.25e-3, 3.75e-3, 5e-3]);
    for (found, expected) in found.iter().zip([0.0, 0.125, 0.375, 0.5]) {
        assert!((found - expected).abs() < 1e-5, "{found}, not {expected}");
    }
}

#[test]
fn limits_of_a_model_help_the_solver() {
    let text = scape("s = source(5); d = diode(m = 2); g = ground", "s.n, g.V; s.p, d.a; d.c, g.V");
    let limits = |devices: &Devices| {
        let model = good(project(devices, &text).model("bench", &[]));
        (model.analog.limits.len(), show(&model.warnings))
    };
    assert_eq!(limits(&devices(4)), (1, String::new()));
    // A function that is not known limits nothing, which is said.
    let unknown = Devices::load(path(4, &["-DFLAW=1"])).unwrap();
    assert!(show(unknown.notes()).contains("no limiter `mylim`"));
    let (count, warnings) = limits(&Devices::new(vec![unknown]));
    assert!(count == 0 && warnings.contains("`mylim`"), "{warnings}");
}

#[test]
fn runs_in_several_threads_have_their_own_devices() {
    let circuit = circuit(
        &devices(4),
        &scape(
            "s = source(1); r = resistor(1000); d = diode(); g = ground",
            "s.p, r.p; r.n, d.a; d.c, g.V; s.n, g.V",
        ),
        &["s.v0"],
    );
    let current = &|supply: f64| {
        let experiment = circuit.experiment().from_start(Start::Steady).with("s.v0", supply);
        good(small_signal_point(&experiment, Analysis::OperatingPoint)).run.value("r.i").unwrap()
    };
    std::thread::scope(|scope| {
        for worker in 0..4 {
            scope.spawn(move || {
                for step in 0..50 {
                    let supply = 0.6 + 0.01 * f64::from(step) + 0.003 * f64::from(worker);
                    close(
                        current(supply),
                        diode_current(supply, 1000.0, [1e-14, 1.0, 300.15]),
                        1e-6,
                    );
                }
            });
        }
    });
}
