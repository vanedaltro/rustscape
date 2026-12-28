//! Waves, currents and drag on bodies, against closed forms and against the
//! answer of linear equations for one frequency.
#![allow(clippy::many_single_char_names, clippy::needless_range_loop)]

mod common;

use std::f64::consts::PI;

use common::{advance, all_near, assembled, near, precise, simulator, text, value};
use rustscape_ir::{Expr, UnaryOp};
use rustscape_multibody::{
    AddedMass, BodyId, Buoyancy, Drag, Frame, Joint, MassProperties, Mechanism, Memory, Morison,
    Shape, Waves,
};
use rustscape_waves::{Harmonic, Sea, Wave, wave_number};

const G: f64 = 9.80665;
const GROUND: BodyId = BodyId::GROUND;
const UP: [f64; 3] = [0.0, 0.0, 1.0];
const AHEAD: [f64; 3] = [1.0, 0.0, 0.0];

type Rows = Vec<Vec<f64>>;

fn entries(size: usize, list: &[(usize, usize, f64)]) -> Rows {
    let mut m = vec![vec![0.0; size]; size];
    for (i, k, x) in list {
        (m[i - 1][k - 1], m[k - 1][i - 1]) = (*x, *x);
    }
    m
}

/// The solution of linear equations by elimination.
fn solved(mut m: Rows, mut right: Vec<f64>) -> Vec<f64> {
    let size = right.len();
    for k in 0..size {
        let best = (k..size).max_by(|a, b| m[*a][k].abs().total_cmp(&m[*b][k].abs())).unwrap();
        m.swap(k, best);
        right.swap(k, best);
        for i in 0..size {
            if i != k {
                let factor = m[i][k] / m[k][k];
                let row = m[k].clone();
                m[i].iter_mut().zip(&row).for_each(|(x, y)| *x -= factor * y);
                right[i] -= factor * right[k];
            }
        }
    }
    (0..size).map(|k| right[k] / m[k][k]).collect()
}

/// Two bodies whose twelve motions all act on each other through the water.
struct Pair {
    mass: Rows,
    added: Rows,
    stiffness: Rows,
    a: Rows,
    b: Rows,
    d: Rows,
}

impl Pair {
    fn new() -> Self {
        // Numbers without a pattern, but smaller than the diagonal.
        let mixed = |i: usize, k: usize, seed: f64| {
            let (low, high) = (common_float(i.min(k)), common_float(i.max(k)));
            (seed + 3.7 * low + 1.3 * high * high).sin()
        };
        let square = |size: usize, diagonal: f64, beside: f64, seed: f64| -> Rows {
            let one = |i: usize, k: usize| {
                if i == k { diagonal } else { beside * mixed(i, k, seed) }
            };
            (0..size).map(|i| (0..size).map(|k| one(i, k)).collect()).collect()
        };
        let mut stiffness = square(12, 40.0, 2.0, 0.3);
        for i in 0..12 {
            for k in 0..12 {
                // Buoyancy acts on one body at a time.
                if i / 6 != k / 6 {
                    stiffness[i][k] = 0.0;
                }
            }
        }
        // `A + A'` is a diagonal without a positive number.
        let mut a = square(4, -0.8, 1.5, 0.9);
        for i in 0..4 {
            for k in 0..i {
                a[i][k] = -a[k][i];
            }
        }
        let row = |i: usize| (0..12).map(|k| 1.5 * mixed(i, k + 4, 2.1)).collect();
        let mass = (0..12).map(|i| (0..12).map(|k| if i == k { 5.0 } else { 0.0 }).collect());
        Self {
            mass: mass.collect(),
            added: square(12, 4.0, 0.3, 1.7),
            stiffness,
            a,
            b: (0..4).map(row).collect(),
            d: square(12, 3.0, 0.2, 0.5),
        }
    }

