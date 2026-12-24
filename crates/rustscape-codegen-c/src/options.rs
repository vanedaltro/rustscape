//! What to generate.

use std::collections::BTreeSet;

use rustscape_ir::Diagnostic;

/// The type of all numbers in the generated code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Number {
    /// `double`. The results agree with those of the engine within 1e-9.
    #[default]
    Double,
    /// `float`, for processors that compute only with these in hardware, such
    /// as the ESP32. The crate documentation says how accurate the results are.
    Single,
}

/// Choices for the generated code.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// The type of all numbers.
    pub number: Number,
    /// The name of both files and the start of every public name in them. By
    /// default it is made from the name of the model.
    pub name: Option<String>,
    /// If solving the linear equations once takes more operations than this,
    /// the code goes through tables in loops. Otherwise it has a line for each
    /// operation, which is faster but longer.
    pub straight_line_limit: usize,
    /// A directory that is left out of the file names in comments.
    pub root: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self { number: Number::Double, name: None, straight_line_limit: 400, root: None }
    }
}

/// The most characters of the name of a file and of what is in it.
const LONGEST_NAME: usize = 48;

/// Headers of the C library, some of which other headers include. A file of the
/// same name would take their place, also if only the case of letters differs.
const HEADERS: [&str; 25] = [
    "assert", "complex", "ctype", "errno", "features", "fenv", "float", "inttypes", "iso646",
    "limits", "locale", "math", "setjmp", "signal", "stdarg", "stdbool", "stddef", "stdint",
    "stdio", "stdlib", "string", "tgmath", "time", "wchar", "wctype",
];

fn is_header(name: &str) -> bool {
    HEADERS.iter().any(|header| header.eq_ignore_ascii_case(name))
}

impl Options {
    /// The start of all public names.
    pub(crate) fn prefix(&self, model: &str) -> Result<String, Diagnostic> {
        let Some(name) = &self.name else {
            let name = identifier(model);
            let start = name.chars().next();
            let good = start.is_some_and(|c| c.is_ascii_alphabetic());
            let name = if good { name } else { format!("model_{name}") };
            let name: String = name.chars().take(LONGEST_NAME).collect();
            let name = name.trim_end_matches('_').to_owned();
            return Ok(if is_header(&name) { format!("{name}_model") } else { name });
        };
        if is_header(name) {
            let text = format!("`{name}` cannot be the name of generated code");
            let help = format!("the C library has a header `{}.h` itself", name.to_lowercase());
            return Err(Diagnostic::error("invalid-c-name", text).help(help));
        }
        let mut letters = name.chars();
        let good = letters.next().is_some_and(|c| c.is_ascii_alphabetic())
            && letters.all(|c| c.is_ascii_alphanumeric() || c == '_')
            && name.len() <= LONGEST_NAME;
        if good {
            return Ok(name.clone());
        }
        let text = format!("`{name}` cannot be the name of generated code");
        let help = format!(
            "use a letter followed by letters, digits and underscores, {LONGEST_NAME} at most"
        );
        Err(Diagnostic::error("invalid-c-name", text).help(help))
    }
}

/// The parts of a name that can be in a C name, such as `cell_2_v` for
/// `cell(2).v`.
pub(crate) fn identifier(name: &str) -> String {
    let parts = name.split(|c: char| !c.is_ascii_alphanumeric());
    let parts: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    if parts.is_empty() { "unnamed".to_owned() } else { parts.join("_") }
}

/// Makes C names for a list, all different.
pub(crate) fn identifiers<'a>(
    prefix: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let names: Vec<String> = names.into_iter().map(identifier).collect();
    // A name that needs no number must not take one that another has already.
    let given: BTreeSet<String> = names.iter().cloned().collect();
    let mut used = BTreeSet::new();
    let mut next = |name: String| {
        let mut own = name.clone();
        let mut number = 2;
        while !used.insert(own.clone()) {
            own = format!("{name}_{number}");
            while given.contains(&own) {
                number += 1;
                own = format!("{name}_{number}");
            }
            number += 1;
        }
        format!("{prefix}{own}")
    };
    names.into_iter().map(&mut next).collect()
}

#[cfg(test)]
mod tests {
    use super::{Options, identifiers};

    #[test]
    fn names_stay_different() {
        let names = ["a.b", "a_b", "der(a.b)", "a_b_2", "cell(2).v", "#", "a(b)"];
        let found = identifiers("m_v_", names);
        let expected = ["a_b", "a_b_3", "der_a_b", "a_b_2", "cell_2_v", "unnamed", "a_b_4"]
            .map(|name| format!("m_v_{name}"));
        assert_eq!(found, expected);
    }

    #[test]
    fn only_c_names_are_accepted() {
        let with = |name: &str| Options { name: Some(name.to_owned()), ..Options::default() };
        assert_eq!(with("plant_2").prefix("x").unwrap(), "plant_2");
        for name in ["", "2x", "_x", "a-b", "a b", "é", "../x", "math", "Time", &"x".repeat(49)] {
            assert!(with(name).prefix("x").is_err(), "{name}");
        }
        let usual = |model: &str| Options::default().prefix(model).unwrap();
        assert_eq!(usual("pumps.gear"), "pumps_gear");
        assert_eq!(usual("2x"), "model_2x");
        assert_eq!(usual("é"), "unnamed");
        assert_eq!(usual("Signal"), "Signal_model");
    }
}
