//! What pictures show of the water: the surface with the heights of the sea, and the
//! lines where they are.
#![cfg(feature = "water")]

mod common;

use common::{advance, assembled, near, precise, simulator, value};
use rustscape_ir::{Scenery, WaterSurface};
use rustscape_multibody::{
    Assembled, BodyId, Frame, Joint, MassProperties, Mechanism, MooringLine, Pressure, Rope, Shape,
    Waves,
};
use rustscape_waves::{Sea, SeaOptions, Spectrum, soft_start};

/// The height of a surface by its own description.
fn height(own: &WaterSurface, time: f64, x: f64, y: f64) -> f64 {
    let one = |own: &rustscape_ir::SurfaceWave| {
        let way = own.number[0] * x + own.number[1] * y;
        own.amplitude * libm::cos(own.frequency * time - way + own.phase)
    };
    own.waves.iter().map(one).sum::<f64>() * soft_start(time, own.soft_start)
}

fn float(pieces: usize) -> (Mechanism, BodyId) {
    let mut m = Mechanism::new("float");
    let body = m.body("buoy", MassProperties::sphere(1e4, 2.0));
    m.joint("heave", BodyId::GROUND, body, Joint::prismatic([0.0, 0.0, 1.0]).starting_at(&[0.3]));
    let line = MooringLine::new((BodyId::GROUND, [60.0, 5.0, -30.0]), (body, [1.5, 0.0, -1.0]))
        .section(75.0, Rope::new(20.0, 0.05, 5e7))
        .in_pieces(pieces)
        .on_seabed(30.0);
    m.mooring_line("line", line);
    (m, body)
}

#[test]
fn the_surface_has_the_heights_of_the_sea() {
    let options = SeaOptions {
        waves: 60,
        direction: 0.7,
        spreading: Some(8.0),
        depth: 30.0,
        soft_start: 20.0,
        ..SeaOptions::default()
    };
    let sea = Sea::irregular(&Spectrum::jonswap(2.0, 7.0, 3.3).unwrap(), &options).unwrap();
    let (mut m, _) = float(20);
    m.waves("sea", Waves::new(&sea));
    let water = assembled(&m).water().unwrap();
    assert_eq!(water.waves.len(), sea.waves.len());
    let mut most: f64 = 0.0;
    for (time, x, y) in [
        (0.0, 3.0, 4.0),
        (7.0, 0.0, 0.0),
        (20.0, -40.0, 90.0),
        (333.3, 12.5, -7.0),
        (1e4, 1e3, 5.0),
    ] {
        let found = height(&water, time, x, y);
        near(found, sea.height_at(time, x, y), 1e-9);
        most = most.max(found.abs());
    }
    assert!(most > 0.1, "{most}");
}

#[test]
fn water_without_waves_is_level_where_it_presses() {
    let (mut m, body) = float(20);
    assert!(assembled(&m).water().is_none());
    let ball = Shape::Sphere { radius: 2.0 }.at(Frame::identity());
    m.pressure("water", Pressure::new(body, ball, 1025.0));
    assert_eq!(assembled(&m).water(), Some(WaterSurface::default()));
}

/// The place of an end by the pose of its body.
fn end(own: &Assembled, (body, point): (usize, [f64; 3])) -> [f64; 3] {
    let pose = Scenery::poses(own, &[0.3]).unwrap()[body];
    // The buoy does not turn.
    assert_eq!(pose.turn, [1.0, 0.0, 0.0, 0.0]);
    [0, 1, 2].map(|k| pose.position[k] + point[k])
}

#[test]
fn lines_are_between_their_ends() {
    for (pieces, count) in [(1, 0), (2, 1), (20, 19), (41, 40), (300, 37)] {
        let own = assembled(&float(pieces).0);
        let strands = own.strands();
        let [strand] = &strands[..] else { panic!("{strands:?}") };
        assert_eq!((&*strand.name, strand.diameter), ("line", 0.05));
        let points = own.line_start("line");
        for (found, wanted) in strand.ends.iter().zip([points[0], points[pieces]]) {
            let found = end(&own, *found);
            (0..3).for_each(|k| near(found[k], wanted[k], 1e-9));
        }
        assert_eq!(strand.between.len(), count, "{pieces} pieces");
        // The run begins where the names say that the points are.
        if pieces == 20 {
            let mut run = simulator(&own, precise(1e-6));
            advance(&mut run, 0.0);
            for (names, place) in strand.between.iter().zip(&points[1..]) {
                (0..3).for_each(|k| near(value(&run, &names[k]), place[k], 1e-9));
            }
        }
    }
    assert!(assembled(&Mechanism::new("nothing")).strands().is_empty());
}
