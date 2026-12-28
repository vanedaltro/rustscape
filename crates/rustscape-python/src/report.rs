//! Reports about a run as plain values.

use pyo3::prelude::*;
use rustscape::Origin;
use rustscape::results::{EnergyAccount, EnergyReport, Summary};
use rustscape::session::{Explanation, Reason};
use rustscape::solver::{EventSource, Method};

use crate::data::make;

pub fn method_name(method: Method) -> String {
    match method {
        Method::Bdf { max_order: 5 } => "bdf".to_owned(),
        Method::Bdf { max_order } => format!("bdf{max_order}"),
        Method::Trapezoidal => "trapezoidal".to_owned(),
        Method::BackwardEuler => "backward-euler".to_owned(),
    }
}

pub fn summary<'py>(py: Python<'py>, own: &Summary) -> PyResult<Bound<'py, PyAny>> {
    let source = |own: &EventSource| {
        let place = match &own.origin {
            Origin::Source { .. } => Some(own.origin.to_string()),
            Origin::Generated { .. } => None,
        };
        make(py, "EventSource", (&own.description, &own.component, place, own.count))
    };
    let sources = own.sources.iter().map(source).collect::<PyResult<Vec<_>>>()?;
    let work = &own.work;
    let fields = (
        &own.model,
        own.time,
        work.steps,
        work.rejected_steps,
        work.newton_iterations,
        work.factorisations,
        work.events,
        work.elapsed.as_secs_f64(),
        sources,
        own.to_string(),
    );
    make(py, "Summary", fields)
}

fn account<'py>(py: Python<'py>, own: &EnergyAccount) -> PyResult<Bound<'py, PyAny>> {
    let fields = (
        &own.component,
        own.absorbed,
        own.supplied,
        own.stored,
        own.dissipated,
        own.unresolved,
        own.exchanged,
        own.lost,
        own.gained,
        own.lowest,
        own.mismatch,
        own.resolved,
    );
    // Conversion ends at twelve values.
    let fields = fields.into_pyobject(py)?;
    let more = (own.heat,).into_pyobject(py)?;
    let fields = fields.as_sequence().concat(more.as_sequence())?.to_tuple()?;
    make(py, "EnergyAccount", fields)
}

pub fn energy<'py>(py: Python<'py>, own: &EnergyReport) -> PyResult<Bound<'py, PyAny>> {
    let accounts = own.accounts.iter().map(|own| account(py, own)).collect::<PyResult<Vec<_>>>()?;
    let left_out: Vec<String> = own.left_out.iter().map(ToString::to_string).collect();
    make(py, "EnergyReport", (&own.model, accounts, left_out))
}

/// A number, or `None` if it is missing.
fn known(value: f64) -> Option<f64> {
    (!value.is_nan()).then_some(value)
}

pub fn explanation<'py>(py: Python<'py>, own: &Explanation) -> PyResult<Bound<'py, PyAny>> {
    let reason = |own: &Reason| {
        let fields = (
            &own.kind,
            &own.name,
            &own.component,
            &own.place,
            known(own.value),
            known(own.time),
            own.count,
            &own.variables,
            own.level,
            &own.file,
            own.line,
            own.column,
        );
        make(py, "Reason", fields)
    };
    let reasons = own.reasons.iter().map(reason).collect::<PyResult<Vec<_>>>()?;
    let fields = (
        &own.question,
        &own.name,
        &own.component,
        &own.unit,
        &own.si_unit,
        &own.determination,
        own.from,
        own.to,
        known(own.before),
        own.after,
        own.remainder,
        own.doubtful,
    );
    // Conversion ends at twelve values.
    let fields = fields.into_pyobject(py)?;
    let more = (own.solved, reasons, &own.text).into_pyobject(py)?;
    let fields = fields.as_sequence().concat(more.as_sequence())?.to_tuple()?;
    make(py, "Explanation", fields)
}
