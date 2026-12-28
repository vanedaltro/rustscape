//! `rustscape waves`: a body in water waves, from a file of another program to a
//! run.

mod common;

use common::{Directory, repository};
use rustscape::waves::{ReadOptions, Sea, SeaOptions, Spectrum, open};
use serde_json::Value;

/// Heights of the sphere after a drop from one metre, every two seconds, as the
/// linear theory gives them without a memory. A test of `rustscape-waves`
/// computes them from the table.
const HEIGHTS: [f64; 10] =
    [-0.82665, 0.51696, -0.28495, 0.13055, -0.02684, -0.03805, 0.0705, -0.08216, 0.08015, -0.07065];

fn sphere() -> String {
    repository().join("docs/examples/water/sphere").display().to_string()
}

fn example() -> String {
    std::fs::read_to_string(repository().join("docs/examples/water/sphere.scape")).unwrap()
}

/// The values of a column with this name.
fn column(table: &str, name: &str) -> Vec<f64> {
    let mut lines = table.lines();
    let place = lines.next().unwrap().split(',').position(|own| own == name).unwrap();
    lines.map(|own| own.split(',').nth(place).unwrap().parse().unwrap()).collect()
}

#[test]
fn the_example_is_what_the_command_writes() {
    let here = Directory::new();
    let base = ["waves", "write", &sphere(), "--error", "0.03", "-o", "sphere.scape"];
    let done = here.run(&base).with(1);
    assert!(done.errors.contains("heave: the damping is below zero"), "{done:?}");
    assert!(done.errors.contains("--repair"), "{done:?}");
    let done = here.run(&[&base[..], &["--repair"]].concat()).with(0);
    assert!(done.errors.contains("replaced: heave: a false band between 2.120"), "{done:?}");
    assert!(done.errors.contains("4 states, never gives out energy"), "{done:?}");
    assert_eq!(here.read("sphere.scape"), example());
    // It is in the standard style, and no file is replaced without being asked.
    here.run(&["fmt", "--check", "sphere.scape"]).with(0);
    here.run(&[&base[..], &["--repair"]].concat()).with(2);
}

#[test]
fn the_example_drops_as_the_theory_says() {
    let here = Directory::with(&[("sphere.scape", &example())]);
    for drop in [1.0, 5.0] {
        let start = format!("z0={drop} m");
        let base = ["run", "sphere.scape", "--set", &start, "--stop", "20 s", "--interval", "2 s"];
        let done = here.run(&[&base[..], &["--record", "z"]].concat()).with(0);
        let found = column(&done.output, "z [m]");
        assert_eq!(found.len(), 11);
        for (own, known) in found[1..].iter().zip(HEIGHTS) {
            // Within one percent of the drop.
            assert!((own / drop - known).abs() < 0.01, "{own} {known}");
        }
    }
}

#[test]
fn a_run_has_the_waves_of_the_library_to_the_last_bit() {
    let here = Directory::new();
    let base = ["waves", "write", &sphere(), "--repair", "-o", "sea.scape", "--sea", "jonswap"];
    let sea = ["--height", "2.5 m", "--period", "8 s", "--seed", "7", "--soft-start", "10 s"];
    here.run(&[&base[..], &sea].concat()).with(0);
    let run = ["run", "sea.scape", "--stop", "60 s", "--interval", "0.5 s"];
    let record = ["--record", "surface", "--record", "wave", "--record", "z"];
    let done = here.run(&[&run[..], &record].concat()).with(0);

    let own = open(sphere().as_ref(), &ReadOptions::default()).unwrap();
    let spectrum = Spectrum::jonswap(2.5, 8.0, 3.3).unwrap();
    let options = SeaOptions { seed: 7, soft_start: 10.0, ..SeaOptions::of(&own) };
    let sea = Sea::irregular(&spectrum, &options).unwrap();
    let times = column(&done.output, "time [s]");
    let found = column(&done.output, "surface [m]");
    assert_eq!(times.len(), 121);
    for (time, height) in times.iter().zip(&found) {
        assert_eq!(height.to_bits(), sea.height(*time).to_bits(), "{time}");
    }
    assert!(found.iter().any(|own| own.abs() > 0.5));
    // A body that is small against the waves goes with them.
    let heights = column(&done.output, "z [m]");
    assert!(heights.iter().any(|own| own.abs() > 0.5));
    assert!(heights.iter().all(|own| own.abs() < 5.0));
}

