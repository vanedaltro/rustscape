//! Linear models of small changes around a point.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustscape_compile::{CompiledModel, Symbol, SymbolKind};
use rustscape_ir::{Diagnostic, ExprId, VariableId};
use rustscape_solve::{Moment, Simulator};

use crate::experiment::check_name;
use crate::gradient::{Atom, gradients};
use crate::matrix::SparseMatrix;
use crate::names::{Channel, si_unit};
use crate::point::{describe, moment};
use crate::reduce::Reduced;
use crate::threshold::boundaries;
use crate::{Outcome, error, warning};

/// A signal that a linear model sees some time later.
///
/// It belongs to one row of the descriptor form, whose right side gains the
/// listed terms as they were `seconds` ago.
#[derive(Debug, Clone, PartialEq)]
pub struct DelayedTerms {
    /// The row.
    pub row: usize,
    /// How long ago, in seconds.
    pub seconds: f64,
    /// Variables with their factors.
    pub variables: Vec<(usize, f64)>,
    /// Time derivatives of variables with their factors.
    pub rates: Vec<(usize, f64)>,
    /// Inputs with their factors.
    pub inputs: Vec<(usize, f64)>,
}

/// How small changes of outputs follow small changes of inputs, in descriptor
/// form:
///
/// ```text
/// E dx/dt = A x + B u
///       y = C x + D u
/// ```
///
/// Here `x` holds all variables of the model, and `x`, `u` and `y` are
/// differences from the point, in SI units. This form always exists; see
/// [`Linear::state_space`] for the reduced one.
#[derive(Debug, Clone)]
pub struct Linear {
    /// What can be changed, in the order that was asked for.
    pub inputs: Vec<Channel>,
    /// What is observed, in the order that was asked for.
    pub outputs: Vec<Channel>,
    /// The variables `x`.
    pub variables: Vec<Channel>,
    /// Factors of the time derivatives. This matrix is singular if there are
    /// algebraic equations.
    pub e: SparseMatrix,
    /// Factors of the variables.
    pub a: SparseMatrix,
    /// Factors of the inputs in the equations.
    pub b: SparseMatrix,
    /// Factors of the variables in the outputs.
    pub c: SparseMatrix,
    /// Factors of the inputs in the outputs.
    pub d: SparseMatrix,
    /// Terms that act with a delay.
    pub delays: Vec<DelayedTerms>,
    /// What to know about the point, such as conditions on their threshold.
    pub warnings: Vec<Diagnostic>,
    pub(crate) reduced: Outcome<Reduced>,
}

/// Identifies a symbol: variable, element and order of the derivative.
type Key = (VariableId, u32, u32);

fn key(symbol: &Symbol) -> Key {
    (symbol.variable, symbol.element, symbol.order)
}

/// Collects the descriptor form.
struct Assembly<'a> {
    model: &'a CompiledModel,
    /// The chosen inputs.
    drives: Vec<Atom>,
    symbols: HashMap<Key, usize>,
    /// The column of each symbol that has one.
    columns: BTreeMap<usize, usize>,
    variables: Vec<Channel>,
    rows: usize,
    /// The row of the first equation of the model.
    first: usize,
    e: Vec<(usize, usize, f64)>,
    a: Vec<(usize, usize, f64)>,
    b: Vec<(usize, usize, f64)>,
}

/// The parts of a derivative that belong to variables, rates and inputs.
#[derive(Default)]
struct Terms {
    variables: Vec<(usize, f64)>,
    rates: Vec<(usize, f64)>,
    inputs: Vec<(usize, f64)>,
}

impl<'a> Assembly<'a> {
    fn new(model: &'a CompiledModel, drives: Vec<Atom>) -> Self {
        let info = |k: usize| model.symbol_info(model.symbol_at(k));
        let symbols = (0..model.symbol_count()).map(|k| (key(&info(k)), k)).collect();
        Self {
            model,
            drives,
            symbols,
            columns: BTreeMap::new(),
            variables: Vec::new(),
            rows: 0,
            first: 0,
            e: Vec::new(),
            a: Vec::new(),
            b: Vec::new(),
        }
    }

