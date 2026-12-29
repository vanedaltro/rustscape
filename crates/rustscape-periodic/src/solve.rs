//! From a model to its periodic steady state.

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::Arc;

use num_complex::Complex64;
use ohmic_base::{Lack, SimError, SimWarning, Unknown};
use ohmic_device::{BalanceRequest, Probe, Tone};
use ohmic_results::{MemorySink, Observer, Run};
use ohmic_rf::balance::{self, Balanced};
use ohmic_rf::{Grid, Product};
use rustscape_analysis::{Experiment, Outcome, operating_point};
use rustscape_compile::{CompiledModel, Subject};
use rustscape_ir::{Action, Diagnostic, ExprId, Level, Op, Stop};

use crate::device::{Made, circuit};
use crate::form::{Combination, Form, form, symbols_in, terms};
use crate::prepare::{Prepared, SAME_FREQUENCY, Values, prepare, refused};
use crate::pulses::only_at_ends;
use crate::request::{Drive, Request};
use crate::state::{Accuracy, PeriodicState, Share};

/// The error that is always allowed when the solution is put into the equations, and
/// the same as a multiple of the tolerance that was asked for.
const ALLOWED: f64 = 1e-6;
const ALLOWED_TOLERANCES: f64 = 1e3;
/// How many attempts with all their iterations the solver may use up. It also tries
/// weaker sources and follows an oscillation over time, which counts.
const ATTEMPTS: u64 = 200;
/// How far voltages swing, in volts, for the sizes of a second attempt.
const SWING: f64 = 0.5;
/// What is left in the highest harmonics that deserves a warning.
const MUCH_LEFT: f64 = 0.01;
/// A swing below this many units of the solver is nothing but rounding.
const STILL: f64 = 1e-9;

/// Collects what the solver warns of.
#[derive(Default)]
struct Notes(Vec<SimWarning>);

impl Observer for Notes {
    fn warning(&mut self, warning: &SimWarning) {
        self.0.push(warning.clone());
    }
}

/// Finds the periodic steady state of a model by harmonic balance.
///
/// The operating point comes from this engine, and so do the units and sizes of all
/// unknowns. The solver is that of Ohmic. What it finds is put into the equations of
/// the model once more before it is returned.
///
/// # Errors
///
/// Fails with the code `no-periodic-form` and the name of the part if the model has
/// something that the method cannot take, such as events that change equations, delays,
/// or a source that does not repeat with the given tones. Fails with the code
/// `no-periodic-state` if none was found: this does not mean that there is none.
pub fn periodic_state(experiment: &Experiment, request: &Request) -> Outcome<PeriodicState> {
    request.check().map_err(|error| vec![error])?;
    if experiment.prepare.is_some() {
        let text = "the model runs together with a part that is not in its equations, such as a \
                    digital circuit or another program";
        return Err(vec![refused(text).help("use a run over time")]);
    }
    let model = &experiment.model;
    let point = operating_point(experiment)?;
    let prepared = prepare(experiment, request, &point)?;
    let observed = observed(&point.run, &prepared, request).map_err(|error| vec![error])?;
    let omega = TAU * request.tones[0].frequency;
    let form = |swing| form(model, &prepared, omega, observed.as_slice(), swing).map(Arc::new);
    let points = Grid::new(
        &request.tones.iter().map(tone).collect::<Vec<_>>(),
        request.order,
        request.points,
        0.0,
    )
    // Whatever is wrong with the frequencies shows here already.
    .map_err(|error| vec![Diagnostic::error("invalid-setting", error.to_string())])?
    .len();
    let most = ATTEMPTS * points as u64 * u64::from(request.iterations.max(1));
    let attempt = |form| Attempt::new(form, &prepared, request, observed, most);
    let state = |swing| {
        let own = attempt(form(swing)?).map_err(|symbol| vec![explain_unseen(model, symbol)])?;
        let found = own.solve().map_err(|error| Failure::of(&error, request))?;
        conclude(experiment, &prepared, request, &own, &found)
    };
    match state(0.0) {
        // A junction that is shut at the operating point carries much more current when it
        // opens, and beside a size for the first the second is nothing but rounding.
        Err(Failure { errors, is_lost: true }) => state(SWING).map_err(|_| errors),
        Err(Failure { errors, .. }) => Err(errors),
        Ok(state) => Ok(state),
    }
}

