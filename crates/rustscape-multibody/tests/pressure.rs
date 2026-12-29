//! The pressure of water on the real surface of bodies, against closed forms.
#![cfg(feature = "water")]
#![allow(clippy::many_single_char_names)]

mod common;

use std::f64::consts::PI;

use common::{advance, assembled, near, precise, simulator, text, value};
use rustscape_multibody::{
    BodyId, Buoyancy, Frame, Joint, MassProperties, Mechanism, Mesh, Pressure, Shape, Solid, Waves,
};
use rustscape_waves::{Harmonic, Sea, Wave, wave_number};

const RHO: f64 = 1000.0;
const G: f64 = 9.80665;
const GROUND: BodyId = BodyId::GROUND;

type Load = ([f64; 3], [f64; 3]);

/// A free body of 1 kg and 1 kg m^2 at a place, whose accelerations are its loads.
fn free(at: Frame) -> (Mechanism, BodyId) {
    let mut m = Mechanism::new("m");
    let body = m.body("own", MassProperties::principal(1.0, [1.0; 3]));
    m.joint("free", GROUND, body, Joint::free().on_parent(at));
    (m, body)
}

/// The force of the water along the axes of the place, and the moment.
fn loads(m: &Mechanism, at: &Frame) -> Load {
    let own = assembled(m);
    let a = own.forward_dynamics(&own.start(), &[0.0; 6]).unwrap();
    let weight = at.inverse().direction(&[0.0, 0.0, G]);
    ([a[0] + weight[0], a[1] + weight[1], a[2] + weight[2]], [a[3], a[4], a[5]])
}

fn held(solid: impl Into<Solid>, at: Frame, panels: usize) -> Load {
    let (mut m, body) = free(at);
    m.pressure("water", Pressure::new(body, solid, RHO).with_panels(panels));
    loads(&m, &at)
}

/// The volume of a ball below a surface that is `z` above its centre.
fn cap(r: f64, z: f64) -> f64 {
    let depth = (r + z).clamp(0.0, 2.0 * r);
    PI * depth * depth * (3.0 * r - depth) / 3.0
}

#[test]
fn a_ball_at_any_depth() {
    let r = 2.0;
    let whole = RHO * G * cap(r, r);
    for (panels, tolerance) in [(120, 0.004), (200, 0.002), (800, 0.0005)] {
        let mut most = 0.0_f64;
        for step in -12..=12 {
            let z = 0.2 * f64::from(step);
            let (force, moment) =
                held(Shape::Sphere { radius: r }, Frame::at([3.0, 1.0, -z]), panels);
            let apart = (force[2] - RHO * G * cap(r, z)) / whole;
            most = most.max(apart.abs());
            for x in [force[0], force[1], moment[0], moment[1], moment[2]] {
                near(x, 0.0, 1e-9 * whole);
            }
            // Under water it is that of the whole volume, and none above.
            if z.abs() > 2.1 {
                near(apart, 0.0, 1e-11);
            }
        }
        println!("ball with {panels} panels: {most:.5} of its largest lift");
        assert!(most < tolerance, "{panels}: {most}");
    }
}

/// The force and the moment about the middle of the surface that a body with
/// straight sides feels there when it tilts by an angle about y. It has the area
/// `area` and the moment of area `second` in the plane of the surface.
fn tilted(area: f64, second: f64, draft: f64, angle: f64) -> [f64; 3] {
    let t = angle.tan();
    let volume = area * draft;
    // The middle of the water that it displaces, as the body sees it.
    let x = t * second / volume;
    let z = (t * t * second / 2.0 - draft * draft * area / 2.0) / volume;
    let lift = RHO * G * volume;
    // Upwards is (-sin, 0, cos) for the body.
    [-lift * angle.sin(), lift * angle.cos(), lift * (-z * angle.sin() - x * angle.cos())]
}

