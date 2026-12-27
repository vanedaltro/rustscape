//! Divides a model into pieces that only meet at delays.
//!
//! Something that acts on another part of a model only after a constant time lets
//! both parts be computed on their own for that time. Couplers of the library are
//! made of such delays.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::graph::{ExprId, Graph, Op, VariableId};
use crate::model::{Initial, Model, Operator, OperatorInstance, Variable};
use crate::{
    Assertion, ChartMode, ChartTransition, Diagnostic, EnergyTerm, Equation, Event, ModeChart,
    Query, ReferenceFlow,
};

/// The name of a variable that only keeps the past of a signal for another piece.
const SENT: &str = "sent#";
/// The name of a variable that another piece also has, such as the potential of a
/// reference.
const COPY: &str = "copy#";

/// A signal that one piece gets from another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    /// The component whose delay it is.
    pub coupler: String,
    /// The piece that sends it, and the delayed variable there.
    pub from: (usize, String),
    /// The piece that gets it, and the delayed variable there.
    pub to: (usize, String),
}

/// A model in pieces.
#[derive(Debug, Clone)]
pub struct Division {
    /// Models with some of the variables and equations each, and all parameters.
    pub pieces: Vec<Model>,
    /// The delays between them. The input of each is zero in the piece that has the
    /// result, and its past has to come from the other one.
    pub passages: Vec<Passage>,
    /// Components with delays that could separate parts of the model if these were
    /// not connected by another way too.
    pub bypassed: Vec<String>,
}

/// Which variables belong together.
pub(crate) struct Groups(Vec<usize>);

impl Groups {
    pub fn new(count: usize) -> Self {
        Self((0..count).collect())
    }

    pub fn of(&mut self, mut k: usize) -> usize {
        while self.0[k] != k {
            self.0[k] = self.0[self.0[k]];
            k = self.0[k];
        }
        k
    }

    pub fn join(&mut self, list: &[usize]) {
        for pair in list.windows(2) {
            let (a, b) = (self.of(pair[0]), self.of(pair[1]));
            self.0[a.max(b)] = a.min(b);
        }
    }
}

pub(crate) fn variables(graph: &Graph, roots: &[ExprId]) -> Vec<usize> {
    let found = graph.reachable(roots).into_iter().filter_map(|id| match graph.op(id) {
        Op::Variable(id) => Some(id.index()),
        _ => None,
    });
    found.collect()
}

/// Which variables have a value that nothing else in the model influences, such as
/// the potential of a reference. Every piece can compute them for itself.
pub(crate) fn pinned(model: &Model) -> Vec<bool> {
    let mut pinned = vec![false; model.variables.len()];
    for own in &model.equations {
        let found = model.graph.reachable(&[own.residual]);
        let plain = found.iter().all(|id| {
            !matches!(model.graph.op(*id), Op::Derivative(_) | Op::Previous(_) | Op::Draw(..))
        });
        if let ([only], true) = (&variables(&model.graph, &[own.residual])[..], plain) {
            pinned[*only] = true;
        }
    }
    let set = model.charts.iter().map(|own| own.active);
    let set = set.chain(model.events.iter().flat_map(|own| own.updates.iter().map(|own| own.0)));
    for id in set.chain(model.operators.iter().map(|own| own.output)) {
        pinned[id.index()] = false;
    }
    pinned
}

/// Everything except equations that a piece must compute together.
pub(crate) fn relations(model: &Model) -> Vec<(Vec<ExprId>, Vec<VariableId>)> {
    let mut list = Vec::new();
    for chart in &model.charts {
        let mut roots: Vec<ExprId> = chart.initial.iter().map(|(_, when)| *when).collect();
        roots.extend(chart.transitions.iter().map(|own| own.condition));
        let mut set = vec![chart.active];
        for mode in &chart.modes {
            roots.extend(mode.equations.iter().map(|own| own.residual));
            roots.extend(mode.entry.iter().map(|(_, value)| *value));
            set.extend(mode.entry.iter().map(|(variable, _)| *variable));
        }
        list.push((roots, set));
    }
    for event in &model.events {
        let mut roots: Vec<ExprId> = event.trigger.operands().into_iter().copied().collect();
        roots.extend(event.updates.iter().map(|(_, value)| *value));
        roots.extend(event.messages.iter().flat_map(|own| own.operands()).copied());
        list.push((roots, event.updates.iter().map(|(variable, _)| *variable).collect()));
    }
    list.extend(model.assertions.iter().map(|own| (vec![own.condition], Vec::new())));
    list.extend(model.queries.iter().map(|own| (vec![own.lookup], Vec::new())));
    list.extend(model.energies.iter().map(|own| {
        (std::iter::once(own.value).chain(own.waves.iter().copied()).collect(), Vec::new())
    }));
    let whole = |own: &&OperatorInstance| cut(&model.graph, own).is_none();
    for own in model.operators.iter().filter(whole) {
        list.push((own.operator.operands().into_iter().copied().collect(), vec![own.output]));
    }
    list
}

