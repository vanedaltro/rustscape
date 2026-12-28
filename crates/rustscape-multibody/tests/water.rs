//! Bodies that carry water, float and disturb the water, against closed forms
//! and against equations that are derived here in another way.
#![allow(clippy::many_single_char_names)]

mod common;

use common::{advance, all_near, assembled, march, near, precise, simulator, state, text, value};
use rustscape_multibody::{
    AddedMass, Assembled, Beam, BodyId, Buoyancy, Contact, Frame, Joint, MassProperties, Material,
    Mechanism, Memory, Profile, Shape, State,
};

const G: f64 = 9.80665;
const GROUND: BodyId = BodyId::GROUND;
const UP: [f64; 3] = [0.0, 0.0, 1.0];

type Rows = Vec<Vec<f64>>;

/// A symmetric matrix from its entries on and above the diagonal, counted from
/// one as in books.
fn entries(size: usize, list: &[(usize, usize, f64)]) -> Rows {
    let mut m = vec![vec![0.0; size]; size];
    for (i, k, x) in list {
        (m[i - 1][k - 1], m[k - 1][i - 1]) = (*x, *x);
    }
    m
}

fn here(body: BodyId) -> (BodyId, Frame) {
    (body, Frame::identity())
}

/// A body of 3 kg that moves freely, in water that couples all its motions.
fn dense() -> Rows {
    let full = [
        [2.0, 0.1, -0.2, 0.05, 0.3, 0.02],
        [0.1, 3.0, 0.15, -0.25, 0.04, 0.1],
        [-0.2, 0.15, 5.0, 0.03, -0.2, 0.06],
        [0.05, -0.25, 0.03, 0.4, 0.02, -0.01],
        [0.3, 0.04, -0.2, 0.02, 0.6, 0.03],
        [0.02, 0.1, 0.06, -0.01, 0.03, 0.2],
    ];
    full.map(Vec::from).to_vec()
}

#[test]
fn a_body_falls_slower_with_its_water() {
    let mut m = Mechanism::new("fall");
    let ball = m.body("ball", MassProperties::sphere(3.0, 0.2));
    m.joint("free", GROUND, ball, Joint::free());
    m.added_mass("water", AddedMass::new(&[here(ball)], entries(6, &[(3, 3, 1.5)])));
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-9));
    advance(&mut run, 2.0);
    // Gravity pulls at 3 kg, but 4.5 kg move.
    near(value(&run, "free.q3"), -0.5 * G * (3.0 / 4.5) * 4.0, 1e-8);
    // Kinetic energy has the water, and what gravity gives is all there is.
    let now = state(&own, &run);
    let (kinetic, potential) = own.energy(&now).unwrap();
    near(kinetic, 0.5 * 4.5 * value(&run, "free.v3").powi(2), 1e-9);
    near(kinetic + potential, 0.0, 1e-6);
    near(own.momentum(&now).unwrap().linear[2], -3.0 * G * 2.0, 1e-7);
}

/// A float of 100 kg that moves up and down: `m z'' + a z'' + k z = 0`.
fn float() -> Mechanism {
    let mut m = Mechanism::new("float");
    let hull = m.body("hull", MassProperties::sphere(100.0, 0.3));
    m.joint("heave", GROUND, hull, Joint::prismatic(UP).starting_at(&[-1.9]));
    m.added_mass("water", AddedMass::new(&[here(hull)], entries(6, &[(3, 3, 60.0)])));
    let rest = Frame::at([0.0, 0.0, -2.0]);
    let stiff = entries(6, &[(3, 3, 5000.0)]);
    let floats = Buoyancy::new(hull, Frame::identity(), stiff);
    m.buoyancy("lift", floats.resting_at(rest).lifting(100.0 * G));
    m
}

#[test]
fn heave_has_the_frequency_of_the_whole_mass() {
    let own = assembled(&float());
    let mut run = simulator(&own, precise(1e-10));
    let rate = (5000.0_f64 / 160.0).sqrt();
    for k in 1..=10 {
        let time = 0.37 * f64::from(k);
        advance(&mut run, time);
        near(value(&run, "heave.q"), -2.0 + 0.1 * (rate * time).cos(), 1e-7);
        let now = state(&own, &run);
        let stored = own.floating_energy(&now).unwrap();
        near(value(&run, "lift.energy"), stored, 1e-8);
        // At the start only the water is under tension; the weight and the lift
        // cancel each other.
        let (kinetic, potential) = own.energy(&now).unwrap();
        near(kinetic + potential + stored, 25.0 - 200.0 * G + 0.0, 1e-5);
    }
}

/// The square of a frequency of two coupled motions, and the second amplitude
/// if the first one is 1: `(k - w^2 m) x = 0`.
fn mode(m: [f64; 3], k: [f64; 3], high: bool) -> (f64, f64) {
    let [m11, m12, m22] = m;
    let [k11, k12, k22] = k;
    let a = m11 * m22 - m12 * m12;
    let b = -(m11 * k22 + m22 * k11 - 2.0 * m12 * k12);
    let c = k11 * k22 - k12 * k12;
    let root = (b * b - 4.0 * a * c).sqrt();
    let square = (-b + if high { root } else { -root }) / (2.0 * a);
    (square, -(k11 - square * m11) / (k12 - square * m12))
}

#[test]
fn surge_and_pitch_move_together() {
    let size = 1e-5;
    for high in [false, true] {
        let mut m = Mechanism::new("barge");
        m.set_gravity([0.0; 3]);
        let hull = m.body("hull", MassProperties::principal(50.0, [4.0, 6.0, 5.0]));
        let water = entries(6, &[(1, 1, 20.0), (1, 5, -9.0), (5, 5, 8.0), (2, 2, 30.0)]);
        m.added_mass("water", AddedMass::new(&[here(hull)], water));
        let stiff = entries(6, &[(1, 1, 300.0), (1, 5, 40.0), (5, 5, 250.0)]);
        m.buoyancy("float", Buoyancy::new(hull, Frame::identity(), stiff));
        let (square, pitch) = mode([70.0, -9.0, 14.0], [300.0, 40.0, 250.0], high);
        let half = 0.5 * size * pitch;
        let start = [size, 0.0, 0.0, half.cos(), 0.0, half.sin(), 0.0];
        m.joint("free", GROUND, hull, Joint::free().starting_at(&start));
        let own = assembled(&m);
        let mut settings = precise(1e-9);
        settings.absolute_tolerance = 1e-14;
        let mut run = simulator(&own, settings);
        for time in [0.4, 1.1, 2.3] {
            advance(&mut run, time);
            let now = (square.sqrt() * time).cos();
            near(value(&run, "free.q1") / size, now, 1e-5);
            near(2.0 * value(&run, "free.Q2") / size, pitch * now, 1e-5 * (1.0 + pitch.abs()));
        }
    }
}

