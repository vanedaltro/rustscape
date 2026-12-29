//! Moorings: matrices, tables, and lines that move, against closed forms and
//! against their own energy.
#![cfg(feature = "water")]

mod common;

use common::{advance, assembled, near, precise, simulator, text, value};
use rustscape_ir::{Expr, UnaryOp};
use rustscape_multibody::{
    Assembled, BodyId, Frame, Joint, Knot, MassProperties, Mechanism, Mooring, MooringLine,
    MooringTable, Rope, Waves,
};
use rustscape_solve::{Settings, Simulator};
use rustscape_waves::{Catenary, Holding, MooredLine, Sea, Wave};

const GROUND: BodyId = BodyId::GROUND;
const G: f64 = 9.80665;

fn rows(own: &rustscape_waves::Matrix) -> Vec<Vec<f64>> {
    (0..6).map(|i| own.row(i).to_vec()).collect()
}

/// A body that three lines pull down, and which water lifts.
fn moored() -> (Holding, [MooredLine; 3]) {
    let places = [([300.0, 20.0], 1.0), ([-140.0, 260.0], 2.0), ([-170.0, -250.0], 3.0)];
    let lines = places.map(|([x, y], more)| MooredLine {
        line: Catenary::new(312.0 + more, 900.0, 4e7),
        anchor: [x, y, -80.0],
        fairlead: [x / 50.0, y / 50.0, -4.0 + 0.2 * more],
    });
    (Holding::new(&lines, [0.0, 0.0, -1.0], 80.0).unwrap(), lines)
}

/// A run that has found its start.
fn begun(own: &Assembled, settings: Settings) -> Simulator {
    let mut run = simulator(own, settings);
    advance(&mut run, 0.0);
    run
}

fn kinetic(own: &Assembled, run: &Simulator) -> f64 {
    let state = common::state(own, run);
    let (moving, high) = own.energy(&state).unwrap();
    moving + high
}

#[test]
fn a_matrix_holds_a_body_and_gives_back_what_it_takes() {
    let (holding, _) = moored();
    let mut m = Mechanism::new("m");
    m.set_gravity([0.0; 3]);
    let body = m.body("float", MassProperties::cylinder(4e5, 5.0, 8.0));
    let start = Frame::from_angles([1.0, -0.8, -0.6], [0.2, -0.15, 0.3]);
    let start = [&start.position[..], &start.quaternion()[..]].concat();
    m.joint("free", GROUND, body, Joint::free().starting_at(&start));
    let frame = Frame::at([0.0, 0.0, -1.0]);
    let hold = Mooring::new(body, frame, rows(&holding.stiffness)).resting_at(frame);
    m.mooring("hold", hold);
    let own = assembled(&m);
    let mut run = begun(&own, precise(1e-9));
    let all = |run: &Simulator| kinetic(&own, run) + value(run, "hold.energy");
    let (first, mut least) = (all(&run), f64::INFINITY);
    assert!(first > 1e4);
    for k in 1..=60 {
        advance(&mut run, 0.5 * f64::from(k));
        near(all(&run), first, 1e-5 * first);
        near(value(&run, "hold.power"), 0.0, 0.0);
        least = least.min(value(&run, "hold.energy"));
    }
    assert!(least < 0.6 * first, "{least} {first}");
}

/// The force at a stated place and along stated axes.
#[test]
fn a_matrix_belongs_to_its_axes_of_rest() {
    let mut m = Mechanism::new("m");
    m.set_gravity([0.0; 3]);
    let body = m.body("float", MassProperties::sphere(10.0, 1.0));
    m.joint("free", GROUND, body, Joint::free().starting_at(&[2.0, 5.1, 0.3, 1.0, 0.0, 0.0, 0.0]));
    let mut stiffness = vec![vec![0.0; 6]; 6];
    (stiffness[0][0], stiffness[1][1], stiffness[2][2]) = (100.0, 7.0, 30.0);
    // Its axis x is the axis y of the ground.
    let rest = Frame::from_angles([2.0, 5.0, 0.0], [0.0, 0.0, std::f64::consts::FRAC_PI_2]);
    let axes = Frame::from_angles([0.0; 3], [0.0, 0.0, std::f64::consts::FRAC_PI_2]);
    let mut damping = vec![vec![0.0; 6]; 6];
    damping[0][0] = 20.0;
    let hold = Mooring::new(body, axes, stiffness).resting_at(rest).damped(damping);
    m.mooring("hold", hold.pulling([0.0, 4.0, 0.0], [0.0, 0.0, 8.0]));
    let own = assembled(&m);
    let mut state = own.start();
    state.velocities[1] = 0.25;
    let found = own.forward_dynamics(&state, &[0.0; 6]).unwrap();
    let inertia = 0.4 * 10.0;
    let wanted = [-0.4, (-10.0 - 5.0) / 10.0, -0.9, 0.0, 0.0, 8.0 / inertia];
    common::all_near(&found, &wanted, 1e-12);
}

