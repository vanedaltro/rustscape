//! What water and the seabed do to lines and knots, against closed forms.
#![cfg(feature = "water")]

mod common;

use common::{advance, assembled, near, precise, simulator, value};
use rustscape_ir::Expr;
use rustscape_multibody::{
    Assembled, BodyId, Joint, Knot, MassProperties, Mechanism, MooringLine, Rope, Vector, Waves,
};
use rustscape_solve::Simulator;
use rustscape_waves::{Sea, Wave};

const GROUND: BodyId = BodyId::GROUND;
const G: f64 = 9.80665;

fn begun(own: &Assembled, tolerance: f64) -> Simulator {
    let mut run = simulator(own, precise(tolerance));
    advance(&mut run, 0.0);
    run
}

/// A line between two knots that weigh nothing, one after the other along `way`.
fn loose(rope: Rope, way: Vector, tip: f64) -> Mechanism {
    let mut m = Mechanism::new("m");
    let middle = [2.0, 1.0, -30.0];
    let ends = [-0.5, 0.5].map(|by| std::array::from_fn(|k| middle[k] + by * way[k]));
    let [a, b] = [("a", ends[0]), ("b", ends[1])]
        .map(|(name, place)| m.knot(name, Knot::new(tip).in_water(0.0).starting_at(place)));
    let length = way.iter().map(|x| x * x).sum::<f64>().sqrt();
    let line = MooringLine::new((a, [0.0; 3]), (b, [0.0; 3]));
    m.mooring_line("line", line.section(length, rope).in_pieces(8));
    m
}

/// The drag across a line and along it, by the speed at which it stops falling
/// faster.
#[test]
fn a_line_falls_as_fast_as_its_drag_allows() {
    let rope = Rope { drag: [0.2, 1.2], ..Rope::new(5.0, 0.03, 1e6) };
    let weight = (5.0 - 1025.0 * std::f64::consts::FRAC_PI_4 * 0.03 * 0.03) * G;
    let half = 0.5 * 1025.0 * 0.03;
    for (way, drag) in
        [([10.0, 0.0, 0.0], 1.2 * half), ([0.0, 0.0, 10.0], 0.2 * std::f64::consts::PI * half)]
    {
        let mut run = begun(&assembled(&loose(rope, way, 1e-3)), 1e-6);
        advance(&mut run, 5.0);
        let before = value(&run, "line.z4");
        advance(&mut run, 6.0);
        near(before - value(&run, "line.z4"), (weight / drag).sqrt(), 0.01);
    }
}

/// What weighs as much as the water that it displaces moves with the water,
/// whatever mass it takes along.
#[test]
fn a_line_without_weight_goes_with_the_water() {
    let (amplitude, w, phase) = (0.8, 0.9, 0.6);
    let wave = Wave { frequency: w, amplitude, phase, direction: 0.0 };
    let mass = 1025.0 * std::f64::consts::FRAC_PI_4 * 0.1 * 0.1;
    let rope = Rope { drag: [0.0; 2], added: [0.4, 1.0], ..Rope::new(mass, 0.1, 1.0) };
    let mut m = loose(rope, [3.0, 0.0, 2.0], 1e-6);
    m.waves("sea", Waves::new(&Sea::of(vec![wave], f64::INFINITY, G)));
    let own = assembled(&m);
    let place = own.line_start("line")[4];
    let mut run = begun(&own, 1e-8);
    let number = w * w / G;
    let size = amplitude * (number * place[2]).exp();
    let start = phase - number * place[0];
    for time in [1.0, 2.5, 4.0] {
        advance(&mut run, time);
        // The water has a speed at the start, and the line has none.
        let x = (w * time + start).sin() - start.sin() - w * time * start.cos();
        let z = (w * time + start).cos() - start.cos() + w * time * start.sin();
        near(value(&run, "line.x4") - place[0], size * x, 2e-3 * size);
        near(value(&run, "line.z4") - place[2], size * z, 2e-3 * size);
        near(value(&run, "line.y4"), place[1], 1e-6);
    }
}

/// A line that is drawn over the seabed holds back by the friction of its weight.
#[test]
fn a_line_that_is_drawn_along_rubs() {
    let mut m = Mechanism::new("m");
    let end = m.body("end", MassProperties::point(1.0, [0.0; 3]));
    let joint = m.joint("end_joint", GROUND, end, Joint::shifts());
    for (axis, at) in [40.0, 0.0, -20.0].into_iter().enumerate() {
        let along = Expr::time() * Expr::quantity(if axis == 0 { 0.5 } else { 0.0 }, "m/s");
        m.drive(joint, axis, Expr::quantity(at, "m") + along);
    }
    let tail = m.knot("tail", Knot::new(1e-3).in_water(0.0).starting_at([0.0, 0.0, -20.0]));
    let rope = Rope { drag: [0.0; 2], ..Rope::new(10.0, 0.05, 1e6) };
    let line = MooringLine::new((tail, [0.0; 3]), (end, [0.0; 3])).section(40.0, rope);
    let line = line.in_pieces(40).in_water(0.0).on_seabed(20.0);
    m.mooring_line("line", line.with_ground(3e5, 10.0, 0.6));
    let mut run = begun(&assembled(&m), 1e-6);
    advance(&mut run, 20.0);
    near(value(&run, "line.tension2") / (0.6 * 10.0 * 40.0 * G), 1.0, 0.02);
}

