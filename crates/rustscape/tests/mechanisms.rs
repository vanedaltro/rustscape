//! Mechanisms that are written in files.

use std::collections::BTreeSet;
use std::f64::consts::TAU;
use std::fmt::Write as _;
use std::path::Path;

use rustscape::multibody::{BodyId, Frame, Joint, MassProperties, Mechanism, Vocabulary};
use rustscape::session::{CompileOptions, Error, Options, Project, Simulation};
use rustscape::{Count, Diagnostic, ItemClass, Mechanics, Wants};

const G: f64 = 9.80665;

fn near(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual - expected).abs() <= tolerance, "{actual} is not {expected}");
}

fn run(project: &Project, name: &str, time: f64) -> Result<Simulation, Error> {
    let model = project.model(Some(name), &[])?.compile(&CompileOptions::default())?;
    let options = Options { rtol: 1e-9, atol: 1e-11, ..Options::until(time) };
    let mut run = model.simulate(&options)?;
    run.run()?;
    Ok(run)
}

fn done(text: &str, name: &str, time: f64) -> Simulation {
    let project = Project::from_text(&format!("{name}.scape"), text);
    run(&project, name, time).unwrap_or_else(|error| panic!("{error}"))
}

/// A run with tolerances that suit beams.
fn soft(project: &Project, name: &str, time: f64) -> Simulation {
    let model = project.model(Some(name), &[]).unwrap_or_else(|error| panic!("{error}"));
    let model = model.compile(&CompileOptions::default()).unwrap();
    let options = Options { rtol: 1e-5, atol: 1e-8, ..Options::until(time) };
    let mut run = model.simulate(&options).unwrap();
    run.run().unwrap_or_else(|error| panic!("{error}"));
    run
}

/// What is wrong with a mechanism.
fn mistakes(text: &str) -> String {
    let project = Project::from_text("wrong.scape", text);
    let found = project.check();
    let shown = |own: &Diagnostic| format!("[{}] {own}", own.code.as_deref().unwrap_or_default());
    found.iter().map(shown).collect::<Vec<_>>().join("\n")
}

const ARM: &str = "
mechanism arm
    % An arm with two links.
    parameters
        d = {0.1, 'N*m*s/rad'};  % Damping of the elbow
        l1 = {0.5, 'm'};         % Length of the upper link
        first = {-1, 'rad'};     % Angle of the shoulder at the start
    end
    nodes
        motor = foundation.mechanical.rotational.rotational;
    end
    bodies
        upper = general({3, 'kg'}, {[0.07 0.07 0.07], 'kg*m^2'}, center = l1/2 * [1 0 0]);
        lower = general({2, 'kg'}, {[0.03 0.03 0.03], 'kg*m^2'}, center = {[0.2 0 0], 'm'});
    end
    joints
        shoulder = revolute(ground, upper, [0 -1 0], start = first);
        elbow = revolute(upper, lower, [0 -1 0], on_parent = l1 * [1 0 0], damping = d);
    end
    ports
        motor = joint(shoulder);
    end
end";

const BENCH: &str = "
component bench
    components
        robot = arm;
        battery = foundation.electrical.sources.dc_voltage(v0 = {24, 'V'});
        winding = foundation.electrical.elements.resistor(R = {0.5, 'Ohm'});
        machine = foundation.electrical.elements.rotational_converter(K = {0.8, 'V*s/rad'});
        ground = foundation.electrical.elements.reference;
        frame = foundation.mechanical.rotational.reference;
    end
    connections
        connect(battery.p, winding.p);
        connect(winding.n, machine.p);
        connect(machine.n, battery.n, ground.V);
        connect(machine.R, robot.motor);
        connect(machine.C, frame.W);
    end
end";

/// The same arm in Rust.
fn arm() -> Mechanism {
    let mut m = Mechanism::new("arm");
    let link = |mass: f64, inertia: f64, middle: f64| {
        MassProperties::principal(mass, [inertia; 3]).placed(&Frame::at([middle, 0.0, 0.0]))
    };
    let upper = m.body("upper", link(3.0, 0.07, 0.25));
    let lower = m.body("lower", link(2.0, 0.03, 0.2));
    let hinge = Joint::revolute([0.0, -1.0, 0.0]);
    let shoulder = m.joint("shoulder", BodyId::GROUND, upper, hinge.clone().starting_at(&[-1.0]));
    m.joint("elbow", upper, lower, hinge.on_parent(Frame::at([0.5, 0.0, 0.0])).damped(0.1));
    m.port_on("motor", shoulder, 0);
    m
}

#[test]
fn an_arm_in_text_moves_like_the_one_in_rust() {
    let mut written = Project::from_text("bench.scape", BENCH);
    written.add_text("arm.scape", ARM);
    let mut built = Project::from_text("bench.scape", BENCH);
    built.add_mechanism(arm());
    assert!(written.check().is_empty(), "{:?}", written.check());
    let [written, built] =
        [written, built].map(|own| run(&own, "bench", 1.0).unwrap_or_else(|e| panic!("{e}")));
    for name in ["shoulder.q", "elbow.q", "shoulder.w", "elbow.w", "motor.t"] {
        let name = format!("robot.{name}");
        let [own, other] = [&written, &built].map(|run| run.value(&name, None).unwrap());
        near(own, other, 1e-9 * other.abs());
    }
    assert!(written.value("robot.shoulder.w", None).unwrap().abs() > 0.1);
}

/// The efforts of inverse dynamics, for the arm above with angles from the
/// horizontal.
fn efforts(q: [f64; 2], v: [f64; 2], x: [f64; 2]) -> [f64; 2] {
    efforts_with([0.07, 0.03], q, v, x)
}

fn efforts_with(
    [i1, i2]: [f64; 2],
    [a, b]: [f64; 2],
    [va, vb]: [f64; 2],
    [xa, xb]: [f64; 2],
) -> [f64; 2] {
    let ([m1, m2], [l1, c1, c2]) = ([3.0, 2.0], [0.5, 0.25, 0.2]);
    let own = i2 + m2 * c2 * c2;
    let first = i1 + m1 * c1 * c1 + m2 * l1 * l1;
    let mixed = m2 * l1 * c2;
    let weight = m2 * G * c2 * (a + b).cos();
    [
        (first + own + 2.0 * mixed * b.cos()) * xa + (own + mixed * b.cos()) * xb
            - mixed * b.sin() * (2.0 * va * vb + vb * vb)
            + (m1 * c1 + m2 * l1) * G * a.cos()
            + weight,
        (own + mixed * b.cos()) * xa + own * xb + mixed * b.sin() * va * va + weight,
    ]
}

