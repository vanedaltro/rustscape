//! Faults of parts and connections, and studies that compare them.

use std::ffi::CString;
use std::sync::Arc;

use rustscape::results::ExportUnits;
use rustscape::session::{Channel, Fault, FaultCase, FaultChange, FaultStudy, FaultTable};
use rustscape::session::{Outcome, Results, SampleOutcome};

use crate::foreign::{
    Give, In, Made, Numbers, Out, OutText, RecordIn, RecordOut, Text, Texts, Use,
};
use crate::list::{channels, entry, rustscape_channels};
use crate::model::{Built, rustscape_model};
use crate::object::Opaque;
use crate::options::{compile_options, options, rustscape_compile_options, rustscape_options};
use crate::project::rustscape_project;
use crate::results::{Recorded, rustscape_results, units};
use crate::simulation::{rustscape_simulation, with_simulation};
use crate::status::{Problem, c_text, call, rustscape_error, rustscape_status};
use crate::sweep::{rustscape_sample_outcome, rustscape_sweep_options, sweep_options};

/// Builds a component as `rustscape_project_model` does, with faults that can
/// happen during a run.
///
/// Each of the `fault_count` texts is one fault, such as
/// `lamp.burnt(from = 2 ms)`, `open(coil.p)` for a wire, or
/// `touch(a.p, b.n, from = call)`. `docs/faults.md` describes them.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_model_with_faults(
    project: In<rustscape_project>,
    component: Text,
    names: Texts,
    values: Texts,
    count: usize,
    faults: Texts,
    fault_count: usize,
    model: Made<rustscape_model>,
) -> rustscape_status {
    call(|| {
        model.clear("model")?;
        let names = names.get(count, "names")?;
        let overrides: Vec<_> = names.into_iter().zip(values.get(count, "values")?).collect();
        let (component, faults) =
            (component.optional("component")?, faults.get(fault_count, "faults")?);
        let own = project.get()?;
        model.put(Built::new(own.read().model_with_faults(component, &overrides, &faults)?));
        Ok(())
    })
}

/// The faults that the parts of a model state.
pub struct rustscape_faults {
    _private: [u8; 0],
}

/// A fault with its texts for C.
#[derive(Debug)]
pub struct Stated {
    name: CString,
    description: CString,
    grows: bool,
    parameters: Vec<[CString; 3]>,
}

impl Opaque for rustscape_faults {
    type Value = Vec<Stated>;
    const NAME: &'static str = "list of faults";
}

impl From<Fault> for Stated {
    fn from(own: Fault) -> Self {
        let texts = |(name, value, text): &(String, String, String)| {
            [c_text(name), c_text(value), c_text(text)]
        };
        Self {
            name: c_text(&own.name),
            description: c_text(&own.description),
            grows: own.grows,
            parameters: own.parameters.iter().map(texts).collect(),
        }
    }
}

/// A fault that a part states. Set `size` before asking for it. The texts belong
/// to the list.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_fault {
    /// The size of this struct.
    pub size: usize,
    /// Its name with that of its part, such as `lamp.burnt`.
    pub name: Text,
    /// What it does. Empty if the model does not say so.
    pub description: Text,
    /// 1 if it can grow slowly, otherwise 0.
    pub grows: i32,
    /// Has no meaning yet, and is 0.
    pub reserved: i32,
    /// How many parameters it has itself, besides those of every fault.
    pub parameter_count: usize,
}

/// Gives the faults that the parts of a model state. Any wire can open and any
/// two nodes can touch besides.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_faults(
    model: In<rustscape_model>,
    faults: Made<rustscape_faults>,
) -> rustscape_status {
    call(|| {
        faults.clear("faults")?;
        let stated = model.get()?.model().stated_faults();
        faults.put(stated.into_iter().map(Stated::from).collect());
        Ok(())
    })
}

/// Gives the number of faults.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_faults_count(
    faults: In<rustscape_faults>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(faults.get()?.len(), "count"))
}

/// Gives a fault. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_faults_get(
    faults: In<rustscape_faults>,
    index: usize,
    fault: RecordOut<rustscape_fault>,
) -> rustscape_status {
    call(|| {
        let list = faults.get()?;
        let own = entry(&list, index, "fault")?;
        let parts = rustscape_fault {
            size: 0,
            name: Text::of(&own.name),
            description: Text::of(&own.description),
            grows: i32::from(own.grows),
            reserved: 0,
            parameter_count: own.parameters.len(),
        };
        fault.put(&parts, "fault")
    })
}

