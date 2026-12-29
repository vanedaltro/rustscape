//! Mechanisms in text and in Rust, of which every result is compared, and the
//! energy of those that nothing drives.

use std::collections::BTreeSet;

use rustscape::Expr;
use rustscape::multibody::{
    AddedMass, BodyId, Buoyancy, Cable, Contact, Curve, Drag, Frame, Joint, Knot, Limits,
    MassProperties, Mechanism, Memory, Mooring, MooringLine, MooringTable, Morison, Pressure, Rope,
    Shape, Waves,
};
use rustscape::session::{CompileOptions, Options, Project, Simulation};
use rustscape::waves::{Harmonic, Sea, Wave};

const GROUND: BodyId = BodyId::GROUND;
const O: [f64; 3] = [0.0; 3];
const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const Z: [f64; 3] = [0.0, 0.0, 1.0];

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame::at([x, y, z])
}

fn run(project: &Project, name: &str, time: f64) -> Simulation {
    let model = project.model(Some(name), &[]).unwrap_or_else(|error| panic!("{error}"));
    let model = model.compile(&CompileOptions::default()).unwrap();
    let options = Options { rtol: 1e-9, atol: 1e-9, ..Options::until(time) };
    let mut run = model.simulate(&options).unwrap();
    run.run().unwrap_or_else(|error| panic!("{error}"));
    run
}

/// Runs both and compares the last values of everything that they record.
fn same(text: &str, built: Mechanism, time: f64) {
    let name = built.name().to_owned();
    let written = Project::from_text(&format!("{name}.scape"), text);
    let mut other = Project::new();
    other.add_mechanism(built);
    let [written, other] = [run(&written, &name, time), run(&other, &name, time)];
    let names = |run: &Simulation| -> BTreeSet<String> {
        run.results().columns().iter().map(|own| own.name.clone()).collect()
    };
    assert_eq!(names(&written), names(&other), "{name}");
    assert!(names(&written).len() > 3, "{name}");
    for own in names(&written) {
        let [a, b] = [&written, &other].map(|run| run.value(&own, None).unwrap());
        assert!((a - b).abs() <= 1e-8 * (1.0 + b.abs()), "{name}: {own} is {a}, not {b}");
    }
}

#[test]
fn a_machine_is_the_same_in_text_and_in_rust() {
    let text = "mechanism machine
        bodies
            ground = world(gravity = {[0.5 0 -9], 'm/s^2'});
            slide = block({2, 'kg'}, {[0.1 0.2 0.3], 'm'}, at = {[0.05 0 0], 'm'}, turn = {[10 20 30], 'deg'});
            wheel = cylinder({1, 'kg'}, {0.1, 'm'}, {0.05, 'm'}, turn = {[90 0 0], 'deg'});
            pulley = tube({1.5, 'kg'}, {0.1, 'm'}, {0.2, 'm'}, {0.05, 'm'});
            nut = general({3, 'kg'}, {[0.02 0.03 0.04], 'kg*m^2'}, center = {[0.01 0.02 0], 'm'},
                products = {[0.001 0.002 0.003], 'kg*m^2'});
            pod = capsule({0.7, 'kg'}, {0.03, 'm'}, {0.2, 'm'});
        end
        joints
            rail = prismatic(ground, slide, [1 1 0], on_parent = {[0 0 1], 'm'}, turn_parent = {[0 10 20], 'deg'},
                stiffness = {40, 'N/m'}, rest = {5, 'cm'}, damping = {2, 'N*s/m'});
            axle = revolute(slide, wheel, [0 1 0], start = {30, 'deg'}, on_child = {[0 0.01 0], 'm'});
            shaft = revolute(ground, pulley, [0 1 0], speed = {2, 'rad/s'}, lower = {-9, 'rad'});
            thread = screw(ground, nut, [0 0 1], {-30, 'mm'}, damping2 = {0.1, 'N*m*s/rad'});
            neck = universal(slide, pod, [1 0 0], [0 1 0], turn_child = {[0 0 5], 'deg'},
                start1 = {0.2, 'rad'}, speed2 = {1, 'rad/s'}, stiffness2 = {3, 'N*m/rad'});
        end
        constraints
            mesh = rack(rail, axle, {0.1, 'm'}, offset = {2, 'cm'});
            band = belt(shaft, axle, {0.2, 'm'}, {0.05, 'm'}, crossed = true);
        end
        sensors
            tip = point(pod, {[0 0 0.1], 'm'}, acceleration = true);
            seat = force(neck);
        end
    end";
    let mut m = Mechanism::new("machine");
    m.set_gravity([0.5, 0.0, -9.0]);
    let degrees = |angles: [f64; 3]| Frame::from_angles(O, angles.map(f64::to_radians));
    let slide = MassProperties::block(2.0, [0.1, 0.2, 0.3]);
    let slide =
        m.body("slide", slide.placed(&at(0.05, 0.0, 0.0).then(&degrees([10.0, 20.0, 30.0]))));
    let wheel = MassProperties::cylinder(1.0, 0.1, 0.05).placed(&degrees([90.0, 0.0, 0.0]));
    let wheel = m.body("wheel", wheel);
    let pulley = m.body("pulley", MassProperties::tube(1.5, 0.1, 0.2, 0.05));
    let mut nut = MassProperties::principal(3.0, [0.02, 0.03, 0.04]);
    nut.inertia = [[0.02, 0.001, 0.003], [0.001, 0.03, 0.002], [0.003, 0.002, 0.04]];
    nut.centre = [0.01, 0.02, 0.0];
    let nut = m.body("nut", nut);
    let pod = m.body("pod", MassProperties::capsule(0.7, 0.03, 0.2));
    let rail = Joint::prismatic([1.0, 1.0, 0.0])
        .on_parent(at(0.0, 0.0, 1.0).then(&degrees([0.0, 10.0, 20.0])))
        .sprung(40.0, 0.05)
        .damped(2.0);
    let rail = m.joint("rail", GROUND, slide, rail);
    let axle =
        Joint::revolute(Y).starting_at(&[30.0_f64.to_radians()]).on_child(at(0.0, 0.01, 0.0));
    let axle = m.joint("axle", slide, wheel, axle);
    let shaft = Joint::revolute(Y).moving_at(&[2.0]).limited(Limits::new(-9.0, f64::INFINITY));
    let shaft = m.joint("shaft", GROUND, pulley, shaft);
    let turned = rustscape::multibody::Law { damping: 0.1, ..Default::default() };
    m.screw("thread", GROUND, nut, Joint::cylindrical(Z).with(1, turned), -0.03);
    let sprung = rustscape::multibody::Law { stiffness: 3.0, ..Default::default() };
    let neck = Joint::universal(X, Y)
        .on_child(degrees([0.0, 0.0, 5.0]))
        .starting_at(&[0.2, 0.0])
        .moving_at(&[0.0, 1.0])
        .with(1, sprung);
    let neck = m.joint("neck", slide, pod, neck);
    m.rack("mesh", rail, axle, 0.1, 0.02);
    m.belt("band", (shaft, 0.2), (axle, 0.05), true);
    m.sense("tip", pod, [0.0, 0.0, 0.1]);
    m.sense_force("seat", neck);
    same(text, m, 0.7);
}

