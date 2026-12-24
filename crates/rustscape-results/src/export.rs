//! Writing results as tables.

use std::io::Write;
use std::ops::Range;

use rustscape_ir::Diagnostic;
use rustscape_units::{Temperature, Unit};

use crate::names::error;
use crate::recorded::{Column, Results};

/// The units in which values are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportUnits {
    /// The unit each variable was declared with.
    #[default]
    Declared,
    /// SI units.
    Si,
}

impl ExportUnits {
    /// The unit in which a column is written.
    pub(crate) fn of(self, column: &Column) -> Unit {
        match self {
            Self::Declared => column.unit.clone(),
            Self::Si => Unit::si(column.unit.dimension()),
        }
    }
}

/// Values of one column in a part of a table.
pub(crate) enum Part<'a> {
    Numbers(Vec<f64>),
    Modes(Vec<&'a str>),
}

/// About how much memory one part of a table may use.
const PART: usize = 8 << 20;

impl Results {
    /// Checks that every column of a table has a name of its own.
    pub(crate) fn check_titles(&self) -> Result<(), Diagnostic> {
        if self.columns().iter().any(|column| column.name == "time") {
            let text = "the variable `time` has the same name as the column of times";
            return Err(error(text)
                .with_code("duplicate-name")
                .help("leave it out of the recording, or rename it"));
        }
        Ok(())
    }

    /// The row ranges in which a table is written, so that it need not be in
    /// memory as a whole.
    pub(crate) fn parts(&self) -> impl Iterator<Item = Range<usize>> + use<> {
        let count = self.rows();
        let rows = (PART / 8 / (self.columns().len() + 1)).clamp(1, 1 << 16);
        (0..count).step_by(rows).map(move |first| first..(first + rows).min(count))
    }

    /// Part of a column in the unit it is written in.
    pub(crate) fn part(
        &self,
        column: usize,
        rows: Range<usize>,
        units: ExportUnits,
    ) -> Result<Part<'_>, Diagnostic> {
        let values = self.read(column + 1, rows)?;
        let column = &self.columns()[column];
        if column.modes.is_some() {
            let name = |value| column.mode(value).unwrap_or_default();
            return Ok(Part::Modes(values.into_iter().map(name).collect()));
        }
        let unit = units.of(column);
        // Not even the sign of a zero may change without need.
        if unit.scale() == 1.0 && unit.offset() == 0.0 {
            return Ok(Part::Numbers(values));
        }
        let convert = |value| unit.from_si(value, Temperature::Absolute);
        Ok(Part::Numbers(values.into_iter().map(convert).collect()))
    }

    /// Writes a table with comma-separated values.
    ///
    /// The first line names the columns, each followed by a space and its unit
    /// in square brackets: `time [s],motor.i [A]`. The unit is always the last
    /// pair of brackets, because names of array elements contain brackets too.
    /// Pure numbers have the unit `1`. The column of a mode chart holds names of
    /// modes and has no brackets for a unit. Fields that contain a comma, a
    /// quote or a line break are quoted. Numbers have as many digits as are needed
    /// to read back the same value.
    ///
    /// # Errors
    ///
    /// Fails if writing fails or a variable is called `time`.
    pub fn write_csv(&self, writer: impl Write, units: ExportUnits) -> Result<(), Diagnostic> {
        self.check_titles()?;
        let mut writer = std::io::BufWriter::new(writer);
        let failed = |problem: std::io::Error| unwritten(&problem);
        write!(writer, "time [s]").map_err(failed)?;
        for column in self.columns() {
            let title = match column.modes {
                Some(_) => column.name.clone(),
                None => format!("{} [{}]", column.name, units.of(column)),
            };
            write!(writer, ",{}", quote(&title)).map_err(failed)?;
        }
        writeln!(writer).map_err(failed)?;
        for rows in self.parts() {
            let times = self.read(0, rows.clone())?;
            let parts = (0..self.columns().len()).map(|k| self.part(k, rows.clone(), units));
            let parts = parts.collect::<Result<Vec<Part>, _>>()?;
            for (row, time) in times.iter().enumerate() {
                write!(writer, "{time:?}").map_err(failed)?;
                for part in &parts {
                    match part {
                        Part::Numbers(values) => write!(writer, ",{:?}", values[row]),
                        Part::Modes(names) => write!(writer, ",{}", quote(names[row])),
                    }
                    .map_err(failed)?;
                }
                writeln!(writer).map_err(failed)?;
            }
        }
        writer.flush().map_err(failed)
    }
}

/// A field of a table, in quotes if necessary.
fn quote(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

pub(crate) fn unwritten(problem: &dyn std::fmt::Display) -> Diagnostic {
    error(format!("the results cannot be written: {problem}")).with_code("unwritable")
}
