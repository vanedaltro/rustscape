//! Splits a model into scalar equations in scalar unknowns.

use std::collections::BTreeMap;

use rustscape_ir::{
    BinaryOp, Diagnostic, EnergyTerm, Environment, Equation, ExprId, Graph, HostId, Model, Op,
    Origin, ParameterId, Shape, Variable, VariableId, VariableKind,
};

use rustscape_units::Temperature;

use crate::compiled::Options;
use crate::fold::simplify;
use crate::hybrid::{AlternativeMap, Expanded, expand_operators};
use crate::runtime::{EnergyPlan, NominalSource, Runtime, Target};

/// A scalar quantity: one element of a variable, or a time derivative of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SymbolId(pub(crate) u32);

impl SymbolId {
    pub(crate) fn new(index: usize) -> Self {
        Self(u32::try_from(index).expect("fewer than 2^32 symbols"))
    }

    /// Position in tables that hold one entry for each symbol.
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }

    /// The symbol as an expression. Compiled graphs number their variables by
    /// symbol.
    pub(crate) fn expr(self, graph: &mut Graph) -> ExprId {
        graph.variable(VariableId::from_index(self.0), Shape::SCALAR)
    }

    pub(crate) fn of(op: &Op) -> Option<Self> {
        match op {
            Op::Variable(id) => Some(Self::new(id.index())),
            _ => None,
        }
    }
}

/// Where the value of a symbol comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    /// The equations.
    Unknown,
    /// Events; constant in between.
    Discrete,
    /// An operator that looks at the past, such as a delay.
    External,
    /// The user of the model.
    Input,
}

/// What is known about the time derivative of an input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputDerivative {
    /// The input changes only in steps, so its derivative is zero.
    Zero,
    /// The derivative is supplied together with the value.
    Supplied,
    /// The model sees a smoothed input that follows the given one with this
    /// time constant in seconds.
    Filtered(f64),
}

/// An input whose derivative may be needed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Input {
    pub name: String,
    pub origin: Origin,
    pub derivative: Option<InputDerivative>,
}

impl Input {
    fn missing(&self) -> Diagnostic {
        Diagnostic::error(
            "no-derivative",
            format!("this model needs the time derivative of input `{}`", self.name),
        )
        .at(&self.origin, "declared here")
        .help(
            "choose an option for this input: supply its derivative, filter it with a time \
             constant, or declare that it changes only in steps",
        )
    }
}

/// What a [`SymbolId`] stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Symbol {
    /// The variable of the model.
    pub variable: VariableId,
    /// The element of the variable, in row order.
    pub element: u32,
    /// How many times it is differentiated by time.
    pub order: u32,
    /// Where its value comes from.
    pub kind: SymbolKind,
}

/// All symbols and how they are related.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Symbols {
    pub list: Vec<Symbol>,
    /// Inputs by their model variable.
    pub inputs: BTreeMap<VariableId, Input>,
    /// Where the operators on the past are that give a variable its value.
    past: BTreeMap<VariableId, Origin>,
    next: Vec<Option<SymbolId>>,
    base: Vec<SymbolId>,
    /// The first symbol of each model variable.
    first: Vec<usize>,
}

impl Symbols {
    pub fn get(&self, id: SymbolId) -> Symbol {
        self.list[id.index()]
    }

    /// Adds an input that the model did not have. Its variable must be the last.
    pub fn add(&mut self, symbol: Symbol, input: Input) -> SymbolId {
        let id = SymbolId::new(self.list.len());
        self.first.push(id.index());
        self.inputs.insert(symbol.variable, input);
        self.base.push(id);
        self.next.push(None);
        self.list.push(symbol);
        id
    }

    /// The undifferentiated symbol.
    pub fn base(&self, id: SymbolId) -> SymbolId {
        self.base[id.index()]
    }

    /// The time derivative, if anything refers to it yet.
    pub fn next(&self, id: SymbolId) -> Option<SymbolId> {
        self.next[id.index()]
    }

    /// The time derivative, created if necessary.
    pub fn derivative(&mut self, id: SymbolId) -> SymbolId {
        if let Some(next) = self.next(id) {
            return next;
        }
        let new = SymbolId::new(self.list.len());
        let symbol = self.get(id);
        self.list.push(Symbol { order: symbol.order + 1, ..symbol });
        self.next.push(None);
        self.base.push(self.base(id));
        self.next[id.index()] = Some(new);
        new
    }

