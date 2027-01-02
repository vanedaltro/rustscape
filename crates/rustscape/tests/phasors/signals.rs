//! Signals, operators, energy and analyses with amplitudes.

use std::f64::consts::PI;
use std::sync::Arc;

use rustscape::session::{CompileOptions, Options};
use rustscape::solver::{Settings, Simulator, Trim};

use crate::bench::{Both, build, close, compiled, narrow, phasor, run};

const SENSED: &str = "components
    s = ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
    d = dc_voltage(v0 = {OFFSET, 'V'});
    m = foundation.electrical.sensors.voltage;
    PARTS
  end
  connections
    connect(s.p, m.p);
    connect(s.n, d.p);
    connect(d.n, m.n, *);
    LINKS
  end";

fn sensed(offset: &str, parts: &str, links: &str) -> String {
    SENSED.replace("OFFSET", offset).replace("PARTS", parts).replace("LINKS", links)
}

#[test]
fn an_effective_value_and_an_average_are_ordinary_signals() {
    let text = sensed(
        "30",
        "e = foundation.signal.periodic_operators.RMS(f0 = {50, 'Hz'});
         a = foundation.signal.periodic_operators.average(f0 = {50, 'Hz'});",
        "connect(m.V, e.I); connect(m.V, a.I);",
    );
    let model = compiled(&build(&text, &[]), &phasor(50.0, &[]));
    let run = run(&model, &Options::until(0.05));
    close(run.value("a.O", None).unwrap(), 30.0, 1e-3);
    close(run.value("e.O", None).unwrap(), f64::sqrt(900.0 + 5000.0), 1e-2);
}

#[test]
fn a_delay_turns_an_amplitude() {
    let text = sensed(
        "30",
        "y = foundation.signal.delays.transport_delay(t_delay = {3, 'ms'});",
        "connect(m.V, y.u);",
    );
    let both = Both::new(&build(&text, &[]), 50.0, &[], 0.05);
    both.same_waves(&["y.y"], 0.004, 1e-3);
    let results = both.phasor.results();
    close(*results.phase("y.y").unwrap().last().unwrap(), -100.0 * PI * 0.003, 1e-6);
    close(*results.amplitude("y.y", None).unwrap().last().unwrap(), 100.0, 1e-4);
}

#[test]
fn a_history_is_what_the_delay_returns_at_that_time() {
    // The wave was there before the start, so the delayed one never changes.
    let part = "component late
                  parameters
                    T = {3, 'ms'};
                    w = {100*pi, '1/s'};
                  end
                  inputs
                    u = {0, 'V'};
                  end
                  outputs
                    y = {0, 'V'};
                  end
                  equations
                    y == delay(u, T, History = {100, 'V'}*sin(w*(time - T)));
                  end
                end";
    let text = sensed("0", "y = late;", "connect(m.V, y.u);");
    let both = Both::new(&build(&text, &[("late", part)]), 50.0, &[], 0.02);
    both.same_waves(&["y.y"], 0.0, 1e-3);
    let results = both.phasor.results();
    for (size, angle) in
        results.amplitude("y.y", None).unwrap().iter().zip(results.phase("y.y").unwrap())
    {
        close(*size, 100.0, 1e-9);
        close(angle, -100.0 * PI * 0.003, 1e-9);
    }
}

#[test]
fn an_integral_over_a_window_of_any_length_is_exact() {
    let part = "component window
                  parameters
                    T = {7, 'ms'};
                  end
                  inputs
                    u = {0, 'V'};
                  end
                  outputs
                    y = {0, 'V*s'};
                  end
                  equations
                    y == integ(u, T);
                  end
                end";
    let text = sensed("30", "w = window;", "connect(m.V, w.u);");
    let both = Both::new(&build(&text, &[("window", part)]), 50.0, &[], 0.05);
    // Also while the window is not full.
    both.same_waves(&["w.y"], 0.0, 1e-3);
}

