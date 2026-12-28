//! Tables of measurements as text, from loggers, oscilloscopes and spreadsheets.
//!
//! A file does not say how it was written. [`MeasuredTable::read`] finds it out, says what
//! it found, and asks where the text has two meanings. It works on bytes in memory, so
//! that programs without files can use it.

mod cell;
mod layout;
mod names;
mod report;
mod text;

use std::collections::BTreeSet;
use std::sync::Arc;

use super::Outcome;
use super::question::answer::plural;
use crate::{Diagnostic, Origin};

use cell::{Clock, Marks, is_missing, marks, number};
pub use cell::{ClockForm, DateOrder};
use layout::Layout;
use text::{Field, Record, Records, decode};

type Read<T> = Result<T, Diagnostic>;

/// How many messages of one kind a table has at most. Further ones are counted.
const MOST_MESSAGES: usize = 5;

/// How many rows a table shows as they were written.
const SHOWN: usize = 5;

/// The separators that are looked for, the usual ones first.
const SEPARATORS: [char; 5] = [';', '\t', ',', '|', ' '];

fn broken(text: impl Into<String>) -> Diagnostic {
    Diagnostic::error("unreadable-table", text)
}

/// What is known about a table before it is read. What is not given is found out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableReading {
    /// What stands between two values: a character, where a space also stands for
    /// several of them.
    pub separator: Option<char>,
    /// What begins the decimals: `.` or `,`.
    pub decimal: Option<char>,
    /// The line with the names, counted from one, or zero if there are none.
    pub names: Option<usize>,
    /// The order of dates such as `05/01/2026` or `26-01-05`.
    pub dates: Option<DateOrder>,
    /// What times such as `12:30` have.
    pub clock: Option<ClockForm>,
    /// Texts that stand for a missing value, such as `-999`, besides the usual ones.
    pub missing: Vec<String>,
}

impl TableReading {
    /// Sets a choice by its name: `separator` (a character, `tab` or `space`), `decimal`
    /// (`.` or `,`), `names` (a line, or 0), `dates` (`day first`, `month first` or
    /// `year first`), `clock` (`h:mm` or `mm:ss`) or `missing` (one more text).
    ///
    /// # Errors
    ///
    /// Fails if there is no such choice or it cannot have the value.
    pub fn set(&mut self, name: &str, value: &str) -> Outcome<()> {
        let wrong = |needed: &str| {
            let text = format!("`{name}` of a table must be {needed}, not `{value}`");
            Err(Diagnostic::error("invalid-setting", text).into())
        };
        let mut letters = value.chars();
        let single = letters.next().filter(|_| letters.next().is_none());
        match name {
            "separator" => {
                self.separator = match (value, single) {
                    ("tab" | "\\t", _) => Some('\t'),
                    ("space", _) => Some(' '),
                    (_, Some(own)) if !own.is_alphanumeric() && !"\"\r\n.-+".contains(own) => {
                        Some(own)
                    }
                    _ => return wrong("a character such as `;`, `tab` or `space`"),
                };
            }
            "decimal" => {
                self.decimal = match single {
                    Some('.' | ',') => single,
                    _ => return wrong("`.` or `,`"),
                };
            }
            "names" => match value.trim().parse() {
                Ok(line) => self.names = Some(line),
                Err(_) => return wrong("the number of a line, or 0 for none"),
            },
            "dates" => {
                self.dates = DateOrder::ALL.into_iter().find(|own| own.name() == value);
                if self.dates.is_none() {
                    return wrong("`day first`, `month first` or `year first`");
                }
            }
            "clock" => {
                self.clock = match value {
                    "h:mm" => Some(ClockForm::HoursMinutes),
                    "mm:ss" => Some(ClockForm::MinutesSeconds),
                    _ => return wrong("`h:mm` or `mm:ss`"),
                };
            }
            "missing" => self.missing.push(value.trim().to_owned()),
            _ => {
                let text = format!("a table has no choice `{name}`");
                let help = "there are `separator`, `decimal`, `names`, `dates`, `clock` and \
                            `missing`";
                return Err(Diagnostic::error("invalid-setting", text).help(help).into());
            }
        }
        Ok(())
    }
}