    /// The mechanism, which starts as far from rest as `start` says.
    fn mechanism(&self, start: &[f64], waves: Option<Waves>) -> Mechanism {
        let mut m = Mechanism::new("pair");
        let own = MassProperties::principal(5.0, [5.0; 3]);
        let bodies = [m.body("one", own), m.body("two", own)];
        let places = [[0.0, 0.0, -1.0], [9.0, 4.0, -3.0]];
        for (k, (name, body)) in ["a", "b"].into_iter().zip(bodies).enumerate() {
            let [x, y, z, roll, pitch, yaw] = std::array::from_fn(|i| start[6 * k + i]);
            let place = std::array::from_fn(|i| places[k][i] + [x, y, z][i]);
            let mut list = place.to_vec();
            list.extend(Frame::from_angles(place, [roll, pitch, yaw]).quaternion());
            m.joint(name, GROUND, body, Joint::free().starting_at(&list));
            let part = self.stiffness[6 * k..6 * k + 6].iter();
            let part = part.map(|row| row[6 * k..6 * k + 6].to_vec()).collect();
            let float = Buoyancy::new(body, Frame::identity(), part).lifting(5.0 * G);
            m.buoyancy(&format!("lift_{name}"), float.resting_at(Frame::at(places[k])));
        }
        let seats = bodies.map(|body| (body, Frame::identity()));
        m.added_mass("water", AddedMass::new(&seats, self.added.clone()));
        let turned = (0..12).map(|i| self.b.iter().map(|row| row[i]).collect()).collect();
        let [a, b, d] = [&self.a, &self.b, &self.d].map(Clone::clone);
        m.memory("wake", Memory::new(&seats, a, b, turned, d));
        if let Some(waves) = waves {
            m.waves("sea", waves);
        }
        m
    }

    /// Real and imaginary parts of the motions for forces with a frequency:
    /// `(-w^2 (M + A) + i w (D + B' (i w - a)^-1 B) + K) x = f`.
    fn answer(&self, w: f64, forces: &[[f64; 2]]) -> Vec<[f64; 2]> {
        // Unknown are the motions and the states, first all real parts.
        let size = 16;
        let mut m = vec![vec![0.0; 2 * size]; 2 * size];
        let mut put = |i: usize, k: usize, [re, im]: [f64; 2]| {
            m[i][k] += re;
            m[size + i][size + k] += re;
            m[i][size + k] -= im;
            m[size + i][k] += im;
        };
        for i in 0..12 {
            for k in 0..12 {
                let still = self.stiffness[i][k] - w * w * (self.mass[i][k] + self.added[i][k]);
                put(i, k, [still, w * self.d[i][k]]);
            }
            for n in 0..4 {
                put(i, 12 + n, [self.b[n][i], 0.0]);
                put(12 + n, i, [0.0, -w * self.b[n][i]]);
            }
        }
        for n in 0..4 {
            for k in 0..4 {
                put(12 + n, 12 + k, [-self.a[n][k], if n == k { w } else { 0.0 }]);
            }
        }
        let mut right = vec![0.0; 2 * size];
        for (k, [re, im]) in forces.iter().enumerate() {
            (right[k], right[size + k]) = (*re, *im);
        }
        let own = solved(m, right);
        (0..12).map(|k| [own[k], own[size + k]]).collect()
    }
}

fn common_float(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap())
}

/// The twelve small motions of the pair in a run.
fn motions(run: &rustscape_solve::Simulator) -> Vec<f64> {
    let places = [[0.0, 0.0, -1.0], [9.0, 4.0, -3.0]];
    let mut found = Vec::new();
    for (joint, place) in ["a", "b"].into_iter().zip(places) {
        found.extend((0..3).map(|k| value(run, &format!("{joint}.q{}", k + 1)) - place[k]));
        found.extend((1..4).map(|k| 2.0 * value(run, &format!("{joint}.Q{k}"))));
    }
    found
}

/// Small enough for a linear answer.
const SMALL: f64 = 1e-5;

#[test]
fn two_bodies_in_waves_follow_the_answer_for_each_frequency() {
    let pair = Pair::new();
    let waves = [(0.9, 0.3), (2.3, -1.1)].map(|(frequency, phase)| Wave {
        frequency,
        amplitude: 1.0,
        phase,
        direction: 0.0,
    });
    let sea = Sea::of(waves.to_vec(), 30.0, G);
    let size = |i: usize, k: usize| SMALL * (1.0 + common_float((5 * i + 3 * k) % 7));
    let angle = |i: usize, k: usize| 0.7 * common_float(i) - 1.9 * common_float(k);
    let forces: Vec<Vec<Harmonic>> = (0..12)
        .map(|i| {
            let one = |(k, own): (usize, &Wave)| Harmonic {
                frequency: own.frequency,
                amplitude: size(i, k),
                phase: angle(i, k),
            };
            waves.iter().enumerate().map(one).collect()
        })
        .collect();
    let m = pair.mechanism(&[0.0; 12], None);
    let bodies = ["one", "two"].map(|name| (m.find_body(name).unwrap(), [0.0; 3]));
    let own =
        assembled(&pair.mechanism(&[0.0; 12], Some(Waves::new(&sea).pushing(&bodies, &forces))));
    let mut settings = precise(1e-7);
    settings.absolute_tolerance = 1e-13;
    let mut run = simulator(&own, settings);
    let answers = [0, 1].map(|k| {
        let list: Vec<[f64; 2]> = (0..12)
            .map(|i| [size(i, k) * angle(i, k).cos(), size(i, k) * angle(i, k).sin()])
            .collect();
        pair.answer(waves[k].frequency, &list)
    });
    let largest = answers.iter().flatten().flatten().fold(0.0_f64, |most, x| most.max(x.abs()));
    // What the start left has died away.
    for time in [80.0, 80.7, 83.1] {
        advance(&mut run, time);
        let known: Vec<f64> = (0..12)
            .map(|i| {
                let one = |k: usize| {
                    let [re, im] = answers[k][i];
                    let turn = waves[k].frequency * time;
                    re * turn.cos() - im * turn.sin()
                };
                one(0) + one(1)
            })
            .collect();
        all_near(&motions(&run), &known, 1e-4 * largest);
    }
    near(value(&run, "sea.surface"), sea.height(83.1), 1e-9);
    let force = Harmonic::sum(&forces[7], 83.1);
    near(value(&run, "sea.two.fy"), force, 1e-9 * SMALL);
}