#[test]
fn an_average_over_other_periods_than_those_of_the_source_alternates() {
    let text = sensed(
        "30",
        "a = foundation.signal.periodic_operators.average(f0 = {50, 'Hz'});",
        "connect(m.V, a.I);",
    )
    .replace("frequency = {50, 'Hz'}", "frequency = {52, 'Hz'}");
    let both = Both::new(&build(&text, &[]), 50.0, &[], 0.1);
    both.same_waves(&["a.O"], 0.021, 1e-4);
    // The mean of a sine over a window T is smaller by sin(w T/2)/(w T/2).
    let half = 52.0 * PI * 0.02;
    let left = both.phasor.results().amplitude("a.O", None).unwrap();
    close(*left.last().unwrap(), 100.0 * (half.sin() / half).abs(), 1e-3);
}

#[test]
fn filters_pass_amplitudes() {
    let text = sensed(
        "0",
        "f = foundation.signal.continuous.filtered_derivative(T = {2, 'ms'});
         g = foundation.signal.continuous.transfer_function(num = [2, 100], den = [1, 60, 1e5]);
         h = foundation.signal.continuous.second_order(w0 = {200, 'rad/s'}, zeta = 0.3);",
        "connect(m.V, f.u); connect(m.V, g.u); connect(m.V, h.u);",
    );
    let both = Both::new(&build(&text, &[]), 50.0, &[], 0.05);
    both.same_waves(&["f.y", "g.y", "h.y"], 0.0, 1e-3);
}

#[test]
fn an_integral_in_the_text_alternates_too() {
    let part = "component total
                  inputs
                    u = {0, 'V'};
                  end
                  outputs
                    y = {0, 'V*s'};
                  end
                  equations
                    y == integ(u);
                  end
                end";
    let text = sensed("0", "w = total;", "connect(m.V, w.u);");
    let both = Both::new(&build(&text, &[("total", part)]), 50.0, &[], 0.05);
    both.same_waves(&["w.y"], 0.0, 1e-4);
}

#[test]
fn energy_accounts_use_the_mean_power() {
    let text = "components
           s = ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
           d = dc_voltage(v0 = {20, 'V'});
           r = resistor(R = {8, 'Ohm'});
           l = inductor(l = {20, 'mH'}, r = {0, 'Ohm'}, g = {0, '1/Ohm'});
         end
         connections
           connect(s.p, r.p);
           connect(r.n, l.p);
           connect(l.n, d.p);
           connect(d.n, s.n, *);
         end";
    let model = build(text, &[]);
    let options = Options { energy: true, ..narrow(0.4) };
    let run = run(&compiled(&model, &phasor(50.0, &[])), &options);
    // What the coil says about its energy holds for the means as well.
    assert!(run.warnings().is_empty(), "{:?}", run.warnings());
    let report = run.energy().unwrap();
    // At rest the mean of the square of the current is its mean squared and
    // half the square of its amplitude. The start changes little of that.
    let x = 100.0 * PI * 0.02;
    let square = f64::powi(20.0 / 8.0, 2) + 5000.0 / (64.0 + x * x);
    let lost = report.account("r").unwrap();
    close(lost.absorbed, 8.0 * square * 0.4, 0.02 * 8.0 * square * 0.4);
    close(lost.dissipated, lost.absorbed, 1e-4 * lost.absorbed);
    let coil = report.account("l").unwrap();
    // Half of L times the mean of the square remains in the coil.
    close(coil.absorbed, 0.01 * square, 1e-3);
    close(coil.stored, coil.absorbed, 1e-3);
    assert!(report.imbalance().abs() < 1e-5 * lost.absorbed, "{report}");
}