#[test]
fn ropes_wires_and_contacts_are_the_same_in_text_and_in_rust() {
    let text = "mechanism yard
        bodies
            hook = sphere({3, 'kg'}, {0.05, 'm'});
            block = sphere({2, 'kg'}, {0.1, 'm'});
            drum = cylinder({1, 'kg'}, {0.1, 'm'}, {0.2, 'm'});
            ball = sphere({1, 'kg'}, {0.1, 'm'});
            bead = point({1, 'kg'});
            plate = block({1, 'kg'}, {[0.2 0.3 0.1], 'm'});
            arm = block({1, 'kg'}, {[0.4 0.1 0.1], 'm'}, at = {[0.2 0 0], 'm'});
        end
        joints
            fall = planar(ground, hook, [0 1 0], start1 = {0.4, 'm'});
            lift = prismatic(ground, block, [0 0 1], on_parent = {[0.9 0 0], 'm'});
            wind = revolute(ground, drum, [0 1 0], damping = {0.2, 'N*m*s/rad'});
            fly = free(ground, ball, start = {[5 0 0.12], 'm'}, speed = {[1 0 0], 'm/s'}, spin = {[0 1 2], 'rad/s'});
            wire = curve(ground, bead, {[0 0 3; 1 0 2; 2 1 2; 3 0 1], 'm'}, speed = {1, 'm/s'});
            loose = free(ground, plate, start = {[9 0 0.05], 'm'}, start_turn = {[0 0 40], 'deg'});
            turn = revolute(plate, arm, [0 0 1], follow = {0.5, 'rad'} * sin({3, 'rad/s'} * time));
        end
        constraints
            rope = cable([hook ground block ground], {[0 0 0; 0.6 0 2; 0 0 0; 1 0 2], 'm'},
                radii = {[0 10 -10 0], 'cm'}, normal = [0 1 0], wound_on = wind, drum_radii = {0.1, 'm'});
            way = on_curve(ground, plate, {[9 0 0.05; 10 0 0.2; 11 1 0], 'm'}, start = {1, 'mm'});
        end
        contacts
            floor = touch(ground, ball, friction = 0.3, stiffness = {1e5, 'N/m'}, braking = {10, 's/m'});
        end
    end";
    let mut m = Mechanism::new("yard");
    let hook = m.body("hook", MassProperties::sphere(3.0, 0.05));
    let block = m.body("block", MassProperties::sphere(2.0, 0.1));
    let drum = m.body("drum", MassProperties::cylinder(1.0, 0.1, 0.2));
    let ball = m.body("ball", MassProperties::sphere(1.0, 0.1));
    let bead = m.body("bead", MassProperties::point(1.0, O));
    let plate = m.body("plate", MassProperties::block(1.0, [0.2, 0.3, 0.1]));
    let arm = MassProperties::block(1.0, [0.4, 0.1, 0.1]).placed(&at(0.2, 0.0, 0.0));
    let arm = m.body("arm", arm);
    m.joint("fall", GROUND, hook, Joint::planar(Y).starting_at(&[0.4, 0.0, 0.0]));
    m.joint("lift", GROUND, block, Joint::prismatic(Z).on_parent(at(0.9, 0.0, 0.0)));
    let wind = m.joint("wind", GROUND, drum, Joint::revolute(Y).damped(0.2));
    let fly = Joint::free()
        .starting_at(&[5.0, 0.0, 0.12, 1.0, 0.0, 0.0, 0.0])
        .moving_at(&[1.0, 0.0, 0.0, 0.0, 1.0, 2.0]);
    m.joint("fly", GROUND, ball, fly);
    let points = [[0.0, 0.0, 3.0], [1.0, 0.0, 2.0], [2.0, 1.0, 2.0], [3.0, 0.0, 1.0]];
    m.joint("wire", GROUND, bead, Joint::curve(Curve::through(&points)).moving_at(&[1.0]));
    let (sin, cos) = 20.0_f64.to_radians().sin_cos();
    let loose = Joint::free().starting_at(&[9.0, 0.0, 0.05, cos, 0.0, 0.0, sin]);
    m.joint("loose", GROUND, plate, loose);
    let turn = m.joint("turn", plate, arm, Joint::revolute(Z));
    let phase = Expr::time() * Expr::quantity(3.0, "rad/s");
    m.drive(turn, 0, Expr::quantity(0.5, "rad") * phase.apply(rustscape::UnaryOp::Sin));
    let rope = Cable::from(hook, O)
        .over(GROUND, [0.6, 0.0, 2.0], 0.1)
        .over(block, O, -0.1)
        .to(GROUND, [1.0, 0.0, 2.0])
        .in_plane(Y)
        .wound_on(wind, 0.1);
    m.cable("rope", rope);
    let way = [[9.0, 0.0, 0.05], [10.0, 0.0, 0.2], [11.0, 1.0, 0.0]];
    m.follow("way", GROUND, (plate, O), Curve::through(&way), 0.001);
    let ground = Contact {
        friction: 0.3,
        static_friction: 0.3,
        stiffness: 1e5,
        braking: 10.0,
        ..Contact::default()
    };
    m.contact("floor", (GROUND, Shape::Plane), (ball, Shape::Sphere { radius: 0.1 }), ground);
    same(text, m, 0.4);
}

