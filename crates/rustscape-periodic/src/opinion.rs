//! The same equations in the other engine, for comparisons.
//!
//! Harmonic balance starts from the operating point of this engine. These functions let
//! Ohmic look for one by itself, and let it compute a frequency response. Both engines
//! then solve the same equations, so a difference is one of methods and not of models.

use std::f64::consts::TAU;
use std::sync::Arc;

use num_complex::Complex64;
use ohmic_base::SimError;
use ohmic_device::{AnalysisSpec, FrequencySweep, SweepScale};
use ohmic_engine::toolkit;
use ohmic_results::{MemorySink, Run, Silent};
use rustscape_analysis::{
    Analysis, Complex, Experiment, Outcome, operating_point, small_signal_point,
};
use rustscape_compile::SymbolKind;
use rustscape_ir::Diagnostic;

use crate::device::circuit;
use crate::form::form;
use crate::prepare::prepare_rest;
use crate::request::Request;

/// One variable at rest in both engines, in SI units.
#[derive(Debug, Clone, PartialEq)]
pub struct Opinion {
    /// The name of the variable.
    pub name: String,
    /// Its value in this engine.
    pub ours: f64,
    /// Its value in Ohmic.
    pub theirs: f64,
}

/// How often the equations may be evaluated for one operating point.
const MOST_EVALUATIONS: u64 = 100_000;

fn gave_up(error: SimError) -> Vec<Diagnostic> {
    match error {
        SimError::Cancelled => failed("no operating point after many attempts"),
        error => failed(error),
    }
}

fn failed(text: impl std::fmt::Display) -> Vec<Diagnostic> {
    vec![Diagnostic::error("no-second-opinion", format!("Ohmic: {text}"))]
}

/// Lets Ohmic find the operating point of a model from `start`, where all variables that
/// are not named begin at zero. Only the sizes of the unknowns come from the operating
/// point of this engine.
///
/// # Errors
///
/// Fails if one of the engines finds no operating point.
pub fn second_opinion(experiment: &Experiment, start: &[(&str, f64)]) -> Outcome<Vec<Opinion>> {
    let model = &experiment.model;
    let point = operating_point(experiment)?;
    let request = Request::one_tone(1.0);
    let prepared = prepare_rest(experiment, &request, &point, None)?;
    let mut form = form(model, &prepared, 1.0, &[], 0.0)?;
    for (rest, symbol) in form.rest.iter_mut().zip(&form.unknowns) {
        let name = model.name(model.symbol_at(*symbol));
        *rest = start.iter().find(|(own, _)| *own == name).map_or(0.0, |(_, value)| *value);
    }
    let form = Arc::new(form);
    let made = circuit(&form, &prepared, request.tolerance, &[], MOST_EVALUATIONS);
    let (mut sink, mut silent) = (MemorySink::default(), Silent);
    let mut run = Run { sink: &mut sink, observer: &mut silent, cancel: &made.budget.cancel };
    let found = toolkit::operating_point(&made.circuit, false, &mut run).map_err(gave_up)?;
    let unknowns: Vec<f64> = (made.places.iter().zip(&form.sizes).zip(&form.rest))
        .map(|((place, size), rest)| rest + size * found.x[place.index()])
        .collect();
    let symbols = form.expand(&unknowns);
    let opinion = |(symbol, theirs): (usize, f64)| {
        let id = model.symbol_at(symbol);
        let info = model.symbol_info(id);
        let counts = info.kind == SymbolKind::Unknown && info.order == 0 && theirs.is_finite();
        counts.then(|| Opinion { name: model.name(id), ours: point.run.value_at(id), theirs })
    };
    Ok(symbols.into_iter().enumerate().filter_map(opinion).collect())
}

/// The response of a variable to an input at some frequencies in hertz, computed by Ohmic
/// around the operating point of this engine.
///
/// # Errors
///
/// Fails if there is no operating point, no such input or variable, or if the equations
/// cannot be solved at a frequency.
pub fn second_response(
    experiment: &Experiment,
    input: &str,
    output: &str,
    frequencies: &[f64],
) -> Outcome<Vec<Complex>> {
    let model = &experiment.model;
    let point = small_signal_point(experiment, Analysis::Frequency)?;
    let request = Request::one_tone(1.0);
    let prepared = prepare_rest(experiment, &request, &point, Some(input))?;
    let mut list = Vec::with_capacity(frequencies.len());
    for frequency in frequencies {
        // The sizes of rates depend on the frequency.
        let form = Arc::new(form(model, &prepared, TAU * frequency, &[], 0.0)?);
        let symbol = point.run.symbol(output).filter(|symbol| *symbol < prepared.symbols);
        let Some(terms) = symbol.and_then(|symbol| form.symbols[symbol].as_ref()) else {
            return Err(failed(format!("there is no variable `{output}`")));
        };
        let mut made = circuit(&form, &prepared, request.tolerance, &[1.0], MOST_EVALUATIONS);
        let sweep = FrequencySweep {
            scale: SweepScale::Linear,
            points: 1,
            start: *frequency,
            stop: *frequency,
        };
        let (mut sink, mut silent) = (MemorySink::default(), Silent);
        let mut run = Run { sink: &mut sink, observer: &mut silent, cancel: &made.budget.cancel };
        ohmic_engine::run(&mut made.circuit, &AnalysisSpec::Ac(sweep), &mut run)
            .map_err(gave_up)?;
        let tables = sink.into_tables();
        let Some(table) = tables.last() else { return Err(failed("no result")) };
        let mut sum = Complex64::ZERO;
        for (k, factor) in &terms.terms {
            let name = format!("v({})", form.names[*k]);
            let signal = ohmic_results::Signal::resolve(&table.info, &name).map_err(failed)?;
            let [re, im] = signal.in_table(table, 0);
            sum += factor * form.sizes[*k] * Complex64::new(re, im);
        }
        list.push(Complex::new(sum.re, sum.im));
    }
    Ok(list)
}