/// Something in a table with two meanings. Its values follow the first answer until
/// [`TableReading::set`] chooses one.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TableQuestion {
    /// The choice of [`TableReading`] that answers it, such as `decimal`.
    pub choice: &'static str,
    /// Possible values of this choice.
    pub answers: Vec<String>,
    /// The columns that depend on the answer.
    pub columns: Vec<usize>,
    /// What has two meanings, and where.
    pub message: Diagnostic,
}

/// What the cells of a column are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ColumnKind {
    /// Numbers.
    Numbers,
    /// Times of the clock, with or without dates.
    Clock,
    /// Something else, which has no values.
    Text,
    /// Nothing at all.
    Empty,
}

impl ColumnKind {
    /// Its name for programs: `numbers`, `clock`, `text` or `empty`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Numbers => "numbers",
            Self::Clock => "clock",
            Self::Text => "text",
            Self::Empty => "empty",
        }
    }
}

/// A column of a table.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TableColumn {
    /// Its name without the unit, or `column 3` if the table has none for it.
    pub name: String,
    /// What the table has at the head of the column.
    pub title: String,
    /// The text of the unit that the table seems to give, in the form that rustscape has.
    pub unit: Option<String>,
    /// Whether this unit stands in brackets or in a line of its own. Others, as in
    /// `voltage_V`, are only a proposal, since `V` can also belong to the name.
    pub unit_is_stated: bool,
    /// What its cells are.
    pub kind: ColumnKind,
    /// A value for each row, or NaN where there is none. Numbers are as they were
    /// written, without a conversion. Times of the clock are in seconds from the first
    /// one.
    pub values: Vec<f64>,
    /// How many cells have no value because nothing stands there.
    pub missing: usize,
    /// How many cells were left out because they cannot be read.
    pub unreadable: usize,
    /// The first of them and its line.
    pub first_unreadable: Option<(usize, String)>,
    /// The first cells as they were written.
    pub shown: Vec<String>,
    /// The day and second of the first time of the clock.
    begin: Option<(i64, f64)>,
    has_dates: bool,
    has_zones: bool,
    order: DateOrder,
    form: ClockForm,
}

impl TableColumn {
    /// The smallest and the largest value, if there are any.
    #[must_use]
    pub fn range(&self) -> Option<(f64, f64)> {
        let values = self.values.iter().copied().filter(|own| !own.is_nan());
        values.fold(None, |range, own| match range {
            None => Some((own, own)),
            Some((low, high)) => Some((low.min(own), high.max(own))),
        })
    }
}

/// A table of measurements, and how it was understood.
///
/// ```
/// use rustscape::session::{MeasuredTable, TableReading};
///
/// let file = b"Time (s);Speed (rpm)\n0;0\n0,5;1.250,5\n1;\n";
/// let table = MeasuredTable::read("motor.csv", file, &TableReading::default())?;
/// assert_eq!((table.separator, table.decimal), (';', ','));
/// let speed = &table.columns[1];
/// assert_eq!((&*speed.name, speed.unit.as_deref()), ("Speed", Some("rpm")));
/// assert_eq!((speed.values[1], speed.missing), (1250.5, 1));
///
/// // This has two meanings, so the table has a question.
/// let file = b"t [s];x [m]\n1;1,234\n2;2,345\n";
/// let table = MeasuredTable::read("position.csv", file, &TableReading::default())?;
/// assert_eq!(table.questions[0].choice, "decimal");
/// let mut reading = TableReading::default();
/// reading.set("decimal", ",")?;
/// let table = MeasuredTable::read("position.csv", file, &reading)?;
/// assert!(table.questions.is_empty() && table.columns[1].values == [1.234, 2.345]);
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct MeasuredTable {
    /// The name of the file, for messages.
    pub file: String,
    /// How its characters are written: `UTF-8`, `UTF-16` or `Windows-1252`.
    pub encoding: &'static str,
    /// What stands between two values.
    pub separator: char,
    /// What begins the decimals.
    pub decimal: char,
    /// The line with the names, counted from one.
    pub names_line: Option<usize>,
    /// The line with the units, if they have one of their own.
    pub units_line: Option<usize>,
    /// The line of each row.
    pub lines: Vec<usize>,
    /// The columns.
    pub columns: Vec<TableColumn>,
    /// What has two meanings.
    pub questions: Vec<TableQuestion>,
    /// What to know, such as lines that were left out.
    pub notes: Vec<Diagnostic>,
}

