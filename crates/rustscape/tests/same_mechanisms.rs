//! Mechanisms in text and in Rust, of which every result is compared, and the
//! energy of those that nothing drives.

use std::collections::BTreeSet;

use rustscape::Expr;
use rustscape::multibody::{
    BodyId, Cable, Contact, Curve, Frame, Joint, Limits, MassProperties, Mechanism, Shape,
};
use rustscape::session::{CompileOptions, Options, Project, Simulation};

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
