//! `rustscape waves moor`: lines from a table that hold a body, and the energy of a
//! mechanism without ports.

mod common;

use common::{Directory, repository};
use rustscape::session::{CompileOptions, Options, Project};
use rustscape::waves::{Catenary, MooredLine};

const LINES: &str = "\
anchor x [m],anchor y [m],anchor z [m],end x [m],end y [m],end z [m],length [m],weight [N/m],stiffness [N]
-50,86.6,-40,-1.5,2.6,0,110,167.7,8e7
-50,-86.6,-40,-1.5,-2.6,0,110,167.7,8e7
100,0,-40,3,0,0.5,108,167.7,8e7
";

/// The mass of the body, so large that nothing else moves in a short time.
const MASS: f64 = 1e5;

fn lines() -> Vec<MooredLine> {
    let read = |line: &str| -> Vec<f64> { line.split(',').map(|x| x.parse().unwrap()).collect() };
    let one = |own: Vec<f64>| MooredLine {
        line: Catenary::new(own[6], own[7], own[8]),
        anchor: [own[0], own[1], own[2]],
        fairlead: [own[3], own[4], own[5]],
    };
    LINES.lines().skip(1).map(read).map(one).collect()
}

/// The force of all lines on a body that has moved without turning.
fn force(moved: [f64; 3]) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for own in lines() {
        let away: [f64; 3] = std::array::from_fn(|k| own.fairlead[k] + moved[k] - own.anchor[k]);
        let far = away[0].hypot(away[1]);
        let hanging = own.line.hang(far, away[2], true).unwrap();
        sum[0] -= hanging.horizontal * away[0] / far;
        sum[1] -= hanging.horizontal * away[1] / far;
        sum[2] -= hanging.vertical;
    }
    sum
}

/// The force on a body in a mechanism with these items, by its speed after a moment.
fn measured(items: &str, moved: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = moved;
    let text = format!(
        "mechanism moored
    bodies
        buoy = sphere({{{MASS:?}, 'kg'}}, {{3, 'm'}});
    end
    joints
        way = free(ground, buoy, start = {{[{x:?} {y:?} {z:?}], 'm'}});
    end
    contacts
{items}
    end
end
"
    );
    let time = 1e-3;
    let project = Project::from_text("moored.scape", &text);
    let model = project.model(None, &[]).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let model = model.compile(&CompileOptions::default()).unwrap();
    let options = Options { rtol: 1e-9, atol: 1e-14, ..Options::until(time) };
    let mut run = model.simulate(&options).unwrap();
    run.run().unwrap();
    let speed = |k: usize| run.value(&format!("way.v{}", k + 1), None).unwrap();
    let weight = [0.0, 0.0, 9.80665];
    std::array::from_fn(|k| MASS * (speed(k) / time + weight[k]))
}

fn near(own: [f64; 3], known: [f64; 3], error: f64) {
    for (a, b) in own.iter().zip(&known) {
        assert!((a - b).abs() < error, "{own:?} {known:?}");
    }
}

#[test]
fn a_matrix_and_tables_hold_a_body_as_the_lines_do() {
    let here = Directory::with(&[("lines.csv", LINES)]);
    let base = ["waves", "moor", "lines.csv", "--depth", "40", "--body", "buoy"];
    let done = here.run(&base).with(0);
    assert!(done.errors.contains("the lines pull at rest with"), "{done:?}");
    let rest = force([0.0; 3]);
    assert!(rest[0].abs() > 100.0 && rest[2] < -3e4, "{rest:?}");
    near(measured(&done.output, [0.0; 3]), rest, 2.0);
    let small = [0.05, -0.04, 0.03];
    let changed = force(small);
    assert!((changed[0] - rest[0]).abs() > 100.0);
    near(measured(&done.output, small), changed, 5.0);

    // Tables are right for large motions too.
    let more = ["--reach", "4", "--name", "chain", "-o", "tables.txt"];
    here.run(&[&base[..], &more].concat()).with(0);
    let tables = here.read("tables.txt");
    assert_eq!(tables.matches(" = mooring_table(buoy,").count(), 3);
    near(measured(&tables, [0.0; 3]), rest, 10.0);
    let far = [2.7, -1.9, 1.3];
    let changed = force(far);
    println!("{:?} {changed:?}", measured(&tables, far));
    near(measured(&tables, far), changed, 60.0);
}

