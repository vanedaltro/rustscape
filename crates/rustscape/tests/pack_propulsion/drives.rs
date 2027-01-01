//! Battery, controller, motor and propeller together, in the three depths.

use std::sync::Arc;

use rustscape::solver::{Settings, Simulator};

use crate::PACKS;
use crate::bench::{text, try_compile};

const EXAMPLE: &str =
    include_str!("../../../../packs/propulsion/examples/drive_at_constant_throttle.scape");

/// Everything that takes energy out of the drive, with the name that its integral gets.
const LOSSES: [(&str, &str); 9] = [
    ("E_pack", "pack.heat"),
    ("E_wire", "wire.v * wire.i"),
    ("E_conduction", "controller.conduction"),
    ("E_switching", "controller.switching"),
    ("E_buffer", "controller.buffer"),
    ("E_copper", "motor.copper"),
    ("E_iron", "motor.iron"),
    ("E_bearings", "motor.bearings"),
    ("E_air", "propeller.wake"),
];

/// The example with other texts in place of some of its own, and with the integrals of power, thrust and losses.
fn example(changes: &[(&str, &str)], relative_tolerance: f64) -> Simulator {
    let mut text_of = EXAMPLE.split_once("    components\n").unwrap().1.to_owned();
    for name in ["resistor", "inductor"] {
        text_of = text_of
            .replace(&format!(" = {name}("), &format!(" = foundation.electrical.elements.{name}("));
    }
    for (old, new) in changes {
        assert_eq!(text_of.matches(old).count(), 1, "`{old}`");
        text_of = text_of.replace(old, new);
    }
    let others = [("E_battery", "pack.v * pack.current"), ("pushed", "propeller.thrust")];
    let all = || LOSSES.iter().chain(&others);
    let unit = |name: &str| if name == "pushed" { "N*s" } else { "J" };
    let variables: Vec<String> = all()
        .map(|(name, _)| {
            format!("{name} = {{value = {{0, '{}'}}, priority = priority.high}};\n", unit(name))
        })
        .collect();
    let equations: Vec<String> =
        all().map(|(name, power)| format!("der({name}) == {power};\n")).collect();
    let body = text_of.trim_end().strip_suffix("end").unwrap();
    let sections = format!(
        "components\n{body}\nvariables\n{}end\nequations\n{}end\n",
        variables.concat(),
        equations.concat()
    );
    let model = try_compile(PACKS, &sections).unwrap_or_else(|errors| panic!("{errors}"));
    let settings = Settings {
        relative_tolerance,
        absolute_tolerance: relative_tolerance / 100.0,
        ..Settings::default()
    };
    Simulator::new(Arc::new(model), settings).unwrap_or_else(|errors| panic!("{}", text(&errors)))
}

fn value(run: &Simulator, name: &str) -> f64 {
    run.value(name).unwrap_or_else(|| panic!("no variable `{name}`"))
}

/// What the cells gave until the state of charge `soc`, from 0.9 on: the area below the table of their voltage, which is a straight line
/// from 4.05 V at 0.8 to 4.11 V at 0.9, for four cells of 18,000 C.
fn given(soc: f64) -> f64 {
    assert!(soc > 0.8);
    let line = |soc: f64| 4.05 + 0.6 * (soc - 0.8);
    4.0 * 18_000.0 * (0.9 - soc) * f64::midpoint(line(soc), line(0.9))
}

/// Energy in the capacitor, in the loop of the wires, in the windings of the motor, and in what turns.
fn stored(run: &Simulator, inertia: f64) -> f64 {
    let windings: f64 = (1..=3).map(|k| value(run, &format!("motor.machine.I({k})")).powi(2)).sum();
    (470e-6 * value(run, "controller.link.vc").powi(2)
        + 0.3e-6 * value(run, "loop.i_L").powi(2)
        + 12.5e-6 * windings
        + inertia * value(run, "motor.w").powi(2))
        / 2.0
}

struct Flight {
    /// Means over the last 10 ms.
    thrust: f64,
    power: f64,
    losses: Vec<f64>,
}

