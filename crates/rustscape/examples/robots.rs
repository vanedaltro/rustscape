//! Two robots on wheels with electric motors: one that keeps its balance on two
//! wheels, and one that drives and turns on four.
//!
//! `cargo run --example robots DIRECTORY` also writes films that viewers for
//! glTF play.

use std::f64::consts::FRAC_PI_2;

use rustscape::multibody::{
    Assembled, BodyId, Contact, Frame, Joint, MassProperties, Mechanism, Shape,
};
use rustscape::session::{CompileOptions, Error, Options, Project, Simulation};

/// Radius and width of a wheel in m, and its mass in kg.
pub const WHEEL: [f64; 3] = [0.05, 0.03, 0.25];

/// A motor with the resistance of its winding, for the axle of one wheel.
const DRIVE: &str = "
component drive
    parameters
        R = {2, 'Ohm'};
        K = {0.3, 'V*s/rad'};
    end
    nodes
        p = foundation.electrical.electrical;
        n = foundation.electrical.electrical;
        axle = foundation.mechanical.rotational.rotational;
    end
    components
        winding = foundation.electrical.elements.resistor(R = R);
        machine = foundation.electrical.elements.rotational_converter(K = K);
        frame = foundation.mechanical.rotational.reference;
    end
    connections
        connect(p, winding.p);
        connect(winding.n, machine.p);
        connect(machine.n, n);
        connect(machine.R, axle);
        connect(machine.C, frame.W);
    end
end";

/// The voltage for both wheels from how far the robot leans and how far its left
/// wheel turned. The wheel is at rest on the ground if both grow by the same
/// angle in opposite senses. The gains minimise a weighted sum of all deviations
/// and of the voltage.
const BALANCE: &str = "
component balance
    inputs
        lean = {0, 'rad'};
        fall = {0, 'rad/s'};
        turn = {0, 'rad'};
        roll = {0, 'rad/s'};
    end
    outputs
        voltage = {0, 'V'};
    end
    parameters
        radius = {0.05, 'm/rad'};
        by_place = {9, 'V/m'};
        by_speed = {19, 'V*s/m'};
        by_lean = {40, 'V/rad'};
        by_fall = {6, 'V*s/rad'};
    end
    equations
        voltage == by_place*radius*(turn + lean) + by_speed*radius*(roll + fall) + by_lean*lean + by_fall*fall;
    end
end";

const BALANCER: &str = "
component balancer
    components
        robot = segway;
        left = drive;
        right = drive;
        supply = foundation.electrical.sources.controlled_voltage;
        ground = foundation.electrical.elements.reference;
        lean = foundation.mechanical.sensors.rotational_motion(phi = {5, 'deg'});
        turn = foundation.mechanical.sensors.rotational_motion(phi = {-5, 'deg'});
        frame = foundation.mechanical.rotational.reference;
        controller = balance;
    end
    connections
        connect(robot.lean, lean.R);
        connect(robot.left, left.axle, turn.R);
        connect(robot.right, right.axle);
        connect(lean.C, turn.C, frame.W);
        connect(lean.A, controller.lean);
        connect(lean.W, controller.fall);
        connect(turn.A, controller.turn);
        connect(turn.W, controller.roll);
        connect(controller.voltage, supply.vT);
        connect(supply.p, left.p, right.p);
        connect(supply.n, left.n, right.n, ground.V);
    end
end";

const ROVER: &str = "
component rover
    parameters
        left = {6, 'V'};
        right = {6, 'V'};
    end
    components
        robot = vehicle;
        left_battery = foundation.electrical.sources.dc_voltage(v0 = left);
        right_battery = foundation.electrical.sources.dc_voltage(v0 = right);
        ground = foundation.electrical.elements.reference;
        a = drive;
        b = drive;
        c = drive;
        d = drive;
    end
    connections
        connect(left_battery.p, a.p, b.p);
        connect(right_battery.p, c.p, d.p);
        connect(ground.V, left_battery.n, right_battery.n, a.n, b.n, c.n, d.n);
        connect(a.axle, robot.front_left);
        connect(b.axle, robot.rear_left);
        connect(c.axle, robot.front_right);
        connect(d.axle, robot.rear_right);
    end
end";

/// Adds a wheel that turns about y and touches the ground.
fn wheel(m: &mut Mechanism, name: &str, body: BodyId, place: [f64; 3], damping: f64) {
    let [radius, width, mass] = WHEEL;
    // Cylinders lie along z.
    let across = Frame::identity().turned([1.0, 0.0, 0.0], FRAC_PI_2);
    let own = MassProperties::cylinder(mass, radius, width).placed(&across);
    let own = m.body(&format!("{name}_wheel"), own);
    let axle = Joint::revolute([0.0, 1.0, 0.0]).on_parent(Frame::at(place)).damped(damping);
    let axle = m.joint(name, body, own, axle);
    m.port(axle);
    let rim = Shape::Cylinder { radius, height: width }.at(across);
    m.show(own, rim.clone(), [0.15, 0.15, 0.17, 1.0]);
    let spoke = Shape::Block { size: [1.6 * radius, 1.1 * width, 0.2 * radius] };
    m.show(own, spoke, [0.9, 0.9, 0.9, 1.0]);
    let floor = (BodyId::GROUND, Shape::Plane);
    m.contact(&format!("{name}_grip"), floor, (own, rim), Contact::with_friction(0.8));
}

