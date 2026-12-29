//! Lines at rest against closed forms, a published platform, and themselves.

use rustscape_waves::{Catenary, Holding, MooredLine};

fn near(own: f64, known: f64, part: f64) {
    assert!((own - known).abs() <= part * known.abs(), "{own} is not {known}");
}

/// The three lines of the floating wind turbine OC3-Hywind.
fn hywind() -> [MooredLine; 3] {
    [0.0_f64, 120.0, 240.0].map(|degrees| {
        let (sine, cosine) = degrees.to_radians().sin_cos();
        MooredLine {
            line: Catenary::new(902.2, 698.094, 384.243e6),
            anchor: [853.87 * cosine, 853.87 * sine, -320.0],
            fairlead: [5.2 * cosine, 5.2 * sine, -70.0],
        }
    })
}

/// J. Jonkman, *Definition of the Floating System for Phase IV of OC3*,
/// NREL/TP-500-47535 (2010), equations (5-2) and (5-3), with four digits.
#[test]
fn three_lines_hold_a_platform_as_published() {
    let own = Holding::new(&hywind(), [0.0; 3], 320.0).unwrap();
    let k = &own.stiffness;
    for (row, column, known) in [
        (0, 0, 41_180.0),
        (1, 1, 41_180.0),
        (2, 2, 11_940.0),
        (3, 3, 311.1e6),
        (4, 4, 311.1e6),
        (5, 5, 11.56e6),
        (0, 4, -2.821e6),
        (1, 3, 2.821e6),
        (4, 0, -2.816e6),
    ] {
        // They come from differences of a finite size, so both sides differ.
        near(k[(row, column)], known, 2e-3);
    }
    near(own.force[2], -1.607e6, 1e-3);
    let [x, y, _] = own.force;
    for x in [x, y].into_iter().chain(own.moment) {
        assert!(x.abs() < 1e-3, "{own:?}");
    }
}

#[test]
fn a_line_leaves_the_seabed_where_it_was_published() {
    let line = hywind()[0].line;
    assert!(line.hang(858.0, 250.0, true).unwrap().lying > 0.0);
    assert_eq!(line.hang(859.0, 250.0, true).unwrap().lying, 0.0);
}

/// The forces between both ends and the weight are those of a chain that does not
/// stretch: H. M. Irvine's `sinh(w l/2 H)` for level ends, and for others
/// `sqrt(s^2 - h^2) = (2 H/w) sinh(w l/2 H)`.
#[test]
fn a_stiff_line_is_the_classical_catenary() {
    let (length, weight) = (120.0, 300.0);
    let line = Catenary::new(length, weight, 1e14);
    for (away, up) in [(100.0, 0.0), (60.0, 0.0), (90.0, 50.0), (30.0, -100.0), (1.0, 20.0)] {
        let own = line.hang(away, up, false).unwrap();
        let double = 2.0 * own.horizontal / weight;
        let whole = f64::sqrt(length * length - up * up);
        near(double * f64::sinh(away / double), whole, 1e-9);
        // The tension differs between two points by the weight of their heights.
        let below = own.anchor_tension();
        assert!((own.tension() - below - weight * up).abs() < 1e-6 * own.tension(), "{own:?}");
    }
}

/// Every equation is that of a balance of forces on a short piece.
#[test]
fn the_shape_has_the_forces_of_the_line() {
    for (away, up, on_seabed, weight) in [
        (848.67, 250.0, true, 698.094),
        (600.0, 250.0, true, 698.094),
        (880.0, 250.0, true, 698.094),
        (700.0, -100.0, false, 698.094),
        (400.0, 100.0, false, -200.0),
        (950.0, 10.0, false, 1.0),
    ] {
        let line = Catenary::new(902.2, weight, 384.243e6);
        let own = line.hang(away, up, on_seabed).unwrap();
        let end = own.at(902.2);
        assert!((end[0] - away).abs() < 1e-6 && (end[1] - up).abs() < 1e-6, "{end:?} {own:?}");
        assert!(own.at(0.0)[0].abs() < 1e-12 && own.at(0.0)[1].abs() < 1e-12);
        for part in [0.3, 0.7, 0.95] {
            let along = 902.2 * part;
            if own.lying > 0.0 && along - 0.1 < own.lying {
                continue;
            }
            let [a, b] = [-0.05, 0.05].map(|h| own.at(along + h));
            let (x, z) = ((b[0] - a[0]) / 0.1, (b[1] - a[1]) / 0.1);
            // What hangs below this point.
            let upright = own.vertical - weight * (902.2 - along);
            let tension = own.horizontal.hypot(upright);
            near(x.hypot(z), 1.0 + tension / 384.243e6, 1e-7);
            assert!((z * own.horizontal - x * upright).abs() < 1e-6 * tension, "{part} {own:?}");
        }
    }
}

