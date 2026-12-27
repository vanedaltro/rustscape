//! Colours for the text of a model. They come from single words and signs, so
//! that a text with mistakes has colours too.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{Context, HighlightStyle, SharedString, Window};
use gpui_component::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
    InputHighlighterFactory, Rope,
};

/// The name of the language in the text editor.
pub const NAME: &str = "scape";

/// Words that begin a definition or a section, at the beginning of a line.
pub const SECTIONS: &[&str] = &[
    "annotations",
    "bodies",
    "branches",
    "changes",
    "component",
    "components",
    "connections",
    "constraints",
    "contacts",
    "definitions",
    "domain",
    "edition",
    "entry",
    "enumeration",
    "equations",
    "events",
    "fault",
    "faults",
    "function",
    "import",
    "initial",
    "inputs",
    "intermediates",
    "joints",
    "mechanism",
    "mode",
    "modecharts",
    "modes",
    "nodes",
    "outputs",
    "parameters",
    "ports",
    "sensors",
    "transitions",
    "variables",
];
/// Words with a meaning everywhere.
const WORDS: &[&str] = &[
    "else", "elseif", "elsewhen", "end", "false", "for", "if", "in", "inf", "let", "pi", "true",
    "when",
];
/// Functions of the language, before a bracket.
const FUNCTIONS: &[&str] = &[
    "assert",
    "connect",
    "delay",
    "der",
    "edge",
    "initialevent",
    "integ",
    "tablelookup",
    "time",
    "value",
];

const COMMENT: &str = "comment";
const STRING: &str = "string";
const NUMBER: &str = "number";
const KEYWORD: &str = "keyword";
const FUNCTION: &str = "function";

/// A part of the text with the name of its colour.
type Part = (Range<usize>, &'static str);

/// The coloured parts of a text, in their order.
pub fn parts(text: &str) -> Vec<Part> {
    let mut found = Vec::new();
    let mut start = 0;
    // How many block comments are open. They begin and end alone on a line.
    let mut open = 0_u32;
    for line in text.split_inclusive('\n') {
        let end = start + line.trim_end_matches(['\n', '\r']).len();
        match line.trim() {
            "%{" => open += 1,
            "%}" if open > 0 => {
                open -= 1;
                found.push((start..end, COMMENT));
                start += line.len();
                continue;
            }
            _ => {}
        }
        if open > 0 {
            found.push((start..end, COMMENT));
        } else {
            line_parts(&text[start..end], start, &mut found);
        }
        start += line.len();
    }
    found.retain(|(range, _)| !range.is_empty());
    found
}

/// A text with nothing in the places of its comments.
pub fn without_comments(text: &str) -> String {
    let mut own = text.to_owned();
    for (range, _) in parts(text).into_iter().rev().filter(|own| own.1 == COMMENT) {
        own.replace_range(range, "");
    }
    own
}

/// Words that begin what a text defines.
const DEFINITIONS: [&str; 5] = ["component", "domain", "enumeration", "function", "mechanism"];

/// Whether a text defines something that can run, and no function or the like.
pub fn runs(text: &str) -> bool {
    let text = without_comments(text);
    let mut words = text.lines().filter_map(|line| {
        let line = line.trim_start();
        DEFINITIONS
            .into_iter()
            .find(|own| line.strip_prefix(own).is_some_and(|rest| !rest.starts_with(is_word)))
    });
    matches!(words.next(), Some("component" | "mechanism"))
}

/// The name of what a text defines, also if there are mistakes behind it.
pub fn defined(text: &str) -> Option<&str> {
    let comments: Vec<_> = parts(text).into_iter().filter(|own| own.1 == COMMENT).collect();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let first = start + line.len() - line.trim_start().len();
        start += line.len();
        let word = &text[first..first + length(&text[first..], is_word)];
        if !DEFINITIONS.contains(&word) || comments.iter().any(|own| own.0.contains(&first)) {
            continue;
        }
        let mut rest = text[first + word.len()..].trim_start();
        if rest.starts_with('(') {
            rest = rest.split_once(')')?.1.trim_start();
        }
        if word == "function"
            && let Some((_, after)) = rest.lines().next().and_then(|own| own.split_once('='))
        {
            // What it returns stands before.
            rest = after.trim_start();
        }
        let name = &rest[..length(rest, is_word)];
        return name.starts_with(|own: char| own.is_ascii_alphabetic()).then_some(name);
    }
    None
}