#[test]
fn a_free_decay_of_two_bodies_follows_the_linear_equations() {
    let pair = Pair::new();
    let start: Vec<f64> = (0..12).map(|k| SMALL * (1.0 - 0.3 * common_float(k % 5))).collect();
    let own = assembled(&pair.mechanism(&start, None));
    let mut settings = precise(1e-7);
    settings.absolute_tolerance = 1e-13;
    let mut run = simulator(&own, settings);

    // Places, speeds and states of the same equations, by the method of Runge
    // and Kutta.
    let whole: Rows =
        (0..12).map(|i| (0..12).map(|k| pair.mass[i][k] + pair.added[i][k]).collect()).collect();
    let rate = |y: &[f64]| -> Vec<f64> {
        let (x, rest) = y.split_at(12);
        let (v, states) = rest.split_at(12);
        let sum = |row: &[f64], list: &[f64]| row.iter().zip(list).map(|(a, b)| a * b).sum::<f64>();
        let force = |i: usize| {
            let wake: f64 = (0..4).map(|n| pair.b[n][i] * states[n]).sum();
            -sum(&pair.stiffness[i], x) - sum(&pair.d[i], v) - wake
        };
        let mut own = v.to_vec();
        own.extend(solved(whole.clone(), (0..12).map(force).collect()));
        own.extend((0..4).map(|n| sum(&pair.a[n], states) + sum(&pair.b[n], v)));
        own
    };
    let mut y = [start, vec![0.0; 16]].concat();
    let h = 0.01;
    for step in 1..=500 {
        let ahead =
            |by: f64, d: &[f64]| -> Vec<f64> { y.iter().zip(d).map(|(y, d)| y + by * d).collect() };
        let a = rate(&y);
        let b = rate(&ahead(h / 2.0, &a));
        let c = rate(&ahead(h / 2.0, &b));
        let d = rate(&ahead(h, &c));
        for k in 0..y.len() {
            y[k] += h / 6.0 * (a[k] + 2.0 * b[k] + 2.0 * c[k] + d[k]);
        }
        if step % 100 == 0 {
            advance(&mut run, h * f64::from(step));
            all_near(&motions(&run), &y[..12], 1e-4 * SMALL);
        }
    }
}

const DENSITY: f64 = 1025.0;

/// A round pile that stands still, cut into short pieces.
struct Pile {
    depth: f64,
    /// How deep it goes.
    length: f64,
    pieces: usize,
    drag: f64,
    inertia: f64,
}

impl Pile {
    const DIAMETER: f64 = 2.0;

    /// The largest force in the wave and the value a quarter of a period apart.
    fn force(&self, sea: &Sea, time: f64) -> [f64; 3] {
        let mut m = Mechanism::new("pile");
        let pile = m.body("pile", MassProperties::sphere(1.0, 1.0));
        let foot = m.joint("foot", GROUND, pile, Joint::fixed());
        m.waves("sea", Waves::new(sea));
        let piece = self.length / common_float(self.pieces);
        let area = PI / 4.0 * Self::DIAMETER * Self::DIAMETER;
        for k in 0..self.pieces {
            let z = -(common_float(k) + 0.5) * piece;
            let water = DENSITY * area * piece;
            let own = Morison::new(pile, [0.0, 0.0, z], UP)
                .with_drag(7.0, 0.5 * DENSITY * self.drag * Self::DIAMETER * piece)
                .with_inertia(water, 0.0, (self.inertia - 1.0) * water);
            m.morison(&format!("piece{k}"), own);
        }
        m.sense_force("foot_force", foot);
        let mut run = simulator(&assembled(&m), precise(1e-8));
        advance(&mut run, time);
        let sum = (0..self.pieces).map(|k| value(&run, &format!("piece{k}.fx"))).sum::<f64>();
        let whole = ["foot_force.fx", "foot_force.ty"].map(|name| value(&run, name));
        [sum, -whole[0], -whole[1]]
    }
}