/// Nothing goes in or out, so the energy that sensors show stays the same.
#[test]
fn what_ties_motions_together_does_no_work() {
    let keeps = |name: &str, bodies: &str, energy: &str, time: f64| {
        let text = format!(
            "mechanism {name}
                parameters
                    g = {{9.80665, 'm/s^2'}};
                end
                outputs
                    energy = {{0, 'J'}};
                end
                equations
                    energy == {energy};
                end
                {bodies}
            end"
        );
        let project = Project::from_text(&format!("{name}.scape"), &text);
        let run = run(&project, name, time);
        let energy = run.results().column("energy").unwrap().to_vec();
        for own in &energy {
            assert!((own - energy[0]).abs() < 2e-6, "{name}: {own} is not {}", energy[0]);
        }
    };
    let moving = |mass: &str, at: &str| {
        format!("{mass} * ({at}.vx^2 + {at}.vy^2 + {at}.vz^2) / 2 + {mass} * g * {at}.z")
    };
    let pair = format!("{} + {}", moving("{1, 'kg'}", "pa"), moving("{2, 'kg'}", "pb"));
    // Two balls swing on a rope over two pulleys, which it touches on both sides.
    keeps(
        "swinging",
        "bodies
            a = sphere({1, 'kg'}, {0.05, 'm'}); b = sphere({2, 'kg'}, {0.05, 'm'});
        end
        joints
            ja = planar(ground, a, [0 1 0], on_parent = {[-0.6 0 0.2], 'm'});
            jb = planar(ground, b, [0 1 0], on_parent = {[0.7 0 0.4], 'm'});
        end
        constraints
            rope = cable([a ground ground b], {[0 0 0; 0 0 2; 0.4 0 2.1; 0 0 0], 'm'},
                radii = {[0 0.1 0.05 0], 'm'}, normal = [0 1 0]);
        end
        sensors
            pa = point(a); pb = point(b);
        end",
        &pair,
        1.0,
    );
    // One ball circles on a table and holds the other through a hole.
    keeps(
        "hole",
        "bodies
            a = sphere({1, 'kg'}, {0.05, 'm'}); b = sphere({2, 'kg'}, {0.05, 'm'});
        end
        joints
            ja = planar(ground, a, [0 0 1], on_parent = {[0.5 0 0], 'm'}, speed1 = {1, 'm/s'}, speed2 = {2, 'm/s'});
            jb = prismatic(ground, b, [0 0 1], start = {-1, 'm'});
        end
        constraints
            rope = cable([a ground b], {[0 0 0; 0 0 0; 0 0 0], 'm'});
        end
        sensors
            pa = point(a); pb = point(b);
        end",
        &pair,
        2.0,
    );
    // A corner of a block runs around a closed track.
    keeps(
        "ring",
        "bodies
            a = general({2, 'kg'}, {[0.02 0.03 0.04], 'kg*m^2'});
        end
        joints
            f = free(ground, a, start = {[1 0 -0.3], 'm'}, spin = {[0 0 3], 'rad/s'});
        end
        constraints
            way = on_curve(ground, a, {[1 0 0; 0 1 0.2; -1 0 0.1; 0 -1 -0.3], 'm'}, closed = true,
                at = {[0 0 0.3], 'm'});
        end
        sensors
            c = point(a);
        end",
        &format!(
            "{} + ({{0.02, 'kg*m^2'}} * f.wx^2 + {{0.03, 'kg*m^2'}} * f.wy^2 + {{0.04, 'kg*m^2'}} * f.wz^2) / 2",
            moving("{2, 'kg'}", "c")
        ),
        2.0,
    );
}

/// A screw has a thread, which is a loop. A value of its given motion can still
/// change after the model was compiled.
#[test]
fn a_given_turn_of_a_screw_stays_adjustable() {
    let text = "mechanism press
        parameters
            first = {1, 'rad'};
        end
        bodies
            nut = general({3, 'kg'}, {[0.01 0.01 0.02], 'kg*m^2'});
        end
        joints
            s = screw(ground, nut, [0 0 1], {10, 'mm'}, follow2 = first + {2, 'rad/s'} * time);
        end
    end";
    let project = Project::from_text("press.scape", text);
    let model = project.model(Some("press"), &[]).unwrap();
    let model = model.compile(&CompileOptions::adjustable(&["first"])).unwrap();
    let mut run = model.simulate(&Options::until(0.5)).unwrap();
    run.set("first", 7.0, Some("rad")).unwrap();
    run.run().unwrap();
    let value = |name: &str| run.value(name, None).unwrap();
    assert!((value("s.q2") - 8.0).abs() < 1e-9);
    let lead = 0.01 / std::f64::consts::TAU;
    assert!((value("s.q1") - 8.0 * lead).abs() < 1e-9);
    // At a constant speed the drive holds the weight, over the thread.
    assert!((value("s.effort2") - 3.0 * 9.80665 * lead).abs() < 1e-7);
}

