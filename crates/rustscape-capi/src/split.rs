//! Runs of models in pieces, and places where a model could be split.
//! `docs/large-networks.md` explains both.

use std::ffi::CString;

use rustscape::Diagnostic;
use rustscape::session::{Results, SplitPlaces, SplitReport};

use crate::foreign::{Give, In, Made, Out, OutText, RecordIn, RecordOut, Text};
use crate::list::entry;
use crate::message::{Messages, rustscape_messages};
use crate::model::rustscape_model;
use crate::object::Opaque;
use crate::options::{compile_options, options, rustscape_compile_options, rustscape_options};
use crate::results::{Recorded, rustscape_results};
use crate::status::{c_text, call, rustscape_status};

/// A complete run of a model in pieces.
pub struct rustscape_split {
    _private: [u8; 0],
}

/// A run with its texts for C.
#[derive(Debug)]
pub struct Split {
    results: Results,
    report: SplitReport,
    names: Vec<CString>,
    warnings: Vec<Diagnostic>,
    text: CString,
}

impl Opaque for rustscape_split {
    type Value = Split;
    const NAME: &'static str = "run in pieces";
}

/// Splits a model at the couplers in it and runs it. The options need an `interval`,
/// because each piece has steps of its own, and `threads` is the number of pieces that are
/// computed at the same time.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_run_split(
    model: In<rustscape_model>,
    compiling: RecordIn<rustscape_compile_options>,
    running: RecordIn<rustscape_options>,
    split: Made<rustscape_split>,
) -> rustscape_status {
    call(|| {
        split.clear("split")?;
        let own = model.get()?.model().split(&compile_options(compiling)?)?;
        let mut run = own.simulate(&options(running)?)?;
        run.run()?;
        let report = run.report();
        split.put(Split {
            results: run.results()?,
            names: report.couplers.iter().map(|own| c_text(&own.coupler)).collect(),
            warnings: run.warnings(),
            text: c_text(&report.to_string()),
            report,
        });
        Ok(())
    })
}

/// Gives everything that the pieces recorded, as if the model had run in one piece.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_split_results(
    split: In<rustscape_split>,
    results: Made<rustscape_results>,
) -> rustscape_status {
    call(|| {
        results.clear("results")?;
        results.put(Recorded::new(split.get()?.results.clone()));
        Ok(())
    })
}

/// Gives the number of couplers between pieces.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_split_count(
    split: In<rustscape_split>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(split.get()?.names.len(), "count"))
}

/// The largest error of a coupler during a run. Set `size` before asking for it.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_coupler {
    /// The size of this struct.
    pub size: usize,
    /// The name of the coupler, which belongs to the run.
    pub name: Text,
    /// The largest value of its variables that begin with `gap_`, in SI units.
    pub error: f64,
    /// The largest value of the same kind at its ends.
    pub largest: f64,
}

/// Gives the error of a coupler. They are sorted by name.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_split_get(
    split: In<rustscape_split>,
    index: usize,
    coupler: RecordOut<rustscape_coupler>,
) -> rustscape_status {
    call(|| {
        let own = split.get()?;
        let name = Text::of(entry(&own.names, index, "coupler")?);
        let found = entry(&own.report.couplers, index, "coupler")?;
        let (error, largest) = (found.error, found.largest);
        coupler.put(&rustscape_coupler { size: 0, name, error, largest }, "coupler")
    })
}

/// Gives problems that did not prevent the run, beside those of the model.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_split_warnings(
    split: In<rustscape_split>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&split.get()?.warnings));
        Ok(())
    })
}

/// Gives a text for people about the pieces and the errors, which belongs to the run.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_split_text(
    split: In<rustscape_split>,
    text: OutText,
) -> rustscape_status {
    call(|| text.put(&split.get()?.text, "text"))
}

/// Releases a run in pieces. Results made from it stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_split_release(split: Give<rustscape_split>) -> rustscape_status {
    call(|| split.release())
}

/// Places where a model could be split.
pub struct rustscape_split_places {
    _private: [u8; 0],
}

/// Places with their texts for C.
#[derive(Debug)]
pub struct Places {
    found: SplitPlaces,
    /// The component and the coupler of each.
    names: Vec<(CString, CString)>,
    text: CString,
}

impl Opaque for rustscape_split_places {
    type Value = Places;
    const NAME: &'static str = "list of places";
}

/// Runs a model once in one piece and proposes components that a coupler could replace,
/// with the gain and the error to expect. Splits nothing.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_places_to_split(
    model: In<rustscape_model>,
    compiling: RecordIn<rustscape_compile_options>,
    running: RecordIn<rustscape_options>,
    places: Made<rustscape_split_places>,
) -> rustscape_status {
    call(|| {
        places.clear("places")?;
        let (compiling, running) = (compile_options(compiling)?, options(running)?);
        let found = model.get()?.model().places_to_split(&compiling, &running)?;
        let names = found.places.iter().map(|own| (c_text(&own.component), c_text(&own.coupler)));
        places.put(Places { names: names.collect(), text: c_text(&found.to_string()), found });
        Ok(())
    })
}

/// Gives the number of places.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_split_places_count(
    places: In<rustscape_split_places>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(places.get()?.names.len(), "count"))
}

/// A component that a coupler could replace. Set `size` before asking for it.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_split_place {
    /// The size of this struct.
    pub size: usize,
    /// The name of the component, which belongs to the places.
    pub component: Text,
    /// The coupler that can stand for it, which belongs to the places.
    pub coupler: Text,
    /// 1 if it is one of those that should be replaced together, otherwise 0.
    pub together: i32,
    /// A delay in seconds with which the error should be about one percent.
    pub delay_time: f64,
    /// The error to expect from it, in the SI unit of the flow through the component.
    pub error: f64,
    /// The largest flow through the component during the run.
    pub largest: f64,
    /// How many times faster the run would be with this coupler alone.
    pub gain: f64,
}

/// Gives a place. The best comes first.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_split_places_get(
    places: In<rustscape_split_places>,
    index: usize,
    place: RecordOut<rustscape_split_place>,
) -> rustscape_status {
    call(|| {
        let own = places.get()?;
        let (component, coupler) = entry(&own.names, index, "place")?;
        let found = entry(&own.found.places, index, "place")?;
        let own = rustscape_split_place {
            size: 0,
            component: Text::of(component),
            coupler: Text::of(coupler),
            delay_time: found.delay_time,
            error: found.error,
            largest: found.largest,
            gain: found.gain,
            together: i32::from(own.found.together.contains(&found.component)),
        };
        place.put(&own, "place")
    })
}

/// Gives a text for people, which belongs to the places. If nothing is to be gained, it says
/// why.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_split_places_text(
    places: In<rustscape_split_places>,
    text: OutText,
) -> rustscape_status {
    call(|| text.put(&places.get()?.text, "text"))
}

/// Releases a list of places.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_split_places_release(
    places: Give<rustscape_split_places>,
) -> rustscape_status {
    call(|| places.release())
}
