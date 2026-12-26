//! Studies: many runs with different values.

use std::ffi::c_void;
use std::ptr;
use std::sync::Arc;

use rustscape::analysis::{Progress, Stop};
use rustscape::session::{
    Error, Outcome, Results, Sample, SampleOutcome, Simulation, SweepOptions, sample_failed,
};

use crate::callback::{
    progress, rustscape_progress_function, rustscape_sample_function, sample_function,
};
use crate::design::rustscape_design;
use crate::foreign::{Give, In, Made, Numbers, Out, RecordIn, RecordOut, Texts};
use crate::list::entry;
use crate::object::Opaque;
use crate::results::{Recorded, rustscape_results};
use crate::simulation::{
    Canceller, Lent, Run, rustscape_canceller, rustscape_simulation, with_simulation,
};
use crate::status::{Problem, call, invalid, rustscape_error, rustscape_status};

/// Outputs of all samples of a study with a function. The caller only names their
/// number, which can be a mistake such as -1, and the library makes room for it.
const MOST_OUTPUTS: usize = 100_000_000;

/// How a study is computed. None of this changes its numbers.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_sweep_options {
    /// The size of this struct.
    pub size: usize,
    /// Number of threads, or 0 for one on each processor, the default.
    pub threads: usize,
    /// 1 to keep the results of each run, and not only the values at the end.
    pub keep: i32,
    /// Stops the study from another thread, or null. It must come from
    /// `rustscape_canceller_new`.
    pub canceller: In<rustscape_canceller>,
    /// Is told after each sample how many are finished, or null. It is called by
    /// one thread at a time, which need not be the one that began the study.
    pub progress: rustscape_progress_function,
    /// Is passed to `progress`.
    pub user: *mut c_void,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_sweep_options_init(
    options: RecordOut<rustscape_sweep_options>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_sweep_options {
        size,
        threads: 0,
        keep: 0,
        canceller: In::NONE,
        progress: None,
        user: ptr::null_mut(),
    };
    call(|| options.begin(&defaults, size, "options"))
}

pub fn sweep_options(given: RecordIn<rustscape_sweep_options>) -> Outcome<SweepOptions> {
    let mut options = SweepOptions::default();
    let Some(own) = given.optional("options")? else { return Ok(options) };
    options.threads = own.threads;
    options.keep = own.keep != 0;
    options.stop = match own.canceller.optional()?.as_deref() {
        None => Stop::default(),
        Some(Canceller::Study(stop)) => stop.clone(),
        Some(Canceller::Run(_)) => {
            return Err(invalid("a study needs a canceller from `rustscape_canceller_new`"));
        }
    };
    if let Some(function) = progress(own.progress, own.user) {
        let stop = options.stop.clone();
        let report = move |finished, count| {
            if function(finished, count) != 0 {
                stop.stop();
            }
        };
        options.progress = Some(Arc::new(report) as Progress);
    }
    Ok(options)
}

/// How a sample ended.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_sample_outcome {
    /// It was computed.
    Done = 0,
    /// It failed. The others went on.
    Failed = 1,
    /// The study was cancelled before the sample was finished.
    Cancelled = 2,
}

/// The samples of a study with what was computed.
pub struct rustscape_samples {
    _private: [u8; 0],
}

/// One sample as C programs see it.
#[derive(Debug)]
pub struct Finished {
    outcome: rustscape_sample_outcome,
    values: Vec<f64>,
    outputs: Vec<f64>,
    results: Option<Results>,
    error: Option<Error>,
}

impl Opaque for rustscape_samples {
    type Value = Vec<Finished>;
    const NAME: &'static str = "list of samples";
}

/// Computes a run to the `stop` time for each sample of a design, and keeps the
/// values of some variables at the end.
///
/// The samples are in the order of the design. One that fails does not stop the
/// others. A study that is cancelled is no error either.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_sweep(
    simulation: In<rustscape_simulation>,
    design: In<rustscape_design>,
    outputs: Texts,
    output_count: usize,
    options: RecordIn<rustscape_sweep_options>,
    samples: Made<rustscape_samples>,
) -> rustscape_status {
    call(|| {
        samples.clear("samples")?;
        let (design, options) = (design.get()?, sweep_options(options)?);
        let outputs = outputs.get(output_count, "outputs")?;
        let found = with_simulation(simulation, |run| run.sweep(&design, &outputs, &options))?;
        samples.put(
            found.into_iter().map(|own| finished(own, |end| (end.outputs, end.results))).collect(),
        );
        Ok(())
    })
}