/// A device of two bodies in water: all parts of all matrices, with units that
/// are not those of the SI.
const WAVES: &str = "mechanism device
    nodes
        pto = foundation.mechanical.translational.translational;
    end
    bodies
        float = cylinder({700, 't'}, {10, 'm'}, {5, 'm'});
        spar = cylinder({800, 't'}, {3, 'm'}, {30, 'm'});
    end
    joints
        base = free(ground, spar, start = {[0.4 0 0.1], 'm'}, start_turn = {[2 3 40], 'deg'});
        slide = prismatic(spar, float, [0 0 1], start = {0.5, 'm'}, stiffness = {10, 'kN/m'},
            damping = {10, 'kN*s/m'}, lower = {-0.2, 'm'});
    end
    contacts
        water = added_mass([float spar],
            mass = {[1000 10 0; 10 1000 0; 0 0 1300; 100 20 0; 30 100 0; 0 0 -50;
                100 30 0; 20 100 0; 0 0 -50; 800 0 0; 0 800 0; 0 0 7000], 't'},
            coupling = {[0 1e5 0; 2e5 0 0; 0 0 0; 0 3e5 0; 0 0 0; 0 0 1e4;
                0 0 0; 4e5 0 0; 0 0 0; 0 5e5 0; -5e5 0 0; 0 0 0], 'kg*m'},
            inertia = {[1e8 0 0; 0 1e8 0; 0 0 1e6; 1e6 2e6 0; 0 0 0; 0 0 0;
                1e6 0 0; 2e6 0 0; 0 0 0; 5e8 0 0; 0 5e8 0; 0 0 1e6], 'kg*m^2'},
            at = {[0 0 -1; 0 0 -10], 'm'}, turn = {[0 0 0; 0 0 10], 'deg'});
        lift = buoyancy(float, stiffness = {[0 0 0; 0 0 0; 0 0 3000], 'kN/m'},
            coupling = {[0 0 0; 0 0 0; 1e4 2e4 0], 'N/rad'},
            turning = {[5e7 0 0; 0 5e7 0; 0 0 0], 'N*m/rad'}, lift = {6865, 'kN'}, at = {[0 0 -1], 'm'},
            rest = {[0 0 -1.2], 'm'}, rest_turn = {[0 0 5], 'deg'});
        hold = buoyancy(spar, stiffness = {[1e4 0 0; 0 1e4 0; 0 0 1e5], 'N/m'},
            turning = {[9e7 0 0; 0 9e7 0; 0 0 1e6], 'N*m/rad'}, lift = {7845, 'kN'});
        wake = memory([float spar], rates = {[-1 1 -1 -0.4], '1/s'},
            from_v = {[0 0 5e5; 0 0 1e5; 1e5 0 0; 0 0 0], 'N/m'},
            from_w = {[0 1e5 0; 0 0 0; 0 0 0; 0 2e5 0], 'N/rad'},
            force = [0 0 1; 0 0 0.2; 0.2 0 0; 0 0 0], moment = {[0 0.2 0; 0 0 0; 0 0 0; 0 0.4 0], 'm'},
            force_v = {[1e4 0 0; 0 0 0; 0 0 0; 0 0 0; 0 0 0; 0 0 100; 0 0 0; 0 0 0; 0 0 200; 0 0 0; 0 0 0;
                0 0 3e4], 'N*s/m'},
            force_w = {[0 1 0; 0 0 0; 0 0 0; 0 0 0; 0 0 0; 0 0 0; 0 2 0; 0 0 0; 0 0 0; 0 0 0; 0 0 0; 3 0 0],
                'N*s/rad'},
            moment_v = {[0 0 0; 4 0 0; 0 0 0; 0 0 0; 0 5 0; 0 0 0; 0 0 0; 0 0 0; 6 0 0; 0 0 0; 0 0 0; 0 0 7],
                'N*s'},
            moment_w = {[1e6 0 0; 0 1e6 0; 0 0 1e6; 0 0 0; 0 0 0; 0 0 0; 0 0 0; 0 0 0; 0 0 0; 2e6 0 0;
                0 2e6 0; 0 0 2e6], 'N*m*s/rad'},
            turn = {[0 0 0; 0 0 10], 'deg'});
    end
    ports
        pto = joint(slide);
    end
    end";

/// A square matrix from places counted from one.
fn table(rows: usize, columns: usize, list: &[(usize, usize, f64)]) -> Vec<Vec<f64>> {
    let mut m = vec![vec![0.0; columns]; rows];
    for (i, k, x) in list {
        m[i - 1][k - 1] = *x;
    }
    m
}

