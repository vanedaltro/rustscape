//! Springs and masses that split a network, compared with ordinary ones.

use rustscape::session::{CompileOptions, Model, Options, Project};

fn model(parts: &str, [own, connections]: [&str; 2]) -> Model {
    let text = format!(
        "component drive\ncomponents\n{parts}\n{own};\nend\n\
         connections\n{connections}\nend\nend\n"
    );
    Project::from_text("drive.scape", &text).model(None, &[]).unwrap()
}

/// Compares the load with an ordinary component and with a coupler: the difference is no larger than the error that
/// the coupler reports, and this is small.
fn compare(stop: f64, parts: &str, variants: [[&str; 2]; 2], load: &str) {
    let options = Options { stop, interval: Some(stop / 100.0), ..Options::default() };
    let compiling = CompileOptions::default();
    let ordinary = model(parts, variants[0]).compile(&compiling).unwrap();
    let mut whole = ordinary.simulate(&options).unwrap();
    whole.run().unwrap();
    let split = model(parts, variants[1]).split(&compiling).unwrap();
    let mut pieces = split.simulate(&options).unwrap();
    pieces.run().unwrap();
    let report = pieces.report();
    let coupler = &report.couplers[0];
    assert!(report.steps.len() == 2 && coupler.error < 0.01 * coupler.largest, "{report}");
    let (whole, pieces) = (whole.results(), pieces.results().unwrap());
    let (expected, found) = (whole.column(load).unwrap(), pieces.column(load).unwrap());
    let far = expected.iter().zip(found).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(far > 0.0 && far <= coupler.error, "{far}\n{report}");
}

#[test]
fn a_rod_splits_two_carts() {
    let connections = "connect(force.C, wall.V, drag.C); connect(force.R, a.M, rod.R);
         connect(rod.C, b.M, drag.R);";
    compare(
        1.0,
        "force = foundation.mechanical.sources.constant_force(f0 = {10, 'N'});
         a = foundation.mechanical.translational.mass(mass = {1, 'kg'});
         b = foundation.mechanical.translational.mass(mass = {2, 'kg'});
         drag = foundation.mechanical.translational.damper(D = {20, 'N*s/m'});
         wall = foundation.mechanical.translational.reference;",
        [
            [
                "rod = foundation.mechanical.translational.spring(spr_rate = {5000, 'N/m'})",
                connections,
            ],
            [
                "rod = foundation.mechanical.translational.split_spring(
                     spr_rate = {5000, 'N/m'}, delay_time = {50, 'us'})",
                connections,
            ],
        ],
        "drag.f",
    );
}

#[test]
fn a_shaft_splits_two_wheels() {
    let connections = "connect(torque.C, wall.W, drag.C); connect(torque.R, a.I, shaft.R);
         connect(shaft.C, b.I, drag.R);";
    compare(
        1.0,
        "torque = foundation.mechanical.sources.constant_torque(t0 = {1, 'N*m'});
         a = foundation.mechanical.rotational.inertia(inertia = {0.01, 'kg*m^2'});
         b = foundation.mechanical.rotational.inertia(inertia = {0.02, 'kg*m^2'});
         drag = foundation.mechanical.rotational.damper(D = {0.1, 'N*m*s/rad'});
         wall = foundation.mechanical.rotational.reference;",
        [
            [
                "shaft = foundation.mechanical.rotational.spring(spr_rate = {100, 'N*m/rad'})",
                connections,
            ],
            [
                "shaft = foundation.mechanical.rotational.split_spring(
                     spr_rate = {100, 'N*m/rad'}, delay_time = {50, 'us'})",
                connections,
            ],
        ],
        "drag.t",
    );
}

#[test]
fn a_wall_splits_a_heater_from_the_air() {
    compare(
        500.0,
        "heater = foundation.thermal.sources.constant_heat_flow(Q0 = {50, 'W'});
         way = foundation.thermal.elements.resistance;
         loss = foundation.thermal.elements.resistance;
         zero = foundation.thermal.elements.reference;",
        [
            [
                "wall = foundation.thermal.elements.mass(mass = {0.5, 'kg'}, T.value = {300, 'K'})",
                "connect(zero.H, heater.A, loss.B); connect(heater.B, way.A);
                 connect(way.B, wall.M, loss.A);",
            ],
            [
                "wall = foundation.thermal.elements.split_mass(mass = {0.5, 'kg'},
                     T_start = {300, 'K'}, delay_time = {0.5, 's'})",
                "connect(zero.H, heater.A, loss.B); connect(heater.B, way.A);
                 connect(way.B, wall.A); connect(wall.B, loss.A);",
            ],
        ],
        "loss.T",
    );
}