/// Gives a parameter of a fault: its name, the value that it has if none is
/// chosen, and what it means. The texts belong to the list.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_faults_parameter(
    faults: In<rustscape_faults>,
    index: usize,
    parameter: usize,
    name: OutText,
    value: OutText,
    description: OutText,
) -> rustscape_status {
    call(|| {
        let list = faults.get()?;
        let own = entry(&entry(&list, index, "fault")?.parameters, parameter, "parameter")?;
        name.put(&own[0], "name")?;
        value.put(&own[1], "value")?;
        description.put(&own[2], "description")
    })
}

/// Releases a list of faults.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_faults_release(faults: Give<rustscape_faults>) -> rustscape_status {
    call(|| faults.release())
}

/// Lets a fault begin at the present time that was chosen with `from = call`.
/// Its name is without values, such as `lamp.burnt`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_start_fault(
    simulation: Use<rustscape_simulation>,
    fault: Text,
) -> rustscape_status {
    call(|| {
        let fault = fault.get("fault")?;
        with_simulation(simulation, |run| run.start_fault(fault))
    })
}

/// Ends a fault that was chosen with `from = call`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_end_fault(
    simulation: Use<rustscape_simulation>,
    fault: Text,
) -> rustscape_status {
    call(|| {
        let fault = fault.get("fault")?;
        with_simulation(simulation, |run| run.end_fault(fault))
    })
}

/// When faults began and ended.
pub struct rustscape_fault_changes {
    _private: [u8; 0],
}

/// A begin or an end with its name for C.
#[derive(Debug)]
pub struct Happened {
    fault: CString,
    time: f64,
    began: bool,
}

impl Opaque for rustscape_fault_changes {
    type Value = Vec<Happened>;
    const NAME: &'static str = "list of changes of faults";
}

fn happened(list: &[FaultChange]) -> Vec<Happened> {
    let convert = |own: &FaultChange| Happened {
        fault: c_text(&own.fault),
        time: own.time,
        began: own.began,
    };
    list.iter().map(convert).collect()
}

/// The begin or the end of a fault. Set `size` before asking for it. The name
/// belongs to the list.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_fault_change {
    /// The size of this struct.
    pub size: usize,
    /// The name of the fault, such as `open(coil.p)`.
    pub fault: Text,
    /// The time in seconds.
    pub time: f64,
    /// 1 if it began, 0 if it ended.
    pub began: i32,
    /// Has no meaning yet, and is 0.
    pub reserved: i32,
}

/// Gives when faults began and ended until now, in the order of the times. For a
/// condition, it is the time when it became true.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_fault_changes(
    simulation: In<rustscape_simulation>,
    changes: Made<rustscape_fault_changes>,
) -> rustscape_status {
    call(|| {
        changes.clear("changes")?;
        changes.put(happened(&with_simulation(simulation, |run| Ok(run.fault_changes()))?));
        Ok(())
    })
}

/// Gives the number of changes.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_changes_count(
    changes: In<rustscape_fault_changes>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(changes.get()?.len(), "count"))
}

/// Gives a change. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_changes_get(
    changes: In<rustscape_fault_changes>,
    index: usize,
    change: RecordOut<rustscape_fault_change>,
) -> rustscape_status {
    call(|| {
        let list = changes.get()?;
        let own = entry(&list, index, "change of a fault")?;
        let parts = rustscape_fault_change {
            size: 0,
            fault: Text::of(&own.fault),
            time: own.time,
            began: i32::from(own.began),
            reserved: 0,
        };
        change.put(&parts, "change")
    })
}

/// Releases a list of changes.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_changes_release(
    changes: Give<rustscape_fault_changes>,
) -> rustscape_status {
    call(|| changes.release())
}