/// The input of a delay that separates what is before it from what is behind it:
/// it is constant, and what it gives at the start is known.
fn cut(graph: &Graph, own: &OperatorInstance) -> Option<ExprId> {
    let Operator::Delay { input, delay, maximum, history: Some(history) } = &own.operator else {
        return None;
    };
    let mut others = vec![*delay, *history];
    others.extend(*maximum);
    let constant = graph
        .reachable(&others)
        .into_iter()
        .all(|id| !matches!(graph.op(id), Op::Variable(_) | Op::Time | Op::Draw(..)));
    constant.then_some(*input)
}

/// The name of a variable that stands for another one and is not shown.
fn hidden(mark: &str, name: &str) -> String {
    match name.rsplit_once('.') {
        Some((owner, name)) => format!("{owner}.{mark}{name}"),
        None => format!("{mark}{name}"),
    }
}

fn component_of(name: &str) -> String {
    name.rsplit_once('.').map_or("", |(owner, _)| owner).to_owned()
}

impl Model {
    /// Divides the model at all constant delays with a known history that separate
    /// parts of it. There is one piece if none does.
    ///
    /// # Errors
    ///
    /// Fails if the model has something that only a whole model can have: functions
    /// of the host, whose state could belong to several pieces, or statements of
    /// analog hardware description languages.
    pub fn divide(&self) -> Result<Division, Diagnostic> {
        let refuse = |what: &str| {
            let text = format!("a model with {what} cannot be split into pieces");
            Err(Diagnostic::error("cannot-split", text))
        };
        if !self.hosts.is_empty() {
            return refuse("functions of the program that runs it");
        }
        if self.analog != crate::Analog::default() {
            return refuse("statements of an analog hardware description language");
        }
        let mut groups = Groups::new(self.variables.len());
        let pinned = pinned(self);
        let equations = self.equations.iter().chain(&self.initial_equations);
        let equations = equations.map(|own| (vec![own.residual], Vec::new()));
        let relations: Vec<_> = equations.chain(relations(self)).collect();
        let mut lists: Vec<Vec<usize>> = Vec::new();
        for (roots, more) in relations {
            let mut all = variables(&self.graph, &roots);
            all.extend(more.into_iter().map(VariableId::index));
            lists.push(all);
        }
        let cuts = self.operators.iter().enumerate();
        let cuts: Vec<(usize, ExprId)> =
            cuts.filter_map(|(k, own)| Some((k, cut(&self.graph, own)?))).collect();
        // All parts of an input belong to the piece that sends it.
        lists.extend(cuts.iter().map(|(_, input)| variables(&self.graph, &[*input])));
        for list in &lists {
            groups.join(&list.iter().copied().filter(|k| !pinned[*k]).collect::<Vec<_>>());
        }
        let sender =
            |input: ExprId| variables(&self.graph, &[input]).into_iter().find(|own| !pinned[*own]);
        let mut heads: Vec<usize> = Vec::new();
        let mut bypassed = BTreeSet::new();
        for (k, input) in &cuts {
            let output = self.operators[*k].output.index();
            let to = groups.of(output);
            match sender(*input).map(|own| groups.of(own)) {
                Some(from) if from != to => heads.extend([from, to]),
                _ => {
                    bypassed.insert(component_of(&self.variables[output].name));
                }
            }
        }
        heads.sort_unstable();
        heads.dedup();
        // What no delay touches, such as constants, goes with the first piece.
        let number: HashMap<usize, usize> =
            heads.iter().enumerate().map(|(piece, head)| (*head, piece)).collect();
        let mut homes: Vec<BTreeSet<usize>> = (0..self.variables.len())
            .map(|k| match number.get(&groups.of(k)) {
                _ if pinned[k] => BTreeSet::new(),
                Some(piece) => BTreeSet::from([*piece]),
                None => BTreeSet::from([0]),
            })
            .collect();
        for list in &lists {
            let user = list.iter().find(|k| !pinned[**k]);
            // What only pinned variables decide is computed by the first piece.
            let user = match user {
                Some(user) => homes[*user].first().copied().unwrap_or(0),
                None => 0,
            };
            list.iter().filter(|k| pinned[**k]).for_each(|k| {
                homes[*k].insert(user);
            });
        }
        let count = heads.len().max(1);
        let plan = Homes { pieces: homes, pinned: &pinned };
        let mut pieces: Vec<Piece> = (0..count).map(|k| Piece::new(self, k, &plan)).collect();
        pieces.iter_mut().for_each(Piece::fill);
        let mut passages = Vec::new();
        for (k, input) in &cuts {
            let own = &self.operators[*k];
            let to = plan.first(own.output.index());
            let from = sender(*input).map_or(to, |own| plan.first(own));
            if from == to {
                pieces[to].keep(own);
                continue;
            }
            let name = self.variables[own.output.index()].name.clone();
            let sent = pieces[from].send(own);
            pieces[to].receive(own);
            passages.push(Passage {
                coupler: component_of(&name),
                from: (from, sent),
                to: (to, name),
            });
        }
        let pieces = pieces.into_iter().map(|piece| piece.model).collect();
        Ok(Division { pieces, passages, bypassed: bypassed.into_iter().collect() })
    }
}