#[test]
fn two_bodies_feel_each_other_through_the_water() {
    for high in [false, true] {
        let mut m = Mechanism::new("pair");
        m.set_gravity([0.0; 3]);
        let first = m.body("first", MassProperties::sphere(10.0, 0.1));
        let second = m.body("second", MassProperties::sphere(20.0, 0.1));
        let water = entries(12, &[(3, 3, 8.0), (3, 9, -4.0), (9, 9, 12.0)]);
        m.added_mass("water", AddedMass::new(&[here(first), here(second)], water));
        for (name, body, stiff) in [("one", first, 900.0), ("two", second, 400.0)] {
            let stiff = entries(6, &[(3, 3, stiff)]);
            m.buoyancy(name, Buoyancy::new(body, Frame::identity(), stiff));
        }
        let (square, other) = mode([18.0, -4.0, 32.0], [900.0, 0.0, 400.0], high);
        let slide = |start: f64| Joint::prismatic(UP).starting_at(&[start]);
        m.joint("a", GROUND, first, slide(0.1));
        m.joint("b", GROUND, second, slide(0.1 * other));
        let own = assembled(&m);
        let mut run = simulator(&own, precise(1e-10));
        for time in [0.3, 0.9, 2.0] {
            advance(&mut run, time);
            let now = 0.1 * (square.sqrt() * time).cos();
            near(value(&run, "a.q"), now, 1e-7);
            near(value(&run, "b.q"), other * now, 1e-7 * (1.0 + other.abs()));
            let now = state(&own, &run);
            let whole = own.energy(&now).unwrap().0 + own.floating_energy(&now).unwrap();
            near(whole, 4.5 + 200.0 * (0.1 * other).powi(2), 1e-6);
        }
    }
}

/// The added mass of a long spheroid in an ideal fluid, along its axis x and
/// across, and its inertia against turning across the axis. H. Lamb,
/// *Hydrodynamics* (1932), articles 114 and 115.
fn spheroid(density: f64, long: f64, short: f64) -> (f64, [f64; 6]) {
    let e = (1.0 - (short / long).powi(2)).sqrt();
    let logarithm = ((1.0 + e) / (1.0 - e)).ln();
    let along = 2.0 * (1.0 - e * e) / e.powi(3) * (0.5 * logarithm - e);
    let across = 1.0 / (e * e) - (1.0 - e * e) / (2.0 * e.powi(3)) * logarithm;
    let mass = 4.0 / 3.0 * std::f64::consts::PI * density * long * short * short;
    let k = [along / (2.0 - along), across / (2.0 - across)];
    let e4 = e.powi(4);
    let turn =
        e4 * (across - along) / ((2.0 - e * e) * (2.0 * e * e - (2.0 - e * e) * (across - along)));
    let inertia = 0.2 * mass * (long * long + short * short);
    (mass, [k[0] * mass, k[1] * mass, k[1] * mass, 0.0, turn * inertia, turn * inertia])
}

#[test]
fn a_fast_spheroid_keeps_what_kirchhoff_says() {
    let (mass, water) = spheroid(1000.0, 0.5, 0.2);
    // Lamb's table for a ratio of 2.5 is between those of 2.0 and 2.99.
    assert!(0.122 < water[0] / mass && water[0] / mass < 0.209);
    assert!(0.702 < water[1] / mass && water[1] / mass < 0.803);
    let inertia = [0.4 * 0.04, 0.2 * 0.29, 0.2 * 0.29].map(|x| x * mass);
    let own_mass = [mass, mass, mass, inertia[0], inertia[1], inertia[2]];
    let mut matrix = vec![vec![0.0; 6]; 6];
    (0..6).for_each(|k| matrix[k][k] = water[k]);

    let mut m = Mechanism::new("spheroid");
    m.set_gravity([0.0; 3]);
    let hull = m.body("hull", MassProperties::principal(mass, inertia));
    let start = [0.3, -0.2, 0.1, 0.9, 0.1, -0.3, 0.2];
    // Velocities along the axes of the ground, and turning as the body sees it.
    let speeds = [2.0, -1.0, 0.5, 4.0, 3.0, -5.0];
    let free = Joint::free().starting_at(&start).moving_at(&speeds);
    m.joint("free", GROUND, hull, free);
    m.added_mass("water", AddedMass::new(&[here(hull)], matrix));
    let own = assembled(&m);
    let begin = own.start();
    let (kinetic, momentum) = (own.energy(&begin).unwrap().0, own.momentum(&begin).unwrap());

    // Kirchhoff's equations by themselves: `p' = p x w` and
    // `h' = h x w + p x v` for the momenta that the body sees.
    let whole: [f64; 6] = std::array::from_fn(|k| own_mass[k] + water[k]);
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    };
    let rate = |y: [f64; 6]| {
        let (p, h) = ([y[0], y[1], y[2]], [y[3], y[4], y[5]]);
        let v = std::array::from_fn(|k| p[k] / whole[k]);
        let w = std::array::from_fn(|k| h[k] / whole[3 + k]);
        let (a, b, c) = (cross(p, w), cross(h, w), cross(p, v));
        [a[0], a[1], a[2], b[0] + c[0], b[1] + c[1], b[2] + c[2]]
    };
    let seen = own.pose(&begin, hull).unwrap().inverse().direction(&[2.0, -1.0, 0.5]);
    let first = [seen[0], seen[1], seen[2], 4.0, 3.0, -5.0];
    let mut y: [f64; 6] = std::array::from_fn(|k| whole[k] * first[k]);
    let (steps, h) = (20_000, 3.0 / 20_000.0);
    for _ in 0..steps {
        let ahead = |by: f64, d: [f64; 6]| std::array::from_fn(|k| y[k] + by * d[k]);
        let a = rate(y);
        let b = rate(ahead(h / 2.0, a));
        let c = rate(ahead(h / 2.0, b));
        let d = rate(ahead(h, c));
        y = std::array::from_fn(|k| y[k] + h / 6.0 * (a[k] + 2.0 * b[k] + 2.0 * c[k] + d[k]));
    }

    let mut run = simulator(&own, precise(1e-10));
    for time in [1.0, 2.0, 3.0] {
        advance(&mut run, time);
        let now = state(&own, &run);
        near(own.energy(&now).unwrap().0 / kinetic, 1.0, 1e-7);
        let later = own.momentum(&now).unwrap();
        all_near(&later.linear, &momentum.linear, 1e-5 * mass);
        all_near(&later.angular, &momentum.angular, 1e-5 * mass);
    }
    let turning = ["free.wx", "free.wy", "free.wz"].map(|name| value(&run, name));
    let expected: [f64; 3] = std::array::from_fn(|k| y[3 + k] / whole[3 + k]);
    all_near(&turning, &expected, 1e-5);
    // It did not only spin about one axis.
    assert!((expected[1] - 3.0).abs() > 0.5, "{expected:?}");
}