#[test]
fn a_table_of_a_catenary_swings_like_the_catenary() {
    let line = Catenary::new(120.0, 300.0, 1e7);
    let steps = |first: f64, step: f64, count: u32| -> Vec<f64> {
        (0..count).map(|k| first + step * f64::from(k)).collect()
    };
    let (away, up) = (steps(70.0, 1.0, 40), steps(12.0, 2.0, 20));
    let [level, down] = line.table(&away, &up, true).unwrap();
    let mut m = Mechanism::new("m");
    let ball = m.body("ball", MassProperties::point(1000.0, [0.0; 3]));
    m.joint("free", GROUND, ball, Joint::shifts().starting_at(&[100.0, 0.0, -10.0]));
    // It is lifted by twice its weight, and drawn back by the line.
    let lift = Mooring::new(ball, Frame::identity(), vec![vec![0.0; 6]; 6]);
    m.mooring("lift", lift.pulling([1500.0, 1000.0, 2.0 * 1000.0 * G], [0.0; 3]));
    let table = MooringTable::new((ball, [0.0; 3]), [0.0, 0.0, -50.0], &away, &level);
    m.mooring_table("line", table.over_heights(&up, &down));
    let own = assembled(&m);
    let mut run = begun(&own, precise(1e-9));
    let all = |run: &Simulator| {
        kinetic(&own, run) + value(run, "line.energy") + value(run, "lift.energy")
    };
    let first = all(&run);
    // The same without a table, by the method of Runge and Kutta.
    let force = |[x, y, z]: [f64; 3]| {
        let far = x.hypot(y);
        let own = line.hang(far, z + 50.0, true).unwrap();
        [
            (1500.0 - own.horizontal * x / far) / 1000.0,
            (1000.0 - own.horizontal * y / far) / 1000.0,
            G - own.vertical / 1000.0,
        ]
    };
    let (mut p, mut v) = ([100.0, 0.0, -10.0], [0.0; 3]);
    let on = |a: [f64; 3], b: [f64; 3], h: f64| std::array::from_fn(|k| a[k] + h * b[k]);
    let h = 0.02;
    let mut size: f64 = 0.0;
    for k in 1..=500_u32 {
        let (v1, a1) = (v, force(p));
        let (v2, a2) = (on(v, a1, h / 2.0), force(on(p, v1, h / 2.0)));
        let (v3, a3) = (on(v, a2, h / 2.0), force(on(p, v2, h / 2.0)));
        let (v4, a4) = (on(v, a3, h), force(on(p, v3, h)));
        let mean = |a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]| -> [f64; 3] {
            std::array::from_fn(|k| (a[k] + 2.0 * b[k] + 2.0 * c[k] + d[k]) / 6.0)
        };
        (p, v) = (on(p, mean(v1, v2, v3, v4), h), on(v, mean(a1, a2, a3, a4), h));
        assert!(
            (71.0..108.0).contains(&p[0].hypot(p[1])) && (-37.0..-1.0).contains(&p[2]),
            "{p:?}"
        );
        if k % 50 == 0 {
            advance(&mut run, h * f64::from(k));
            for (axis, own) in ["q1", "q2", "q3"].iter().zip(p) {
                near(value(&run, &format!("free.{axis}")), own, 0.03);
            }
            near(all(&run), first, 1e-3 * value(&run, "line.energy").abs().max(1e4));
            size = size.max((p[2] + 10.0).abs());
        }
    }
    assert!(size > 1.0, "{size}");
}