/// Motions that parameters and time give, and equations that read results.
#[test]
fn a_given_motion_has_its_efforts() {
    let text = ARM
        .replace("start = first", "follow = swing * sin(rate * time)")
        .replace("damping = d", "follow = {0.3, 'rad'}")
        .replace("nodes\n        motor = foundation.mechanical.rotational.rotational;\n    end", "")
        .replace("ports\n        motor = joint(shoulder);\n    end", "")
        .replace("first = {-1, 'rad'};", "swing = {40, 'deg'}; rate = {3, 'rad/s'};")
        .replace(
            "    joints",
            "    outputs
        work = {0, 'J'};
        torque = {0, 'N*cm'};
    end
    equations
        der(work) == shoulder.effort * shoulder.w;
        torque == shoulder.effort + elbow.effort;
    end
    sensors
        tip = point(lower, {[400 0 0], 'mm'}, acceleration = true);
        foot = force(shoulder);
    end
    joints",
        );
    let check = |run: &Simulation, swing: f64| {
        let (t, rate) = (0.8_f64, 3.0);
        let q = swing * (rate * t).sin();
        let (v, x) = (swing * rate * (rate * t).cos(), -rate * rate * q);
        let expected = efforts([q, 0.3], [v, 0.0], [x, 0.0]);
        let value = |name: &str| run.value(name, None).unwrap();
        near(value("shoulder.effort"), expected[0], 1e-6);
        near(value("elbow.effort"), expected[1], 1e-6);
        near(value("torque"), expected[0] + expected[1], 1e-6);
        let place =
            |q: f64| [0.5 * q.cos() + 0.4 * (q + 0.3).cos(), 0.5 * q.sin() + 0.4 * (q + 0.3).sin()];
        near(value("tip.x"), place(q)[0], 1e-9);
        near(value("tip.z"), place(q)[1], 1e-9);
        near(value("tip.az"), x * place(q)[0] - v * v * place(q)[1], 1e-6);
        // Work of a stiff body: what turns it and what lifts it.
        let rise = |q: f64| G * (0.75 * q.sin() + 2.0 * (0.5 * q.sin() + 0.2 * (q + 0.3).sin()));
        let inertia = efforts([1.0, 0.3], [0.0; 2], [1.0, 0.0])[0]
            - efforts([1.0, 0.3], [0.0; 2], [0.0; 2])[0];
        let start = 0.5 * inertia * (swing * rate).powi(2) + rise(0.0);
        near(value("work"), 0.5 * inertia * v * v + rise(q) - start, 1e-6);
    };
    check(&done(&text, "arm", 0.8), 40.0_f64.to_radians());
    // The size of the motion stays adjustable in the compiled model.
    let project = Project::from_text("arm.scape", &text);
    let model = project.model(Some("arm"), &[]).unwrap();
    let model = model.compile(&CompileOptions::adjustable(&["swing"])).unwrap();
    let options = Options { rtol: 1e-9, atol: 1e-11, ..Options::until(0.8) };
    let mut run = model.simulate(&options).unwrap();
    run.set("swing", 0.2, Some("rad")).unwrap();
    run.run().unwrap();
    check(&run, 0.2);
}

/// The same machines as in the tests of `rustscape_multibody`, in text.
#[test]
fn machines_in_text_follow_their_formulas() {
    // A nut on a screw without friction: the work at both is the same.
    let run = done(
        "mechanism lift
            nodes
                motor = foundation.mechanical.rotational.rotational;
            end
            variables
                torque = {0, 'N*m'};
                work = {0, 'J'};
            end
            branches
                torque : * -> motor.t;
            end
            equations
                torque == {0.25, 'N*m'};
                der(work) == torque * motor.w;
            end
            bodies
                nut = general({3, 'kg'}, {[0.01 0.01 0.02], 'kg*m^2'});
            end
            joints
                screw = screw(ground, nut, [0 0 1], lead = {10, 'mm'});
            end
            ports
                motor = joint(screw, motion = 2);
            end
        end",
        "lift",
        1.0,
    );
    let k = 0.01 / TAU;
    let rate = (0.25 - 3.0 * G * k) / (0.02 + 3.0 * k * k);
    let value = |name: &str| run.value(name, None).unwrap();
    near(value("screw.q2"), 0.5 * rate, 1e-6 * rate);
    near(value("screw.q1"), k * 0.5 * rate, 1e-8 * rate);
    let load = value("screw_thread.load") * value("screw.q1");
    near(value("work"), 0.25 * 0.5 * rate, 1e-6 * rate);
    near(value("work"), load + 0.5 * 0.02 * rate * rate, 1e-6 * rate);

    // Two weights on a cable over a pulley.
    let run = done(
        "mechanism atwood
            bodies
                a = point({3, 'kg'});
                b = point({2, 'kg'});
            end
            joints
                left = prismatic(ground, a, [0 0 1], on_parent = {[-0.1 0 0], 'm'});
                right = prismatic(ground, b, [0 0 1], on_parent = {[0.1 0 0], 'm'});
            end
            constraints
                rope = cable([a ground b], {[0 0 0; 0 0 2; 0 0 0], 'm'},
                    radii = {[0 100 0], 'mm'}, normal = [0 1 0]);
            end
        end",
        "atwood",
        0.6,
    );
    let value = |name: &str| run.value(name, None).unwrap();
    near(value("left.q"), -0.5 * G / 5.0 * 0.36, 1e-7);
    near(value("right.q"), 0.5 * G / 5.0 * 0.36, 1e-7);
    near(value("rope.tension"), 2.4 * G, 1e-6);
}

/// Everything that has a word is used once and gives a model.
#[test]
fn all_words_build() {
    let run = done(
        "mechanism all
            nodes
                a = foundation.mechanical.rotational.rotational;
                b = foundation.mechanical.translational.translational;
                c = foundation.mechanical.translational.translational;
                d = foundation.mechanical.rotational.rotational;
            end
            bodies
                ground = world(gravity = {[0 0 -1.62], 'm/s^2'});
                one = sphere({1, 'kg'}, {0.1, 'm'}, color = [1 0 0]);
                two = block({1, 'kg'}, {[0.1 0.2 0.3], 'm'}, turn = {[0 0 90], 'deg'});
                three = cylinder({1, 'kg'}, {0.1, 'm'}, {0.2, 'm'}, at = {[0 0 0.1], 'm'});
                four = capsule({1, 'kg'}, {0.1, 'm'}, {0.2, 'm'});
                five = tube({1, 'kg'}, {0.1, 'm'}, {0.2, 'm'}, {0.3, 'm'});
                six = massless();
                seven = sphere({1, 'kg'}, {0.1, 'm'}, at = {[0 0 -0.2], 'm'});
                eight = sphere({1, 'kg'}, {0.1, 'm'});
                nine = sphere({1, 'kg'}, {0.1, 'm'});
                ten = sphere({1, 'kg'}, {0.1, 'm'});
                rack = point({1, 'kg'});
                wheel = cylinder({1, 'kg'}, {0.1, 'm'}, {0.1, 'm'});
                pinion = cylinder({1, 'kg'}, {0.1, 'm'}, {0.1, 'm'});
                bead = sphere({1, 'kg'}, {0.1, 'm'});
                hung = sphere({1, 'kg'}, {0.1, 'm'});
            end
            joints
                j1 = revolute(ground, one, axis = [0 0 1], start = {10, 'deg'},
                    lower = {-1, 'rad'}, upper = {1, 'rad'}, stiffness = {1, 'N*m/rad'});
                j2 = prismatic(ground, two, [1 0 0], speed = {1, 'm/s'}, friction = {0.1, 'N'});
                j3 = cylindrical(ground, three, [1 0 0], start2 = {1, 'rad'});
                j4 = universal(ground, four, [1 0 0], [0 1 0], damping1 = {1, 'N*m*s/rad'});
                j5 = planar(ground, five, normal = [0 0 1], start1 = {1, 'm'});
                j6 = spherical(five, six, start = {[0 90 0], 'deg'});
                j7 = fixed(six, seven, on_parent = {[0 0 0.1], 'm'});
                j8 = free(ground, eight, start = {[0 0 5], 'm'}, spin = {[0 0 1], 'rad/s'});
                j9 = free(ground, nine, start = {[1 0 5], 'm'});
                j10 = free(ground, ten, start = {[3 0 0.1], 'm'});
                j11 = prismatic(ground, rack, [1 0 0]);
                j12 = revolute(ground, wheel, [0 0 1]);
                j13 = revolute(ground, pinion, [0 0 1]);
                j14 = curve(ground, bead, {[0 0 0; 1 0 0; 1 1 0], 'm'}, closed = true);
                j15 = free(ground, hung, start = {[0 1 0], 'm'});
            end
            constraints
                rod = rod(eight, nine, {1, 'm'});
                mesh = rack(j11, j12, {0.1, 'm'});
                gear = belt(j13, j12, {0.1, 'm'}, {0.2, 'm'}, crossed = true);
                wire = on_curve(ground, hung, {[0 1 0; 1 1 0; 2 2 0], 'm'});
            end
            contacts
                floor = touch(ground, ten, friction = 0.5);
                balls = touch(eight, nine, second_shape = sphere({0.05, 'm'}));
            end
            ports
                a = joint(j1);
                b = push(two, [1 0 0]);
                c = line(ground, eight, on_first = {[0 0 9], 'm'});
                d = spin(eight, [0 0 1]);
            end
            sensors
                place = point(two);
                force = force(j1);
            end
        end",
        "all",
        0.2,
    );
    let value = |name: &str| run.value(name, None).unwrap();
    near(value("j9.q3"), value("j8.q3"), 1e-6);
    near(value("j13.w"), -2.0 * value("j12.w"), 1e-9);
    near(value("j8.q3"), 5.0 - 0.5 * 1.62 * 0.04, 1e-6);
    near(value("floor.push"), 1.62, 1e-2);
    near(value("j15.q3"), 0.0, 1e-8);
}