#[test]
fn the_matrix_turns_with_the_body() {
    let mut m = Mechanism::new("ship");
    m.set_gravity([0.0; 3]);
    let hull = m.body("hull", MassProperties::sphere(1.0, 0.1));
    let quarter = std::f64::consts::FRAC_PI_4;
    let start = [0.0, 0.0, 0.0, quarter.cos(), 0.0, 0.0, quarter.sin()];
    m.joint("free", GROUND, hull, Joint::free().starting_at(&start));
    // Slow ahead and fast to the side: 1 kg along x and 4 kg along y.
    let water = entries(6, &[(1, 1, 1.0), (2, 2, 4.0)]);
    m.added_mass("water", AddedMass::new(&[here(hull)], water.clone()));
    m.push_port("push", (hull, [0.0; 3]), [1.0, 0.0, 0.0]);
    let own = assembled(&m);
    let mut run = common::pushed(&own, &[("push", 10.0)], precise(1e-9));
    advance(&mut run, 1.0);
    near(value(&run, "free.v1"), 10.0 / 5.0, 1e-7);
    // The same if the axes of the matrix are turned on the body instead.
    let mut other = Mechanism::new("ship");
    other.set_gravity([0.0; 3]);
    let hull = other.body("hull", MassProperties::sphere(1.0, 0.1));
    other.joint("free", GROUND, hull, Joint::free());
    let turned = Frame::identity().turned(UP, 2.0 * quarter);
    other.added_mass("water", AddedMass::new(&[(hull, turned)], water));
    let own = assembled(&other);
    let found = own.forward_dynamics(&own.start(), &[10.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
    all_near(&found, &[2.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1e-13);
}

/// A turn about a coordinate axis.
fn turn(axis: usize, angle: f64) -> [[f64; 3]; 3] {
    let (s, c) = angle.sin_cos();
    let (j, k) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut m = [[0.0; 3]; 3];
    m[axis][axis] = 1.0;
    (m[j][j], m[k][k], m[j][k], m[k][j]) = (c, c, -s, s);
    m
}

type Pose = ([f64; 3], [[f64; 3]; 3]);

/// The second place in the frame of the first.
fn follow((p, a): &Pose, (q, b): &Pose) -> Pose {
    (
        std::array::from_fn(|i| p[i] + (0..3).map(|k| a[i][k] * q[k]).sum::<f64>()),
        std::array::from_fn(|i| {
            std::array::from_fn(|k| (0..3).map(|n| a[i][n] * b[n][k]).sum::<f64>())
        }),
    )
}

/// Three bodies in a chain: a slide along x, a hinge about y and a hinge about
/// x. The last two are in water that couples them.
struct Chain {
    masses: [f64; 3],
    inertias: [[f64; 3]; 3],
    centre: [f64; 3],
    water: Rows,
}

impl Chain {
    fn new() -> Self {
        let mut water = vec![vec![0.0; 12]; 12];
        for (i, row) in dense().iter().enumerate() {
            for (k, x) in row.iter().enumerate() {
                water[i][k] = *x;
                water[6 + i][6 + k] = 0.7 * x;
                // Nothing forces the part between bodies to be symmetric itself.
                let between = 0.2 * x + 0.01 * f64::from(u8::from(i > k));
                (water[i][6 + k], water[6 + k][i]) = (between, between);
            }
        }
        Self {
            masses: [2.0, 3.0, 1.5],
            inertias: [[0.1, 0.2, 0.15], [0.05, 0.3, 0.3], [0.2, 0.1, 0.25]],
            centre: [0.1, -0.05, 0.2],
            water,
        }
    }

    fn mechanism(&self) -> Mechanism {
        let mut m = Mechanism::new("chain");
        let body = |k: usize| {
            let own = MassProperties::principal(self.masses[k], self.inertias[k]);
            own.placed(&Frame::at(self.centre))
        };
        let [cart, arm, bob] =
            [("cart", 0), ("arm", 1), ("bob", 2)].map(|(name, k)| m.body(name, body(k)));
        m.joint("slide", GROUND, cart, Joint::prismatic([1.0, 0.0, 0.0]));
        let hinge = Joint::revolute([0.0, 1.0, 0.0]).on_parent(Frame::at([0.0, 0.1, -0.3]));
        m.joint("hinge", cart, arm, hinge);
        let last = Joint::revolute([1.0, 0.0, 0.0]).on_parent(Frame::at([0.5, 0.0, 0.1]));
        m.joint("last", arm, bob, last);
        let seats = [here(arm), (bob, Frame::at([0.05, 0.1, -0.1]).turned(UP, 0.4))];
        m.added_mass("water", AddedMass::new(&seats, self.water.clone()));
        m
    }

    /// Where the frames of the three bodies are.
    fn poses(q: &[f64; 3]) -> [Pose; 3] {
        let cart = ([q[0], 0.0, 0.0], turn(0, 0.0));
        let arm = follow(&cart, &([0.0, 0.1, -0.3], turn(1, q[1])));
        let bob = follow(&arm, &([0.5, 0.0, 0.1], turn(0, q[2])));
        [cart, arm, bob]
    }

    /// Velocity and turning that a frame sees itself, from the change of its
    /// place alone.
    fn twist(pose: impl Fn(&[f64; 3]) -> Pose, q: &[f64; 3], v: &[f64; 3]) -> [f64; 6] {
        let at = |by: f64| pose(&std::array::from_fn(|k| q[k] + by * v[k]));
        let here = at(0.0);
        // Differences of order six.
        let slope = |own: &dyn Fn(&Pose) -> f64| -> f64 {
            let h = 0.01;
            let pair = |n: f64| own(&at(n * h)) - own(&at(-n * h));
            (45.0 * pair(1.0) - 9.0 * pair(2.0) + pair(3.0)) / (60.0 * h)
        };
        let p: [f64; 3] = std::array::from_fn(|i| slope(&|own| own.0[i]));
        let r: [[f64; 3]; 3] =
            std::array::from_fn(|i| std::array::from_fn(|k| slope(&|own| own.1[i][k])));
        let back = |column: [f64; 3], row: usize| -> f64 {
            (0..3).map(|i| here.1[i][row] * column[i]).sum()
        };
        let spin = |a: usize, b: usize| back([r[0][b], r[1][b], r[2][b]], a);
        [back(p, 0), back(p, 1), back(p, 2), spin(2, 1), spin(0, 2), spin(1, 0)]
    }

    fn kinetic(&self, q: &[f64; 3], v: &[f64; 3]) -> f64 {
        let mut sum = 0.0;
        for k in 0..3 {
            let centre = |q: &[f64; 3]| follow(&Self::poses(q)[k], &(self.centre, turn(0, 0.0)));
            let own = Self::twist(centre, q, v);
            for i in 0..3 {
                sum += 0.5 * self.masses[k] * own[i] * own[i];
                sum += 0.5 * self.inertias[k][i] * own[3 + i] * own[3 + i];
            }
        }
        let first = Self::twist(|q| Self::poses(q)[1], q, v);
        let seat = ([0.05, 0.1, -0.1], turn(2, 0.4));
        let second = Self::twist(|q| follow(&Self::poses(q)[2], &seat), q, v);
        let all: Vec<f64> = first.into_iter().chain(second).collect();
        for (i, row) in self.water.iter().enumerate() {
            sum += 0.5 * all[i] * row.iter().zip(&all).map(|(a, b)| a * b).sum::<f64>();
        }
        sum
    }

    /// Gravity pulls at the bodies, not at the water.
    fn potential(&self, q: &[f64; 3]) -> f64 {
        let poses = Self::poses(q);
        let height = |k: usize| follow(&poses[k], &(self.centre, turn(0, 0.0))).0[2];
        (0..3).map(|k| self.masses[k] * G * height(k)).sum()
    }

    /// The efforts for a motion by Lagrange: `d/dt dT/dv - dT/dq + dV/dq`.
    fn efforts(&self, q: &[f64; 3], v: &[f64; 3], a: &[f64; 3]) -> [f64; 3] {
        let moved = |list: &[f64; 3], k: usize, by: f64| {
            let mut own = *list;
            own[k] += by;
            own
        };
        let slope = |own: &dyn Fn(f64) -> f64| -> f64 {
            let h = 0.02;
            let pair = |n: f64| own(n * h) - own(-n * h);
            (45.0 * pair(1.0) - 9.0 * pair(2.0) + pair(3.0)) / (60.0 * h)
        };
        std::array::from_fn(|k| {
            let momentum = |q: &[f64; 3], v: &[f64; 3]| {
                0.5 * (self.kinetic(q, &moved(v, k, 1.0)) - self.kinetic(q, &moved(v, k, -1.0)))
            };
            let along = |t: f64| {
                let q = std::array::from_fn(|n| q[n] + t * v[n] + 0.5 * t * t * a[n]);
                momentum(&q, &std::array::from_fn(|n| v[n] + t * a[n]))
            };
            let rest = |x: f64| {
                let q = moved(q, k, x);
                self.kinetic(&q, v) - self.potential(&q)
            };
            slope(&along) - slope(&rest)
        })
    }
}

#[test]
fn a_chain_in_water_agrees_with_lagrange() {
    let chain = Chain::new();
    let own = assembled(&chain.mechanism());
    for (q, v, a) in [
        ([0.1, 0.4, -0.7], [0.0; 3], [0.0; 3]),
        ([0.1, 0.4, -0.7], [0.0; 3], [1.0, -2.0, 0.5]),
        ([-0.3, 1.2, 0.8], [0.7, -1.5, 2.1], [0.3, 1.1, -0.6]),
        ([0.5, -2.0, 2.5], [-1.0, 2.0, 1.5], [-0.8, 0.2, 2.0]),
    ] {
        let state = State { positions: q.to_vec(), velocities: v.to_vec() };
        let expected = chain.efforts(&q, &v, &a);
        let found = own.inverse_dynamics(&state, &a).unwrap();
        all_near(&found, &expected, 2e-7);
        all_near(&own.forward_dynamics(&state, &expected).unwrap(), &a, 2e-6);
        let (kinetic, potential) = own.energy(&state).unwrap();
        near(kinetic, chain.kinetic(&q, &v), 1e-9);
        near(potential, chain.potential(&q), 1e-12);
    }
}

#[test]
fn a_chain_in_water_keeps_its_energy() {
    let own = assembled(&Chain::new().mechanism());
    let begin = own.energy(&own.start()).unwrap();
    let mut run = simulator(&own, precise(1e-9));
    advance(&mut run, 1.5);
    let now = state(&own, &run);
    let (kinetic, potential) = own.energy(&now).unwrap();
    assert!(kinetic > 1.0, "{kinetic}");
    near(kinetic + potential, begin.0 + begin.1, 1e-6);
    // The equations of the solver and the functions for one moment agree.
    let other = march(&own, &[0.0; 3], 1.5, 3000);
    all_near(&now.positions, &other.positions, 1e-6);
    all_near(&now.velocities, &other.velocities, 1e-6);
}

#[test]
fn a_loop_in_water_keeps_its_energy() {
    let mut m = Mechanism::new("linkage");
    let rod = MassProperties::block(2.0, [0.5, 0.05, 0.05]).placed(&Frame::at([0.25, 0.0, 0.0]));
    let hinge = Joint::revolute([0.0, -1.0, 0.0]);
    let (left, right) = (m.body("left", rod), m.body("right", rod));
    m.joint("a", GROUND, left, hinge.clone().starting_at(&[-0.8]));
    m.joint("b", GROUND, right, hinge.on_parent(Frame::at([0.6, 0.0, 0.0])));
    let end = [0.5, 0.0, 0.0];
    m.rod("bar", (left, end), (right, end), 0.55);
    let water = entries(12, &[(3, 3, 4.0), (9, 9, 4.0), (3, 9, 1.0), (3, 5, 0.2), (5, 5, 0.1)]);
    m.added_mass("water", AddedMass::new(&[here(left), here(right)], water));
    let own = assembled(&m);
    let begin = own.energy(&own.start()).unwrap();
    let mut run = simulator(&own, precise(1e-9));
    advance(&mut run, 1.0);
    let now = state(&own, &run);
    let (kinetic, potential) = own.energy(&now).unwrap();
    assert!(kinetic > 0.5, "{kinetic}");
    near(kinetic + potential, begin.0 + begin.1, 1e-6);
    let other = march(&own, &[0.0; 2], 1.0, 2000);
    all_near(&now.positions, &other.positions, 1e-6);
}

/// Contacts and beams see the whole mass, too: each is a spring here.
#[test]
fn stops_and_beams_move_the_water() {
    let mut m = Mechanism::new("bounce");
    let ball = m.body("ball", MassProperties::sphere(2.0, 0.1));
    m.joint("slide", GROUND, ball, Joint::prismatic(UP).starting_at(&[0.1 - 1e-3]));
    m.added_mass("water", AddedMass::new(&[here(ball)], entries(6, &[(3, 3, 1.0)])));
    let soft =
        Contact { stiffness: 3e4, braking: 0.0, friction: 0.0, static_friction: 0.0, creep: 1e-5 };
    m.contact("floor", (GROUND, Shape::Plane), (ball, Shape::Sphere { radius: 0.1 }), soft);
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-9));
    // It swings about where the floor carries it, and does not leave it.
    let middle = 0.1 - 2.0 * G / 3e4;
    let rate = (3e4_f64 / 3.0).sqrt();
    for time in [0.01, 0.017, 0.031] {
        advance(&mut run, time);
        let away = 0.1 - 1e-3 - middle;
        near(value(&run, "slide.q"), middle + away * (rate * time).cos(), 1e-8);
    }

    // A light beam with a load at its end: `w^2 = 3 E I / L^3 / m`.
    let mut m = Mechanism::new("pole");
    m.set_gravity([0.0; 3]);
    let mut light = Material::new(1e9, 0.3, 1e-3);
    light.damping = Some(0.0);
    let stick = Beam::new(1.0, Profile::round(0.01), light).divided(1);
    let pole = m.beam("pole", stick);
    let (foot, _) = m.on_beam(pole, [0.0; 3]);
    let (top, place) = m.on_beam(pole, [1.0, 0.0, 0.0]);
    m.joint("foot", GROUND, foot, Joint::fixed());
    let load = m.body("load", MassProperties::sphere(1.0, 1e-3));
    m.joint("seat", top, load, Joint::spherical().on_parent(Frame::at(place)));
    m.added_mass("water", AddedMass::new(&[here(load)], entries(6, &[(3, 3, 2.0)])));
    m.observe("tip", load, [0.0; 3]);
    m.push_port("push", (load, [0.0; 3]), UP);
    let own = assembled(&m);
    let stiff = 3.0 * 1e9 * std::f64::consts::PI * 1e-8 / 4.0;
    let mut run = common::pushed(&own, &[("push", 1e-3)], precise(1e-8));
    let rate = (stiff / 3.0).sqrt();
    let time = 0.7 * std::f64::consts::PI / rate;
    advance(&mut run, time);
    let sunk = 1e-3 / stiff;
    near(value(&run, "tip.z") / sunk, 1.0 - (rate * time).cos(), 2e-3);
}

/// A float with one or two states in the water.
fn remembering(bodies: usize) -> (Assembled, Memory) {
    let (a, b, c): (Rows, Rows, Rows);
    let mut m = Mechanism::new("wake");
    let mut seats = Vec::new();
    for k in 0..bodies {
        let hull = m.body(["one", "two"][k], MassProperties::sphere(10.0, 0.2));
        let start = 0.1 - 0.15 * f64::from(u8::from(k == 1));
        m.joint(["a", "b"][k], GROUND, hull, Joint::prismatic(UP).starting_at(&[start]));
        let stiff = entries(6, &[(3, 3, 700.0)]);
        let floats = Buoyancy::new(hull, Frame::identity(), stiff);
        m.buoyancy(["float", "other"][k], floats.lifting(10.0 * G));
        seats.push(here(hull));
    }
    a = vec![vec![-2.0, 3.0], vec![-3.0, -0.5]];
    b = (0..2)
        .map(|i| {
            let mut row = vec![0.0; 6 * bodies];
            (0..bodies).for_each(|k| row[6 * k + 2] = [[9.0, 4.0], [-3.0, 5.0]][i][k]);
            row
        })
        .collect();
    // With `c = b'` it can only take energy, since the sum of `a` and `a'` is
    // below zero.
    c = (0..6 * bodies).map(|k| b.iter().map(|row| row[k]).collect()).collect();
    let mut d = vec![vec![0.0; 6 * bodies]; 6 * bodies];
    d[2][2] = 1.5;
    let memory = Memory::new(&seats, a, b, c, d);
    m.memory("wake", memory.clone());
    (assembled(&m), memory)
}

#[test]
fn the_memory_of_the_water_takes_energy() {
    for bodies in [1, 2] {
        let (own, _) = remembering(bodies);
        assert_eq!(own.memory_names(), ["wake.x1", "wake.x2"]);
        // The whole as linear equations: `z' = v`, `10 v' = -700 z - y`,
        // `x' = a x + b v` with `y = b' x + d v`, and the energy `e' = v y`.
        let from = [[9.0, 4.0], [-3.0, 5.0]];
        let rate = |y: &[f64; 7]| {
            let [z1, z2, v1, v2, x1, x2, _] = *y;
            let f1 = 9.0 * x1 - 3.0 * x2 + 1.5 * v1;
            let f2 = if bodies == 2 { 4.0 * x1 + 5.0 * x2 } else { 0.0 };
            let v2_now = if bodies == 2 { v2 } else { 0.0 };
            [
                v1,
                v2_now,
                (-700.0 * z1 - f1) / 10.0,
                (-700.0 * z2 - f2) / 10.0,
                -2.0 * x1 + 3.0 * x2 + from[0][0] * v1 + from[0][1] * v2_now,
                -3.0 * x1 - 0.5 * x2 + from[1][0] * v1 + from[1][1] * v2_now,
                v1 * f1 + v2_now * f2,
            ]
        };
        let mut y = [0.1, if bodies == 2 { -0.05 } else { 0.0 }, 0.0, 0.0, 0.0, 0.0, 0.0];
        let mut run = simulator(&own, precise(1e-10));
        let stored = |now: &State| {
            let (kinetic, potential) = own.energy(now).unwrap();
            kinetic + potential + own.floating_energy(now).unwrap()
        };
        let begin = stored(&own.start());
        let h = 1e-3;
        for part in 1..=4 {
            for _ in 0..500 {
                let ahead = |by: f64, d: &[f64; 7]| std::array::from_fn(|k| y[k] + by * d[k]);
                let a = rate(&y);
                let b = rate(&ahead(h / 2.0, &a));
                let c = rate(&ahead(h / 2.0, &b));
                let d = rate(&ahead(h, &c));
                y = std::array::from_fn(|k| {
                    y[k] + h / 6.0 * (a[k] + 2.0 * b[k] + 2.0 * c[k] + d[k])
                });
            }
            advance(&mut run, 0.5 * f64::from(part));
            near(value(&run, "a.q"), y[0], 1e-7);
            near(value(&run, "wake.x1"), y[4], 1e-6);
            near(value(&run, "wake.power"), rate(&y)[6], 1e-5);
            // What is no longer in the bodies went into the water.
            let now = state(&own, &run);
            near(begin - stored(&now), y[6], 1e-6);
            assert!(y[6] > 0.0);
            // The functions for one moment know the water if they are told.
            let mut known = own.clone();
            let water = known.memory_names();
            let water: Vec<f64> = water.iter().map(|name| value(&run, name)).collect();
            known.remember(&water).unwrap();
            let efforts = vec![0.0; bodies];
            let found = known.forward_dynamics(&now, &efforts).unwrap();
            near(found[0], rate(&y)[2], 1e-5);
            assert!(known.remember(&[1.0]).is_err());
        }
    }
}

#[test]
fn buoyancy_follows_its_energy() {
    // A stiffness that couples everything, away from rest and turned far.
    let stiff: Rows = dense().iter().map(|row| row.iter().map(|x| 40.0 * x).collect()).collect();
    let mut m = Mechanism::new("buoy");
    m.set_gravity([0.0; 3]);
    let hull = m.body("hull", MassProperties::principal(2.0, [0.3, 0.4, 0.5]));
    let start = [0.3, -0.2, 0.5, 0.8, 0.2, -0.3, 0.6];
    let speeds = [0.5, 0.2, -0.4, 0.7, -0.3, 0.6];
    m.joint("free", GROUND, hull, Joint::free().starting_at(&start).moving_at(&speeds));
    let seat = Frame::from_angles([0.1, 0.05, -0.2], [0.2, -0.1, 0.4]);
    let rest = Frame::from_angles([0.2, 0.1, 0.3], [0.05, 0.1, 0.5]);
    m.buoyancy("float", Buoyancy::new(hull, seat, stiff).resting_at(rest).lifting(7.0));
    let own = assembled(&m);
    let whole = |now: &State| own.energy(now).unwrap().0 + own.floating_energy(now).unwrap();
    let begin = whole(&own.start());
    let mut run = simulator(&own, precise(1e-10));
    for time in [0.2, 0.6, 1.0] {
        advance(&mut run, time);
        near(whole(&state(&own, &run)), begin, 1e-6);
    }
    assert!((own.floating_energy(&state(&own, &run)).unwrap() - begin).abs() > 0.1);

    // Turned about the vertical, the forces turn along.
    let forces = |yaw: f64| {
        let mut m = Mechanism::new("buoy");
        m.set_gravity([0.0; 3]);
        let hull = m.body("hull", MassProperties::principal(1.0, [1.0; 3]));
        let place = Frame::identity().turned(UP, yaw).turned([1.0, 0.0, 0.0], 0.1);
        let mut start = vec![0.0, 0.0, 0.2];
        start.extend(place.quaternion());
        m.joint("free", GROUND, hull, Joint::free().starting_at(&start));
        let stiff = entries(6, &[(3, 3, 50.0), (4, 4, 9.0), (5, 5, 30.0), (3, 5, 6.0)]);
        m.buoyancy("float", Buoyancy::new(hull, Frame::identity(), stiff));
        let own = assembled(&m);
        own.forward_dynamics(&own.start(), &[0.0; 6]).unwrap()
    };
    all_near(&forces(2.0), &forces(0.0), 1e-12);
}

/// A hull that rolls, with its centre of mass above the point `at`. Gives the
/// place after some time.
fn rolled(at: f64, stiffness: f64) -> f64 {
    let mut m = Mechanism::new("roll");
    let own = MassProperties::principal(10.0, [2.0, 2.0, 2.0]);
    let hull = m.body("hull", own.placed(&Frame::at([0.0, 0.0, 0.4])));
    let start = [0.0, 0.0, 0.0, 1.0, 1e-4, 0.0, 0.0];
    m.joint("free", GROUND, hull, Joint::free().starting_at(&start));
    let seat = Frame::at([0.0, 0.0, at]);
    let stiff = entries(6, &[(3, 3, 900.0), (4, 4, stiffness), (5, 5, stiffness)]);
    m.buoyancy("lift", Buoyancy::new(hull, seat, stiff).resting_at(seat).lifting(10.0 * G));
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-10));
    advance(&mut run, 1.0);
    value(&run, "free.Q1") / 1e-4
}

