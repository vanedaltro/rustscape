//! Examples of the library whose sources all have one frequency.

use std::fmt::Write;

use rustscape::session::Project;

use crate::bench::Both;

/// Compares every variable of an example, except some, at all times.
fn example(name: &str, frequency: f64, except: &[&str]) {
    let path =
        format!("{}/../rustscape-lang/library/examples/{name}.scape", env!("CARGO_MANIFEST_DIR"));
    let model = Project::open(path).unwrap().model(None, &[]).unwrap();
    let both = Both::new(&model, frequency, &[], 0.1);
    let results = both.full.results();
    let mut compared = 0;
    let mut wrong = String::new();
    for column in results.columns() {
        if except.contains(&&*column.name) || column.name.starts_with("der(") {
            continue;
        }
        let values = results.column(&column.name).unwrap();
        let size = values.iter().fold(0.0, |size: f64, value| size.max(value.abs()));
        let times = results.times().unwrap();
        let waves = both.phasor.results().waveform(&column.name, times, None).unwrap();
        let error = values.iter().zip(&waves).fold(0.0, |e: f64, (a, b)| e.max((a - b).abs()));
        // Sums that vanish leave only rounding.
        if error > 1e-3 * size + 1e-9 {
            writeln!(wrong, "{}: {error} of {size}", column.name).unwrap();
        }
        compared += 1;
    }
    assert!(wrong.is_empty(), "{wrong}");
    assert!(compared > 10, "only {compared} variables");
}

#[test]
fn coupled_circuits_agree() {
    example("electrical/coupled_circuits", 50.0, &[]);
}

#[test]
fn driven_sources_agree() {
    example("electrical/driven_sources", 50.0, &[]);
}

#[test]
fn three_phase_loads_agree() {
    example("electrical/three_phase_loads", 50.0, &[]);
}
