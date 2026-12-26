//! The text of a page.

use std::fmt::Write;

use rustscape::language::syntax::ast::MemberClass;

use crate::examples::Example;
use crate::part::{Fault, Parameter, Part};

const NOTE: &str =
    "<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->";

/// An area of the library with its introduction.
pub struct Entry<'a> {
    pub area: &'a str,
    pub about: String,
    pub parts: &'a [Part],
}

/// Keeps characters of plain text from being read as marks.
fn plain(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for letter in text.chars() {
        if matches!(letter, '*' | '_' | '<' | '>' | '|' | '[' | ']' | '\\' | '`') {
            result.push('\\');
        }
        result.push(letter);
    }
    result
}

/// Text as code within a table.
fn code(text: &str) -> String {
    if text.is_empty() { String::new() } else { format!("`{}`", text.replace('|', "\\|")) }
}

/// What a heading is called in a link.
fn anchor(heading: &str) -> String {
    let kept = heading.to_lowercase();
    let kept = kept.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
    kept.map(|c| if c == ' ' { '-' } else { c }).collect()
}

/// The first example that uses a part: a short one, and one of its own area if
/// there is one.
pub fn example_of<'a>(part: &Part, examples: &'a [Example]) -> Option<&'a Example> {
    let area = format!("{}/", part.area());
    let uses = examples.iter().filter(|example| example.uses.contains(&part.name));
    uses.min_by_key(|example| (!example.path.starts_with(&area), example.text.len()))
}

fn parameters(page: &mut String, parameters: &[Parameter]) {
    if parameters.is_empty() {
        return;
    }
    page.push_str("\n| Parameter | Default | Unit | Meaning |\n|---|---|---|---|\n");
    for Parameter { name, default, unit, text } in parameters {
        let unit = if unit == "any" { unit.clone() } else { code(unit) };
        let _ = writeln!(page, "| `{name}` | {} | {unit} | {} |", code(default), plain(text));
    }
}

fn faults(page: &mut String, faults: &[Fault]) {
    if faults.is_empty() {
        return;
    }
    page.push_str("\n| Fault | Default | Unit | Meaning |\n|---|---|---|---|\n");
    for Fault { name, text, parameters } in faults {
        let _ = writeln!(page, "| `{name}` | | | {} |", plain(text));
        for Parameter { name: own, default, unit, text } in parameters {
            let (default, unit, text) = (code(default), code(unit), plain(text));
            let _ = writeln!(page, "| `{name}.{own}` | {default} | {unit} | {text} |");
        }
    }
}

fn component(page: &mut String, part: &Part, examples: &[Example]) {
    for (title, text) in [("Assumptions", &part.assumptions), ("Equations", &part.equations)] {
        if let Some(text) = text {
            let _ = writeln!(page, "\n**{title}:** {}", plain(text));
        }
    }
    if !part.ports.is_empty() {
        page.push_str("\n| Port | Kind | Domain or unit |\n|---|---|---|\n");
        for port in &part.ports {
            let kind = match port.class {
                MemberClass::Inputs => "input",
                MemberClass::Outputs => "output",
                _ => "node",
            };
            // What a node gives to its network is in the table of parameters.
            let of = match port.kind.split_once('(') {
                Some((domain, _)) if kind == "node" => code(domain),
                _ if port.kind == "any" => "any".to_owned(),
                _ => code(&port.kind),
            };
            let _ = writeln!(page, "| `{}` | {kind} | {of} |", port.name);
        }
    }
    parameters(page, &part.parameters);
    faults(page, &part.faults);
    if let Some(example) = example_of(part, examples) {
        let own = example.path.split('/').next().unwrap_or_default();
        let file = if own == part.area() { String::new() } else { format!("{own}.md") };
        let (title, anchor) = (&example.title, anchor(&example.title));
        let _ = writeln!(page, "\nExample: [{}]({file}#{anchor})", plain(title));
    }
}

fn domain(page: &mut String, part: &Part) {
    page.push_str("\n| Variable | Kind | Unit |\n|---|---|---|\n");
    for (name, unit, flow) in &part.quantities {
        let kind = if *flow { "flow" } else { "potential" };
        let _ = writeln!(page, "| `{name}` | {kind} | {} |", code(unit));
    }
    parameters(page, &part.parameters);
}

/// Writes the page of an area.
pub fn write(about: &str, parts: &[Part], examples: &[Example]) -> String {
    let mut page = format!("{NOTE}\n\n{}\n", about.trim_end());
    let mut namespaces: Vec<&str> = parts.iter().map(Part::namespace).collect();
    namespaces.dedup();
    namespaces.sort_unstable();
    namespaces.dedup();
    for namespace in namespaces {
        let _ = write!(page, "\n## `{namespace}`\n");
        for part in parts.iter().filter(|part| part.namespace() == namespace) {
            let _ = write!(page, "\n### `{}`\n\n**{}.**", part.short(), plain(&part.title));
            for (k, paragraph) in part.description.iter().enumerate() {
                let _ = write!(page, "{}{}", if k == 0 { " " } else { "\n\n" }, plain(paragraph));
            }
            page.push('\n');
            if part.is_component() {
                component(&mut page, part, examples);
            } else {
                domain(&mut page, part);
            }
        }
    }
    let area = parts.first().map_or("", Part::area);
    let own = |example: &&Example| example.path.split('/').next() == Some(area);
    let own: Vec<&Example> = examples.iter().filter(own).collect();
    if !own.is_empty() {
        page.push_str("\n## Examples\n");
        for example in own {
            let _ = write!(page, "\n### {}\n\n", plain(&example.title));
            let _ = write!(page, "```scape\n{}\n```\n\n", example.text.trim_end());
            let results: Vec<String> = example
                .expected
                .iter()
                .map(|e| format!("`{}` is {} {}", e.variable, e.value, e.unit).trim_end().into())
                .collect();
            let _ = writeln!(page, "After {}, {}.", example.duration, results.join(" and "));
        }
    }
    page
}

/// Writes the table of contents.
pub fn contents(entries: &[Entry]) -> String {
    let mut page = format!(
        "{NOTE}\n\n# Library\n\nThe parts that come with rustscape, below `foundation`. Their \
         source is in `crates/rustscape-lang/library/foundation`.\n"
    );
    for Entry { area, about, parts } in entries {
        let title = about.lines().next().unwrap_or_default().trim_start_matches('#').trim();
        let _ = write!(page, "\n## [{title}]({area}.md)\n\n| Name | Part |\n|---|---|\n");
        for part in *parts {
            let (short, title) = (part.short(), plain(&part.title));
            let _ = writeln!(page, "| [`{short}`]({area}.md#{}) | {title} |", anchor(short));
        }
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_in_plain_text_are_kept() {
        assert_eq!(plain("i_s*2 < |v|"), "i\\_s\\*2 \\< \\|v\\|");
        assert_eq!(code("a|b"), "`a\\|b`");
        assert_eq!(anchor("`elements.op_amp`"), "elementsop_amp");
        assert_eq!(anchor("A lamp, dimmed"), "a-lamp-dimmed");
    }
}