/// A line between an anchor and a body that is held.
fn strung(line: MooringLine) -> Assembled {
    let mut m = Mechanism::new("m");
    let ball = m.body("unused", MassProperties::sphere(1.0, 1.0));
    m.joint("hold", GROUND, ball, Joint::free());
    m.mooring_line("line", line);
    assembled(&m)
}

/// The scenario of the specification: the tension at both ends is that of the
/// elastic catenary within one percent. On a hard seabed, more pieces are closer.
#[test]
fn a_line_at_rest_is_a_catenary() {
    let rope = Rope { added: [0.5, 1.0], ..Rope::new(113.35, 0.12, 7.5e8) };
    let weight = (113.35 - 1025.0 * std::f64::consts::FRAC_PI_4 * 0.12 * 0.12) * G;
    // A loose line is bent more, and needs shorter pieces: with 20 the second one is
    // wrong by 3.4 percent.
    for (length, away, depth, pieces) in
        [(835.35, 796.7, 186.0, 20), (300.0, 250.0, 100.0, 40), (260.0, 238.0, 100.0, 20)]
    {
        let known = Catenary::new(length, weight, 7.5e8).hang(away, depth - 14.0, true).unwrap();
        let wanted = [known.anchor_tension(), known.tension()];
        let error = |run: &Simulator| {
            let names = ["line.tension1", "line.tension2"];
            let off = names.iter().zip(wanted).map(|(name, own)| value(run, name) / own - 1.0);
            off.fold(0.0, |most: f64, own| most.max(own.abs()))
        };
        let line = |pieces: usize| {
            MooringLine::new((GROUND, [away, 0.0, -depth]), (GROUND, [0.0, 0.0, -14.0]))
                .section(length, rope)
                .in_pieces(pieces)
                .on_seabed(depth)
        };
        let mut run = begun(&strung(line(pieces)), precise(1e-6));
        assert!(error(&run) < 0.01, "{} {known:?}", error(&run));
        // It stays there.
        let first = value(&run, "line.z7");
        advance(&mut run, 20.0);
        near(value(&run, "line.z7"), first, 1e-3);
        assert!(error(&run) < 0.01, "{} {known:?}", error(&run));

        let errors = [1, 4].map(|more| {
            let line = line(more * pieces).with_ground(1e7, 10.0, 0.0);
            error(&begun(&strung(line), precise(1e-6)))
        });
        assert!(errors[1] < 0.35 * errors[0] || errors[0] < 1e-3, "{errors:?}");
        assert!(errors[1] < 1e-3, "{errors:?}");
    }
}

