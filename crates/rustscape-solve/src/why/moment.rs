//! Why a variable has its value at one moment.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_compile::{Mode, SymbolKind, System};
use rustscape_ir::{Diagnostic, Equation, ExprId, Origin};

use super::blame::{Blame, Happened};
use super::terms::{Sum, conditions, solve};
use super::whole::Whole;
use super::{AskedVariable, largest_first, magnitude, number, owner};
use crate::linear::{Pattern, solver};
use crate::plan::Context;
use crate::simulator::{Glance, Outcome, Simulator, Watcher};

/// Groups with more equations than this get no shares.
const LARGEST: usize = 400;

/// Shares that miss more than this part of the largest are not given.
const ACCURATE: f64 = 1e-6;

/// How many variables of a term or a group are named.
const NAMED: usize = 40;

/// What determines a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Determination {
    /// One equation.
    Equation,
    /// Several equations together. None of the variables in the group comes
    /// before another.
    Group,
    /// Its own past: it is integrated.
    State,
    /// An event gave it the value, which stays until the next one.
    Event,
    /// The program supplies it.
    Input,
    /// It is a parameter.
    Parameter,
    /// It is made from the past, such as a delayed signal or a ramp.
    Signal,
}

impl Determination {
    /// The name in all languages.
    #[must_use]
    #[inline]
    pub fn name(self) -> &'static str {
        match self {
            Self::Equation => "equation",
            Self::Group => "group",
            Self::State => "state",
            Self::Event => "event",
            Self::Input => "input",
            Self::Parameter => "parameter",
            Self::Signal => "signal",
        }
    }
}

/// The equation that gives a variable its value.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueEquation {
    /// The component or connection that it belongs to.
    pub component: String,
    /// The equation as it was written, or `None` if it is too long to be useful.
    pub text: Option<String>,
    /// Where it was written, or what it was made from.
    pub origin: Origin,
    /// Whether it counts with how it changes in time.
    pub differentiated: bool,
}

/// A term of an equation.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueTerm {
    /// The term, or `None` if it is too long to be useful.
    pub text: Option<String>,
    /// Its value in SI units.
    pub value: f64,
    /// The component whose variables it consists of.
    pub component: String,
    /// The variables in it with their values in SI units. To follow a cause, ask
    /// about one of them.
    pub variables: Vec<(String, f64)>,
    /// Where the first of them was declared, or else the equation.
    pub origin: Origin,
}

/// A condition that chooses between forms of an equation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveCondition {
    /// The condition, or `None` if it is too long to be useful.
    pub text: Option<String>,
    /// Whether it is true.
    pub holds: bool,
}

/// Variables that are determined together.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkedGroup {
    /// The variables, with the one that was asked about.
    pub variables: Vec<String>,
    /// How many there are, if not all of them are named.
    pub count: usize,
    /// What enters the group at each component, in SI units of the variable that
    /// was asked about, the largest first. It adds up to the value. Empty if it
    /// cannot be found, as for a group that only says how its variables differ and
    /// leaves their common value to others.
    pub shares: Vec<(String, f64)>,
}

/// The event that gave a variable its value.
#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    /// What happened, such as `the event on ...`.
    pub description: String,
    /// The component that it belongs to.
    pub component: String,
    /// Where it was written.
    pub origin: Origin,
    /// When it happened, in seconds.
    pub time: f64,
}

/// Why a variable has its value at one moment. Numbers are in SI units.
#[derive(Debug, Clone, PartialEq)]
pub struct ExplainedValue {
    /// The variable, with its unit.
    pub quantity: AskedVariable,
    /// The moment in seconds.
    pub time: f64,
    /// The value.
    pub value: f64,
    /// What determines it.
    pub determination: Determination,
    /// The equation, if there is one.
    pub equation: Option<ValueEquation>,
    /// Whether the terms add up to the value. If the equation cannot be solved for
    /// the variable, they add up to zero.
    pub solved: bool,
    /// The terms of the equation, the largest first.
    pub terms: Vec<ValueTerm>,
    /// What the terms leave of the value, or of zero.
    pub remainder: f64,
    /// The conditions for the form of the equation that holds now.
    pub conditions: Vec<ActiveCondition>,
    /// What is determined together with the variable.
    pub group: Option<LinkedGroup>,
    /// The event behind the value of a variable that only changes at events, or
    /// `None` if it did not change since the start.
    pub event: Option<Assignment>,
    /// Why a state changes as it does: the same for its derivative.
    pub rate: Option<Box<ExplainedValue>>,
    /// Where the variable was declared.
    pub origin: Origin,
}