/// What editors show about results is what mechanisms compute.
#[test]
fn listed_results_are_the_real_ones() {
    let vocabulary = Vocabulary;
    let mut seen = 0;
    for word in vocabulary.words() {
        // Items around it, in the order of their sections.
        let (section, item) = match (word.class, word.name.as_str()) {
            (ItemClass::Joint, name) => {
                let more = match name {
                    "fixed" | "spherical" | "free" => "",
                    "universal" => ", [0 0 1], [0 1 0], follow1 = sin(1), follow2 = sin(1)",
                    "screw" => ", [0 0 1], {1, 'cm'}, follow2 = {1, 'rad'}",
                    "curve" => ", {[0 0 0; 1 0 0; 1 1 0], 'm'}, follow = {0.1, 'm'}",
                    "revolute" => ", [0 0 1], follow = {1, 'rad'}",
                    "prismatic" => ", [0 0 1], follow = {1, 'm'}",
                    "planar" => {
                        ", [0 0 1], follow1 = {1, 'm'}, follow2 = {1, 'm'}, follow3 = {1, 'rad'}"
                    }
                    _ => ", [0 0 1], follow1 = {1, 'm'}, follow2 = {1, 'rad'}",
                };
                ("joints", format!("{name}(ground, own{more})"))
            }
            (ItemClass::Sensor, "point") => ("sensors", "point(a, acceleration = true)".into()),
            (ItemClass::Sensor, name) => ("sensors", format!("{name}(ja)")),
            (ItemClass::Contact, "added_mass") => ("contacts", "added_mass(d)".into()),
            (ItemClass::Contact, "buoyancy") => ("contacts", "buoyancy(d)".into()),
            (ItemClass::Contact, "memory") => ("contacts", "memory(d, rates = {-1, '1/s'})".into()),
            (ItemClass::Contact, "waves") => ("contacts", "waves()".into()),
            (ItemClass::Contact, "drag") => ("contacts", "drag(d)".into()),
            (ItemClass::Contact, "morison") => ("contacts", "morison(d, [0 0 1])".into()),
            (ItemClass::Contact, "pressure") => {
                ("contacts", "pressure(d, {1000, 'kg/m^3'}, shape = sphere({1, 'm'}))".into())
            }
            (ItemClass::Contact, "mooring") => ("contacts", "mooring(d)".into()),
            (ItemClass::Contact, "mooring_table") => {
                let numbers = "{[0 0 -1], 'm'}, {[1 2], 'm'}, {[0 1], 'N'}";
                ("contacts", format!("mooring_table(d, {numbers})"))
            }
            (ItemClass::Contact, "mooring_line") => {
                let numbers =
                    "{1, 'm'}, {1, 'kg/m'}, {1, 'cm'}, {1, 'kN'}, pieces = 2, energy = true";
                ("contacts", format!("mooring_line(ground, d, {numbers})"))
            }
            (ItemClass::Contact, name) => ("contacts", format!("{name}(ground, d)")),
            (ItemClass::Constraint, "rod") => ("constraints", "rod(c, d, {1, 'm'})".into()),
            (ItemClass::Constraint, "gear") => ("constraints", "gear(jb, ja, 2)".into()),
            (ItemClass::Constraint, "rack") => ("constraints", "rack(jc, ja, {1, 'm'})".into()),
            (ItemClass::Constraint, "belt") => {
                ("constraints", "belt(jb, ja, {1, 'm'}, {1, 'm'})".into())
            }
            (ItemClass::Constraint, "cable") => {
                ("constraints", "cable([ground c], {[0 0 5; 0 0 0], 'm'})".into())
            }
            (ItemClass::Constraint, "on_curve") => {
                ("constraints", "on_curve(ground, d, {[0 0 0; 1 0 0; 2 1 0], 'm'})".into())
            }
            (ItemClass::Constraint, "spherical") => ("constraints", "spherical(ground, d)".into()),
            _ => continue,
        };
        let own = if section == "joints" { "own = sphere({1, 'kg'}, {0.1, 'm'});" } else { "" };
        let extra = if section == "joints" { "" } else { "thing = " };
        let joint = if section == "joints" { format!("thing = {item};") } else { String::new() };
        let block = if extra.is_empty() {
            String::new()
        } else {
            format!("{section}\n{extra}{item};\nend")
        };
        let text = format!(
            "mechanism probe
            bodies
                a = sphere({{1, 'kg'}}, {{0.1, 'm'}}); b = sphere({{1, 'kg'}}, {{0.1, 'm'}});
                c = sphere({{1, 'kg'}}, {{0.1, 'm'}}); d = sphere({{1, 'kg'}}, {{0.1, 'm'}}); {own}
            end
            joints
                ja = revolute(ground, a, [0 0 1]);
                jb = revolute(ground, b, [0 0 1], on_parent = {{[1 0 0], 'm'}});
                jc = prismatic(ground, c, [0 0 1]);
                jd = free(ground, d, start = {{[1 0 0], 'm'}}); {joint}
            end
            {block}
            end"
        );
        let run = done(&text, "probe", 0.0);
        let wanted = |name: &String| name.starts_with("thing.").then(|| name[6..].to_owned());
        let found: BTreeSet<String> =
            run.results().columns().iter().filter_map(|own| wanted(&own.name)).collect();
        let listed: BTreeSet<String> = word.results.iter().map(|(name, _)| name.clone()).collect();
        // The other motion of a screw follows by itself, and a ball cannot hold
        // a torque.
        let spare: &[&str] = match (word.class, word.name.as_str()) {
            (ItemClass::Joint, "screw") => &["effort1"],
            (ItemClass::Constraint, "spherical") => &["tx", "ty", "tz"],
            _ => &[],
        };
        let listed = listed.into_iter().filter(|name| !spare.contains(&name.as_str())).collect();
        assert_eq!(found, listed, "{}", word.name);
        seen += 1;
    }
    assert!(seen >= 18, "{seen}");
}

