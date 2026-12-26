//! Puts the rewritten model together.

use std::collections::{BTreeSet, HashMap, HashSet};

use rustscape_ir::{
    Action, Analog, Assertion, BinaryOp, ChartMode, ChartTransition, Diagnostic, EnergyKind,
    EnergyTerm, Equation, Event, ExprId, Initial, ModeChart, Model, Op, OperatorInstance, Origin,
    Priority, Query, ReferenceFlow, Shape, StepBound, Variable, VariableId,
};

use super::source::{From, Row, Source};
use super::support::Supports;
use super::turning::Turning;
use super::value::{Image, Pair, Problem, Rewriter, Ripple};
use super::{Parts, PhasorKind, PhasorPart, Phasors, Place, decay, pulsation, switching};

/// From which share of a mean value on its pulsation is worth a warning.
const LARGE_RIPPLE: f64 = 0.1;

/// Up to which share of the pulsations that it consists of a sum counts as one
/// in which they cancel, as in balanced phases.
const CANCELLED: f64 = 1e-3;

/// A pulsation in SI units that is only what rounding leaves of zero.
pub(super) const NOTHING: f64 = 1e-11;

pub(super) struct Builder<'a> {
    pub source: &'a Source,
    pub rewriter: Rewriter<'a>,
    /// Nominal, in radians per second.
    pub speed: f64,
    pub variables: Vec<Variable>,
    parts: Vec<Option<PhasorPart>>,
    pub equations: Vec<Equation>,
    pub operators: Vec<OperatorInstance>,
    pub assertions: Vec<Assertion>,
    /// Equations for the start of variables that were added.
    pub starts: Vec<Equation>,
    /// What is left of pulsations and waves, by harmonic, if slow ones are taken
    /// away; see `decay`.
    pub rests: HashMap<(u32, Pair), Pair>,
    /// Rows of the source that keep the plain mean of products.
    pub plain: HashSet<usize>,
    warnings: Vec<Diagnostic>,
    errors: Vec<Diagnostic>,
    /// Problems that were reported, by component.
    reported: BTreeSet<(String, Problem)>,
    /// Components with a warning about a pulsation of unknown size.
    unsure: BTreeSet<String>,
}

/// Rewrites all of a model.
pub(super) fn build(
    source: &Source,
    turning: &Turning,
    supports: &Supports,
    frequency: f64,
) -> Result<(Model, Phasors), Vec<Diagnostic>> {
    let mut builder = Builder {
        source,
        rewriter: Rewriter::new(source, turning, Vec::new()),
        speed: turning.speed,
        variables: Vec::new(),
        parts: Vec::new(),
        equations: Vec::new(),
        operators: Vec::new(),
        assertions: Vec::new(),
        starts: Vec::new(),
        rests: HashMap::new(),
        plain: HashSet::new(),
        warnings: Vec::new(),
        errors: Vec::new(),
        reported: BTreeSet::new(),
        unsure: BTreeSet::new(),
    };
    builder.divide_variables(supports);
    let reasons = pulsation::find(source, supports, &mut builder.rewriter);
    builder.plain = decay::plain_rows(source, supports, &mut builder.rewriter, &reasons);
    builder.initial_values();
    let charts = builder.rows(supports);
    let mut initial_equations = builder.initial_equations();
    initial_equations.append(&mut builder.starts);
    let events = builder.events();
    builder.checks();
    let queries = builder.queries();
    let analog = builder.analog();
    let reference_flows = builder.reference_flows();
    let energies = builder.energies();
    if !builder.errors.is_empty() {
        return Err(builder.errors);
    }
    let old = &source.model;
    let mut warnings = old.warnings.clone();
    warnings.append(&mut builder.warnings);
    // Known parameters are filled in, but keep their names and values.
    let mut graph = builder.rewriter.graph;
    let mut parameters = old.parameters.clone();
    let values: Vec<ExprId> = parameters.iter().filter_map(|own| own.value).collect();
    let mut values = graph.rewrite_from(&old.graph, &values, |_, _, _| None).into_iter();
    for parameter in parameters.iter_mut().filter(|own| own.value.is_some()) {
        parameter.value = values.next();
    }
    let model = Model {
        name: old.name.clone(),
        graph,
        parameters,
        variables: builder.variables,
        equations: builder.equations,
        initial_equations,
        charts,
        events,
        assertions: builder.assertions,
        queries,
        energies,
        operators: builder.operators,
        analog,
        hosts: old.hosts.clone(),
        reference_flows,
        stated_flows: old.stated_flows.clone(),
        warnings,
        scenes: old.scenes.clone(),
        faults: old.faults.clone(),
    };
    Ok((model, Phasors { frequency, parts: builder.parts }))
}

