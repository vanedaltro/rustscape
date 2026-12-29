//! Take-offs on bodies that the package did not make: the component and the mechanism that
//! `rustscape waves write` makes from a file, and ports of other mechanisms.

use rustscape::session::{Options, Project};
use rustscape::waves::{
    Coefficients, FitOptions, Heave, Memory, Motion, ReadOptions, Sea, SeaOptions, Spectrum, open,
};

use crate::{W, audit, near, root, run_with, stored, value, with_packages};

/// The sphere of `docs/examples/water`, and its memory.
fn sphere() -> (Coefficients, Memory) {
    let path = root().join("docs/examples/water/sphere");
    let own = open(&path, &ReadOptions::default()).unwrap();
    let own = own.repair(&own.check()).unwrap().coefficients;
    let place = Coefficients::place(0, Motion::Heave);
    let memory = Memory::fit(&own, &[place], &FitOptions { error: 0.03, ..FitOptions::default() });
    (own, memory.unwrap())
}

/// The text of the component as the command writes it.
fn written(own: &Coefficients, memory: &Memory, sea: &Sea) -> String {
    let heave =
        Heave { name: "ball", coefficients: own, body: 0, memory, mass: None, sea: Some(sea) };
    heave.text().unwrap()
}

fn beside(text: &str, name: &str, other: &str) -> Project {
    let text = format!("component trial\n{}\nend\n", text.replace("M.", "marine."));
    let mut project = Project::from_text("trial.scape", &text);
    project.add_text(format!("{name}.scape"), other);
    with_packages(project)
}

fn usual(stop: f64) -> Options {
    Options { rtol: 1e-7, atol: 1e-9, energy: true, ..Options::until(stop) }
}

/// The amplitude in a regular wave is that of the linear equations with the memory of the file.
#[test]
fn the_written_sphere_drives_a_generator() {
    let (own, memory) = sphere();
    let options = SeaOptions { soft_start: 16.0, ..SeaOptions::of(&own) };
    let sea = Sea::regular(1.0, 8.0, &options).unwrap();
    let text = "components
           body = ball; x = M.systems.driven_generator(damping = {500, 'kN*s/m'}, R_iron = {1e9, 'Ohm'});
           line = foundation.electrical.sources.dc_voltage(v0 = {5, 'kV'});
         end
         connections
           connect(body.R, x.R); connect(x.C, *); connect(x.P, line.p); connect(x.N, line.n, *);
         end
         variables
           taken = {0, 'W'};
         end
         equations
           taken == integ(x.absorbed, {8, 's'})/{8, 's'};
         end";
    let run =
        run_with(&beside(text, "ball", &written(&own, &memory, &sea)), "trial", &usual(120.0));
    let (damping, added) = memory.at(W);
    // What the controller of the converter adds: 4 K^2/(L b^2).
    let more = 1600.0;
    let body = &own.bodies[0];
    let mass = body.volume.unwrap() * own.density;
    let stiffness = body.stiffness.as_ref().unwrap()[(2, 2)];
    let place = Coefficients::place(0, Motion::Heave);
    let push = sea.force(&own, place).unwrap()[0].amplitude;
    let speed =
        push / (damping[(0, 0)] + 5e5).hypot(W * (mass + more + added[(0, 0)]) - stiffness / W);
    near(value(&run, "taken"), 0.5 * 5e5 * speed * speed, 2e-4);
    audit(&run, &["body"]);

    // The function of the package reads the same from the matrices in the text.
    let text = "parameters
           [more, sent] = M.tuning.memory_at({2*pi/8, 'rad/s'}, CHANGE, FEEL, GIVE);
         end
         variables
           a = {0, 'kg'}; r = {0, 'kg/s'};
         end
         equations
           a == more; r == sent;
         end";
    let list = |values: &[f64], unit: &str| {
        let own: Vec<String> = values.iter().map(|own| format!("{own:?}")).collect();
        format!("{{[{}], '{unit}'}}", own.join(", "))
    };
    let states = memory.states();
    let input = memory.input.values();
    let text = text
        .replace(
            "CHANGE",
            &format!("reshape({}, {states}, {states})'", list(memory.state.values(), "1/s")),
        )
        .replace("FEEL", &format!("{}'", list(input, "1/s")))
        .replace("GIVE", &list(input, "kg/s"));
    let run = run_with(&beside(&text, "none", ""), "trial", &Options::until(0.1));
    near(value(&run, "r"), damping[(0, 0)], 1e-9);
    near(value(&run, "a"), added[(0, 0)] - memory.added_mass_infinite[(0, 0)], 1e-9);
}

