//! The variables of a unit.

use std::collections::HashSet;

use rustscape_compile::{CompiledModel, SymbolId, SymbolKind};
use rustscape_ir::Diagnostic;
use rustscape_units::Unit;

use crate::package::{Package, States};
use crate::standard::{Causality, Initial, Variability};

/// What a variable of a unit stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Time,
    /// A variable or derivative of the model.
    Symbol(SymbolId),
    /// An input by its position.
    Input(usize),
    /// How fast an input changes.
    Rate(usize),
    /// An adjustable parameter by its position.
    Parameter(usize),
    State(usize),
    /// The derivative of a state.
    Slope(usize),
    Indicator(usize),
}

/// One variable. Its number for other tools is its position.
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub description: Option<String>,
    /// The declared unit, and how often its quantity is differentiated by time.
    pub unit: (Unit, u32),
    pub place: Place,
    pub causality: Causality,
    pub variability: Variability,
    pub initial: Option<Initial>,
    pub start: Option<f64>,
    pub nominal: Option<f64>,
    /// The variable whose derivative it is.
    pub derivative: Option<usize>,
}

impl Entry {
    fn local(name: String, unit: (Unit, u32), place: Place) -> Self {
        Self {
            name,
            description: None,
            unit,
            place,
            causality: Causality::Local,
            variability: Variability::Continuous,
            initial: Some(Initial::Calculated),
            start: None,
            nominal: None,
            derivative: None,
        }
    }

    fn given(name: String, unit: (Unit, u32), place: Place, start: f64) -> Self {
        let causality = Causality::Input;
        let start = Some(start);
        Self { causality, initial: None, start, ..Self::local(name, unit, place) }
    }

    /// Whether the unit must be asked for its value at the start.
    pub fn is_calculated(&self) -> bool {
        matches!(self.initial, Some(Initial::Approx | Initial::Calculated))
    }
}

/// All variables, and which of them have a role in Model Exchange.
#[derive(Debug, Clone)]
pub struct Interface {
    pub entries: Vec<Entry>,
    /// The state and its derivative.
    pub states: Vec<(usize, usize)>,
    pub indicators: Vec<usize>,
    /// The names of the inputs.
    pub inputs: Vec<String>,
}

impl Interface {
    /// Lists the variables of a compiled package. The result is the same
    /// wherever this happens.
    pub fn new(
        model: &CompiledModel,
        package: &Package,
        start_of_input: impl Fn(&str) -> f64,
    ) -> Result<Self, Vec<Diagnostic>> {
        let mut list = List::default();
        list.add(Entry {
            causality: Causality::Independent,
            initial: None,
            description: Some("Simulation time".to_owned()),
            ..Entry::local("time".to_owned(), (second(), 0), Place::Time)
        });
        let ir = model.model();
        for (k, (name, value)) in model.adjustable().iter().enumerate() {
            let unit = ir.parameter(name).map(|id| ir.parameters[id.index()].unit.clone());
            list.add(Entry {
                causality: Causality::Parameter,
                variability: Variability::Tunable,
                initial: Some(Initial::Exact),
                start: Some(*value),
                ..Entry::local(
                    name.clone(),
                    (unit.unwrap_or_else(Unit::one), 0),
                    Place::Parameter(k),
                )
            });
        }
        let inputs: Vec<String> = model.runtime().inputs.keys().cloned().collect();
        for (k, (name, id)) in model.runtime().inputs.iter().enumerate() {
            let unit = unit_of(model, *id);
            let start = start_of_input(name);
            list.add(Entry::given(name.clone(), unit.clone(), Place::Input(k), start));
            if package.compiler.is_rate_supplied(name) {
                let rate = format!("der({name})");
                list.add(Entry::given(rate, (unit.0, unit.1 + 1), Place::Rate(k), 0.0));
            }
        }
        list.add_symbols(model, package);
        let mut found =
            Self { entries: list.entries, states: Vec::new(), indicators: Vec::new(), inputs };
        found.choose_outputs(model, package)?;
        if let Some(states) = &package.exchange {
            found.add_states(states);
        }
        Ok(found)
    }