#[test]
fn water_is_the_same_in_text_and_in_rust() {
    let deg = |x: f64| x.to_radians();
    let mut m = Mechanism::new("device");
    let float = m.body("float", MassProperties::cylinder(7e5, 10.0, 5.0));
    let spar = m.body("spar", MassProperties::cylinder(8e5, 3.0, 30.0));
    let start = Frame::from_angles([0.4, 0.0, 0.1], [deg(2.0), deg(3.0), deg(40.0)]);
    let mut place = start.position.to_vec();
    place.extend(start.quaternion());
    m.joint("base", GROUND, spar, Joint::free().starting_at(&place));
    let slide = Joint::prismatic(Z).starting_at(&[0.5]).sprung(1e4, 0.0).damped(1e4);
    let slide = slide.limited(Limits::new(-0.2, f64::INFINITY));
    m.joint("slide", spar, float, slide);
    let turned = Frame::from_angles(O, [0.0, 0.0, deg(10.0)]);
    let list = [
        (1, 1, 1e6),
        (1, 2, 1e4),
        (2, 1, 1e4),
        (2, 2, 1e6),
        (3, 3, 1.3e6),
        (1, 7, 1e5),
        (1, 8, 2e4),
        (2, 7, 3e4),
        (2, 8, 1e5),
        (3, 9, -5e4),
        (7, 7, 8e5),
        (8, 8, 8e5),
        (9, 9, 7e6),
        (1, 5, 1e5),
        (2, 4, 2e5),
        (1, 11, 3e5),
        (3, 12, 1e4),
        (8, 4, 4e5),
        (7, 11, 5e5),
        (8, 10, -5e5),
        (4, 4, 1e8),
        (5, 5, 1e8),
        (6, 6, 1e6),
        (4, 10, 1e6),
        (4, 11, 2e6),
        (10, 10, 5e8),
        (11, 11, 5e8),
        (12, 12, 1e6),
    ];
    let mut water = table(12, 12, &list);
    for (i, k, x) in list {
        water[k - 1][i - 1] = x;
    }
    let seats = [(float, at(0.0, 0.0, -1.0)), (spar, at(0.0, 0.0, -10.0).then(&turned))];
    m.added_mass("water", AddedMass::new(&seats, water));
    let stiff =
        [(3, 3, 3e6), (3, 4, 1e4), (4, 3, 1e4), (3, 5, 2e4), (5, 3, 2e4), (4, 4, 5e7), (5, 5, 5e7)];
    let floating = Buoyancy::new(float, at(0.0, 0.0, -1.0), table(6, 6, &stiff));
    let rest = Frame::from_angles([0.0, 0.0, -1.2], [0.0, 0.0, deg(5.0)]);
    m.buoyancy("lift", floating.resting_at(rest).lifting(6865e3));
    let stiff = [(1, 1, 1e4), (2, 2, 1e4), (3, 3, 1e5), (4, 4, 9e7), (5, 5, 9e7), (6, 6, 1e6)];
    m.buoyancy("hold", Buoyancy::new(spar, at(0.0, 0.0, 0.0), table(6, 6, &stiff)).lifting(7845e3));
    let d = [
        (1, 1, 1e4),
        (3, 9, 100.0),
        (9, 3, 200.0),
        (9, 9, 3e4),
        (1, 5, 1.0),
        (7, 5, 2.0),
        (9, 10, 3.0),
        (5, 1, 4.0),
        (5, 8, 5.0),
        (12, 1, 6.0),
        (12, 9, 7.0),
        (4, 4, 1e6),
        (5, 5, 1e6),
        (6, 6, 1e6),
        (10, 10, 2e6),
        (11, 11, 2e6),
        (12, 12, 2e6),
    ];
    let memory = Memory::new(
        &[(float, at(0.0, 0.0, 0.0)), (spar, turned)],
        vec![vec![-1.0, 1.0], vec![-1.0, -0.4]],
        table(2, 12, &[(1, 3, 5e5), (2, 3, 1e5), (1, 7, 1e5), (1, 5, 1e5), (2, 11, 2e5)]),
        table(12, 2, &[(3, 1, 1.0), (3, 2, 0.2), (7, 1, 0.2), (5, 1, 0.2), (11, 2, 0.4)]),
        table(12, 12, &d),
    );
    m.memory("wake", memory);
    // Ports have names of their own in text only.
    let (text, _) = WAVES.split_once("ports\n").unwrap();
    let (name, rest) = text.split_once("nodes\n").unwrap();
    let (_, rest) = rest.split_once("end\n").unwrap();
    same(&format!("{name}\n{rest}\nend"), m, 2.0);
}

/// The account of a component with water compares what the mechanism says with
/// what enters at its port, so it closes only if both are right.
#[test]
fn the_energy_of_a_device_in_water_is_all_there() {
    let [supplied, lost] = account(WAVES);
    assert!(supplied == 0.0 && lost > 1e4, "{supplied} {lost}");
}

/// What the waves and the current give is a gain of the device.
#[test]
fn the_energy_of_a_device_at_sea_is_all_there() {
    let [supplied, lost] = account(&at_sea());
    assert!(supplied > 1e6 && lost == 0.0, "{supplied} {lost}");
}

/// What a device that is connected to a damper gets from elsewhere and what it
/// loses, after checks of its account.
fn account(text: &str) -> [f64; 2] {
    let plant = "component plant
        components
            dev = device;
            damper = foundation.mechanical.translational.damper(D = {1.2e6, 'N*s/m'});
            ref = foundation.mechanical.translational.reference;
        end
        connections
            connect(dev.pto, damper.R);
            connect(damper.C, ref.V);
        end
    end";
    let mut project = Project::from_text("plant.scape", plant);
    project.add_text("device.scape", text);
    let model = project.model(Some("plant"), &[]).unwrap_or_else(|error| panic!("{error}"));
    let model = model.compile(&CompileOptions::default()).unwrap();
    let options = Options { rtol: 1e-8, atol: 1e-9, energy: true, ..Options::until(12.0) };
    let mut run = model.simulate(&options).unwrap();
    run.run().unwrap_or_else(|error| panic!("{error}"));
    let report = run.energy().unwrap();
    let [device, damper] = ["dev", "damper"].map(|name| report.account(name).unwrap());
    assert!(damper.dissipated > 1e4, "{report}");
    assert!(device.resolved, "{report}");
    let close = |a: f64, b: f64| (a - b).abs() < 1e-5 * damper.dissipated;
    assert!(close(device.absorbed, -damper.dissipated), "{report}");
    assert!(close(device.mismatch.unwrap(), 0.0), "{device:?}");
    [device.supplied, device.dissipated]
}

/// The same device in a sea with a current, and with drag.
const SEA: &str = "
        sea = waves([float spar], frequencies = {[0.8 1.3], 'rad/s'}, amplitudes = {[100 40], 'cm'},
            phases = {[10 200], 'deg'}, directions = {[0 30], 'deg'}, depth = {60, 'm'},
            soft_start = {3, 's'}, force = {[10 0 900; 20 3 400; 50 0 30; 40 5 20], 'kN'},
            force_phase = {[90 0 10; 80 70 20; 60 0 5; 50 40 30], 'deg'},
            moment = {[0 2 0; 1 3 0; 0 90 0; 4 60 0] * 1e6, 'N*m'},
            moment_phase = {[0 45 0; 30 50 0; 0 90 0; 80 60 0], 'deg'},
            at = {[0 0 -1; 0 0 -10], 'm'}, current = {[0.5 0.2 0], 'm/s'},
            current_depth = {40, 'm'}, current_power = 0.5);
        rub = drag(spar, force_v = {[1 0 0; 0 1 0; 0 0 2], 'kN*s/m'},
            force_w = {[0 30 0; -30 0 0; 0 0 0], 'N*s/rad'}, moment_v = {[0 -30 0; 30 0 0; 0 0 0], 'N*s'},
            moment_w = {[2e5 0 0; 0 2e5 0; 0 0 1e5], 'N*m*s/rad'},
            force_vv = {[3 0 0; 0 3 0; 0 0 50], 'kN*s^2/m^2'},
            force_ww = {[0 5 0; 0 0 0; 0 0 0], 'N*s^2/rad^2'},
            moment_vv = {[0 0 0; 7 0 0; 0 0 0], 'N*s^2/m'},
            moment_ww = {[1e6 0 0; 0 1e6 0; 0 0 1e5], 'N*m*s^2/rad^2'},
            at = {[0 0 -12], 'm'}, turn = {[0 0 10], 'deg'});
        plate = morison(spar, [0 0 1], drag = {[1e5 2e4], 'kg/m'}, displaced = {30, 't'},
            added = {[200 10], 't'}, at = {[0 0 -14], 'm'});
    end
    ports";