/// Small swings of a chain that hangs from one end, as a sum of its motions with
/// the shapes `J0(j sqrt(s/l))` and the frequencies `j sqrt(g/l)/2`, where `j` are
/// the zeros of `J0` and `s` is counted from the free end. D. Bernoulli found them
/// in 1732.
#[test]
fn a_hanging_chain_swings_as_bernoulli_found() {
    let length = 10.0;
    let zeros = [
        2.404_825_557_695_773,
        5.520_078_110_286_311,
        8.653_727_912_911_013,
        11.791_534_439_014_281,
        14.930_917_708_487_785,
    ];
    let run_with = |pieces: usize| {
        let mut m = Mechanism::new("m");
        let tip = m.knot("tip", Knot::new(1e-4).starting_at([0.2, 0.0, -9.995]).in_water(0.0));
        let rope = Rope::new(2.0, 0.02, 1e6);
        let line = MooringLine::new((GROUND, [0.0; 3]), (tip, [0.0; 3]));
        m.mooring_line(
            "line",
            line.section(length, rope).in_pieces(pieces).in_water(0.0).with_energy(),
        );
        let own = assembled(&m);
        let shape = own.line_start("line");
        let count = shape.len() - 1;
        // The part of each motion in the shape at the start.
        let parts = zeros.map(|zero| {
            let steps = 4000;
            let sum: f64 = (0..steps)
                .map(|k| {
                    let part = (f64::from(k) + 0.5) / f64::from(steps);
                    let place = (1.0 - part) * common_float(count);
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "small"
                    )]
                    let cell = (place as usize).min(count - 1);
                    let rest = place - common_float(cell);
                    let x = shape[cell][0] * (1.0 - rest) + shape[cell + 1][0] * rest;
                    x * libm::j0(zero * part.sqrt())
                })
                .sum();
            sum / f64::from(steps) / libm::j1(zero).powi(2)
        });
        let mut run = begun(&own, precise(1e-6));
        let all = |run: &Simulator| kinetic(&own, run) + value(run, "line.energy");
        let first = all(&run);
        let (mut worst, mut size) = (0.0_f64, 0.0_f64);
        for k in 1..=40 {
            let time = 0.25 * f64::from(k);
            advance(&mut run, time);
            // In the middle, where few fast motions count.
            let known: f64 = zeros
                .iter()
                .zip(parts)
                .map(|(zero, part)| {
                    let shape = libm::j0(zero * 0.5_f64.sqrt());
                    part * shape * (0.5 * zero * (G / length).sqrt() * time).cos()
                })
                .sum();
            worst = worst.max((value(&run, &format!("line.x{}", pieces / 2)) - known).abs());
            size = size.max(known.abs());
            // The swing itself has about 0.4 J.
            near(all(&run), first, 1e-3);
        }
        (worst, size)
    };
    let ((coarse, _), (fine, size)) = (run_with(10), run_with(30));
    assert!(fine < 0.15 * size && fine < 0.4 * coarse, "{fine} {coarse} {size}");
}

fn common_float(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap())
}

/// Two lines from anchors meet at a ring from which a third one goes up to a body,
/// with a float on one of them and a weight on another. All is at rest at the
/// start, also in a current.
#[test]
fn lines_with_knots_weights_and_floats_start_at_rest() {
    for current in [0.0, 0.8] {
        let mut m = Mechanism::new("m");
        let ring = m.knot("ring", Knot::new(200.0));
        let rope = Rope::new(30.0, 0.09, 2e7);
        let first = MooringLine::new((GROUND, [90.0, 30.0, -40.0]), (ring, [0.0; 3]));
        m.mooring_line(
            "one",
            first.section(50.0, rope).carrying(50.0, 0.4, 1.0).section(30.0, rope),
        );
        let second = MooringLine::new((GROUND, [90.0, -40.0, -40.0]), (ring, [0.0; 3]));
        m.mooring_line("two", second.section(75.0, rope));
        let third = MooringLine::new((ring, [0.0; 3]), (GROUND, [0.0, 0.0, -1.0]));
        m.mooring_line(
            "up",
            third.section(20.0, rope).carrying(400.0, 0.05, 0.5).section(18.0, rope),
        );
        m.waves("sea", Waves::new(&Sea::of(vec![], 40.0, G)).with_current([0.0, current, 0.0]));
        let own = assembled(&m);
        assert!(own.warnings().is_empty(), "{}", text(own.warnings()));
        let mut run = begun(&own, precise(1e-6));
        let names =
            ["ring_joint.q1", "ring_joint.q2", "ring_joint.q3", "one.z5", "up.x8", "two.y9"];
        let start = names.map(|name| value(&run, name));
        advance(&mut run, 30.0);
        for (name, start) in names.iter().zip(start) {
            near(value(&run, name), start, 0.02);
        }
    }
}

