//! Solving for inputs and parameters that hold a model at rest in a wanted
//! condition.

use std::collections::{BTreeMap, BTreeSet};

use rustscape_compile::structure::Incidence;
use rustscape_compile::{SymbolId, SymbolKind, System};
use rustscape_ir::{BinaryOp, Diagnostic, ExprId, Op, Severity};

use crate::constrained::{symbols_in, variable};
use crate::plan::Plan;
use crate::simulator::{Outcome, Simulator};
use crate::start::{Problem, Start};

/// How often a start is computed again because discrete variables start from
/// parameters that were solved for.
const ROUNDS: usize = 20;

/// How close fixed values must be met, relative to their size.
const HELD: f64 = 1e-6;

/// An input or adjustable parameter to solve for.
#[derive(Debug, Clone, PartialEq)]
pub struct Free {
    /// Its name.
    pub name: String,
    /// Where to begin, in SI units; `None` for the current value.
    pub guess: Option<f64>,
    /// Lowest and highest value allowed, in SI units.
    pub bounds: (f64, f64),
}

/// What to hold and what to solve for, all in SI units.
///
/// Every state of the model rests, unless it is named as moving. There must be
/// as many free quantities as fixed ones; fixing a moving state does not count,
/// because it only says where the state is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Trim {
    /// Variables or derivatives such as `der(x)` with the values they must
    /// have.
    pub fixed: Vec<(String, f64)>,
    /// Inputs and adjustable parameters to solve for.
    pub free: Vec<Free>,
    /// States that need not rest, such as the position of a vehicle at constant
    /// speed. They keep their initial value unless it is fixed.
    pub moving: Vec<String>,
}

impl Trim {
    /// Requires a value of a variable.
    #[must_use]
    pub fn fix(mut self, name: &str, value: f64) -> Self {
        self.fixed.push((name.to_owned(), value));
        self
    }

    /// Solves for an input or parameter, beginning from its current value.
    #[must_use]
    pub fn free(self, name: &str) -> Self {
        self.free_within(name, f64::NEG_INFINITY, f64::INFINITY)
    }

    /// Solves for an input or parameter between bounds.
    #[must_use]
    pub fn free_within(mut self, name: &str, lower: f64, upper: f64) -> Self {
        self.free.push(Free { name: name.to_owned(), guess: None, bounds: (lower, upper) });
        self
    }

    /// Lets a state move.
    #[must_use]
    pub fn moving(mut self, name: &str) -> Self {
        self.moving.push(name.to_owned());
        self
    }
}

/// Something to solve for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// Position among the inputs of the run.
    Input(usize),
    /// Position among the adjustable parameters.
    Parameter(usize),
}

/// A checked request.
#[derive(Debug, Clone)]
pub(crate) struct Trimming {
    fixed: Vec<(SymbolId, f64)>,
    free: Vec<(Target, String, (f64, f64))>,
    moving: Vec<SymbolId>,
}

/// The rows and columns of a problem that belong to a request.
#[derive(Debug, Clone, Default)]
pub(crate) struct Trimmed {
    /// Rows that insist on a value, and the variable.
    fixed: Vec<(usize, SymbolId)>,
    /// Rows that let a state rest, and the state.
    pub resting: Vec<(usize, SymbolId)>,
    /// The symbol of each free quantity.
    free: Vec<usize>,
}

fn list(names: impl Iterator<Item = String>) -> String {
    let names: Vec<String> = names.map(|name| format!("`{name}`")).collect();
    if names.is_empty() { "none".to_owned() } else { names.join(", ") }
}

/// The states that a variable stands for: itself, or those it is replaced by.
pub(crate) fn states_behind(system: &System, id: SymbolId) -> Vec<SymbolId> {
    let states: BTreeSet<SymbolId> = system.states().iter().map(|state| state.symbol).collect();
    if states.contains(&id) {
        return vec![id];
    }
    let definition = system.eliminated().iter().find(|(other, _)| *other == id);
    let Some((_, definition)) = definition else { return Vec::new() };
    let symbols = symbols_in(system.graph(), *definition).into_iter();
    let symbols: Vec<SymbolId> = symbols.map(|symbol| system.symbol_at(symbol)).collect();
    if symbols.iter().all(|id| states.contains(id)) { symbols } else { Vec::new() }
}

