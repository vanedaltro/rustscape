//! Writes `modelDescription.xml`.

use std::collections::BTreeMap;
use std::fmt::Write;

use rustscape_analysis::si_unit;
use rustscape_units::{Base, Dimension, Unit};

use crate::interface::{Entry, Interface};
use crate::package::Package;
use crate::standard::VERSION;

/// The categories of messages, with what they are for.
pub const CATEGORIES: [(&str, &str); 2] = [
    ("logStatusWarning", "What is probably wrong with a model or a run"),
    ("logStatusError", "Why a function failed; also sent if logging is off"),
];

/// Writes text into an attribute.
fn attribute(xml: &mut String, name: &str, value: &str) {
    let _ = write!(xml, " {name}=\"");
    for character in value.chars() {
        match character {
            '&' => xml.push_str("&amp;"),
            '<' => xml.push_str("&lt;"),
            '>' => xml.push_str("&gt;"),
            '"' => xml.push_str("&quot;"),
            '\t' | '\n' | '\r' => {
                let _ = write!(xml, "&#{};", u32::from(character));
            }
            // XML has no way to write these.
            '\0'..='\x1f' | '\u{fffe}' | '\u{ffff}' => xml.push('\u{fffd}'),
            other => xml.push(other),
        }
    }
    xml.push('"');
}

fn number(xml: &mut String, name: &str, value: f64) {
    let _ = write!(xml, " {name}=\"{value:?}\"");
}

/// A declared unit, and the coherent SI unit in which all values are.
struct Units {
    si: Unit,
    /// None if both are the same.
    display: Option<Unit>,
}

impl Units {
    fn of(entry: &Entry) -> Self {
        let (declared, order) = &entry.unit;
        let si = Unit::si(si_unit(declared, *order).dimension());
        let shown = *order == 0 && declared.to_string() != si.to_string();
        Self { display: shown.then(|| declared.clone()), si }
    }
}

fn units(xml: &mut String, entries: &[Entry]) {
    let mut all: BTreeMap<String, (Dimension, BTreeMap<String, Unit>)> = BTreeMap::new();
    for entry in entries {
        let Units { si, display } = Units::of(entry);
        let own = all.entry(si.to_string()).or_insert((si.dimension(), BTreeMap::new()));
        own.1.extend(display.map(|unit| (unit.to_string(), unit)));
    }
    xml.push_str("  <UnitDefinitions>\n");
    for (name, (dimension, displays)) in all {
        xml.push_str("    <Unit");
        attribute(xml, "name", &name);
        xml.push_str(">\n");
        base_unit(xml, dimension);
        for (name, unit) in displays {
            xml.push_str("      <DisplayUnit");
            attribute(xml, "name", &name);
            number(xml, "factor", 1.0 / unit.scale());
            if unit.offset() != 0.0 {
                number(xml, "offset", -unit.offset() / unit.scale());
            }
            xml.push_str("/>\n");
        }
        xml.push_str("    </Unit>\n");
    }
    xml.push_str("  </UnitDefinitions>\n");
}

/// Writes the exponents of the base units. The standard has only whole ones; a
/// unit such as that of noise, `V*s^(1/2)`, goes without.
fn base_unit(xml: &mut String, dimension: Dimension) {
    let bases = [
        ("kg", Base::Kilogram),
        ("m", Base::Metre),
        ("s", Base::Second),
        ("A", Base::Ampere),
        ("K", Base::Kelvin),
        ("mol", Base::Mole),
        ("cd", Base::Candela),
    ];
    let mut text = "      <BaseUnit".to_owned();
    for (name, base) in bases {
        let exponent: (i32, i32) = dimension.exponent(base).into();
        match exponent {
            (_, 2..) => return,
            (0, _) => {}
            (whole, _) => attribute(&mut text, name, &whole.to_string()),
        }
    }
    xml.push_str(&text);
    xml.push_str("/>\n");
}

fn variable(xml: &mut String, reference: usize, entry: &Entry) {
    let Units { si, display } = Units::of(entry);
    xml.push_str("    <Float64");
    attribute(xml, "name", &entry.name);
    attribute(xml, "valueReference", &reference.to_string());
    if let Some(text) = &entry.description {
        attribute(xml, "description", text);
    }
    attribute(xml, "causality", &entry.causality.to_string());
    attribute(xml, "variability", &entry.variability.to_string());
    if let Some(initial) = entry.initial {
        attribute(xml, "initial", &initial.to_string());
    }
    attribute(xml, "unit", &si.to_string());
    if let Some(display) = display {
        attribute(xml, "displayUnit", &display.to_string());
    }
    if let Some(nominal) = entry.nominal {
        number(xml, "nominal", nominal);
    }
    if let Some(derivative) = entry.derivative {
        attribute(xml, "derivative", &derivative.to_string());
    }
    if let Some(start) = entry.start {
        number(xml, "start", start);
    }
    xml.push_str("/>\n");
}

