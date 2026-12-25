use super::*;
use crate::math::{length, unit};

/// Numbers from 0 to 1 from a generator of the kind xorshift.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        f64::from(u32::try_from(self.0 >> 40).unwrap()) / f64::from(1_u32 << 24)
    }
    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.roll()
    }
    fn vector(&mut self) -> Vector {
        [(); 3].map(|()| self.between(-1.0, 1.0))
    }
    fn shape(&mut self, kind: usize) -> Shape {
        let (radius, height) = (self.between(0.2, 1.0), self.between(0.2, 2.0));
        match kind {
            0 => Shape::Block { size: [(); 3].map(|()| self.between(0.3, 2.0)) },
            1 => Shape::Cylinder { radius, height },
            2 => Shape::Capsule { radius: 0.5 * radius, height },
            _ => Shape::Hull { corners: (0..10).map(|_| self.vector()).collect() },
        }
    }
}

/// The farthest a shape reaches in a direction, from its definition.
fn reach(shape: &Shape, way: &Vector) -> f64 {
    let across = way[0].hypot(way[1]);
    match shape {
        Shape::Block { size } => (0..3).map(|k| 0.5 * size[k] * way[k].abs()).sum(),
        Shape::Cylinder { radius, height } => radius * across + 0.5 * height * way[2].abs(),
        Shape::Capsule { radius, height } => radius + 0.5 * height * way[2].abs(),
        Shape::Hull { corners } => {
            corners.iter().map(|p| dot(p, way)).fold(f64::NEG_INFINITY, f64::max)
        }
        _ => unreachable!(),
    }
}

/// The gap from its definition: the largest over all directions, found by
/// trying many and then ever smaller changes of the best ones.
fn true_gap(a: &Shape, b: &Shape, seen: &Frame) -> f64 {
    let along = |way: &Vector| {
        let inner = times(&transposed(&seen.rotation), way).map(|x| -x);
        dot(way, &seen.position) - reach(a, way) - reach(b, &inner)
    };
    let ways = (0..3000).map(|k| {
        let z = 1.0 - (f64::from(k) + 0.5) / 1500.0;
        let (sin, cos) = (f64::from(k) * 2.399_963).sin_cos();
        [cos * (1.0 - z * z).sqrt(), sin * (1.0 - z * z).sqrt(), z]
    });
    let mut ways: Vec<(f64, Vector)> = ways.map(|way| (along(&way), way)).collect();
    ways.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut most = f64::NEG_INFINITY;
    for (mut gap, mut way) in ways.into_iter().take(12) {
        let mut step = 0.05;
        while step > 1e-9 {
            let frame = Frame::along(way);
            let mut found = false;
            for k in 0..24 {
                let (sin, cos) = (std::f64::consts::TAU * f64::from(k) / 24.0).sin_cos();
                let side = times(&frame, &[step * cos, step * sin, 1.0]);
                let side = unit(&side).unwrap();
                let new = along(&side);
                // Rounding alone would go on for ever.
                if new > gap + 1e-14 {
                    (gap, way, found) = (new, side, true);
                }
            }
            if !found {
                step *= 0.7;
            }
        }
        most = most.max(gap);
    }
    most
}

/// Every pair of kinds, by the numbers for [`Dice::shape`].
const PAIRS: [(usize, usize); 10] =
    [(0, 0), (0, 1), (0, 2), (0, 3), (1, 1), (1, 2), (1, 3), (2, 2), (2, 3), (3, 3)];

/// Moves the second solid along a direction until the gap has a size.
fn placed(pair: &Pair, turn: Frame, way: &Vector, wanted: f64) -> Frame {
    let (mut seen, mut far) = (turn, 3.0);
    for _ in 0..40 {
        seen.position = scale(way, &far);
        far -= pair.way(&seen, &mut |x| x).unwrap().gap - wanted;
    }
    seen
}

#[test]
fn gaps_agree_with_their_definition() {
    let mut dice = Dice(88_172_645_463_325_252);
    for (first, second) in PAIRS.into_iter().chain([(1, 0)]) {
        for _ in 0..12 {
            let (a, b) = (dice.shape(first), dice.shape(second));
            let pair = Pair::new(&a, &b).unwrap();
            let turn = Frame::identity().turned(dice.vector(), dice.between(0.0, 3.0));
            let seen = placed(&pair, turn, &unit(&dice.vector()).unwrap(), 0.0);
            let gap = pair.way(&seen, &mut |x| x).unwrap().gap;
            let real = true_gap(&a, &b, &seen);
            // The solids are 0.3 to 2 m large.
            assert!((gap - real).abs() < 1e-3, "{gap} is not {real}: {a:?} {b:?} {seen:?}");
        }
    }
}