/// Total forces on a pile: J. R. Morison and others (1950), with the speeds of
/// linear waves. The inertia is `rho cm A g a tanh(k h)`, and the drag
/// `rho cd D/2 (a w)^2 (sinh(2 k h) + 2 k h)/(4 k sinh(k h)^2)`.
#[test]
fn a_held_pile_feels_the_force_of_the_closed_form() {
    let (amplitude, frequency) = (1.5, 0.8);
    let wave = Wave { frequency, amplitude, phase: 0.4, direction: 0.0 };
    let area = PI / 4.0 * Pile::DIAMETER * Pile::DIAMETER;
    for depth in [12.0, f64::INFINITY] {
        let sea = Sea::of(vec![wave], depth, G);
        let k = wave_number(frequency, depth, G);
        let (tanh, whole) = if depth.is_finite() {
            let kh = k * depth;
            (kh.tanh(), ((2.0 * kh).sinh() + 2.0 * kh) / (4.0 * k * kh.sinh().powi(2)))
        } else {
            (1.0, 0.5 / k)
        };
        let length = if depth.is_finite() { depth } else { 10.0 / k };
        let pile = |drag: f64, inertia: f64| Pile { depth, length, pieces: 80, drag, inertia };
        let inertia = DENSITY * 2.1 * area * G * amplitude * tanh;
        let drag = 0.5 * DENSITY * 1.2 * Pile::DIAMETER * (amplitude * frequency).powi(2) * whole;
        for time in [0.3, 2.0, 5.1, 6.6] {
            let angle = frequency * time + 0.4;
            // The force of the inertia is a quarter of a period before the crest,
            // and that of the drag is with the crest.
            let known = [-inertia * angle.sin(), drag * angle.cos() * angle.cos().abs()];
            let alone = pile(0.0, 2.1).force(&sea, time);
            near(alone[0], known[0], 1e-3 * inertia);
            let both = pile(1.2, 2.1).force(&sea, time);
            near(both[0], known[0] + known[1], 1e-3 * (inertia + drag));
            // The joint at the foot carries all of it.
            near(both[1], both[0], 1e-9 * inertia);
            assert!(pile(1.2, 2.1).depth.total_cmp(&depth).is_eq());
        }
    }
}

#[test]
fn a_wave_that_comes_from_the_side_pushes_to_the_side() {
    let direction = 0.6;
    let wave = Wave { frequency: 1.1, amplitude: 0.5, phase: 0.0, direction };
    let sea = Sea::of(vec![wave], 20.0, G);
    let place = [3.0, -2.0, -4.0];
    let mut m = Mechanism::new("ball");
    let ball = m.body("ball", MassProperties::sphere(1.0, 0.1));
    m.joint("weld", GROUND, ball, Joint::fixed().on_parent(Frame::at(place)));
    m.waves("sea", Waves::new(&sea));
    m.morison("water", Morison::new(ball, [0.0; 3], AHEAD).with_inertia(2.0, 1.0, 1.0));
    let mut run = simulator(&assembled(&m), precise(1e-9));
    advance(&mut run, 1.7);
    // The potential of the wave, differentiated here by numbers.
    let k = wave_number(1.1, 20.0, G);
    let speed = |t: f64, [x, y, z]: [f64; 3]| {
        let potential = |x: f64, y: f64, z: f64| {
            let way = k * (x * direction.cos() + y * direction.sin());
            0.5 * G / 1.1 * (k * (z + 20.0)).cosh() / (k * 20.0_f64).cosh() * (way - 1.1 * t).sin()
        };
        let h = 1e-4;
        [
            (potential(x + h, y, z) - potential(x - h, y, z)) / (2.0 * h),
            (potential(x, y + h, z) - potential(x, y - h, z)) / (2.0 * h),
            (potential(x, y, z + h) - potential(x, y, z - h)) / (2.0 * h),
        ]
    };
    let (after, before) = (speed(1.7 + 1e-3, place), speed(1.7 - 1e-3, place));
    for (axis, name) in ["water.fx", "water.fy", "water.fz"].into_iter().enumerate() {
        near(value(&run, name), 3.0 * (after[axis] - before[axis]) / 2e-3, 1e-5);
    }
}