/// Flies the example with light blades, so that its speed settles in some hundredths of a second.
#[track_caller]
fn flight(depth: &str, motor: &str) -> Flight {
    let controller = format!(
        "speed_controller(model = propulsion.controllers.detail.{depth}, throttle_start = 0.6, v_start"
    );
    // The averages also show at which speed it ends.
    let machine =
        format!("brushless(model = propulsion.motors.detail.{motor}, w_start = {{725, 'rad/s'}});");
    // Each pulse begins anew, so that errors do not add up.
    let tolerance = if depth == "pulses" { 1e-5 } else { 1e-6 };
    let mut run = example(
        &[
            ("speed_controller(v_start", &controller),
            ("brushless;", &machine),
            ("{5e-5, 'kg*m^2'}", "{1e-6, 'kg*m^2'}, w.priority = priority.none"),
        ],
        tolerance,
    );
    let inertia = 4.5e-6;
    let all: Vec<&str> =
        LOSSES.iter().map(|(name, _)| *name).chain(["pushed", "E_battery"]).collect();
    run.advance(1e-9).unwrap();
    let at_first = stored(&run, inertia);
    run.advance(0.05).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let before: Vec<f64> = all.iter().map(|name| value(&run, name)).collect();
    run.advance(0.06).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let mut means: Vec<f64> =
        all.iter().zip(before).map(|(name, old)| (value(&run, name) - old) / 0.01).collect();
    let gave = given(value(&run, "pack.soc"));
    let lost: f64 = LOSSES.iter().map(|(name, _)| value(&run, name)).sum();
    let missing = gave - lost - (stored(&run, inertia) - at_first);
    println!(
        "{depth}: {gave} J from the cells, {missing:.2e} J missing, {} rad/s",
        value(&run, "motor.w")
    );
    println!("{depth}: {:?} W, thrust and power {:?}", &means[..9], &means[9..]);
    assert!(missing.abs() < 1e-3 * gave, "{depth}: {missing} of {gave} J");
    assert!(run.warnings().is_empty(), "{depth}: {}", text(run.warnings()));
    let power = means.pop().unwrap();
    let thrust = means.pop().unwrap();
    Flight { thrust, power, losses: means }
}

/// What the cells give is in the losses of the parts, in the air or stored, and the depths agree.
#[test]
fn a_drive_accounts_for_its_energy_in_three_depths() {
    let averages = flight("averages", "turns");
    for depth in ["commutation", "pulses"] {
        let other = flight(depth, "windings");
        let errors = [other.thrust / averages.thrust - 1.0, other.power / averages.power - 1.0];
        let losses: Vec<f64> =
            other.losses.iter().zip(&averages.losses).map(|(a, b)| a - b).collect();
        println!("{depth}: thrust and power {errors:?}, losses {losses:?} W more");
        // What the page of the controller states.
        let most = if depth == "pulses" { [0.025, 0.02] } else { [3e-3, 3e-3] };
        assert!(errors[0].abs() < most[0] && errors[1].abs() < most[1], "{depth}: {errors:?}");
    }
}

/// A whole flight with averages at a constant thrust, which another controller holds. While the voltage of the battery
/// falls, its current rises. Near the end, the controller takes power away, and the thrust ends with the battery.
#[test]
fn a_flight_at_constant_thrust_ends_with_an_empty_battery() {
    let wish = "throttle = foundation.signal.continuous.pi_controller(Kp = {0.02, '1/N'}, Ti = {0.3, 's'}, \
         lower = 0, upper = 1);
        goal = foundation.signal.sources.constant(c = {7, 'N'});
        error = foundation.signal.arithmetic.subtract;";
    let links = "connect(goal.y, error.u1); connect(propeller.thrust, error.u2); connect(error.y, throttle.u);
        connect(throttle.y, controller.throttle);";
    let mut run = example(
        &[
            ("throttle = foundation.signal.sources.constant(c = 0.6);", wish),
            ("connect(throttle.y, controller.throttle);", links),
        ],
        1e-5,
    );
    let all = ["propeller.thrust", "pack.current", "pack.v", "controller.limit"];
    let mut limited = None;
    let mut before = [7.0, 0.0, 17.0, 0.0];
    run.advance(10.0).unwrap();
    for step in 1..=360 {
        let time = 10.0 + 10.0 * f64::from(step);
        run.advance(time).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        let now = all.map(|name| value(&run, name));
        if limited.is_none() {
            if now[3] == 2.0 {
                println!("limited after {time} s at {} V, soc {}", now[2], value(&run, "pack.soc"));
                limited = Some(time);
            } else {
                // The controller of the thrust follows the voltage with a delay.
                assert!((now[0] - 7.0).abs() < 0.07, "{now:?} at {time} s");
                assert!(now[1] > before[1] && now[2] < before[2], "{before:?} {now:?} at {time} s");
            }
        } else {
            assert!(now[3] == 2.0 && now[0] < before[0], "{before:?} {now:?} at {time} s");
        }
        before = now;
    }
    let gave = value(&run, "E_battery");
    let losses: f64 = LOSSES[1..].iter().map(|(name, _)| value(&run, name)).sum();
    println!("{before:?}, {gave} J, {} J missing", gave - losses);
    assert!(limited.is_some() && before[0] < 1.0);
    assert!((gave - losses).abs() < 1e-3 * gave, "{gave} J and {losses} J");
}