/// A sample for C.
fn finished<T>(own: Sample<T>, parts: impl FnOnce(T) -> (Vec<f64>, Option<Results>)) -> Finished {
    let values = own.values.into_iter().map(|(_, value)| value).collect();
    let (outcome, (outputs, results), error) = match own.outcome {
        SampleOutcome::Done(end) => (rustscape_sample_outcome::Done, parts(end), None),
        SampleOutcome::Failed(error) => {
            (rustscape_sample_outcome::Failed, (Vec::new(), None), Some(error))
        }
        SampleOutcome::Cancelled => (rustscape_sample_outcome::Cancelled, (Vec::new(), None), None),
    };
    Finished { outcome, values, outputs, results, error }
}

/// Calls a function of the program for each sample of a design, with a
/// simulation that has the values of the sample and has not started yet. This is
/// the way to study operating points or linear models.
///
/// The function computes `output_count` numbers, which become the outputs of the
/// sample. It is called from several threads at the same time unless the options
/// say otherwise. If it fails, only its sample does, with the object that it
/// attached to the error. The option `keep` has no effect. All samples together
/// can have a hundred million outputs.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_sweep_with(
    simulation: In<rustscape_simulation>,
    design: In<rustscape_design>,
    compute: rustscape_sample_function,
    user: *mut c_void,
    output_count: usize,
    options: RecordIn<rustscape_sweep_options>,
    samples: Made<rustscape_samples>,
) -> rustscape_status {
    call(|| {
        samples.clear("samples")?;
        let compute = sample_function(compute, user, output_count)?;
        let (design, options) = (design.get()?, sweep_options(options)?);
        if design.len().checked_mul(output_count).is_none_or(|all| all > MOST_OUTPUTS) {
            let text = format!("{output_count} outputs for each sample are too many");
            return Err(invalid(text));
        }
        let work = |run: &mut Simulation| {
            // The program gets the run itself, and leaves one that is not used.
            let other = run.model().simulate(run.options())?;
            let own = Lent::new(Run::new(std::mem::replace(run, other)));
            compute(own.handle()).map_err(|error| sample_failed(error, own.time()))
        };
        let found = with_simulation(simulation, |run| run.sweep_with(&design, &options, work))?;
        samples
            .put(found.into_iter().map(|own| finished(own, |outputs| (outputs, None))).collect());
        Ok(())
    })
}

/// One sample. Set `size` before asking for it. The numbers belong to the list
/// of samples.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_sample {
    /// The size of this struct.
    pub size: usize,
    /// One of `rustscape_sample_outcome`.
    pub outcome: i32,
    /// The values that were tried, in the order of the names of the design.
    pub values: Numbers,
    /// How many there are.
    pub value_count: usize,
    /// The variables at the end in SI units, in the order that was asked for.
    pub outputs: Numbers,
    /// How many there are: 0 if the sample was not computed.
    pub output_count: usize,
}

/// Gives the number of samples.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_samples_count(
    samples: In<rustscape_samples>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(samples.get()?.len(), "count"))
}

/// Gives a sample. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_samples_get(
    samples: In<rustscape_samples>,
    index: usize,
    sample: RecordOut<rustscape_sample>,
) -> rustscape_status {
    call(|| {
        let list = samples.get()?;
        let own = entry(&list, index, "sample")?;
        let parts = rustscape_sample {
            size: 0,
            outcome: own.outcome as i32,
            values: Numbers::of(&own.values),
            value_count: own.values.len(),
            outputs: Numbers::of(&own.outputs),
            output_count: own.outputs.len(),
        };
        sample.put(&parts, "sample")
    })
}

/// Gives the error of a sample that failed, or a null pointer for others.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_samples_error(
    samples: In<rustscape_samples>,
    index: usize,
    error: Made<rustscape_error>,
) -> rustscape_status {
    call(|| {
        error.clear("error")?;
        if let Some(own) = &entry(&samples.get()?, index, "sample")?.error {
            error.put(Arc::new(Problem::from(own.clone())));
        }
        Ok(())
    })
}

/// Gives the results of a sample, or a null pointer if they were not kept.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_samples_results(
    samples: In<rustscape_samples>,
    index: usize,
    results: Made<rustscape_results>,
) -> rustscape_status {
    call(|| {
        results.clear("results")?;
        if let Some(own) = &entry(&samples.get()?, index, "sample")?.results {
            results.put(Recorded::new(own.clone()));
        }
        Ok(())
    })
}

/// Releases a list of samples. Errors and results that were taken from it stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_samples_release(samples: Give<rustscape_samples>) -> rustscape_status {
    call(|| samples.release())
}