    fn info(&self, symbol: usize) -> Symbol {
        self.model.symbol_info(self.model.symbol_at(symbol))
    }

    /// The symbol that this one is the time derivative of.
    fn before(&self, symbol: usize) -> Option<usize> {
        let info = self.info(symbol);
        let order = info.order.checked_sub(1)?;
        self.symbols.get(&(info.variable, info.element, order)).copied()
    }

    /// Whether the time derivative of a symbol is a symbol too.
    fn has_rate(&self, symbol: usize) -> bool {
        let info = self.info(symbol);
        self.symbols.contains_key(&(info.variable, info.element, info.order + 1))
    }

    fn add_column(&mut self, symbol: usize) -> usize {
        if let Some(column) = self.columns.get(&symbol) {
            return *column;
        }
        self.variables.push(symbol_channel(self.model, symbol));
        self.columns.insert(symbol, self.variables.len() - 1);
        self.variables.len() - 1
    }

    /// Chooses the variables, with the equations that make derivatives of
    /// variables equal to others.
    fn add_variables(&mut self, outputs: &[usize]) {
        let drives = |own: &Self, symbol: usize| {
            let mut first = symbol;
            while let Some(before) = own.before(first) {
                first = before;
            }
            own.drives.contains(&Atom::Symbol(first))
        };
        for symbol in 0..self.model.symbol_count() {
            let info = self.info(symbol);
            let own = match info.kind {
                SymbolKind::Unknown => {
                    info.order == 0 || self.has_rate(symbol) || outputs.contains(&symbol)
                }
                SymbolKind::Input => {
                    (info.order > 0 || self.has_rate(symbol)) && drives(self, symbol)
                }
                SymbolKind::Discrete | SymbolKind::External => false,
            };
            if own {
                self.add_column(symbol);
            }
        }
        for delay in &self.model.runtime().delays {
            self.add_column(delay.output.index());
        }
        let own: Vec<(usize, usize)> = self.columns.iter().map(|(s, c)| (*s, *c)).collect();
        for (symbol, column) in own {
            if let Some(before) = self.before(symbol).and_then(|s| self.columns.get(&s).copied()) {
                self.e.push((self.rows, before, 1.0));
                self.a.push((self.rows, column, 1.0));
                self.rows += 1;
            } else if let Some(input) = self.drive(Atom::Symbol(symbol)) {
                self.a.push((self.rows, column, -1.0));
                self.b.push((self.rows, input, 1.0));
                self.rows += 1;
            }
        }
    }

    fn drive(&self, atom: Atom) -> Option<usize> {
        self.drives.iter().position(|drive| *drive == atom)
    }

    /// Sorts derivatives by what they belong to. Everything else is constant.
    fn terms(&self, slopes: &[(Atom, f64)]) -> Terms {
        let mut terms = Terms::default();
        for &(atom, slope) in slopes {
            if let Some(input) = self.drive(atom) {
                terms.inputs.push((input, slope));
                continue;
            }
            let Atom::Symbol(symbol) = atom else { continue };
            if let Some(column) = self.columns.get(&symbol) {
                terms.variables.push((*column, slope));
            } else if let Some(column) = self.before(symbol).and_then(|s| self.columns.get(&s)) {
                terms.rates.push((*column, slope));
            }
        }
        terms
    }

    /// Adds `slopes * changes = 0`.
    fn add_equation(&mut self, slopes: &[(Atom, f64)]) {
        let Terms { variables, rates, inputs } = self.terms(slopes);
        let row = self.rows;
        self.a.extend(variables.into_iter().map(|(column, slope)| (row, column, -slope)));
        self.e.extend(rates.into_iter().map(|(column, slope)| (row, column, slope)));
        self.b.extend(inputs.into_iter().map(|(input, slope)| (row, input, -slope)));
        self.rows += 1;
    }