/// Why an attempt has no result, and whether other sizes of the unknowns may help.
struct Failure {
    errors: Vec<Diagnostic>,
    is_lost: bool,
}

impl Failure {
    fn of(error: &SimError, request: &Request) -> Self {
        let is_lost = matches!(
            error,
            SimError::NoConvergence { .. } | SimError::Singular { .. } | SimError::Cancelled
        );
        Self { errors: vec![explain(error, request)], is_lost }
    }
}

impl From<Vec<Diagnostic>> for Failure {
    fn from(errors: Vec<Diagnostic>) -> Self {
        Self { errors, is_lost: false }
    }
}

/// Checks what the solver found against the equations of the model.
fn conclude(
    experiment: &Experiment,
    prepared: &Prepared,
    request: &Request,
    attempt: &Attempt,
    (found, notes): &(Balanced, Notes),
) -> Result<PeriodicState, Failure> {
    let model = &experiment.model;
    let Attempt { form, made, balance } = attempt;
    let solution = Solution::new(model, prepared, form, &made.places, found);
    let mut tones = balance.tones.clone();
    if balance.oscillator.is_some() {
        tones[0].frequency = solution.fundamental();
    }
    let start = tones.iter().map(|tone| 1.0 / tone.frequency).fold(0.0, f64::max);
    let grid = Grid::new(&tones, request.order, request.points, start);
    let grid = grid.map_err(|error| Failure::of(&error, request))?;
    let values = solution.values(&grid);
    check_waves(prepared, &solution, &grid)?;
    let residual = check_equations(model, prepared, form, &grid, &values, request.tolerance);
    let residual = residual.map_err(|errors| Failure { errors, is_lost: true })?;
    let mut warnings = check_conditions(model, prepared, &values)?;
    warnings.extend(notes.0.iter().filter_map(warning));
    if prepared.unchecked > 0 {
        let text = format!(
            "{} conditions of the model were not checked, because they depend on events",
            prepared.unchecked
        );
        warnings.push(Diagnostic::warning("unchecked-condition", text));
    }
    let stops = model.runtime().events.iter();
    let stops = stops.filter(|own| {
        let mut said = own.messages.iter();
        let is_last = own.stop == Some(Stop::Finish)
            || said.any(|own| own.stop == Some(Stop::Finish) || own.level == Level::Fatal);
        is_last && !only_at_ends(&own.trigger)
    });
    warnings.extend(stops.map(|own| {
        let text = "the model can end a run over time, which this state does not know of";
        Diagnostic::warning("unchecked-condition", text).at(&own.origin, "it ends here")
    }));
    let highest = solution.highest(form, request);
    if highest.value > MUCH_LEFT {
        let text = format!(
            "the highest harmonics of `{}` still have {:.1} % of its amplitude",
            highest.variable,
            100.0 * highest.value
        );
        warnings.push(Diagnostic::warning("few-harmonics", text).help("ask for more harmonics"));
    }
    let share =
        |own: &ohmic_rf::balance::Share| Share { value: own.value, variable: own.unknown.clone() };
    let accuracy = Accuracy {
        omitted: found.accuracy.as_ref().map(|own| share(&own.omitted)),
        truncation: found.accuracy.as_ref().map(|own| share(&own.truncation)),
        aliasing: found.accuracy.as_ref().map(|own| share(&own.aliasing)),
        highest,
        residual,
    };
    let begins = prepared.settled.max(0.0);
    let drives = request.drives.clone();
    Ok(PeriodicState::new(Arc::clone(model), solution, tones, begins, drives, accuracy, warnings))
}

/// The equations with one choice of sizes.
struct Attempt {
    form: Arc<Form>,
    made: Made,
    balance: BalanceRequest,
}

impl Attempt {
    /// Fails with the symbol that shall show an oscillation if it is not in the equations.
    fn new(
        form: Arc<Form>,
        prepared: &Prepared,
        request: &Request,
        observed: Option<usize>,
        most: u64,
    ) -> Result<Self, usize> {
        let made = circuit(&form, prepared, request.tolerance, &[], most);
        let place = |symbol: usize| {
            let k = form.unknowns.iter().position(|own| *own == symbol);
            k.map(|k| Probe::Voltage([made.places[k], Unknown::GROUND])).ok_or(symbol)
        };
        let balance = BalanceRequest {
            tones: request.tones.iter().map(tone).collect(),
            order: request.order,
            points: request.points,
            iterations: request.iterations,
            oscillator: observed.map(place).transpose()?,
        };
        Ok(Self { form, made, balance })
    }