/// The largest gap over all normals of sides and all directions at right
/// angles to an edge of each solid, of which one is always the best.
fn gap_of_all(pair: &Pair, [a, b]: [&Shape; 2], seen: &Frame) -> f64 {
    let [Body::Flat(one), Body::Flat(two)] = &pair.bodies else { unreachable!() };
    let normals = one.sides.iter().map(|side| side.normal);
    let others = two.sides.iter().map(|side| seen.direction(&side.normal));
    let mut ways: Vec<Vector> = normals.chain(others).collect();
    for along in one.directions() {
        let across = |own: &Vector| unit(&cross(&along, &seen.direction(own)));
        ways.extend(two.directions().iter().filter_map(across));
    }
    let gap = |way: &Vector| {
        let inner = times(&transposed(&seen.rotation), way).map(|x| -x);
        dot(way, &seen.position) - reach(a, way) - reach(b, &inner)
    };
    let both = ways.iter().flat_map(|way| [gap(way), gap(&way.map(|x| -x))]);
    both.fold(f64::NEG_INFINITY, f64::max)
}

#[test]
fn few_directions_are_enough_for_hulls() {
    let mut dice = Dice(521_288_629_521_288_629);
    for (first, second) in [(0, 0), (0, 3), (3, 3)] {
        for _ in 0..200 {
            let (a, b) = (dice.shape(first), dice.shape(second));
            let pair = Pair::new(&a, &b).unwrap();
            let turn = Frame::identity().turned(dice.vector(), dice.between(0.0, 3.0));
            let seen = placed(&pair, turn, &unit(&dice.vector()).unwrap(), 0.0);
            let gap = pair.way(&seen, &mut |x| x).unwrap().gap;
            let real = gap_of_all(&pair, [&a, &b], &seen);
            assert!((gap - real).abs() < 1e-12, "{gap} is not {real}");
        }
    }
}

/// The largest change of force and moment between steps of 0.5 um and
/// 0.5 urad, while two solids that overlap by 0.2 mm move.
fn largest_jump(pair: &Pair, seen: &Frame, turn: Vector, step: Vector) -> f64 {
    let contact = Contact::smooth();
    let (mut old, mut worst) = (None::<Act<f64>>, 0.0_f64);
    for k in 0..300 {
        let along = f64::from(k) * 5e-7;
        let position = add(&seen.position, &scale(&step, &along));
        let now = Frame { position, ..*seen }.turned(turn, along);
        let act = pair.act(&now, &Spatial::zero(), &contact, &mut |x| x);
        if let Some(old) = &old {
            let force = length(&sub(&act.load.linear, &old.load.linear));
            worst = worst.max(force + length(&sub(&act.load.angular, &old.load.angular)));
        }
        old = Some(act);
    }
    worst
}

/// A jump that depends on the state would make the solver stop there with
/// ever smaller steps.
#[test]
fn forces_do_not_jump() {
    let mut dice = Dice(362_436_069_362_436_069);
    for (first, second) in PAIRS {
        for k in 0..24 {
            let pair = Pair::new(&dice.shape(first), &dice.shape(second)).unwrap();
            let z = [0.0, 0.0, 1.0];
            let mut turn = Frame::identity().turned(z, dice.between(0.0, 3.0));
            let mut way = unit(&dice.vector()).unwrap();
            if k % 2 == 0 {
                // Almost level on each other, if they have level sides.
                turn = turn.turned(dice.vector(), dice.between(0.0, 3e-4));
                way = [dice.between(-0.1, 0.1), dice.between(-0.1, 0.1), 1.0];
            } else {
                turn = turn.turned(dice.vector(), dice.between(0.0, 3.0));
            }
            let seen = placed(&pair, turn, &way, -2e-4);
            let jump = largest_jump(&pair, &seen, dice.vector(), dice.vector());
            // The force is about 200 N, and 1 um changes it by 1 N.
            assert!(jump < 20.0, "{jump} N between {:?}, {seen:?}", pair.shapes);
        }
    }
}
