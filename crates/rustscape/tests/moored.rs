//! Floating bodies that moorings hold in a sea, and the examples of the guide on
//! bodies in water.

use std::path::{Path, PathBuf};

use rustscape::multibody::{
    BodyId, Frame, Joint, MassProperties, Mechanism, Mooring, MooringTable,
};
use rustscape::session::{CompileOptions, Options, Project, Simulation};
use rustscape::waves::{
    Catenary, Coefficients, FitOptions, Floating, Holding, Hull, MOTIONS, Memory, MooredLine,
    ReadOptions, Sea, SeaOptions, Spectrum, open,
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(project: &Project, time: f64) -> Simulation {
    let model = project.model(None, &[]).unwrap_or_else(|error| panic!("{error}"));
    let model = model.compile(&CompileOptions::default()).unwrap();
    let options = Options { rtol: 1e-4, atol: 1e-6, interval: Some(0.5), ..Options::until(time) };
    let mut run = model.simulate(&options).unwrap();
    run.run().unwrap_or_else(|error| panic!("{error}"));
    run
}

fn column(run: &Simulation, name: &str) -> Vec<f64> {
    run.results().values(name, None).unwrap()
}

fn most(list: &[f64]) -> f64 {
    list.iter().fold(0.0, |most, own| most.max(own.abs()))
}

/// The guide shows the file, and the buoy in it stays where the guide says.
#[test]
fn the_moored_buoy_of_the_guide_stays_at_its_place() {
    let text = std::fs::read_to_string(root().join("docs/examples/water/moored.scape")).unwrap();
    let guide = std::fs::read_to_string(root().join("docs/water.md")).unwrap();
    assert!(guide.contains(&format!("```scape\n{text}```")), "the guide has another text");
    let run = run(&Project::from_text("moored.scape", &text), 40.0);
    let [x, y, z] = ["q1", "q2", "q3"].map(|q| column(&run, &format!("free_buoy.{q}")));
    // Lines at rest do not move it at once, but the current does.
    assert!(x[0].abs() < 1e-9 && most(&x[..3]) < 0.1, "{x:?}");
    let end = &x[40..];
    assert!(end.iter().all(|own| (0.8..4.5).contains(own)), "{end:?}");
    assert!(most(&y) < 1e-6 && most(&z) < 3.0, "{} {}", most(&y), most(&z));
    let known = Catenary::new(110.0, 167.7, 8e7).hang(97.0, 40.0, true).unwrap().tension();
    let own = column(&run, "lee.tension2");
    assert!((own[0] / known - 1.0).abs() < 0.01, "{} {known}", own[0]);
    // The lines against the current are pulled more than the one behind it.
    let mean = |name: &str| {
        let own = column(&run, name);
        own[40..].iter().sum::<f64>()
    };
    assert!(mean("north.tension2") > 1.1 * mean("lee.tension2"));
}

/// Weights hang between two sections, so a line with a single one has no place for
/// them, and says so instead of leaving them out.
#[test]
fn a_weight_needs_two_sections() {
    let text = |length: &str| {
        format!(
            "mechanism m
    bodies
        ball = knot({{100, 'kg'}});
    end
    contacts
        line = mooring_line(ground, ball, {length}, {{5, 'kg/m'}}, {{3, 'cm'}}, {{1e6, 'N'}},
            weights = {{200, 'kg'}});
    end
end"
        )
    };
    let made = |length: &str| {
        let project = Project::from_text("m.scape", &text(length));
        let model = project.model(None, &[]).map_err(|error| error.to_string())?;
        model.compile(&CompileOptions::default()).map(|_| ()).map_err(|error| error.to_string())
    };
    made("{[10 5], 'm'}").unwrap();
    let error = made("{10, 'm'}").unwrap_err();
    assert!(error.contains("`weights` are for places where two sections meet"), "{error}");
}

/// Holds a body, whose origin rests at the origin, with three chains, 40 m deep.
fn moor(m: &mut Mechanism, buoy: BodyId) -> Result<(), rustscape::Diagnostic> {
    // The length, the weight of a metre in water, and the stiffness.
    let chain = Catenary::new(110.0, 167.7, 8e7);
    let line = |anchor: [f64; 3], fairlead: [f64; 3]| MooredLine { line: chain, anchor, fairlead };
    let lines = [
        line([-50.0, 86.6, -40.0], [-1.5, 2.6, 0.0]),
        line([-50.0, -86.6, -40.0], [-1.5, -2.6, 0.0]),
    ];
    let own = Holding::new(&lines, [0.0; 3], 40.0)?;
    let rows = (0..6).map(|row| own.stiffness.row(row).to_vec()).collect();
    let matrix = Mooring::new(buoy, Frame::identity(), rows).pulling(own.force, own.moment);
    m.mooring("two", matrix);

    // The third one as a table over the distance and the height.
    let distances: Vec<f64> = (0..19).map(|k| 82.0 + f64::from(k)).collect();
    let heights = [36.0, 38.0, 40.0, 42.0, 44.0];
    let [level, down] = chain.table(&distances, &heights, true)?;
    let table = MooringTable::new((buoy, [3.0, 0.0, 0.0]), [100.0, 0.0, -40.0], &distances, &level);
    m.mooring_table("third", table.over_heights(&heights, &down));
    Ok(())
}

#[test]
fn a_matrix_and_a_table_of_the_guide_balance_each_other() {
    let mut m = Mechanism::new("m");
    let buoy = m.body("buoy", MassProperties::sphere(48e3, 3.0));
    m.joint("free", BodyId::GROUND, buoy, Joint::free());
    moor(&mut m, buoy).unwrap();
    let own = m.assemble().unwrap();
    let found = own.forward_dynamics(&own.start(), &[0.0; 6]).unwrap();
    // The anchors are a little beside a triangle with even sides, so what is left is
    // small against the pull of one line.
    let line = Catenary::new(110.0, 167.7, 8e7).hang(97.0, 40.0, true).unwrap();
    assert!((48e3 * found[0]).abs() < 0.01 * line.horizontal, "{found:?} {line:?}");
    assert!((48e3 * found[1]).abs() < 1e-3, "{found:?}");
    let weight = 48e3 * 9.80665 + 3.0 * line.vertical;
    assert!((-48e3 * found[2] / weight - 1.0).abs() < 1e-3, "{found:?}");
}

/// A half sphere, free in all motions, with the pressure on its real shape and with
/// the waves that it makes. The sea pushes it away without an end. Chains hold it.
#[test]
fn chains_hold_a_body_that_a_sea_pushes_away() {
    let path = root().join("crates/rustscape-waves/tests/data/one_body.nc");
    let own = open(&path, &ReadOptions::default()).unwrap();
    let places = MOTIONS.map(|motion| Coefficients::place(0, motion));
    let options = FitOptions { error: 0.08, ..FitOptions::default() };
    let memory = Memory::fit(&own, &places, &options).unwrap();
    let hulls = [Hull {
        // The chains weigh what is missing to the water that it displaces.
        mass: Some(5.5e4),
        inertia: Some([2e5; 3]),
        centre: Some([0.0; 3]),
        shape: Some("sphere({3, 'm'})".into()),
        ..Hull::default()
    }];
    let options = SeaOptions { waves: 20, soft_start: 10.0, ..SeaOptions::of(&own) };
    let sea = Sea::irregular(&Spectrum::jonswap(1.0, 5.0, 3.3).unwrap(), &options).unwrap();
    let floating = Floating {
        name: "ball",
        coefficients: &own,
        hulls: &hulls,
        memory: &memory,
        sea: Some(&sea),
    };
    let free = floating.text().unwrap();
    let line = |name: &str, x: f64, y: f64| {
        format!(
            "line_{name} = mooring_line(ground, buoy, {{80, 'm'}}, {{20, 'kg/m'}}, {{60, 'mm'}},
                {{8e7, 'N'}}, on_first = {{[{} {} -25], 'm'}}, on_second = {{[{} {} 0], 'm'}},
                pieces = 10, calm = true);\n",
            76.0 * x,
            76.0 * y,
            3.0 * x,
            3.0 * y
        )
    };
    let lines = [line("a", -1.0, 0.0), line("b", 0.5, 0.866), line("c", 0.5, -0.866)].concat();
    let held = free.replacen("\ncontacts\n", &format!("\ncontacts\n{lines}"), 1);
    assert_ne!(held, free);
    let [free, held] = [free, held].map(|text| {
        let run = run(&Project::from_text("ball.scape", &text), 50.0);
        [column(&run, "buoy_joint.q1"), column(&run, "buoy_joint.q3")]
    });
    assert!(free[0].last().unwrap().abs() > 3.0, "{:?}", free[0]);
    assert!(most(&held[0]) < 1.0, "{:?}", held[0]);
    // It still goes up and down with the waves.
    let [free, held] = [&free[1], &held[1]].map(|own| most(&own[40..]));
    assert!((held / free - 1.0).abs() < 0.4 && held > 0.3, "{free} {held}");
}