/// How many terms and names are written out.
const LISTED: usize = 12;

#[inline]
fn names(list: &[String], count: usize) -> String {
    let shown: Vec<String> = list.iter().take(LISTED).map(|own| format!("`{own}`")).collect();
    let more = count - shown.len().min(count);
    let tail = if more > 0 { format!(" and {more} more") } else { String::new() };
    shown.join(", ") + &tail
}

impl ExplainedValue {
    /// Whether the terms miss more than the solver leaves open, so that the
    /// [`remainder`](Self::remainder) should be shown.
    #[must_use]
    #[inline]
    pub fn is_incomplete(&self) -> bool {
        let sizes = self.terms.iter().map(|own| own.value.abs());
        let largest = if self.solved { self.value.abs() } else { 0.0 };
        let largest = sizes.fold(largest, f64::max);
        let open = if self.solved { 1e-6 * self.quantity.size } else { 0.0 };
        self.remainder.is_nan() || self.remainder.abs() > 1e-3 * largest + open
    }

    /// How much the terms miss, relative to the largest, here or behind the rate.
    #[inline]
    fn miss(&self) -> f64 {
        let sizes = self.terms.iter().map(|own| own.value.abs());
        let largest = sizes.fold(f64::MIN_POSITIVE, f64::max);
        let own = if self.remainder == 0.0 { 0.0 } else { self.remainder.abs() / largest };
        self.rate.as_ref().map_or(own, |rate| rate.miss().max(own))
    }

    #[inline]
    fn write(&self, f: &mut fmt::Formatter<'_>, indent: &str) -> fmt::Result {
        let own = &self.quantity;
        // The terms of the equation are in kelvins then.
        let parts = if own.unit.offset() != 0.0 && self.equation.is_some() {
            format!(" ({})", own.difference(self.value))
        } else {
            String::new()
        };
        let start = format!(
            "{indent}`{}` is {}{parts} at {} s",
            own.name,
            own.shown(self.value),
            number(self.time)
        );
        match self.determination {
            Determination::Equation | Determination::Group => writeln!(f, "{start}")?,
            Determination::State => {
                writeln!(f, "{start}: a state, whose value comes from its past")?;
            }
            Determination::Input => writeln!(f, "{start}: an input, which the program supplies")?,
            Determination::Parameter => writeln!(f, "{start}: a parameter ({})", self.origin)?,
            Determination::Signal => {
                writeln!(f, "{start}: a signal made from the past ({})", self.origin)?;
            }
            Determination::Event => match &self.event {
                Some(event) => writeln!(
                    f,
                    "{start}, since {} at {} s in `{}` ({})",
                    event.description,
                    number(event.time),
                    event.component,
                    event.origin
                )?,
                None => writeln!(f, "{start}, as at the start ({})", self.origin)?,
            },
        }
        if let Some(group) = &self.group {
            writeln!(
                f,
                "{indent}  it is determined together with others; none comes first: {}",
                names(&group.variables, group.count)
            )?;
            for (component, share) in group.shares.iter().take(LISTED) {
                let share = own.difference(*share);
                writeln!(f, "{indent}  {share:>16}  enters the group at `{component}`")?;
            }
        }
        if let Some(equation) = &self.equation {
            let text = equation.text.as_ref().map_or_else(String::new, |own| format!(" `{own}`"));
            let form = if equation.differentiated { ", as it changes with time," } else { "" };
            writeln!(
                f,
                "{indent}  from the equation{text}{form} of `{}` ({})",
                equation.component, equation.origin
            )?;
            for condition in &self.conditions {
                let text = condition.text.as_deref().unwrap_or("...");
                let not = if condition.holds { "" } else { "not " };
                writeln!(f, "{indent}  where {not}`{text}`")?;
            }
            for term in self.terms.iter().take(LISTED) {
                let value =
                    if self.solved { own.difference(term.value) } else { number(term.value) };
                let text = term.text.as_deref().unwrap_or("...");
                writeln!(f, "{indent}  {value:>16}  `{text}` in `{}`", term.component)?;
            }
            if self.terms.len() > LISTED {
                let more = &self.terms[LISTED..];
                let sum = more.iter().map(|term| term.value).sum();
                let sum = if self.solved { own.difference(sum) } else { number(sum) };
                writeln!(f, "{indent}  {sum:>16}  {} more terms", more.len())?;
            }
            if self.is_incomplete() {
                let rest = self.remainder;
                let rest = if self.solved { own.difference(rest) } else { number(rest) };
                writeln!(f, "{indent}  {rest:>16}  not explained")?;
            }
            if !self.solved {
                writeln!(f, "{indent}  these add up to zero")?;
            }
        }
        if let Some(rate) = &self.rate {
            rate.write(f, &format!("{indent}  "))?;
        }
        Ok(())
    }
}