/// Messages of one kind, of which only the first ones are kept.
#[derive(Default)]
struct Messages {
    first: Vec<Diagnostic>,
    count: usize,
}

impl Messages {
    fn add(&mut self, make: impl FnOnce() -> Diagnostic) {
        self.count += 1;
        if self.first.len() < MOST_MESSAGES {
            self.first.push(make());
        }
    }

    fn finish(self, what: &str) -> Vec<Diagnostic> {
        let mut all = self.first;
        if self.count > all.len() {
            let text = format!("{} more {what}", self.count - all.len());
            all.push(Diagnostic::warning("unreadable-cell", text));
        }
        all
    }
}

/// A text for a message, which can be long in the file.
fn short(text: &str) -> String {
    const MOST: usize = 60;
    let mut own: String = text.chars().take(MOST).map(|c| if c < ' ' { ' ' } else { c }).collect();
    if text.chars().nth(MOST).is_some() {
        own.push_str("...");
    }
    own
}

/// What is found by looking at all cells before they are read.
struct Survey {
    /// The first cells that say what begins the decimals: a point, or a comma.
    sure: [Option<(usize, String)>; 2],
    /// The first cell that has two meanings, for both marks.
    open: [Option<(usize, String)>; 2],
    open_columns: BTreeSet<usize>,
    columns: Vec<Seen>,
}

/// What the cells of a column are like.
#[derive(Default, Clone)]
struct Seen {
    numbers: usize,
    clocks: usize,
    others: usize,
    /// The first date for which each of `DateOrder::ALL` makes no sense.
    refuted: [Option<(usize, String)>; 3],
    /// The first date that is another one in another order.
    open_date: Option<(usize, String)>,
    /// Whether there are different dates among those with two meanings.
    dates_differ: bool,
    open_clock: Option<(usize, String)>,
    /// Whether there are times that can only be minutes and seconds.
    is_short: bool,
    has_date: bool,
}

impl Seen {
    fn kind(&self) -> ColumnKind {
        let all = self.numbers + self.clocks + self.others;
        match () {
            () if all == 0 => ColumnKind::Empty,
            () if 2 * self.numbers > all => ColumnKind::Numbers,
            () if 2 * self.clocks > all => ColumnKind::Clock,
            () => ColumnKind::Text,
        }
    }
}

struct Reader<'t> {
    file: Arc<str>,
    text: &'t str,
    reading: &'t TableReading,
    layout: Layout,
}

impl MeasuredTable {
    /// Reads the bytes of a file. `file` is its name for messages.
    ///
    /// # Errors
    ///
    /// Fails if there is no table in the file.
    pub fn read(file: &str, bytes: &[u8], reading: &TableReading) -> Outcome<Self> {
        let named = |mut own: Diagnostic| {
            own.message = format!("`{file}`: {}", own.message);
            own
        };
        let (text, encoding) = decode(bytes).map_err(named)?;
        let layout = Layout::find(&text, reading).map_err(named)?;
        let mut table =
            Reader { file: file.into(), text: &text, reading, layout }.read().map_err(named)?;
        table.encoding = encoding;
        if encoding == "Windows-1252" {
            let text = "the file is not in UTF-8, so its characters were read as Windows-1252";
            table.notes.insert(0, Diagnostic::note("table-reading", text));
        }
        Ok(table)
    }

    /// Finds a column by its name, by what stands at its head, or by its number as in
    /// `column 3`.
    ///
    /// # Errors
    ///
    /// Fails if there is none or more than one.
    pub fn column(&self, name: &str) -> Outcome<usize> {
        let find = |fits: &dyn Fn(&TableColumn) -> bool| -> Vec<usize> {
            let all = self.columns.iter().enumerate();
            all.filter(|(_, own)| fits(own)).map(|(k, _)| k).collect()
        };
        let mut found = find(&|own| own.title == name);
        if found.is_empty() {
            found = find(&|own| own.name == name);
        }
        let number = name.strip_prefix("column ").and_then(|own| own.trim().parse().ok());
        match (found.as_slice(), number) {
            (&[own], _) => Ok(own),
            ([], Some(number)) if (1..=self.columns.len()).contains(&number) => Ok(number - 1),
            ([], _) => {
                let names: Vec<String> =
                    self.columns.iter().map(|own| format!("`{}`", own.name)).collect();
                let text = format!("`{}` has no column `{name}`", self.file);
                let help = format!("there are {}", short_list(&names));
                Err(Diagnostic::error("unknown-name", text).help(help).into())
            }
            (several, _) => {
                let text = format!("`{}` has {} columns `{name}`", self.file, several.len());
                let help = format!("name one by its number, as in `column {}`", several[0] + 1);
                Err(Diagnostic::error("ambiguous-name", text).help(help).into())
            }
        }
    }