#[test]
fn the_weight_counts_once() {
    // About the centre of mass the stiffness of the programs is right.
    let rate = (30.0_f64 / 2.0).sqrt();
    near(rolled(0.4, 30.0), rate.cos(), 1e-5);
    // Elsewhere the moment of the weight, which they have taken off, comes back.
    near(rolled(0.0, 30.0 + 10.0 * G * 0.4), rate.cos(), 1e-5);
}

#[test]
fn two_free_bodies_keep_the_momentum_of_the_whole() {
    let mut m = Mechanism::new("pair");
    m.set_gravity([0.0; 3]);
    let own = MassProperties::principal(1.0, [0.1, 0.2, 0.3]);
    let (first, second) = (m.body("first", own), m.body("second", own));
    let start = [0.3, -0.2, 0.1, 0.9, 0.1, -0.3, 0.2];
    let free = Joint::free();
    m.joint("a", GROUND, first, free.clone().moving_at(&[1.0, -0.5, 0.2, 2.0, -1.0, 3.0]));
    let speeds = [-0.3, 0.8, 0.4, -1.5, 2.0, 1.0];
    m.joint("b", GROUND, second, free.starting_at(&start).moving_at(&speeds));
    let mut water = vec![vec![0.0; 12]; 12];
    for (i, row) in dense().iter().enumerate() {
        for (k, x) in row.iter().enumerate() {
            (water[i][k], water[6 + i][6 + k]) = (*x, 0.8 * x);
            // The part between the bodies is not symmetric by itself.
            let between = 0.3 * x + 0.02 * f64::from(u8::from(i > k));
            (water[i][6 + k], water[6 + k][i]) = (between, between);
        }
    }
    m.added_mass("water", AddedMass::new(&[here(first), here(second)], water));
    let own = assembled(&m);
    let begin = own.start();
    let (kinetic, momentum) = (own.energy(&begin).unwrap().0, own.momentum(&begin).unwrap());
    let mut run = simulator(&own, precise(1e-10));
    advance(&mut run, 2.0);
    let now = state(&own, &run);
    near(own.energy(&now).unwrap().0, kinetic, 1e-6);
    let later = own.momentum(&now).unwrap();
    all_near(&later.linear, &momentum.linear, 1e-6);
    all_near(&later.angular, &momentum.angular, 1e-6);
    assert!((now.velocities[0] - 1.0).abs() > 0.1, "{now:?}");
}