/// Writes the value, the equation and a line for each term.
impl fmt::Display for ExplainedValue {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, "")
    }
}

/// Everything that is needed of the moment.
#[derive(Clone)]
struct Kept {
    time: f64,
    system: Arc<System>,
    mode: Mode,
    values: Vec<f64>,
    parameters: Vec<f64>,
    /// A time within the same step, with the values there.
    within: Option<(f64, Vec<f64>)>,
}

impl Kept {
    #[inline]
    fn of(run: &Simulator, time: f64) -> Option<Self> {
        Some(Self {
            time,
            system: Arc::clone(run.state.system.as_ref()?),
            mode: run.state.mode.clone()?,
            values: run.values_during(time),
            parameters: run.state.parameters.clone(),
            within: None,
        })
    }
}

struct Seen {
    time: f64,
    asked: Option<usize>,
    /// Whether only events change it.
    discrete: bool,
    kept: Option<Kept>,
    /// The value of the variable when it was last looked at.
    last: Option<f64>,
    /// The last event that changed it: what the run was like after it, and what
    /// happened.
    changed: Option<(Kept, Happened)>,
    /// The middle of the last step, if it ended at the moment.
    within: Option<(f64, Vec<f64>)>,
}

/// Looks for one moment of a run that is made again. Set its
/// [`watcher`](MomentRecorder::watcher) before the run starts, and hand it to
/// [`Simulator::explain_value`] afterwards.
pub struct MomentRecorder(Arc<Mutex<Seen>>);

impl MomentRecorder {
    /// Prepares to look at a variable at a time in seconds.
    #[must_use]
    #[inline]
    pub fn new(run: &mut Simulator, name: &str, time: f64) -> Self {
        // Which condition comes first in an event is only noted with a profile.
        run.enable_profile();
        let asked = run.symbol(name);
        let kind = asked.map(|k| run.model.symbol_info(run.model.symbol_at(k)).kind);
        let discrete = kind == Some(SymbolKind::Discrete);
        let seen =
            Seen { time, asked, discrete, kept: None, last: None, changed: None, within: None };
        Self(Arc::new(Mutex::new(seen)))
    }

    /// Notes the value of a run that has started, before it goes on.
    #[inline]
    pub fn begin(&self, run: &Simulator) {
        let mut own = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        own.last = own.asked.map(|symbol| run.state.values[symbol]);
    }

    /// What the run has to show each step to.
    #[inline]
    pub fn watcher(&self) -> Watcher {
        let own = Arc::clone(&self.0);
        Box::new(move |run, glance| {
            let mut own = own.lock().unwrap_or_else(PoisonError::into_inner);
            let value = own.asked.map_or(f64::NAN, |symbol| run.state.values[symbol]);
            match glance {
                Glance::Step { start } => {
                    let within = start <= own.time && own.time < run.time();
                    own.kept = if within { Kept::of(run, own.time) } else { None };
                    let ends = own.time.to_bits() == run.time().to_bits();
                    let middle = f64::midpoint(start, run.time());
                    let middle = (within || ends).then(|| (middle, run.values_during(middle)));
                    match &mut own.kept {
                        Some(kept) => kept.within = middle,
                        None => own.within = middle,
                    }
                }
                Glance::After if own.kept.is_none() => {
                    own.within = None;
                    let happened = run.present_causes();
                    // Without a look before it, the causes must tell.
                    let differs = match own.last {
                        Some(last) => value.to_bits() != last.to_bits(),
                        None => !happened.is_empty(),
                    };
                    if differs && own.discrete {
                        own.changed = Kept::of(run, run.time()).map(|kept| (kept, happened));
                    }
                }
                Glance::After | Glance::Before => {}
                Glance::Back => own.kept = None,
            }
            own.last = Some(value);
        })
    }
}