fn floor(m: &mut Mechanism) {
    m.show(BodyId::GROUND, Shape::Plane, [0.75, 0.78, 0.75, 1.0]);
}

/// How far a wheel sinks in when it carries a mass at the two ends of its rim.
fn sunk(mass: f64) -> f64 {
    mass * 9.80665 / 2.0 / Contact::default().stiffness
}

/// A body above two wheels that begins with a lean of 5 degrees.
#[must_use]
pub fn segway() -> Mechanism {
    let mut m = Mechanism::new("segway");
    floor(&mut m);
    let size = [0.08, 0.2, 0.25];
    let above = Frame::at([0.0, 0.0, 0.12]);
    let body = m.body("body", MassProperties::block(2.0, size).placed(&above));
    m.show(body, Shape::Block { size }.at(above), [0.85, 0.37, 0.1, 1.0]);
    let half = 2.5_f64.to_radians();
    let height = WHEEL[0] - sunk(1.0 + WHEEL[2]);
    let start = [0.0, 0.0, height, half.cos(), 0.0, half.sin(), 0.0];
    m.joint("free", BodyId::GROUND, body, Joint::free().starting_at(&start));
    wheel(&mut m, "left", body, [0.0, 0.12, 0.0], 0.0);
    wheel(&mut m, "right", body, [0.0, -0.12, 0.0], 0.0);
    // A gyroscope that measures the lean.
    m.spin_port("lean", body, [0.0, 1.0, 0.0]);
    m
}

/// A box on four wheels.
#[must_use]
pub fn vehicle() -> Mechanism {
    let mut m = Mechanism::new("vehicle");
    floor(&mut m);
    let size = [0.35, 0.2, 0.08];
    let above = Frame::at([0.0, 0.0, 0.03]);
    let body = m.body("body", MassProperties::block(3.0, size).placed(&above));
    m.show(body, Shape::Block { size }.at(above), [0.12, 0.47, 0.71, 1.0]);
    let height = WHEEL[0] - sunk(0.75 + WHEEL[2]);
    let start = [0.0, 0.0, height, 1.0, 0.0, 0.0, 0.0];
    m.joint("free", BodyId::GROUND, body, Joint::free().starting_at(&start));
    for (name, x, y) in [
        ("front_left", 0.12, 0.125),
        ("rear_left", -0.12, 0.125),
        ("front_right", 0.12, -0.125),
        ("rear_right", -0.12, -0.125),
    ] {
        wheel(&mut m, name, body, [x, y, 0.0], 0.002);
    }
    m
}

/// The two robots in their circuits.
#[must_use]
pub fn project() -> Project {
    let mut project = Project::from_text("drive.scape", DRIVE);
    project.add_text("balance.scape", BALANCE);
    project.add_text("balancer.scape", BALANCER);
    project.add_text("rover.scape", ROVER);
    project.add_mechanism(segway());
    project.add_mechanism(vehicle());
    project
}

/// Runs a model for some seconds, and calls a function 25 times a second.
///
/// # Errors
///
/// Fails if the model cannot run, or if the function fails.
pub fn drive(
    model: &str,
    values: &[(&str, &str)],
    seconds: u32,
    mut each: impl FnMut(&Simulation) -> Result<(), Error>,
) -> Result<(), Error> {
    let model = project().model(Some(model), values)?.compile(&CompileOptions::default())?;
    let mut run = model.simulate(&Options::until(f64::from(seconds)))?;
    run.start()?;
    each(&run)?;
    for step in 1..=25 * seconds {
        run.advance_to(0.04 * f64::from(step))?;
        each(&run)?;
    }
    Ok(())
}

fn film(
    model: &str,
    values: &[(&str, &str)],
    seconds: u32,
    robot: &Assembled,
) -> Result<Vec<u8>, Error> {
    let mut film = robot.record();
    drive(model, values, seconds, |run| {
        let state = robot.state_with(|name| run.value(&format!("robot.{name}"), None).ok())?;
        Ok(film.add(run.time(), &state)?)
    })?;
    Ok(film.to_glb()?)
}

/// Runs both robots.
///
/// # Errors
///
/// Fails if one of them cannot run or a film cannot be written.
pub fn main() -> Result<(), Error> {
    let place = std::env::args().nth(1).map(std::path::PathBuf::from);
    for (model, values, seconds, robot) in [
        ("balancer", &[][..], 6, segway()),
        ("rover", &[("left", "-1 V"), ("right", "9 V")][..], 4, vehicle()),
    ] {
        let bytes = film(model, values, seconds, &robot.assemble()?)?;
        println!("{model}: {seconds} s in {} KiB", bytes.len() / 1024);
        if let Some(place) = &place {
            let file = place.join(format!("{model}.glb"));
            std::fs::write(&file, bytes).map_err(|error| {
                let text = format!("cannot write `{}`: {error}", file.display());
                rustscape::Diagnostic::error("unwritable-file", text)
            })?;
        }
    }
    Ok(())
}