/// What a study of faults computes.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_fault_study {
    /// The size of this struct.
    pub size: usize,
    /// The component, or null if there is only one.
    pub component: Text,
    /// Parameters and start values that all runs change.
    pub names: Texts,
    /// Their values, such as `4.7 kOhm`.
    pub values: Texts,
    /// How many there are.
    pub value_count: usize,
    /// One text for each run besides the healthy one, such as
    /// `lamp.burnt(from = 2 ms)`. With ` + ` between them, several faults act
    /// together. Without any, each fault that the parts state has a run.
    pub cases: Texts,
    /// How many there are.
    pub case_count: usize,
    /// What the table shows of each run: values at the end, such as `motor.i`, or
    /// the largest or smallest during the run, such as `max(motor.i)`. Without
    /// any, the outputs of the model.
    pub outputs: Texts,
    /// How many there are.
    pub output_count: usize,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_study_init(
    study: RecordOut<rustscape_fault_study>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_fault_study {
        size,
        component: Text::NONE,
        names: Texts::NONE,
        values: Texts::NONE,
        value_count: 0,
        cases: Texts::NONE,
        case_count: 0,
        outputs: Texts::NONE,
        output_count: 0,
    };
    call(|| study.begin(&defaults, size, "study"))
}

/// The runs of a study of faults.
pub struct rustscape_fault_table {
    _private: [u8; 0],
}

/// A table with its texts for C.
#[derive(Debug)]
pub struct Compared {
    outputs: Vec<Channel>,
    cases: Vec<Case>,
    /// In declared and in SI units: CSV, JSON and text.
    written: [[CString; 3]; 2],
}

/// A run with its faults as a text for C.
#[derive(Debug)]
struct Case {
    faults: CString,
    began: f64,
    ended: f64,
    own: FaultCase,
}

impl Opaque for rustscape_fault_table {
    type Value = Compared;
    const NAME: &'static str = "table of faults";
}

impl Compared {
    fn new(table: FaultTable) -> Self {
        let write = |units| {
            [table.to_csv(units), table.to_json(units), table.to_text(units)]
                .map(|text| c_text(&text))
        };
        let written = [ExportUnits::Declared, ExportUnits::Si].map(write);
        let convert = |own: FaultCase| Case {
            faults: c_text(&own.faults),
            began: own.began().unwrap_or(f64::NAN),
            ended: own.ended().unwrap_or(f64::NAN),
            own,
        };
        Self {
            outputs: table.outputs,
            cases: table.cases.into_iter().map(convert).collect(),
            written,
        }
    }

    fn case(&self, index: usize) -> Outcome<&Case> {
        entry(&self.cases, index, "run")
    }
}

/// Compares a model without faults with runs that have some.
///
/// The runs use all processors unless `sweep` says otherwise, and the table has
/// the same order and numbers in any case. A run that fails has its error in the
/// table, and the others go on. Mistakes in the names of faults and outputs fail
/// the function. Each of the three kinds of options can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_project_fault_study(
    project: In<rustscape_project>,
    study: RecordIn<rustscape_fault_study>,
    compile: RecordIn<rustscape_compile_options>,
    run: RecordIn<rustscape_options>,
    sweep: RecordIn<rustscape_sweep_options>,
    table: Made<rustscape_fault_table>,
) -> rustscape_status {
    call(|| {
        table.clear("table")?;
        let own = study.get("study")?;
        let list = |texts: &Texts, count, what| -> Outcome<Vec<String>> {
            Ok(texts.get(count, what)?.into_iter().map(str::to_owned).collect())
        };
        let names = list(&own.names, own.value_count, "names")?;
        let values = list(&own.values, own.value_count, "values")?;
        let study = FaultStudy {
            component: own.component.optional("component")?.map(str::to_owned),
            overrides: names.into_iter().zip(values).collect(),
            cases: list(&own.cases, own.case_count, "cases")?,
            outputs: list(&own.outputs, own.output_count, "outputs")?,
            compile: compile_options(compile)?,
            run: options(run)?,
            sweep: sweep_options(sweep)?,
        };
        // The function for progress may use the project.
        let project = project.get()?.read().clone();
        let found = project.fault_study(&study)?;
        table.put(Compared::new(found));
        Ok(())
    })
}

/// Gives what the table shows of each run, with units.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_table_outputs(
    table: In<rustscape_fault_table>,
    outputs: Made<rustscape_channels>,
) -> rustscape_status {
    call(|| {
        outputs.clear("outputs")?;
        outputs.put(channels(&table.get()?.outputs));
        Ok(())
    })
}