/// Both take-offs in an irregular sea with 200 waves.
#[test]
fn the_written_sphere_in_an_irregular_sea_accounts_for_its_energy() {
    let (own, memory) = sphere();
    let spectrum = Spectrum::jonswap(2.0, 8.0, 3.3).unwrap();
    let options = SeaOptions { seed: 3, soft_start: 16.0, ..SeaOptions::of(&own) };
    let sea = Sea::irregular(&spectrum, &options).unwrap();
    let ball = written(&own, &memory, &sea);
    for (part, delivered, givers) in [
        ("generators.linear_generator", "load.v*load.i", &[][..]),
        ("hydraulics.take_off", "x.delivered", &["x.low", "x.high"][..]),
    ] {
        let text = format!(
            "components
               body = ball; x = M.{part};
               load = foundation.electrical.elements.resistor(R = {{4, 'Ohm'}});
             end
             connections
               connect(body.R, x.R); connect(x.C, *); connect(x.p, load.p); connect(x.n, load.n, *);
             end
             variables
               in = {{0, 'J'}}; out = {{0, 'J'}}; warm = {{0, 'J'}};
             end
             equations
               in == integ(x.absorbed); out == integ({delivered}); warm == integ(x.heat);
             end"
        );
        let run = run_with(&beside(&text, "ball", &ball), "trial", &usual(100.0));
        audit(&run, &[&["body"], givers].concat());
        let [taken, given, warm] = ["in", "out", "warm"].map(|name| value(&run, name));
        let left = taken - given - warm - stored(&run, "x.");
        assert!(given > 0.0 && left.abs() < 1e-3 * taken, "{part}: {left} of {taken}");
        let report = run.energy().unwrap();
        assert!(report.account("load").unwrap().dissipated > 1e5, "{report}");
    }
}

/// The sphere falls into water at rest. What it had is what the damper and the waves
/// that it makes have taken, and what is still there.
#[test]
fn the_written_sphere_loses_what_its_waves_carry_away() {
    let (own, memory) = sphere();
    let ball =
        Heave { name: "ball", coefficients: &own, body: 0, memory: &memory, mass: None, sea: None };
    let text = "components
           body = ball(z0 = {1, 'm'}); x = foundation.mechanical.translational.damper(D = {50, 'kN*s/m'});
         end
         connections
           connect(body.R, x.R); connect(x.C, *);
         end";
    let run = run_with(&beside(text, "ball", &ball.text().unwrap()), "trial", &usual(40.0));
    let report = run.energy().unwrap();
    let [body, damper] = ["body", "x"].map(|name| report.account(name).unwrap());
    // The stiffness of the table for one metre.
    let first = 0.5 * own.bodies[0].stiffness.as_ref().unwrap()[(2, 2)];
    assert!(body.resolved && body.dissipated > 0.3 * first, "{report}");
    assert!((body.dissipated + damper.dissipated - first).abs() < 1e-3 * first, "{report}");
    assert!((body.stored + first).abs() < 1e-3 * first, "{report}");
    assert!(body.mismatch.unwrap() < 1e-5 * first, "{report}");
}

/// The default float as a mechanism, without waves.
const BUOY: &str = "mechanism buoy
    nodes
        top = foundation.mechanical.translational.translational;
    end
    bodies
        ball = point({270, 't'});
    end
    joints
        heave = prismatic(ground, ball, [0 0 1], start = {1, 'm'});
    end
    contacts
        water = added_mass(ball, mass = {[0 0 0; 0 0 0; 0 0 130], 't'});
        lift = buoyancy(ball, stiffness = {[0 0 0; 0 0 0; 0 0 800], 'kN/m'}, ...
            lift = {270, 't'} * {9.80665, 'm/s^2'});
        wake = memory(ball, rates = {[-1.2 -1.2 1.2 0], '1/s'}, ...
            from_v = {[0 0 120; 0 0 0], 'kN/m'}, force = [0 0 1; 0 0 0]);
    end
    ports
        top = joint(heave);
    end