#[test]
fn a_fall_through_water_has_its_last_speed() {
    let (mass, water, drag) = (50.0, 30.0, 12.0);
    let last = (mass * G / drag).sqrt();
    let rate = (mass * G * drag).sqrt() / (mass + water);
    for slender in [false, true] {
        let mut m = Mechanism::new("fall");
        let ball = m.body("ball", MassProperties::sphere(mass, 0.2));
        m.joint("free", GROUND, ball, Joint::free());
        if slender {
            let own = Morison::new(ball, [0.0; 3], UP);
            m.morison("water", own.with_drag(drag, 90.0).with_inertia(0.0, water, 80.0));
        } else {
            m.added_mass(
                "water",
                AddedMass::new(&[(ball, Frame::identity())], entries(6, &[(3, 3, water)])),
            );
            let (none, square) = (entries(6, &[]), entries(6, &[(3, 3, drag)]));
            m.drag("drag", Drag::new(ball, Frame::identity(), none, square));
        }
        let own = assembled(&m);
        let mut run = simulator(&own, precise(1e-9));
        for time in [0.3, 1.5, 6.0] {
            advance(&mut run, time);
            near(value(&run, "free.v3"), -last * (rate * time).tanh(), 1e-6);
            let way = last / rate * (rate * time).cosh().ln();
            near(value(&run, "free.q3"), -way, 1e-6);
            // All that gravity gave is in the motion or in the water.
            let name = if slender { "water.power" } else { "drag.power" };
            near(value(&run, name), drag * value(&run, "free.v3").abs().powi(3), 1e-5);
        }
    }
}

/// Quadratic drag takes from a swinging body what linear damping with
/// `8/(3 pi) D w X` takes.
#[test]
fn quadratic_drag_has_an_equivalent_damping() {
    let (drag, frequency, amplitude) = (40.0, 1.3, 0.7);
    let mut m = Mechanism::new("swing");
    let ball = m.body("ball", MassProperties::sphere(5.0, 0.2));
    let slide = m.joint("slide", GROUND, ball, Joint::prismatic(AHEAD));
    let angle = Expr::time() * Expr::quantity(frequency, "rad/s");
    m.drive(slide, 0, Expr::quantity(amplitude, "m") * angle.apply(UnaryOp::Sin));
    let square = entries(6, &[(1, 1, drag)]);
    m.drag("drag", Drag::new(ball, Frame::identity(), entries(6, &[]), square));
    let mut run = simulator(&assembled(&m), precise(1e-9));
    // The mean over half a period, which is enough for even powers.
    let (steps, half) = (200, PI / frequency);
    let mut sum = 0.0;
    for k in 0..steps {
        advance(&mut run, (f64::from(k) + 0.5) * half / f64::from(steps));
        sum += value(&run, "drag.power") / f64::from(steps);
    }
    let speed = frequency * amplitude;
    let equivalent = 8.0 / (3.0 * PI) * drag * speed;
    near(sum, 0.5 * equivalent * speed * speed, 1e-4 * sum);

    // A resonance that only the drag limits: `f = B X w` with that damping. The
    // third harmonic changes it by less than one part in a hundred.
    let (mass, force) = (500.0, 60.0);
    let stiffness = mass * frequency * frequency;
    let mut m = Mechanism::new("resonance");
    let ball = m.body("ball", MassProperties::sphere(mass, 0.5));
    m.joint("slide", GROUND, ball, Joint::prismatic(AHEAD).sprung(stiffness, 0.0));
    let square = entries(6, &[(1, 1, drag)]);
    m.drag("drag", Drag::new(ball, Frame::identity(), entries(6, &[]), square));
    let wave = Wave { frequency, amplitude: 1.0, phase: 0.0, direction: 0.0 };
    let push = Harmonic { frequency, amplitude: force, phase: 0.0 };
    let none = Harmonic { amplitude: 0.0, ..push };
    let mut forces = vec![vec![none]; 6];
    forces[0] = vec![push];
    let sea = Sea::of(vec![wave], f64::INFINITY, G);
    m.waves("sea", Waves::new(&sea).pushing(&[(ball, [0.0; 3])], &forces));
    let mut run = simulator(&assembled(&m), precise(1e-8));
    let known = (force * 3.0 * PI / (8.0 * drag)).sqrt() / frequency;
    let mut most = 0.0_f64;
    for k in 0..200 {
        advance(&mut run, 200.0 + 0.05 * f64::from(k));
        most = most.max(value(&run, "slide.q").abs());
    }
    near(most / known, 1.0, 0.01);
}