    /// Whether a symbol is constant between events, or why its derivative is
    /// not available.
    pub fn changes(&self, id: SymbolId) -> Result<bool, Diagnostic> {
        let symbol = self.get(id);
        match symbol.kind {
            SymbolKind::Unknown => Ok(true),
            SymbolKind::Discrete => Ok(false),
            SymbolKind::External => {
                let message = "this model needs the time derivative of a delayed or shaped signal";
                let mut error = Diagnostic::error("no-derivative", message)
                    .help("avoid using the signal directly in a constraint between states");
                if let Some(origin) = self.past.get(&symbol.variable) {
                    error = error.at(origin, "the signal is made here");
                }
                Err(error)
            }
            SymbolKind::Input => {
                let input = &self.inputs[&symbol.variable];
                match input.derivative {
                    Some(InputDerivative::Zero) => Ok(false),
                    Some(InputDerivative::Supplied) => Ok(true),
                    _ => Err(input.missing()),
                }
            }
        }
    }

    pub fn is_unknown(&self, id: SymbolId) -> bool {
        self.get(id).kind == SymbolKind::Unknown
    }

    pub fn find(&self, variable: VariableId, element: u32) -> SymbolId {
        SymbolId::new(self.first[variable.index()] + element as usize)
    }

    /// The name shown to users, such as `r.i`, `x[2]` or `der(x)`.
    pub fn name(&self, model: &Model, id: SymbolId) -> String {
        let symbol = self.get(id);
        let variable = &model.variables[symbol.variable.index()];
        let mut name = variable.name.clone();
        if !variable.shape.is_scalar() {
            let columns = variable.shape.columns;
            let (row, column) = (symbol.element / columns, symbol.element % columns);
            name = format!("{name}[{row}, {column}]");
        }
        (0..symbol.order).fold(name, |name, _| format!("der({name})"))
    }

    /// The unknowns in an expression, at any derivative order, sorted.
    pub fn unknowns(&self, graph: &Graph, root: ExprId) -> Vec<SymbolId> {
        let mut found: Vec<SymbolId> = graph
            .reachable(&[root])
            .into_iter()
            .filter_map(|id| SymbolId::of(graph.op(id)))
            .filter(|id| self.is_unknown(*id))
            .collect();
        found.sort_unstable();
        found
    }
}

/// A function that evaluates the host functions of a model.
pub type Host<'a> = &'a dyn Fn(HostId, &[f64]) -> f64;

/// Values at which compiled expressions are evaluated.
#[derive(Clone, Copy)]
pub struct Point<'a> {
    /// Simulation time in seconds.
    pub time: f64,
    /// A value for each symbol of the system.
    pub symbols: &'a [f64],
    /// A value for each adjustable parameter.
    pub parameters: &'a [f64],
    /// The host functions, if the model uses any.
    pub host: Option<Host<'a>>,
}

impl Environment<f64> for Point<'_> {
    fn atom(&self, _graph: &Graph, atom: &Op, _element: u32) -> f64 {
        let value = match atom {
            Op::Time => Some(self.time),
            Op::Variable(id) => self.symbols.get(id.index()).copied(),
            Op::Parameter(id) => self.parameters.get(id.index()).copied(),
            _ => None,
        };
        value.unwrap_or(f64::NAN)
    }

    fn call(&self, host: HostId, arguments: &[f64]) -> f64 {
        self.host.map_or(f64::NAN, |call| call(host, arguments))
    }
}

/// A scalar equation and the model equation it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Scalar {
    pub residual: ExprId,
    /// Position in the model, or `None` if the compiler added it.
    pub source: Option<usize>,
}

/// The scalar form of a model, for all modes.
#[derive(Debug)]
pub(crate) struct Base {
    /// The model, including equations made from operators.
    pub model: Model,
    pub graph: Graph,
    pub symbols: Symbols,
    pub equations: Vec<Scalar>,
    /// Model equations behind those scalar equations that depend on the mode of
    /// a chart.
    pub alternatives: AlternativeMap,
    /// For each chart, the conditions that each mode but the last is active.
    pub chart_conditions: Vec<Vec<ExprId>>,
    pub runtime: Runtime,
    /// Names and default values of adjustable parameters.
    pub adjustable: Vec<(String, f64)>,
}

/// The most values in the variables of a model. Each needs about a kilobyte to
/// compile.
const MOST_VALUES: usize = 2_000_000;

/// Refuses arrays that would fill the memory.
fn check_size(model: &Model) -> Result<(), Vec<Diagnostic>> {
    let own = model.variables.iter().map(|own| own.shape.count());
    let count = own.fold(0, usize::saturating_add);
    if count <= MOST_VALUES {
        return Ok(());
    }
    let text = format!("a model can have at most {MOST_VALUES} values in variables, not {count}");
    let mut message = Diagnostic::error("too-large", text);
    if let Some(largest) = model.variables.iter().max_by_key(|own| own.shape.count()) {
        message = message.at(&largest.origin, format!("the largest is {}", largest.shape));
    }
    Err(vec![message])
}

