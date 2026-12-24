//! Tables in the form that Verilog-A uses: columns of numbers with a control
//! string.

use rustscape_units::Registry;

use super::{Ending, Line, Style, Table};
use crate::diagnostic::{Diagnostic, Origin};

/// Most numbers that a file may have.
const MOST: usize = 10_000_000;

fn invalid(text: impl Into<String>, origin: &Origin) -> Diagnostic {
    Diagnostic::error("invalid-table", text).at(origin, "this table")
}

/// What to do with the columns of a table.
struct Control {
    /// A rule for each coordinate, or `None` for a column to leave out.
    columns: Vec<Option<Line>>,
    /// Which of the columns of values is used, from zero.
    values: usize,
}

fn ending(letter: char) -> Option<Ending> {
    match letter {
        'C' => Some(Ending::Constant),
        'L' => Some(Ending::Linear),
        'E' => Some(Ending::Error),
        _ => None,
    }
}

/// Reads the rule for a coordinate.
fn rule(text: &str) -> Option<Line> {
    let mut letters = text.chars().peekable();
    let style = match letters.peek() {
        Some('D') => Some(Style::Closest),
        Some('1') => Some(Style::Linear),
        Some('2') => Some(Style::Quadratic),
        Some('3') => Some(Style::Cubic),
        _ => None,
    };
    if style.is_some() {
        letters.next();
    }
    let endings: Vec<Ending> = letters.map(ending).collect::<Option<_>>()?;
    let (below, above) = match endings[..] {
        [] => (Ending::Linear, Ending::Linear),
        [both] => (both, both),
        [below, above] => (below, above),
        _ => return None,
    };
    Some(Line { style: style.unwrap_or(Style::Linear), below, above })
}

impl Control {
    fn read(text: &str, inputs: usize, origin: &Origin) -> Result<Self, Diagnostic> {
        let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let (rules, values) = match text.split_once(';') {
            None => (&text[..], 0),
            Some((rules, number)) => match number.parse::<usize>() {
                Ok(number) if number > 0 => (rules, number - 1),
                _ => {
                    let text = format!("`{number}` is not the number of a column of values");
                    return Err(invalid(text, origin));
                }
            },
        };
        let read = |part: &str| {
            if part == "I" {
                return Ok(None);
            }
            rule(part).map(Some).ok_or_else(|| {
                invalid(
                    format!("the control string of a table has the unknown part `{part}`"),
                    origin,
                )
                .help("a part is `I`, or one of D, 1, 2 and 3 with up to two of C, L and E")
            })
        };
        let mut columns: Vec<Option<Line>> = if rules.is_empty() {
            Vec::new()
        } else {
            rules.split(',').map(read).collect::<Result<_, _>>()?
        };
        let mut used = columns.iter().flatten().count();
        // Coordinates without a rule are interpolated linearly.
        while used < inputs {
            columns.push(Some(Line::default()));
            used += 1;
        }
        if used > inputs {
            let text = format!("the control string has rules for {used} coordinates, not {inputs}");
            return Err(invalid(text, origin));
        }
        Ok(Self { columns, values })
    }
}

impl Table {
    /// Reads columns of numbers from the text of a file: a row in each line,
    /// separated by space. A `#` begins a comment. The result has a list for
    /// each column.
    ///
    /// # Errors
    ///
    /// Fails if something is not a number, or lines have different numbers of
    /// columns. The message names the line.
    pub fn read_columns(text: &str, origin: &Origin) -> Result<Vec<Vec<f64>>, Diagnostic> {
        let mut columns: Vec<Vec<f64>> = Vec::new();
        let mut count = 0;
        for (number, line) in (1..).zip(text.lines()) {
            let line = line.split('#').next().unwrap_or("");
            let read = |word: &str| {
                word.parse::<f64>().map_err(|_| {
                    let word: String = word.chars().take(40).collect();
                    invalid(format!("line {number} has `{word}` instead of a number"), origin)
                })
            };
            let row: Vec<f64> = line.split_whitespace().map(read).collect::<Result<_, _>>()?;
            if row.is_empty() {
                continue;
            }
            if columns.is_empty() {
                columns = vec![Vec::new(); row.len()];
            }
            if row.len() != columns.len() {
                let (found, wanted) = (row.len(), columns.len());
                let text = format!("line {number} has {found} columns and not {wanted} as before");
                return Err(invalid(text, origin));
            }
            count += row.len();
            if count > MOST {
                return Err(invalid(format!("a table has at most {MOST} numbers"), origin));
            }
            columns.iter_mut().zip(row).for_each(|(column, value)| column.push(value));
        }
        Ok(columns)
    }

    /// Makes a table from columns of plain numbers and a control string, by the
    /// rules of Verilog-A. The first columns are the coordinates, from the one
    /// that changes slowest to the one that changes fastest; `inputs` tells how
    /// many of them are used. The other columns are values, one of which the
    /// control string chooses.
    ///
    /// The control string has a part for each coordinate: `D`, `1`, `2` or `3`
    /// for the closest point or linear, quadratic or cubic interpolation, then
    /// `C`, `L` or `E` for a constant or linear continuation or an error, for
    /// both ends or first for the low one. `I` leaves out a column. After a
    /// semicolon follows the number of the column of values.
    ///
    /// # Errors
    ///
    /// Fails if the control string is invalid or does not fit, or for one of the
    /// reasons of [`Table::isolines`].
    pub fn from_columns(
        units: &Registry,
        columns: &[Vec<f64>],
        inputs: usize,
        control: &str,
        origin: &Origin,
    ) -> Result<Self, Diagnostic> {
        let control = Control::read(control, inputs, origin)?;
        let place = control.columns.len() + control.values;
        let Some(values) = columns.get(place) else {
            let text = format!(
                "the values are in column {} of a table with {} columns",
                place + 1,
                columns.len()
            );
            return Err(invalid(text, origin));
        };
        let used = control.columns.iter().zip(columns);
        let used: Vec<(&[f64], &str, Line)> =
            used.filter_map(|(rule, column)| Some((&column[..], "1", (*rule)?))).collect();
        Self::isolines(units, &used, (values, "1"), origin)
    }
}