#[test]
fn patterns_and_messages_know_the_original_names() {
    let model = build(&sensed("0", "", ""), &[]);
    let model = compiled(&model, &phasor(50.0, &[]));
    let options = Options { record: vec!["m.V".to_owned()], ..Options::until(0.1) };
    let run = run(&model, &options);
    let results = run.results();
    let names: Vec<String> = results.columns().into_iter().map(|own| own.name).collect();
    assert_eq!(names, ["m.V.re", "m.V.im"]);
    assert_eq!(results.phasor_frequency(), Some(50.0));
    close(results.amplitude("m.V", Some("kV")).unwrap()[0], 0.1, 1e-9);
    let wave = results.waveform("m.V", &[0.005], None).unwrap()[0];
    close(wave, 100.0, 1e-6);
    let error = run.value("m.V", None).unwrap_err().to_string();
    assert!(error.contains("`m.V.re`"), "{error}");
    let error = results.column("m.V").unwrap_err().to_string();
    assert!(error.contains("`m.V.re`"), "{error}");
    assert!(results.amplitude("m.U", None).is_err());
    assert!(results.waveform("m.V", &[0.2], None).is_err());
    assert!(results.waveform("m.V", &[f64::NAN], None).is_err());
}

/// A coil at a source whose angle has a speed of its own.
fn feeder(speed: &str) -> String {
    format!(
        "variables
           i = {{value = {{0, 'A'}}, priority = priority.high}};
           v = {{0, 'V'}};
           theta = {{value = {{0, 'rad'}}, priority = priority.high}};
           slip = {{value = {{2, 'rad/s'}}, priority = priority.high}};
           w = {{0, 'rad/s'}};
         end
         equations
           w == {speed};
           der(theta) == w;
           der(slip) == -slip/{{0.2, 's'}};
           v == {{100, 'V'}}*sin(theta);
           v == {{10, 'mH'}}*der(i) + {{2, 'Ohm'}}*i;
         end"
    )
}

/// An angle that turns by itself cannot be compared like a source, so a
/// frequency that is far off is only a warning.
#[test]
fn a_nominal_frequency_far_from_the_rotation_warns_before_the_run() {
    let known = feeder("{100*pi, 'rad/s'} + slip");
    // Without a priority, the value is only where the search begins.
    let open = known.replace("{value = {2, 'rad/s'}, priority = priority.high}", "{2, 'rad/s'}");
    let warnings = |text: &str, frequency: f64| {
        let model = compiled(&build(text, &[]), &phasor(frequency, &["theta"]));
        let run = model.simulate(&Options::default()).unwrap();
        run.warnings().iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
    };
    for frequency in [30.0, 50.0, 60.0, 90.0] {
        assert_eq!(warnings(&known, frequency), "", "{frequency}");
    }
    // (100 pi + 2)/(2 pi) = 50.3183 Hz
    for frequency in [1.0, 120.0, 1e6, 1e30] {
        let found = warnings(&known, frequency);
        assert!(found.contains("turns with 50.3183 Hz at the start"), "{frequency}: {found}");
    }
    // The faster of both turns the amplitude: 1/(50.3183 Hz) = 0.0199 s.
    let found = warnings(&known, 1e-6);
    assert!(found.contains("rotating with 1e-6 Hz") && found.contains("2e-2 s"), "{found}");
    // Where the speed at the start is not known, only what no machine does.
    assert_eq!(warnings(&open, 1e3), "");
    let found = warnings(&open, 1e6);
    assert!(found.contains("1000000 Hz, which is more than any machine"), "{found}");
}

