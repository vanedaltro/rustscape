//! New values for parameters, given as texts.

use std::fmt::Write as _;

use rustscape_ir::Diagnostic;

use crate::literal::{number, string};
use crate::model::Value;

fn wrong(name: &str, text: &str) -> Diagnostic {
    let text = crate::report::shorten(text);
    let message = format!("`{text}` is no value for the parameter `{name}`");
    Diagnostic::error("invalid-value", message)
        .help("write a number such as 4.7k, a text in double quotes, or {1, 2, 3} for an array")
}

fn value(text: &str) -> Option<Value> {
    let text = text.trim();
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        return Some(Value::String(string(text).into()));
    }
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest.trim_start()),
        None => (1.0, text.strip_prefix('+').unwrap_or(text).trim_start()),
    };
    if !digits.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return None;
    }
    if let Ok(whole) = format!("{}{digits}", if sign < 0.0 { "-" } else { "" }).parse::<i32>() {
        return Some(Value::Integer(whole));
    }
    number(digits).filter(|value| value.is_finite()).map(|value| Value::Real(sign * value))
}

/// Splits at commas that are not within a text.
fn split(text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let (mut start, mut quoted, mut escaped) = (0, false, false);
    for (index, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = quoted,
            '"' => quoted = !quoted,
            ',' if !quoted => {
                result.push(&text[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    result.push(&text[start..]);
    result
}

/// Reads the new values of parameters.
pub(crate) fn read<'n>(
    overrides: &[(&'n str, &str)],
) -> Result<Vec<(&'n str, Vec<Value>)>, Diagnostic> {
    let read = |(name, text): &(&'n str, &str)| {
        let inner = text.trim();
        let inner = inner.strip_prefix('\'').unwrap_or(inner);
        let list = inner.strip_prefix('{').and_then(|inner| inner.strip_suffix('}'));
        let parts = list.map_or_else(|| vec![inner], split);
        let values: Option<Vec<Value>> = parts.into_iter().map(value).collect();
        values.map(|values| (*name, values)).ok_or_else(|| wrong(name, text))
    };
    overrides.iter().map(read).collect()
}

/// Whether something is a path of names, which can have indices.
fn is_path(name: &str) -> bool {
    name.split('.').all(|part| {
        let (part, indices) = part.split_at(part.find('[').unwrap_or(part.len()));
        let digits = |index: &str| {
            let index = index.strip_prefix('-').unwrap_or(index);
            !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit())
        };
        let closed = indices.is_empty() || indices.ends_with(']');
        let mut indices = indices.split_terminator(']');
        part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            && closed
            && indices.all(|index| index.strip_prefix('[').is_some_and(digits))
    })
}

/// A module that holds the uppermost one and gives parameters below it new
/// values, with its name.
pub(super) fn wrapper(
    top: &str,
    modules: &[&str],
    overrides: &[(&str, &str)],
) -> Result<(String, String), Diagnostic> {
    let mut name = "overridden".to_owned();
    while modules.contains(&name.as_str()) {
        name.push('_');
    }
    // An escaped name ends at the space.
    let mut text = format!("module {name};\n\\{top} top();\n");
    for (parameter, values) in read(overrides)? {
        if !is_path(parameter) {
            let parameter = crate::report::shorten(parameter);
            let message = format!("`{parameter}` is no path of a parameter");
            return Err(Diagnostic::error("unknown-name", message)
                .help("separate the names of instances by points, as in `stage[1].r1.r`"));
        }
        let values: Vec<String> = values.iter().map(write).collect();
        let list = if let [one] = &values[..] {
            one.clone()
        } else {
            format!("'{{{}}}", values.join(","))
        };
        let _ = writeln!(text, "defparam top.{parameter} = {list};");
    }
    text += "endmodule\n";
    Ok((name, text))
}

/// Writes a value as in a program.
pub(super) fn write(value: &Value) -> String {
    match value {
        Value::Integer(value) => value.to_string(),
        Value::Real(value) => format!("{value:e}"),
        Value::String(text) => {
            let mut result = String::from("\"");
            for c in text.chars() {
                match c {
                    '"' | '\\' => result.extend(['\\', c]),
                    '\n' => result += "\\n",
                    '\t' => result += "\\t",
                    c => result.push(c),
                }
            }
            result + "\""
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_values_as_in_a_program() {
        let one = |text| read(&[("x", text)]).ok().map(|list| list[0].1.clone());
        assert_eq!(one("12"), Some(vec![Value::Integer(12)]));
        assert_eq!(one(" -4.7k "), Some(vec![Value::Real(-4700.0)]));
        assert_eq!(one("\"a,b\""), Some(vec![Value::String("a,b".into())]));
        let mixed = vec![Value::Integer(1), Value::Real(0.5), Value::String(",".into())];
        assert_eq!(one("{1, 0.5, \",\"}"), Some(mixed));
        for text in ["", "abc", "1 2", "{1,}", "nan", "--1", "1e999", "\""] {
            assert_eq!(one(text), None, "{text}");
        }
    }

    #[test]
    fn accepts_only_paths_of_names() {
        for name in ["r", "x1.r", "a[3].b[-2].c_1"] {
            assert!(is_path(name), "{name}");
        }
        for name in ["", "x1.", "1x", "a b", "a;b", "a[x].c", "a[1", "a]", "\\a"] {
            assert!(!is_path(name), "{name}");
        }
    }
}
