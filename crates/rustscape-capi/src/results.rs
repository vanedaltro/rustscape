//! Results.
//!
//! Results never change, and any number of threads can read them. A column is a
//! plain list of numbers in SI units, one for each recorded moment. It is not a
//! copy: it stays valid until the results are released, whatever happens to
//! the simulation.

use std::ffi::CString;
use std::sync::OnceLock;

use rustscape::results::ExportUnits;
use rustscape::session::{Outcome, Results};

use crate::foreign::{Buffer, Give, In, Made, Numbers, Out, OutNumbers, OutText, RecordOut, Text};
use crate::list::{channels, entry, rustscape_channels, rustscape_names, texts};
use crate::object::Opaque;
use crate::status::{c_text, call, invalid, rustscape_status};

/// The recorded values of a run.
pub struct rustscape_results {
    _private: [u8; 0],
}

#[derive(Debug)]
struct Change {
    time: f64,
    chart: CString,
    from: Option<CString>,
    to: CString,
}

/// Results, with texts for C that are made when they are first needed.
#[derive(Debug)]
pub struct Recorded {
    pub results: Results,
    model: CString,
    events: OnceLock<Vec<(usize, usize)>>,
    changes: OnceLock<Vec<Change>>,
}

impl Recorded {
    pub fn new(results: Results) -> Self {
        let model = c_text(results.model());
        Self { results, model, events: OnceLock::new(), changes: OnceLock::new() }
    }

    fn events(&self) -> &[(usize, usize)] {
        self.events.get_or_init(|| self.results.events())
    }

    fn changes(&self) -> &[Change] {
        self.changes.get_or_init(|| {
            let changes = self.results.mode_changes().into_iter();
            let convert = |own: rustscape::solver::ModeChange| Change {
                time: own.time,
                chart: c_text(&own.chart),
                from: own.from.as_deref().map(c_text),
                to: c_text(&own.to),
            };
            changes.map(convert).collect()
        })
    }
}

impl Opaque for rustscape_results {
    type Value = Recorded;
    const NAME: &'static str = "list of results";
}

/// Gives the name of the model, which belongs to the results.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_model(
    results: In<rustscape_results>,
    name: OutText,
) -> rustscape_status {
    call(|| name.put(&results.get()?.model, "name"))
}

/// Gives the number of recorded moments, which is the length of every column.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_count(
    results: In<rustscape_results>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(results.get()?.results.len(), "count"))
}

/// Gives the recorded variables in the order of the columns.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_columns(
    results: In<rustscape_results>,
    columns: Made<rustscape_channels>,
) -> rustscape_status {
    call(|| {
        columns.clear("columns")?;
        columns.put(channels(&results.get()?.results.columns()));
        Ok(())
    })
}

/// Gives the recorded times in seconds, without a copy. At an event the same
/// time occurs twice or more: first with the values before the event and last
/// with those after it.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_times(
    results: In<rustscape_results>,
    values: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| values.put(results.get()?.results.times()?, &count, "values"))
}

/// Gives the values of a variable in SI units, without a copy.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_column(
    results: In<rustscape_results>,
    name: Text,
    values: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| values.put(results.get()?.results.column(name.get("name")?)?, &count, "values"))
}

/// Gives the values of the column with an index, like
/// `rustscape_results_column`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_column_at(
    results: In<rustscape_results>,
    index: usize,
    values: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| values.put(results.get()?.results.column_at(index)?, &count, "values"))
}

/// Copies the values of a variable in a unit, or in SI units if it is null.
///
/// `values` has room for `capacity` numbers, and `count` gets the number of
/// values. If `values` is null, only `count` is written. This also works for
/// results that are partly in a file.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_values(
    results: In<rustscape_results>,
    name: Text,
    unit: Text,
    values: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| {
        let own = results.get()?.results.values(name.get("name")?, unit.optional("unit")?)?;
        values.fill(capacity, &count, &own)
    })
}

/// Gives the nominal frequency in hertz of a model that was compiled with
/// `phasor`, or 0 for one that was not.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_phasor_frequency(
    results: In<rustscape_results>,
    frequency: Out<f64>,
) -> rustscape_status {
    call(|| {
        let own = results.get()?.results.phasor_frequency();
        frequency.put(own.unwrap_or(0.0), "frequency")
    })
}

/// Computes the peak amplitude of a variable that alternates, such as `load.i`,
/// at each recorded time, in a unit, or in SI units if it is null.
///
/// `values`, `capacity` and `count` are those of `rustscape_results_values`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_amplitude(
    results: In<rustscape_results>,
    name: Text,
    unit: Text,
    values: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| {
        let own = results.get()?.results.amplitude(name.get("name")?, unit.optional("unit")?)?;
        values.fill(capacity, &count, &own)
    })
}