#[test]
fn growths_are_differences_of_forces() {
    let line = Catenary::new(902.2, 698.094, 384.243e6);
    let cases = [
        (line, 848.67, 250.0, true),
        (line.rubbing(0.5), 848.67, 250.0, true),
        (line.rubbing(1.0), 700.0, 250.0, true),
        (line, 880.0, 250.0, true),
        (line, 300.0, 250.0, true),
        (line, 500.0, -400.0, false),
        (Catenary::new(902.2, -300.0, 1e8), 700.0, 300.0, false),
        (Catenary::new(100.0, 0.0, 1e6), 90.0, 60.0, false),
    ];
    for (line, away, up, on_seabed) in cases {
        let own = line.hang(away, up, on_seabed).unwrap();
        let h = 1e-3;
        for (column, (dx, dz)) in [(h, 0.0), (0.0, h)].into_iter().enumerate() {
            let [more, less] = [1.0, -1.0].map(|by| {
                let own = line.hang(away + by * dx, up + by * dz, on_seabed).unwrap();
                [own.horizontal, own.vertical]
            });
            for row in 0..2 {
                let slope = (more[row] - less[row]) / (2.0 * h);
                let known = own.growth[row][column];
                assert!(
                    (slope - known).abs() < 1e-5 * known.abs() + 1e-2,
                    "{slope} {known} {own:?}"
                );
            }
        }
    }
}

/// With friction, the tension on the seabed falls towards the anchor, and the shape
/// still ends at the point that was asked for.
#[test]
fn the_shape_ends_at_its_point_with_friction() {
    // A soft line, so that its stretching counts.
    for (friction, away) in [(0.3, 950.0), (1.0, 800.0), (1.0, 700.0)] {
        let line = Catenary::new(902.2, 698.094, 5e6).rubbing(friction);
        let own = line.hang(away, 250.0, true).unwrap();
        assert!(own.lying > 100.0, "{own:?}");
        let end = own.at(902.2);
        assert!((end[0] - away).abs() < 1e-6 && (end[1] - 250.0).abs() < 1e-6, "{end:?} {own:?}");
        // At the anchor it is stretched by the tension there.
        near(own.at(0.1)[0], 0.1 * (1.0 + own.anchor_tension() / 5e6), 1e-5);
    }
}

/// A line that is drawn out along the seabed, and one that ends a little above it.
#[test]
fn a_line_along_the_seabed_has_finite_forces() {
    let line = Catenary::new(100.0, 50.0, 1e7);
    for up in [0.0, 1e-9, 1e-3] {
        for away in [0.0, 50.0, 99.9, 100.0, 100.5] {
            let own = line.hang(away, up, true).unwrap();
            let numbers = own.growth.iter().flatten().chain([&own.horizontal, &own.vertical]);
            assert!(numbers.into_iter().all(|x| x.is_finite()), "{away} {up} {own:?}");
            let wanted = 1e7 * (away / 100.0 - 1.0).max(0.0);
            assert!((own.horizontal - wanted).abs() < 60.0, "{away} {up} {own:?}");
        }
    }
}

