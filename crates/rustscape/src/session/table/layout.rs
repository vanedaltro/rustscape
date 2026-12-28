//! Where the rows of a table are, and what divides and names its columns.

use super::cell::{Clock, is_missing, number};
use super::names::{Head, unit_cell};
use super::text::{Field, Records, comment};
use super::{Read, SEPARATORS, TableReading, broken, short};
use crate::Diagnostic;

/// How many lines at the begin of a file show how it is written.
const SAMPLE: usize = 1000;

/// The most lines that can have names, units and descriptions of the columns.
const MOST_HEADS: usize = 4;

/// A separator that is as good as another one.
#[derive(Debug)]
pub(super) struct TwoSeparators {
    pub answers: Vec<String>,
    /// The first row.
    pub cell: (usize, String),
}

#[derive(Debug)]
pub(super) struct Layout {
    pub separator: char,
    /// The number of columns.
    pub count: usize,
    /// The columns with numbers or times.
    pub good: Vec<usize>,
    /// The line of the first row.
    pub first_line: usize,
    pub heads: Vec<Head>,
    pub names_line: Option<usize>,
    pub units_line: Option<usize>,
    pub question: Option<TwoSeparators>,
    pub notes: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cell {
    Missing,
    Number,
    Clock,
    Other,
}

/// Whether a cell has a number or a time, however it is written.
pub(super) fn is_value(text: &str) -> bool {
    matches!(classify(text, &[]), Cell::Number | Cell::Clock)
}

fn classify(text: &str, missing: &[String]) -> Cell {
    if is_missing(text, missing) {
        Cell::Missing
    } else if Clock::read(text).is_some() {
        Cell::Clock
    } else if number(text, '.').or_else(|| number(text, ',')).is_some() {
        Cell::Number
    } else {
        Cell::Other
    }
}

/// A line of the sample.
struct Row {
    line: usize,
    cells: Vec<Cell>,
}

/// How a file looks with one of the separators.
struct Candidate {
    separator: char,
    count: usize,
    good: Vec<usize>,
    /// The part of the columns that have numbers or times.
    share: f64,
    /// Whether there are numbers with spaces in them, such as `1 234`.
    has_spaces: bool,
    rows: Vec<Row>,
}

impl Candidate {
    fn new(text: &str, separator: char, reading: &TableReading, from: usize) -> Read<Option<Self>> {
        let mut records = Records::new(text, separator);
        let (mut rows, mut fields) = (Vec::new(), Vec::new());
        let mut has_spaces = false;
        while rows.len() < SAMPLE
            && let Some(record) = records.next(&mut fields)?
        {
            if !record.is_idle && !record.is_damaged && record.line >= from {
                let mut cell = |own: &Field| {
                    let found = classify(&own.text, &reading.missing);
                    has_spaces |= found == Cell::Number && own.text.contains(' ');
                    found
                };
                rows.push(Row { line: record.line, cells: fields.iter().map(&mut cell).collect() });
            }
        }
        // Names and remarks before the rows seldom have two values. Those of long files are
        // not in the second half.
        let has_values = |row: &Row| {
            let values = row.cells.iter().filter(|own| matches!(own, Cell::Number | Cell::Clock));
            values.count() > 1
        };
        let Some(begin) = rows.iter().position(has_values) else { return Ok(None) };
        let sample = &rows[begin.max(if rows.len() < 20 { 0 } else { rows.len() / 2 })..];
        let mut counts: Vec<usize> = sample.iter().map(|row| row.cells.len()).collect();
        counts.sort_unstable();
        let runs = counts.chunk_by(|a, b| a == b);
        let Some(run) = runs.max_by_key(|run| (run[0] > 1, run.len())) else { return Ok(None) };
        let mut count = run[0];
        let rows_of = |k: usize| {
            let fitting = sample.iter().filter(move |row| row.cells.len() == run[0]);
            fitting.map(move |row| row.cells[k])
        };
        let number_of =
            |k: usize, wanted: &[Cell]| rows_of(k).filter(|own| wanted.contains(own)).count();
        // A separator at the end of each line makes no column.
        if count > 2 && number_of(count - 1, &[Cell::Missing]) == run.len() {
            count -= 1;
        }
        let is_good = |k: &usize| {
            let own = number_of(*k, &[Cell::Number, Cell::Clock]);
            own > number_of(*k, &[Cell::Other])
        };
        let good: Vec<usize> = (0..count).filter(is_good).collect();
        let has_numbers = good.iter().any(|k| number_of(*k, &[Cell::Number]) > 0);
        if good.len() < 2 || !has_numbers {
            return Ok(None);
        }
        let filled = (0..count).filter(|k| number_of(*k, &[Cell::Missing]) < run.len()).count();
        #[allow(clippy::cast_precision_loss)]
        let share = good.len() as f64 / filled as f64;
        Ok(Some(Self { separator, count, good, share, has_spaces, rows }))
    }

