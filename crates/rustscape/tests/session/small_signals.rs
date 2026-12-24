//! Noise, stimuli and all matrices of a linear model.

use std::f64::consts::{LN_10, TAU};

use rustscape::session::{
    Analysis, CompileOptions, CompiledModel, Options, Project, Simulation, analysis_kind, level,
};
use rustscape::solver::Progress;

use crate::{close, fails, relax};

/// The filter of the shared scenario, with a resistor of 1 kOhm and a capacitor
/// of 1 uF behind an ideal source.
fn bench() -> CompiledModel {
    let models = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bindings/scenario");
    let mut project = Project::open(format!("{models}/bench.scape")).unwrap();
    project.add_verilog(format!("{models}/filter.va")).unwrap();
    project.model(None, &[]).unwrap().compile(&CompileOptions::default()).unwrap()
}

fn rest() -> Simulation {
    let run = bench().simulate(&Options::until(5e-3)).unwrap();
    run.operating_point_for(Analysis::Noise).unwrap().simulation
}

#[test]
fn noise_has_the_density_of_theory() {
    let rest = rest();
    let frequencies = [1.0, 100.0, 1e4];
    let found = rest.noise("stage.b.v", None, &frequencies).unwrap();
    assert_eq!((found.output.name.as_str(), found.output.si_unit.as_str()), ("stage.b.v", "V"));
    let labels: Vec<&str> = found.sources.iter().map(|own| own.label.as_str()).collect();
    assert_eq!(labels, ["thermal", "flicker"]);
    assert_eq!(found.sources[0].component, "stage");
    assert_eq!((found.contributions.rows, found.contributions.columns), (2, 3));
    for (k, frequency) in frequencies.into_iter().enumerate() {
        // A current through 1 kOhm, short-circuited by the capacitor.
        let gain = 1e6 / (1.0 + (TAU * frequency * 1e-3).powi(2));
        let (white, flicker) = (4e-24 * gain, 1e-21 / frequency * gain);
        close(found.contributions.get(0, k).unwrap() / white, 1.0, 1e-9);
        close(found.contributions.get(1, k).unwrap() / flicker, 1.0, 1e-9);
        close(found.density[k] / (white + flicker), 1.0, 1e-9);
    }
    assert_eq!((found.input, found.input_density), (None, None));

    // Between 1 Hz and 1 kHz: atan(w) / 1 ms / 2 pi, and ln(f^2 / (1 + w^2)) / 2.
    let total = rest.noise_total("stage.b.v", 1.0, 1e3).unwrap();
    let w = |f: f64| TAU * f * 1e-3;
    let white = 4e-18 * (w(1e3).atan() - w(1.0).atan()) / (TAU * 1e-3);
    let below = |f: f64| 0.5 * (f * f / (1.0 + w(f) * w(f))).ln();
    let flicker = 1e-15 * (below(1e3) - below(1.0));
    assert!(below(1e3) > LN_10);
    close(total.powers[0] / white, 1.0, 1e-6);
    close(total.powers[1] / flicker, 1.0, 1e-6);
    close(total.power / (white + flicker), 1.0, 1e-6);
    close(total.rms * total.rms / total.power, 1.0, 1e-12);

    fails(rest.noise("nothing", None, &[1.0]), "general", "no variable `nothing`");
    fails(rest.noise("stage.b.v", None, &[-1.0]), "general", "not a frequency");
    fails(rest.noise_total("stage.b.v", 0.0, 1.0), "invalid-noise", "no limit");
    fails(rest.noise_total("stage.b.v", 2.0, 1.0), "general", "no band");
    let run = bench().simulate(&Options::default()).unwrap();
    assert!(run.noise("stage.b.v", None, &[1.0]).is_err());
}

#[test]
fn a_stimulus_gives_a_response() {
    let run = bench().simulate(&Options::until(5e-3)).unwrap();
    let rest = run.operating_point_for(Analysis::Frequency).unwrap().simulation;
    let frequencies = [0.0, 100.0, 1e6];
    let found = rest.stimulated("stage.b.v", "ac", &frequencies).unwrap();
    for (k, frequency) in frequencies.into_iter().enumerate() {
        // 1 V / (1 + j w)
        let w = TAU * frequency * 1e-3;
        close(found.real[k], 1.0 / (1.0 + w * w), 1e-9);
        close(found.imaginary[k], -w / (1.0 + w * w), 1e-9);
        close(found.gain_db[k], -10.0 * (1.0 + w * w).log10(), 1e-6);
        close(found.phase[k], -w.atan().to_degrees(), 1e-6);
    }
    let silent = rest.stimulated("stage.b.v", "other", &frequencies).unwrap();
    assert!(silent.real.iter().chain(&silent.imaginary).all(|own| *own == 0.0));
}

#[test]
fn a_module_pauses_ends_and_writes() {
    let mut run = bench().simulate(&Options::until(10e-3)).unwrap();
    fails(run.finish(), "invalid-request", "not started");
    assert_eq!(run.run().unwrap(), Progress::Paused);
    close(run.time(), 2e-3, 1e-12);
    assert_eq!(run.run().unwrap(), Progress::Finished);
    close(run.time(), 4e-3, 1e-12);
    run.finish().unwrap();
    let written = run.take_messages();
    let written: Vec<_> =
        written.iter().map(|own| (level(own.level), own.text.trim_end())).collect();
    let expected = [
        ("output", "starts with 2 V"),
        ("info", "$stop in `stage`"),
        ("info", "$finish in `stage`"),
        ("output", "ends after 4 ms"),
    ];
    assert_eq!(written, expected);
    assert!(run.take_messages().is_empty());
}

#[test]
fn all_matrices_describe_the_same_model() {
    let mut run = relax().simulate(&Options::until(1.0)).unwrap();
    run.start().unwrap();
    let linear = run.linearise(&["u"], &["x"]).unwrap();
    let own = linear.descriptor().unwrap();
    // 2 s dx/dt = u - x, up to a factor for the equation.
    let row = (0..own.a.rows).find(|row| own.b.get(*row, 0).unwrap() != 0.0).unwrap();
    let column = own.variables.iter().position(|own| own.name == "x").unwrap();
    let factor = own.b.get(row, 0).unwrap();
    close(own.e.get(row, column).unwrap() / factor, 2.0, 1e-12);
    close(own.a.get(row, column).unwrap() / factor, -1.0, 1e-12);
    close(own.c.get(0, column).unwrap(), 1.0, 0.0);
    close(own.d.get(0, 0).unwrap(), 0.0, 0.0);
    assert_eq!((own.inputs[0].name.as_str(), own.outputs[0].name.as_str()), ("u", "x"));
    assert_eq!((own.e.rows, own.e.columns), (own.a.rows, own.variables.len()));
}

#[test]
fn kinds_of_analysis_have_names() {
    for (name, kind) in [
        ("operating-point", Analysis::OperatingPoint),
        ("transient", Analysis::Transient),
        ("frequency", Analysis::Frequency),
        ("noise", Analysis::Noise),
    ] {
        assert_eq!(analysis_kind(name).unwrap(), kind);
    }
    fails(analysis_kind("ac"), "invalid-setting", "`ac`");
}