#[test]
fn loose_and_light_lines_have_limits() {
    // It hangs straight down, and the rest lies on the seabed.
    let line = Catenary::new(100.0, 50.0, 1e7);
    let own = line.hang(20.0, 30.0, true).unwrap();
    assert_eq!(own.horizontal, 0.0);
    near(own.vertical, 1500.0, 1e-3);
    near(own.lying, 70.0, 1e-3);
    // Both halves beside each other.
    let own = line.hang(0.0, 0.0, false).unwrap();
    near(own.vertical, 2500.0, 1e-6);
    assert!(own.horizontal < 1.0);
    // Without weight there is no tension until it is straight.
    let light = Catenary::new(100.0, 0.0, 1e6);
    assert_eq!(light.hang(50.0, 50.0, false).unwrap().tension(), 0.0);
    near(light.hang(60.0, 88.0, false).unwrap().tension(), 1e6 * (0.6_f64.hypot(0.88) - 1.0), 1e-9);
    // Far longer than the line, and almost at the point of the anchor.
    let own = line.hang(200.0, 0.0, false).unwrap();
    near(own.horizontal, 1e7, 1e-2);
    for bad in
        [line.hang(-1.0, 0.0, false), line.hang(1.0, -1.0, true), line.hang(f64::NAN, 0.0, false)]
    {
        assert!(bad.is_err());
    }
    assert!(Catenary::new(0.0, 1.0, 1.0).hang(1.0, 1.0, false).is_err());
}

/// Matrices for a body that has turned and moved, against the forces of the lines
/// after a small motion.
#[test]
fn a_matrix_is_the_change_of_the_forces() {
    let depth = 60.0;
    let lines = [[200.0, 30.0, -60.0], [-150.0, 80.0, -60.0], [-90.0, -170.0, -40.0]];
    let ends = [[5.0, 1.0, -3.0], [-4.0, 3.0, 2.0], [1.0, -6.0, -8.0]];
    let lines = std::array::from_fn::<_, 3, _>(|k| MooredLine {
        line: Catenary::new(230.0 - 20.0 * f64::from(u8::try_from(k).unwrap()), 400.0, 5e7),
        anchor: lines[k],
        fairlead: ends[k],
    });
    let rest = [1.0, 2.0, -4.0];
    let own = Holding::new(&lines, rest, depth).unwrap();
    let after = |motion: [f64; 6], h: f64| {
        let moved = lines.map(|own| {
            let arm: [f64; 3] = std::array::from_fn(|k| own.fairlead[k] - rest[k]);
            let turn = [motion[3], motion[4], motion[5]];
            let cross = |a: [f64; 3], b: [f64; 3]| {
                [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
            };
            let (first, second) = (cross(turn, arm), cross(turn, cross(turn, arm)));
            let fairlead = std::array::from_fn(|k| {
                own.fairlead[k] + h * (motion[k] + first[k]) + 0.5 * h * h * second[k]
            });
            MooredLine { fairlead, ..own }
        });
        let at = std::array::from_fn(|k| rest[k] + h * motion[k]);
        let own = Holding::new(&moved, at, depth).unwrap();
        [own.force, own.moment].concat()
    };
    // The moment is that along fixed axes. Its slope has a part of the moment at
    // rest that no energy has, which a symmetric matrix shares between both sides.
    for column in 0..6 {
        let mut motion = [0.0; 6];
        motion[column] = 1.0;
        let h = 1e-4;
        let (more, less) = (after(motion, h), after(motion, -h));
        for row in 0..6 {
            let mut slope = -(more[row] - less[row]) / (2.0 * h);
            if row >= 3 && column >= 3 && row != column {
                let mut other = [0.0; 6];
                other[row] = 1.0;
                let (more, less) = (after(other, h), after(other, -h));
                slope = 0.5 * (slope - (more[column] - less[column]) / (2.0 * h));
            }
            let known = own.stiffness[(row, column)];
            assert!(
                (slope - known).abs() < 1e-5 * own.stiffness[(row, row)].abs().max(1e4),
                "{row} {column}: {slope} {known}"
            );
            near(own.stiffness[(column, row)], known, 1e-9);
        }
    }
}