#[test]
fn a_weld_carries_the_force_of_the_water() {
    let mut m = Mechanism::new("weld");
    m.set_gravity([0.0; 3]);
    let ball = MassProperties::sphere(1.0, 0.1);
    let [deck, float, other] = ["deck", "float", "other"].map(|name| m.body(name, ball));
    m.joint("slide", GROUND, deck, Joint::prismatic(UP));
    let weld = m.joint("weld", deck, float, Joint::fixed());
    m.joint("beside", GROUND, other, Joint::prismatic(UP));
    m.sense_force("bolt", weld);
    let water = entries(12, &[(3, 3, 2.0), (9, 9, 3.0), (3, 9, -1.0)]);
    m.added_mass("water", AddedMass::new(&[here(float), here(other)], water));
    m.push_port("push", (deck, [0.0; 3]), UP);
    let own = assembled(&m);
    let mut run = common::pushed(&own, &[("push", 10.0)], precise(1e-9));
    advance(&mut run, 0.5);
    // 4 a - c = 10 and 4 c = a, and the bolt moves 3 a - c.
    let (a, c) = (8.0 / 3.0, 2.0 / 3.0);
    near(value(&run, "slide.v"), 0.5 * a, 1e-8);
    near(value(&run, "beside.v"), 0.5 * c, 1e-8);
    near(value(&run, "bolt.fz"), 3.0 * a - c, 1e-7);
}

