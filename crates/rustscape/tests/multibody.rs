//! Mechanisms together with motors and circuits.

use rustscape::multibody::{BodyId, Frame, Joint, MassProperties, Mechanism};
use rustscape::session::{CompileOptions, Error, Options, Project, Simulation};

#[path = "../examples/robots.rs"]
#[allow(dead_code)]
mod robots;

const G: f64 = 9.80665;

fn near(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual - expected).abs() <= tolerance, "{actual} is not {expected}");
}

#[allow(clippy::many_single_char_names)]
/// Integrates ordinary differential equations with the method of Runge and
/// Kutta.
fn march<const N: usize>(
    slope: impl Fn(&[f64; N]) -> [f64; N],
    mut x: [f64; N],
    time: f64,
    steps: u32,
) -> [f64; N] {
    let h = time / f64::from(steps);
    let add = |x: &[f64; N], d: &[f64; N], by: f64| std::array::from_fn(|k| x[k] + by * d[k]);
    for _ in 0..steps {
        let a = slope(&x);
        let b = slope(&add(&x, &a, h / 2.0));
        let c = slope(&add(&x, &b, h / 2.0));
        let d = slope(&add(&x, &c, h));
        x = std::array::from_fn(|k| x[k] + h / 6.0 * (a[k] + 2.0 * b[k] + 2.0 * c[k] + d[k]));
    }
    x
}

/// Lengths, masses and moments of inertia of two links with their centres in
/// the middle.
const L: [f64; 2] = [0.5, 0.4];
const M: [f64; 2] = [3.0, 2.0];
const I: [f64; 2] = [0.07, 0.03];

fn arm() -> Mechanism {
    arm_named("arm")
}

fn arm_named(name: &str) -> Mechanism {
    let mut m = Mechanism::new(name);
    let link = |k: usize| {
        MassProperties::principal(M[k], [I[k]; 3]).placed(&Frame::at([L[k] / 2.0, 0.0, 0.0]))
    };
    let (upper, lower) = (m.body("upper", link(0)), m.body("lower", link(1)));
    // Angles grow from x to z.
    let hinge = Joint::revolute([0.0, -1.0, 0.0]);
    let shoulder = m.joint("shoulder", BodyId::GROUND, upper, hinge.clone());
    m.joint("elbow", upper, lower, hinge.on_parent(Frame::at([L[0], 0.0, 0.0])).damped(0.1));
    m.port(shoulder);
    m
}

const BENCH: &str = "
component bench
    components
        robot = arm(shoulder_start = {-1, 'rad'});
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
        connect(machine.R, robot.shoulder);
        connect(machine.C, frame.W);
    end
end";

fn run(project: &Project, name: &str, time: f64, tolerance: f64) -> Result<Simulation, Error> {
    let model = project.model(Some(name), &[])?.compile(&CompileOptions::default())?;
    let options = Options { rtol: tolerance, atol: tolerance * 1e-2, ..Options::until(time) };
    let mut run = model.simulate(&options)?;
    run.run()?;
    Ok(run)
}