    /// Whether a line can be a row: nothing but values and gaps where there are numbers.
    fn values_in(&self, row: &Row) -> Option<usize> {
        let cells: Vec<Cell> =
            self.good.iter().filter_map(|k| row.cells.get(*k).copied()).collect();
        let fits = row.cells.len() >= self.count && !cells.contains(&Cell::Other);
        fits.then(|| cells.iter().filter(|own| **own != Cell::Missing).count())
    }

    /// The position of the first row.
    fn first(&self) -> Option<usize> {
        let values = |row: &Row| self.values_in(row).unwrap_or(0);
        let full = self.rows.iter().position(|row| values(row) >= 2);
        let mut first = full.or_else(|| self.rows.iter().position(|row| values(row) > 0))?;
        // A line that begins with a value is a row, even if it is damaged further on.
        let begins = |row: &Row| {
            let own = self.good.first().and_then(|k| row.cells.get(*k));
            row.cells.len() >= self.count && matches!(own, Some(Cell::Number | Cell::Clock))
        };
        while first > 0 && (values(&self.rows[first - 1]) > 0 || begins(&self.rows[first - 1])) {
            first -= 1;
        }
        Some(first)
    }
}

/// The name of a separator, as `TableReading::set` takes it.
pub(super) fn separator_name(own: char) -> String {
    match own {
        '\t' => "tab".to_owned(),
        ' ' => "space".to_owned(),
        _ => own.to_string(),
    }
}

/// The line in which spreadsheets name the separator, as in `sep=;`.
fn stated_separator(text: &str) -> Option<char> {
    let line = text.lines().next()?.trim_end_matches('\r').trim_matches('"');
    let (word, own) = line.split_at_checked(4)?;
    let mut letters = own.chars();
    let own = letters.next().filter(|_| letters.next().is_none())?;
    word.eq_ignore_ascii_case("sep=").then_some(own)
}

/// The fields of a line as they are.
struct Line {
    line: usize,
    texts: Vec<String>,
}

impl Layout {
    pub fn find(text: &str, reading: &TableReading) -> Read<Self> {
        let stated = stated_separator(text);
        // This line has no columns.
        let mut from = if stated.is_some() { 2 } else { 1 };
        if let Some(line) = reading.names.filter(|line| *line > 0) {
            from = from.max(line + 1);
        }
        let given = reading.separator.or(stated);
        let all = given.map_or(SEPARATORS.to_vec(), |own| vec![own]);
        let mut found = Vec::new();
        for separator in all {
            found.extend(Candidate::new(text, separator, reading, from)?);
        }
        let best = found.iter().map(|own| own.share).fold(0.0, f64::max);
        found.retain(|own| own.share >= best);
        // Spaces divide a table with tabs too, but pass over its gaps and take dates from
        // their times. Only numbers such as `1 234` can be two.
        if found.iter().any(|own| own.separator == '\t' && !own.has_spaces) {
            found.retain(|own| own.separator != ' ');
        }
        let answers: Vec<String> = found.iter().map(|own| separator_name(own.separator)).collect();
        if found.is_empty() {
            return Err(broken("there is no table with two columns of numbers or times").help(
                "the first lines can have names and units; each further line has a time and values",
            ));
        }
        let own = found.swap_remove(0);
        let Some(first) = own.first() else {
            return Err(broken("there is no row with numbers"));
        };
        let first_line = own.rows[first].line;
        let mut layout = Self {
            separator: own.separator,
            count: own.count,
            good: own.good.clone(),
            first_line,
            heads: (0..own.count).map(Head::number).collect(),
            names_line: None,
            units_line: None,
            question: None,
            notes: Vec::new(),
        };
        layout.find_names(text, reading)?;
        if answers.len() > 1 {
            let line = text.lines().nth(first_line - 1).unwrap_or_default();
            layout.question = Some(TwoSeparators { answers, cell: (first_line, short(line)) });
        }
        Ok(layout)
    }