#[test]
fn a_block_and_a_cylinder_that_tilt() {
    let (b, l, h, draft) = (3.0, 5.0, 4.0, 1.7);
    // The origin of the body is in the middle of the water line.
    let middle = Frame::at([0.0, 0.0, h / 2.0 - draft]);
    let r = 1.5;
    let block = (Shape::Block { size: [b, l, h] }, b * l, l * b * b * b / 12.0, 1e-9);
    let round = (Shape::Cylinder { radius: r, height: h }, PI * r * r, PI * r.powi(4) / 4.0, 1e-3);
    for (shape, area, second, tolerance) in [block, round] {
        for angle in [0.0, 0.1, 0.4, -0.7] {
            let at = Frame::identity().turned([0.0, 1.0, 0.0], angle);
            let (force, moment) = held(shape.clone().at(middle), at, 200);
            let known = tilted(area, second, draft, angle);
            let lift = RHO * G * area * draft;
            println!("{area} at {angle}: {force:?} {moment:?} {known:?}");
            near(force[0], known[0], tolerance * lift);
            near(force[2], known[1], tolerance * lift);
            near(moment[1], known[2], tolerance * lift * r);
            near(force[1], 0.0, 1e-9 * lift);
        }
    }
}

/// A ball of many small triangles, as from a drawing.
fn fine(r: f64, rows: u32) -> Mesh {
    let ring = 2 * rows;
    let mut corners = Vec::new();
    for i in 0..=rows {
        for k in 0..ring {
            let (a, b) =
                (PI * f64::from(i) / f64::from(rows), 2.0 * PI * f64::from(k) / f64::from(ring));
            corners.push([r * a.sin() * b.cos(), r * a.sin() * b.sin(), r * a.cos()]);
        }
    }
    let mut triangles = Vec::new();
    for i in 0..rows {
        for k in 0..ring {
            let at = |i: u32, k: u32| (i * ring + k % ring) as usize;
            triangles.push([at(i, k), at(i + 1, k), at(i + 1, k + 1)]);
            triangles.push([at(i, k), at(i + 1, k + 1), at(i, k + 1)]);
        }
    }
    Mesh::new("ball.stl", corners, triangles).unwrap()
}

#[test]
fn the_number_of_triangles_hardly_matters() {
    let mesh = fine(2.0, 60);
    let volume = mesh.mass_properties(1.0).unwrap().mass;
    for z in [-1.2, -0.3, 0.0, 0.5, 1.5, 4.0] {
        let at = Frame::at([0.0, 0.0, -z]);
        let exact = held(Shape::Mesh(mesh.clone()), at, 5000).0[2];
        for panels in [120, 200, 400] {
            let (force, moment) = held(Shape::Mesh(mesh.clone()), at, panels);
            let whole = RHO * G * volume;
            println!("{z} {panels}: {:.5}", (force[2] - RHO * G * cap(2.0, z)) / whole);
            near(force[2], exact, 0.012 * whole);
            near(moment[0].hypot(moment[1]), 0.0, 0.012 * whole);
        }
    }
    // Edges and corners stay where they are.
    let mut corners = Vec::new();
    let mut triangles = Vec::new();
    for axis in 0..3_usize {
        for side in [-1.0, 1.0] {
            let first = corners.len();
            for i in 0..=20_i32 {
                for k in 0..=20_i32 {
                    let mut p = [0.0; 3];
                    p[axis] = side;
                    p[(axis + 1) % 3] = 0.1 * f64::from(i - 10);
                    p[(axis + 2) % 3] = 0.1 * side * f64::from(k - 10);
                    corners.push(p);
                }
            }
            for i in 0..20 {
                for k in 0..20 {
                    let at = |i: usize, k: usize| first + 21 * i + k;
                    triangles.push([at(i, k), at(i + 1, k), at(i + 1, k + 1)]);
                    triangles.push([at(i, k), at(i + 1, k + 1), at(i, k + 1)]);
                }
            }
        }
    }
    let cube = Mesh::new("cube.stl", corners, triangles).unwrap();
    let at = Frame::from_angles([0.0, 0.0, 0.3], [0.3, 0.2, 0.0]);
    let found = held(Shape::Mesh(cube), at, 200);
    let known = held(Shape::Block { size: [2.0; 3] }, at, 200);
    println!("cube {found:?} {known:?}");
    for k in 0..3 {
        near(found.0[k], known.0[k], 0.005 * RHO * G * 8.0);
        near(found.1[k], known.1[k], 0.005 * RHO * G * 8.0);
    }
}