impl Simulator {
    /// Finds inputs and parameters that hold the model at rest in a wanted
    /// condition, and begins a run there. They keep the values that were found.
    ///
    /// # Errors
    ///
    /// Fails if names are unknown, the numbers of fixed and free quantities
    /// differ, or no solution was found. The message says what cannot be held.
    /// Inputs and parameters then have the values they had before.
    pub fn trim(&mut self, request: &Trim) -> Outcome<()> {
        if self.follows() {
            return Err(vec![Diagnostic::error(
                "not-supported",
                "sensitivities cannot be followed from a trimmed start",
            )]);
        }
        let trimming = self.check_trim(request)?;
        let before = (self.state.inputs.clone(), self.state.parameters.clone());
        for ((target, ..), free) in trimming.free.iter().zip(&request.free) {
            let value = free.guess.unwrap_or_else(|| self.free_value(*target));
            self.set_free(*target, value.max(free.bounds.0).min(free.bounds.1));
        }
        let fixed = trimming.fixed.clone();
        self.trimming = Some(trimming);
        let result = self.start_trimmed().and_then(|()| self.check_held(&fixed));
        self.trimming = None;
        if result.is_err() {
            (self.state.inputs, self.state.parameters) = before;
            self.state.started = false;
        }
        result
    }

    /// Starts until discrete variables fit the parameters that were found.
    fn start_trimmed(&mut self) -> Outcome<()> {
        for _ in 0..ROUNDS {
            let before = self.first_discrete();
            self.start(&Start::Steady)?;
            if self.first_discrete() == before {
                return Ok(());
            }
        }
        Err(vec![Diagnostic::error(
            "never-settles",
            "the initial values of discrete variables never settle",
        )])
    }