/// The length of the letters at the beginning for which `own` holds.
fn length(text: &str, own: impl Fn(char) -> bool) -> usize {
    text.find(|letter| !own(letter)).unwrap_or(text.len())
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

/// The end of a text in quotes, where two quotes stand for one.
fn quoted(text: &str, quote: char) -> usize {
    let mut letters = text.char_indices().skip(1).peekable();
    while let Some((at, letter)) = letters.next() {
        if letter == quote && letters.next_if(|own| own.1 == quote).is_none() {
            return at + 1;
        }
    }
    text.len()
}

/// The length of a number, with digits, a point and an exponent.
fn number(text: &str) -> usize {
    let digit = |own: char| own.is_ascii_digit();
    let mut end = length(text, digit);
    if text[end..].starts_with('.') {
        end += 1 + length(&text[end + 1..], digit);
    }
    if text[end..].starts_with(['e', 'E']) {
        let sign = usize::from(text[end + 1..].starts_with(['+', '-']));
        let digits = length(&text[end + 1 + sign..], digit);
        if digits > 0 {
            end += 1 + sign + digits;
        }
    }
    end
}

fn line_parts(line: &str, start: usize, found: &mut Vec<Part>) {
    let mut at = 0;
    let mut before = ' ';
    while let Some(letter) = line[at..].chars().next() {
        let rest = &line[at..];
        let (taken, name) = match letter {
            '%' => (rest.len(), Some(COMMENT)),
            '.' if rest.starts_with("...") => (rest.len(), Some(COMMENT)),
            '"' => (quoted(rest, letter), Some(STRING)),
            // After a value, the sign transposes a matrix.
            '\'' if !(is_word(before) || matches!(before, ')' | ']' | '}' | '\'' | '.')) => {
                (quoted(rest, letter), Some(STRING))
            }
            _ if letter.is_ascii_digit() => (number(rest), Some(NUMBER)),
            '.' if rest[1..].starts_with(|own: char| own.is_ascii_digit()) => {
                (number(rest), Some(NUMBER))
            }
            _ if is_word(letter) => {
                let taken = length(rest, is_word);
                (taken, word(&rest[..taken], line[..at].trim().is_empty(), before, &rest[taken..]))
            }
            _ => (letter.len_utf8(), None),
        };
        if let Some(name) = name {
            found.push((start + at..start + at + taken, name));
        }
        at += taken;
        before = line[..at].chars().next_back().unwrap_or(' ');
    }
}

/// The colour of a word between what stands before and after it.
fn word(word: &str, first: bool, before: char, after: &str) -> Option<&'static str> {
    if before == '.' {
        return None;
    }
    let next = after.trim_start();
    if first && SECTIONS.contains(&word) && !next.starts_with(['=', '.']) {
        return Some(KEYWORD);
    }
    if WORDS.contains(&word) {
        return Some(KEYWORD);
    }
    (FUNCTIONS.contains(&word) && next.starts_with('(')).then_some(FUNCTION)
}

/// Gives the text editor its colours.
pub fn factory() -> InputHighlighterFactory {
    Rc::new(|name| (name == NAME).then(|| Box::<Colours>::default() as Box<dyn InputHighlighter>))
}

#[derive(Default)]
struct Colours {
    parts: RefCell<Vec<Part>>,
}

impl InputHighlighter for Colours {
    fn language(&self) -> SharedString {
        NAME.into()
    }