/// What a line has lost is what is missing of its energy: by drag, by its own
/// damping, and on the seabed.
#[test]
fn a_falling_line_loses_what_it_says() {
    let mut m = Mechanism::new("m");
    let ball =
        m.knot("ball", Knot::new(300.0).with_volume(0.1, 0.3).starting_at([30.0, 0.0, -8.0]));
    let chain = Rope { added: [0.3, 1.0], ..Rope::new(20.0, 0.06, 5e7) };
    let line = MooringLine::new((GROUND, [0.0, 0.0, -30.0]), (ball, [0.0; 3]));
    let line = line
        .section(60.0, chain)
        .in_pieces(15)
        .on_seabed(30.0)
        .with_ground(1e5, 10.0, 0.4)
        .with_energy();
    m.mooring_line("line", line);
    let own = assembled(&m);
    let mut run = begun(&own, precise(1e-8));
    let all = |run: &Simulator| {
        kinetic(&own, run) + value(run, "line.energy") + value(run, "ball_water.energy")
    };
    let first = all(&run);
    let power = |run: &Simulator| value(run, "line.power") + value(run, "ball_water.power");
    let (h, mut lost, mut before) = (0.0005, 0.0, power(&run));
    for k in 1..=12_000_u32 {
        advance(&mut run, h * f64::from(k));
        let now = power(&run);
        // It never gives anything out in still water, but for the turning mass.
        lost += 0.5 * h * (before + now);
        before = now;
    }
    let missing = first - all(&run);
    assert!(missing > 3e3);
    near(lost, missing, 2e-3 * missing);
}

/// A line whose upper end is moved, against a run of `MoorDyn` 2.7.2 of the project
/// `FloatingArrayDesign/MoorDyn` with its own method of Runge and Kutta and steps of
/// 0.5 ms. Steps of 1 ms give the same digits but for the last one. The line is
/// one of OC3-Hywind, with 20 pieces in both programs. The numbers are the tensions
/// at the anchor and at the moved end in kN, and the places of the masses 12 and 17.
#[test]
fn a_moved_line_does_what_it_does_in_moordyn() {
    let known = [
        (0.0, [735.8, 900.8], [320.908, 0.000, -244.366], [118.230, 0.000, -144.913]),
        (10.0, [13.4, 220.3], [323.302, 1.180, -233.358], [117.032, 3.731, -142.276]),
        (20.0, [660.2, 818.1], [322.390, 0.641, -229.160], [115.558, 0.601, -138.524]),
        (30.0, [1609.7, 1746.7], [320.759, 2.371, -230.301], [115.146, 3.363, -135.556]),
        (40.0, [1992.6, 2178.0], [319.632, 1.436, -235.745], [115.278, 2.550, -137.988]),
        (50.0, [1429.4, 1585.0], [320.301, 2.613, -239.038], [116.359, 2.630, -141.411]),
        (60.0, [680.3, 861.2], [321.823, 1.342, -237.605], [117.431, 3.714, -142.019]),
    ];
    let mut m = Mechanism::new("m");
    let end = m.body("end", MassProperties::point(1.0, [0.0; 3]));
    let joint = m.joint("end_joint", GROUND, end, Joint::shifts());
    let w = std::f64::consts::TAU / 12.0;
    for (axis, (rest, size, w)) in
        [(5.2, -4.0, w), (0.0, 3.0, 0.7 * w), (-70.0, 2.0, 1.3 * w)].into_iter().enumerate()
    {
        let turn = (Expr::time() * Expr::quantity(w, "rad/s")).apply(UnaryOp::Cos);
        let way = Expr::quantity(size, "m") * (Expr::from(1.0) - turn);
        m.drive(joint, axis, Expr::quantity(rest, "m") + way);
    }
    let rope = Rope { drag: [0.1, 1.6], ..Rope::new(77.7066, 0.09, 384.243e6) };
    let line = MooringLine::new((GROUND, [853.87, 0.0, -320.0]), (end, [0.0; 3]));
    m.mooring_line("line", line.section(902.2, rope).on_seabed(320.0).with_ground(3e6, 10.0, 0.0));
    let mut run = begun(&assembled(&m), precise(1e-5));
    let mut worst = [0.0_f64; 2];
    for (time, tensions, middle, upper) in known {
        advance(&mut run, time);
        let places = [(12, middle), (17, upper)].into_iter().flat_map(|(k, place)| {
            ["x", "y", "z"]
                .into_iter()
                .zip(place)
                .map(move |(axis, x)| (format!("line.{axis}{k}"), x))
        });
        for (name, known) in places {
            worst[0] = worst[0].max((value(&run, &name) - known).abs());
        }
        for (name, known) in ["line.tension1", "line.tension2"].iter().zip(tensions) {
            worst[1] = worst[1].max((value(&run, name) / 1e3 - known).abs());
        }
    }
    assert!(worst[0] < 0.05 && worst[1] < 40.0, "{worst:?}");
}