    fn solve(&self) -> Result<(Balanced, Notes), SimError> {
        let (mut sink, mut notes) = (MemorySink::default(), Notes::default());
        let cancel = &self.made.budget.cancel;
        let mut run = Run { sink: &mut sink, observer: &mut notes, cancel };
        let mut found = balance::solve(&self.made.circuit, &self.balance, &mut run)?;
        if let Some(probe) = self.balance.oscillator {
            found.spectrum.align(probe);
        }
        Ok((found, notes))
    }
}

fn explain_unseen(model: &CompiledModel, symbol: usize) -> Diagnostic {
    refused(format!(
        "`{}` is not in the equations, so it cannot show the oscillation",
        model.name(model.symbol_at(symbol))
    ))
}

fn tone(tone: &crate::Tone) -> Tone {
    Tone { frequency: tone.frequency, harmonics: tone.harmonics }
}

/// The symbol that shows an oscillation.
fn observed(
    run: &rustscape_solve::Simulator,
    prepared: &Prepared,
    request: &Request,
) -> Result<Option<usize>, Diagnostic> {
    let Some(name) = &request.oscillation else { return Ok(None) };
    let Some(symbol) = run.symbol(name).filter(|symbol| *symbol < prepared.symbols) else {
        let text = format!("the model has no variable `{name}`");
        return Err(Diagnostic::error("unknown-name", text));
    };
    if prepared.fixed.contains(&symbol) {
        return Err(refused(format!("`{name}` is constant, so it cannot show an oscillation")));
    }
    Ok(Some(symbol))
}

fn explain(error: &SimError, request: &Request) -> Diagnostic {
    let failed = |text: String| Diagnostic::error("no-periodic-state", text);
    match (error, &request.oscillation) {
        // The solver speaks of its own commands here.
        (SimError::Request(text), Some(name)) => {
            let near = request.tones[0].frequency;
            if text.contains("only even harmonics") {
                failed(format!("`{name}` repeats twice in each period of the oscillation"))
                    .help("name a variable that shows the fundamental")
            } else if text.contains("harmonic balance found an oscillation") {
                failed(format!("the oscillation that was found is not that of `{name}` over time"))
                    .help("ask for more harmonics, or use a run over time")
            } else {
                failed(format!("no oscillation of `{name}` was found near {near} Hz")).help(
                    "the model may be at rest for good; otherwise try another frequency or \
                     variable, or a run over time",
                )
            }
        }
        (error, _) => explain_other(error),
    }
}

fn explain_other(error: &SimError) -> Diagnostic {
    let failed = |text: String| Diagnostic::error("no-periodic-state", text);
    match error {
        SimError::Cancelled => failed("no periodic state was found after many attempts".to_owned())
            .help("there may be one all the same: try other harmonics, or a run over time"),
        SimError::Singular { unknown } => {
            failed(format!("no periodic state was found, because nothing decides `{unknown}`"))
                .help(
                    "a part without a path for direct current, or a value that only grows, has \
                       no steady state",
                )
        }
        SimError::NoConvergence { iterations, worst } => failed(format!(
            "no periodic state was found after {iterations} iterations; `{worst}` was furthest \
             from one"
        ))
        .help(
            "there may be one all the same: try more harmonics, a smaller amplitude first, or a \
             run over time",
        ),
        SimError::Request(text) if text.contains("no source changes") => {
            // That one does is known, so it is too small to be seen.
            failed("no periodic state was found: the sources vanish beside other values".to_owned())
                .help(
                    "a current may be enormous, as with volts across a junction without resistance",
                )
        }
        error => {
            // The solver names its own command here.
            let text = error.to_string();
            let text = text.strip_prefix("`.hb`: ").unwrap_or(&text);
            failed(format!("no periodic state was found: {text}"))
        }
    }
}