impl Builder<'_> {
    pub fn image(&self, id: VariableId) -> Image {
        self.rewriter.images[id.index()]
    }

    pub fn add_variable(&mut self, variable: Variable, part: Option<PhasorPart>) -> VariableId {
        let index = u32::try_from(self.variables.len()).unwrap_or(u32::MAX);
        self.variables.push(variable);
        self.parts.push(part);
        VariableId::from_index(index)
    }

    fn divide_variables(&mut self, supports: &Supports) {
        for (own, parts) in self.source.model.variables.iter().zip(&supports.variables) {
            let mut add = |kind: Option<PhasorKind>| {
                let mut variable = Variable { initial: None, ..own.clone() };
                let Some(kind) = kind else { return self.add_variable(variable, None) };
                variable.name = format!("{}.{}", own.name, kind.ending());
                if kind != PhasorKind::Mean {
                    variable.bounds = None;
                }
                self.add_variable(variable, Some(PhasorPart { name: own.name.clone(), kind }))
            };
            let steady = if parts.rate != 0.0 {
                Some(add(Some(PhasorKind::Offset(parts.rate))))
            } else if parts.wave {
                parts.steady.then(|| add(Some(PhasorKind::Mean)))
            } else {
                Some(add(None))
            };
            let wave =
                parts.wave.then(|| (add(Some(PhasorKind::Real)), add(Some(PhasorKind::Imaginary))));
            let (rate, shape) = (parts.rate, Some(own.shape));
            self.rewriter.images.push(Image { steady, wave, rate, shape });
        }
    }

    /// Reports what went wrong with the expressions since the last call.
    fn report(&mut self, place: &Place) -> bool {
        let problems = std::mem::take(&mut self.rewriter.problems);
        let ripples = std::mem::take(&mut self.rewriter.ripples);
        for ripple in ripples {
            self.watch(place, ripple);
        }
        let found = !problems.is_empty();
        let name = place.name(&self.source.model);
        if std::mem::take(&mut self.rewriter.unsure) && self.unsure.insert(name.clone()) {
            let text = format!(
                "`{name}` uses a mean value that may pulsate with twice the frequency, which is \
                 neglected"
            );
            self.warnings.push(
                Diagnostic::warning("phasor-pulsation", text).at(&place.origin, "used here").help(
                    "in balanced phases the pulsations cancel; otherwise compare with a \
                         simulation without phasors",
                ),
            );
        }
        for problem in problems {
            if self.reported.insert((name.clone(), problem)) && self.errors.len() < 20 {
                self.errors.push(describe(problem, &name, &place.origin));
            }
        }
        found
    }

    /// Warns during a run if something uses the mean of what pulsates much, as
    /// the power of unbalanced phases does.
    fn watch(&mut self, place: &Place, ripple: Ripple) {
        let size = self.rewriter.size(ripple.pair);
        let mean = self.rewriter.binary(BinaryOp::Multiply, ripple.mean, ripple.mean);
        let share = self.rewriter.graph.constant(LARGE_RIPPLE * LARGE_RIPPLE);
        let most = self.rewriter.binary(BinaryOp::Multiply, share, mean);
        // Beside a mean of zero, rounding would count.
        let share = self.rewriter.graph.constant(CANCELLED * CANCELLED);
        let rounding = self.rewriter.binary(BinaryOp::Multiply, share, ripple.squares);
        let most = self.rewriter.binary(BinaryOp::Add, most, rounding);
        self.warn_above(
            size,
            most,
            place,
            "a function or a product uses the mean of something that pulsates with twice the \
             frequency, as the power of unbalanced phases does, so its result is approximate",
        );
    }

    /// Wants a value at the start. What alternates and has a mean begins with
    /// the value as its mean. Otherwise it is that of the cosine, which is one
    /// at the start.
    pub fn start(&mut self, id: VariableId, value: ExprId, priority: Priority) {
        let image = self.image(id);
        let zero = self.rewriter.zero();
        let (mean, im) = if image.steady.is_some() { (value, zero) } else { (zero, value) };
        let mut set = |id: VariableId, value: ExprId| {
            self.variables[id.index()].initial = Some(Initial { value, priority });
        };
        if let Some(id) = image.steady {
            set(id, mean);
        }
        if let Some((re, id)) = image.wave {
            set(re, zero);
            set(id, im);
        }
    }

    fn initial_values(&mut self) {
        for (index, own) in (0..).zip(&self.source.model.variables) {
            let Some(initial) = own.initial else { continue };
            let value = self.whole(initial.value, Problem::Nonlinear);
            self.start(VariableId::from_index(index), value, initial.priority);
            self.report(&place_of(&own.name, &own.origin));
        }
    }

    /// Rewrites all equations. Returns the charts.
    fn rows(&mut self, supports: &Supports) -> Vec<ModeChart> {
        let model = &self.source.model;
        let mut charts: Vec<ModeChart> = model.charts.iter().map(|own| self.chart(own)).collect();
        let mut balance = None;
        for (number, (row, parts)) in self.source.rows.iter().zip(&supports.rows).enumerate() {
            match row.from {
                From::Equation(index) => {
                    let own = &model.equations[index];
                    let balances = matches!(own.origin, Origin::Generated { .. });
                    if balances && !model.graph.shape(own.residual).is_scalar() {
                        // Its elements follow each other.
                        if balance.replace(index) != Some(index) {
                            self.whole_balance(own, *parts);
                        }
                        continue;
                    }
                    let list = self.whole_mean(row.residuals[0], *parts, (&row.place, number));
                    let list = self.equations_of(list, &row.place);
                    self.equations.extend(list);
                }
                From::Chart(index) => {
                    let active = charts[index].active;
                    let more = self.lost_in_modes(row, *parts, active, number);
                    for (mode, residual) in row.residuals.iter().enumerate() {
                        let value = self.rewriter.value(*residual);
                        let mut list = self.rewriter.balance(&value, *parts);
                        if let Some(more) = more {
                            list[0] = self.rewriter.binary(BinaryOp::Add, list[0], more);
                        }
                        let list = self.equations_of(list, &row.place);
                        charts[index].modes[mode].equations.extend(list);
                    }
                }
                From::Operator(index) => {
                    let instance = &model.operators[index];
                    let rate = self.image(instance.output).rate;
                    if let Err(what) =
                        self.operator(instance, Parts { rate, ..*parts }, (&row.place, number))
                    {
                        let name = row.place.name(model);
                        let text = format!("`{name}` has {what}, for which there is no amplitude");
                        self.errors.push(
                            Diagnostic::error("phasor-nonlinear", text)
                                .at(&instance.origin, "used here"),
                        );
                    }
                    self.report(&row.place);
                }
            }
        }
        charts
    }

    /// What the equation of the active mode loses with the pulsation.
    fn lost_in_modes(
        &mut self,
        row: &Row,
        parts: Parts,
        active: VariableId,
        number: usize,
    ) -> Option<ExprId> {
        let zero = self.rewriter.zero();
        let active = self.rewriter.graph.variable(active, Shape::SCALAR);
        let (mut pair, mut squares) = ((zero, zero), zero);
        for (mode, residual) in (0_u32..).zip(&row.residuals) {
            let value = self.rewriter.value(*residual);
            let own = value.waves.get(&2).copied().unwrap_or((zero, zero));
            let mode = self.rewriter.graph.constant(f64::from(mode));
            let here = self.rewriter.graph.binary(BinaryOp::Equal, active, mode);
            pair.0 = self.rewriter.select(here, own.0, pair.0);
            pair.1 = self.rewriter.select(here, own.1, pair.1);
            squares = self.rewriter.select(here, value.squares.unwrap_or(zero), squares);
        }
        if !parts.steady || pair == (zero, zero) {
            return None;
        }
        let term = decay::Term { factor: 1.0, harmonic: 2, pair };
        self.lost(&[term], Some(squares), &row.place, number)
    }

    fn equations_of(&mut self, list: Vec<ExprId>, place: &Place) -> Vec<Equation> {
        self.report(place);
        let equation = |residual| Equation {
            owner: place.owner.clone(),
            residual,
            origin: place.origin.clone(),
        };
        list.into_iter().map(equation).collect()
    }

    /// The balance of the flows of an array stays one equation for the array,
    /// so that others recognise it. It has a row for each element.
    fn whole_balance(&mut self, own: &Equation, parts: Parts) {
        let pick = [parts.steady, parts.wave, parts.wave];
        for (which, _) in pick.into_iter().enumerate().filter(|(_, there)| *there) {
            let images = &self.rewriter.images;
            let made = self.rewriter.graph.rewrite_from(
                &self.source.model.graph,
                &[own.residual],
                |graph, op, _| {
                    let Op::Variable(id) = op else { return None };
                    let image = images[id.index()];
                    let id = match which {
                        0 => image.steady,
                        1 => image.wave.map(|wave| wave.0),
                        _ => image.wave.map(|wave| wave.1),
                    };
                    Some(graph.variable(id?, image.shape?))
                },
            );
            self.equations.push(Equation { residual: made[0], ..own.clone() });
        }
    }

    fn chart(&mut self, chart: &ModeChart) -> ModeChart {
        let place =
            place_of(&self.source.model.variables[chart.active.index()].name, &chart.origin);
        let modes = chart.modes.iter().map(|mode| ChartMode {
            name: mode.name.clone(),
            equations: Vec::new(),
            entry: self.updates(&mode.entry, &place),
            origin: mode.origin.clone(),
        });
        let modes = modes.collect();
        let mut condition = |id: ExprId, origin: &Origin| {
            let made = self.condition(id);
            self.report(&Place { origin: origin.clone(), ..place.clone() });
            made
        };
        let initial = chart.initial.iter();
        let initial = initial.map(|(mode, id)| (*mode, condition(*id, &chart.origin))).collect();
        let transitions = chart.transitions.iter().map(|own| ChartTransition {
            condition: condition(own.condition, &own.origin),
            ..own.clone()
        });
        let transitions = transitions.collect();
        let active = self.image(chart.active).steady.unwrap_or(chart.active);
        ModeChart { active, modes, initial, transitions, origin: chart.origin.clone() }
    }

    /// Something that decides what happens.
    fn condition(&mut self, id: ExprId) -> ExprId {
        let own = self.source.elements(id)[0];
        self.rewriter.ordinary(own, Problem::Switching)
    }

    fn updates(
        &mut self,
        updates: &[(VariableId, ExprId)],
        place: &Place,
    ) -> Vec<(VariableId, ExprId)> {
        let mut list = Vec::new();
        for (id, value) in updates {
            let value = self.whole(*value, Problem::Reading);
            list.push((self.image(*id).steady.unwrap_or(*id), value));
        }
        self.report(place);
        list
    }

    /// An ordinary value that can be an array.
    fn whole(&mut self, id: ExprId, problem: Problem) -> ExprId {
        let shape = self.source.model.graph.shape(id);
        let source = self.source;
        let own = source.elements(id).iter();
        let items: Vec<ExprId> = own.map(|id| self.rewriter.ordinary(*id, problem)).collect();
        if shape.is_scalar() { items[0] } else { self.rewriter.graph.array(shape, items) }
    }

    fn events(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        for event in &self.source.model.events {
            let owner = event.updates.first().map_or("", |(id, _)| {
                let name = &self.source.model.variables[id.index()].name;
                name.rsplit_once('.').map_or("", |(owner, _)| owner)
            });
            let place = Place { owner: owner.to_owned(), origin: event.origin.clone() };
            let Ok(trigger) = event
                .trigger
                .try_map(&mut |id| Ok::<_, std::convert::Infallible>(self.condition(*id)));
            self.report(&place);
            let updates = self.updates(&event.updates, &place);
            let messages = event.messages.iter().map(|message| {
                let Ok(made) = message.try_map(|id| {
                    let own = self.source.elements(*id)[0];
                    Ok::<_, std::convert::Infallible>(self.rewriter.ordinary(own, Problem::Reading))
                });
                made
            });
            let messages = messages.collect();
            self.report(&place);
            events.push(Event { trigger, updates, messages, ..event.clone() });
        }
        events
    }

    /// An equation for the start is one between the values at this moment. If
    /// its variables have no mean, a number in it is that of the cosine.
    fn initial_equations(&mut self) -> Vec<Equation> {
        let mut made = Vec::new();
        for own in &self.source.model.initial_equations {
            let place = Place { owner: own.owner.clone(), origin: own.origin.clone() };
            for id in self.source.elements(own.residual) {
                let value = self.rewriter.value(*id);
                let wave = value.waves.contains_key(&1);
                let means = self.source.graph.reachable(&[*id]).into_iter().any(|id| {
                    let atom = self.source.unknown(id);
                    atom.is_some_and(|(id, ..)| {
                        let image = self.image(id);
                        image.wave.is_some() && image.steady.is_some()
                    })
                });
                let mut list = self
                    .rewriter
                    .balance(&value, Parts { steady: !wave || means, wave, rate: 0.0 });
                if wave && !means {
                    let mean = self.rewriter.mean(&value, 0.0);
                    list[1] = self.rewriter.binary(BinaryOp::Add, list[1], mean);
                }
                self.report(&place);
                made.extend(list.into_iter().map(|residual| Equation { residual, ..own.clone() }));
            }
        }
        made
    }

    /// Copies assertions. Those about something that alternates cannot be
    /// checked, which is worth a warning.
    fn checks(&mut self) {
        for own in &self.source.model.assertions {
            let list = self.source.elements(own.condition).to_vec();
            let mut parts = Vec::new();
            for id in list {
                parts.push(self.rewriter.ordinary(id, Problem::Switching));
            }
            let place = Place { owner: own.owner.clone(), origin: own.origin.clone() };
            if self.rewriter.problems.is_empty() {
                self.report(&place);
                let joined =
                    parts.into_iter().reduce(|a, b| self.rewriter.binary(BinaryOp::And, a, b));
                let Some(condition) = joined else { continue };
                self.assertions.push(Assertion { condition, ..own.clone() });
                continue;
            }
            self.rewriter.problems.clear();
            self.rewriter.ripples.clear();
            self.rewriter.unsure = false;
            if own.action != Action::Ignore {
                let name = place.name(&self.source.model);
                let text = format!(
                    "a check in `{name}` is left out, because it is about a value that alternates"
                );
                self.warnings.push(
                    Diagnostic::warning("phasor-unchecked", text).at(&own.origin, "this one"),
                );
            }
        }
    }

    /// The means of what components store and lose. Where they have none, as for
    /// a function of something that alternates, the component says nothing.
    fn energies(&mut self) -> Vec<EnergyTerm> {
        // What was tried for others may have failed without a trace.
        self.rewriter.forget();
        let mut made = Vec::new();
        let mut without = BTreeSet::new();
        for own in &self.source.model.energies {
            let root = self.source.elements(own.value)[0];
            let value = self.rewriter.average(root);
            if !std::mem::take(&mut self.rewriter.problems).is_empty() {
                without.insert(own.owner.as_str());
            }
            // Of a store, accounts also need what they leave out of this mean.
            let mut waves = Vec::new();
            if own.kind == EnergyKind::Stored {
                let found = self.rewriter.value(root).waves;
                if found.contains_key(&1) || found.contains_key(&2) {
                    let zero = self.rewriter.zero();
                    let pairs = [1, 2].map(|k| found.get(&k).copied().unwrap_or((zero, zero)));
                    waves.extend(pairs.into_iter().flat_map(|(re, im)| [re, im]));
                }
            }
            made.push(EnergyTerm { value, waves, ..own.clone() });
        }
        // A pulsation has no influence on a mean.
        self.rewriter.forget();
        made.retain(|own| !without.contains(own.owner.as_str()));
        made
    }

    fn queries(&mut self) -> Vec<Query> {
        let mut made = Vec::new();
        for query in &self.source.model.queries {
            let source = self.source;
            let Op::Lookup(table, partial, point) = source.model.graph.op(query.lookup) else {
                continue;
            };
            let table = self.rewriter.graph.add_table(source.model.graph.table(*table));
            for element in 0..source.model.graph.shape(query.lookup).count() {
                let point = point.iter().map(|id| {
                    let list = source.elements(*id);
                    let own = list[if list.len() == 1 { 0 } else { element }];
                    self.rewriter.ordinary(own, Problem::Nonlinear)
                });
                let point = point.collect();
                let lookup = self.rewriter.graph.lookup(table, *partial, point);
                made.push(Query { lookup, ..query.clone() });
            }
            let place = Place { owner: query.owner.clone(), origin: query.origin.clone() };
            self.report(&place);
        }
        made
    }

    /// Requests for ordinary integrals and for the length of steps.
    fn analog(&mut self) -> Analog {
        let old = &self.source.model.analog;
        let kept = |own: &Self, list: &[VariableId]| -> Vec<VariableId> {
            list.iter()
                .map(|id| own.image(*id))
                .filter(|image| image.wave.is_none())
                .filter_map(|image| image.steady)
                .collect()
        };
        let mut analog = Analog {
            anchored: kept(self, &old.anchored),
            proportional: kept(self, &old.proportional),
            ..Analog::default()
        };
        for (id, value) in &old.restarts {
            let value = self.condition(*value);
            if let Some(id) = self.image(*id).steady {
                analog.restarts.push((id, value));
            }
        }
        for bound in &old.step_bounds {
            let longest = self.condition(bound.longest);
            self.report(&Place { owner: String::new(), origin: bound.origin.clone() });
            analog.step_bounds.push(StepBound { longest, origin: bound.origin.clone() });
        }
        analog
    }

    /// Flows into references, one entry for each part.
    fn reference_flows(&self) -> Vec<ReferenceFlow> {
        let mut made = Vec::new();
        for flow in &self.source.model.reference_flows {
            for which in 0..3 {
                let terms = flow.terms.iter().filter_map(|(id, leaves)| {
                    let image = self.image(*id);
                    let id = match which {
                        0 => image.steady,
                        1 => image.wave.map(|wave| wave.0),
                        _ => image.wave.map(|wave| wave.1),
                    };
                    Some((id?, *leaves))
                });
                let terms: Vec<(VariableId, bool)> = terms.collect();
                if !terms.is_empty() {
                    made.push(ReferenceFlow { terms, ..flow.clone() });
                }
            }
        }
        made
    }
}

fn place_of(name: &str, origin: &Origin) -> Place {
    let owner = name.rsplit_once('.').map_or("", |(owner, _)| owner).to_owned();
    Place { owner, origin: origin.clone() }
}

fn describe(problem: Problem, name: &str, origin: &Origin) -> Diagnostic {
    match problem {
        Problem::Switching => switching::error(name, origin),
        Problem::Nonlinear => {
            let text = format!("`{name}` is not linear in a quantity that alternates");
            Diagnostic::error("phasor-nonlinear", text).at(origin, "used here").help(
                "amplitudes describe sums, derivatives and mean products; use a linear part, or \
                 simulate without phasors",
            )
        }
        Problem::Reading => {
            let text = format!("an event in `{name}` reads a value that alternates");
            Diagnostic::error("phasor-switching", text)
                .at(origin, "this event")
                .help("read an amplitude or an effective value instead")
        }
    }
}