/// Computes the phase of a variable that alternates in radians: zero for
/// `sin(2*pi*f*time)`, and positive for what is ahead of it.
///
/// `values`, `capacity` and `count` are those of `rustscape_results_values`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_phase(
    results: In<rustscape_results>,
    name: Text,
    values: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| {
        let own = results.get()?.results.phase(name.get("name")?)?;
        values.fill(capacity, &count, &own)
    })
}

/// Computes a variable of the model without phasors at `count` times in
/// seconds, in a unit, or in SI units if it is null. `values` has room for as
/// many numbers. Between recorded moments, amplitudes are interpolated
/// linearly.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_waveform(
    results: In<rustscape_results>,
    name: Text,
    unit: Text,
    times: Numbers,
    count: usize,
    values: Buffer,
) -> rustscape_status {
    call(|| {
        if count > 0 {
            values.check("values")?;
        }
        let (name, unit) = (name.get("name")?, unit.optional("unit")?);
        let times = times.get(count, "times")?;
        values.offer(&results.get()?.results.waveform(name, times, unit)?);
        Ok(())
    })
}

/// Gives the names of the modes that the values of a variable stand for, if it
/// is the active mode of a chart: the value 0 is the first of them. For other
/// variables it gives a null pointer.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_modes(
    results: In<rustscape_results>,
    name: Text,
    modes: Made<rustscape_names>,
) -> rustscape_status {
    call(|| {
        modes.clear("modes")?;
        if let Some(own) = results.get()?.results.modes(name.get("name")?)? {
            modes.put(texts(own));
        }
        Ok(())
    })
}

/// A change of the mode of a chart. Set `size` before asking for it. The texts
/// belong to the results.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_mode_change {
    /// The size of this struct.
    pub size: usize,
    /// The time in seconds.
    pub time: f64,
    /// The name of the chart.
    pub chart: Text,
    /// The mode that was left, or null at the start.
    pub from: Text,
    /// The mode that became active.
    pub to: Text,
}

/// Gives the number of changes of modes, including those at the start.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_mode_change_count(
    results: In<rustscape_results>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(results.get()?.changes().len(), "count"))
}

/// Gives a change of a mode. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_mode_change(
    results: In<rustscape_results>,
    index: usize,
    change: RecordOut<rustscape_mode_change>,
) -> rustscape_status {
    call(|| {
        let list = results.get()?;
        let own = entry(list.changes(), index, "change of a mode")?;
        let parts = rustscape_mode_change {
            size: 0,
            time: own.time,
            chart: Text::of(&own.chart),
            from: Text::of_optional(own.from.as_ref()),
            to: Text::of(&own.to),
        };
        change.put(&parts, "change")
    })
}

/// Gives the number of recorded events.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_event_count(
    results: In<rustscape_results>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(results.get()?.events().len(), "count"))
}

/// Gives the rows just before and just after an event, as positions in the
/// columns.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_event(
    results: In<rustscape_results>,
    index: usize,
    before: Out<usize>,
    after: Out<usize>,
) -> rustscape_status {
    call(|| {
        let list = results.get()?;
        let rows = entry(list.events(), index, "event")?;
        before.put(rows.0, "before")?;
        after.put(rows.1, "after")
    })
}

/// Units in files.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_units {
    /// The unit that each variable was declared with.
    Declared = 0,
    /// SI units.
    Si = 1,
}

/// Writes the results to a file. Its ending chooses the format: `.csv`,
/// `.parquet` or `.arrow`. `units` is one of `rustscape_units`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_save(
    results: In<rustscape_results>,
    path: Text,
    units: i32,
) -> rustscape_status {
    call(|| {
        let units = self::units(units)?;
        results.get()?.results.save(path.get("path")?, units)
    })
}

/// Reads one of `rustscape_units`.
pub fn units(units: i32) -> Outcome<ExportUnits> {
    const DECLARED: i32 = rustscape_units::Declared as i32;
    const SI: i32 = rustscape_units::Si as i32;
    match units {
        DECLARED => Ok(ExportUnits::Declared),
        SI => Ok(ExportUnits::Si),
        _ => Err(invalid(format!("{units} is not one of `rustscape_units`"))),
    }
}

/// Releases results. Columns that were taken from them are not valid any more.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_results_release(results: Give<rustscape_results>) -> rustscape_status {
    call(|| results.release())
}