/// A round body from the radii at some heights, with a given number of sides.
fn round(line: &[[f64; 2]], sides: usize) -> Mesh {
    let mut corners = Vec::new();
    for [r, z] in line {
        for k in 0..sides {
            let (sine, cosine) = (2.0 * PI * common_float(k) / common_float(sides)).sin_cos();
            corners.push([r * cosine, r * sine, *z]);
        }
    }
    let mut triangles = Vec::new();
    for row in 0..line.len() - 1 {
        for k in 0..sides {
            let at = |row: usize, k: usize| sides * row + k % sides;
            triangles.push([at(row, k), at(row, k + 1), at(row + 1, k + 1)]);
            triangles.push([at(row, k), at(row + 1, k + 1), at(row + 1, k)]);
        }
    }
    let last = sides * (line.len() - 1);
    for (z, first, turned) in [(line[0][1], 0, true), (line[line.len() - 1][1], last, false)] {
        corners.push([0.0, 0.0, z]);
        for k in 0..sides {
            let (a, b) = (first + k, first + (k + 1) % sides);
            let middle = corners.len() - 1;
            triangles.push(if turned { [b, a, middle] } else { [a, b, middle] });
        }
    }
    Mesh::new("round.stl", corners, triangles).unwrap()
}

/// A plate, a slender tube, and a spar with a plate at its lower end, all with
/// more triangles than allowed.
#[test]
fn a_simpler_surface_keeps_thin_parts_and_its_centre() {
    let tube: Vec<[f64; 2]> = (0..=30).map(|k| [2.0, f64::from(k) - 15.0]).collect();
    let mut spar = vec![[15.0, -9.0], [15.0, -8.0]];
    spar.extend((0..=14).map(|k| [3.0, 2.0 * f64::from(k) - 8.0]));
    let plate = vec![[10.0, -0.5], [10.0, 0.5]];
    let shapes = [
        ("plate", plate, 96, [200, 400]),
        ("tube", tube, 96, [200, 400]),
        ("spar", spar, 37, [800, 1000]),
    ];
    for (name, line, sides, numbers) in shapes {
        let mesh = round(&line, sides);
        let volume = mesh.mass_properties(1.0).unwrap();
        let (lift, middle) = (RHO * G * volume.mass, volume.centre);
        for panels in numbers {
            // Completely under water, the moment is that of the centre.
            let at = Frame::at([0.0, 0.0, -50.0]);
            let (force, moment) = held(Shape::Mesh(mesh.clone()), at, panels);
            println!("{name} {panels}: {:?}", moment.map(|x| x / lift));
            near(force[2], lift, 1e-9 * lift);
            near(moment[0], middle[1] * lift, 1e-9 * lift);
            near(moment[1], -middle[0] * lift, 1e-9 * lift);
        }
    }
}

fn wave(frequency: f64, amplitude: f64, phase: f64, direction: f64) -> Wave {
    Wave { frequency, amplitude, phase, direction }
}

#[test]
fn a_small_body_feels_the_acceleration_of_the_water() {
    // Deep and shallow water, and a wave that goes aside.
    for depth in [f64::INFINITY, 12.0] {
        for phase in [0.0, 1.0, 2.5] {
            let (w, a, way) = (0.9, 0.7, 0.6_f64);
            let place = [4.0, -3.0, -5.0];
            let (mut m, body) = free(Frame::at(place));
            m.waves("sea", Waves::new(&Sea::of(vec![wave(w, a, phase, way)], depth, G)));
            m.pressure("water", Pressure::new(body, Shape::Sphere { radius: 0.1 }, RHO));
            let (force, _) = loads(&m, &Frame::at(place));
            let k = wave_number(w, depth, G);
            let volume = cap(0.1, 0.1);
            let (up, over) = if depth.is_finite() {
                let high = k * (place[2] + depth);
                (high.sinh() / (k * depth).cosh(), high.cosh() / (k * depth).cosh())
            } else {
                ((k * place[2]).exp(), (k * place[2]).exp())
            };
            let turn = phase - k * (place[0] * way.cos() + place[1] * way.sin());
            // The pressure is rho g a over cos(turn), and the force its slope.
            let size = RHO * G * a * k * volume;
            let known = [
                -size * over * turn.sin() * way.cos(),
                -size * over * turn.sin() * way.sin(),
                -size * up * turn.cos(),
            ];
            near(force[0], known[0], 1e-3 * size);
            near(force[1], known[1], 1e-3 * size);
            near(force[2] - RHO * G * volume, known[2], 1e-3 * size);
        }
    }
}