/// Sections under a condition, a base, and parameters that decide.
#[test]
fn mechanisms_have_the_means_of_components() {
    let base = "
mechanism swing
    parameters
        long = {1, 'm'};
        heavy = false;
    end
    if heavy
        bodies
            bob = point({9, 'kg'});
        end
    else
        bodies
            bob = point({1, 'kg'});
        end
    end
    joints
        pivot = revolute(ground, bob, [0 1 0], on_child = long * [0 0 1], start = {0.1, 'rad'});
    end
    sensors
        load = force(pivot);
    end
end";
    let more = "mechanism double < swing(long = {2, 'm'}, heavy = true)
        bodies
            other = point({1, 'kg'});
        end
        joints
            hook = fixed(bob, other);
        end
    end";
    let mut project = Project::from_text("swing.scape", base);
    project.add_text("double.scape", more);
    assert!(project.check().is_empty(), "{:?}", project.check());
    let at_start = |name: &str, values: &[(&str, &str)]| {
        let model = project.model(Some(name), values).unwrap();
        let model = model.compile(&CompileOptions::default()).unwrap();
        let mut run = model.simulate(&Options::until(0.0)).unwrap();
        run.run().unwrap();
        // Of the weight, the part along the rod is held.
        run.value("load.fz", None).unwrap() / (0.1_f64.cos().powi(2) * G)
    };
    near(at_start("swing", &[]), 1.0, 1e-9);
    near(at_start("swing", &[("heavy", "true")]), 9.0, 1e-9);
    near(at_start("double", &[]), 10.0, 1e-9);
}

#[test]
fn mistakes_name_their_place_and_what_is_known() {
    let with = |old: &str, new: &str| {
        assert!(ARM.contains(old), "{old}");
        mistakes(&ARM.replace(old, new).replace("mechanism arm", "mechanism wrong"))
    };
    let check = |text: &str, parts: &[&str]| {
        for part in parts {
            assert!(text.contains(part), "`{part}` is not in\n{text}");
        }
    };
    check(
        &with("revolute(upper, lower", "revolute(uper, lower"),
        &[
            "[unknown-name] error: there is no body `uper`",
            "wrong.scape:18:26: is no body",
            "did you mean `upper`? the bodies are `ground`, `upper`, `lower`",
        ],
    );
    check(
        &with("joint(shoulder)", "joint(wrist)"),
        &["there is no joint `wrist`", "the joints are `shoulder`, `elbow`"],
    );
    check(
        &with("damping = d", "dampng = d"),
        &["`revolute` has no setting `dampng`", "did you mean `damping`?", "`stiffness`"],
    );
    check(
        &with("shoulder = revolute", "shoulder = revolut"),
        &["there is no kind of joint `revolut`", "did you mean `revolute`?", "`prismatic`"],
    );
    check(
        &with("revolute(upper, lower, [0 -1 0],", "revolute(upper,"),
        &["`revolute` needs `child`, `axis`", "write `revolute(parent, child, axis = ...)`"],
    );
    check(
        &with("l1/2 * [1 0 0]", "[1 0 0]"),
        &["[unit-mismatch] error: `center` must have the unit `m`", "`{1, 'm'}`"],
    );
    check(&with("l1/2 * [1 0 0]", "l1"), &["`center` must be 3 numbers in a row"]);
    check(
        &with("motor = joint", "moter = joint"),
        &["there is no node `moter`", "did you mean `motor`?", "[unused-node] warning"],
    );
    check(&with("        lower =", "        upper ="), &["`upper` is declared twice"]);
    check(&with("        lower =", "        d ="), &["`d` is declared twice", "first declared"]);
    check(
        &with("motor = joint(shoulder)", "motor = push(lower, [0 0 1])"),
        &["[domain-mismatch] error", "moves along a line", "translational"],
    );
    check(
        &with("elbow = revolute(upper, lower", "elbow = revolute(lower, upper"),
        &["error: ", "wrong.scape:"],
    );
    check(&with("start = first", "start = first, 1"), &["error: "]);
    check(
        &with("start = first", "follow = elbow.q"),
        &["[cyclic-value] error: a motion that is given cannot depend on the mechanism"],
    );
    check(&with("joints", "joint"), &["`joint` is not a section", "did you mean `joints`?"]);
    check(
        &with("mechanism arm", "component arm").replace("arm", "wrong"),
        &["start the definition with `mechanism`"],
    );
    let mut project = Project::new();
    project.add_text("arm.ssc", ARM);
    let found = project.check();
    let found = found.iter().map(ToString::to_string).collect::<String>();
    check(&found, &["`mechanism` is not part of the Simscape language"]);
}

/// Settings that cannot work or would do nothing are not passed over, and no
/// message speaks of numbers or functions that a file does not have.
#[test]
fn settings_that_cannot_work_are_reported() {
    let with = |joints: &str, more: &str| {
        mistakes(&format!(
            "mechanism wrong
                bodies
                    a = sphere({{1, 'kg'}}, {{0.1, 'm'}}); b = sphere({{1, 'kg'}}, {{0.1, 'm'}});
                    c = point({{1, 'kg'}});
                end
                joints
                    jb = prismatic(ground, b, [0 0 1], on_parent = {{[0.05 0 0], 'm'}});
                    jc = fixed(b, c);
                    {joints}
                end
                {more}
            end"
        ))
    };
    let check = |text: &str, part: &str| {
        assert!(text.contains(part), "`{part}` is not in\n{text}");
    };
    let slide = "ja = prismatic(ground, a, [0 0 1]);";
    let turn = "ja = revolute(ground, a, [0 0 1]); jd = revolute(ground, d, [0 0 1]);";
    assert_eq!(with(slide, ""), "");

    // Pulleys without a size.
    for radius in ["0", "-0.1"] {
        let body = "bodies d = sphere({1, 'kg'}, {0.1, 'm'}); end";
        let belt = format!("constraints g = belt(ja, jd, {{{radius}, 'm'}}, {{0.1, 'm'}}); end");
        let found = with(turn, &format!("{body}\n{belt}").replace("; end", ";\nend"));
        check(&found, "a pulley of `g` needs a radius above zero");
    }
    // A pulley around an end of its cable, and two that overlap.
    let inside = "constraints
        rope = cable([a ground b], {[0 0 0; 0 0 0.05; 0 0 0], 'm'}, radii = {[0 0.1 0], 'm'},
            normal = [0 1 0]);
        end";
    let crossed = "constraints
        rope = cable([a ground ground b], {[0 0 0; 0 0 2; 0.05 0 2; 0 0 0], 'm'},
            radii = {[0 0.1 -0.1 0], 'm'}, normal = [0 1 0]);
        end";
    for more in [inside, crossed] {
        let found = with(slide, more);
        check(&found, "the cable `rope` finds no way past its pulleys");
        assert!(!found.contains("NaN"), "{found}");
    }
    // An end on the rim is where a cable leaves its drum.
    let rim = "constraints
        rope = cable([ground ground b], {[0.1 0 2; 0 0 2; -0.05 0 0], 'm'},
            radii = {[0 0.1 0], 'm'}, normal = [0 1 0]);
        end";
    assert_eq!(with(slide, rim), "");

    // Without a direction at the turning point, nothing gets past it.
    check(
        &with("ja = curve(ground, a, {[0 0 0; 1 0 0; 0 0 0], 'm'});", ""),
        "the curve of `ja` turns back on itself",
    );

    // Settings that need another one.
    let joint = |more: &str| with(&format!("ja = prismatic(ground, a, [0 0 1], {more});"), "");
    check(&joint("stop_stiffness = {1, 'N/m'}"), "without an end of the range, `lower` or `upper`");
    check(&joint("rest = {1, 'm'}"), "`rest` does nothing without `stiffness`");
    assert_eq!(joint("rest = {1, 'm'}, stiffness = {1, 'N/m'}"), "");

    // A start that the given motion does not have.
    let found = joint("start = {1, 'm'}, follow = {2, 'm'} * cos({1, 'rad/s'} * time)");
    check(&found, "[start-not-met] warning: `ja` starts where its given motion does, at 2 m");
    assert_eq!(joint("start = {2, 'm'}, follow = {2, 'm'} * cos({1, 'rad/s'} * time)"), "");

    // Waves without a height, and a frequency that counts turns.
    let slide = "ja = prismatic(ground, a, [0 0 1]);";
    let sea = |frequency: &str| {
        with(slide, &format!("contacts\nsea = waves(frequencies = {frequency});\nend"))
    };
    check(&sea("{1, 'rad/s'}"), "`frequencies` need `amplitudes`, one for each wave");
    let found = sea("{0.1, 'Hz'}, amplitudes = {1, 'm'}");
    check(&found, "warning: `Hz` and `rad/s` differ by a factor of 2*pi that is not applied");
    assert_eq!(sea("{1, 'rad/s'}, amplitudes = {1, 'm'}"), "");
    assert_eq!(sea("2*pi * {0.1, 'Hz'}, amplitudes = {1, 'm'}"), "");

    // A mass at a point cannot turn, also if another motion of its joint is
    // given.
    let found = with(
        "ja = planar(ground, a, [0 0 1]); jd = planar(ground, d, [0 0 1], follow1 = {1, 'm'});",
        "bodies\nd = point({1, 'kg'});\nend",
    );
    check(&found, "nothing with mass moves in the joint `jd`");

    // Two joints for one body, a ball without an axis, and one name twice.
    check(&with(&format!("{slide} jd = fixed(b, a);"), ""), "or `constraints` in a file");
    let port = "nodes
        n = foundation.mechanical.rotational.rotational;
        end
        ports
        n = joint(ja);
        end";
    check(&with("ja = spherical(ground, a);", port), "use `spin` on its body");
    let found = with("a = prismatic(ground, a, [0 0 1]);", "");
    assert_eq!(found.matches("[duplicate-name]").count(), 1, "{found}");
}