    /// Names the equations that have no finite slope at this point.
    fn undefined(&self, run: &Simulator, moment: &Moment) -> Vec<Diagnostic> {
        let sources = self.model.sources(moment.mode());
        let entries = self.e.iter().chain(&self.a).chain(&self.b);
        let rows: BTreeSet<usize> =
            entries.filter(|(_, _, value)| !value.is_finite()).map(|(row, ..)| *row).collect();
        let explain = |row: usize| {
            let source = row.checked_sub(self.first).and_then(|k| *sources.get(k)?);
            let (owner, text, origin) = describe(run, source, &[]);
            error(format!("an equation of `{owner}` has no finite slope at this point"))
                .at(&origin, text)
                .help("linearise a point nearby, where small changes have small effects")
        };
        rows.into_iter().take(3).map(explain).collect()
    }

    fn add_delays(&mut self, moment: &Moment) -> Outcome<Vec<DelayedTerms>> {
        let plans = &self.model.runtime().delays;
        let roots: Vec<ExprId> = plans.iter().map(|plan| plan.input).collect();
        let times: Vec<ExprId> = plans.iter().map(|plan| plan.delay).collect();
        let (graph, hosts) = (self.model.graph(), &self.model.model().hosts);
        let found = gradients(moment, graph, &roots, hosts, |_| true)?;
        let times = moment.evaluate(graph, &times);
        let mut delays = Vec::new();
        for ((plan, slopes), seconds) in plans.iter().zip(&found.slopes).zip(times) {
            let Terms { variables, rates, inputs } = self.terms(slopes);
            let own = self.columns[&plan.output.index()];
            self.a.push((self.rows, own, -1.0));
            delays.push(DelayedTerms { row: self.rows, seconds, variables, rates, inputs });
            self.rows += 1;
        }
        Ok(delays)
    }
}

/// The name and unit of a symbol of the compiled model.
pub(crate) fn symbol_channel(model: &CompiledModel, symbol: usize) -> Channel {
    let id = model.symbol_at(symbol);
    let info = model.symbol_info(id);
    let unit = &model.model().variables[info.variable.index()].unit;
    Channel { name: model.name(id), unit: si_unit(unit, info.order) }
}

/// Finds inputs of the model and adjustable parameters.
fn find_drives(model: &CompiledModel, names: &[&str]) -> Outcome<(Vec<Atom>, Vec<Channel>)> {
    let (mut drives, mut channels, mut errors) = (Vec::new(), Vec::new(), Vec::new());
    for name in names {
        if let Err(message) = check_name(model, name) {
            errors.push(message);
        } else if let Some(symbol) = model.runtime().inputs.get(*name) {
            drives.push(Atom::Symbol(symbol.index()));
            channels.push(symbol_channel(model, symbol.index()));
        } else if let Some(position) = model.adjustable().iter().position(|(own, _)| own == name) {
            drives.push(Atom::Parameter(position));
            channels.push(parameter_channel(model, name));
        }
        if drives.last().is_some_and(|last| drives[..drives.len() - 1].contains(last)) {
            errors.push(error(format!("`{name}` is an input more than once")));
        }
    }
    if errors.is_empty() { Ok((drives, channels)) } else { Err(errors) }
}

/// The name and unit of an adjustable parameter.
pub(crate) fn parameter_channel(model: &CompiledModel, name: &str) -> Channel {
    let own = model.model();
    let unit = own.parameter(name).map(|id| &own.parameters[id.index()].unit);
    let unit = unit.map_or_else(rustscape_units::Unit::one, |unit| si_unit(unit, 0));
    Channel { name: name.to_owned(), unit }
}

/// Warns about operators whose output does not follow small changes.
fn held_signals(run: &Simulator, moment: &Moment) -> Vec<Diagnostic> {
    let (model, runtime) = (run.model(), run.model().runtime());
    let mut warnings = Vec::new();
    for ramp in &runtime.ramps {
        let name = model.name(ramp.output);
        let text = format!("`{name}` follows steps in ramps, which has no linear equivalent");
        warnings.push(warning(text).at(&ramp.origin, "taken as constant"));
    }
    for slew in &runtime.slews {
        if moment.values()[slew.limited.index()] != 0.0 {
            let name = model.name(slew.output);
            let text = format!("`{name}` changes at its largest rate");
            let place = "taken as independent of its input";
            warnings.push(warning(text).at(&slew.origin, place));
        }
    }
    warnings
}

