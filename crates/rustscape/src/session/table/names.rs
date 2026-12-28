//! Names and units at the head of a table.

use super::super::quantity::parse;

/// What stands at the head of a column.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Head {
    /// The name without a unit in brackets.
    pub name: String,
    /// Everything.
    pub title: String,
    pub unit: Option<String>,
    /// Whether the unit cannot be a part of the name.
    pub unit_is_stated: bool,
    /// The text in brackets where a unit could be, if it is none that is known.
    pub unknown_unit: Option<String>,
}

/// Other words for units.
const WORDS: [(&str, &str); 22] = [
    ("h", "hr"),
    ("hour", "hr"),
    ("hours", "hr"),
    ("sec", "s"),
    ("secs", "s"),
    ("second", "s"),
    ("seconds", "s"),
    ("minute", "min"),
    ("minutes", "min"),
    ("day", "d"),
    ("days", "d"),
    ("hz", "Hz"),
    ("ohm", "Ohm"),
    ("Ohms", "Ohm"),
    ("ohms", "Ohm"),
    ("volt", "V"),
    ("volts", "V"),
    ("Volts", "V"),
    ("amp", "A"),
    ("amps", "A"),
    ("Amps", "A"),
    ("percent", "%"),
];

/// Other characters in units.
const SIGNS: [(&str, &str); 14] = [
    ("°C", "degC"),
    ("℃", "degC"),
    ("°F", "degF"),
    ("℉", "degF"),
    ("°", "deg"),
    ("\u{3a9}", "Ohm"),
    ("\u{2126}", "Ohm"),
    ("\u{b5}", "u"),
    ("\u{3bc}", "u"),
    ("²", "^2"),
    ("³", "^3"),
    ("·", "*"),
    ("⋅", "*"),
    ("⁻¹", "^-1"),
];

/// A unit in the form that rustscape has, or nothing if the text is none.
pub(super) fn unit(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.len() > 60 {
        return None;
    }
    if text == "-" || text == "1" {
        return Some("1".to_owned());
    }
    let mut own = text.to_owned();
    for (sign, form) in SIGNS {
        own = own.replace(sign, form);
    }
    let is_letter = |c: char| c.is_alphanumeric() || c == '_';
    let mut found = String::new();
    for word in own.split_inclusive(|c| !is_letter(c)) {
        let letters = word.trim_end_matches(|c| !is_letter(c));
        let other = WORDS.iter().find(|(own, _)| *own == letters);
        found.push_str(other.map_or(letters, |(_, unit)| unit));
        found.push_str(&word[letters.len()..]);
    }
    (found == "%" || parse(&found).is_ok()).then_some(found)
}

/// A unit in a cell of its own, which can have brackets.
pub(super) fn unit_cell(text: &str) -> Option<String> {
    let text = text.trim();
    let inside = |open, close| text.strip_prefix(open)?.strip_suffix(close);
    unit(inside('[', ']').or(inside('(', ')')).unwrap_or(text))
}

impl Head {
    /// The head of a column that has none.
    pub fn number(k: usize) -> Self {
        Self { name: format!("column {}", k + 1), ..Self::default() }
    }

    /// Divides what stands at the head of a column.
    pub fn read(title: &str, k: usize) -> Self {
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.is_empty() {
            return Self::number(k);
        }
        let plain = Self { name: title.clone(), title: title.clone(), ..Self::default() };
        for (open, close) in [('[', ']'), ('(', ')')] {
            let Some((name, inside)) =
                title.strip_suffix(close).and_then(|own| own.rsplit_once(open))
            else {
                continue;
            };
            let is_apart = name.ends_with(' ');
            let trimmed = name.trim_end();
            // `u(2)` and `u[1, 0]` are elements, and `der(s)` is a derivative.
            let is_index = !is_apart && inside.starts_with(|c: char| c.is_ascii_digit());
            if trimmed.is_empty() || is_index || name.rsplit('.').next() == Some("der") {
                return plain;
            }
            return match unit(inside) {
                Some(unit) => Self {
                    name: trimmed.to_owned(),
                    title: title.clone(),
                    unit: Some(unit),
                    unit_is_stated: true,
                    unknown_unit: None,
                },
                None if open == '[' && is_apart => Self {
                    name: trimmed.to_owned(),
                    unknown_unit: Some(inside.to_owned()),
                    ..plain
                },
                None => plain,
            };
        }
        // These can also belong to the name.
        let ends = ["/", "_", " in ", ", ", " "].iter().filter_map(|mark| title.rsplit_once(*mark));
        let mut found = ends.filter(|(name, _)| !name.trim().is_empty());
        let own = found.find_map(|(_, end)| unit(end).filter(|own| own != "1"));
        Self { unit: own, ..plain }
    }
}

#[cfg(test)]
mod tests {
    use super::{Head, unit, unit_cell};

    #[test]
    fn units_have_many_forms() {
        for (text, expected) in [
            ("s", Some("s")),
            ("sec", Some("s")),
            ("km/h", Some("km/hr")),
            ("°C", Some("degC")),
            ("kΩ", Some("kOhm")),
            ("µA", Some("uA")),
            ("m/s²", Some("m/s^2")),
            ("N·m", Some("N*m")),
            ("%", Some("%")),
            ("-", Some("1")),
            ("left", None),
            ("", None),
        ] {
            assert_eq!(unit(text).as_deref(), expected, "{text}");
        }
        assert_eq!(unit_cell("(V)").as_deref(), Some("V"));
    }

    #[test]
    fn names_and_units_are_divided() {
        for (title, name, own, stated) in [
            ("time [s]", "time", Some("s"), true),
            ("Voltage (mV)", "Voltage", Some("mV"), true),
            ("Time(s)", "Time", Some("s"), true),
            ("motor.x(2) [V]", "motor.x(2)", Some("V"), true),
            ("speed (left)", "speed (left)", None, false),
            ("u(2)", "u(2)", None, false),
            ("u[1, 0]", "u[1, 0]", None, false),
            ("eta [1]", "eta", Some("1"), true),
            ("der(s)", "der(s)", None, false),
            ("surface_degC", "surface_degC", Some("degC"), false),
            ("t/ms", "t/ms", Some("ms"), false),
            ("Strom in A", "Strom in A", Some("A"), false),
            ("Druck  bar", "Druck bar", Some("bar"), false),
            ("speed", "speed", None, false),
            ("V", "V", None, false),
            ("[V]", "[V]", None, false),
            ("", "column 3", None, false),
        ] {
            let found = Head::read(title, 2);
            assert_eq!((&*found.name, found.unit.as_deref()), (name, own), "{title}");
            assert_eq!(found.unit_is_stated, stated, "{title}");
        }
        let found = Head::read("flow [furlong]", 0);
        assert_eq!((&*found.name, found.unknown_unit.as_deref()), ("flow", Some("furlong")));
    }
}
