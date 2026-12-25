//! Recorded values by name.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use super::{Channel, Outcome};
use crate::Diagnostic;
use crate::results::{Column, ExportUnits, Results as Recorded};
use crate::solver::ModeChange;

/// The recorded values of a run, in one contiguous list for each variable.
///
/// A copy is cheap and shares the values. They never change: if the simulation
/// goes on while there are copies, it continues with a list of its own.
#[derive(Debug, Clone)]
pub struct Results(pub(super) Arc<Recorded>);

/// A file format for results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Format {
    /// Text with comma-separated values.
    Csv,
    /// Apache Parquet.
    Parquet,
    /// An Arrow file, also known as Feather version 2.
    Arrow,
}

impl Format {
    /// The format that the ending of a file name stands for: `.csv`, `.parquet`
    /// or `.arrow`.
    ///
    /// # Errors
    ///
    /// Fails for other endings.
    pub fn of(path: impl AsRef<Path>) -> Outcome<Self> {
        let path = path.as_ref();
        let ending = path.extension().map(|ending| ending.to_string_lossy().to_ascii_lowercase());
        match ending.as_deref() {
            Some("csv") => Ok(Self::Csv),
            Some("parquet") => Ok(Self::Parquet),
            Some("arrow") => Ok(Self::Arrow),
            _ => {
                let text = format!(
                    "`{}` must end in `.csv`, `.parquet` or `.arrow`, which chooses the format",
                    path.display()
                );
                Err(Diagnostic::error("invalid-request", text).into())
            }
        }
    }
}

fn spilled() -> Diagnostic {
    Diagnostic::error("not-in-memory", "older values have moved to a temporary file")
        .help("copy the values, or raise the memory limit of the run")
}

impl Results {
    /// Everything that the engine knows about the results.
    #[must_use]
    pub fn inner(&self) -> &Recorded {
        &self.0
    }

    /// The name of the model.
    #[must_use]
    pub fn model(&self) -> &str {
        self.0.model()
    }