type Change<'c> = &'c dyn Fn(&mut Mechanism);

#[test]
fn mistakes_are_told() {
    let rope = Rope::new(20.0, 0.05, 1e7);
    let line = || MooringLine::new((GROUND, [30.0, 0.0, -20.0]), (GROUND, [0.0; 3]));
    let wrong = |change: Change| {
        let mut m = Mechanism::new("m");
        let ball = m.body("ball", MassProperties::sphere(10.0, 1.0));
        m.joint("free", GROUND, ball, Joint::free());
        change(&mut m);
        text(&m.assemble().unwrap_err())
    };
    let body = BodyId::GROUND;
    let cases: [(Change, &str); 11] = [
        (&|m| m.mooring_line("a", line()), "needs a section"),
        (&|m| m.mooring_line("a", line().section(-1.0, rope)), "above zero"),
        (
            &|m| m.mooring_line("a", line().section(40.0, rope).carrying(1.0, 0.0, 0.0)),
            "last section",
        ),
        (&|m| m.mooring_line("a", line().section(40.0, rope).in_pieces(501)), "more than 500"),
        (&|m| m.mooring_line("a", line().section(40.0, rope).on_seabed(15.0)), "below the seabed"),
        (
            &|m| {
                m.waves("sea", Waves::new(&Sea::of(vec![], 25.0, G)));
                m.mooring_line("a", line().section(40.0, rope).on_seabed(30.0));
            },
            "but the water is 25 m deep",
        ),
        (
            &|m| {
                m.knot("k", Knot::new(0.0));
            },
            "mass above zero",
        ),
        (
            &|m| {
                let ball = m.find_body("ball").unwrap();
                m.mooring_table(
                    "t",
                    MooringTable::new((ball, [0.0; 3]), [0.0; 3], &[2.0, 1.0], &[0.0, 1.0]),
                );
            },
            "rise from one",
        ),
        (
            &|m| {
                let table = vec![vec![0.0; 6]; 6];
                m.mooring("h", Mooring::new(body, Frame::identity(), table));
            },
            "not for the ground",
        ),
        (
            &|m| {
                let mut table = vec![vec![0.0; 6]; 6];
                table[0][4] = 3.0;
                let ball = m.find_body("ball").unwrap();
                m.mooring("h", Mooring::new(ball, Frame::identity(), table));
            },
            "not symmetric",
        ),
        (
            &|m| {
                let mut table = vec![vec![0.0; 6]; 6];
                table[0][0] = -3.0;
                let ball = m.find_body("ball").unwrap();
                m.mooring(
                    "h",
                    Mooring::new(ball, Frame::identity(), vec![vec![0.0; 6]; 6]).damped(table),
                );
            },
            "gives out energy",
        ),
    ];
    for (change, wanted) in cases {
        let found = wrong(change);
        assert!(found.contains(wanted), "{wanted}: {found}");
    }
}

/// A line in waves and a current, twice with other tolerances.
#[test]
fn a_line_in_waves_gives_the_same_for_other_tolerances() {
    let wave = Wave { frequency: 0.8, amplitude: 1.5, phase: 0.4, direction: 0.5 };
    let sea = Sea::of(vec![wave], 60.0, G);
    let end = |tolerance: f64| {
        let mut m = Mechanism::new("m");
        let ball = m.knot("buoy", Knot::new(2000.0).with_volume(6.0, 3.0));
        let line = MooringLine::new((GROUND, [40.0, 0.0, -60.0]), (ball, [0.0; 3]));
        m.mooring_line("line", line.section(75.0, Rope::new(15.0, 0.08, 2e7)));
        m.waves("sea", Waves::new(&sea).with_current([0.3, 0.0, 0.0]));
        let mut run = begun(&assembled(&m), precise(tolerance));
        advance(&mut run, 20.0);
        ["line.tension1", "line.tension2", "buoy_joint.q3", "line.x10"]
            .map(|name| value(&run, name))
    };
    let (rough, fine) = (end(1e-5), end(1e-8));
    for (rough, fine) in rough.into_iter().zip(fine) {
        near(rough, fine, 2e-3 * fine.abs());
    }
}