/// A weight has drag, even if nobody said how much water it displaces.
#[test]
fn a_weight_without_a_volume_has_drag() {
    let mut m = Mechanism::new("m");
    m.knot("ball", Knot::new(100.0).with_volume(0.0, 0.5).starting_at([0.0, 0.0, -10.0]));
    let mut run = begun(&assembled(&m), 1e-6);
    advance(&mut run, 4.0);
    let before = value(&run, "ball_joint.q3");
    advance(&mut run, 5.0);
    let speed = (100.0 * G / (0.5 * 1025.0 * 0.5)).sqrt();
    near(before - value(&run, "ball_joint.q3"), speed, 1e-3 * speed);
}

/// The seabed carries a weight on a line as it does one at a knot, and knots there
/// and at the surface begin at rest.
#[test]
fn weights_lie_on_the_seabed_and_floats_on_the_water() {
    let rope = Rope::new(20.0, 0.05, 8e7);
    let mut m = Mechanism::new("m");
    let sinker = m.knot("sinker", Knot::new(1e4).with_volume(1.3, 1.0));
    let buoy = m.knot("buoy", Knot::new(500.0).with_volume(2.0, 1.0));
    let line = |a, b| MooringLine::new((a, [0.0; 3]), (b, [0.0; 3])).on_seabed(30.0);
    let anchor = MooringLine::new((GROUND, [80.0, 0.0, -30.0]), (sinker, [0.0; 3]));
    m.mooring_line("chain", anchor.section(82.0, rope));
    m.mooring_line("up", line(sinker, buoy).section(33.0, rope));
    let own = assembled(&m);
    assert!(own.warnings().is_empty(), "{:?}", own.warnings());
    let mut run = begun(&own, 1e-7);
    let names = ["sinker_joint.q1", "sinker_joint.q3", "buoy_joint.q1", "buoy_joint.q3"];
    let start = names.map(|name| value(&run, name));
    assert!(start[1] < -30.0 && start[1] > -30.5, "{start:?}");
    assert!(start[3].abs() < 1.0, "{start:?}");
    for time in [0.5, 2.0, 10.0] {
        advance(&mut run, time);
        for (name, start) in names.iter().zip(start) {
            near(value(&run, name), start, 1e-4);
        }
    }

    let mut m = Mechanism::new("m");
    let line = MooringLine::new((GROUND, [80.0, 0.0, -30.0]), (GROUND, [0.0; 3]));
    let line = line.section(62.0, rope).carrying(1e4, 1.3, 1.0).section(40.0, rope);
    m.mooring_line("line", line.on_seabed(30.0));
    let own = assembled(&m);
    let low = own.line_start("line").iter().fold(0.0_f64, |low, own| low.min(own[2]));
    assert!(low < -30.0 && low > -30.5, "{low}");
}

/// Drag turns light lines a lot, and floats at the surface are only partly in the
/// current. They begin at rest nevertheless.
#[test]
fn light_lines_begin_at_rest_in_a_current() {
    for (rope, depth, away, length) in [
        (Rope::new(6.7, 0.08, 7e6), 200.0, 700.0, 840.0),
        (Rope::new(9.0, 0.1, 2.3e6), 13.0, 47.0, 49.0),
    ] {
        let mut m = Mechanism::new("m");
        let buoy = m.knot("buoy", Knot::new(50.0).with_volume(1.0, 0.5));
        let line = |far: f64, high: f64| {
            MooringLine::new((GROUND, [far, 0.0, high]), (buoy, [0.0; 3]))
                .with_ground(3e5, 10.0, 0.5)
        };
        m.mooring_line("one", line(away, -depth).section(0.6 * length, rope).in_pieces(30));
        m.mooring_line("two", line(0.0, -2.0).section(0.4 * length, rope).in_pieces(30));
        let sea = Sea::of(vec![], depth, G);
        m.waves("sea", Waves::new(&sea).with_current([1.2, 0.1, 0.0]));
        let own = assembled(&m);
        assert!(own.warnings().is_empty(), "{:?}", own.warnings());
        let mut run = begun(&own, 1e-5);
        let names = ["buoy_joint.q1", "buoy_joint.q2", "buoy_joint.q3", "one.x9", "two.z9"];
        let start = names.map(|name| value(&run, name));
        advance(&mut run, 20.0);
        for (name, start) in names.iter().zip(start) {
            near(value(&run, name), start, 0.01);
        }
    }
}
