//! Models of the size that people simulate, from different domains.

use std::fmt::Write;
use std::sync::Arc;

use rustscape_compile::CompiledModel;

/// A model that is made of many equal parts.
fn chain(
    name: &str,
    imports: &[&str],
    ends: (&str, &str),
    count: usize,
    part: impl Fn(usize) -> (String, String),
) -> String {
    let mut text: String = imports.iter().fold(String::new(), |mut text, import| {
        writeln!(text, "import foundation.{import}.*;").unwrap();
        text
    });
    let (parts, joints): (Vec<_>, Vec<_>) = (1..=count).map(part).unzip();
    write!(
        text,
        "component {name}\n  components\n{}\n{}\n  end\n  connections\n{}\n{}\n  end\nend\n",
        ends.0,
        parts.join("\n"),
        ends.1,
        joints.join("\n")
    )
    .unwrap();
    text
}

/// Resistors, and a diode with a capacitor from each joint to ground.
fn diode_ladder() -> String {
    chain(
        "diode_ladder",
        &["electrical.elements"],
        (
            "g = reference; r0 = resistor(R = {1, 'Ohm'});
             s = foundation.electrical.sources.ac_voltage(amp = {5, 'V'}, frequency = {50, 'Hz'});",
            "connect(s.n, g.V); connect(s.p, r0.p); connect(r0.n, r1.p);",
        ),
        40,
        |k| {
            let last = if k == 40 { String::new() } else { format!(", r{}.p", k + 1) };
            (
                format!(
                    "r{k} = resistor(R = {{10, 'Ohm'}}); d{k} = exponential_diode; \
                     c{k} = capacitor(c = {{10, 'uF'}});"
                ),
                format!("connect(r{k}.n, d{k}.p, c{k}.p{last}); connect(d{k}.n, c{k}.n, g.V);"),
            )
        },
    )
}

/// A rod that is heated at one end and radiates everywhere.
fn hot_rod() -> String {
    chain(
        "hot_rod",
        &["thermal.elements"],
        (
            "cold = foundation.thermal.sources.constant_temperature(T0 = {300, 'K'});
             hot = foundation.thermal.sources.constant_temperature(T0 = {900, 'K'}); zero = reference;",
            "connect(hot.A, cold.A, zero.H); connect(hot.B, r1.A);",
        ),
        60,
        |k| {
            let last = if k == 60 { String::new() } else { format!(", r{}.A", k + 1) };
            (
                format!(
                    "r{k} = resistance(resistance = {{0.5, 'K/W'}}); \
                     m{k} = mass(mass = {{0.01, 'kg'}}, sp_heat = {{500, 'J/(kg*K)'}}); \
                     s{k} = radiation(area = {{0.001, 'm^2'}}, rad_tr_coeff = {{5e-8, 'W/(m^2*K^4)'}});"
                ),
                format!("connect(r{k}.B, m{k}.M, s{k}.A{last}); connect(s{k}.B, cold.B);"),
            )
        },
    )
}

/// Wagons with friction, joined by springs and dampers.
fn train() -> String {
    chain(
        "train",
        &["translational"],
        (
            "ground = world; pull = sources.constant_force(f0 = {3000, 'N'});",
            "connect(pull.R, m1.R);",
        ),
        30,
        |k| {
            let mut parts = format!(
                "m{k} = mass(mass = {{2, 'kg'}}); f{k} = friction(visc_coef = {{10, 'N*s/m'}});"
            );
            let mut joints = String::new();
            if k < 30 {
                let next = k + 1;
                write!(parts, " s{k} = spring; d{k} = damper;").unwrap();
                joints =
                    format!("connect(m{k}.R, s{k}.F, d{k}.F); connect(s{k}.B, d{k}.B, m{next}.R);");
            }
            (parts, format!("connect(m{k}.R, f{k}.F); connect(f{k}.B, ground.R); {joints}"))
        },
    )
}

/// Many copies of an example.
fn copies(name: &str, example: &str, count: usize) -> String {
    chain(name, &[], ("", ""), count, |k| (format!("part{k} = {example};"), String::new()))
}

/// The networks, with the length of a step that suits each.
pub fn networks() -> Vec<(&'static str, f64, Arc<CompiledModel>)> {
    let example = |name: &str| {
        let files = super::examples();
        let file = files.iter().find(|file| file.file_stem().is_some_and(|stem| stem == name));
        (format!("{name}.scape"), std::fs::read_to_string(file.unwrap()).unwrap())
    };
    let motors = [example("motor_drive")];
    let magnets = [example("lifting_magnet")];
    vec![
        ("diode_ladder", 1e-5, super::model_with(&diode_ladder(), &[])),
        ("hot_rod", 1e-2, super::model_with(&hot_rod(), &[])),
        ("train", 1e-4, super::model_with(&train(), &[])),
        ("motors", 1e-4, super::model_with(&copies("motors", "motor_drive", 20), &motors)),
        ("magnets", 1e-6, super::model_with(&copies("magnets", "lifting_magnet", 10), &magnets)),
    ]
}