fn structure(xml: &mut String, interface: &Interface) {
    let mut entry = |kind: &str, reference: usize| {
        let _ = writeln!(xml, "    <{kind} valueReference=\"{reference}\"/>");
    };
    let outputs: Vec<usize> = interface.outputs().collect();
    for k in &outputs {
        entry("Output", *k);
    }
    for (_, slope) in &interface.states {
        entry("ContinuousStateDerivative", *slope);
    }
    let states = interface.states.iter().flat_map(|(state, slope)| [*state, *slope]);
    let mut unknown: Vec<usize> = outputs
        .iter()
        .copied()
        .chain(states)
        .filter(|k| interface.entries[*k].is_calculated())
        .collect();
    unknown.sort_unstable();
    unknown.dedup();
    for k in unknown {
        entry("InitialUnknown", k);
    }
    for k in &interface.indicators {
        entry("EventIndicator", *k);
    }
}

/// Writes the description of a unit whose libraries have this name.
pub fn write(package: &Package, interface: &Interface, name: &str, token: &str) -> String {
    let mut xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<fmiModelDescription".to_owned();
    attribute(&mut xml, "fmiVersion", VERSION);
    attribute(&mut xml, "modelName", &package.model.name);
    attribute(&mut xml, "instantiationToken", token);
    attribute(&mut xml, "generationTool", &format!("rustscape {}", package.engine));
    attribute(&mut xml, "variableNamingConvention", "flat");
    xml.push_str(">\n");
    if package.exchange.is_some() {
        xml.push_str("  <ModelExchange");
        attribute(&mut xml, "modelIdentifier", name);
        attribute(&mut xml, "canGetAndSetFMUState", "true");
        attribute(&mut xml, "needsCompletedIntegratorStep", "true");
        xml.push_str("/>\n");
    }
    if package.simulation {
        xml.push_str("  <CoSimulation");
        attribute(&mut xml, "modelIdentifier", name);
        attribute(&mut xml, "canGetAndSetFMUState", "true");
        attribute(&mut xml, "canHandleVariableCommunicationStepSize", "true");
        xml.push_str("/>\n");
    }
    units(&mut xml, &interface.entries);
    xml.push_str("  <LogCategories>\n");
    for (name, text) in CATEGORIES {
        xml.push_str("    <Category");
        attribute(&mut xml, "name", name);
        attribute(&mut xml, "description", text);
        xml.push_str("/>\n");
    }
    xml.push_str("  </LogCategories>\n  <DefaultExperiment startTime=\"0\"");
    if package.stop > 0.0 {
        number(&mut xml, "stopTime", package.stop);
    }
    number(&mut xml, "tolerance", package.solver.relative_tolerance);
    xml.push_str("/>\n  <ModelVariables>\n");
    for (reference, entry) in interface.entries.iter().enumerate() {
        variable(&mut xml, reference, entry);
    }
    xml.push_str("  </ModelVariables>\n  <ModelStructure>\n");
    structure(&mut xml, interface);
    xml.push_str("  </ModelStructure>\n</fmiModelDescription>\n");
    xml
}

#[cfg(test)]
mod tests {
    use rustscape_units::Ratio;

    use super::*;

    #[test]
    fn attributes_hold_any_text() {
        let mut xml = String::new();
        attribute(&mut xml, "a", "<\"x\" & 'y'>\n\u{1}é");
        assert_eq!(xml, " a=\"&lt;&quot;x&quot; &amp; 'y'&gt;&#10;\u{fffd}é\"");
    }

    #[test]
    fn base_units_have_whole_exponents() {
        let text = |dimension| {
            let mut xml = String::new();
            base_unit(&mut xml, dimension);
            xml.trim().to_owned()
        };
        let metre = Dimension::base(Base::Metre);
        let speed = |a, b| {
            let power = Ratio::new(a, b).unwrap();
            metre.multiply(&Dimension::base(Base::Second).power(power).unwrap()).unwrap()
        };
        assert_eq!(text(speed(-1, 1)), "<BaseUnit m=\"1\" s=\"-1\"/>");
        assert_eq!(text(speed(-1, 2)), "");
        assert_eq!(text(Dimension::NONE), "<BaseUnit/>");
    }
}