/// `exact` without a start means that the joint begins at zero.
#[test]
fn an_exact_start_without_a_number_is_zero() {
    let text = |exact: &str| {
        format!(
            "mechanism pair
                bodies
                    a = sphere({{1, 'kg'}}, {{0.1, 'm'}}); b = sphere({{1, 'kg'}}, {{0.1, 'm'}});
                end
                joints
                    ja = prismatic(ground, a, [0 0 1]{exact});
                    jb = prismatic(ground, b, [0 0 1]);
                end
                constraints
                    tie = gear(jb, ja, 1, offset = {{1, 'm'}});
                end
            end"
        )
    };
    let start = |exact: &str| done(&text(exact), "pair", 0.0).value("ja.q", None).unwrap();
    near(start(", exact = true"), 0.0, 1e-12);
    near(start(""), -0.5, 1e-9);
}

/// The files that the guide names.
#[test]
fn examples_follow_their_formulas() {
    let project =
        Project::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/examples/mechanisms"))
            .unwrap();
    assert!(project.check().is_empty(), "{:?}", project.check());
    let run = |name: &str, changes: &[(&str, &str)], time: f64| {
        let model = project.model(Some(name), changes).unwrap();
        let model = model.compile(&CompileOptions::default()).unwrap();
        let options = Options { rtol: 1e-9, atol: 1e-11, ..Options::until(time) };
        let mut run = model.simulate(&options).unwrap();
        run.run().unwrap();
        run
    };
    let get = |run: &Simulation, name: &str| run.value(name, None).unwrap();

    // Frictionless: the work at the screw is that at the nut and in its turning.
    for (lead, k) in [("10 mm", 0.01 / TAU), ("-4 mm", -0.004 / TAU)] {
        let run = run("lift", &[("lead", lead)], 1.0);
        let rate = (0.5 - 20.0 * G * k) / (0.03 + 20.0 * k * k);
        near(get(&run, "thread.w2"), rate, 1e-7);
        let (height, speed) = (0.5 * k * rate, k * rate);
        let raised = 20.0 * (G * height + 0.5 * speed * speed);
        near(get(&run, "raised"), raised, 1e-7);
        near(get(&run, "work"), raised + 0.5 * 0.03 * rate * rate, 1e-7);
        near(get(&run, "work"), 0.5 * 0.5 * rate, 1e-7);
    }

    let hoist = run("hoist", &[], 1.0);
    near(get(&hoist, "left.v"), -G / 5.0, 1e-7);
    near(get(&hoist, "rope.tension"), 2.4 * G, 1e-6);
    near(get(&hoist, "stretch"), 0.0, 1e-9);

    let energy = |run: &Simulation| {
        let speed = ["place.vx", "place.vy", "place.vz"].map(|name| get(run, name).powi(2));
        0.5 * speed.iter().sum::<f64>() + G * get(run, "place.z")
    };
    let (rest, track) = (run("track", &[], 0.0), run("track", &[], 1.0));
    near(get(&rest, "place.z"), 2.0, 1e-12);
    near(energy(&track), energy(&rest), 1e-6);
    assert!(get(&track, "place.z") < 1.0);
    // What holds the cart does no work: its pull is across the way.
    let power: f64 = ["x", "y", "z"]
        .map(|k| get(&track, &format!("held.f{k}")) * get(&track, &format!("place.v{k}")))
        .iter()
        .sum();
    near(power, 0.0, 1e-5);

    let moved = run("moved_arm", &[], 0.7);
    let (a, b, r, t) = (40.0_f64.to_radians(), 70.0_f64.to_radians(), 3.0_f64, 0.7);
    let (sin, cos) = (r * t).sin_cos();
    let inertia = [3.0 / 12.0 * (0.25 + 0.0016), 2.0 / 12.0 * (0.16 + 0.0009)];
    let wanted = efforts_with(
        inertia,
        [a * sin, b * (1.0 - cos) / 2.0],
        [a * r * cos, b * r * sin / 2.0],
        [-a * r * r * sin, b * r * r * cos / 2.0],
    );
    near(get(&moved, "shoulder.effort"), wanted[0], 1e-6);
    near(get(&moved, "elbow.effort"), wanted[1], 1e-6);
    // The ground holds the torque of the motion about y.
    near(get(&moved, "bearing.ty"), -wanted[0], 1e-6);

    let driven = run("driven_arm", &[], 0.5);
    assert!(get(&driven, "robot.shoulder.q") > 0.0);

    let arm = soft(&project, "flexible_arm", 1.1);
    near(get(&arm, "hinge.q"), TAU / 2.0, 1e-9);
    // Nothing turns any more but the arm trembles: by its first vibration, whose
    // size follows from the acceleration, some centimetres.
    near(get(&arm, "tip.x"), -0.8, 5e-3);
    assert!(get(&arm, "tip.vy").abs() > 0.01);
}