/// A body that rises from the deep, or dives, feels the waves of the depth where it
/// is, as one that rests there.
#[test]
fn waves_are_those_of_the_real_depth() {
    let one = Sea::of(vec![wave(1.2, 1.0, 0.3, 0.0)], f64::INFINITY, G);
    let part = |k: u32| {
        let x = f64::from(k);
        wave(0.5 + 0.008 * x, 0.1 * (-0.01 * x).exp(), 2.4 * x * x, 0.0)
    };
    let many = Sea::of((0..200).map(part).collect(), f64::INFINITY, G);
    let r = 3.0;
    let whole = RHO * G * cap(r, r);
    for sea in [&one, &many] {
        let force = |rest: f64, now: f64| {
            let (mut m, body) = free(Frame::at([0.0, 0.0, rest]));
            m.waves("sea", Waves::new(sea));
            m.pressure("water", Pressure::new(body, Shape::Sphere { radius: r }, RHO));
            let own = assembled(&m);
            let mut state = own.start();
            state.positions[2] += now - rest;
            own.forward_dynamics(&state, &[0.0; 6]).unwrap()
        };
        for (rest, now) in [(-120.0, -2.0), (-30.0, -2.0), (-2.0, -10.0), (-2.0, -20.0)] {
            let (found, known) = (force(rest, now), force(now, now));
            println!("{rest} to {now}: {found:?} {known:?}");
            near(found[0], known[0], 3e-4 * whole);
            near(found[2], known[2], 3e-4 * whole);
        }
    }
}

#[test]
fn a_post_stands_deeper_in_a_crest() {
    // A thin post through the surface of a long wave: as if the surface were flat.
    let (w, a) = (0.3, 2.0);
    let k = wave_number(w, f64::INFINITY, G);
    let post = || Shape::Cylinder { radius: 0.2, height: 10.0 };
    for (phase, height) in [(0.0, a), (PI, -a)] {
        let (mut m, body) = free(Frame::identity());
        m.waves("sea", Waves::new(&Sea::of(vec![wave(w, a, phase, 0.0)], f64::INFINITY, G)));
        m.pressure("water", Pressure::new(body, post(), RHO).with_panels(400));
        let (force, _) = loads(&m, &Frame::identity());
        // Only the pressure on the lower end pushes upwards.
        let known = RHO * G * PI * 0.04 * (5.0 + height * (-5.0 * k).exp());
        near(force[2], known, 2e-3 * known);
    }
}

/// The part that is counted in the pressure is taken off the forces of the waves,
/// so that small waves do what the table says.
#[test]
fn small_waves_push_as_their_table_says() {
    let a = 1e-4;
    let sea = Sea::of(vec![wave(0.8, a, 0.4, 0.3), wave(1.3, a, 2.0, 0.3)], 30.0, G);
    let force = |n: usize, k: usize| Harmonic {
        frequency: sea.waves[k].frequency,
        amplitude: a * 1e4 * common_float(n + 1),
        phase: common_float(n * (k + 1)),
    };
    let forces: Vec<Vec<Harmonic>> =
        (0..6).map(|n| (0..2).map(|k| force(n, k)).collect()).collect();
    // The body does not rest at the origin, and its forces act at a point aside.
    let rest = Frame::at([2.0, 1.0, -0.5]);
    let point = [0.4, -0.2, 0.3];
    let shape = || Shape::Cylinder { radius: 3.0, height: 4.0 };
    let (mut m, body) = free(rest);
    m.pressure("water", Pressure::new(body, shape(), RHO));
    let still = loads(&m, &rest);
    m.waves("sea", Waves::new(&sea).pushing(&[(body, point)], &forces));
    let moved = loads(&m, &rest);
    let known: Vec<f64> = forces.iter().map(|own| Harmonic::sum(own, 0.0)).collect();
    let arm = [
        point[1] * known[2] - point[2] * known[1],
        point[2] * known[0] - point[0] * known[2],
        point[0] * known[1] - point[1] * known[0],
    ];
    for k in 0..3 {
        near(moved.0[k] - still.0[k], known[k], 1e-2);
        near(moved.1[k] - still.1[k], known[k + 3] + arm[k], 1e-2);
    }
    // With forces of the scattered waves alone, nothing is taken off.
    let (mut m, body) = free(rest);
    m.waves("sea", Waves::new(&sea).pushing(&[(body, point)], &forces));
    m.pressure("water", Pressure::new(body, shape(), RHO).with_scattered_waves());
    let whole = loads(&m, &rest);
    assert!((whole.0[2] - moved.0[2]).abs() > 1.0);
}