/// What the solver says in terms of the model.
fn warning(warning: &SimWarning) -> Option<Diagnostic> {
    let few =
        |text: String, help: &str| Some(Diagnostic::warning("few-harmonics", text).help(help));
    match warning {
        // Nothing in these equations is a ground, so this means nothing here.
        SimWarning::Floating { .. } => None,
        SimWarning::Balance { unknown, lack } => match lack {
            Lack::Harmonics => few(
                format!("harmonics that were left out would change `{unknown}` by more than 1 %"),
                "ask for more harmonics",
            ),
            Lack::Points => few(
                format!("more moments in a period would change `{unknown}` by more than 1 %"),
                "ask for more points",
            ),
            Lack::Waveform => few(
                format!(
                    "the waveform of `{unknown}` lacks a harmonic with more than 10 % of its \
                         amplitude"
                ),
                "ask for more harmonics",
            ),
            Lack::Source => few(
                format!("`{unknown}` has harmonics beyond the last one that is kept"),
                "ask for more harmonics",
            ),
            Lack::Motion => Some(
                Diagnostic::warning(
                    "doubtful-oscillation",
                    format!(
                        "over time, `{unknown}` oscillates in another way than this state says"
                    ),
                )
                .help("ask for more harmonics, or compare with a run over time"),
            ),
            _ => Some(Diagnostic::warning("few-harmonics", format!("{warning}"))),
        },
        other => Some(Diagnostic::warning("periodic-state", format!("{other}"))),
    }
}

/// The amplitudes of everything.
#[derive(Debug, Clone)]
pub(crate) struct Solution {
    pub products: Vec<Product>,
    pub frequencies: Vec<f64>,
    /// For each symbol the amplitude of each product.
    pub symbols: Vec<Option<Vec<Complex64>>>,
}