/// What the compiler adds for a decaying offset belongs to the part.
#[test]
fn a_profile_and_messages_name_parts_and_not_what_was_added() {
    let network = feeder("{100*pi, 'rad/s'} + slip").replace(
        "equations",
        "variables
           T = {value = {300, 'K'}, priority = priority.high};
         end
         equations
           {40, 'J/K'}*der(T) == {2, 'Ohm'}*i^2;",
    );
    let model = build(&network, &[]);
    let options = Options { stop: 0.1, profile: true, ..Options::default() };
    let done = run(&compiled(&model, &phasor(50.0, &["theta"])), &options);
    let profile = done.profile().unwrap();
    let parts: Vec<&str> = profile.components.iter().map(|own| &*own.component).collect();
    assert_eq!(parts, ["bench"], "{profile}");
    let blamed: Vec<&str> =
        profile.components[0].variables.iter().map(|(name, _)| &**name).collect();
    assert!(
        blamed.contains(&"i") && blamed.contains(&"the decaying offset in bench"),
        "{blamed:?}"
    );
    assert!(!blamed.iter().any(|name| name.contains(['#', '.'])), "{blamed:?}");

    let other = compiled(&model, &phasor(50.0, &["theta"]));
    let mut other = Simulator::new(Arc::clone(other.inner()), Settings::default()).unwrap();
    let error = &other.trim(&Trim::default().moving("v.re")).unwrap_err()[0];
    let help = error.help.as_deref().unwrap_or_default();
    assert!(help.starts_with("the states are") && !help.contains('#'), "{help}");

    // The squares of this speed are beyond all numbers, so nothing starts.
    let hopeless = compiled(&model, &phasor(1e200, &["theta"]));
    let mut hopeless = hopeless.simulate(&options).unwrap();
    let error = hopeless.run().unwrap_err().to_string();
    assert!(error.contains("no consistent values") && !error.contains('#'), "{error}");
}

#[test]
fn messages_say_why_there_is_no_amplitude() {
    let text = "variables
           theta = {value = {0, 'rad'}, priority = priority.high};
           x = {0, 'V'};
         end
         equations
           der(theta) == {100*pi, 'rad/s'};
           x == {1, 'V'}*sin(theta);
         end";
    let model = build(text, &[]);
    // It does alternate, but nobody asked for amplitudes.
    let plain = run(&compiled(&model, &CompileOptions::default()), &Options::until(0.02));
    for error in [plain.results().amplitude("x", None).err(), plain.results().phase("x").err()] {
        let error = error.unwrap().to_string();
        assert!(error.contains("without phasors") && error.contains("`phasor`"), "{error}");
    }
    let error = plain.results().amplitude("y", None).unwrap_err().to_string();
    assert!(!error.contains("phasor"), "{error}");
    // All of the angle is recorded.
    let slow = run(&compiled(&model, &phasor(50.0, &["theta"])), &Options::until(0.02));
    close(slow.results().amplitude("x", None).unwrap()[0], 1.0, 1e-9);
    let error = slow.results().amplitude("theta", None).unwrap_err().to_string();
    assert!(error.contains("angle") && !error.contains("recorded"), "{error}");
    for frequency in [f64::INFINITY, f64::NAN, -50.0, f64::MAX] {
        let error = model.compile(&phasor(frequency, &["theta"])).unwrap_err().to_string();
        assert!(error.contains("finite number greater than 0 Hz") && error.len() < 200, "{error}");
    }
}

#[test]
fn a_parameter_can_stay_adjustable() {
    let text = "components
           s = ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
           r = resistor(R = {5, 'Ohm'});
         end
         connections
           connect(s.p, r.p);
           connect(s.n, r.n, *);
         end";
    let options = CompileOptions { adjustable: vec!["r.R".to_owned()], ..phasor(50.0, &[]) };
    let model = compiled(&build(text, &[]), &options);
    let mut run = model.simulate(&Options::until(0.1)).unwrap();
    run.set("r.R", 4.0, Some("Ohm")).unwrap();
    run.run().unwrap();
    close(*run.results().amplitude("r.i", None).unwrap().last().unwrap(), 25.0, 1e-9);
}

#[test]
fn the_same_model_gives_the_same_numbers() {
    let text = sensed(
        "30",
        "y = foundation.signal.delays.transport_delay(t_delay = {3, 'ms'});",
        "connect(m.V, y.u);",
    );
    let runs = [0, 1].map(|_| {
        let run = run(&compiled(&build(&text, &[]), &phasor(50.0, &[])), &Options::until(0.1));
        let results = run.results();
        let columns = results.columns().into_iter();
        let all = columns.map(|own| (results.column(&own.name).unwrap().to_vec(), own.name));
        all.collect::<Vec<_>>()
    });
    assert_eq!(runs[0], runs[1]);
}