/// Which pieces have which variables.
struct Homes<'a> {
    /// More than one only for pinned variables.
    pieces: Vec<BTreeSet<usize>>,
    pinned: &'a [bool],
}

impl Homes<'_> {
    fn first(&self, k: usize) -> usize {
        self.pieces[k].first().copied().unwrap_or(0)
    }
}

/// A piece while it is made.
struct Piece<'a> {
    whole: &'a Model,
    number: usize,
    homes: &'a Homes<'a>,
    /// The new number of each variable that it has.
    places: BTreeMap<usize, VariableId>,
    model: Model,
}

impl<'a> Piece<'a> {
    fn new(whole: &'a Model, number: usize, homes: &'a Homes<'a>) -> Self {
        let own = (0..homes.pieces.len()).filter(|k| homes.pieces[*k].contains(&number));
        let places = own.enumerate().map(|(place, k)| (k, VariableId::new(place))).collect();
        let model = Model {
            name: whole.name.clone(),
            graph: Graph::default(),
            parameters: Vec::new(),
            variables: Vec::new(),
            equations: Vec::new(),
            initial_equations: Vec::new(),
            charts: Vec::new(),
            events: Vec::new(),
            assertions: Vec::new(),
            queries: Vec::new(),
            energies: Vec::new(),
            operators: Vec::new(),
            analog: crate::Analog::default(),
            hosts: Vec::new(),
            reference_flows: Vec::new(),
            stated_flows: whole.stated_flows.clone(),
            warnings: Vec::new(),
            scenes: Vec::new(),
            faults: Vec::new(),
        };
        Self { whole, number, homes, places, model }
    }

    /// Whether everything in some expressions is here. What depends on nothing is
    /// in the first piece.
    fn has(&self, roots: &[ExprId], more: &[VariableId]) -> bool {
        let mut all = variables(&self.whole.graph, roots);
        all.extend(more.iter().map(|id| id.index()));
        let decides = all.iter().find(|k| !self.homes.pinned[**k]);
        decides.map_or(self.number == 0, |k| self.homes.first(*k) == self.number)
    }

    fn copy(&mut self, id: ExprId) -> ExprId {
        let places = &self.places;
        let copied = self.model.graph.rewrite_from(&self.whole.graph, &[id], |graph, op, old| {
            let Op::Variable(id) = op else { return None };
            Some(graph.variable(places[&id.index()], self.whole.graph.shape(old)))
        });
        copied[0]
    }

    fn equation(&mut self, own: &Equation) -> Equation {
        let residual = self.copy(own.residual);
        Equation { residual, ..own.clone() }
    }

    fn fill(&mut self) {
        let whole = self.whole;
        for own in &whole.parameters {
            let value = own.value.map(|value| self.copy(value));
            self.model.parameters.push(crate::Parameter { value, ..own.clone() });
        }
        let own: Vec<usize> = self.places.keys().copied().collect();
        for k in own {
            let own = &whole.variables[k];
            let initial = own.initial.map(|own| Initial { value: self.copy(own.value), ..own });
            let copied = self.homes.first(k) != self.number;
            let name = if copied { hidden(COPY, &own.name) } else { own.name.clone() };
            self.model.variables.push(Variable { name, initial, ..own.clone() });
        }
        for own in &whole.equations {
            // Each piece computes the pinned variables that it has.
            let pins = match variables(&whole.graph, &[own.residual])[..] {
                [only] if self.homes.pinned[only] => Some(self.places.contains_key(&only)),
                _ => None,
            };
            if pins.unwrap_or_else(|| self.has(&[own.residual], &[])) {
                let copy = self.equation(own);
                self.model.equations.push(copy);
            }
        }
        for own in &whole.initial_equations {
            if self.has(&[own.residual], &[]) {
                let copy = self.equation(own);
                self.model.initial_equations.push(copy);
            }
        }
        for own in &whole.assertions {
            if self.has(&[own.condition], &[]) {
                let condition = self.copy(own.condition);
                self.model.assertions.push(Assertion { condition, ..own.clone() });
            }
        }
        for own in &whole.queries {
            if self.has(&[own.lookup], &[]) {
                let lookup = self.copy(own.lookup);
                self.model.queries.push(Query { lookup, ..own.clone() });
            }
        }
        for own in &whole.energies {
            if self.has(&[own.value], &[]) {
                let value = self.copy(own.value);
                let waves = own.waves.iter().map(|wave| self.copy(*wave)).collect();
                self.model.energies.push(EnergyTerm { value, waves, ..own.clone() });
            }
        }
        for own in &whole.reference_flows {
            let terms: Vec<(VariableId, bool)> = own
                .terms
                .iter()
                .filter_map(|(id, out)| Some((*self.places.get(&id.index())?, *out)))
                .collect();
            if !terms.is_empty() {
                self.model.reference_flows.push(ReferenceFlow { terms, ..own.clone() });
            }
        }
        for own in &whole.charts {
            if self.has(&[], &[own.active]) {
                let copy = self.chart(own);
                self.model.charts.push(copy);
            }
        }
        self.events();
        for own in &whole.operators {
            if cut(&whole.graph, own).is_none() && self.has(&[], &[own.output]) {
                self.keep(own);
            }
        }
    }