    /// Marks outputs. A variable with several elements is named as a whole or by
    /// one of them.
    fn choose_outputs(
        &mut self,
        model: &CompiledModel,
        package: &Package,
    ) -> Result<(), Vec<Diagnostic>> {
        let mut errors = Vec::new();
        for output in &package.outputs {
            let mut any = false;
            for entry in &mut self.entries {
                let Place::Symbol(id) = entry.place else { continue };
                let info = model.symbol_info(id);
                let whole = &model.model().variables[info.variable.index()].name;
                // What alternates is given by the parts of its amplitude.
                let divided = model.phasors().is_some_and(|phasors| {
                    let name = phasors.original_name(info.variable, &entry.name);
                    let whole = phasors.part(info.variable).map(|part| &part.name);
                    name.as_ref() == Some(output) || (info.order == 0 && whole == Some(output))
                });
                if entry.name == *output || (info.order == 0 && whole == output) || divided {
                    entry.causality = Causality::Output;
                    any = true;
                }
            }
            if !any {
                let text = format!("there is no variable `{output}` that could be an output");
                errors.push(Diagnostic::error("unknown-name", text));
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.name == name)
    }

    fn add_states(&mut self, states: &States) {
        let mut list = List::from(std::mem::take(&mut self.entries));
        for (k, name) in states.names.iter().enumerate() {
            let rate = format!("der({name})");
            let known = |name: &str| {
                let entries = list.entries.iter();
                let mut own = entries.enumerate().filter(|_| !states.numbered);
                own.find(|(_, entry)| entry.name == name && matches!(entry.place, Place::Symbol(_)))
                    .map(|(position, _)| position)
            };
            let (state, slope) = (known(name), known(&rate));
            let state = state.unwrap_or_else(|| {
                let text = "A state for Model Exchange. What it stands for can change at events. \
                     Not used in Co-Simulation.";
                list.add(Entry {
                    description: Some(text.to_owned()),
                    ..Entry::local(name.clone(), (Unit::one(), 0), Place::State(k))
                })
            });
            let slope = slope.unwrap_or_else(|| {
                let (unit, order) = list.entries[state].unit.clone();
                let unit = (unit, order + u32::from(!states.numbered));
                list.add(Entry::local(rate, unit, Place::Slope(k)))
            });
            list.entries[slope].derivative = Some(state);
            self.states.push((state, slope));
        }
        for k in 0..states.indicators {
            let name = format!("indicator({})", k + 1);
            let text = "Changes its sign where an event is necessary. Not used in Co-Simulation.";
            self.indicators.push(list.add(Entry {
                description: Some(text.to_owned()),
                ..Entry::local(name, (Unit::one(), 0), Place::Indicator(k))
            }));
        }
        self.entries = list.entries;
    }

    /// Outputs, in order.
    pub fn outputs(&self) -> impl Iterator<Item = usize> {
        let numbered = self.entries.iter().enumerate();
        numbered.filter(|(_, entry)| entry.causality == Causality::Output).map(|(k, _)| k)
    }

    /// The number of a variable by its name.
    pub fn find(&self, name: &str) -> Option<u32> {
        self.position(name).and_then(|position| u32::try_from(position).ok())
    }
}

/// Variables whose names are all different.
#[derive(Default)]
struct List {
    entries: Vec<Entry>,
    names: HashSet<String>,
}

impl From<Vec<Entry>> for List {
    fn from(entries: Vec<Entry>) -> Self {
        let names = entries.iter().map(|entry| entry.name.clone()).collect();
        Self { entries, names }
    }
}

impl List {
    /// Adds a variable. If the model uses the name for something else already,
    /// it gets lines at its end.
    fn add(&mut self, mut entry: Entry) -> usize {
        while !self.names.insert(entry.name.clone()) {
            entry.name.push('_');
        }
        self.entries.push(entry);
        self.entries.len() - 1
    }

    fn add_symbols(&mut self, model: &CompiledModel, package: &Package) {
        let ir = model.model();
        for id in symbols(model) {
            let name = model.name(id);
            let info = model.symbol_info(id);
            // Names with `#` are internal. Inputs are there already.
            if name.contains('#') || info.kind == SymbolKind::Input {
                continue;
            }
            if model.runtime().inputs.contains_key(&name) {
                continue;
            }
            let discrete = info.kind == SymbolKind::Discrete;
            let chart = ir.charts.iter().find(|chart| chart.active == info.variable);
            let description = chart.map(|chart| {
                let names = chart.modes.iter().enumerate();
                let list: Vec<String> =
                    names.map(|(k, own)| format!("{k} = {}", own.name)).collect();
                format!("Active mode: {}", list.join(", "))
            });
            let start = if discrete { None } else { start(model, id) };
            let nominal = model.scaling(id).0;
            let usual = discrete || nominal == 1.0 || package.exchange.is_none();
            self.add(Entry {
                description,
                variability: if discrete { Variability::Discrete } else { Variability::Continuous },
                initial: Some(if start.is_some() { Initial::Approx } else { Initial::Calculated }),
                start,
                nominal: (!usual).then_some(nominal),
                ..Entry::local(name, unit_of(model, id), Place::Symbol(id))
            });
        }
    }
}

fn second() -> Unit {
    Unit::si(rustscape_units::Dimension::base(rustscape_units::Base::Second))
}

fn symbols(model: &CompiledModel) -> impl Iterator<Item = SymbolId> {
    (0..model.symbol_count()).map(|k| model.symbol_at(k))
}

fn unit_of(model: &CompiledModel, id: SymbolId) -> (Unit, u32) {
    let info = model.symbol_info(id);
    (model.model().variables[info.variable.index()].unit.clone(), info.order)
}

/// The initial value of the model, if it is a number that other tools may
/// replace. One that follows from adjustable parameters is not.
fn start(model: &CompiledModel, id: SymbolId) -> Option<f64> {
    if !model.is_unknown(id) {
        return None;
    }
    let mut targets = model.runtime().targets.iter();
    let target = targets.rfind(|target| target.symbol == id)?;
    model.graph().as_constant(target.value).filter(|value| value.is_finite())
}