/// A motor of the library drives an arm. The expected motion comes from the
/// equations of Lagrange for two links with the torque of the motor, which has
/// K (U - K w) / R.
#[test]
fn a_motor_drives_an_arm() {
    let (c1, c2) = (L[0] / 2.0, L[1] / 2.0);
    let coupling = M[1] * L[0] * c2;
    // Angles, speeds, and the energies from the battery and into heat.
    let slope = |&[p, q, v, w, _, _]: &[f64; 6]| {
        let own = I[1] + M[1] * c2 * c2;
        let mixed = own + coupling * q.cos();
        let whole = I[0] + M[0] * c1 * c1 + M[1] * L[0] * L[0] + own + 2.0 * coupling * q.cos();
        let spin = coupling * q.sin();
        let (first, second) = (p.cos(), (p + q).cos());
        let current = (24.0 - 0.8 * v) / 0.5;
        let a = 0.8 * current + spin * (2.0 * v * w + w * w)
            - G * ((M[0] * c1 + M[1] * L[0]) * first + M[1] * c2 * second);
        let b = -0.1 * w - spin * v * v - G * M[1] * c2 * second;
        let det = whole * own - mixed * mixed;
        let heat = 0.5 * current * current + 0.1 * w * w;
        [v, w, (own * a - mixed * b) / det, (whole * b - mixed * a) / det, 24.0 * current, heat]
    };
    let mut project = Project::from_text("bench.scape", BENCH);
    project.add_mechanism(arm());
    let run = run(&project, "bench", 1.0, 1e-9).unwrap_or_else(|error| panic!("{error}"));
    let expected = march(slope, [-1.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1.0, 20_000);
    let value = |name: &str| run.value(name, None).unwrap();
    near(value("robot.shoulder.q"), expected[0], 1e-6);
    near(value("robot.elbow.q"), expected[1], 1e-6);
    near(value("robot.shoulder.w"), expected[2], 1e-5);
    near(value("robot.elbow.w"), expected[3], 1e-5);

    // What the battery gave and did not become heat is in the arm.
    let own = arm().assemble().unwrap();
    let state = own.state_with(|name| run.value(&format!("robot.{name}"), None).ok()).unwrap();
    let (kinetic, potential) = own.energy(&state).unwrap();
    let before = G * (-1.0_f64).sin() * (M[0] * c1 + M[1] * (L[0] + c2));
    near(kinetic + potential - before, expected[4] - expected[5], 1e-3);
}

/// The robot on two wheels moves like a pendulum on a rolling cart, for which
/// the equations are in textbooks.
#[test]
fn a_robot_balances_on_two_wheels() {
    let [radius, _, wheel] = robots::WHEEL;
    let (mass, length) = (2.0, 0.12);
    let inertia = mass / 12.0 * (0.08_f64.powi(2) + 0.25_f64.powi(2));
    // Two wheels with their turning, as if they were a mass on the ground.
    let rolling = mass + 2.0 * wheel + 2.0 * (0.5 * wheel);
    let slope = |&[x, v, lean, fall]: &[f64; 4]| {
        let voltage = 9.0 * x + 19.0 * v + 40.0 * lean + 6.0 * fall;
        let torque = 2.0 * 0.3 * (voltage - 0.3 * (v / radius - fall)) / 2.0;
        let mixed = mass * length * lean.cos();
        let own = inertia + mass * length * length;
        let a = torque / radius + mass * length * fall * fall * lean.sin();
        let b = mass * G * length * lean.sin() - torque;
        let det = rolling * own - mixed * mixed;
        [v, (own * a - mixed * b) / det, fall, (rolling * b - mixed * a) / det]
    };
    let start = [0.0, 0.0, 5.0_f64.to_radians(), 0.0];
    let mut largest = 0.0_f64;
    robots::drive("balancer", &[], 6, |run| {
        let time = run.time();
        let value = |name: &str| run.value(name, None).unwrap();
        let expected = march(slope, start, time, 4000);
        // The tyres creep a little, and the ground is not quite rigid.
        near(value("robot.free.q1"), expected[0], 2e-3);
        near(value("lean.A"), expected[2], 2e-3);
        largest = largest.max(value("robot.free.q1").abs());
        if time > 5.9 {
            near(value("lean.A"), 0.0, 1e-3);
            near(value("robot.free.q1"), 0.0, 5e-3);
        }
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
    // It had to move to stay upright.
    assert!(largest > 0.02, "{largest}");
}

/// At a constant speed, the torque of the motors is lost in the bearings:
/// K (U - K w) / R = D w.
#[test]
fn a_robot_drives_on_four_wheels() {
    let mut speed = 0.0;
    robots::drive("rover", &[], 2, |run| {
        let value = |name: &str| run.value(name, None).unwrap();
        speed = value("robot.free.v1");
        near(value("robot.free.q2"), 0.0, 1e-6);
        near(value("robot.free.q3"), robots::WHEEL[0], 1e-3);
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
    let turning = 0.3 * 6.0 / (0.3 * 0.3 + 0.002 * 2.0);
    near(speed, turning * robots::WHEEL[0], 2e-3 * speed);
}

/// Where a decreasing function is zero.
fn zero(function: impl Fn(f64) -> f64, mut low: f64, mut high: f64) -> f64 {
    for _ in 0..80 {
        let middle = f64::midpoint(low, high);
        if function(middle) > 0.0 { low = middle } else { high = middle }
    }
    low
}

/// With opposite voltages, the wheels scrub over the ground. Friction points
/// against the speed of each end of a rim. At a constant rate of turning, its
/// moments about the centre cancel, and along the wheels it takes the torque of
/// the motors.
#[test]
fn a_robot_turns_on_the_spot() {
    let [radius, width, mass] = robots::WHEEL;
    let (ahead, beside) = (0.12, 0.125);
    let ends = [beside - width / 2.0, beside + width / 2.0];
    let load = 0.8 * G * (3.0 + 4.0 * mass) / 8.0;
    // Force along the wheel and its moment about the centre, for one end.
    let scrub = |wheel: f64, turning: f64, side: f64| {
        let (along, across) = (radius * wheel - turning * side, turning * ahead);
        let speed = along.hypot(across);
        (load * along / speed, load * (along * side - across * ahead) / speed)
    };
    let rate = |wheel: f64| {
        let moment = |turning: f64| ends.iter().map(|side| scrub(wheel, turning, *side).1).sum();
        zero(moment, 0.0, radius * wheel / beside)
    };
    let left_over = |wheel: f64| {
        let force: f64 = ends.iter().map(|side| scrub(wheel, rate(wheel), *side).0).sum();
        0.3 * (6.0 - 0.3 * wheel) / 2.0 - 0.002 * wheel - radius * force
    };
    let expected = rate(zero(left_over, 0.1, 20.0));

    let values = [("left", "-6 V"), ("right", "6 V")];
    let mut turning = 0.0;
    robots::drive("rover", &values, 2, |run| {
        let value = |name: &str| run.value(name, None).unwrap();
        turning = value("robot.free.wz");
        // It stays where it is.
        near(value("robot.free.q1").hypot(value("robot.free.q2")), 0.0, 1e-3);
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
    near(turning, expected, 0.01 * expected);
}

/// A robot from a file works under its name, and mistakes keep their places.
#[test]
fn robots_from_files_are_components() {
    let place = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("robot.urdf");
    let text = |axis: &str| {
        format!(
            r#"<robot name="door"><link name="wall"/><link name="leaf"><inertial>
            <origin xyz="0.4 0 0"/><mass value="20"/>
            <inertia ixx="0.1" ixy="0" ixz="0" iyy="0.1" iyz="0" izz="0.1"/></inertial></link>
            <joint name="hinge" type="continuous"><parent link="wall"/><child link="leaf"/>
            <axis xyz="{axis}"/></joint></robot>"#
        )
    };
    let bench = "
component push
    components
        robot = door;
        source = foundation.mechanical.sources.constant_torque(t0 = {3.3, 'N*m'});
        frame = foundation.mechanical.rotational.reference;
    end
    connections
        connect(robot.hinge, source.R);
        connect(source.C, frame.W);
    end
end";
    let mut project = Project::from_text("push.scape", bench);
    assert_eq!(project.components(), ["push"]);
    std::fs::write(&place, text("0 0 0")).unwrap();
    let error = project.add_robot(&place).unwrap_err();
    assert!(error.message().contains("the axis of `hinge`") && error.line() == Some(5), "{error}");
    std::fs::write(&place, text("0 0 1")).unwrap();
    project.add_robot(&place).unwrap();
    assert_eq!(project.components(), ["push"]);
    assert!(project.check().is_empty(), "{:?}", project.check());
    let run = run(&project, "push", 1.0, 1e-8).unwrap_or_else(|error| panic!("{error}"));
    // The moment of inertia about the hinge is 0.1 + 20 0.4^2 = 3.3.
    near(run.value("robot.hinge.w", Some("rad/s")).unwrap().abs(), 1.0, 1e-6);

    // A name stands for one mechanism.
    project.add_robot(&place).unwrap();
    let error = project.model(Some("push"), &[]).unwrap_err();
    assert!(error.message().contains("two mechanisms with the name `door`"), "{error}");
}

/// A robot can have a name that Scape does not accept.
#[test]
fn robots_with_reserved_words_as_names_are_explained() {
    let using = |robot: &str, name: &str| {
        let text = BENCH.replace("arm(", &format!("{name}("));
        let mut project = Project::from_text("bench.scape", &text);
        project.add_mechanism(arm_named(robot));
        project.model(Some("bench"), &[]).map(drop).unwrap_err().to_string()
    };
    for name in ["end", "if", "let", "while", "_arm", "2dof"] {
        let text = using(name, name);
        let expected = format!("error[reserved-name]: the part `{name}` cannot be used by this");
        assert!(text.contains(&expected), "{text}");
        assert!(text.contains("give the part another name in its own file"), "{text}");
    }
    // The name that suggests itself is not one either.
    let text = using("while", "while_");
    assert!(text.contains("nothing is called `while_` here"), "{text}");
    assert!(text.contains("the part `while` cannot be used by this name"), "{text}");
    // Such a robot alone is a model.
    let mut project = Project::default();
    project.add_mechanism(arm_named("end"));
    run(&project, "end", 0.01, 1e-6).unwrap();
}
