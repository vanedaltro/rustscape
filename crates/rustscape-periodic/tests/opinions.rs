//! The operating point of this engine and that which Ohmic finds with the same equations.

mod common;

use std::path::Path;

use common::{close, good, near, value};
use rustscape_analysis::{Analysis, Experiment, linearise, operating_point, small_signal_point};
use rustscape_compile::{Options, compile};
use rustscape_periodic::{Opinion, second_opinion, second_response};
use rustscape_solve::Start;

/// An example of the packages in this repository, with a part of its text replaced.
fn example(pack: &str, name: &str, change: [&str; 2]) -> Experiment {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let mut project = rustscape_lang::model::Project::new();
    for entry in std::fs::read_dir(&packs).expect("the packages") {
        let models = entry.expect("an entry").path().join("models");
        if models.is_dir() {
            project = project.root(models);
        }
    }
    let path = packs.join(pack).join("examples").join(format!("{name}.scape"));
    let text = std::fs::read_to_string(path).expect("the example");
    assert!(text.contains(change[0]), "the example has changed");
    let text = text.replace(change[0], change[1]);
    let project = project.source(format!("{name}.scape"), text);
    let compiled = good(compile(&good(project.model(name, &[])), &Options::default()));
    Experiment::new(compiled.into())
}

const SAME: [&str; 2] = ["", ""];

/// The names of variables that differ.
fn apart(list: &[Opinion]) -> Vec<&str> {
    let differs = |own: &&Opinion| {
        (own.ours - own.theirs).abs() > 1e-3 * own.ours.abs().max(own.theirs.abs()).max(1e-6)
    };
    list.iter().filter(differs).map(|own| own.name.as_str()).collect()
}

/// Our value and theirs.
fn both(list: &[Opinion], name: &str) -> (f64, f64) {
    let own = list.iter().find(|own| own.name == name).unwrap_or_else(|| panic!("no `{name}`"));
    (own.ours, own.theirs)
}

fn ours(list: &[Opinion]) -> Vec<(&str, f64)> {
    list.iter().map(|own| (own.name.as_str(), own.ours)).collect()
}

#[test]
fn an_angle_that_only_the_past_decides_is_free() {
    // The sensor counts turns from where the run began. At rest, any count will do.
    let model = example("driveline", "twisted_shaft", SAME);
    let list = good(second_opinion(&model, &[]));
    assert_eq!(apart(&list), ["angle.A", "angle.phi"]);
    assert_eq!(both(&list, "angle.A").0, 0.0);
    // Ohmic lets the torque grow from nothing, so that its shaft has been twisted.
    close(both(&list, "angle.A").1.to_degrees(), 4.50, 0.005);
    // Where it begins with our values, it keeps them.
    assert_eq!(apart(&good(second_opinion(&model, &ours(&list)))), [""; 0]);
}

#[test]
fn an_engine_can_also_stand_still() {
    let model = example("driveline", "converter_at_stall", SAME);
    let list = good(second_opinion(&model, &[]));
    let (ours_w, theirs_w) = both(&list, "rotor.w");
    // The engine of the example runs with 216 rad/s; without speed it has no torque.
    close(ours_w, 216.0, 1.0);
    assert_eq!(theirs_w, 0.0);
    assert_eq!(apart(&good(second_opinion(&model, &ours(&list)))), [""; 0]);
}

#[test]
fn a_generator_at_rest_can_have_any_angle() {
    let model = example("energy", "generator_with_more_load", SAME);
    let (code, text) = common::refusal(second_opinion(&model, &[]));
    assert!(code == "no-second-opinion" && text.contains("set.motion.phi"), "{text}");
}

#[test]
fn an_arm_can_hang_or_be_level() {
    let model = example("driveline", "drone_arm_that_levels", SAME);
    let point = good(operating_point(&model));
    // Our search ends with a motor that stands still below an arm that hangs, some turns away.
    let (angle, speed) = (value(&point.run, "arm.angle"), value(&point.run, "arm.propeller.w"));
    close(angle.sin(), -1.0, 1e-9);
    close(speed, 0.0, 1e-9);
    // A run over time ends with the other one, and Ohmic stays there.
    let mut run = good(model.simulator());
    good(run.start(&Start::Targets));
    good(run.advance(60.0));
    let compiled = &model.model;
    let end: Vec<(String, f64)> = (0..compiled.symbol_count())
        .map(|k| compiled.symbol_at(k))
        .map(|id| (compiled.name(id), run.value_at(id)))
        .collect();
    let end: Vec<(&str, f64)> = end.iter().map(|(name, value)| (name.as_str(), *value)).collect();
    let list = good(second_opinion(&model, &end));
    close(both(&list, "arm.angle").1, 0.0, 1e-6);
    // 55.3 turns for each second
    near(both(&list, "arm.propeller.w").1, 55.3 * std::f64::consts::TAU, 1e-2);
}

#[test]
fn a_source_that_starts_to_move_has_a_rate() {
    // The plan of the lift grows with 1 m/s^2 from the first moment. Our operating point has
    // the force that this takes for 600 kg; Ohmic lets all sources stand.
    let model = example("mechanics", "lift_with_counterweight", SAME);
    let list = good(second_opinion(&model, &[]));
    assert_eq!(apart(&list), ["motor.f", "cabin.f"]);
    let (ours, theirs) = both(&list, "motor.f");
    close(theirs - ours, 600.0, 1e-6);
    // Without the slope, nothing differs.
    let still = ["slope = {1, 'm/s^2'}", "slope = {0, 'm/s^2'}"];
    let model = example("mechanics", "lift_with_counterweight", still);
    assert_eq!(apart(&good(second_opinion(&model, &[]))), [""; 0]);
}

#[test]
fn a_filter_has_the_same_response_in_both_engines() {
    let model = common::scape(&["component filter
        inputs
            s = {0, 'V'};
        end
        components
            source = foundation.electrical.sources.controlled_voltage;
            r1 = foundation.electrical.elements.resistor(R = {50, 'Ohm'});
            c1 = foundation.electrical.elements.capacitor(c = {196.726, 'pF'});
            l2 = foundation.electrical.elements.inductor(l = {1.28759, 'uH'});
            c3 = foundation.electrical.elements.capacitor(c = {636.62, 'pF'});
            l4 = foundation.electrical.elements.inductor(l = {1.28759, 'uH'});
            c5 = foundation.electrical.elements.capacitor(c = {196.726, 'pF'});
            r2 = foundation.electrical.elements.resistor(R = {50, 'Ohm'});
            g = foundation.electrical.elements.reference;
        end
        connections
            connect(s, source.vT);
            connect(source.p, r1.p);
            connect(r1.n, c1.p, l2.p);
            connect(l2.n, c3.p, l4.p);
            connect(l4.n, c5.p, r2.p);
            connect(source.n, c1.n, c3.n, c5.n, r2.n, g.V);
        end
    end"]);
    let frequencies = [1e6, 5e6, 10e6, 20e6, 50e6];
    let theirs = good(second_response(&model, "s", "r2.v", &frequencies));
    let point = good(small_signal_point(&model, Analysis::Frequency));
    let linear = good(linearise(&point.run, &["s"], &["r2.v"]));
    let response = good(linear.frequency_response(&frequencies)).values(0, 0);
    for ((theirs, ours), f) in theirs.iter().zip(response).zip(frequencies) {
        close((*theirs - ours).abs(), 0.0, 1e-9 * ours.abs());
        // Butterworth of order 5 with 10 MHz, from parts with six digits
        near(ours.abs(), 0.5 / (1.0 + (f / 10e6).powi(10)).sqrt(), 1e-4);
    }
}
