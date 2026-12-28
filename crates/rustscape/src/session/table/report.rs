//! What was understood of a table, for people and for programs.

use std::fmt::Write;

use serde_json::{Value, json};

use super::layout::separator_name;
use super::{ColumnKind, MeasuredTable, TableColumn};
use crate::session::question::answer::{machine_readable, plural, short};

impl TableColumn {
    /// What it has, for people.
    fn contents(&self) -> String {
        let mut text = match (self.kind, self.range()) {
            (ColumnKind::Numbers, Some((low, high))) => {
                format!("from {} to {}", short(low), short(high))
            }
            (ColumnKind::Clock, Some((_, high))) => {
                let first = self.shown.first().map_or("", String::as_str);
                format!("times from {first}, {} s long", short(high))
            }
            (ColumnKind::Empty, _) => "empty".to_owned(),
            _ => "text".to_owned(),
        };
        for (count, what) in [(self.missing, "missing"), (self.unreadable, "cannot be read")] {
            if count > 0 {
                let _ = write!(text, ", {count} {what}");
            }
        }
        text
    }
}

impl MeasuredTable {
    /// Says for people what was understood: how the file is written, and what each
    /// column has. Questions and notes are not in it.
    #[must_use]
    pub fn describe(&self) -> String {
        let mut text = format!(
            "{}: {} and {} in {}\n",
            self.file,
            plural(self.columns.len(), "column"),
            plural(self.lines.len(), "row"),
            self.encoding
        );
        let _ = writeln!(text, "  separator: `{}`", separator_name(self.separator));
        let _ = writeln!(text, "  decimals begin with: `{}`", self.decimal);
        let line = |own: Option<usize>| own.map_or("none".to_owned(), |own| format!("line {own}"));
        let _ = writeln!(text, "  names: {}", line(self.names_line));
        if self.units_line.is_some() {
            let _ = writeln!(text, "  units: {}", line(self.units_line));
        }
        let _ = writeln!(text, "  first row: {}", line(self.lines.first().copied()));
        let mut rows = vec![["", "column", "unit", "values"].map(str::to_owned)];
        for (k, own) in self.columns.iter().enumerate() {
            let unit = match &own.unit {
                Some(unit) if own.unit_is_stated => unit.clone(),
                Some(unit) => format!("{unit}?"),
                None => "-".to_owned(),
            };
            rows.push([(k + 1).to_string(), own.name.clone(), unit, own.contents()]);
        }
        let width =
            |k: usize| rows.iter().map(|row| row[k].chars().count()).max().unwrap_or_default();
        let widths = [width(0), width(1), width(2)];
        for [number, name, unit, values] in &rows {
            let [a, b, c] = widths;
            let _ = writeln!(text, "  {number:>a$}  {name:<b$}  {unit:<c$}  {values}");
        }
        text
    }

    /// Everything but the values, for programs; `docs/command-line.md` describes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let columns = self.columns.iter().map(|own| {
            let range = own.range();
            json!({
                "name": own.name,
                "title": own.title,
                "unit": own.unit,
                "unit_is_stated": own.unit_is_stated,
                "kind": own.kind.name(),
                "lowest": range.map(|(low, _)| low),
                "highest": range.map(|(_, high)| high),
                "missing": own.missing,
                "unreadable": own.unreadable,
                "shown": own.shown,
            })
        });
        let questions = self.questions.iter().map(|own| {
            json!({
                "choice": own.choice,
                "answers": own.answers,
                "columns": own.columns.iter().map(|own| own + 1).collect::<Vec<_>>(),
                "message": machine_readable(&own.message),
            })
        });
        json!({
            "file": self.file,
            "encoding": self.encoding,
            "separator": separator_name(self.separator),
            "decimal": self.decimal.to_string(),
            "names_line": self.names_line,
            "units_line": self.units_line,
            "first_line": self.lines.first(),
            "last_line": self.lines.last(),
            "rows": self.lines.len(),
            "columns": columns.collect::<Vec<_>>(),
            "questions": questions.collect::<Vec<_>>(),
            "notes": self.notes.iter().map(machine_readable).collect::<Vec<_>>(),
        })
    }
}
