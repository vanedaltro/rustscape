//! Differences in words.

use std::fmt::Write;

use serde_json::{Value, json};

use super::{
    ChangeKind, Comparison, ConnectionDifference, OtherDifference, PartDifference, Position,
};
use crate::layout::short;
use crate::picture::{BlockKind, Carrier};

/// The most letters in a line of a block.
const LONGEST_NOTE: usize = 44;

/// Shortens a text to a number of letters.
pub fn cut_to(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let start: String = text.chars().take(most - 1).collect();
    format!("{}\u{2026}", start.trim_end())
}

fn word(change: ChangeKind) -> &'static str {
    match change {
        ChangeKind::New => "new",
        ChangeKind::Removed => "removed",
        ChangeKind::Changed => "changed",
        ChangeKind::Renamed => "renamed",
        ChangeKind::Moved => "moved",
    }
}

fn position(own: Position) -> String {
    let place =
        own.place.map_or_else(|| "free".to_owned(), |(column, row)| format!("({column}, {row})"));
    if own.turn == 0 { place } else { format!("{place} turned by {}", own.turn) }
}

/// What differs about a part that both versions have: a name, the old and the
/// new text.
fn details(part: &PartDifference) -> Vec<(String, String, String)> {
    let mut found = Vec::new();
    if let Some(old) = &part.old_name {
        found.push(("name".to_owned(), old.clone(), part.name.clone()));
    }
    if let Some(old) = &part.old_component {
        // The last names say enough if they differ.
        let (old, new) = (old.as_str(), part.component.as_str());
        let (a, b) = if short(old) == short(new) { (old, new) } else { (short(old), short(new)) };
        found.push(("component".to_owned(), a.to_owned(), b.to_owned()));
    }
    let shown = |value: &Option<String>| value.clone().unwrap_or_else(|| "default".to_owned());
    for value in &part.values {
        found.push((value.name.clone(), shown(&value.old), shown(&value.new)));
    }
    if let (Some(old), Some(new)) = (part.old_position, part.new_position) {
        found.push(("place".to_owned(), position(old), position(new)));
    }
    found
}

const DEFINITION: &str = "its definition has changed";

/// The lines in the block of a part.
pub fn notes(part: &PartDifference) -> Vec<String> {
    let mut lines = Vec::new();
    for (name, old, new) in details(part) {
        let line = format!("{name}: {old} \u{2192} {new}");
        if line.chars().count() <= LONGEST_NOTE {
            lines.push(line);
        } else {
            lines.push(cut_to(&format!("{name}: {old}"), LONGEST_NOTE));
            lines.push(cut_to(&format!("\u{2192} {new}"), LONGEST_NOTE));
        }
    }
    if part.definition {
        lines.push(DEFINITION.to_owned());
    }
    lines
}

/// Something that is not in the picture, in one line.
pub fn note(own: &OtherDifference) -> String {
    let name = own.name.as_ref().map_or_else(String::new, |name| format!(" `{name}`"));
    let section = &own.section;
    match (&own.old, &own.new) {
        (Some(old), Some(new)) => {
            format!("{section}{name}: {} \u{2192} {}", old.text, new.text)
        }
        (Some(old), None) => format!("{section}{name}: removed {}", old.text),
        (None, Some(new)) => format!("{section}{name}: new {}", new.text),
        (None, None) => format!("{section}{name}"),
    }
}

fn lines(old: &[u32], new: &[u32]) -> String {
    let list = |own: &[u32]| own.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
    match (old, new) {
        ([], []) => String::new(),
        ([], new) => format!(" [line {}]", list(new)),
        (old, []) => format!(" [old line {}]", list(old)),
        (old, new) => format!(" [old line {}, line {}]", list(old), list(new)),
    }
}

fn part_text(part: &PartDifference) -> String {
    let words: Vec<&str> = part.changes.iter().map(|own| word(*own)).collect();
    let kind = match part.kind {
        BlockKind::Part => short(&part.component),
        _ => "connection point",
    };
    let old: Vec<u32> = part.old_line.into_iter().collect();
    let new: Vec<u32> = part.new_line.into_iter().collect();
    let place = lines(if new.is_empty() { &old } else { &[] }, &new);
    let mut text = format!("  {} {} ({kind}){place}\n", words.join(" and "), part.name);
    for (name, old, new) in details(part) {
        let _ = writeln!(text, "    {name}: {old} -> {new}");
    }
    if part.definition {
        let _ = writeln!(text, "    {DEFINITION}");
    }
    text
}

fn connection_text(own: &ConnectionDifference) -> String {
    let join = |ends: &[String]| ends.join(" - ");
    let place = lines(&own.old_lines, &own.new_lines);
    match own.change {
        ChangeKind::New => format!("  new {}{place}\n", join(&own.added)),
        ChangeKind::Removed => format!("  removed {}{place}\n", join(&own.removed)),
        _ => {
            let mut text = format!("  changed {}{place}\n", join(&own.ends));
            for (word, ends) in [("removed", &own.removed), ("new", &own.added)] {
                if !ends.is_empty() {
                    let _ = writeln!(text, "    {word}: {}", ends.join(", "));
                }
            }
            text
        }
    }
}

/// The form of [`Comparison::to_json`]. A change that breaks readers gets another
/// number.
const VERSION: u32 = 1;

impl Comparison {
    /// The differences for programs, as `docs/command-line.md` describes them.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut whole = json!({ "version": VERSION, "same": self.is_same() });
        // Nothing in it can fail to be written.
        if let (Value::Object(whole), Ok(Value::Object(own))) =
            (&mut whole, serde_json::to_value(self))
        {
            whole.extend(own);
        }
        format!("{whole:#}\n")
    }

    /// The differences for people. Lines are those of the new file, unless they
    /// are called old.
    #[must_use]
    pub fn to_text(&self) -> String {
        let name = self.name();
        let mut text = match (&self.old, &self.new) {
            _ if self.is_same() => format!("{name}: both versions are the same model\n"),
            (None, _) => format!("{name}: only the new version has this component\n"),
            (_, None) => format!("{name}: only the old version has this component\n"),
            _ => match self.count() {
                0 => format!("{name}: a definition that it uses differs\n"),
                1 => format!("{name}: 1 difference\n"),
                count => format!("{name}: {count} differences\n"),
            },
        };
        let mut section = |title: &str, lines: String| {
            if !lines.is_empty() {
                let _ = write!(text, "\n{title}\n{lines}");
            }
        };
        let title = if self.is_same() { "places in the picture" } else { "parts" };
        section(title, self.parts.iter().map(part_text).collect());
        section("connections", self.connections.iter().map(connection_text).collect());
        let others = self.others.iter().map(|own| {
            let line = |own: &Option<super::Written>| own.iter().map(|own| own.line).collect();
            let (old, new): (Vec<u32>, Vec<u32>) = (line(&own.old), line(&own.new));
            let place = lines(if new.is_empty() { &old } else { &[] }, &new);
            format!("  {}{place}\n", note(own).replace('\u{2192}', "->"))
        });
        section("other", others.collect());
        let list = |names: &[String]| {
            names.iter().fold(String::new(), |all, name| all + "  " + name + "\n")
        };
        section("changed definitions that it uses", list(&self.definitions));
        section("not compared, since they are in another language", list(&self.unread));
        text
    }
}

/// What a carrier is called.
pub fn carried(carrier: &Carrier) -> String {
    match carrier {
        Carrier::Domain(name) => name.clone(),
        Carrier::Signal => "signal".to_owned(),
    }
}