impl Simulator {
    /// Says why a variable has its value at a moment. This is asked of a run that
    /// was made for it, with [`MomentRecorder::watcher`], and has reached the
    /// moment.
    ///
    /// # Errors
    ///
    /// Fails if there is no such variable, or the run did not reach the moment.
    #[inline]
    pub fn explain_value(&self, name: &str, recorder: &MomentRecorder) -> Outcome<ExplainedValue> {
        let seen = recorder.0.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = match &seen.kept {
            Some(kept) => Some(kept.clone()),
            None if self.state.started && self.time() <= seen.time => {
                Kept::of(self, self.time()).map(|kept| Kept { within: seen.within.clone(), ..kept })
            }
            None => None,
        };
        let Some(kept) = kept.filter(|own| own.time.to_bits() == seen.time.to_bits()) else {
            let text = format!("the run did not reach {} s", number(seen.time));
            return Err(vec![Diagnostic::error("invalid-request", text)]);
        };
        if let Some(own) = self.parameter_value(name, &kept) {
            return Ok(own);
        }
        let symbol = self.symbol_named(name).ok_or_else(|| {
            let text = format!("there is no variable `{name}`");
            vec![Diagnostic::error("unknown-name", text)]
        })?;
        let context =
            Context { parameters: &kept.parameters, fixed: &[], ..self.context_at(kept.time) };
        let moment = (kept.time, kept.values.clone(), &*kept.parameters);
        let mut whole = Whole::new(&self.model, &kept.system, &kept.mode, moment, context.host);
        let changed = seen.changed.as_ref();
        let found = self.value_of(&mut whole, symbol.index(), &kept, changed, context.host);
        if found.miss() <= ACCURATE || kept.within.is_none() {
            return Ok(found);
        }
        // At the end of a step, the values can be on the other side of a condition
        // already.
        whole.hold(kept.within.clone());
        let held = self.value_of(&mut whole, symbol.index(), &kept, changed, context.host);
        Ok(if held.miss() < found.miss() { held } else { found })
    }

    #[inline]
    fn parameter_value(&self, name: &str, kept: &Kept) -> Option<ExplainedValue> {
        let place = self.model.adjustable().iter().position(|(own, _)| own == name)?;
        let model = self.model.model();
        let own = &model.parameters[model.parameter(name)?.index()];
        let quantity = AskedVariable {
            name: name.to_owned(),
            component: model.component_of(name),
            unit: own.unit.clone(),
            size: own.unit.scale(),
        };
        let value = kept.parameters[place];
        Some(ExplainedValue::plain(quantity, kept.time, value, own.origin.clone()))
    }

    #[inline]
    fn value_of(
        &self,
        whole: &mut Whole,
        symbol: usize,
        kept: &Kept,
        changed: Option<&(Kept, Happened)>,
        host: Option<rustscape_compile::Host>,
    ) -> ExplainedValue {
        let own = kept.system.symbol(kept.system.symbol_at(symbol));
        let key = (own.variable.index(), own.element, own.order);
        let quantity = AskedVariable::of(self, key);
        let origin = whole.origin(symbol).clone();
        let mut found =
            ExplainedValue::plain(quantity, kept.time, whole.value(symbol), origin.clone());
        found.determination = match own.kind {
            SymbolKind::Input => Determination::Input,
            SymbolKind::External => Determination::Signal,
            SymbolKind::Discrete => Determination::Event,
            SymbolKind::Unknown => Determination::Equation,
        };
        if own.kind == SymbolKind::External {
            found.origin = self.origin_of_signal(symbol).unwrap_or(origin);
        }
        if own.kind == SymbolKind::Discrete {
            found.event = changed.map(|(kept, happened)| self.assignment(symbol, kept, happened));
        }
        if own.kind != SymbolKind::Unknown {
            return found;
        }
        if let Some(rate) = whole.rate_of(symbol) {
            found.determination = Determination::State;
            found.rate = Some(Box::new(self.value_of(whole, rate, kept, changed, host)));
            return found;
        }
        let group = whole.group(symbol);
        let mut candidates: Vec<usize> = Vec::new();
        candidates.extend(whole.determined.get(&symbol));
        if group.len() > 1 {
            found.determination = Determination::Group;
            // Any equation of a group can be solved for any of its variables. The
            // balance of a connection says most.
            let rows = group.iter().map(|(row, _)| *row);
            let mut others: Vec<usize> = rows.filter(|row| whole.contains(*row, symbol)).collect();
            largest_first(&mut others, |row| u64::from(whole.is_balance(*row)));
            let first = others.first().copied().filter(|row| whole.is_balance(*row));
            candidates.splice(0..0, first);
            candidates.extend(others);
        }
        let mut best: Option<(usize, ExprId, Sum)> = None;
        for row in candidates {
            let Some(residual) = whole.residual(row) else { continue };
            let sum = solve(whole, residual, symbol, host);
            let solved = sum.solved;
            if solved || best.is_none() {
                best = Some((row, residual, sum));
            }
            if solved {
                break;
            }
        }
        if let Some((row, residual, sum)) = best {
            let source = whole.equation(row).cloned();
            let order = whole.rows[row].order;
            let balance = whole.is_balance(row);
            let from = From { residual, source, balance, differentiated: order > 0 };
            Self::describe_equation(whole, &mut found, from, sum, host);
        } else if let Some((residual, source)) = whole.combined(symbol) {
            let sum = solve(whole, residual, symbol, host);
            let from = From { residual, source, balance: false, differentiated: true };
            Self::describe_equation(whole, &mut found, from, sum, host);
        }
        if group.len() > 1 {
            found.group = Some(Self::linked(whole, &group, symbol, host));
        }
        found
    }