#[test]
fn a_memory_acts_where_it_is_placed() {
    let mut m = Mechanism::new("keel");
    m.set_gravity([0.0; 3]);
    let hull = m.body("hull", MassProperties::principal(1.0, [1.0; 3]));
    // Turning about y, a point 1 m above moves along x of the hull, which is -y
    // of the turned axes there.
    let free = Joint::free().moving_at(&[0.0, 0.0, 0.0, 0.0, 2.0, 0.0]);
    m.joint("free", GROUND, hull, free);
    let seat = Frame::at([0.0, 0.0, 1.0]).turned(UP, std::f64::consts::FRAC_PI_2);
    let none = || vec![Vec::new(); 6];
    let damping = |list: &[(usize, usize, f64)]| {
        Memory::new(&[(hull, seat)], vec![], vec![], none(), entries(6, list))
    };
    m.memory("across", damping(&[(2, 2, 3.0)]));
    m.memory("ahead", damping(&[(1, 1, 50.0)]));
    let own = assembled(&m);
    let found = own.forward_dynamics(&own.start(), &[0.0; 6]).unwrap();
    all_near(&found, &[-6.0, 0.0, 0.0, 0.0, -6.0, 0.0], 1e-12);
}

/// The message about a mechanism with one mistake.
fn mistake(change: impl Fn(&mut Mechanism, BodyId, BodyId)) -> String {
    let mut m = Mechanism::new("wrong");
    let (float, spar) = (
        m.body("float", MassProperties::sphere(10.0, 0.5)),
        m.body("spar", MassProperties::sphere(10.0, 0.5)),
    );
    m.joint("a", GROUND, float, Joint::free());
    m.joint("b", GROUND, spar, Joint::free());
    change(&mut m, float, spar);
    text(&m.assemble().unwrap_err())
}