#[test]
fn a_current_carries_bodies_and_fades_with_the_depth() {
    let sea = || Sea::of(Vec::new(), 40.0, G);
    let mut m = Mechanism::new("raft");
    let ball = MassProperties::sphere(10.0, 0.2);
    let [raft, deep, held] = ["raft", "deep", "held"].map(|name| m.body(name, ball));
    let slide = |z: f64| Joint::prismatic(AHEAD).on_parent(Frame::at([0.0, 0.0, z]));
    m.joint("a", GROUND, raft, slide(0.0));
    m.joint("b", GROUND, deep, slide(-10.0));
    m.joint("c", GROUND, held, Joint::fixed().on_parent(Frame::at([0.0, 0.0, -30.0])));
    m.waves("sea", Waves::new(&sea()).with_current([1.5, 0.5, 0.0]).fading(20.0, 1.0));
    let square = entries(6, &[(1, 1, 30.0)]);
    m.drag("top", Drag::new(raft, Frame::identity(), entries(6, &[(1, 1, 50.0)]), square));
    m.morison("low", Morison::new(deep, [0.0; 3], UP).with_drag(0.0, 200.0));
    m.morison("none", Morison::new(held, [0.0; 3], UP).with_drag(1.0, 200.0));
    let mut run = simulator(&assembled(&m), precise(1e-8));
    advance(&mut run, 0.0);
    // The speed across the piece has both of its parts: 0.75 and 0.25 m/s.
    let speed = 0.75_f64.hypot(0.25);
    near(value(&run, "low.fx"), 200.0 * speed * 0.75, 1e-6);
    near(value(&run, "low.fy"), 200.0 * speed * 0.25, 1e-6);
    near(value(&run, "none.fx"), 0.0, 1e-12);
    advance(&mut run, 60.0);
    near(value(&run, "a.v"), 1.5, 1e-6);
    near(value(&run, "b.v"), 0.75, 1e-3);
}

#[test]
fn a_piece_feels_other_forces_along_its_axis_than_across() {
    let mut m = Mechanism::new("rod");
    let rod = m.body("rod", MassProperties::sphere(1.0, 0.1));
    let lean = Frame::from_angles([0.0, 0.0, -5.0], [0.0, 0.7, 0.0]);
    m.joint("weld", GROUND, rod, Joint::fixed().on_parent(lean));
    m.waves("sea", Waves::new(&Sea::of(Vec::new(), 40.0, G)).with_current([2.0, 0.0, 0.0]));
    m.morison("rod_water", Morison::new(rod, [0.0; 3], UP).with_drag(3.0, 80.0));
    let mut run = simulator(&assembled(&m), precise(1e-8));
    advance(&mut run, 0.0);
    let (s, c) = 0.7_f64.sin_cos();
    let (along, across) = (3.0 * (2.0 * s).powi(2), 80.0 * (2.0 * c).powi(2));
    near(value(&run, "rod_water.fx"), along * s + across * c, 1e-9);
    near(value(&run, "rod_water.fz"), along * c - across * s, 1e-9);
}

/// The formula of Morison has the acceleration of the piece and no products of
/// velocities. Without drag, nothing then changes a steady flight, also not a
/// spin on the way or a current that goes along.
#[test]
fn a_piece_without_drag_does_not_turn_or_slow_its_body() {
    let mut m = Mechanism::new("flight");
    m.set_gravity([0.0; 3]);
    let ball = m.body("ball", MassProperties::sphere(100.0, 0.5));
    let [speed, spin] = [[1.0, 0.3, -0.2], [0.4, -0.7, 0.9]];
    let start = Joint::free().starting_at(&[0.0, 0.0, -50.0, 1.0, 0.0, 0.0, 0.0]);
    m.joint("free", GROUND, ball, start.moving_at(&[speed, spin].concat()));
    m.waves("sea", Waves::new(&Sea::of(Vec::new(), 90.0, G)).with_current(speed));
    let piece = Morison::new(ball, [0.0; 3], [1.0, 0.0, 1.0]).with_inertia(80.0, 5.0, 90.0);
    m.morison("water", piece);
    let mut run = simulator(&assembled(&m), precise(1e-9));
    advance(&mut run, 0.0);
    // The water has the energy `(90 v^2 + (5 - 90) (n v)^2)/2`, which changes
    // while the axis `n` turns. With `n` between x and z, `n v` is `0.8/sqrt(2)`
    // and changes by `-0.69/sqrt(2)` in a second.
    near(value(&run, "water.power"), -85.0 * 0.8 * 0.69 / 2.0, 1e-9);
    advance(&mut run, 5.0);
    let names = ["v1", "v2", "v3", "wx", "wy", "wz"];
    let found = names.map(|name| value(&run, &format!("free.{name}")));
    all_near(&found, &[speed, spin].concat(), 1e-6);
    near(value(&run, "free.q1"), 5.0, 1e-6);
}