impl Base {
    pub fn new(model: &Model, options: &Options) -> Result<Self, Vec<Diagnostic>> {
        let conflicts = model.conflicting_updates();
        if !conflicts.is_empty() {
            return Err(conflicts);
        }
        check_size(model)?;
        let mut model = model.clone();
        let sources = resolve_nominals(&mut model, options);
        let inputs = declare_inputs(&mut model, options)?;
        let expanded = expand_operators(&mut model);
        let mut symbols = symbols(&model, &expanded.external);
        symbols.inputs = inputs.list;
        let mut graph = Graph::default();
        let (parameters, adjustable) = parameters(&model, &mut graph, &options.adjustable)?;
        let mut base = Self {
            model,
            graph,
            symbols,
            equations: Vec::new(),
            alternatives: AlternativeMap::new(),
            chart_conditions: Vec::new(),
            runtime: Runtime { nominal_sources: sources, ..Runtime::default() },
            adjustable,
        };
        for (name, variable) in inputs.names {
            base.runtime.inputs.insert(name, base.symbols.find(variable, 0));
        }

        let mut roots = Vec::new();
        for (index, equation) in base.model.equations.iter().enumerate() {
            for residual in base.model.graph.elements(equation.residual) {
                roots.push((residual, index));
            }
        }
        let source: Vec<ExprId> = roots.iter().map(|(root, _)| *root).collect();
        let residuals = base.import(&source, &parameters)?;
        base.equations = residuals
            .into_iter()
            .zip(roots)
            .map(|(residual, (_, index))| Scalar { residual, source: Some(index) })
            .collect();
        base.add_charts(&parameters)?;
        base.plan(&expanded, &parameters)?;
        Ok(base)
    }

    /// Prepares everything outside the equations.
    fn plan(&mut self, expanded: &Expanded, parameters: &[ExprId]) -> Result<(), Vec<Diagnostic>> {
        for index in 0..self.model.initial_equations.len() {
            let residual = self.model.initial_equations[index].residual;
            for residual in self.model.graph.elements(residual) {
                let residual = self.import(&[residual], parameters)?[0];
                self.runtime.initial_equations.push((residual, index));
            }
        }
        for (index, variable) in (0..).zip(self.model.variables.clone()) {
            let Some(initial) = variable.initial else { continue };
            let value = self.import(&[initial.value], parameters)?[0];
            for element in (0..).take(variable.shape.count()) {
                let symbol = self.symbols.find(VariableId::from_index(index), element);
                self.runtime.targets.push(Target { symbol, value, priority: initial.priority });
            }
        }
        self.plan_hybrid(expanded, parameters)?;
        self.plan_checks(parameters)?;
        // Last, because the number of symbols must not change any more.
        for term in self.model.energies.clone() {
            let mut wanted = vec![self.model.graph.elements(term.value)[0]];
            wanted.extend(&term.waves);
            let mut rates: Vec<SymbolId> = Vec::new();
            let mut waves = self.import_with(&wanted, parameters, |symbols, symbol| {
                let known = rates.iter().position(|other| *other == symbol);
                let place = known.unwrap_or_else(|| {
                    rates.push(symbol);
                    rates.len() - 1
                });
                Ok(Some(SymbolId::new(symbols.list.len() + place)))
            })?;
            let value = waves.remove(0);
            let EnergyTerm { owner, kind, origin, .. } = term;
            self.runtime.energies.push(EnergyPlan { owner, kind, value, waves, rates, origin });
        }
        Ok(())
    }

    /// Copies expressions from the model, replacing elements and derivatives
    /// by symbols and parameters by their values.
    pub(crate) fn import(
        &mut self,
        roots: &[ExprId],
        parameters: &[ExprId],
    ) -> Result<Vec<ExprId>, Vec<Diagnostic>> {
        self.import_with(roots, parameters, |symbols, symbol| {
            Ok(symbols.changes(symbol)?.then(|| symbols.derivative(symbol)))
        })
    }