    /// The question that must be answered before a column can be used.
    #[must_use]
    pub fn question_about(&self, column: usize) -> Option<&TableQuestion> {
        self.questions.iter().find(|own| own.columns.contains(&column))
    }

    /// The place of a line, for messages.
    #[must_use]
    pub fn place(&self, line: usize) -> Origin {
        origin(&self.file.as_str().into(), line, 1)
    }

    /// The seconds from the first time of a column with times of the clock to the one
    /// that a text has, which is read like the column. Without dates or zones there, it has
    /// none either.
    pub(super) fn since_begin(&self, column: usize, text: &str) -> Option<f64> {
        let own = &self.columns[column];
        let (day, seconds) = own.begin?;
        let is_like =
            |clock: &Clock| (clock.has_date(), clock.has_zone()) == (own.has_dates, own.has_zones);
        let clock = Clock::read(text).filter(is_like)?;
        let (other, later) = clock.moment(own.order, own.form)?;
        let time = difference((day, seconds), (other, later));
        // Without dates, long before the first row means after midnight.
        Some(if !own.has_dates && time < -43200.0 { time + 86400.0 } else { time })
    }
}

/// The names of columns for a message.
fn short_list(names: &[String]) -> String {
    const MOST: usize = 20;
    let text = names[..names.len().min(MOST)].join(", ");
    match names.len().checked_sub(MOST) {
        None | Some(0) => text,
        Some(others) => format!("{text} and {others} more"),
    }
}

/// Seconds from one moment to another.
fn difference(from: (i64, f64), to: (i64, f64)) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let days = (to.0 - from.0) as f64;
    86400.0 * days + (to.1 - from.1)
}

fn origin(file: &Arc<str>, line: usize, column: usize) -> Origin {
    let small = |own: usize| u32::try_from(own).unwrap_or(u32::MAX);
    Origin::Source { file: Arc::clone(file), line: small(line), column: small(column) }
}