/// A beam in text, with things fixed to it at both ends and between them.
const JIB: &str = "
mechanism jib
    parameters
        long = {2, 'm'};
    end
    nodes
        pull = foundation.mechanical.translational.translational;
        twist = foundation.mechanical.rotational.rotational;
    end
    bodies
        boom = beam(long, PROFILE, young = {70, 'GPa'}, poisson = 0.33, ...
            density = {2700, 'kg/m^3'}, damping = {2, 'ms'}, sections = 4, color = [1 0 0]);
        weight = sphere({2, 'kg'}, {0.05, 'm'});
        hook = sphere({1, 'kg'}, {0.05, 'm'});
    end
    joints
        % The middle of the boom hangs in a hinge.
        pin = revolute(ground, boom, [0 1 0], on_child = {[1 0 0.1], 'm'}, ...
            start = {0.1, 'rad'}, stiffness = {500, 'N*m/rad'});
        left = fixed(boom, weight);
        right = revolute(boom, hook, [0 1 0], on_parent = long * [1 0 0], on_child = {[0 0 0.2], 'm'});
    end
    constraints
        stay = rod(ground, boom, {1.501, 'm'}, on_first = {[-0.5 1.5 -0.1], 'm'}, ...
            on_second = {[0.5 0 0], 'm'});
    end
    contacts
        floor = touch(ground, boom, second_shape = sphere({0.1, 'm'}, at = long * [1 0 0]));
    end
    ports
        pull = push(boom, [0 0 1], at = {[0.5 0 0], 'm'});
        twist = spin(boom, [1 0 0], at = long * [1 0 0]);
    end
    sensors
        tip = point(boom, at = {[2 0.1 0], 'm'});
    end
end";

#[test]
fn a_beam_in_text_is_that_in_rust() {
    use rustscape::multibody::{Beam, Contact, Material, Profile, Shape};
    let sections = [
        ("radius = {20, 'mm'}", Profile::round(0.02)),
        ("radius = {20, 'mm'}, inner = {15, 'mm'}", Profile::tube(0.015, 0.02)),
        ("size = {[20 40], 'mm'}", Profile::rectangle(0.02, 0.04)),
        (
            "area = {5, 'cm^2'}, bending = {[4 2], 'cm^4'}, torsion = {1, 'cm^4'}, \
             shear = {[3 4], 'cm^2'}",
            {
                let mut own = Profile::general(5e-4, [4e-8, 2e-8], 1e-8);
                own.shear = [3e-4, 4e-4];
                own
            },
        ),
    ];
    for (text, profile) in sections {
        let mut written = Project::new();
        written.add_text("jib.scape", JIB.replace("PROFILE", text));
        let mut m = Mechanism::new("jib");
        let material = Material::new(70e9, 0.33, 2700.0).damped(2e-3);
        let boom = m.beam("boom", Beam::new(2.0, profile, material).divided(4));
        let ball = |mass: f64| MassProperties::sphere(mass, 0.05);
        let (weight, hook) = (m.body("weight", ball(2.0)), m.body("hook", ball(1.0)));
        let at = |x: f64, y: f64, z: f64| m.on_beam(boom, [x, y, z]);
        let (middle, left, right) = (at(1.0, 0.0, 0.1), at(0.0, 0.0, 0.0), at(2.0, 0.0, 0.0));
        let (inner, tip) = (at(0.5, 0.0, 0.0), at(2.0, 0.1, 0.0));
        let hinge = Joint::revolute([0.0, 1.0, 0.0]);
        let pin = hinge.clone().on_child(Frame::at(middle.1)).starting_at(&[0.1]);
        m.joint("pin", BodyId::GROUND, middle.0, pin.sprung(500.0, 0.0));
        m.joint("left", left.0, weight, Joint::fixed());
        let eye = Frame::at([0.0, 0.0, 0.2]);
        let own = hinge.on_parent(Frame::at(right.1)).on_child(eye);
        m.joint("right", right.0, hook, own);
        m.rod("stay", (BodyId::GROUND, [-0.5, 1.5, -0.1]), inner, 1.501);
        let ball = Shape::Sphere { radius: 0.1 };
        m.contact("floor", (BodyId::GROUND, Shape::Plane), (right.0, ball), Contact::default());
        m.push_port("pull", inner, [0.0, 0.0, 1.0]);
        m.spin_port("twist", right.0, [1.0, 0.0, 0.0]);
        m.observe("tip", tip.0, tip.1);
        let mut built = Project::new();
        built.add_mechanism(m);
        let runs = [written, built].map(|own| soft(&own, "jib", 0.1));
        for name in ["pin.q", "right.q", "tip.x", "tip.y", "tip.z", "boom_2.ty", "boom_4.fz"] {
            let [own, other] = [&runs[0], &runs[1]].map(|run| run.value(name, None).unwrap());
            near(own, other, 1e-9 * other.abs().max(1e-3));
        }
        assert!(runs[0].value("boom_2.ty", None).unwrap().abs() > 1.0);
    }
}

#[test]
fn mistakes_about_beams_are_reported() {
    let with = |settings: &str| {
        let text = format!(
            "mechanism wrong
            bodies
                a = beam({{1, 'm'}}, young = {{70, 'GPa'}}, density = {{2700, 'kg/m^3'}}{settings});
                b = sphere({{1, 'kg'}}, {{0.1, 'm'}});
            end
            joints
                ja = fixed(ground, a);
                jb = free(ground, b);
            end
            end"
        );
        mistakes(&text)
    };
    assert_eq!(with(", radius = {1, 'cm'}"), "");
    let cases = [
        ("", "needs a cross section"),
        (", inner = {1, 'cm'}", "needs a cross section"),
        (", radius = {1, 'cm'}, size = {[1 1], 'cm'}", "only one cross section"),
        (", size = {[1 1], 'cm'}, inner = {1, 'cm'}", "`inner` needs `radius`"),
        (", radius = {1, 'cm'}, inner = {2, 'cm'}", "inner"),
        (", area = {1, 'cm^2'}", "needs `bending` and `torsion`"),
        (", radius = {1, 'cm'}, torsion = {1, 'cm^4'}", "`torsion` needs `area`"),
        (", radius = {1, 'cm'}, sections = 2.5", "whole number of sections"),
        (", radius = {1, 'cm'}, sections = 0", "whole number of sections"),
        (", radius = {1, 'cm'}, sections = 101", "from 1 to 100"),
        (", radius = {1, 'cm'}, damping = {-1, 's'}", "damping"),
        (", radius = {-1, 'cm'}", "`a`"),
        (", radius = {1, 'cm'}, poisson = 0.6", "at most 0.5"),
        (", radius = {1, 'cm'}, poisson = -1", "above -1"),
        (", radius = {1, 'cm'}, color = [1 0]", "three or four"),
    ];
    for (settings, expected) in cases {
        let found = with(settings);
        assert!(found.contains(expected), "{settings}: {found}");
    }
    let text = JIB.replace("PROFILE", "radius = {20, 'mm'}");
    let shapeless = text.replace(", second_shape = sphere({0.1, 'm'}, at = long * [1 0 0])", "");
    let found = mistakes(&shapeless);
    assert!(found.contains("no shape") && found.contains("second_shape"), "{found}");
    let track = "on_curve(boom, hook, {[0 0 0; 1 0 0], 'm'});\n    end\n    contacts";
    let found = mistakes(&text.replace("end\n    contacts", &format!("wire = {track}")));
    assert!(found.contains("a curve cannot be on a beam"), "{found}");
}