#[test]
fn waves_grow_in_the_soft_start_and_push_at_a_time() {
    let wave = Wave { frequency: 0.7, amplitude: 2.0, phase: 0.2, direction: 0.0 };
    let mut sea = Sea::of(vec![wave], f64::INFINITY, G);
    sea.soft_start = 6.0;
    let push = Harmonic { frequency: 0.7, amplitude: 30.0, phase: 1.0 };
    let mut forces = vec![vec![Harmonic { amplitude: 0.0, ..push }]; 6];
    forces[2] = vec![push];
    forces[4] = vec![Harmonic { amplitude: 4.0, ..push }];
    let mut m = Mechanism::new("ball");
    m.set_gravity([0.0; 3]);
    let ball = m.body("ball", MassProperties::principal(3.0, [2.0; 3]));
    m.joint("free", GROUND, ball, Joint::free());
    m.waves("sea", Waves::new(&sea).pushing(&[(ball, [0.5, 0.0, 0.0])], &forces));
    let mut own = assembled(&m);
    let mut run = simulator(&own, precise(1e-9));
    for time in [1.0, 4.0, 9.0] {
        advance(&mut run, time);
        near(value(&run, "sea.surface"), sea.height(time), 1e-12);
        let grown = rustscape_waves::soft_start(time, 6.0);
        let part = grown * (0.7 * time + 1.0).cos();
        near(value(&run, "sea.ball.fz"), 30.0 * part, 1e-9);
        own.set_time(time);
        let found = own.forward_dynamics(&own.start(), &[0.0; 6]).unwrap();
        // The force acts half a metre ahead of the centre of mass.
        let turning = (4.0 - 0.5 * 30.0) * part / 2.0;
        all_near(&found, &[0.0, 0.0, 10.0 * part, 0.0, turning, 0.0], 1e-9);
    }
}

/// The message about a mechanism with one mistake.
fn mistake(change: impl Fn(&mut Mechanism, BodyId)) -> String {
    let mut m = Mechanism::new("wrong");
    let float = m.body("float", MassProperties::sphere(10.0, 0.5));
    m.joint("a", GROUND, float, Joint::free());
    change(&mut m, float);
    text(&m.assemble().unwrap_err())
}

#[test]
fn mistakes_say_what_is_wrong() {
    let wave = Wave { frequency: 1.0, amplitude: 1.0, phase: 0.0, direction: 0.0 };
    let sea = Sea::of(vec![wave], 10.0, G);
    let waves = Waves::new(&sea);
    let twice = mistake(|m, _| {
        m.waves("sea", waves.clone());
        m.waves("more", waves.clone());
    });
    assert!(twice.contains("`more` is a second sea"), "{twice}");
    let short = mistake(|m, float| {
        m.waves("sea", waves.clone().pushing(&[(float, [0.0; 3])], &vec![Vec::new(); 6]));
    });
    assert!(short.contains("one part for each of its 1 waves"), "{short}");
    let slow = Sea::of(vec![Wave { frequency: 0.0, ..wave }], 10.0, G);
    let found = mistake(|m, _| m.waves("sea", Waves::new(&slow)));
    assert!(found.contains("no wave can have"), "{found}");
    let found = mistake(|m, _| m.waves("sea", waves.clone().fading(0.0, 1.0)));
    assert!(found.contains("needs a depth above zero"), "{found}");
    let found = mistake(|m, _| {
        m.set_gravity([0.0, -G, 0.0]);
        m.waves("sea", waves.clone());
    });
    assert!(found.contains("gravity must be along -z"), "{found}");
    for (height, side) in [(0.5, "above the surface at rest"), (-10.5, "in the seabed")] {
        let found = mistake(|m, float| {
            m.waves("sea", waves.clone());
            m.morison("leg", Morison::new(float, [0.0, 0.0, height], UP));
        });
        assert!(found.contains(&format!("`leg` rests {side}")), "{found}");
    }
    let found = mistake(|m, float| m.morison("leg", Morison::new(float, [0.0; 3], [0.0; 3])));
    assert!(found.contains("needs an axis"), "{found}");
    let found = mistake(|m, float| {
        m.morison("leg", Morison::new(float, [0.0; 3], UP).with_drag(-1.0, 0.0));
    });
    assert!(found.contains("from zero on"), "{found}");
    let found = mistake(|m, float| {
        let drag = Drag::new(float, Frame::identity(), Vec::new(), entries(6, &[]));
        m.drag("drag", drag);
    });
    assert!(found.contains("six rows"), "{found}");
    // A minus too many would let the body gain energy.
    for wrong in [[-1.0, 0.0], [0.0, -1.0]] {
        let found = mistake(|m, float| {
            let [linear, square] = wrong.map(|x| entries(6, &[(3, 3, x)]));
            m.drag("drag", Drag::new(float, Frame::identity(), linear, square));
        });
        assert!(found.contains("would push the body on"), "{found}");
    }
    let found = mistake(|m, float| {
        let lift = Buoyancy::new(float, Frame::identity(), entries(6, &[]));
        m.buoyancy("lift", lift.of_size(0.0));
    });
    assert!(found.contains("the size of `lift`"), "{found}");
}