end
";

/// A mechanism and the component move alike, with a generator and with a brake.
#[test]
fn a_port_of_a_mechanism_works_like_the_component() {
    for (part, wires) in [
        (
            "x1 = M.generators.linear_generator(x_start = {1, 'm'}); r1 = foundation.electrical.elements.resistor(R = {15, 'Ohm'});
             x2 = M.generators.linear_generator(x_start = {1, 'm'}); r2 = foundation.electrical.elements.resistor(R = {15, 'Ohm'});",
            "connect(x1.p, r1.p); connect(x1.n, r1.n, *); connect(x2.p, r2.p); connect(x2.n, r2.n, *);",
        ),
        (
            "x1 = M.brakes.latch(hold_time = {0.7, 's'}); x2 = M.brakes.latch(hold_time = {0.7, 's'});",
            "",
        ),
        (
            "x1 = M.hydraulics.take_off(x_start = {1, 'm'}); r1 = foundation.electrical.elements.resistor(R = {2, 'Ohm'});
             x2 = M.hydraulics.take_off(x_start = {1, 'm'}); r2 = foundation.electrical.elements.resistor(R = {2, 'Ohm'});",
            "connect(x1.p, r1.p); connect(x1.n, r1.n, *); connect(x2.p, r2.p); connect(x2.n, r2.n, *);",
        ),
    ] {
        let text = format!(
            "components
               one = buoy; two = M.bodies.round_float(heights = {{0, 'm'}}, z_start = {{1, 'm'}}); {part}
             end
             connections
               connect(one.top, x1.R); connect(two.R, x2.R); connect(x1.C, x2.C, *); {wires}
             end"
        );
        for time in [0.8, 2.3, 6.0] {
            let run = run_with(&beside(&text, "buoy", BUOY), "trial", &usual(time));
            let [one, two] = ["one.heave.q", "two.z"].map(|name| value(&run, name));
            assert!((one - two).abs() < 1e-5, "{part} at {time} s: {one} and {two}");
        }
    }
}

/// A flap on a hinge pushes a cylinder that is fixed to the ground: the way of the rod follows
/// from the geometry.
#[test]
fn a_flap_pushes_a_cylinder_between_two_points() {
    let flap = "mechanism flap
    nodes
        rod = foundation.mechanical.translational.translational;
        push = foundation.mechanical.rotational.rotational;
    end
    bodies
        plate = block({20, 't'}, {[1 8 10], 'm'}, at = {[0 0 5], 'm'});
    end
    joints
        hinge = revolute(ground, plate, [0 1 0], damping = {50, 'kN*m*s/rad'});
    end
    ports
        rod = line(ground, plate, on_first = {[-6 0 0], 'm'}, on_second = {[0 0 4], 'm'});
        push = spin(plate, [0 1 0]);
    end
end
";
    let text = "components
           body = flap; wave = foundation.signal.sources.sine(amp = {1000, 'kN*m'}, frequency = {0.125, 'Hz'});
           hand = foundation.mechanical.sources.torque; lift = foundation.mechanical.rotational.spring(spr_rate = {4e6, 'N*m/rad'});
           x = M.hydraulics.take_off; load = foundation.electrical.elements.resistor(R = {2, 'Ohm'});
         end
         connections
           connect(wave.y, hand.S); connect(hand.R, body.push, lift.R); connect(hand.C, lift.C, *);
           connect(body.rod, x.R); connect(x.C, *); connect(x.p, load.p); connect(x.n, load.n, *);
         end";
    let run = run_with(&beside(text, "flap", flap), "trial", &usual(18.0));
    let angle = value(&run, "body.hinge.q");
    let far = (6.0 + 4.0 * angle.sin()).hypot(4.0 * angle.cos());
    let rest = 52.0_f64.sqrt();
    assert!(angle.abs() > 0.05, "{angle}");
    near(value(&run, "x.x"), far - rest, 1e-5);
    audit(&run, &["hand", "body.rod", "x.low", "x.high"]);
}