/// The plates of a beam are bodies of their own in a page.
#[test]
fn a_page_shows_a_beam() {
    use rustscape::session::ViewOptions;
    let text = JIB.replace("PROFILE", "radius = {20, 'mm'}");
    let run = soft(&Project::from_text("jib.scape", &text), "jib", 0.05);
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("jib.html");
    run.save_view(&path, &ViewOptions::plotting(&["tip.z"])).unwrap();
    let page = std::fs::read_to_string(path).unwrap();
    for body in ["boom", "boom_plate1", "boom_plate4"] {
        assert!(page.contains(&format!("\"{body}\"")), "{body} is not in the page");
    }
}

/// A pendulum from a drawing in millimetres swings like one of a block, and
/// falls on a table with the same shape.
#[test]
fn a_mesh_in_text_moves_like_its_block() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mesh_in_text");
    std::fs::create_dir_all(root.join("parts")).unwrap();
    let mut drawing = String::new();
    for k in 0..8 {
        let end = |bit: usize, low: i32, high: i32| if k >> bit & 1 == 1 { high } else { low };
        let (x, y, z) = (end(0, 0, 400), end(1, -20, 20), end(2, -30, 30));
        writeln!(drawing, "v {x} {y} {z}").unwrap();
    }
    drawing += "f 1 3 4 2\nf 5 6 8 7\nf 1 2 6 5\nf 3 7 8 4\nf 1 5 7 3\nf 2 4 8 6\n";
    std::fs::write(root.join("parts/rod.obj"), drawing).unwrap();
    let text = |body: &str| {
        format!(
            "mechanism swing
              bodies
                rod = {body};
              end
              joints
                hinge = revolute(ground, rod, [0 -1 0], start = {{0.3, 'rad'}});
              end
              contacts
                table = touch(ground, rod,
                  first_shape = block({{[4 4 0.1], 'm'}}, at = {{[0 0 -0.4], 'm'}}));
              end
            end"
        )
    };
    let run = |body: &str| {
        std::fs::write(root.join("swing.scape"), text(body)).unwrap();
        let project = Project::open(&root).unwrap();
        run(&project, "swing", 0.6).map_err(|error| error.to_string())
    };
    let mesh = "mesh('parts/rod.obj', {1, 'mm'}, density = {2700, 'kg/m^3'})";
    let mesh = run(mesh).unwrap();
    let block = "block({2.592, 'kg'}, {[0.4 0.04 0.06], 'm'}, at = {[0.2 0 0], 'm'})";
    let block = run(block).unwrap();
    let end = block.value("hinge.q", None).unwrap();
    assert!(end < -0.7, "the rod did not reach the table: {end}");
    near(mesh.value("hinge.q", None).unwrap(), end, 1e-5);
    for (body, part) in [
        ("mesh('parts/rod.obj')", "`density` or `mass`"),
        ("mesh('../rod.obj', density = {1, 'kg/m^3'})", "is not in the folder"),
        ("mesh('parts/none.obj', density = {1, 'kg/m^3'})", "cannot read"),
        ("mesh(3, density = {1, 'kg/m^3'})", "path of a file"),
        ("mesh('swing.scape', density = {1, 'kg/m^3'})", "`.stl`"),
    ] {
        let message = run(body).unwrap_err();
        assert!(message.contains(part) && message.contains("swing.scape"), "{part}: {message}");
    }
}

/// A value of the right kind for a setting.
fn plain(wants: &Wants, number: &str) -> String {
    match wants {
        Wants::Body => "a".into(),
        Wants::Bodies => "[a b]".into(),
        Wants::Joint => "ja".into(),
        Wants::Joints => "[ja jb]".into(),
        Wants::Truth => "true".into(),
        Wants::Shape => format!("sphere({{{number}, 'm'}})"),
        Wants::File => "'missing.stl'".into(),
        Wants::Motion(unit) => format!("{{{number}, '{unit}'}} * sin(time * {{1, '1/s'}})"),
        Wants::Numbers(units, count) => {
            let row = |count: usize| vec![number; count].join(" ");
            let values = match count {
                Count::One => number.to_owned(),
                Count::Exactly(count) => format!("[{}]", row(*count)),
                Count::Any => format!("[{}]", row(2)),
                Count::Rows(count) => format!("[{}; {}]", row(*count), row(*count)),
            };
            format!("{{{values}, '{}'}}", units[0])
        }
    }
}

/// Whatever a file says, there is a result or a message.
#[test]
fn extreme_settings_give_messages() {
    let (mut fine, mut refused) = (0, 0);
    for word in Vocabulary.words() {
        let section = match word.class {
            ItemClass::Body => "bodies",
            ItemClass::Joint => "joints",
            ItemClass::Constraint => "constraints",
            ItemClass::Contact => "contacts",
            ItemClass::Sensor => "sensors",
            ItemClass::Port | ItemClass::Shape => continue,
        };
        for number in ["0", "-1", "inf", "-inf", "nan", "1e308", "1e-308", "1e-9", "1e20"] {
            // First with what is needed alone, then with one more each time.
            let extra = word.settings.iter().filter(|setting| !setting.needed);
            for extra in std::iter::once(None).chain(extra.map(Some)) {
                let list: Vec<String> = word
                    .settings
                    .iter()
                    .filter(|own| own.needed || extra.is_some_and(|extra| extra.name == own.name))
                    .map(|own| match own.name.as_str() {
                        "second" | "child" => format!("{} = b", own.name),
                        // One odd value at a time.
                        _ if own.needed && extra.is_some() => {
                            format!("{} = {}", own.name, plain(&own.wants, "0.5"))
                        }
                        _ => format!("{} = {}", own.name, plain(&own.wants, number)),
                    })
                    .collect();
                let text = format!(
                    "mechanism odd
                    bodies
                        a = sphere({{1, 'kg'}}, {{0.1, 'm'}});
                        b = sphere({{1, 'kg'}}, {{0.1, 'm'}});
                    end
                    joints
                        ja = revolute(ground, a, [0 0 1]);
                        {}
                    end
                    {section}
                        thing = {}({});
                    end
                    end",
                    if section == "joints" { "" } else { "jb = free(ground, b);" },
                    word.name,
                    list.join(", ")
                );
                let project = Project::from_text("odd.scape", &text);
                match project.model(Some("odd"), &[]) {
                    Ok(_) => fine += 1,
                    Err(error) => {
                        assert_ne!(error.messages(), []);
                        refused += 1;
                    }
                }
            }
        }
    }
    assert!(fine > 500 && refused > 500, "{fine} and {refused}");
}

fn takes(wants: &Wants) -> String {
    let units = |units: &[&str]| match units {
        ["1"] => String::new(),
        units => format!(" in `{}`", units.join("` or `")),
    };
    match wants {
        Wants::Body => "A body".into(),
        Wants::Bodies => "Bodies, `[a b]`".into(),
        Wants::Joint => "A joint".into(),
        Wants::Joints => "Joints, `[a b]`".into(),
        Wants::Truth => "`true` or `false`".into(),
        Wants::Shape => "A shape".into(),
        Wants::File => "A path, `'part.stl'`".into(),
        Wants::Motion(unit) => format!("A value in `{unit}`"),
        Wants::Numbers(own, Count::One) => format!("A number{}", units(own)),
        Wants::Numbers(own, Count::Exactly(count)) => format!("{count} numbers{}", units(own)),
        Wants::Numbers(own, Count::Any) => format!("Numbers{}", units(own)),
        Wants::Numbers(own, Count::Rows(count)) => {
            format!("Rows of {count} numbers{}", units(own))
        }
    }
}