    /// Like [`Base::import`]. `rate` tells what stands for the derivative of a
    /// symbol, or `None` for zero.
    fn import_with(
        &mut self,
        roots: &[ExprId],
        parameters: &[ExprId],
        mut rate: impl FnMut(&mut Symbols, SymbolId) -> Result<Option<SymbolId>, Diagnostic>,
    ) -> Result<Vec<ExprId>, Vec<Diagnostic>> {
        let source = &self.model.graph;
        let symbols = &mut self.symbols;
        let mut errors = Vec::new();
        let copies = self.graph.rewrite_from(source, roots, |graph, op, old| {
            let (atom, element) = match source.op(old) {
                Op::Element(atom, element) => (*atom, *element),
                _ => (old, 0),
            };
            match source.op(atom) {
                Op::Variable(id) => Some(symbols.find(*id, element).expr(graph)),
                Op::Previous(of) => {
                    let Op::Variable(id) = source.op(*of) else { return None };
                    Some(symbols.find(*id, element).expr(graph))
                }
                Op::Derivative(of) => {
                    let Op::Variable(id) = source.op(*of) else { return None };
                    let symbol = symbols.find(*id, element);
                    match rate(symbols, symbol) {
                        Ok(Some(rate)) => Some(rate.expr(graph)),
                        Ok(None) => Some(graph.constant(0.0)),
                        Err(error) => {
                            errors.push(error);
                            Some(graph.constant(f64::NAN))
                        }
                    }
                }
                Op::Parameter(id) => Some(parameters[id.index()]),
                _ => simplify(graph, op),
            }
        });
        if errors.is_empty() { Ok(copies) } else { Err(errors) }
    }
}

/// Fills in the typical size of every variable and says where it came from.
fn resolve_nominals(model: &mut Model, options: &Options) -> Vec<NominalSource> {
    let mut sources = Vec::new();
    for variable in &mut model.variables {
        let entry =
            options.nominals.iter().find(|(_, unit)| unit.dimension() == variable.unit.dimension());
        let (size, source) = match (variable.nominal, entry) {
            (Some(size), _) => (size, NominalSource::Variable),
            (None, Some((size, unit))) => {
                (unit.to_si(*size, Temperature::Difference), NominalSource::Table)
            }
            (None, None) => (variable.unit.scale(), NominalSource::Unit),
        };
        let valid = size.is_finite() && size > 0.0;
        variable.nominal = Some(if valid { size } else { 1.0 });
        sources.push(source);
    }
    sources
}

struct Inputs {
    list: BTreeMap<VariableId, Input>,
    /// The variable that receives the value given for each name.
    names: Vec<(String, VariableId)>,
}

/// Finds the inputs of a model and adds the filters that were asked for.
fn declare_inputs(model: &mut Model, options: &Options) -> Result<Inputs, Vec<Diagnostic>> {
    let mut inputs = Inputs { list: BTreeMap::new(), names: Vec::new() };
    let mut errors = Vec::new();
    for name in options.input_derivatives.keys() {
        let found = model.variable(name).map(|id| model.variables[id.index()].kind);
        if found != Some(VariableKind::Input) {
            errors.push(Diagnostic::error("unknown-name", format!("there is no input `{name}`")));
        }
    }
    for (index, variable) in (0..).zip(model.variables.clone()) {
        if variable.kind != VariableKind::Input {
            continue;
        }
        let (name, origin) = (variable.name.clone(), variable.origin.clone());
        let mut id = VariableId::from_index(index);
        let analog = &model.analog;
        if analog.noises.iter().any(|noise| noise.variable == id)
            || analog.stimuli.iter().any(|stimulus| stimulus.variable == id)
        {
            // Small-signal analyses supply it together with the value.
            let derivative = Some(InputDerivative::Supplied);
            inputs.list.insert(id, Input { name, origin, derivative });
            continue;
        }
        let mut derivative = options.input_derivatives.get(&name).copied();
        if let Some(InputDerivative::Filtered(time)) = derivative {
            if !(time.is_finite() && time > 0.0) {
                let text = format!("the filter time of input `{name}` must be positive");
                errors
                    .push(Diagnostic::error("invalid-setting", text).at(&origin, "declared here"));
            }
            let smooth = model.graph.variable(id, Shape::SCALAR);
            model.variables[id.index()].kind = VariableKind::Continuous;
            model.variables[id.index()].initial = None;
            let last = u32::try_from(model.variables.len()).expect("fewer than 2^32 variables");
            id = VariableId::from_index(last);
            let given = model.graph.variable(id, Shape::SCALAR);
            model.variables.push(Variable { name: format!("{name}#given"), ..variable });
            // The name of a filtered input still refers to what the model sees.
            let rate = model.graph.derivative(smooth);
            let time = model.graph.constant(time);
            let step = model.graph.binary(BinaryOp::Multiply, time, rate);
            let sum = model.graph.binary(BinaryOp::Add, step, smooth);
            let owner = name.clone();
            let residual = model.graph.binary(BinaryOp::Subtract, sum, given);
            model.equations.push(Equation { owner, residual, origin: origin.clone() });
            let owner = name.clone();
            let residual = model.graph.binary(BinaryOp::Subtract, smooth, given);
            model.initial_equations.push(Equation { owner, residual, origin: origin.clone() });
            derivative = Some(InputDerivative::Zero);
        }
        inputs.names.push((name.clone(), id));
        inputs.list.insert(id, Input { name, origin, derivative });
    }
    if errors.is_empty() { Ok(inputs) } else { Err(errors) }
}

