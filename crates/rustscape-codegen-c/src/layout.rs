//! Lists of constants and fixed pieces of code.

use std::fmt::Write;

use crate::options::Number;

pub(crate) const INDENT: &str = "    ";

/// Joins items to lines of a readable length.
pub(crate) fn list(items: impl IntoIterator<Item = String>) -> String {
    let (mut text, mut width) = (String::new(), 0);
    for item in items {
        if width == 0 || width + item.len() > 88 {
            text.push_str(if width == 0 { "\n    " } else { ",\n    " });
            width = 4;
        } else {
            text.push_str(", ");
        }
        width += item.len() + 2;
        text.push_str(&item);
    }
    text.push('\n');
    text
}

/// The smallest type for positions up to a number.
fn position_type(largest: u32) -> &'static str {
    match largest {
        0..=0xff => "unsigned char",
        0x100..=0xffff => "unsigned short",
        _ => "unsigned long",
    }
}

/// Writes a constant list of positions.
pub(crate) fn positions(to: &mut String, name: &str, numbers: &[u32]) {
    let kind = position_type(numbers.iter().copied().max().unwrap_or(0));
    let text = list(numbers.iter().map(ToString::to_string));
    let _ = writeln!(to, "static const {kind} {name}[{}] = {{{text}}};", numbers.len());
}

/// Writes a constant list of numbers.
pub(crate) fn reals(
    to: &mut String,
    number: Number,
    name: &str,
    values: impl IntoIterator<Item = f64>,
) {
    let values: Vec<String> = values.into_iter().map(|value| number.literal(value)).collect();
    let _ = writeln!(to, "static const real {name}[{}] = {{{}}};", values.len(), list(values));
}

/// Replaces words after `@`, such as `@ZERO` by `0.0f`.
pub(crate) fn fill(text: &str, words: &[(&str, String)]) -> String {
    let mut parts = text.split('@');
    let mut result = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let end = part.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        let (word, rest) = part.split_at(end.unwrap_or(part.len()));
        let own = words.iter().find(|(name, _)| *name == word);
        result.push_str(own.map_or(word, |(_, value)| value));
        result.push_str(rest);
    }
    result
}

/// Leaves out the comments of generated code. They have words from the model that
/// look like code.
pub(crate) fn without_comments(text: &str) -> String {
    let mut parts = text.split("/*");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.filter_map(|part| part.split_once("*/")).fold(first, |code, (_, rest)| code + rest)
}

/// Whether a piece of code uses a name, or a call such as `f(`.
pub(crate) fn uses(text: &str, name: &str) -> bool {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(name).any(|(at, _)| {
        !text[..at].ends_with(is_word)
            && (name.ends_with('(') || !text[at + name.len()..].starts_with(is_word))
    })
}

#[cfg(test)]
mod tests {
    use super::{fill, positions, uses, without_comments};

    #[test]
    fn only_whole_words_are_replaced() {
        let words = [("ONE", "1.0f".to_owned())];
        assert_eq!(fill("@ONE + ONE*@ONE(@ONES)", &words), "1.0f + ONE*1.0f(ONES)");
        assert!(uses("a = f(x);", "f(") && !uses("a = ff(x) + f;", "f("));
        assert!(uses("a = f(x);", "f") && !uses("a = ff(x) + f2;", "f"));
    }

    #[test]
    fn comments_do_not_count() {
        assert_eq!(without_comments("a /* f(m->x) / * */ b/* c */"), "a  b");
        assert_eq!(without_comments("a * b"), "a * b");
    }

    #[test]
    fn positions_take_the_smallest_type() {
        for (largest, kind) in [(255, "char"), (256, "short"), (65_536, "long")] {
            let mut text = String::new();
            positions(&mut text, "a", &[1, largest]);
            assert_eq!(
                text,
                format!("static const unsigned {kind} a[2] = {{\n    1, {largest}\n}};\n")
            );
        }
    }
}