    #[inline]
    fn assignment(&self, symbol: usize, kept: &Kept, happened: &Happened) -> Assignment {
        let model = self.model.model();
        let time = kept.time;
        let moment = (time, kept.values.clone(), &*kept.parameters);
        let state = (&kept.system, &kept.mode);
        let list = Blame::default().find(self, state, moment, vec![symbol], happened);
        let (description, component, origin) = self.describe_blamed(&list).unwrap_or_else(|| {
            let origin = Origin::Generated {
                reason: "changes by the program".to_owned(),
                from: vec![model.name.clone()],
            };
            ("a change from outside".to_owned(), model.name.clone(), origin)
        });
        Assignment { description, component, origin, time }
    }

    /// Where the operator was written that gives a signal its value.
    #[inline]
    fn origin_of_signal(&self, symbol: usize) -> Option<Origin> {
        let runtime = self.model.runtime();
        let delays = runtime.delays.iter().map(|own| (own.of, &own.origin));
        let ramps = runtime.ramps.iter().map(|own| (own.output, &own.origin));
        let slews = runtime.slews.iter().map(|own| (own.output, &own.origin));
        let mut all = delays.chain(ramps).chain(slews);
        all.find(|(own, _)| own.index() == symbol).map(|(_, origin)| origin.clone())
    }

    #[inline]
    fn describe_equation(
        whole: &mut Whole,
        found: &mut ExplainedValue,
        from: From,
        sum: Sum,
        host: Option<rustscape_compile::Host>,
    ) {
        let From { residual, source, balance, differentiated } = from;
        let (component, text, origin) = match &source {
            Some(own) => {
                let text = whole.model.equation_text(own).filter(|text| !text.contains('#'));
                (owner(&whole.model, &own.owner), text, own.origin.clone())
            }
            None => (found.quantity.component.clone(), None, found.origin.clone()),
        };
        let readable = |whole: &Whole, id: ExprId| {
            whole.model.expression_text(id).filter(|text| !text.contains('#'))
        };
        for (id, holds) in conditions(whole, residual, host) {
            found.conditions.push(ActiveCondition { text: readable(whole, id), holds });
        }
        found.solved = sum.solved;
        let target = if sum.solved { found.value } else { 0.0 };
        found.remainder = target - sum.terms.iter().map(|own| own.1).sum::<f64>();
        for (id, value) in sum.terms {
            let symbols = whole.symbols(id);
            let mut variables: Vec<(String, f64)> = Vec::new();
            let mut parts: Vec<String> = Vec::new();
            let mut first = None;
            for symbol in symbols {
                let name = whole.name(symbol);
                parts.push(whole.model.component_of(name.trim_start_matches("der(")));
                if !name.contains('#') && variables.len() < NAMED {
                    first.get_or_insert_with(|| whole.origin(symbol).clone());
                    variables.push((name, whole.value(symbol)));
                }
            }
            parts.dedup();
            let component = match parts.as_slice() {
                [first, ..] if balance || parts.len() == 1 => first.clone(),
                _ => component.clone(),
            };
            let origin = first.unwrap_or_else(|| origin.clone());
            let text = readable(whole, id);
            found.terms.push(ValueTerm { text, value, component, variables, origin });
        }
        largest_first(&mut found.terms, |own| magnitude(own.value));
        found.equation = Some(ValueEquation { component, text, origin, differentiated });
    }