impl Solution {
    /// The spectrum of an input that follows waves. The equations need not have it.
    pub fn waves<'a>(&self, drives: impl Iterator<Item = &'a Drive>) -> Vec<Complex64> {
        let mut all = vec![Complex64::ZERO; self.products.len()];
        for drive in drives {
            let phase = Complex64::new(libm::cos(drive.phase), libm::sin(drive.phase));
            let lines = self.products.iter().zip(&self.frequencies);
            for (amplitude, (product, frequency)) in all.iter_mut().zip(lines) {
                if *product == [0, 0] {
                    *amplitude += drive.mean;
                } else if (frequency - drive.frequency).abs() <= SAME_FREQUENCY * drive.frequency {
                    *amplitude += phase * drive.amplitude;
                }
            }
        }
        all
    }

    fn new(
        model: &CompiledModel,
        prepared: &Prepared,
        form: &Form,
        places: &[Unknown],
        found: &Balanced,
    ) -> Self {
        let spectrum = &found.spectrum;
        let constant = spectrum.products.iter().position(|product| *product == [0, 0]);
        let sum = |own: &Combination| -> Vec<Complex64> {
            let of_product = |(at, amplitudes): (usize, &Vec<Complex64>)| {
                let mut sum = Complex64::ZERO;
                let is_constant = Some(at) == constant;
                if is_constant {
                    sum.re = own.constant;
                }
                for (k, factor) in &own.terms {
                    sum += factor * form.sizes[*k] * amplitudes[places[*k].index()];
                    if is_constant {
                        sum.re += factor * form.rest[*k];
                    }
                }
                sum
            };
            spectrum.amplitudes.iter().enumerate().map(of_product).collect()
        };
        let mut symbols: Vec<Option<Vec<Complex64>>> =
            form.symbols.iter().map(|own| own.as_ref().map(sum)).collect();
        // A rate that acts through a charge has no unknown of its own.
        let mut order: Vec<usize> = (0..prepared.symbols).collect();
        order.sort_by_key(|symbol| model.symbol_info(model.symbol_at(*symbol)).order);
        for symbol in order {
            if symbols[symbol].is_some() {
                continue;
            }
            let base = form.rate_of[symbol].and_then(|base| symbols[base].as_ref());
            let rate = base.map(|base| {
                let pairs = base.iter().zip(&spectrum.frequencies);
                pairs.map(|(own, f)| own * Complex64::new(0.0, TAU * f)).collect()
            });
            let driven =
                prepared.driven.get(&symbol).and_then(|own| match prepared.graph.op(*own) {
                    Op::Variable(wave) => symbols[wave.index()].clone(),
                    _ => None,
                });
            symbols[symbol] = driven.or(rate);
        }
        Self {
            products: spectrum.products.clone(),
            frequencies: spectrum.frequencies.clone(),
            symbols,
        }
    }

    pub fn fundamental(&self) -> f64 {
        let at = self.products.iter().position(|product| *product == [1, 0]);
        at.map_or(0.0, |at| self.frequencies[at])
    }

    /// The values of all symbols at each moment of a grid.
    fn values(&self, grid: &Grid) -> Vec<Vec<f64>> {
        let mut moments = vec![vec![f64::NAN; self.symbols.len()]; grid.len()];
        for (symbol, amplitudes) in self.symbols.iter().enumerate() {
            let Some(amplitudes) = amplitudes else { continue };
            // The products of both lists are the same, but may be ordered otherwise.
            let place: HashMap<Product, usize> =
                self.products.iter().enumerate().map(|(k, product)| (*product, k)).collect();
            let own: Vec<Complex64> = (grid.products().iter())
                .map(|product| place.get(product).map_or(Complex64::ZERO, |k| amplitudes[*k]))
                .collect();
            for (moment, value) in moments.iter_mut().zip(grid.synthesise(&own)) {
                moment[symbol] = value;
            }
        }
        moments
    }

    /// The largest share that the highest products have in an unknown.
    fn highest(&self, form: &Form, request: &Request) -> Share {
        let is_highest = |product: &Product| {
            let own = product.map(i32::unsigned_abs);
            match &request.tones[..] {
                [only] => own[0] == only.harmonics,
                // Only the first harmonic of a tone is kept if it is a weak signal, whose
                // others do not matter.
                tones => {
                    let mut pairs = tones.iter().zip(own);
                    own[0] + own[1] == request.order
                        || pairs.any(|(tone, own)| own > 1 && own == tone.harmonics)
                }
            }
        };
        let mut worst = Share { value: 0.0, variable: String::new() };
        for (k, symbol) in form.unknowns.iter().enumerate() {
            let Some(amplitudes) = &self.symbols[*symbol] else { continue };
            let (mut all, mut high) = (0.0_f64, 0.0_f64);
            for (product, amplitude) in self.products.iter().zip(amplitudes) {
                if *product != [0, 0] {
                    all = all.max(amplitude.norm());
                    if is_highest(product) {
                        high = high.max(amplitude.norm());
                    }
                }
            }
            if all > STILL * form.sizes[k] && high / all > worst.value {
                worst = Share { value: high / all, variable: form.names[k].clone() };
            }
        }
        worst
    }
}

/// Compares the waves in the solution with the sources of the model.
fn check_waves(prepared: &Prepared, solution: &Solution, grid: &Grid) -> Outcome<()> {
    let instants = grid.instants();
    for (number, wave) in prepared.waves.iter().enumerate() {
        let value = |at: usize| {
            let at = Values { time: instants[at][wave.tone], symbols: &[], parameters: &[] };
            prepared.graph.evaluate(wave.expression, &at)
        };
        let wanted = grid.analyse(value);
        let size = wanted.iter().map(|own| own.norm()).fold(0.0, f64::max);
        let own = solution.symbols[prepared.symbols + number].as_deref().unwrap_or_default();
        let is_right = grid.products().iter().zip(&wanted).all(|(product, wanted)| {
            let at = solution.products.iter().position(|own| own == product);
            let found = at.and_then(|at| own.get(at)).copied().unwrap_or(Complex64::ZERO);
            (found - wanted).norm() <= ALLOWED * size
        });
        if !is_right {
            let text = "the solver returned a state in which a source does not have its wave";
            return Err(vec![Diagnostic::error("no-periodic-state", text)]);
        }
    }
    Ok(())
}