#[test]
fn a_regular_wave_moves_the_sphere_as_the_table_says() {
    let here = Directory::new();
    let base = ["waves", "write", &sphere(), "--repair", "-o", "wave.scape", "--sea", "regular"];
    here.run(&[&base[..], &["--height", "1", "--period", "6 s"]].concat()).with(0);
    let run = ["run", "wave.scape", "--stop", "120 s", "--interval", "0.05 s", "--record", "z"];
    let done = here.run(&run).with(0);
    let found = column(&done.output, "z [m]");
    let most = found[2200..].iter().fold(0.0, |most: f64, own| most.max(own.abs()));

    // The amplitude from the equation of motion for one frequency.
    let own = open(sphere().as_ref(), &ReadOptions::default()).unwrap();
    let w = 2.0 * std::f64::consts::PI / 6.0;
    let k = own.frequencies.partition_point(|own| *own < w);
    let part = (w - own.frequencies[k - 1]) / (own.frequencies[k] - own.frequencies[k - 1]);
    let mix = |list: &[rustscape::waves::Matrix]| {
        list[k - 1][(2, 2)] * (1.0 - part) + list[k][(2, 2)] * part
    };
    let mass = own.density * own.bodies[0].volume.unwrap() + mix(&own.added_mass);
    let stiffness = own.bodies[0].stiffness.as_ref().unwrap()[(2, 2)];
    let under = (stiffness - w * w * mass).hypot(w * mix(&own.damping));
    let known = 0.5 * own.wave_force(2, w, 0.0).unwrap().size() / under;
    assert!((most / known - 1.0).abs() < 0.01, "{most} {known}");
}

#[test]
fn a_sea_ends_where_the_table_is_cut() {
    let here = Directory::new();
    let base = ["waves", "write", &sphere(), "--until", "2 rad/s", "--sea", "jonswap"];
    let sea = ["--height", "1", "--period", "5 s", "--error", "0.05", "--accept"];
    let done = here.run(&[&base[..], &sea].concat()).with(0);
    assert!(done.errors.contains("outside the frequencies of the file"), "{done:?}");
}

#[test]
fn what_a_file_has() {
    let here = Directory::new();
    let done = here.run(&["waves", "check", &sphere()]).with(1);
    assert!(done.output.contains("210 frequencies from 0.0400 to 8.4000 rad/s"), "{done:?}");
    assert!(done.output.contains("heave: a false band between 3.080 and 3.400 rad/s"), "{done:?}");
    let two = repository().join("crates/rustscape-waves/tests/data/two_bodies.nc");
    let two = two.display().to_string();
    let done = here.run(&["waves", "check", &two, "--format", "json"]).with(0);
    let own: Value = serde_json::from_str(&done.output).unwrap();
    assert_eq!(own["bodies"][1]["name"], "small");
    assert_eq!(own["frequencies"].as_array().unwrap().len(), 24);
    let kinds: Vec<&Value> =
        own["findings"].as_array().unwrap().iter().map(|own| &own["kind"]).collect();
    assert!(kinds.iter().any(|own| *own == "ends-early"), "{kinds:?}");

    let base = ["waves", "memory", &two, "--motions", "heave", "--error", "0.1"];
    let done = here.run(&[&base[..], &["--format", "json"]].concat()).with(0);
    let own: Value = serde_json::from_str(&done.output).unwrap();
    assert_eq!(own["motions"], serde_json::json!(["heave of large", "heave of small"]));
    let states = own["state"].as_array().unwrap().len();
    assert_eq!(own["input"].as_array().unwrap().len(), states);
    assert!(own["passive"] == true && own["reached"] == true && states > 0);
    let done = here.run(&[&base[..], &["--body", "small"]].concat()).with(0);
    assert!(done.output.starts_with("motions: heave of small\n"), "{done:?}");
}

#[test]
fn wrong_arguments_for_waves() {
    let here = Directory::with(&[("damaged.nc", "CDF"), ("none.txt", "")]);
    let sphere = sphere();
    for (arguments, code, word) in [
        (&["check"][..], 2, "name one file"),
        (&["look", "a.nc"], 2, "there is no `look`"),
        (&["check", "missing.nc"], 2, "cannot open"),
        (&["check", "none.txt"], 2, "cannot tell"),
        (&["check", "damaged.nc"], 1, "invalid-coefficients"),
        (&["check", &sphere, "--repair"], 2, "`--repair` has no meaning with `check`"),
        (&["memory", &sphere, "--motions", "up"], 2, "there is no motion `up`"),
        (&["memory", &sphere, "--error", "-1"], 2, "above zero"),
        (&["write", &sphere, "--height", "2"], 2, "`--height` needs `--sea`"),
        (&["write", &sphere, "--sea", "jonswap"], 2, "needs `--height` and `--period`"),
        (&["write", &sphere, "--overwrite"], 2, "needs `--output`"),
        (&["write", &sphere, "--body", "ship"], 1, "ship"),
    ] {
        let done = here.run(&[&["waves"], arguments].concat()).with(code);
        assert!(done.errors.contains(word), "{arguments:?} {done:?}");
    }
}