fn common_float(x: usize) -> f64 {
    u32::try_from(x).map(f64::from).unwrap()
}

/// Without waves and damping, a ball that bobs keeps its energy, also when it
/// leaves the water and dives.
#[test]
fn a_ball_that_bobs_keeps_its_energy() {
    let r = 1.0;
    let mass = RHO * cap(r, 0.0);
    let mut m = Mechanism::new("m");
    let ball = m.body("ball", MassProperties::sphere(mass, r));
    let joint = Joint::prismatic([0.0, 0.0, 1.0]).starting_at(&[1.6]);
    m.joint("up", GROUND, ball, joint);
    m.pressure("water", Pressure::new(ball, Shape::Sphere { radius: r }, RHO));
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-8));
    // The work of the lift from far above down to a height.
    let work = |z: f64| {
        let d = (r - z).clamp(0.0, 2.0 * r);
        let deeper = (r - z - 2.0 * r).max(0.0) * cap(r, r);
        RHO * G * (PI * (r * d.powi(3) / 3.0 - d.powi(4) / 12.0) + deeper)
    };
    let start = mass * G * 1.6;
    let (mut low, mut high, mut spread) = (f64::INFINITY, f64::NEG_INFINITY, 0.0_f64);
    for step in 1..=600 {
        advance(&mut run, 0.05 * f64::from(step));
        let (z, v) = (value(&run, "up.q"), value(&run, "up.v"));
        (low, high) = (low.min(z), high.max(z));
        spread = spread.max((0.5 * mass * v * v + mass * G * z + work(z) - start).abs() / start);
        if step > 500 {
            // It still comes back to the height from which it fell.
            near(high, 1.6, 1e-3);
        }
    }
    println!("from {low} to {high}, energy within {spread}");
    assert!(low < -1.2 && spread < 0.01, "{low} {spread}");
}

#[test]
fn mistakes_have_messages() {
    let wrong = |shape: Shape, change: fn(Pressure) -> Pressure, words: &str| {
        let (mut m, body) = free(Frame::identity());
        m.pressure("water", change(Pressure::new(body, shape, RHO)));
        let found = text(&m.assemble().unwrap_err());
        assert!(found.contains(words), "{found}");
    };
    let ball = Shape::Sphere { radius: 1.0 };
    wrong(Shape::Plane, |own| own, "a plane has no volume");
    wrong(ball.clone(), |own| own.with_panels(7), "32 to 5000 panels, not 7");
    let corners = vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let open = Mesh::new("open.stl", corners, vec![[0, 2, 1], [0, 1, 3], [1, 2, 3]]).unwrap();
    wrong(Shape::Mesh(open), |own| own, "open.stl");

    // The linear buoyancy may only say where the body rests.
    let twice = |lift: f64, heave: f64| {
        let (mut m, body) = free(Frame::identity());
        let mut matrix = vec![vec![0.0; 6]; 6];
        (matrix[0][0], matrix[2][2]) = (10.0, heave);
        m.buoyancy("lift", Buoyancy::new(body, Frame::identity(), matrix).lifting(lift));
        m.pressure("water", Pressure::new(body, Shape::Sphere { radius: 1.0 }, RHO));
        m.assemble().map(|_| ()).map_err(|errors| text(&errors))
    };
    assert!(twice(0.0, 0.0).is_ok());
    for (lift, heave) in [(1.0, 0.0), (0.0, 1.0)] {
        assert!(twice(lift, heave).unwrap_err().contains("counts twice"));
    }
}