impl Reader<'_> {
    fn at(&self, record: &Record, field: Option<&Field>) -> Origin {
        let Some(field) = field else { return origin(&self.file, record.line, 1) };
        let before = &self.text[..field.at];
        let begin = before.rfind(['\n', '\r']).map_or(0, |end| end + 1);
        // A field after a line within quotes is on a later line.
        let line = record.line + text::lines_before(&self.text[record.begin..field.at]);
        origin(&self.file, line, before[begin..].chars().count() + 1)
    }

    /// Goes through all lines of the table. Those without cells are left out.
    fn each(&self, mut look: impl FnMut(&Record, &[Field])) -> Read<()> {
        let mut records = Records::new(self.text, self.layout.separator);
        let mut fields = Vec::new();
        while let Some(record) = records.next(&mut fields)? {
            if record.line >= self.layout.first_line && !record.is_idle {
                look(&record, &fields);
            }
        }
        Ok(())
    }

    /// Whether a line has the cells of a row, or why not.
    fn problem_of(&self, record: &Record, fields: &[Field]) -> Option<String> {
        let count = self.layout.count;
        let is_empty = |own: &Field| own.text.is_empty();
        if record.is_damaged {
            return Some("a quote does not end where a value does".to_owned());
        }
        if fields.len() > count && !fields[count..].iter().all(is_empty) {
            return Some(format!("it has {} values instead of {count}", fields.len()));
        }
        if fields.len() < count && record.is_cut {
            return Some("the file ends within it".to_owned());
        }
        if fields.len() < count && self.layout.separator == ' ' {
            let has = plural(fields.len(), "value");
            return Some(format!(
                "it has {has} instead of {count}, and spaces do not show which is missing"
            ));
        }
        let readable = |k: &usize| {
            fields.get(*k).is_some_and(|own| {
                is_missing(&own.text, &self.reading.missing) || layout::is_value(&own.text)
            })
        };
        let good = &self.layout.good;
        let filled = |k: &usize| fields.get(*k).is_some_and(|own| !is_empty(own));
        (!good.iter().any(|k| readable(k) && filled(k)) && good.iter().any(|k| !readable(k)))
            .then(|| "it has no numbers where the others have them".to_owned())
    }

    fn survey(&self) -> Read<Survey> {
        let mut found = Survey {
            sure: [None, None],
            open: [None, None],
            open_columns: BTreeSet::new(),
            columns: vec![Seen::default(); self.layout.count],
        };
        let mut last_dates: Vec<Option<String>> = vec![None; self.layout.count];
        self.each(|record, fields| {
            if self.problem_of(record, fields).is_some() {
                return;
            }
            for (k, field) in fields.iter().enumerate().take(self.layout.count) {
                let text = &*field.text;
                if is_missing(text, &self.reading.missing) {
                    continue;
                }
                let here = || Some((record.line, short(text)));
                let seen = &mut found.columns[k];
                let Some(clock) = Clock::read(text) else {
                    if number(text, '.').or(number(text, ',')).is_none() {
                        seen.others += 1;
                        continue;
                    }
                    seen.numbers += 1;
                    let place = |mark| usize::from(mark == ',');
                    match marks(text) {
                        Marks::None => {}
                        Marks::Decimal(mark) => {
                            let own = &mut found.sure[place(mark)];
                            *own = own.take().or_else(here);
                        }
                        Marks::Open(mark) => {
                            let own = &mut found.open[place(mark)];
                            *own = own.take().or_else(here);
                            found.open_columns.insert(k);
                        }
                    }
                    continue;
                };
                seen.clocks += 1;
                seen.has_date |= clock.has_date();
                if clock.is_open() && seen.open_clock.is_none() {
                    seen.open_clock = here();
                }
                seen.is_short |= clock.is_short();
                let Some(dates) = clock.dates() else { continue };
                for (refuted, _) in
                    seen.refuted.iter_mut().zip(&dates).filter(|(_, day)| day.is_none())
                {
                    *refuted = refuted.take().or_else(here);
                }
                // Even the 2nd of February tells that the date has changed.
                let date = text.split([' ', 'T']).next().unwrap_or_default();
                let last = &mut last_dates[k];
                seen.dates_differ |= last.as_ref().is_some_and(|last| last != date);
                if last.as_deref() != Some(date) {
                    *last = Some(date.to_owned());
                }
                let mut days = dates.into_iter().flatten();
                let first = days.next();
                if seen.open_date.is_none() && days.any(|own| Some(own) != first) {
                    seen.open_date = here();
                }
            }
        })?;
        Ok(found)
    }

    fn question(
        &self,
        choice: &'static str,
        answers: &[&str],
        columns: Vec<usize>,
        (line, cell): &(usize, String),
        meanings: &str,
    ) -> TableQuestion {
        let text = format!("`{cell}` in line {line} of `{}` {meanings}", self.file);
        let help = format!("choose the {choice}: `{}`", answers.join("` or `"));
        let message = Diagnostic::error("ambiguous-table", text)
            .at(&origin(&self.file, *line, 1), "has two meanings")
            .help(help);
        let answers = answers.iter().map(ToString::to_string).collect();
        TableQuestion { choice, answers, columns, message }
    }

    /// What begins the decimals.
    fn decimal(&self, survey: &Survey, questions: &mut Vec<TableQuestion>) -> char {
        if let Some(own) = self.reading.decimal {
            return own;
        }
        match (&survey.sure, &survey.open) {
            ([Some(point), Some(comma)], _) => {
                let all = survey.columns.iter().enumerate();
                let numbers = all.filter(|(_, own)| own.kind() == ColumnKind::Numbers);
                let meanings = format!(
                    "has a comma for its decimals, but `{}` in line {} has a point",
                    point.1, point.0
                );
                let columns = numbers.map(|(k, _)| k).collect();
                questions.push(self.question("decimal", &[".", ","], columns, comma, &meanings));
                '.'
            }
            ([_, Some(_)], _) => ',',
            ([Some(_), _], _) | (_, [None, None]) => '.',
            (_, [point, comma]) => {
                // Commas between values leave only points for decimals.
                if self.layout.separator == ',' && comma.is_none() {
                    return '.';
                }
                let (first, cell) = match (point, comma) {
                    (Some(cell), None) => ('.', cell),
                    (_, Some(cell)) => (',', cell),
                    (None, None) => return '.',
                };
                let with = |decimal| number(&cell.1, decimal).unwrap_or(f64::NAN);
                let answers = if first == '.' { [".", ","] } else { [",", "."] };
                let other = if first == '.' { ',' } else { '.' };
                let meanings = format!("can be {} or {}", with(first), with(other));
                let columns = survey.open_columns.iter().copied().collect();
                questions.push(self.question("decimal", &answers, columns, cell, &meanings));
                first
            }
        }
    }

    /// How the dates and times of a column are written.
    fn clock(
        &self,
        k: usize,
        seen: &Seen,
        questions: &mut Vec<TableQuestion>,
    ) -> (DateOrder, ClockForm) {
        let possible = DateOrder::ALL.into_iter().zip(&seen.refuted);
        let possible = possible.filter(|(_, refuted)| refuted.is_none()).map(|(own, _)| own);
        let possible: Vec<DateOrder> = possible.collect();
        let order = match (self.reading.dates, possible.as_slice(), &seen.open_date) {
            (Some(own), ..) => own,
            (_, [], _) => {
                // The year is first only if nothing speaks against it.
                let answers = [DateOrder::DayFirst, DateOrder::MonthFirst].map(DateOrder::name);
                if let [Some(month), Some(day), _] = &seen.refuted {
                    let meanings = format!(
                        "cannot begin with the month, but `{}` in line {} not with the day",
                        month.1, month.0
                    );
                    questions.push(self.question("dates", &answers, vec![k], day, &meanings));
                }
                DateOrder::DayFirst
            }
            (_, [first, _, ..], Some(cell)) if seen.dates_differ => {
                let answers: Vec<&str> = possible.iter().map(|own| own.name()).collect();
                let meanings = "is another date in another order";
                questions.push(self.question("dates", &answers, vec![k], cell, meanings));
                *first
            }
            (_, [first, ..], _) => *first,
        };
        let form = match (self.reading.clock, &seen.open_clock) {
            (Some(own), _) => own,
            (None, _) if seen.is_short => ClockForm::MinutesSeconds,
            (None, Some(cell)) => {
                let meanings = "can be hours and minutes or minutes and seconds";
                let answers = ["h:mm", "mm:ss"];
                questions.push(self.question("clock", &answers, vec![k], cell, meanings));
                ClockForm::HoursMinutes
            }
            _ => ClockForm::HoursMinutes,
        };
        (order, form)
    }

    fn left_out(&self, record: &Record, problem: &str) -> Diagnostic {
        let text = format!("line {} was left out: {problem}", record.line);
        Diagnostic::warning("unreadable-row", text)
            .at(&self.at(record, None), "is not a row of the table")
            .with_excerpt(short(&self.text[record.begin..record.end]))
    }

    fn too_short(&self, record: &Record, count: usize) -> Diagnostic {
        let text =
            format!("line {} has {count} values instead of {}", record.line, self.layout.count);
        Diagnostic::warning("unreadable-row", text)
            .at(&self.at(record, None), "is too short")
            .help("the values that are there are used from the left")
    }

    fn read(self) -> Read<MeasuredTable> {
        let survey = self.survey()?;
        let two = self.layout.question.iter().map(|own| {
            let answers: Vec<&str> = own.answers.iter().map(String::as_str).collect();
            let all = (0..self.layout.count).collect();
            self.question("separator", &answers, all, &own.cell, "can be divided in two ways")
        });
        let mut questions: Vec<TableQuestion> = two.collect();
        let decimal = self.decimal(&survey, &mut questions);
        let mut columns = Vec::new();
        for (k, (head, seen)) in self.layout.heads.iter().zip(&survey.columns).enumerate() {
            let kind = seen.kind();
            let (order, form) = match kind {
                ColumnKind::Clock => self.clock(k, seen, &mut questions),
                _ => (DateOrder::DayFirst, ClockForm::HoursMinutes),
            };
            let column = TableColumn {
                name: head.name.clone(),
                title: head.title.clone(),
                unit: head.unit.clone(),
                unit_is_stated: head.unit_is_stated,
                kind,
                values: Vec::new(),
                missing: 0,
                unreadable: 0,
                first_unreadable: None,
                shown: Vec::new(),
                begin: None,
                has_dates: seen.has_date,
                has_zones: false,
                order,
                form,
            };
            columns.push(Filling { column, days: 0.0, last: None });
        }
        let mut lines = Vec::new();
        let [mut rows, mut short_rows, mut cells] = [(); 3].map(|()| Messages::default());
        let mut night = None;
        self.each(|record, fields| {
            if let Some(problem) = self.problem_of(record, fields) {
                rows.add(|| self.left_out(record, &problem));
                return;
            }
            lines.push(record.line);
            if fields.len() < columns.len() {
                short_rows.add(|| self.too_short(record, fields.len()));
            }
            for (k, own) in columns.iter_mut().enumerate() {
                let field = fields.get(k);
                let text = field.map_or("", |own| &*own.text);
                let before = own.days;
                if !own.add(text, decimal, &self.reading.missing) {
                    let first = &mut own.column.first_unreadable;
                    first.get_or_insert_with(|| (record.line, short(text)));
                    cells.add(|| {
                        let what = match own.column.kind {
                            ColumnKind::Clock => "a time like the others",
                            _ => "a number",
                        };
                        let (text, name, line) = (short(text), &own.column.name, record.line);
                        let text = format!(
                            "`{text}` in line {line} is not {what}, so column `{name}` has no value \
                             there"
                        );
                        Diagnostic::warning("unreadable-cell", text)
                            .at(&self.at(record, field), "cannot be read")
                    });
                }
                if own.days > before && night.is_none() {
                    night = Some((k, record.line));
                }
            }
        })?;
        let columns: Vec<TableColumn> = columns.into_iter().map(|own| own.column).collect();
        let mut notes = self.layout.notes;
        if let Some((k, line)) = night {
            let name = &columns[k].name;
            let text = format!("the clock of `{name}` begins again, which was read as a new day");
            notes.push(
                Diagnostic::note("table-reading", text)
                    .at(&origin(&self.file, line, 1), "is after midnight"),
            );
        }
        notes.extend(rows.finish("lines were left out"));
        notes.extend(short_rows.finish("lines are too short"));
        notes.extend(cells.finish("cells cannot be read"));
        Ok(MeasuredTable {
            file: self.file.to_string(),
            encoding: "UTF-8",
            separator: self.layout.separator,
            decimal,
            names_line: self.layout.names_line,
            units_line: self.layout.units_line,
            lines,
            columns,
            questions,
            notes,
        })
    }
}