/// Replaces parameters by numbers, except adjustable ones and those that need
/// a host function. Returns an expression for each parameter.
#[allow(clippy::type_complexity)]
fn parameters(
    model: &Model,
    graph: &mut Graph,
    adjustable: &[String],
) -> Result<(Vec<ExprId>, Vec<(String, f64)>), Vec<Diagnostic>> {
    let mut errors = Vec::new();
    let mut used_by_structure = vec![false; model.parameters.len()];
    for (index, parameter) in model.parameters.iter().enumerate().rev() {
        used_by_structure[index] |= parameter.structural;
        if let Some(value) = parameter.value.filter(|_| used_by_structure[index]) {
            for id in model.graph.reachable(&[value]) {
                if let Op::Parameter(id) = model.graph.op(id) {
                    used_by_structure[id.index()] = true;
                }
            }
        }
    }
    for name in adjustable {
        match model.parameter(name) {
            None => errors.push(Diagnostic::error(
                "unknown-name",
                format!("there is no parameter `{name}` to make adjustable"),
            )),
            Some(id) if used_by_structure[id.index()] => errors.push(
                Diagnostic::error("not-adjustable", format!("`{name}` cannot be adjustable"))
                    .at(&model.parameters[id.index()].origin, "decides the shape of the model")
                    .help("changing it would change which equations exist; compile again instead"),
            ),
            Some(_) => {}
        }
    }
    let mut values: Vec<ExprId> = Vec::new();
    let mut defaults: Vec<(String, f64)> = Vec::new();
    // The default values, for adjustable parameters that others depend on.
    let mut numbers: Vec<ExprId> = Vec::new();
    for parameter in &model.parameters {
        let copy = |graph: &mut Graph, known: &[ExprId]| {
            let value = parameter.value?;
            let mut complete = true;
            let copy = graph.rewrite_from(&model.graph, &[value], |graph, op, _| match op {
                Op::Parameter(id) => {
                    let value = known.get(id.index()).copied();
                    complete &= value.is_some();
                    Some(value.unwrap_or_else(|| graph.constant(f64::NAN)))
                }
                _ => simplify(graph, op),
            })[0];
            complete.then_some(copy)
        };
        let (Some(value), Some(number)) = (copy(graph, &values), copy(graph, &numbers)) else {
            errors.push(
                Diagnostic::error(
                    "no-value",
                    format!("parameter `{}` has no value or depends on itself", parameter.name),
                )
                .at(&parameter.origin, "declared here"),
            );
            return Err(errors);
        };
        numbers.push(number);
        if adjustable.contains(&parameter.name) {
            let default = graph.as_constant(number).unwrap_or(f64::NAN);
            let index = u32::try_from(defaults.len()).expect("fewer than 2^32 parameters");
            defaults.push((parameter.name.clone(), default));
            values.push(graph.parameter(ParameterId::from_index(index)));
        } else {
            values.push(value);
        }
    }
    if errors.is_empty() { Ok((values, defaults)) } else { Err(errors) }
}

fn symbols(model: &Model, external: &[VariableId]) -> Symbols {
    let mut symbols = Symbols {
        list: Vec::new(),
        inputs: BTreeMap::new(),
        past: BTreeMap::new(),
        next: Vec::new(),
        base: Vec::new(),
        first: Vec::new(),
    };
    for (index, variable) in (0..).zip(&model.variables) {
        let id = VariableId::from_index(index);
        symbols.first.push(symbols.list.len());
        let kind = match variable.kind {
            VariableKind::Discrete => SymbolKind::Discrete,
            VariableKind::Input => SymbolKind::Input,
            VariableKind::Continuous if external.contains(&id) => SymbolKind::External,
            VariableKind::Continuous => SymbolKind::Unknown,
        };
        if kind == SymbolKind::External {
            symbols.past.insert(id, variable.origin.clone());
        }
        for element in (0..).take(variable.shape.count()) {
            symbols.base.push(SymbolId::new(symbols.list.len()));
            symbols.next.push(None);
            symbols.list.push(Symbol { variable: id, element, order: 0, kind });
        }
    }
    symbols
}