fn at_sea() -> String {
    let (before, after) = WAVES.split_once("    end\n    ports").unwrap();
    format!("{before}{SEA}{after}")
}

#[test]
fn a_sea_is_the_same_in_text_and_in_rust() {
    let text = "mechanism raft
        bodies
            float = cylinder({700, 't'}, {10, 'm'}, {5, 'm'});
            spar = cylinder({800, 't'}, {3, 'm'}, {30, 'm'});
        end
        joints
            one = free(ground, float, start = {[0 0 -1], 'm'});
            two = free(ground, spar, start = {[0 0 -20], 'm'}, start_turn = {[2 3 40], 'deg'});
        end
        contacts";
    let end = SEA.strip_suffix("    end\n    ports").unwrap();
    let mut m = Mechanism::new("raft");
    let float = m.body("float", MassProperties::cylinder(7e5, 10.0, 5.0));
    let spar = m.body("spar", MassProperties::cylinder(8e5, 3.0, 30.0));
    let place = |z: f64, turn: [f64; 3]| {
        let frame = Frame::from_angles([0.0, 0.0, z], turn.map(f64::to_radians));
        [&frame.position[..], &frame.quaternion()[..]].concat()
    };
    m.joint("one", GROUND, float, Joint::free().starting_at(&place(-1.0, O)));
    let turned = place(-20.0, [2.0, 3.0, 40.0]);
    m.joint("two", GROUND, spar, Joint::free().starting_at(&turned));
    let waves = [(0.8, 1.0, 10.0, 0.0), (1.3, 0.4, 200.0, 30.0)];
    let waves = waves.map(|(frequency, amplitude, phase, direction): (f64, f64, f64, f64)| {
        let (phase, direction) = (phase.to_radians(), direction.to_radians());
        Wave { frequency, amplitude, phase, direction }
    });
    let mut sea = Sea::of(waves.to_vec(), 60.0, 9.80665);
    sea.soft_start = 3.0;
    // For each body and each motion, sizes and angles for both waves.
    let forces = [
        [(1e4, 90.0), (2e4, 80.0)],
        [(0.0, 0.0), (3e3, 70.0)],
        [(9e5, 10.0), (4e5, 20.0)],
        [(0.0, 0.0), (1e6, 30.0)],
        [(2e6, 45.0), (3e6, 50.0)],
        [(0.0, 0.0), (0.0, 0.0)],
        [(5e4, 60.0), (4e4, 50.0)],
        [(0.0, 0.0), (5e3, 40.0)],
        [(3e4, 5.0), (2e4, 30.0)],
        [(0.0, 0.0), (4e6, 80.0)],
        [(9e7, 90.0), (6e7, 60.0)],
        [(0.0, 0.0), (0.0, 0.0)],
    ];
    let forces = forces.map(|own| {
        let one = |k: usize| {
            let (amplitude, phase): (f64, f64) = own[k];
            Harmonic { frequency: waves[k].frequency, amplitude, phase: phase.to_radians() }
        };
        vec![one(0), one(1)]
    });
    let seats = [(float, [0.0, 0.0, -1.0]), (spar, [0.0, 0.0, -10.0])];
    let waves = Waves::new(&sea).pushing(&seats, &forces);
    m.waves("sea", waves.with_current([0.5, 0.2, 0.0]).fading(40.0, 0.5));
    let linear = [
        (1, 1, 1e3),
        (2, 2, 1e3),
        (3, 3, 2e3),
        (1, 5, 30.0),
        (2, 4, -30.0),
        (4, 2, -30.0),
        (5, 1, 30.0),
        (4, 4, 2e5),
        (5, 5, 2e5),
        (6, 6, 1e5),
    ];
    let quadratic = [
        (1, 1, 3e3),
        (2, 2, 3e3),
        (3, 3, 5e4),
        (1, 5, 5.0),
        (5, 1, 7.0),
        (4, 4, 1e6),
        (5, 5, 1e6),
        (6, 6, 1e5),
    ];
    let seat = Frame::from_angles([0.0, 0.0, -12.0], [0.0, 0.0, 10.0_f64.to_radians()]);
    m.drag("rub", Drag::new(spar, seat, table(6, 6, &linear), table(6, 6, &quadratic)));
    let own = Morison::new(spar, [0.0, 0.0, -14.0], Z).with_drag(1e5, 2e4);
    m.morison("plate", own.with_inertia(3e4, 2e5, 1e4));
    same(&format!("{text}{end}    end\nend"), m, 2.0);
}

