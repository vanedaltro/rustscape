//! Mechanisms from STEP files that move, and that stay where the file has
//! them.

#[path = "../../rustscape-step/tests/common/drawing.rs"]
#[allow(dead_code)]
mod drawing;

use std::fmt::Write as _;
use std::path::PathBuf;

use drawing::{CRANK, Drawing, four_bar, four_bar_angles, hinge, nested, slider};
use rustscape::session::{CompileOptions, Options, Project, Simulation};
use rustscape::step::{Assembly, Chosen, Model, Writing};

#[track_caller]
fn near(found: f64, expected: f64, tolerance: f64) {
    assert!((found - expected).abs() <= tolerance, "{found} is not {expected}");
}

/// Runs the mechanism `own` that stands beside its STEP file.
fn run(folder: &str, file: &str, text: &str, time: f64) -> Simulation {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("assemblies").join(folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("own.step"), file).unwrap();
    std::fs::write(folder.join("own.scape"), text).unwrap();
    let project = Project::open(&folder).unwrap();
    let model = project.model(Some("own"), &[]).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let model = model.compile(&CompileOptions::default()).unwrap_or_else(|error| panic!("{error}"));
    let options = Options { rtol: 1e-9, atol: 1e-11, ..Options::until(time) };
    let mut run = model.simulate(&options).unwrap_or_else(|error| panic!("{error}"));
    run.run().unwrap_or_else(|error| panic!("{error}"));
    run
}

fn read(own: &Drawing) -> (String, Assembly, String) {
    let file = own.text();
    let assembly = Assembly::new(Model::read("own.step", file.as_bytes()).unwrap()).unwrap();
    let text = assembly.write(&Writing::new("own", "own.step", 7850.0)).unwrap().text;
    (file, assembly, text)
}

/// The text with more behind its last section.
fn with(text: &str, more: &str) -> String {
    format!("{}{more}end\n", text.strip_suffix("end\n").unwrap())
}

const CORNERS: [[f64; 3]; 3] = [[0.0; 3], [0.1, 0.0, 0.0], [0.0, 0.1, 0.0]];

/// Sensors at three places of each body.
fn watched(own: &Assembly, text: &str) -> String {
    let mut more = "  sensors\n".to_owned();
    for (k, body) in own.bodies().iter().enumerate() {
        for (i, [x, y, z]) in CORNERS.into_iter().enumerate() {
            let name = &body.name;
            writeln!(more, "    at_{k}_{i} = point({name}, {{[{x} {y} {z}], 'm'}});").unwrap();
        }
    }
    with(text, &(more + "  end\n"))
}

/// How far the bodies are from their places in the file, at most.
fn strayed(own: &Assembly, run: &Simulation) -> f64 {
    let mut most = 0.0_f64;
    for (k, body) in own.bodies().iter().enumerate() {
        for (i, corner) in CORNERS.iter().enumerate() {
            let expected = body.frame.point(corner);
            for (axis, x) in ["x", "y", "z"].iter().zip(expected) {
                let found = run.value(&format!("at_{k}_{i}.{axis}"), None).unwrap();
                most = most.max((found - x).abs());
            }
        }
    }
    most
}

#[test]
fn without_joints_all_stays_at_its_place() {
    let all = [hinge(), slider(), four_bar(), nested(false), nested(true)];
    for (k, own) in all.iter().enumerate() {
        let (file, assembly, text) = read(own);
        let run = run(&format!("still{k}"), &file, &watched(&assembly, &text), 0.5);
        let far = strayed(&assembly, &run);
        assert!(far < 1e-9, "{k}: {far}");
    }
}

/// With all proposed joints the parts begin where the file has them.
#[test]
fn accepted_joints_begin_at_the_places_of_the_file() {
    for (k, own) in [hinge(), slider(), four_bar()].iter().enumerate() {
        let (file, assembly, text) = read(own);
        let found = assembly.propose();
        let chosen: Vec<Chosen> = found.proposals.iter().map(Chosen::new).collect();
        let base = &assembly.bodies()[0].name;
        let text = assembly.accept(&text, &chosen, Some(base)).unwrap().text;
        let run = run(&format!("start{k}"), &file, &watched(&assembly, &text), 0.0);
        let far = strayed(&assembly, &run);
        assert!(far < 1e-9, "{k}: {far}\n{text}");
    }
}

/// A block on a rail without friction falls freely when the rail stands.
#[test]
fn a_slide_moves_along_its_rail_only() {
    let (file, assembly, text) = read(&slider());
    let found = assembly.propose();
    let slide = Chosen::new(&found.proposals[0]).named("slide");
    let text = assembly.accept(&text, &[slide], Some("rail")).unwrap().text;
    // The rail lies along x, and is drawn by a force along it.
    let text = watched(&assembly, &text).replace(
        "slide = prismatic(rail, sled, [0 0 1]",
        "slide = prismatic(rail, sled, [0 0 1], follow = {0.2, 'm/s'} * time",
    );
    let run = run("slides", &file, &text, 0.5);
    let start = assembly.bodies()[1].frame.position;
    let end = ["x", "y", "z"].map(|k| run.value(&format!("at_1_0.{k}"), None).unwrap());
    near((end[0] - start[0]).abs(), 0.1, 1e-9);
    near(end[1], start[1], 1e-9);
    near(end[2], start[2], 1e-9);
}

/// The linkage of the file moves as its two circles say.
#[test]
fn a_four_bar_linkage_moves_as_in_the_closed_form() {
    let (file, assembly, text) = read(&four_bar());
    let found = assembly.propose();
    assert_eq!(found.proposals.len(), 4, "{found:?}");
    let chosen: Vec<Chosen> = found.proposals.iter().map(Chosen::new).collect();
    let text = assembly.accept(&text, &chosen, Some("base")).unwrap().text;
    let start = "crank_hinge = revolute(base, crank, [0 0 1]";
    assert!(text.contains(start), "{text}");
    assert!(text.contains("constraints"), "{text}");
    let text = text.replace(start, &format!("{start}, follow = {{2, 'rad/s'}} * time"));
    let text = watched(&assembly, &text);
    let place = |k: usize, i: usize, run: &Simulation| {
        ["x", "y"].map(|own| run.value(&format!("at_{k}_{i}.{own}"), None).unwrap())
    };
    let angle = |k: usize, run: &Simulation| {
        let [a, b] = [place(k, 0, run), place(k, 1, run)];
        (b[1] - a[1]).atan2(b[0] - a[0])
    };
    for time in [0.0, 0.4, 1.0, 2.2, 3.5] {
        let run = run("four-bar", &file, &text, time);
        let crank = angle(1, &run);
        let turned = 2.0 * time;
        // The pin may look up or down, so the crank turns one way or the other.
        let expected = [CRANK + turned, CRANK - turned];
        let off = expected.map(|own| (own - crank).sin().abs() + 1.0 - (own - crank).cos());
        assert!(off[0].min(off[1]) < 1e-7, "{crank} at {time}");
        let [coupler, rocker] = four_bar_angles(crank);
        for (k, expected) in [(2, coupler), (3, rocker)] {
            let far = angle(k, &run) - expected;
            assert!(far.sin().abs() < 1e-7 && far.cos() > 0.0, "{k} at {time}: {far}");
        }
    }
}