    fn chart(&mut self, own: &ModeChart) -> ModeChart {
        let mode = |piece: &mut Self, mode: &ChartMode| ChartMode {
            equations: mode.equations.iter().map(|own| piece.equation(own)).collect(),
            entry: mode
                .entry
                .iter()
                .map(|(id, value)| (piece.places[&id.index()], piece.copy(*value)))
                .collect(),
            ..mode.clone()
        };
        ModeChart {
            active: self.places[&own.active.index()],
            modes: own.modes.iter().map(|own| mode(self, own)).collect(),
            initial: own.initial.iter().map(|(id, when)| (*id, self.copy(*when))).collect(),
            transitions: own
                .transitions
                .iter()
                .map(|own| ChartTransition { condition: self.copy(own.condition), ..own.clone() })
                .collect(),
            ..own.clone()
        }
    }

    fn events(&mut self) {
        let whole = self.whole;
        // An event that refers to the one before it stays with it.
        let mut mine = false;
        for own in &whole.events {
            if !(own.otherwise || own.then) {
                let mut roots: Vec<ExprId> = own.trigger.operands().into_iter().copied().collect();
                roots.extend(own.updates.iter().map(|(_, value)| *value));
                let set: Vec<VariableId> = own.updates.iter().map(|(id, _)| *id).collect();
                // The variable that it sets decides, since a timer has none.
                mine = match set.first() {
                    Some(id) => self.homes.first(id.index()) == self.number,
                    None => self.has(&roots, &[]),
                };
            }
            if !mine {
                continue;
            }
            let mut copy = |id: &ExprId| Ok::<_, std::convert::Infallible>(self.copy(*id));
            let Ok(trigger) = own.trigger.try_map(&mut copy);
            let messages = own.messages.iter().map(|own| {
                let Ok(message) = own.try_map(&mut copy);
                message
            });
            let messages = messages.collect();
            let updates = own.updates.iter();
            let updates = updates.map(|(id, value)| (self.places[&id.index()], self.copy(*value)));
            let updates = updates.collect();
            self.model.events.push(Event { trigger, updates, messages, ..own.clone() });
        }
    }

    /// Copies an operator as it is.
    fn keep(&mut self, own: &OperatorInstance) {
        let Ok(operator) =
            own.operator.try_map(|id| Ok::<_, std::convert::Infallible>(self.copy(*id)));
        let output = self.places[&own.output.index()];
        self.model.operators.push(OperatorInstance { operator, output, ..own.clone() });
    }

    /// Copies a delay without its input, which another piece has.
    fn receive(&mut self, own: &OperatorInstance) {
        let Operator::Delay { delay, maximum, history, .. } = &own.operator else { return };
        let operator = Operator::Delay {
            input: self.model.graph.constant(0.0),
            delay: self.copy(*delay),
            maximum: maximum.map(|id| self.copy(id)),
            history: history.map(|id| self.copy(id)),
        };
        let output = self.places[&own.output.index()];
        self.model.operators.push(OperatorInstance { operator, output, ..own.clone() });
    }

    /// Adds a delay whose result nobody here needs, so that the past of its input is
    /// kept. Returns the name of the result.
    fn send(&mut self, own: &OperatorInstance) -> String {
        let result = &self.whole.variables[own.output.index()];
        let name = hidden(SENT, &result.name);
        let output = VariableId::new(self.model.variables.len());
        self.model.variables.push(Variable { name: name.clone(), initial: None, ..result.clone() });
        let Ok(operator) =
            own.operator.try_map(|id| Ok::<_, std::convert::Infallible>(self.copy(*id)));
        self.model.operators.push(OperatorInstance { operator, output, ..own.clone() });
        name
    }
}