/// The place where the body rests is not always the origin.
#[test]
fn a_body_can_rest_elsewhere() {
    let here = Directory::with(&[("lines.csv", LINES)]);
    let base = ["waves", "moor", "lines.csv", "--depth", "40", "--body", "buoy"];
    for more in [&["--rest", "0.5 0.2 -1"][..], &["--rest", "0.5 0.2 -1", "--reach", "3"]] {
        let done = here.run(&[&base[..], more].concat()).with(0);
        near(measured(&done.output, [0.5, 0.2, -1.0]), force([0.0; 3]), 10.0);
    }
}

#[test]
fn mistakes_in_lines_are_named() {
    let here = Directory::with(&[("lines.csv", LINES)]);
    let base = ["waves", "moor", "lines.csv", "--body", "buoy"];
    let done = here.run(&base).with(2);
    assert!(done.errors.contains("needs `--depth`"), "{done:?}");
    let done = here.run(&[&base[..], &["--depth", "30"]].concat()).with(1);
    assert!(done.errors.contains("line 1: the anchor is below the seabed"), "{done:?}");
    // Somebody who gives depths and not heights.
    here.write("high.csv", LINES.replace(",-40,", ",40,"));
    let done = here.run(&["waves", "moor", "high.csv", "--depth", "40"]).with(0);
    assert!(done.errors.contains("line 1 is 40 m above the water"), "{done:?}");
    let wrong = ["--depth", "40", "--sea", "regular"];
    let done = here.run(&[&base[..], &wrong].concat()).with(2);
    assert!(done.errors.contains("`--sea` has no meaning with `moor`"), "{done:?}");
    let done = here.run(&["waves", "check", "lines.csv", "--reach", "3"]).with(2);
    assert!(done.errors.contains("only with `moor`"), "{done:?}");
    here.write("lines.csv", LINES.replace("weight [N/m]", "mass [kg/m]"));
    let done = here.run(&[&base[..], &["--depth", "40"]].concat()).with(1);
    assert!(done.errors.contains("error[invalid-lines]"), "{done:?}");
    // The weight in water from mass and diameter.
    let text = LINES.replace("weight [N/m]", "mass [kg/m]").replace("167.7", "20");
    let text =
        text.replace("stiffness [N]", "stiffness [N],diameter [mm]").replace("8e7", "8e7,60");
    here.write("lines.csv", &text);
    let done = here.run(&[&base[..], &["--depth", "40"]].concat()).with(0);
    near(measured(&done.output, [0.0; 3]), force([0.0; 3]), 60.0);
}

/// A mechanism without ports has no accounts, which is not the same as no energy.
#[test]
fn a_mechanism_without_ports_says_what_is_not_accounted_for() {
    let here = Directory::new();
    let file = repository().join("docs/examples/water/moored.scape").display().to_string();
    let run = ["run", &file, "--stop", "0.05 s", "--energy", "-o", "moored.csv"];
    let done = here.run(&run).with(0);
    let told = format!("{}{}", done.output, done.errors);
    assert!(told.contains("No energy was accounted for"), "{told}");
    assert!(told.contains("`water.power`") && !told.contains("total"), "{told}");
    // Beside parts with ports, it is not in the table, which says so.
    here.write("moored.scape", std::fs::read_to_string(&file).unwrap());
    here.write(
        "both.scape",
        "component both
    components
        buoy = moored;
        source = foundation.electrical.sources.dc_voltage(v0 = {1, 'V'});
        load = foundation.electrical.elements.resistor(R = {1, 'Ohm'});
        earth = foundation.electrical.elements.reference;
    end
    connections
        connect(source.p, load.p);
        connect(source.n, load.n, earth.V);
    end
end
",
    );
    let run = ["run", ".", "both", "--stop", "0.05 s", "--energy", "-o", "both.csv"];
    let done = here.run(&run).with(0);
    let told = format!("{}{}", done.output, done.errors);
    assert!(told.contains("total") && told.contains("not accounted for, in parts"), "{told}");
    assert!(told.contains("`buoy.water.power`"), "{told}");
}