/// Linearises a model at the current moment of a run.
///
/// Inputs are inputs of the model or adjustable parameters. Outputs are
/// variables, inputs, or derivatives that the model uses, such as `der(x)`.
/// Discrete variables stay as they are.
///
/// A model that was compiled to take derivatives of inputs as zero keeps that
/// here: such a derivative adds nothing to the response.
///
/// The point need not be one of rest. Around a moving point the result says
/// how small differences develop at first.
///
/// # Errors
///
/// Fails if the run has not started or not gone on since an input or parameter
/// was changed, a name is unknown, or an equation has no
/// finite slope at this point, such as a square root at zero.
pub fn linearise(run: &Simulator, inputs: &[&str], outputs: &[&str]) -> Outcome<Linear> {
    let linear = assemble(run, inputs, outputs);
    // A function that failed explains whatever is wrong with the slopes.
    run.check_host()?;
    linear
}

fn assemble(run: &Simulator, inputs: &[&str], outputs: &[&str]) -> Outcome<Linear> {
    let moment = moment(run)?;
    if !run.is_current() {
        let text = "an input or parameter was changed, but the run has not gone on since";
        return Err(vec![error(text).help("advance it a little, or start again with the change")]);
    }
    let model = run.model();
    let (drives, inputs) = find_drives(model, inputs)?;
    let mut observed = Vec::new();
    let mut errors = Vec::new();
    for name in outputs {
        match run.symbol(name) {
            Some(symbol) => observed.push(symbol),
            None => errors.push(
                error(format!("there is no variable `{name}`"))
                    .help("only derivatives that the equations contain can be named"),
            ),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let mut assembly = Assembly::new(model, drives.clone());
    assembly.add_variables(&observed);
    let (graph, roots) = model.equations(moment.mode());
    let found = gradients(&moment, &graph, &roots, &model.model().hosts, |_| true)?;
    assembly.first = assembly.rows;
    found.slopes.iter().for_each(|slopes| assembly.add_equation(slopes));
    let delays = assembly.add_delays(&moment)?;
    let errors = assembly.undefined(run, &moment);
    if !errors.is_empty() {
        return Err(errors);
    }

    let mut warnings = boundaries(run, &moment)?;
    warnings.extend(held_signals(run, &moment));
    let (size, drive_count) = (assembly.variables.len(), drives.len());
    let mut c = SparseMatrix::new(observed.len(), size);
    let mut d = SparseMatrix::new(observed.len(), drive_count);
    for (row, symbol) in observed.iter().enumerate() {
        if let Some(input) = assembly.drive(Atom::Symbol(*symbol)) {
            d.entries.push((row, input, 1.0));
        } else if let Some(column) = assembly.columns.get(symbol) {
            c.entries.push((row, *column, 1.0));
        } else {
            let text = format!("`{}` does not follow small changes", outputs[row]);
            warnings.push(warning(text).help("it changes only at events or from outside"));
        }
    }
    if assembly.rows != size {
        let text = format!("{size} variables have {} equations", assembly.rows);
        return Err(vec![error(text)]);
    }
    let mut linear = Linear {
        inputs,
        outputs: observed.iter().map(|symbol| symbol_channel(model, *symbol)).collect(),
        variables: assembly.variables,
        e: SparseMatrix { rows: size, columns: size, entries: assembly.e },
        a: SparseMatrix { rows: size, columns: size, entries: assembly.a },
        b: SparseMatrix { rows: size, columns: drive_count, entries: assembly.b },
        c,
        d,
        delays,
        warnings,
        reduced: Err(Vec::new()),
    };
    linear.reduced = Reduced::new(run, &moment, &drives, &observed)
        .and_then(|reduced| reduced.check(&linear).map(|()| reduced));
    Ok(linear)
}
