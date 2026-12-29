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

fn table(name: &str) -> String {
    repository().join("crates/rustscape-waves/tests/data").join(name).display().to_string()
}

/// A mechanism in heave has the motion of the component with the same numbers.
#[test]
fn a_mechanism_moves_as_the_component_does() {
    let here = Directory::new();
    let file = table("one_body.nc");
    let sea = ["--sea", "jonswap", "--height", "0.5", "--period", "5 s", "--count", "40"];
    let base = ["waves", "write", &file, "--error", "0.05", "--soft-start", "5 s"];
    let base = [&base[..], &sea].concat();
    here.run(&[&base[..], &["-o", "buoy.scape"]].concat()).with(0);
    let whole = ["--mechanism", "--motions", "heave", "-o", "hull.scape"];
    here.run(&[&base[..], &whole].concat()).with(0);
    here.run(&["fmt", "--check", "hull.scape"]).with(0);
    let heights = |file: &str, name: &str| {
        let run = ["run", file, "--stop", "30 s", "--interval", "1 s", "--record", name];
        let done = here.run(&[&run[..], &["--rtol", "1e-7"]].concat()).with(0);
        column(&done.output, &format!("{name} [m]"))
    };
    let [one, other] = [heights("buoy.scape", "z"), heights("hull.scape", "buoy_joint.q")];
    assert!(one.iter().any(|own| own.abs() > 0.1), "{one:?}");
    for (one, other) in one.iter().zip(&other) {
        assert!((one - other).abs() < 1e-5, "{one} {other}");
    }
}

/// The command says how to start a run, and that nothing holds a body.
#[test]
fn a_sea_needs_a_soft_start_and_free_bodies_a_mooring() {
    let here = Directory::new();
    let file = table("one_body.nc");
    let sea = ["--sea", "jonswap", "--height", "0.5", "--period", "5 s", "--count", "40"];
    let base = [&["waves", "write", &file, "--error", "0.05"][..], &sea].concat();
    let done = here.run(&[&base[..], &["-o", "buoy.scape"]].concat()).with(0);
    assert!(done.errors.contains("`--soft-start '20 s'`"), "{done:?}");
    assert!(!done.errors.contains("mooring"), "{done:?}");
    let soft = ["--soft-start", "30 s", "--mechanism"];
    let heave = ["--motions", "heave", "-o", "heave.scape"];
    let done = here.run(&[&base[..], &soft, &heave].concat()).with(0);
    assert!(!done.errors.contains("note:"), "{done:?}");
    let plane = ["--motions", "surge,heave,pitch", "--inertia", "1e4 1e4 1e4", "-o", "plane.scape"];
    let done = here.run(&[&base[..], &soft, &plane].concat()).with(0);
    assert!(done.errors.contains("back in surge,"), "{done:?}");
    assert!(done.errors.contains("`mooring`") && !done.errors.contains("--soft-start"), "{done:?}");
}

/// What the waves give to the component is what it stores and what goes on, so the
/// account of a run closes.
#[test]
fn the_written_component_accounts_for_its_energy() {
    let here = Directory::new();
    let base = ["waves", "write", &sphere(), "--repair", "--error", "0.03", "-o", "sea.scape"];
    let sea = ["--sea", "regular", "--height", "1 m", "--period", "7 s", "--soft-start", "20 s"];
    here.run(&[&base[..], &sea].concat()).with(0);
    let run = ["run", "sea.scape", "--stop", "60 s", "--energy", "--record", "z", "-o", "z.csv"];
    let done = here.run(&run).with(0);
    let told = format!("{}{}", done.output, done.errors);
    let line =
        told.lines().find(|own| own.starts_with("total")).unwrap_or_else(|| panic!("{told}"));
    let numbers: Vec<f64> = line.split_whitespace().skip(1).map(|x| x.parse().unwrap()).collect();
    let [supplied, stored, lost, left] = numbers[..] else { panic!("{told}") };
    assert!(supplied + lost.abs() > 1e4, "{told}");
    assert!(left == 0.0 && (supplied - stored - lost).abs() < 1e-3 * (supplied + lost), "{told}");
}

/// What the file does not say has to be given, for the body with a name.
#[test]
fn a_mechanism_asks_for_what_the_file_lacks() {
    let here = Directory::new();
    let (one, two) = (table("one_body.nc"), table("two_bodies.nc"));
    let base = ["waves", "write", &one, "--mechanism", "--error", "0.1"];
    let done = here.run(&base).with(1);
    assert!(done.errors.contains("the moments of inertia of `buoy`"), "{done:?}");
    let given = ["--inertia", "2e5 2e5 2e5", "-o", "free.scape"];
    here.run(&[&base[..], &given].concat()).with(0);
    let text = here.read("free.scape");
    assert!(text.contains("buoy_joint = free(ground, buoy"), "{text}");
    assert!(text.contains("general(buoy_mass, {[200000.0 200000.0 200000.0]"), "{text}");
    assert!(text.contains("an estimate"), "{text}");
    here.run(&["run", "free.scape", "--stop", "1 s"]).with(0);

    // The pressure on the real shape takes the place of the stiffness.
    let shape = ["--shape", "buoy=cylinder({3, 'm'}, {4, 'm'})", "--name", "real"];
    let given = ["--inertia", "2e5 2e5 2e5", "-o", "real.scape"];
    here.run(&[&base[..], &shape, &given].concat()).with(0);
    let text = here.read("real.scape");
    assert!(text.contains("buoy_hull = pressure(buoy, "), "{text}");
    assert!(!text.contains("stiffness") && !text.contains("lift = {"), "{text}");
    here.run(&["run", "real.scape", "--stop", "1 s"]).with(0);

    let base = ["waves", "write", &two, "--mechanism"];
    let done = here.run(&base).with(1);
    assert!(done.errors.contains("the volume of `large`"), "{done:?}");
    for (arguments, word) in [
        (&["--inertia", "1 1 1"][..], "as in `--inertia 'large=1 1 1'`"),
        (&["--inertia", "large=1 1"], "needs three numbers"),
        (&["--centre", "small=0 0 0", "--centre", "2=0 0 0"], "twice for the same body"),
        (&["--body", "small", "--mass", "large=3"], "`large` is not one of the bodies"),
        (&["--mass", "large=-3"], "needs a number of kg"),
    ] {
        let done = here.run(&[&base[..], arguments].concat()).with(2);
        assert!(done.errors.contains(word), "{arguments:?} {done:?}");
    }
    let done = here.run(&["waves", "write", &one, "--inertia", "1 1 1"]).with(2);
    assert!(done.errors.contains("`--inertia` needs `--mechanism`"), "{done:?}");
}

/// The size in the text is an estimate that the user can replace.
#[test]
fn a_large_drop_gives_one_warning() {
    let here = Directory::with(&[("sphere.scape", &example())]);
    let base = ["run", "sphere.scape", "--stop", "20 s", "--set"];
    for (start, count) in [("z0=1 m", 0), ("z0=-2.5 m", 1), ("z0=5 m", 1)] {
        let done = here.run(&[&base[..], &[start]].concat()).with(0);
        let found = done.errors.matches("more than a fifth of its size").count();
        assert_eq!(found, count, "{start}: {}", done.errors);
    }
    let done = here.run(&[&base[..], &["z0=1.5 m", "--set", "size=10 m"]].concat()).with(0);
    assert!(done.errors.is_empty(), "{}", done.errors);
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