    fn update(
        &mut self,
        _: Option<InputEdit>,
        text: &Rope,
        _: bool,
        _: &mut Window,
        _: &mut Context<EditorState>,
    ) {
        // A model has some hundred lines, which are read again in less than a
        // millisecond.
        self.parts.replace(parts(&text.to_string()));
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        cover(&self.parts.borrow(), range)
            .into_iter()
            .map(|(own, name)| {
                (own, name.and_then(|name| resolver.style(name)).unwrap_or_default())
            })
            .collect()
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

/// Everything in `range`, with the names of colours where there are some.
fn cover(parts: &[Part], range: &Range<usize>) -> Vec<(Range<usize>, Option<&'static str>)> {
    let mut all = Vec::new();
    let mut at = range.start;
    let first = parts.partition_point(|(own, _)| own.end <= range.start);
    for (own, name) in parts[first..].iter().take_while(|(own, _)| own.start < range.end) {
        let (start, end) = (own.start.max(range.start), own.end.min(range.end));
        if at < start {
            all.push((at..start, None));
        }
        all.push((start..end, Some(*name)));
        at = end;
    }
    if at < range.end {
        all.push((at..range.end, None));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_left_without_its_comments() {
        let text = "a = '%'; % \u{fc} b\n%{\nc\n%}\nd";
        assert_eq!(without_comments(text), "a = '%'; \n\n\n\nd");
    }

    fn named(text: &str) -> Vec<(&str, &str)> {
        parts(text).into_iter().map(|(range, name)| (&text[range], name)).collect()
    }

    #[test]
    fn words_and_values_have_colours() {
        assert_eq!(
            named("component motor % rotates\n  R = {0.5, 'Ohm'};\n"),
            [("component", KEYWORD), ("% rotates", COMMENT), ("0.5", NUMBER), ("'Ohm'", STRING)]
        );
        assert_eq!(named("  der(x) == -2e-4*y.end;"), [("der", FUNCTION), ("2e-4", NUMBER)]);
        assert_eq!(named("  mode = 1;"), [("1", NUMBER)]);
        assert_eq!(named("a' * b' + 'it''s'"), [("'it''s'", STRING)]);
        assert_eq!(named("x1 = 3.m"), [("3.", NUMBER)]);
        assert_eq!(named("s = \"open"), [("\"open", STRING)]);
    }

    #[test]
    fn block_comments_are_alone_on_their_lines() {
        let text = "%{\nend\n%}\nend\nx %{ y\nend\n";
        assert_eq!(
            named(text),
            [
                ("%{", COMMENT),
                ("end", COMMENT),
                ("%}", COMMENT),
                ("end", KEYWORD),
                ("%{ y", COMMENT),
                ("end", KEYWORD)
            ]
        );
    }

    #[test]
    fn a_text_says_what_it_defines() {
        assert_eq!(defined("import a.*;\n\ncomponent motor\nend\n"), Some("motor"));
        assert_eq!(defined("% component a\n%{\ncomponent b\n%}\nmechanism c < d"), Some("c"));
        assert_eq!(defined("component (Hidden = true) lamp % x"), Some("lamp"));
        assert_eq!(defined("function [a, b] = both(c)"), Some("both"));
        for text in ["", "component", "component 3", "components\nend", "component ("] {
            assert_eq!(defined(text), None, "{text}");
        }
    }

    #[test]
    fn styles_cover_every_stretch() {
        let text = "component é % ü\n  a = 'V';\nend\n";
        let all = parts(text);
        for start in 0..text.len() {
            for end in start + 1..=text.len() {
                let mut at = start;
                for (own, _) in cover(&all, &(start..end)) {
                    assert_eq!(own.start, at);
                    assert!(own.end > own.start);
                    at = own.end;
                }
                assert_eq!(at, end);
            }
        }
    }

    #[test]
    fn any_text_can_be_read() {
        for text in ["'", "\"", "1e", "1e+", ".", "...", "é'", "%", "9.", "\r\n", "'\r\n'"] {
            for (range, _) in parts(text) {
                assert!(text.get(range).is_some(), "{text:?}");
            }
        }
    }
}