#[test]
fn the_place_at_rest_counts_and_not_the_start() {
    let wave = Wave { frequency: 1.0, amplitude: 1.0, phase: 0.0, direction: 0.0 };
    let force = |start: f64, floats: bool| {
        let mut m = Mechanism::new("leg");
        let hull = m.body("hull", MassProperties::sphere(10.0, 0.5));
        m.joint("slide", GROUND, hull, Joint::prismatic(UP).starting_at(&[start]));
        m.waves("sea", Waves::new(&Sea::of(vec![wave], 30.0, G)));
        if floats {
            let rest = Frame::at([0.0, 0.0, -2.0]);
            let stiff = entries(6, &[(3, 3, 100.0)]);
            let lift = Buoyancy::new(hull, Frame::identity(), stiff).lifting(10.0 * G);
            m.buoyancy("lift", lift.resting_at(rest));
        }
        let leg = Morison::new(hull, [0.0, 0.0, -3.0], UP).with_inertia(5.0, 0.0, 5.0);
        m.morison("leg", leg);
        let mut run = simulator(&assembled(&m), precise(1e-8));
        advance(&mut run, 0.5);
        value(&run, "leg.fx")
    };
    near(force(-1.0, true), force(-2.0, false), 1e-9);
    assert!((force(-1.0, false) - force(-2.0, false)).abs() > 0.1);
}

/// What a run says about a ball of 10 m that is dropped from a height.
fn dropped(height: f64, size: Option<f64>, looks: bool) -> Vec<String> {
    let mut m = Mechanism::new("drop");
    let ball = m.body("ball", MassProperties::sphere(261.8e3, 5.0));
    if looks {
        m.show(ball, Shape::Sphere { radius: 5.0 }, [0.5, 0.5, 0.5, 1.0]);
    }
    m.joint("heave", GROUND, ball, Joint::prismatic(UP).starting_at(&[height]));
    let stiff = entries(6, &[(3, 3, 770e3)]);
    let mut lift = Buoyancy::new(ball, Frame::identity(), stiff).lifting(261.8e3 * G);
    if let Some(size) = size {
        lift = lift.of_size(size);
    }
    m.buoyancy("lift", lift);
    let mut run = simulator(&assembled(&m), precise(1e-6));
    advance(&mut run, 3.0);
    advance(&mut run, 12.0);
    run.warnings().iter().map(ToString::to_string).collect()
}

#[test]
fn a_body_that_moves_too_far_gets_a_warning() {
    assert_eq!(dropped(1.9, None, true), Vec::<String>::new());
    let found = dropped(2.1, None, true);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("`ball` moves by more than a fifth of its size of 10 m"),
        "{found:?}"
    );
    // Half a diameter is what the reference of the spheres calls a large drop.
    let found = dropped(5.001, None, true);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[1].contains("more than half its size of 10 m"), "{found:?}");
    assert!(dropped(10.1, None, true)[2].contains("more than its size of 10 m"));
    // The user knows better than the shape, and without both nobody knows.
    assert_eq!(dropped(2.1, Some(20.0), true).len(), 0);
    assert_eq!(dropped(0.5, Some(2.0), false).len(), 1);
    assert_eq!(dropped(30.0, None, false).len(), 0);
}