#[test]
fn a_pressure_is_the_same_in_text_and_in_rust() {
    let text = "mechanism buoy
        bodies
            float = cylinder({800, 't'}, {8, 'm'}, {6, 'm'});
            cap = point({10, 't'});
        end
        joints
            one = free(ground, float, start = {[0 0 -1], 'm'}, start_turn = {[8 0 0], 'deg'});
            two = fixed(float, cap, on_parent = {[0 0 3], 'm'});
        end
        contacts
            sea = waves(float, frequencies = {[0.8 1.1], 'rad/s'}, amplitudes = {[1 0.3], 'm'},
                force = {[1 0 2; 0.5 0 1] * 1e6, 'N'});
            hull = pressure(float, {1025, 'kg/m^3'}, panels = 90);
            dome = pressure(cap, {1025, 'kg/m^3'}, shape = sphere({2, 'm'}, at = {[0 0 1], 'm'}),
                scattered = true);
        end
    end";
    let mut m = Mechanism::new("buoy");
    let float = m.body("float", MassProperties::cylinder(8e5, 8.0, 6.0));
    let cap = m.body("cap", MassProperties::point(1e4, O));
    let start = Frame::from_angles([0.0, 0.0, -1.0], [8.0_f64.to_radians(), 0.0, 0.0]);
    let start = [&start.position[..], &start.quaternion()[..]].concat();
    m.joint("one", GROUND, float, Joint::free().starting_at(&start));
    m.joint("two", float, cap, Joint::fixed().on_parent(Frame::at([0.0, 0.0, 3.0])));
    let wave = |frequency, amplitude| Wave { frequency, amplitude, phase: 0.0, direction: 0.0 };
    let sea = Sea::of(vec![wave(0.8, 1.0), wave(1.1, 0.3)], f64::INFINITY, 9.80665);
    let force = |first, second| {
        let one = |frequency, amplitude| Harmonic { frequency, amplitude, phase: 0.0 };
        vec![one(0.8, first), one(1.1, second)]
    };
    let none = || force(0.0, 0.0);
    let forces = [force(1e6, 5e5), none(), force(2e6, 1e6), none(), none(), none()];
    m.waves("sea", Waves::new(&sea).pushing(&[(float, O)], &forces));
    let shape = Shape::Cylinder { radius: 8.0, height: 6.0 };
    m.pressure("hull", Pressure::new(float, shape, 1025.0).with_panels(90));
    let dome = Shape::Sphere { radius: 2.0 }.at(Frame::at([0.0, 0.0, 1.0]));
    m.pressure("dome", Pressure::new(cap, dome, 1025.0).with_scattered_waves());
    same(text, m, 2.0);
}

/// Two bodies become one. A force on the acceleration could not carry the
/// momentum of the water through this moment.
#[test]
fn water_takes_part_in_an_impact() {
    let text = "mechanism slider
        nodes
            p = foundation.mechanical.translational.translational;
        end
        bodies
            a = sphere({2, 'kg'}, {0.1, 'm'});
        end
        joints
            s = prismatic(ground, a, [1 0 0], speed = {1, 'm/s'});
        end
        contacts
            water = added_mass(a, mass = {[1 0 0; 0 0 0; 0 0 0], 'kg'});
        end
        ports
            p = joint(s);
        end
    end";
    let lock = "component lock < foundation.mechanical.translational.branch
        variables (Event = true)
            on = 0;
        end
        events
            when edge(time > {0.1, 's'})
                on = 1;
            end
        end
        equations
            if on > 0.5
                v == {0, 'm/s'};
            else
                f == {0, 'N'};
            end
        end
    end";
    let hit = "component hit
        components
            dev = slider;
            l = lock;
            other = foundation.mechanical.translational.mass(mass = {3, 'kg'});
        end
        connections
            connect(dev.p, l.R);
            connect(l.C, other.M);
        end
    end";
    let mut project = Project::from_text("hit.scape", hit);
    project.add_text("slider.scape", text);
    project.add_text("lock.scape", lock);
    let model = project.model(Some("hit"), &[]).unwrap_or_else(|error| panic!("{error}"));
    let model = model.compile(&CompileOptions::default()).unwrap();
    let options = Options { conserve_impulses: true, energy: true, ..Options::until(0.2) };
    let mut run = model.simulate(&options).unwrap();
    run.run().unwrap_or_else(|error| panic!("{error}"));
    let speed = run.value("other.v", None).unwrap();
    assert!((speed - 3.0 / 6.0).abs() < 1e-9, "{speed}");
    let report = run.energy().unwrap();
    let stored = report.account("dev").unwrap().stored;
    assert!((stored + 1.5 * (1.0 - 0.25)).abs() < 1e-9, "{report}");
}

/// A platform that a matrix, a table, and lines with a knot hold in waves.
const MOORED: &str = "mechanism device
    nodes
        pto = foundation.mechanical.translational.translational;
    end
    bodies
        float = cylinder({200, 't'}, {5, 'm'}, {4, 'm'});
        clump = knot({800, 'kg'}, volume = {0.1, 'm^3'}, area = {0.5, 'm^2'});
    end
    joints
        base = free(ground, float, start = {[0.5 -0.3 -1], 'm'}, start_turn = {[2 3 10], 'deg'});
    end
    contacts
        lift = buoyancy(float, stiffness = {[0 0 0; 0 0 0; 0 0 790], 'kN/m'}, lift = {2200, 'kN'},
            turning = {[8 0 0; 0 8 0; 0 0 0] * 1e6, 'N*m/rad'}, rest = {[0 0 -1], 'm'});
        sea = waves(frequencies = {[0.8 1.3], 'rad/s'}, amplitudes = {[100 40], 'cm'},
            phases = {[10 200], 'deg'}, directions = {[0 30], 'deg'}, depth = {30, 'm'},
            soft_start = {3, 's'}, current = {[0.5 0.2 0], 'm/s'});
        hold = mooring(float, stiffness = {[20 1 0; 1 25 0; 0 0 3], 'kN/m'},
            coupling = {[0 -30 0; 30 0 0; 0 0 0], 'kN/rad'},
            turning = {[9e5 0 0; 0 9e5 0; 0 0 3e5], 'N*m/rad'},
            force = {[1 2 -30], 'kN'}, moment = {[100 200 0], 'N*m'},
            force_v = {[2 0 0; 0 2 0; 0 0 1], 'kN*s/m'}, moment_w = {[1e5 0 0; 0 1e5 0; 0 0 1e5], 'N*m*s/rad'},
            at = {[0 0 -1], 'm'}, turn = {[0 0 5], 'deg'}, rest = {[0 0 -2], 'm'}, rest_turn = {[0 0 5], 'deg'});
        table = mooring_table(float, {[0 60 -30], 'm'}, {[50 60 70], 'm'},
            {[1 4 20 2 6 30], 'kN'}, heights = {[20 40], 'm'}, down = {[20 21 22.5 22 24 28], 'kN'}, at = {[0 5 0], 'm'});
        lower = mooring_line(ground, clump, {[20 15], 'm'}, {[30 12], 'kg/m'}, {[60 80], 'mm'}, {[8e7 2e7], 'N'},
            on_first = {[-55 0 -30], 'm'}, damping = {[2e6 4e5], 'N*s'}, drag = [0.05 1.6; 0.02 1.1],
            added = [0.1 1; 0 0.9], pieces = [3 2], weights = {200, 'kg'}, volumes = {0.5, 'm^3'},
            areas = {0.4, 'm^2'}, ground_stiffness = {1e5, 'N/m^3'}, ground_braking = {2, 's/m'}, friction = 0.4);
        upper = mooring_line(clump, float, {30, 'm'}, {12, 'kg/m'}, {80, 'mm'}, {2e7, 'N'},
            on_second = {[-5 0 0], 'm'}, pieces = 4, density = {1000, 'kg/m^3'}, calm = true);
    end
    ports
        pto = line(ground, float, {[0 0 -30], 'm'}, {[0 0 0], 'm'});
    end