/// Puts the solution into the equations of the model, before anything was replaced or
/// scaled. Returns the largest error relative to the terms of its equation.
fn check_equations(
    model: &CompiledModel,
    prepared: &Prepared,
    form: &Form,
    grid: &Grid,
    moments: &[Vec<f64>],
    tolerance: f64,
) -> Outcome<f64> {
    let allowed = (ALLOWED_TOLERANCES * tolerance).max(ALLOWED);
    let weights: HashMap<usize, f64> =
        (form.rows.iter()).filter_map(|row| Some((row.equation?, row.weight.abs()))).collect();
    let mut worst = 0.0_f64;
    for (equation, root) in prepared.rows.iter().enumerate() {
        let (roots, factors): (Vec<_>, Vec<f64>) =
            terms(&prepared.graph, *root).into_iter().unzip();
        let (mut sums, mut size) = (Vec::with_capacity(moments.len()), 0.0_f64);
        for symbols in moments {
            let at = Values { time: f64::NAN, symbols, parameters: &[] };
            let values = prepared.graph.evaluate_all(&roots, &at);
            let own = values.iter().zip(&factors).map(|(value, factor)| value * factor);
            sums.push(own.clone().sum::<f64>());
            size = size.max(own.map(f64::abs).sum());
        }
        let left = grid.analyse(|at| sums[at]);
        let left = left
            .iter()
            .map(|amplitude| amplitude.norm())
            .fold(0.0, |a, b| if b.is_nan() { f64::NAN } else { f64::max(a, b) });
        // An equation in which everything is nearly zero is judged by the size that
        // its variables usually have.
        let size_of = |(id, factor): (&ExprId, &f64)| match prepared.graph.op(*id) {
            Op::Variable(symbol) => factor.abs() * form.size(symbol.index()),
            _ => 0.0,
        };
        // Those that only replaced a variable have no weight of their own.
        let usual = || roots.iter().zip(&factors).map(size_of).fold(0.0, f64::max);
        let nothing = tolerance * weights.get(&equation).map_or_else(usual, |weight| 1.0 / weight);
        let share = if left <= nothing { 0.0 } else { left / size.max(f64::MIN_POSITIVE) };
        if share.is_nan() || share > allowed {
            let text = format!(
                "the solver returned a state that does not satisfy an equation: the error is {share:.1e} \
                 of its terms"
            );
            let error = Diagnostic::error("no-periodic-state", text);
            return Err(vec![match model.equation_behind(equation) {
                Some(own) => error.at(&own.origin, "this equation"),
                None => error,
            }]);
        }
        worst = worst.max(share);
    }
    Ok(worst)
}

/// Checks the conditions that the model asks for all the time.
fn check_conditions(
    model: &CompiledModel,
    prepared: &Prepared,
    moments: &[Vec<f64>],
) -> Outcome<Vec<Diagnostic>> {
    // Without a value for each of its variables, a condition says nothing.
    let is_known = |root| {
        let unknown = |k: &usize| moments.iter().any(|symbols| symbols[*k].is_nan());
        !symbols_in(&prepared.graph, root).iter().any(unknown)
    };
    let checks = prepared.checks.iter().copied().filter(|(_, root)| is_known(*root));
    let (numbers, roots): (Vec<usize>, Vec<_>) = checks.unzip();
    let mut broken = vec![false; roots.len()];
    for symbols in moments {
        let at = Values { time: f64::NAN, symbols, parameters: &[] };
        for (broken, value) in broken.iter_mut().zip(prepared.graph.evaluate_all(&roots, &at)) {
            *broken |= value == 0.0;
        }
    }
    let (mut errors, mut warnings) = (Vec::new(), Vec::new());
    for (number, _) in numbers.iter().zip(&broken).filter(|(_, broken)| **broken) {
        match &model.runtime().checks[*number].subject {
            Subject::Assertion(index) => {
                let own = &model.model().assertions[*index];
                let said = if own.message.is_empty() { "it does not hold" } else { &own.message };
                let text = format!("a condition of the model is broken in each period: {said}");
                if own.action == Action::Error {
                    let error = Diagnostic::error("assertion", text);
                    errors.push(error.at(&own.origin, "this condition"));
                } else {
                    let warning = Diagnostic::warning("assertion", text);
                    warnings.push(warning.at(&own.origin, "this condition"));
                }
            }
            Subject::Query { .. } => {
                let text = "in each period a table is asked for a point outside of its data";
                errors.push(Diagnostic::error("outside-table", text));
            }
        }
    }
    if errors.is_empty() { Ok(warnings) } else { Err(errors) }
}