    /// Finds the lines before the first row that name the columns.
    fn find_names(&mut self, text: &str, reading: &TableReading) -> Read<()> {
        if reading.names == Some(0) {
            return Ok(());
        }
        let mut records = Records::new(text, self.separator);
        let mut fields = Vec::new();
        let mut before: Vec<Line> = Vec::new();
        let mut remark: Option<(usize, &str)> = None;
        while let Some(record) = records.next(&mut fields)? {
            if record.line >= self.first_line {
                break;
            }
            let own = &text[record.begin..record.end];
            if record.is_idle {
                if let Some(own) = comment(own).filter(|own| !own.is_empty()) {
                    remark = Some((record.line, own));
                }
                continue;
            }
            if before.len() == MOST_HEADS {
                before.remove(0);
            }
            let texts = fields.iter().map(|own| own.text.to_string()).collect();
            before.push(Line { line: record.line, texts });
        }
        if let Some(line) = reading.names {
            if let Some(own) = before.iter().find(|own| own.line == line) {
                self.name_from(own);
            } else if let Some((_, own)) = remark.filter(|(own, _)| *own == line) {
                let own = self.divide(own, line)?;
                self.name_from(&own);
            } else {
                return Err(broken(format!("line {line} cannot have the names of the columns"))
                    .help("name a line before the first row"));
            }
            let units = before.iter().find(|own| own.line > line && has_units(own));
            if let Some(own) = units {
                self.take_units(own);
            }
            return Ok(());
        }
        // Those directly before the first row that can belong to it.
        let last_misfit = before.iter().rposition(|own| !self.can_name(own));
        let heads = &before[last_misfit.map_or(0, |own| own + 1)..];
        let units = heads.iter().rposition(has_units).filter(|own| *own > 0);
        if let Some(units) = units {
            self.take(&heads[units - 1]);
            self.take_units(&heads[units]);
        } else if let Some(own) = heads.last() {
            self.take(own);
            if let [.., other, _] = heads {
                let text = format!(
                    "the names of the columns were taken from line {}, but line {} could have \
                     them too",
                    own.line, other.line
                );
                self.notes.push(Diagnostic::note("table-reading", text));
            }
        } else if let Some((line, own)) = remark {
            let own = self.divide(own, line)?;
            if self.can_name(&own) {
                self.take(&own);
            }
        }
        if self.names_line.is_none()
            && let Some(own) = before.last()
        {
            let text = format!(
                "line {} has {} parts, but the rows have {} columns, so the columns have no names",
                own.line,
                own.texts.len(),
                self.count
            );
            let help = "decimal commas and commas between columns cannot be told apart; also look \
                        for a separator that is missing or one too many";
            self.notes.push(Diagnostic::warning("table-reading", text).help(help));
        }
        for head in &self.heads {
            if let Some(unit) = &head.unknown_unit {
                let text = format!("`{unit}` at the head of `{}` is not a known unit", head.name);
                self.notes.push(Diagnostic::note("table-reading", text));
            }
        }
        Ok(())
    }

    /// The parts of a comment.
    fn divide(&self, comment: &str, line: usize) -> Read<Line> {
        let mut fields = Vec::new();
        Records::new(comment, self.separator).next(&mut fields)?;
        Ok(Line { line, texts: fields.iter().map(|own| own.text.to_string()).collect() })
    }

    /// Whether a line can have the names or units of the columns.
    fn can_name(&self, own: &Line) -> bool {
        let extra = own.texts.iter().skip(self.count).all(String::is_empty);
        let is_short = own.texts.len() + 1 == self.count && !self.good.contains(&(self.count - 1));
        let texts = own.texts.iter().take(self.count);
        (own.texts.len() >= self.count && extra || is_short)
            && texts.clone().any(|own| !own.is_empty())
            // Columns can have numbers for names, but not the first one.
            && !self.good.first().and_then(|k| own.texts.get(*k)).is_some_and(|own| is_value(own))
    }

    fn take(&mut self, own: &Line) {
        if self.can_name(own) {
            self.name_from(own);
        }
    }

    /// Takes the names from a line, whatever it has.
    fn name_from(&mut self, own: &Line) {
        for (k, (head, text)) in self.heads.iter_mut().zip(&own.texts).enumerate() {
            *head = Head::read(text, k);
        }
        self.names_line = Some(own.line);
    }

    fn take_units(&mut self, own: &Line) {
        for (head, text) in self.heads.iter_mut().zip(&own.texts) {
            if let Some(unit) = unit_cell(text) {
                (head.unit, head.unit_is_stated) = (Some(unit), true);
            }
        }
        self.units_line = Some(own.line);
    }
}

fn has_units(own: &Line) -> bool {
    let mut texts = own.texts.iter().filter(|own| !own.is_empty()).peekable();
    texts.peek().is_some() && texts.all(|own| unit_cell(own).is_some())
}