/// The tables of all words.
fn tables() -> String {
    let mut text = String::new();
    let parts = [
        ("Bodies", ItemClass::Body),
        ("Joints", ItemClass::Joint),
        ("Constraints", ItemClass::Constraint),
        ("Contacts", ItemClass::Contact),
        ("Shapes of contacts", ItemClass::Shape),
        ("Ports", ItemClass::Port),
        ("Sensors", ItemClass::Sensor),
    ];
    for (title, class) in parts {
        writeln!(text, "\n## {title}").unwrap();
        for word in Vocabulary.words().iter().filter(|word| word.class == class) {
            writeln!(text, "\n### `{}`\n\n{}", word.name, word.text).unwrap();
            if !word.settings.is_empty() {
                text += "\n| Setting | Takes | Meaning |\n|---|---|---|\n";
            }
            for own in &word.settings {
                let name = &own.name;
                let needed = if own.needed { ", needed" } else { "" };
                writeln!(text, "| `{name}`{needed} | {} | {} |", takes(&own.wants), own.text)
                    .unwrap();
            }
            // The results of a port depend on its joint; the introduction has
            // them.
            if !word.results.is_empty() && class != ItemClass::Port {
                text += "\n| Result | Meaning |\n|---|---|\n";
                for (name, meaning) in &word.results {
                    writeln!(text, "| `{name}` | {meaning} |").unwrap();
                }
            }
        }
    }
    text
}

/// Run with `UPDATE_GUIDE=1` to write the tables.
#[test]
fn the_reference_lists_all_words() {
    const START: &str = "<!-- The rest is written by a test: UPDATE_GUIDE=1 cargo test -p rustscape --test mechanisms -->\n";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/language/mechanisms.md");
    let page = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    let (intro, published) = page.split_once(START).unwrap_or((&page, ""));
    if std::env::var_os("UPDATE_GUIDE").is_some() {
        std::fs::write(&path, format!("{intro}{START}{}", tables())).unwrap();
        return;
    }
    assert!(published == tables(), "docs/language/mechanisms.md is out of date; see its comment");
    let example = intro.split("```scape\n").nth(1).unwrap().split("```").next().unwrap();
    let run = done(example, "pendulum", 0.1);
    assert!(run.value("hinge.q", None).unwrap() < -TAU / 6.0);
}

/// The height of the sphere in the guide, from its linear equations by the method
/// of Runge and Kutta.
fn swing(time: f64) -> f64 {
    let rate = |y: [f64; 4]| {
        let [z, v, near, far] = y;
        [v, -(770e3 * z + near) / 392.7e3, far - 0.8 * near + 200e3 * v, -near - 0.8 * far]
    };
    let mut y = [1.0, 0.0, 0.0, 0.0];
    let step = time / 1e4;
    for _ in 0..10_000 {
        let ahead = |by: f64, d: [f64; 4]| std::array::from_fn(|k| y[k] + by * d[k]);
        let first = rate(y);
        let second = rate(ahead(step / 2.0, first));
        let third = rate(ahead(step / 2.0, second));
        let last = rate(ahead(step, third));
        let mean = |k: usize| (first[k] + 2.0 * second[k] + 2.0 * third[k] + last[k]) / 6.0;
        y = std::array::from_fn(|k| y[k] + step * mean(k));
    }
    y[0]
}

/// The force on the pile in the guide, 5 m below the surface.
fn pushed(time: f64) -> f64 {
    let (w, depth, z) = (0.8_f64, 20.0, -5.0);
    let mut k = w * w / G;
    for _ in 0..200 {
        k = w * w / (G * (k * depth).tanh());
    }
    let part = (k * (z + depth)).cosh() / (k * depth).sinh();
    let current = 0.5 * (1.0 + z / depth).powf(1.0 / 7.0);
    let speed = w * part * (w * time).cos() + current;
    let change = -w * w * part * (w * time).sin();
    let drag = 0.5 * 1025.0 * 1.2 * 2.0 * speed * speed.abs();
    drag + 2.0 * 1025.0 * TAU / 8.0 * 2.0 * change
}

#[test]
fn examples_in_the_guide_run() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/multibody.md");
    let page = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    let blocks: Vec<&str> = page.split("```scape\n").skip(1).collect();
    let [arm, board, wiper, buoy, pile, bobber, lever] = blocks[..] else {
        panic!("{} examples", blocks.len())
    };
    let run = done(arm.split("```").next().unwrap(), "arm", 0.0);
    // The tip of a link of 0.5 m that hangs 60 degrees below x.
    near(run.value("tip.z", None).unwrap(), -0.5 * (TAU / 6.0).sin(), 1e-9);
    // The board has come to rest: `P L^3 / (3 E I) + q L^4 / (8 E I)`.
    let project = Project::from_text("springboard.scape", board.split("```").next().unwrap());
    let run = soft(&project, "springboard", 4.0);
    let stiff = 12e9 * 0.4 * 0.04_f64.powi(3) / 12.0;
    let sunk = 60.0 * G * 8.0 / (3.0 * stiff) + 600.0 * 0.016 * G * 16.0 / (8.0 * stiff);
    near(-run.value("tip.z", None).unwrap() / sunk, 1.0, 5e-3);
    // Gravity alone acts on the hinge where the blade has its middle position
    // and no acceleration: 0.4 kg at 0.3 m.
    let run = done(wiper.split("```").next().unwrap(), "wiper", 0.0);
    near(run.value("hinge.effort", None).unwrap(), 0.4 * G * 0.3, 1e-9);
    let project = Project::from_text("buoy.scape", buoy.split("```").next().unwrap());
    let found = self::run(&project, "buoy", 10.0).unwrap();
    let height = swing(10.0);
    near(found.value("heave.q", None).unwrap(), height, 1e-5);
    assert!(height.abs() < 0.9);
    let run = done(pile.split("```").next().unwrap(), "pile", 12.0);
    near(run.value("water.fx", None).unwrap(), pushed(12.0), 1e-3);
    let run = done(bobber.split("```").next().unwrap(), "bobber", 3.0);
    // The energy of a ball of 5 m that fell from 5 m, less the work of its lift.
    let [z, v] = ["heave.q", "heave.v"].map(|name| run.value(name, None).unwrap());
    let deep = 5.0 - z;
    let work = 1000.0 * G * TAU / 2.0 * (5.0 * deep.powi(3) / 3.0 - deep.powi(4) / 12.0);
    let whole = 261_800.0 * G * 5.0;
    assert!(deep > 0.0 && deep < 10.0, "{deep}");
    near((261_800.0 * (0.5 * v * v + G * z) + work) / whole, 1.0, 5e-3);
    // The corner of a cube with edges of 1 m, cut off: its middle is at a
    // quarter of each edge, and about each edge the square of its radius of
    // gyration is 0.2 m^2.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lever_in_guide");
    std::fs::create_dir_all(root.join("parts")).unwrap();
    let corners = ["0 0 0", "1000 0 0", "0 1000 0", "0 0 1000"];
    let mut part = String::from("solid arm\n");
    for face in [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]] {
        part += "facet normal 0 0 0\nouter loop\n";
        for corner in face {
            writeln!(part, "vertex {}", corners[corner]).unwrap();
        }
        part += "endloop\nendfacet\n";
    }
    std::fs::write(root.join("parts/arm.stl"), part + "endsolid arm\n").unwrap();
    std::fs::write(root.join("lever.scape"), lever.split("```").next().unwrap()).unwrap();
    let time = 1e-3;
    let fallen = self::run(&Project::open(&root).unwrap(), "lever", time).unwrap();
    near(fallen.value("hinge.w", None).unwrap(), -G * 0.25 / 0.2 * time, 1e-6);
}