    /// Values are solved for within a small part of the typical size of their
    /// variable. That is not enough for a much smaller one.
    fn check_held(&mut self, fixed: &[(SymbolId, f64)]) -> Outcome<()> {
        let (mut errors, mut warnings) = (Vec::new(), Vec::new());
        for &(id, wanted) in fixed {
            let found = self.values()[id.index()];
            let (name, size) = (self.model().name(id), self.model().scaling(id).0);
            let variable = self.model().symbol_info(id).variable.index();
            let explain = |severity: Severity, text: String| {
                let message = Diagnostic { severity, ..Diagnostic::error("imprecise-value", text) };
                message
                    .at(&self.model().model().variables[variable].origin, "declared here")
                    .help(format!("its typical size is {size}; declare one near {wanted}"))
            };
            if (found - wanted).abs() > HELD * wanted.abs() && wanted != 0.0 {
                let text = format!("`{name}` ended at {found} instead of {wanted}");
                errors.push(explain(Severity::Error, text));
            } else if wanted != 0.0 && wanted.abs() < HELD * size {
                let text = format!(
                    "`{name}` is held at {wanted}, which is so small that other equations may \
                     not be satisfied precisely"
                );
                warnings.push(explain(Severity::Warning, text));
            }
        }
        for warning in warnings {
            self.warn(warning);
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    fn free_value(&self, target: Target) -> f64 {
        match target {
            Target::Input(k) => self.given_at(&self.state.inputs[k], self.state.time),
            Target::Parameter(k) => self.state.parameters[k],
        }
    }

    fn set_free(&mut self, target: Target, value: f64) {
        let time = self.state.time;
        match target {
            Target::Input(k) => {
                self.state.inputs[k].grow(value, 0.0, time);
            }
            Target::Parameter(k) => self.state.parameters[k] = value,
        }
    }

    fn check_trim(&self, request: &Trim) -> Outcome<Trimming> {
        let mut errors = Vec::new();
        let mut result = Trimming { fixed: Vec::new(), free: Vec::new(), moving: Vec::new() };
        let mut seen = BTreeSet::new();
        for (name, value) in &request.fixed {
            match self.fixable(name) {
                Err(message) => errors.push(message),
                Ok(_) if !value.is_finite() => {
                    errors.push(Diagnostic::error(
                        "invalid-request",
                        format!("`{name}` cannot be held at {value}"),
                    ));
                }
                Ok(id) if !seen.insert(id) => {
                    errors.push(Diagnostic::error(
                        "invalid-request",
                        format!("`{name}` is fixed more than once"),
                    ));
                }
                Ok(id) => result.fixed.push((id, *value)),
            }
        }
        let mut known = Vec::new();
        for Free { name, guess, bounds } in &request.free {
            let Some(target) = self.free_target(name) else {
                let text = format!("`{name}` is neither an input nor an adjustable parameter");
                let help = "list parameters in the compiler options to make them adjustable";
                errors.push(Diagnostic::error("unknown-name", text).help(help));
                continue;
            };
            if known.contains(&target) {
                errors.push(Diagnostic::error(
                    "invalid-request",
                    format!("`{name}` is free more than once"),
                ));
            } else if bounds.0.is_nan() || bounds.1.is_nan() || bounds.0 > bounds.1 {
                let text = format!("the bounds of `{name}` exclude every value");
                errors.push(Diagnostic::error("invalid-request", text));
            } else if guess.is_some_and(|guess| !guess.is_finite()) {
                errors.push(Diagnostic::error(
                    "invalid-request",
                    format!("the guess for `{name}` must be finite"),
                ));
            } else {
                known.push(target);
                result.free.push((target, name.clone(), *bounds));
            }
        }
        for name in &request.moving {
            match self.fixable(name) {
                Ok(id) => result.moving.push(id),
                Err(message) => errors.push(message),
            }
        }
        if errors.is_empty() { Ok(result) } else { Err(errors) }
    }

    fn fixable(&self, name: &str) -> Result<SymbolId, Diagnostic> {
        let Some(id) = self.symbol_named(name) else {
            let help = "only derivatives that the equations contain can be named";
            return Err(Diagnostic::error(
                "unknown-name",
                format!("there is no variable `{name}`"),
            )
            .help(help));
        };
        let text = match self.model().symbol_info(id).kind {
            SymbolKind::Unknown => return Ok(id),
            SymbolKind::Input => format!("`{name}` is an input; set it instead of fixing it"),
            SymbolKind::Discrete => format!("`{name}` changes only at events"),
            SymbolKind::External => format!("`{name}` depends on the past"),
        };
        Err(Diagnostic::error("invalid-request", text))
    }

    fn free_target(&self, name: &str) -> Option<Target> {
        let adjustable = self.model().adjustable().iter().position(|(other, _)| other == name);
        adjustable.map(Target::Parameter).or_else(|| {
            let symbol = self.model().runtime().inputs.get(name)?.index();
            self.state.inputs.iter().position(|given| given.is(symbol)).map(Target::Input)
        })
    }

    /// Whether a state may move in the operating point being solved for.
    pub(crate) fn may_move(&self, system: &System, state: SymbolId) -> bool {
        self.trimming.as_ref().is_some_and(|trimming| {
            trimming.moving.iter().any(|id| states_behind(system, *id).contains(&state))
        })
    }

    /// Whether an operating point is being solved for.
    pub(crate) fn is_trimming(&self) -> bool {
        self.trimming.is_some()
    }

    /// Adds what a request fixes and frees to the equations of a start.
    pub(crate) fn add_trim(&self, plan: &Plan, problem: &mut Problem) -> Outcome<()> {
        let Some(trimming) = &self.trimming else { return Ok(()) };
        let system = &plan.system;
        let eliminated: BTreeMap<SymbolId, ExprId> = system.eliminated().iter().copied().collect();
        let origin = |id: SymbolId| {
            let variable = system.symbol(id).variable.index();
            self.model().model().variables[variable].origin.clone()
        };
        let mut kept: BTreeSet<SymbolId> = BTreeSet::new();
        for id in &trimming.moving {
            let states = states_behind(system, *id);
            if states.is_empty() {
                let states = system.states().iter().map(|state| system.name(state.symbol));
                let help =
                    format!("the states are {}", list(states.filter(|name| !name.contains('#'))));
                let text = format!("`{}` is not a state, so it cannot be moving", system.name(*id));
                return Err(vec![
                    Diagnostic::error("invalid-request", text)
                        .at(&origin(*id), "declared here")
                        .help(help),
                ]);
            }
            kept.extend(states);
        }
        let mut insist = |id: SymbolId, value: f64| {
            let graph = &mut problem.graph;
            let own = eliminated.get(&id).copied();
            let own = own.unwrap_or_else(|| variable(graph, id.index()));
            let value = graph.constant(value);
            problem.rows.push(graph.binary(BinaryOp::Subtract, own, value));
            problem.labels.push((system.name(id), origin(id)));
            problem.rows.len() - 1
        };
        let mut counted = Vec::new();
        for &(id, value) in &trimming.fixed {
            // A small value must be met as precisely as a large one.
            for (symbol, size) in &mut problem.columns {
                if *symbol == id.index() && value != 0.0 {
                    *size = size.min(value.abs());
                }
            }
            let row = insist(id, value);
            problem.trimmed.fixed.push((row, id));
            // It says where a moving state is.
            match states_behind(system, id)[..] {
                [state] if kept.remove(&state) => {}
                _ => counted.push(id),
            }
        }
        if counted.len() != trimming.free.len() {
            return Err(vec![uneven(system, &counted, trimming)]);
        }
        for id in kept {
            insist(id, self.values()[id.index()]);
        }
        self.add_free(plan, trimming, problem);
        Ok(())
    }

    /// Makes free inputs and parameters unknowns.
    fn add_free(&self, plan: &Plan, trimming: &Trimming, problem: &mut Problem) {
        let used = problem.columns.iter().map(|(symbol, _)| symbol + 1).max().unwrap_or(0);
        let mut next = used.max(self.values().len());
        let mut replaced = BTreeMap::new();
        for (target, name, bounds) in &trimming.free {
            let value = self.free_value(*target);
            let (symbol, size) = match *target {
                Target::Input(k) => {
                    let symbol = self.state.inputs[k].symbol();
                    (symbol, plan.sizes[symbol])
                }
                Target::Parameter(k) => {
                    replaced.insert(k, next);
                    next += 1;
                    (next - 1, self.parameter_size(name, value))
                }
            };
            problem.columns.push((symbol, size));
            problem.bounds.push(*bounds);
            problem.wishes.push(None);
            problem.sources.push(None);
            problem.first.push((symbol, value));
            problem.trimmed.free.push(symbol);
        }
        if replaced.is_empty() {
            return;
        }
        let roots = [&problem.rows[..], &problem.conditions[..]].concat();
        let rewritten = problem.graph.rewrite(&roots, |graph, op, _| match op {
            Op::Parameter(id) => replaced.get(&id.index()).map(|symbol| variable(graph, *symbol)),
            _ => None,
        });
        let (rows, conditions) = rewritten.split_at(problem.rows.len());
        (problem.rows, problem.conditions) = (rows.to_vec(), conditions.to_vec());
    }

    /// Takes over the free inputs and parameters of a solution.
    pub(crate) fn take_free(&mut self, trimmed: &Trimmed, found: &[f64]) {
        let Some(trimming) = &self.trimming else { return };
        let targets: Vec<Target> = trimming.free.iter().map(|(target, ..)| *target).collect();
        for (target, symbol) in targets.into_iter().zip(&trimmed.free) {
            self.set_free(target, found[*symbol]);
        }
    }

    /// Explains why nothing holds what was asked for. `last` are the values at
    /// which the search ended.
    pub(crate) fn explain_trim(
        &self,
        problem: &Problem,
        last: &[f64],
        failure: Diagnostic,
    ) -> Diagnostic {
        let Some(trimming) = &self.trimming else { return failure };
        if let Some(message) = self.contradiction(problem) {
            return message;
        }
        let mut message = failure.with_code("no-operating-point");
        let names = trimming
            .fixed
            .iter()
            .map(|(id, value)| format!("`{}` = {value}", self.model().name(*id)));
        message.message =
            format!("no operating point with {} was found", names.collect::<Vec<_>>().join(", "));
        message.help = Some("begin from a guess closer to the solution".to_owned());
        let limits = trimming.free.iter().zip(&problem.trimmed.free);
        let reached: Vec<String> = limits
            .filter_map(|((_, name, (lower, upper)), symbol)| {
                let value = last.get(*symbol)?;
                (value <= lower || value >= upper).then(|| format!("`{name}` at {value}"))
            })
            .collect();
        if !reached.is_empty() {
            let text = format!("the search ended at a bound: {}", reached.join(", "));
            message.help = Some(text);
        }
        message
    }

    /// Conditions that no free quantity can satisfy together.
    fn contradiction(&self, problem: &Problem) -> Option<Diagnostic> {
        let mut position = BTreeMap::new();
        for (column, (symbol, _)) in problem.columns.iter().enumerate() {
            position.insert(*symbol, column);
        }
        let columns = |row: &ExprId| {
            let symbols = symbols_in(&problem.graph, *row).into_iter();
            symbols.filter_map(|symbol| position.get(&symbol).copied()).collect()
        };
        let rows = problem.rows.iter().map(columns).collect();
        let incidence = Incidence { rows, columns: problem.columns.len() };
        let pairs = incidence.matching();
        let start = pairs.rows.iter().position(Option::is_none)?;
        let (rows, _) = incidence.alternating(&pairs.columns, start);
        let among = |list: &[(usize, SymbolId)]| -> Vec<SymbolId> {
            list.iter().filter(|(row, _)| rows.contains(row)).map(|(_, id)| *id).collect()
        };
        let fixed = among(&problem.trimmed.fixed);
        let resting = among(&problem.trimmed.resting);
        if fixed.is_empty() {
            return None;
        }
        let model = self.model();
        let names = |ids: &[SymbolId]| list(ids.iter().map(|id| model.name(*id)));
        let mut message = if resting.is_empty() {
            Diagnostic::error(
                "impossible-point",
                format!("{} cannot be held: nothing that is free influences it", names(&fixed)),
            )
        } else {
            Diagnostic::error(
                "impossible-point",
                format!("{} cannot be held while {} rests", names(&fixed), names(&resting)),
            )
            .help("name states that keep moving, such as positions at constant speed")
        };
        for id in fixed.iter().chain(&resting) {
            let variable = &model.model().variables[model.symbol_info(*id).variable.index()];
            message = message.at(&variable.origin, format!("`{}`", model.name(*id)));
        }
        Some(message)
    }

    /// Typical size of an adjustable parameter.
    pub(crate) fn parameter_size(&self, name: &str, value: f64) -> f64 {
        if value != 0.0 {
            return value.abs();
        }
        let model = self.model().model();
        model.parameter(name).map_or(1.0, |id| model.parameters[id.index()].unit.scale())
    }
}

/// Explains different numbers of fixed and free quantities.
fn uneven(system: &System, fixed: &[SymbolId], trimming: &Trimming) -> Diagnostic {
    let (held, free) = (fixed.len(), trimming.free.len());
    let quantities = |count: usize| if count == 1 { "quantity" } else { "quantities" };
    let text = format!("{held} fixed and {free} free {}", quantities(free));
    Diagnostic::error("invalid-request", text).help(format!(
        "fixed: {}; free: {}; there must be as many of one as of the other",
        list(fixed.iter().map(|id| system.name(*id))),
        list(trimming.free.iter().map(|(_, name, _)| name.clone())),
    ))
}