/// A column that is being read.
struct Filling {
    column: TableColumn,
    /// Seconds of the days for which a clock without dates has begun again.
    days: f64,
    /// The last time of the clock.
    last: Option<f64>,
}

impl Filling {
    /// Adds a cell. Returns whether it could be read.
    fn add(&mut self, text: &str, decimal: char, missing: &[String]) -> bool {
        if self.column.shown.len() < SHOWN {
            self.column.shown.push(short(text));
        }
        let is_missing = is_missing(text, missing);
        self.column.missing += usize::from(is_missing);
        let value = match self.column.kind {
            // Without numbers there is nothing to keep.
            ColumnKind::Text | ColumnKind::Empty => return true,
            _ if is_missing => None,
            ColumnKind::Numbers => number(text, decimal),
            ColumnKind::Clock => self.time(text),
        };
        self.column.values.push(value.unwrap_or(f64::NAN));
        let is_unreadable = value.is_none() && !is_missing;
        self.column.unreadable += usize::from(is_unreadable);
        !is_unreadable
    }

    /// The seconds from the first time.
    fn time(&mut self, text: &str) -> Option<f64> {
        let clock = Clock::read(text).filter(|own| own.has_date() == self.column.has_dates)?;
        let own = clock.moment(self.column.order, self.column.form)?;
        if self.column.begin.is_none() {
            (self.column.begin, self.column.has_zones) = (Some(own), clock.has_zone());
        }
        let begin = self.column.begin.filter(|_| self.column.has_zones == clock.has_zone())?;
        let mut value = difference(begin, own) + self.days;
        // Without a date, a new day begins the clock again.
        if !self.column.has_dates && self.last.is_some_and(|last| last - value > 43200.0) {
            self.days += 86400.0;
            value += 86400.0;
        }
        self.last = Some(value);
        Some(value)
    }
}