    /// Number of recorded moments, which is the length of every column.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.rows()
    }

    /// Whether nothing was recorded yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The names and units of the recorded variables, in the order of columns.
    #[must_use]
    pub fn columns(&self) -> Vec<Channel> {
        self.0.columns().iter().map(|own| Channel::new(&own.name, &own.unit)).collect()
    }

    /// The position of a variable among the columns.
    ///
    /// # Errors
    ///
    /// Fails if it was not recorded.
    pub fn index(&self, name: &str) -> Outcome<usize> {
        Ok(self.0.index(name)?)
    }

    /// The recorded times in seconds, without copying them. At an event, the
    /// same time occurs twice or more: the first row holds the values just
    /// before the event and the last those just after it.
    ///
    /// # Errors
    ///
    /// Fails if the run had a memory limit and older values are in a file.
    pub fn times(&self) -> Outcome<&[f64]> {
        Ok(self.0.times_in_memory().ok_or_else(spilled)?)
    }

    /// The values of a variable in SI units, without copying them.
    ///
    /// # Errors
    ///
    /// Fails if it was not recorded, or the run had a memory limit and older
    /// values are in a file.
    pub fn column(&self, name: &str) -> Outcome<&[f64]> {
        self.column_at(self.index(name)?)
    }

    /// The values of the column at a position, in SI units and without copying
    /// them.
    ///
    /// # Errors
    ///
    /// Fails like [`column`](Self::column).
    pub fn column_at(&self, index: usize) -> Outcome<&[f64]> {
        if index >= self.0.columns().len() {
            let text = format!("there is no column {index}");
            return Err(Diagnostic::error("invalid-request", text).into());
        }
        Ok(self.0.in_memory(index).ok_or_else(spilled)?)
    }

    /// A copy of the values of a variable in a unit, or in SI units without one.
    /// The name `time` stands for the recorded times, unless a variable has it.
    ///
    /// # Errors
    ///
    /// Fails if it was not recorded, or the unit does not fit.
    pub fn values(&self, name: &str, unit: Option<&str>) -> Outcome<Vec<f64>> {
        if name == "time" && self.index(name).is_err() {
            let (times, own) = (self.0.times()?, super::quantity::parse("s")?);
            let convert = |time| super::quantity::from_si(name, &own, time, unit);
            return Ok(times.into_iter().map(convert).collect::<Result<_, _>>()?);
        }
        let series = self.0.series(name)?;
        let Some(unit) = unit else { return Ok(series.si().to_vec()) };
        let convert =
            |value: &f64| super::quantity::from_si(name, series.unit(), *value, Some(unit));
        Ok(series.si().iter().map(convert).collect::<Result<_, _>>()?)
    }

    /// The nominal frequency in hertz, if the model was compiled with
    /// [`phasor`](super::CompileOptions::phasor).
    #[must_use]
    pub fn phasor_frequency(&self) -> Option<f64> {
        self.0.phasor_frequency()
    }

    /// The peak amplitude of a variable that alternates, such as `load.i`, at
    /// each recorded time, in a unit or in SI units without one.
    ///
    /// # Errors
    ///
    /// Fails if the variable has no recorded amplitude, or the unit does not fit.
    pub fn amplitude(&self, name: &str, unit: Option<&str>) -> Outcome<Vec<f64>> {
        let values = self.0.amplitude(name)?;
        self.in_unit(name, values, unit)
    }

    /// The phase of a variable that alternates, in radians: zero for
    /// `sin(2*pi*f*time)`, and positive for what is ahead of it.
    ///
    /// # Errors
    ///
    /// Fails if the variable has no recorded amplitude.
    pub fn phase(&self, name: &str) -> Outcome<Vec<f64>> {
        Ok(self.0.phase(name)?)
    }

    /// The value at some times of a variable of the model without phasors, in a
    /// unit or in SI units without one. Between recorded moments, amplitudes
    /// are interpolated linearly.
    ///
    /// # Errors
    ///
    /// Fails if the variable was not recorded, a time is outside the results or
    /// the unit does not fit.
    pub fn waveform(&self, name: &str, times: &[f64], unit: Option<&str>) -> Outcome<Vec<f64>> {
        let values = self.0.waveform(name, times)?;
        self.in_unit(name, values, unit)
    }

    /// Converts values of a variable, of which only parts may be recorded.
    fn in_unit(&self, name: &str, values: Vec<f64>, unit: Option<&str>) -> Outcome<Vec<f64>> {
        let Some(unit) = unit else { return Ok(values) };
        let own = self.0.unit_of(name)?;
        let convert = |value| super::quantity::from_si(name, own, value, Some(unit));
        Ok(values.into_iter().map(convert).collect::<Result<_, _>>()?)
    }

    /// The names of the modes that the values of a variable stand for, if it
    /// is the active mode of a chart: value 0 is the first of them.
    ///
    /// # Errors
    ///
    /// Fails if it was not recorded.
    pub fn modes(&self, name: &str) -> Outcome<Option<&[String]>> {
        let column: &Column = &self.0.columns()[self.index(name)?];
        Ok(column.modes.as_deref())
    }

    /// Every change of the mode of a recorded chart, beginning with the modes
    /// at the start.
    #[must_use]
    pub fn mode_changes(&self) -> Vec<ModeChange> {
        self.0.mode_changes()
    }

    /// The rows just before and just after each recorded event.
    #[must_use]
    pub fn events(&self) -> Vec<(usize, usize)> {
        self.0.events()
    }

    /// Writes the results to a file, whose ending chooses the format.
    ///
    /// # Errors
    ///
    /// Fails if the ending is not known or the file cannot be written.
    pub fn save(&self, path: impl AsRef<Path>, units: ExportUnits) -> Outcome<()> {
        let path = path.as_ref();
        let format = Format::of(path)?;
        let file = File::create(path).map_err(|problem| {
            let text = format!("cannot write `{}`: {problem}", path.display());
            Diagnostic::error("unwritable", text)
        })?;
        self.write(file, format, units)
    }

    /// Writes the results in a format. Numbers in CSV have as many digits as
    /// are needed to read back the same value.
    ///
    /// # Errors
    ///
    /// Fails if writing fails, a variable is called `time`, or the format needs
    /// the feature `arrow` and the program was built without it.
    pub fn write(
        &self,
        writer: impl Write + Send,
        format: Format,
        units: ExportUnits,
    ) -> Outcome<()> {
        match format {
            Format::Csv => Ok(self.0.write_csv(writer, units)?),
            #[cfg(feature = "arrow")]
            Format::Parquet => Ok(self.0.write_parquet(writer, units)?),
            #[cfg(feature = "arrow")]
            Format::Arrow => Ok(self.0.write_arrow(writer, units)?),
            #[cfg(not(feature = "arrow"))]
            Format::Parquet | Format::Arrow => {
                let text = "this program was built without Parquet and Arrow";
                Err(Diagnostic::error("not-supported", text).help("write CSV").into())
            }
        }
    }
}