    /// Describes variables that are determined together.
    #[inline]
    fn linked(
        whole: &mut Whole,
        group: &[(usize, usize)],
        symbol: usize,
        host: Option<rustscape_compile::Host>,
    ) -> LinkedGroup {
        let names = group.iter().map(|(_, own)| whole.name(*own));
        let mut variables: Vec<String> = names.filter(|name| !name.contains('#')).collect();
        let count = variables.len();
        let own = whole.name(symbol);
        largest_first(&mut variables, |name| u64::from(*name == own));
        variables.truncate(NAMED);
        let shares = if group.len() > LARGEST { None } else { shares(whole, group, symbol, host) };
        LinkedGroup { variables, count, shares: shares.unwrap_or_default() }
    }
}

/// The equation that a value is explained by.
struct From {
    residual: ExprId,
    /// The equation of the model that it was made from.
    source: Option<Equation>,
    /// Whether it says that flows add up to zero.
    balance: bool,
    differentiated: bool,
}

/// What enters a group of equations at each component. The group is replaced by
/// the straight lines that fit it at this moment, and what these say without any
/// of the variables is what enters.
#[inline]
fn shares(
    whole: &mut Whole,
    group: &[(usize, usize)],
    symbol: usize,
    host: Option<rustscape_compile::Host>,
) -> Option<Vec<(String, f64)>> {
    let mut columns: Vec<Vec<usize>> = Vec::new();
    let mut slopes: Vec<f64> = Vec::new();
    let mut enters: Vec<f64> = Vec::new();
    for (row, _) in group {
        let residual = whole.residual(*row)?;
        let (mut list, mut sum) = (Vec::new(), 0.0);
        for (place, (_, own)) in group.iter().enumerate() {
            if !whole.contains(*row, *own) {
                continue;
            }
            let Some(slope) = whole.slope(residual, *own) else { continue };
            let slope = whole.evaluate(&[slope], host)[0];
            if !slope.is_finite() {
                return None;
            }
            list.push(place);
            slopes.push(slope);
            sum += slope * whole.value(*own);
        }
        columns.push(list);
        enters.push(sum);
    }
    // The equations are the columns here, so this solves the transposed system.
    let mut solver = solver(Pattern::new(&columns)).ok()?;
    solver.factor(&slopes).ok()?;
    let mut weights: Vec<f64> =
        group.iter().map(|(_, own)| if *own == symbol { 1.0 } else { 0.0 }).collect();
    solver.solve(&mut weights);
    let mut found: Vec<(String, f64)> = Vec::new();
    for (((row, _), weight), enters) in group.iter().zip(&weights).zip(&enters) {
        let share = weight * enters;
        let component = match whole.equation(*row) {
            Some(own) => owner(&whole.model, &own.owner),
            None => whole.model.name.clone(),
        };
        match found.iter_mut().find(|own| own.0 == component) {
            Some(own) => own.1 += share,
            None => found.push((component, share)),
        }
    }
    let largest = found.iter().fold(0.0_f64, |size, own| size.max(own.1.abs()));
    // Equations that only say how some variables differ leave the rest open.
    let sum: f64 = found.iter().map(|own| own.1).sum();
    let missing = (sum - whole.value(symbol)).abs();
    if !(largest.is_finite() && missing <= ACCURATE * largest.max(whole.value(symbol).abs())) {
        return None;
    }
    found.retain(|own| own.1.abs() > 1e-9 * largest);
    largest_first(&mut found, |own| magnitude(own.1));
    Some(found)
}

impl ExplainedValue {
    /// An answer without an equation.
    #[inline]
    fn plain(quantity: AskedVariable, time: f64, value: f64, origin: Origin) -> Self {
        Self {
            quantity,
            time,
            value,
            determination: Determination::Parameter,
            equation: None,
            solved: true,
            terms: Vec::new(),
            remainder: 0.0,
            conditions: Vec::new(),
            group: None,
            event: None,
            rate: None,
            origin,
        }
    }
}
