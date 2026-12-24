//! Small signals, noise and the kind of analysis.

use std::f64::consts::TAU;
use std::sync::Arc;

use rustscape_analysis::{Analysis, Experiment, noise, small_signal_point, stimulated};
use rustscape_compile::{Options, compile};
use rustscape_solve::Simulator;

use super::devices::with_parts;
use super::{close, model, started};

fn point(text: &str, analysis: Analysis) -> Simulator {
    let compiled = compile(&model(text, &[]), &Options::default()).unwrap();
    let point = small_signal_point(&Experiment::new(Arc::new(compiled)), analysis);
    point.unwrap_or_else(|errors| panic!("{}", errors[0])).run
}

#[track_caller]
fn near(value: f64, expected: f64) {
    assert!((value - expected).abs() <= 1e-9 * expected.abs(), "{value}, not {expected}");
}

const NOISY: &str = "module noisy(p, n); inout p, n; electrical p, n; parameter real r = 1k;
     analog begin
       I(p, n) <+ V(p, n) / r;
       I(p, n) <+ white_noise(4 * `P_K * 300 / r, \"thermal\");
       I(p, n) <+ flicker_noise(1e-18, 1.5, \"flicker\");
       I(p, n) <+ noise_table('{1, 1e-20, 100, 3e-20}, \"table\");
     end
   endmodule ";

/// Every source gives its density times the square of the resistance, which
/// has a capacitor beside it.
#[test]
fn noise_has_its_density() {
    let text = with_parts(&format!(
        "{NOISY} module top; electrical a, gnd; ground gnd;
           noisy x(a, gnd); capacitor c1(a, gnd); endmodule"
    ));
    let run = point(&text, Analysis::Noise);
    let frequencies = [1.0, 50.5, 1e4];
    let spectrum = noise(&run, "a.V", None, &frequencies).unwrap();
    let labels: Vec<&str> = spectrum.sources.iter().map(|source| &*source.label).collect();
    let boltzmann = 1.380_649e-23;
    for (name, density) in [
        ("thermal", [4.0 * boltzmann * 300.0 / 1e3; 3]),
        ("flicker", frequencies.map(|f: f64| 1e-18 / f.powf(1.5))),
        // Halfway between both points of the table, and constant after them.
        ("table", [1e-20, 2e-20, 3e-20]),
    ] {
        let source = labels.iter().position(|label| label.contains(name)).expect(name);
        let found = spectrum.contribution(source);
        for (k, frequency) in frequencies.iter().enumerate() {
            let size = 1e6 / (1.0 + (TAU * frequency * 1e3 * 1e-6).powi(2));
            // The constants file may be older than the SI.
            let within = (found[k] / (density[k] * size) - 1.0).abs();
            assert!(within < 1e-5, "{name}: {} at {frequency} Hz", found[k]);
        }
    }
}

/// Three devices beside each other have three times the current and three times
/// the density of the noise.
#[test]
fn several_equal_devices() {
    let text = |count: u32| {
        format!(
            "{NOISY} module top; electrical a, gnd; ground gnd;
               noisy #(.$mfactor({count})) x(a, gnd); analog I(gnd, a) <+ 1m; endmodule"
        )
    };
    let run = started(&text(4));
    close(&run, "a.V", 0.25, 1e-9);
    let total = |count| {
        let run = point(&text(count), Analysis::Noise);
        noise(&run, "a.V", None, &[10.0]).unwrap().density()[0]
    };
    // Four times the noise on a quarter of the resistance.
    near(total(4), total(1) / 4.0);
}

#[test]
fn a_stimulus_drives_small_signals() {
    let text = with_parts(
        "module top; electrical a, b, gnd; ground gnd;
           analog V(a, gnd) <+ 3 + ac_stim(\"ac\", 2, 0.5);
           resistor r1(a, b); capacitor c1(b, gnd); endmodule",
    );
    // At rest and in time it is nothing.
    close(&started(&text), "a.V", 3.0, 1e-12);
    let run = point(&text, Analysis::Frequency);
    let frequency = 1.0 / (TAU * 1e-3);
    let values = stimulated(&run, "ac", &["b.V"], &[frequency]).unwrap();
    near(values[0][0].abs(), 2.0 / 2.0_f64.sqrt());
    near(values[0][0].arg(), 0.5 - std::f64::consts::FRAC_PI_4);
}

#[test]
fn programs_know_the_analysis() {
    let text = "module top; electrical a, gnd; ground gnd; real start;
       analog begin
         @(initial_step(\"ac\", \"noise\")) start = 5;
         @(initial_step(\"tran\")) start = 7;
         V(a, gnd) <+ start + (analysis(\"static\") ? 100 : 0) + (analysis(\"ac\") ? 10 : 0)
           + (analysis(\"noise\") ? 20 : 0) + (analysis(\"tran\") ? 40 : 0);
       end endmodule";
    let mut run = started(text);
    run.advance(1e-3).unwrap();
    close(&run, "a.V", 47.0, 1e-9);
    // The search for the operating point belongs to the analysis too.
    let run = point(text, Analysis::Frequency);
    let first = run.value("a.V").unwrap();
    assert!([15.0, 115.0].contains(&first), "{first}");
    let run = point(text, Analysis::Noise);
    let first = run.value("a.V").unwrap();
    assert!([25.0, 125.0].contains(&first), "{first}");
}