end";

#[test]
fn moorings_are_the_same_in_text_and_in_rust() {
    let (text, _) = MOORED.split_once("    ports\n").unwrap();
    let (name, rest) = text.split_once("    nodes\n").unwrap();
    let (_, rest) = rest.split_once("    end\n").unwrap();
    let text = format!("{name}{rest}end").replace("mechanism device", "mechanism platform");
    let mut m = Mechanism::new("platform");
    let float = m.body("float", MassProperties::cylinder(2e5, 5.0, 4.0));
    let start = Frame::from_angles([0.5, -0.3, -1.0], [2.0, 3.0, 10.0].map(f64::to_radians));
    let start = [&start.position[..], &start.quaternion()[..]].concat();
    m.joint("base", GROUND, float, Joint::free().starting_at(&start));
    let clump = m.knot("clump", Knot::new(800.0).with_volume(0.1, 0.5));
    let stiff = table(6, 6, &[(3, 3, 7.9e5), (4, 4, 8e6), (5, 5, 8e6)]);
    let lift = Buoyancy::new(float, Frame::identity(), stiff);
    m.buoyancy("lift", lift.resting_at(at(0.0, 0.0, -1.0)).lifting(2.2e6));
    let waves = [(0.8, 1.0, 10.0_f64, 0.0_f64), (1.3, 0.4, 200.0, 30.0)];
    let waves = waves.map(|(frequency, amplitude, phase, direction)| {
        let (phase, direction) = (phase.to_radians(), direction.to_radians());
        Wave { frequency, amplitude, phase, direction }
    });
    let mut sea = Sea::of(waves.to_vec(), 30.0, 9.80665);
    sea.soft_start = 3.0;
    m.waves("sea", Waves::new(&sea).with_current([0.5, 0.2, 0.0]));
    let turned = |z: f64| Frame::from_angles([0.0, 0.0, z], [0.0, 0.0, 5.0_f64.to_radians()]);
    let stiff = [
        (1, 1, 2e4),
        (1, 2, 1e3),
        (2, 1, 1e3),
        (2, 2, 2.5e4),
        (3, 3, 3e3),
        (1, 5, -3e4),
        (5, 1, -3e4),
        (2, 4, 3e4),
        (4, 2, 3e4),
        (4, 4, 9e5),
        (5, 5, 9e5),
        (6, 6, 3e5),
    ];
    let slow = [(1, 1, 2e3), (2, 2, 2e3), (3, 3, 1e3), (4, 4, 1e5), (5, 5, 1e5), (6, 6, 1e5)];
    let hold = Mooring::new(float, turned(-1.0), table(6, 6, &stiff)).resting_at(turned(-2.0));
    let hold = hold.damped(table(6, 6, &slow));
    m.mooring("hold", hold.pulling([1e3, 2e3, -3e4], [100.0, 200.0, 0.0]));
    let level = [1e3, 4e3, 2e4, 2e3, 6e3, 3e4];
    let over = MooringTable::new(
        (float, [0.0, 5.0, 0.0]),
        [0.0, 60.0, -30.0],
        &[50.0, 60.0, 70.0],
        &level,
    );
    let down = [2e4, 2.1e4, 2.25e4, 2.2e4, 2.4e4, 2.8e4];
    m.mooring_table("table", over.over_heights(&[20.0, 40.0], &down));
    let chain = Rope {
        damping: Some(2e6),
        drag: [0.05, 1.6],
        added: [0.1, 1.0],
        ..Rope::new(30.0, 0.06, 8e7)
    };
    let rope = Rope {
        damping: Some(4e5),
        drag: [0.02, 1.1],
        added: [0.0, 0.9],
        ..Rope::new(12.0, 0.08, 2e7)
    };
    let lower = MooringLine::new((GROUND, [-55.0, 0.0, -30.0]), (clump, O));
    let lower = lower.section(20.0, chain).in_pieces(3).carrying(200.0, 0.5, 0.4);
    m.mooring_line("lower", lower.section(15.0, rope).in_pieces(2).with_ground(1e5, 2.0, 0.4));
    let upper = MooringLine::new((clump, O), (float, [-5.0, 0.0, 0.0]));
    let upper = upper.section(30.0, Rope::new(12.0, 0.08, 2e7)).in_pieces(4);
    m.mooring_line("upper", upper.in_water(1000.0).in_calm_water());
    same(&text, m, 5.0);
}

/// The account of a device with all kinds of moorings.
#[test]
fn the_energy_of_a_moored_device_is_all_there() {
    let [supplied, lost] = account(MOORED);
    assert!(supplied == 0.0 && lost > 1e4, "{supplied} {lost}");
}