/// A run of a study of faults. Set `size` before asking for it. The text and the
/// numbers belong to the table.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_fault_case {
    /// The size of this struct.
    pub size: usize,
    /// The faults as they were given. Empty for the first run, which has none.
    pub faults: Text,
    /// When a fault first began, in seconds, or NaN if none did.
    pub began: f64,
    /// When the last fault ended, or NaN if one was active at the end.
    pub ended: f64,
    /// The outputs in SI units, in their order.
    pub values: Numbers,
    /// How many there are: 0 if the run did not come to its end.
    pub value_count: usize,
    /// One of `rustscape_sample_outcome`.
    pub outcome: i32,
    /// Has no meaning yet, and is 0.
    pub reserved: i32,
}

/// Gives the number of runs with the healthy one.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_table_count(
    table: In<rustscape_fault_table>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(table.get()?.cases.len(), "count"))
}

/// Gives a run. The one with the index 0 has no fault.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_table_get(
    table: In<rustscape_fault_table>,
    index: usize,
    run: RecordOut<rustscape_fault_case>,
) -> rustscape_status {
    call(|| {
        let own = table.get()?;
        let case = own.case(index)?;
        let values = case.own.values().unwrap_or_default();
        let outcome = match case.own.outcome {
            SampleOutcome::Done(_) => rustscape_sample_outcome::Done,
            SampleOutcome::Failed(_) => rustscape_sample_outcome::Failed,
            SampleOutcome::Cancelled => rustscape_sample_outcome::Cancelled,
        };
        let parts = rustscape_fault_case {
            size: 0,
            faults: Text::of(&case.faults),
            began: case.began,
            ended: case.ended,
            values: Numbers::of(values),
            value_count: values.len(),
            outcome: outcome as i32,
            reserved: 0,
        };
        run.put(&parts, "run")
    })
}

/// Gives when the faults of a run began and ended.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_table_changes(
    table: In<rustscape_fault_table>,
    index: usize,
    changes: Made<rustscape_fault_changes>,
) -> rustscape_status {
    call(|| {
        changes.clear("changes")?;
        changes.put(happened(&table.get()?.case(index)?.own.changes));
        Ok(())
    })
}

/// Gives the error of a run that failed, or a null pointer for others.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_table_error(
    table: In<rustscape_fault_table>,
    index: usize,
    error: Made<rustscape_error>,
) -> rustscape_status {
    call(|| {
        error.clear("error")?;
        if let Some(own) = table.get()?.case(index)?.own.error() {
            error.put(Arc::new(Problem::from(own.clone())));
        }
        Ok(())
    })
}

/// Gives the results of a run, or a null pointer if they were not kept.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_table_results(
    table: In<rustscape_fault_table>,
    index: usize,
    results: Made<rustscape_results>,
) -> rustscape_status {
    call(|| {
        results.clear("results")?;
        let own = table.get()?;
        let kept: Option<&Results> = own.case(index)?.own.results.as_ref();
        if let Some(own) = kept {
            results.put(Recorded::new(own.clone()));
        }
        Ok(())
    })
}

/// Gives the table as a text for a file in CSV, which belongs to the table.
/// `units` is one of `rustscape_units`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_table_csv(
    table: In<rustscape_fault_table>,
    units: i32,
    text: OutText,
) -> rustscape_status {
    written(table, units, 0, &text)
}

/// Gives the table as a text for a file in JSON, like
/// `rustscape_fault_table_csv`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_table_json(
    table: In<rustscape_fault_table>,
    units: i32,
    text: OutText,
) -> rustscape_status {
    written(table, units, 1, &text)
}

/// Gives the table as a text for people, with short numbers, like
/// `rustscape_fault_table_csv`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_table_text(
    table: In<rustscape_fault_table>,
    units: i32,
    text: OutText,
) -> rustscape_status {
    written(table, units, 2, &text)
}

fn written(
    table: In<rustscape_fault_table>,
    units: i32,
    format: usize,
    text: &OutText,
) -> rustscape_status {
    call(|| {
        let column = usize::from(self::units(units)? == ExportUnits::Si);
        text.put(&table.get()?.written[column][format], "text")
    })
}

/// Releases a table of faults. Errors and results that were taken from it stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_fault_table_release(
    table: Give<rustscape_fault_table>,
) -> rustscape_status {
    call(|| table.release())
}