#[test]
fn mistakes_name_the_bodies() {
    let mass = |m: &mut Mechanism, seats: &[BodyId], rows: Rows| {
        let seats: Vec<_> = seats.iter().map(|own| here(*own)).collect();
        m.added_mass("water", AddedMass::new(&seats, rows));
    };
    let found = mistake(|m, float, _| mass(m, &[float], entries(6, &[(3, 3, -10.1)])));
    assert!(found.contains("the mass of `float` together with"), "{found}");
    // Less than nothing is possible as long as the sum is not.
    let mut fine = Mechanism::new("fine");
    let ball = fine.body("ball", MassProperties::sphere(10.0, 0.5));
    fine.joint("free", GROUND, ball, Joint::free());
    mass(&mut fine, &[ball], entries(6, &[(3, 3, -9.0)]));
    let own = assembled(&fine);
    let found = own.forward_dynamics(&own.start(), &[0.0; 6]).unwrap();
    near(found[2], -10.0 * G, 1e-11);

    let pair = entries(12, &[(3, 3, 1.0), (9, 9, 1.0), (3, 9, 11.5)]);
    let found = mistake(|m, float, spar| mass(m, &[float, spar], pair.clone()));
    assert!(found.contains("`float` and `spar`"), "{found}");

    let mut uneven = entries(6, &[(1, 1, 2.0), (1, 5, 0.3), (5, 5, 1.0)]);
    uneven[4][0] = 0.4;
    let found = mistake(|m, float, _| mass(m, &[float], uneven.clone()));
    assert!(found.contains("between surge of `float` and pitch of `float`"), "{found}");
    assert!(found.contains("0.3 and 0.4") && found.contains("symmetric = true"), "{found}");
    let mut even = Mechanism::new("even");
    let ball = even.body("ball", MassProperties::sphere(10.0, 0.5));
    even.joint("slide", GROUND, ball, Joint::free());
    even.added_mass("water", AddedMass::new(&[here(ball)], uneven).made_symmetric());
    let mut run = State { ..assembled(&even).start() };
    run.velocities = vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let kinetic = 0.5 * (12.0 + (0.4 * 10.0 * 0.25 + 1.0)) + 0.35;
    near(assembled(&even).energy(&run).unwrap().0, kinetic, 1e-12);

    // The lift would push to the side.
    let tilted = |m: &mut Mechanism, float: BodyId, angles: [f64; 3]| {
        let lift = Buoyancy::new(float, Frame::identity(), entries(6, &[])).lifting(100.0);
        m.buoyancy("lift", lift.resting_at(Frame::from_angles([0.0; 3], angles)));
    };
    for angles in [[0.02, 0.0, 0.0], [0.0, -0.02, 1.0], [std::f64::consts::PI, 0.0, 0.0]] {
        let found = mistake(|m, float, _| tilted(m, float, angles));
        assert!(found.contains("`lift` does not point upwards at rest"), "{found}");
    }
    let mut turned = Mechanism::new("turned");
    let ball = turned.body("ball", MassProperties::sphere(10.0, 0.5));
    turned.joint("free", GROUND, ball, Joint::free());
    tilted(&mut turned, ball, [0.0, 0.0, 2.0]);
    assembled(&turned);

    let six = entries(6, &[]);
    let found = mistake(|m, _, _| mass(m, &[GROUND], six.clone()));
    assert!(found.contains("not for the ground"), "{found}");
    let found = mistake(|m, float, _| mass(m, &[float, float], entries(12, &[])));
    assert!(found.contains("twice"), "{found}");
    let found = mistake(|m, float, spar| mass(m, &[float, spar], six.clone()));
    assert!(found.contains("12 rows of 12 numbers"), "{found}");
    let found = mistake(|m, _, _| mass(m, &[], Vec::new()));
    assert!(found.contains("needs a body"), "{found}");
    let found = mistake(|m, float, _| mass(m, &[float], entries(6, &[(1, 1, f64::NAN)])));
    assert!(found.contains("not finite"), "{found}");
    let found = mistake(|m, _, _| {
        let pole = m.beam("pole", Beam::new(1.0, Profile::round(0.1), Material::steel()));
        let (end, _) = m.on_beam(pole, [1.0, 0.0, 0.0]);
        m.joint("clamp", GROUND, end, Joint::fixed());
        mass(m, &[end], six.clone());
    });
    assert!(found.contains("the beam `pole`") && found.contains("fix a body"), "{found}");
    let found = mistake(|m, float, _| {
        let empty = || vec![Vec::new(); 6];
        m.memory("wake", Memory::new(&[here(float)], vec![], vec![], empty(), empty()));
    });
    assert!(found.contains("the matrix d of `wake` needs 6 rows of 6"), "{found}");
}

/// Water alone can be the inertia of a body.
#[test]
fn a_body_without_mass_moves_its_water() {
    let mut m = Mechanism::new("skin");
    let hull = m.body("hull", MassProperties::NONE);
    m.joint("slide", GROUND, hull, Joint::prismatic(UP));
    m.push_port("push", (hull, [0.0; 3]), UP);
    let missing = text(&m.assemble().unwrap_err());
    assert!(missing.contains("nothing with mass"), "{missing}");
    m.added_mass("water", AddedMass::new(&[here(hull)], entries(6, &[(3, 3, 4.0)])));
    let own = assembled(&m);
    let mut run = common::pushed(&own, &[("push", 2.0)], precise(1e-9));
    advance(&mut run, 1.0);
    near(value(&run, "slide.v"), 0.5, 1e-9);
}
