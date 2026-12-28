//! Short ways to write circuits, for the tests of parts of circuit boards.

use std::fmt::Write as _;

use rustscape::solver::Settings;

use crate::PACKS;
use crate::bench::Bench;

/// k/q in V/K.
pub const K_Q: f64 = 1.380_649e-23 / 1.602_176_634e-19;

/// Components with short names: `V` for a direct voltage, `I` for a direct current, `R`,
/// `C` and `L` with a value in SI units, `P` for pulses, and others as they are.
/// Connections are nets, separated by semicolons; `0` is the reference.
pub fn circuit(parts: &[(&str, &str)], nets: &str) -> String {
    circuit_with("", parts, nets)
}

/// Like [`circuit`], with other sections before it.
pub fn circuit_with(before: &str, parts: &[(&str, &str)], nets: &str) -> String {
    let mut text = format!("{before}\ncomponents\n");
    for (name, part) in parts {
        let library = "foundation.electrical";
        let (kind, value) = part.split_once(' ').unwrap_or((part, ""));
        let part = match kind {
            "V" => format!("{library}.sources.dc_voltage(v0 = {{{value}, 'V'}})"),
            "I" => format!("{library}.sources.dc_current(i0 = {{{value}, 'A'}})"),
            "R" => format!("{library}.elements.resistor(R = {{{value}, 'Ohm'}})"),
            "C" => format!("{library}.elements.capacitor(c = {{{value}, 'F'}})"),
            "L" => format!("{library}.elements.inductor(l = {{{value}, 'H'}})"),
            "T" => {
                format!("foundation.thermal.sources.constant_temperature(T0 = {{{value}, 'K'}})")
            }
            // Volts from t_delay on for t_width, with steep edges.
            "P" => {
                let [volts, delay, width] = value.split(' ').collect::<Vec<_>>()[..] else {
                    panic!("`{value}`")
                };
                format!(
                    "{library}.sources.pulse_voltage(v_high = {{{volts}, 'V'}}, t_delay = {{{delay}, 's'}}, t_width = {{{width}, 's'}}, t_rise = {{1, 'ns'}}, t_fall = {{1, 'ns'}}, t_period = {{1000, 's'}})"
                )
            }
            _ => (*part).to_owned(),
        };
        let _ = writeln!(text, "{name} = {part};");
    }
    text += "end\nconnections\n";
    for net in nets.split(';').filter(|net| !net.trim().is_empty()) {
        let nodes: Vec<&str> =
            net.split_whitespace().map(|node| if node == "0" { "*" } else { node }).collect();
        let _ = writeln!(text, "connect({});", nodes.join(", "));
    }
    text + "end\n"
}

/// Tolerances for runs with thousands of events.
pub fn loose() -> Settings {
    Settings { relative_tolerance: 1e-6, absolute_tolerance: 1e-9, ..Settings::default() }
}

#[track_caller]
pub fn run_with(settings: Settings, sections: &str) -> Bench {
    Bench::with(PACKS, sections, settings, &[])
}

/// Integrals `name` of expressions, which give means and parts of a frequency. Their
/// typical size is one of their unit.
pub fn integrals(items: &[(&str, &str, &str)]) -> String {
    let mut text = "\nvariables\n".to_owned();
    for (name, unit, _) in items {
        let _ = writeln!(
            text,
            "{name} = {{value = {{0, '{unit}'}}, priority = priority.high, nominal = {{1, '{unit}'}}}};"
        );
    }
    text += "end\nequations\n";
    for (name, _, expression) in items {
        let _ = writeln!(text, "der({name}) == {expression};");
    }
    text + "end\n"
}

/// The first time after `from` at which a variable passes a value, found in steps of `step`.
#[track_caller]
pub fn passes(run: &mut Bench, name: &str, value: f64, from: f64, step: f64) -> f64 {
    let from = from.max(run.run.time());
    run.to(from);
    let above = run.value(name) > value;
    for k in 1..2_000_000 {
        let before = run.value(name);
        let time = from + f64::from(k) * step;
        let after = run.to(time).value(name);
        if (after > value) != above {
            return time - step * (after - value) / (after - before);
        }
    }
    panic!("`{name}` never passes {value}");
}
