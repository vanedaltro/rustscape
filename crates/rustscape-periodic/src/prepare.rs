//! From a compiled model to equations that repeat, or the reason why they do not.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::TAU;

use rustscape_analysis::{Experiment, OperatingPoint, Outcome};
use rustscape_compile::{CompiledModel, Stage, SymbolId, SymbolKind, simplify};
use rustscape_ir::{
    BinaryOp, Diagnostic, Environment, ExprId, Graph, HostId, Op, Origin, Phase, Shape, UnaryOp,
    VariableId,
};
use rustscape_solve::Start;

use crate::pulses::{Pulse, only_at_ends, pulse};
use crate::request::{Drive, Request};
use crate::time::{Clockwork, binary};

/// A wave repeats with a harmonic if the frequencies agree to this share.
pub(crate) const SAME_FREQUENCY: f64 = 1e-9;
/// How exactly the rewritten equations have to agree with those of the model.
const SAME_VALUE: f64 = 1e-6;

/// Part of a source that depends on the time alone, and repeats with one tone.
#[derive(Debug, Clone)]
pub(crate) struct Wave {
    pub expression: ExprId,
    pub tone: usize,
    pub name: String,
    /// The largest value in a period.
    pub size: f64,
}

/// Equations in which only waves depend on the time.
#[derive(Debug)]
pub(crate) struct Prepared {
    pub graph: Graph,
    /// The residuals, in the order of the model. Symbols from `symbols` on stand for
    /// the waves.
    pub rows: Vec<ExprId>,
    /// Conditions that must hold all the time, with their number in the model.
    pub checks: Vec<(usize, ExprId)>,
    /// How many conditions cannot be checked.
    pub unchecked: usize,
    /// The number of symbols of the model.
    pub symbols: usize,
    pub waves: Vec<Wave>,
    /// What symbols are that are neither unknown nor constant, by their number.
    pub driven: BTreeMap<usize, ExprId>,
    /// The values of symbols at the operating point.
    pub rest: Vec<f64>,
    /// Which symbols keep that value.
    pub fixed: BTreeSet<usize>,
    /// The time after which conditions that change only once have changed.
    pub settled: f64,
}

fn first_of(mut errors: Vec<Diagnostic>) -> Diagnostic {
    errors.swap_remove(0)
}

pub(crate) fn refused(text: impl Into<String>) -> Diagnostic {
    Diagnostic::error("no-periodic-form", text)
}

/// Symbols and parameters with numbers, at a time.
pub(crate) struct Values<'a> {
    pub time: f64,
    pub symbols: &'a [f64],
    pub parameters: &'a [f64],
}

impl Environment<f64> for Values<'_> {
    fn atom(&self, _: &Graph, atom: &Op, _: u32) -> f64 {
        let value = match atom {
            Op::Time => Some(self.time),
            Op::Variable(id) => self.symbols.get(id.index()).copied(),
            Op::Parameter(id) => self.parameters.get(id.index()).copied(),
            _ => None,
        };
        value.unwrap_or(f64::NAN)
    }

    fn call(&self, _: HostId, _: &[f64]) -> f64 {
        f64::NAN
    }
}

/// Everything that is known about a model before its equations are looked at.
struct Survey<'a> {
    model: &'a CompiledModel,
    request: &'a Request,
    rest: Vec<f64>,
    parameters: Vec<f64>,
    /// Symbols that events change, with the place of the first event.
    changed: HashMap<usize, Origin>,
    /// The waves for inputs, by symbol.
    drives: HashMap<usize, Vec<&'a Drive>>,
    /// Inputs that follow a function of the program.
    functions: HashMap<usize, String>,
    /// The pulses that were recognised.
    pulses: HashMap<usize, Pulse>,
}

pub(crate) fn prepare(
    experiment: &Experiment,
    request: &Request,
    point: &OperatingPoint,
) -> Outcome<Prepared> {
    let survey = Survey::new(experiment, request, point).map_err(|error| vec![error])?;
    survey.check_whole()?;
    let mut graph = Graph::default();
    let (rows, conditions, checks) = survey.fold(&mut graph);
    survey.check_reached(&graph, &rows)?;
    survey.steady(graph, &rows, &conditions, &checks)
}

/// The equations at time zero, for an operating point or small signals around it.
/// Whatever only events or the past change keeps its value there. The input `small`
/// becomes a wave that is constant.
pub(crate) fn prepare_rest(
    experiment: &Experiment,
    request: &Request,
    point: &OperatingPoint,
    small: Option<&str>,
) -> Outcome<Prepared> {
    let survey = Survey::new(experiment, request, point).map_err(|error| vec![error])?;
    let model = survey.model;
    let count = model.symbol_count();
    let input = match small {
        Some(name) => {
            let Some(symbol) = model.runtime().inputs.get(name) else {
                let text = format!("the model has no input `{name}`");
                return Err(vec![Diagnostic::error("unknown-name", text)]);
            };
            Some(symbol.index())
        }
        None => None,
    };
    let is_unknown =
        |symbol: usize| model.symbol_info(model.symbol_at(symbol)).kind == SymbolKind::Unknown;
    let first = u32::try_from(count).expect("fewer than 2^32 symbols");
    let mut graph = Graph::default();
    let rows = graph.rewrite_from(model.graph(), &model.residuals(), |graph, op, _| match op {
        Op::Time => Some(graph.constant(0.0)),
        Op::Parameter(id) => Some(graph.constant(survey.parameters[id.index()])),
        Op::Variable(id) if Some(id.index()) == input => {
            Some(graph.variable(VariableId::from_index(first), Shape::SCALAR))
        }
        Op::Variable(id) if !is_unknown(id.index()) => {
            Some(graph.constant(survey.rest[id.index()]))
        }
        Op::Unary(UnaryOp::Quiet, inner) => Some(*inner),
        _ => simplify(graph, op),
    });
    let waves = input.map(|symbol| Wave {
        expression: graph.constant(survey.rest[symbol]),
        tone: 0,
        name: "source 1".to_owned(),
        size: survey.rest[symbol].abs(),
    });
    Ok(Prepared {
        rows,
        checks: Vec::new(),
        unchecked: 0,
        symbols: count,
        waves: waves.into_iter().collect(),
        driven: BTreeMap::new(),
        rest: survey.rest.clone(),
        fixed: (0..count).filter(|k| !is_unknown(*k) && Some(*k) != input).collect(),
        settled: 0.0,
        graph,
    })
}

impl<'a> Survey<'a> {
    fn new(
        experiment: &'a Experiment,
        request: &'a Request,
        point: &OperatingPoint,
    ) -> Result<Self, Diagnostic> {
        let model = &*experiment.model;
        let Some(moment) = point.run.moment() else {
            return Err(refused("the model has no operating point"));
        };
        let count = model.symbol_count();
        let mut rest = moment.values()[..count].to_vec();
        for phase in &model.runtime().phases {
            rest[phase.index()] = Phase::Transient.code();
        }
        // What a model sets at the start can depend on the kind of analysis.
        if !model.runtime().phases.is_empty() {
            let mut run = experiment.simulator().map_err(first_of)?;
            run.start(&Start::Steady).map_err(first_of)?;
            for (symbol, value) in rest.iter_mut().enumerate() {
                let id = model.symbol_at(symbol);
                let is_phase = model.runtime().phases.contains(&id);
                if model.symbol_info(id).kind == SymbolKind::Discrete && !is_phase {
                    *value = run.value_at(id);
                }
            }
        }
        let inputs = &model.runtime().inputs;
        let mut drives: HashMap<usize, Vec<&Drive>> = HashMap::new();
        for drive in &request.drives {
            let Some(symbol) = inputs.get(&drive.input) else {
                let text = format!("the model has no input `{}`", drive.input);
                return Err(Diagnostic::error("unknown-name", text));
            };
            drives.entry(symbol.index()).or_default().push(drive);
        }
        let functions = experiment.inputs.iter();
        let functions = functions.filter_map(|(name, _)| Some((inputs.get(name)?.index(), name)));
        let functions = functions.filter(|(symbol, _)| !drives.contains_key(symbol));
        let functions = functions.map(|(symbol, name)| (symbol, name.clone())).collect();
        let mut survey = Self {
            model,
            request,
            rest,
            parameters: moment.parameters().to_vec(),
            changed: changed(model),
            drives,
            functions,
            pulses: HashMap::new(),
        };
        for symbol in survey.changed.keys().copied().collect::<Vec<_>>() {
            let id = model.symbol_at(symbol);
            if model.symbol_info(id).kind == SymbolKind::Discrete {
                let is_fixed = |other| survey.is_fixed(other);
                let found = pulse(model, id, &survey.rest, &survey.parameters, is_fixed);
                survey.pulses.extend(found.map(|pulse| (symbol, pulse)));
            }
        }
        Ok(survey)
    }

    /// Whether a symbol keeps its value of the operating point for good.
    fn is_fixed(&self, symbol: usize) -> bool {
        let info = self.model.symbol_info(self.model.symbol_at(symbol));
        match info.kind {
            SymbolKind::Discrete => !self.changed.contains_key(&symbol),
            SymbolKind::Input => {
                self.drive(symbol).is_none() && !self.functions.contains_key(&symbol)
            }
            SymbolKind::Unknown | SymbolKind::External => false,
        }
    }

    /// The waves of an input or of one of its derivatives, whose sum it is.
    fn drive(&self, symbol: usize) -> Option<(&[&'a Drive], u32)> {
        let info = self.model.symbol_info(self.model.symbol_at(symbol));
        self.drives.iter().find_map(|(own, drives)| {
            let base = self.model.symbol_info(self.model.symbol_at(*own));
            let same = (base.variable, base.element) == (info.variable, info.element);
            same.then_some((&**drives, info.order))
        })
    }

    /// Obstacles that are none of the equations: whatever an event does to a state.
    fn check_whole(&self) -> Outcome<()> {
        let model = self.model;
        if model.phasors().is_some() {
            let text = "the model was compiled for amplitudes at one frequency, so its waves are \
                        gone already";
            return Err(vec![refused(text).help("compile it without a phasor")]);
        }
        let mut errors = Vec::new();
        for (symbol, origin) in sorted(&self.changed) {
            let id = model.symbol_at(symbol);
            if model.symbol_info(id).kind == SymbolKind::Unknown {
                let text = format!("an event sets `{}`, so that it jumps", model.name(id));
                errors.push(refused(text).at(origin, "set here"));
            }
        }
        for plan in &model.runtime().integrals {
            if plan.reset.is_some() || plan.moving {
                let text = format!("the integral `{}` begins anew", model.name(plan.output));
                errors.push(refused(text).at(&plan.origin, "the integral"));
            }
        }
        // The rate of an input that was said to change only in steps is not in the
        // equations any more.
        for (own, drives) in &self.drives {
            let variable = model.symbol_info(model.symbol_at(*own)).variable;
            let whole = model.model();
            let roots: Vec<ExprId> = whole.equations.iter().map(|own| own.residual).collect();
            let needs_rate = whole.graph.reachable(&roots).into_iter().any(|id| {
                matches!(whole.graph.op(id), Op::Derivative(inner)
                    if matches!(whole.graph.op(*inner), Op::Variable(id) if *id == variable))
            });
            let has_rate = (0..model.symbol_count()).any(|k| {
                let info = model.symbol_info(model.symbol_at(k));
                info.variable == variable && info.order > 0
            });
            if needs_rate && !has_rate {
                let text = format!("the model needs the rate of change of `{}`", drives[0].input);
                let help = "compile it with a supplied derivative of this input";
                errors.push(refused(text).help(help));
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// Puts in the values of everything that is constant. Returns the residuals, the
    /// conditions that decide the structure, and those that must hold.
    fn fold(&self, graph: &mut Graph) -> (Vec<ExprId>, Vec<ExprId>, Vec<(usize, ExprId)>) {
        let model = self.model;
        let rows = model.residuals();
        let always = model.runtime().checks.iter().enumerate();
        let always = always.filter(|(_, check)| check.stage == Stage::Always);
        let (numbers, checks): (Vec<usize>, Vec<ExprId>) =
            always.map(|(number, check)| (number, check.condition)).unzip();
        let all: Vec<ExprId> =
            rows.iter().chain(model.conditions()).chain(&checks).copied().collect();
        let fixed: Vec<bool> = (0..model.symbol_count()).map(|k| self.is_fixed(k)).collect();
        let new = graph.rewrite_from(model.graph(), &all, |graph, op, _| match op {
            Op::Parameter(id) => Some(graph.constant(self.parameters[id.index()])),
            Op::Variable(id) if fixed[id.index()] => Some(graph.constant(self.rest[id.index()])),
            Op::Unary(UnaryOp::Quiet, inner) => Some(*inner),
            _ => simplify(graph, op),
        });
        let (rows, rest) = new.split_at(rows.len());
        let (conditions, checks) = rest.split_at(model.conditions().len());
        let checks = numbers.into_iter().zip(checks.iter().copied()).collect();
        (rows.to_vec(), conditions.to_vec(), checks)
    }

    /// Refuses what the equations contain and the method cannot take.
    fn check_reached(&self, graph: &Graph, rows: &[ExprId]) -> Outcome<()> {
        let mut seen = BTreeSet::new();
        let mut errors = Vec::new();
        for (row, root) in rows.iter().enumerate() {
            for id in graph.reachable(&[*root]) {
                if !seen.insert(id) {
                    continue;
                }
                let text = match graph.op(id) {
                    Op::Variable(symbol) => {
                        errors.extend(self.obstacle(symbol.index()));
                        continue;
                    }
                    Op::Previous(_) => "an equation uses a value from before an event",
                    Op::Call(..) | Op::CallDifference(..) => {
                        "an equation calls a function of the program or of a foreign model, \
                         which may remember the past"
                    }
                    Op::Draw(..) => "an equation contains a random number that changes",
                    _ => continue,
                };
                errors.push(self.at_row(refused(text), row));
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// Why a symbol in the equations is an obstacle, if it is one.
    fn obstacle(&self, symbol: usize) -> Option<Diagnostic> {
        let model = self.model;
        let id = model.symbol_at(symbol);
        let (name, info) = (model.name(id), model.symbol_info(id));
        // What comes after `#` was added by a translator.
        let name = match name.split_once('#') {
            Some((own, _)) if !own.is_empty() => own.to_owned(),
            _ => name,
        };
        let declared = &model.model().variables[info.variable.index()].origin;
        match info.kind {
            SymbolKind::Unknown => None,
            SymbolKind::Input => {
                let given = self.functions.get(&symbol)?;
                let text = format!("the input `{given}` follows a function of the program");
                Some(refused(text).help("give it as a wave of the request instead"))
            }
            SymbolKind::External => Some(self.past(id, &name, declared)),
            SymbolKind::Discrete if self.pulses.contains_key(&symbol) => None,
            SymbolKind::Discrete => {
                let text =
                    format!("`{name}` changes at events, which harmonic balance cannot follow");
                let origin = self.changed.get(&symbol).unwrap_or(declared);
                Some(refused(text).at(origin, "it is changed here").help("use a run over time"))
            }
        }
    }

    fn past(&self, id: SymbolId, name: &str, declared: &Origin) -> Diagnostic {
        let runtime = self.model.runtime();
        let mut kinds = (runtime.delays.iter().map(|p| (p.output, "a delay", &p.origin)))
            .chain(runtime.ramps.iter().map(|p| (p.output, "a ramp at each step", &p.origin)))
            .chain(runtime.slews.iter().flat_map(|p| {
                [p.output, p.limited, p.level].map(|own| (own, "a limited rate", &p.origin))
            }))
            .chain(runtime.samplers.iter().map(|p| (p.output, "samples of a signal", &p.origin)));
        let found = kinds.find(|(output, ..)| *output == id);
        let (what, origin) = found.map_or(("the past", declared), |(_, what, at)| (what, at));
        refused(format!("`{name}` comes from {what}, which this method cannot take"))
            .at(origin, "made here")
            .help("use a run over time")
    }

    /// Adds the part and the place of an equation to a message.
    fn at_row(&self, error: Diagnostic, row: usize) -> Diagnostic {
        match self.model.equation_behind(row) {
            Some(equation) if equation.owner.is_empty() => {
                error.at(&equation.origin, "in this equation")
            }
            Some(equation) => {
                error.at(&equation.origin, format!("in this equation of `{}`", equation.owner))
            }
            None => error,
        }
    }

    /// Replaces the time by waves.
    fn steady(
        &self,
        mut graph: Graph,
        rows: &[ExprId],
        conditions: &[ExprId],
        checks: &[(usize, ExprId)],
    ) -> Outcome<Prepared> {
        let mut clockwork = Clockwork::default();
        let mut driven = BTreeMap::new();
        for (symbol, pulse) in sorted(&self.pulses) {
            let value = pulse.expression(&mut graph);
            clockwork.give(&mut graph, symbol, value);
        }
        for symbol in 0..self.model.symbol_count() {
            if let Some((drives, order)) = self.drive(symbol) {
                let mut value = drive_expression(&mut graph, drives[0], order);
                for drive in &drives[1..] {
                    let next = drive_expression(&mut graph, drive, order);
                    value = binary(&mut graph, BinaryOp::Add, value, next);
                }
                clockwork.give(&mut graph, symbol, value);
                driven.insert(symbol, clockwork.given[&symbol]);
            }
        }
        let mut errors = Vec::new();
        let mut new = Vec::with_capacity(rows.len());
        for (row, root) in rows.iter().enumerate() {
            match clockwork.rewrite(&mut graph, *root) {
                Ok(root) => new.push(root),
                Err(reason) => {
                    let text = format!("an equation never repeats: {reason}");
                    errors.push(self.at_row(refused(text), row));
                }
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        self.check_structure(&mut graph, &mut clockwork, &new, conditions)?;
        let mut kept = Vec::new();
        for (number, root) in checks {
            let is_plain = graph.reachable(&[*root]).into_iter().all(|id| match graph.op(id) {
                Op::Variable(symbol) => self.obstacle(symbol.index()).is_none(),
                Op::Previous(_) | Op::Call(..) | Op::CallDifference(..) | Op::Draw(..) => false,
                _ => true,
            });
            if is_plain && let Ok(root) = clockwork.rewrite(&mut graph, *root) {
                kept.push((*number, root));
            }
        }
        let all_driven: Vec<ExprId> = driven.values().copied().collect();
        let harmonics = self.harmonics(&graph, &clockwork, &[&new[..], &all_driven].concat())?;
        // A condition can have waves of its own, which nobody asked for.
        kept.retain(|(_, root)| {
            let waves = graph.reachable(&[*root]).into_iter();
            let mut waves = waves.filter(|id| clockwork.waves.contains_key(id));
            waves.all(|id| harmonics.contains_key(&id))
        });
        let unchecked = checks.len() - kept.len();
        let conditions: Vec<ExprId> = kept.iter().map(|(_, root)| *root).collect();
        let roots = [&new[..], &conditions, &all_driven].concat();
        let (graph, roots, waves) = self.take_waves(&graph, &roots, &harmonics);
        let (rows, rest) = roots.split_at(new.len());
        let (conditions, inputs) = rest.split_at(kept.len());
        let numbers = kept.iter().map(|(number, _)| *number);
        let symbols = self.model.symbol_count();
        let prepared = Prepared {
            rows: rows.to_vec(),
            checks: numbers.zip(conditions.iter().copied()).collect(),
            unchecked,
            symbols,
            waves,
            driven: driven.keys().copied().zip(inputs.iter().copied()).collect(),
            rest: self.rest.clone(),
            fixed: (0..symbols).filter(|k| self.is_fixed(*k)).collect(),
            settled: self.pulses.values().map(|own| own.first).fold(clockwork.settled, f64::max),
            graph,
        };
        self.compare(&prepared)?;
        Ok(prepared)
    }

    /// Refuses equations of which others hold when a condition changes.
    fn check_structure(
        &self,
        graph: &mut Graph,
        clockwork: &mut Clockwork,
        rows: &[ExprId],
        conditions: &[ExprId],
    ) -> Outcome<()> {
        let mut deciding = BTreeSet::new();
        for condition in conditions {
            if let Ok(condition) = clockwork.rewrite(graph, *condition)
                && graph.as_constant(condition).is_none()
            {
                deciding.insert(condition);
            }
        }
        for (row, root) in rows.iter().enumerate() {
            let changes = graph.reachable(&[*root]).into_iter().any(
                |id| matches!(graph.op(id), Op::Select(condition, ..) if deciding.contains(condition)),
            );
            if changes {
                let text =
                    "an event changes which equations hold, as an ideal switch or diode does";
                let help = "give the part a resistance in both states, or use a run over time";
                return Err(vec![self.at_row(refused(text).help(help), row)]);
            }
        }
        Ok(())
    }

    /// The tone of each wave in the equations.
    fn harmonics(
        &self,
        graph: &Graph,
        clockwork: &Clockwork,
        rows: &[ExprId],
    ) -> Outcome<HashMap<ExprId, usize>> {
        let mut tones = HashMap::new();
        let mut errors: Vec<Diagnostic> = Vec::new();
        for (row, root) in rows.iter().enumerate() {
            for id in graph.reachable(&[*root]) {
                let Some(frequency) = clockwork.waves.get(&id) else { continue };
                if tones.contains_key(&id) {
                    continue;
                }
                match self.tone(*frequency) {
                    Ok(tone) => {
                        tones.insert(id, tone);
                    }
                    Err(error) => {
                        tones.insert(id, 0);
                        errors.push(self.at_row(error, row));
                    }
                }
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        match (&self.request.oscillation, tones.is_empty()) {
            (None, true) => {
                let text = "nothing in the model changes with the time";
                let help = "for a model that oscillates by itself, name a variable that shows it; \
                            otherwise give an input a wave";
                Err(vec![refused(text).help(help)])
            }
            (Some(_), false) => {
                let text = "a source of the model changes with the time, so the model does not \
                            oscillate by itself";
                Err(vec![refused(text).help("ask for the frequency of the source as a tone")])
            }
            _ => Ok(tones),
        }
    }

    /// The tone that a wave repeats with.
    fn tone(&self, frequency: f64) -> Result<usize, Diagnostic> {
        let tones = &self.request.tones;
        let harmonic = |tone: f64| {
            let harmonic = (frequency / tone).round();
            let fits = (frequency / tone - harmonic).abs() <= SAME_FREQUENCY * harmonic;
            (harmonic >= 1.0 && fits).then_some(harmonic)
        };
        let found = tones.iter().enumerate();
        let mut found: Vec<(usize, f64)> =
            found.filter_map(|(k, tone)| Some((k, harmonic(tone.frequency)?))).collect();
        found.sort_by(|a, b| a.1.total_cmp(&b.1));
        let Some((tone, harmonic)) = found.first().copied() else {
            let list: Vec<String> =
                tones.iter().map(|tone| format!("{} Hz", tone.frequency)).collect();
            let text = format!(
                "a source repeats with {frequency} Hz, which is no harmonic of {}",
                list.join(" or ")
            );
            return Err(refused(text).help("every source must repeat with one of the tones"));
        };
        let most = tones[tone].harmonics;
        if harmonic > f64::from(most) {
            let text = format!(
                "a source has the harmonic {harmonic} of {} Hz, and only {most} are kept",
                tones[tone].frequency
            );
            return Err(Diagnostic::error("invalid-setting", text).help("ask for more harmonics"));
        }
        Ok(tone)
    }

    /// Gives each part that depends on the time and one tone alone a symbol of its own.
    fn take_waves(
        &self,
        source: &Graph,
        roots: &[ExprId],
        tones: &HashMap<ExprId, usize>,
    ) -> (Graph, Vec<ExprId>, Vec<Wave>) {
        // Which tones and whether symbols are in each expression.
        let mut content: HashMap<ExprId, (u8, bool)> = HashMap::new();
        for id in source.reachable(roots) {
            let own = if let Some(tone) = tones.get(&id) {
                (1 << tone, false)
            } else if let Op::Variable(_) = source.op(id) {
                (0, true)
            } else {
                let mut sum = (0, false);
                source.op(id).each_operand(|operand| {
                    let (tones, symbols) = content[&operand];
                    sum = (sum.0 | tones, sum.1 | symbols);
                });
                sum
            };
            content.insert(id, own);
        }
        let count = self.model.symbol_count();
        let mut graph = source.clone();
        let mut known: HashMap<ExprId, ExprId> = HashMap::new();
        let mut waves = Vec::new();
        let mut pending: Vec<ExprId> = roots.iter().rev().copied().collect();
        let mut seen = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            let (own, has_symbols) = content[&id];
            if own.is_power_of_two() && !has_symbols {
                let number = u32::try_from(count + waves.len()).expect("fewer than 2^32 symbols");
                let symbol = graph.variable(VariableId::from_index(number), Shape::SCALAR);
                known.insert(id, symbol);
                let tone = own.trailing_zeros() as usize;
                let name = format!("source {}", waves.len() + 1);
                waves.push(Wave {
                    expression: id,
                    tone,
                    name,
                    size: self.largest(source, id, tone),
                });
            } else {
                source.op(id).each_operand(|operand| pending.push(operand));
            }
        }
        let new: Vec<ExprId> =
            (roots.iter()).map(|root| graph.rewrite_again(*root, &mut known, simplify)).collect();
        // Only what is needed, so that evaluating it takes no longer than it must.
        let all: Vec<ExprId> =
            new.iter().copied().chain(waves.iter().map(|wave| wave.expression)).collect();
        let mut small = Graph::default();
        let all = small.rewrite_from(&graph, &all, |_, _, _| None);
        for (wave, expression) in waves.iter_mut().zip(&all[new.len()..]) {
            wave.expression = *expression;
        }
        (small, all[..new.len()].to_vec(), waves)
    }

    /// The largest value of a wave at some moments of a period.
    fn largest(&self, graph: &Graph, wave: ExprId, tone: usize) -> f64 {
        const MOMENTS: u32 = 64;
        let value = |k: u32| {
            let time = f64::from(k) / f64::from(MOMENTS) / self.request.tones[tone].frequency;
            graph.evaluate(wave, &Values { time, symbols: &[], parameters: &[] }).abs()
        };
        (0..MOMENTS).map(value).filter(|size| size.is_finite()).fold(0.0, f64::max)
    }

    /// Compares the rewritten equations with those of the model at late times and with
    /// arbitrary values, so that no source is misunderstood in silence.
    fn compare(&self, prepared: &Prepared) -> Outcome<()> {
        let model = self.model;
        let period = self.request.tones.iter().map(|tone| 1.0 / tone.frequency).fold(0.0, f64::max);
        let after = prepared.settled.max(0.0);
        if !after.is_finite() {
            return Err(vec![refused("a condition on the time never settles")]);
        }
        let mut compared = vec![false; prepared.rows.len()];
        let mut chance = 0.5;
        for turn in 0..5 {
            let time = after + period * (0.371 + 1.618 * f64::from(turn));
            let mut symbols = self.rest.clone();
            for (symbol, value) in symbols.iter_mut().enumerate() {
                let id = model.symbol_at(symbol);
                chance = (chance * 997.0 + 0.618_034_f64).fract();
                if model.symbol_info(id).kind == SymbolKind::Unknown {
                    *value += (0.02 * value.abs() + 1e-3 * model.scaling(id).0) * (chance - 0.5);
                }
                if let Some(pulse) = self.pulses.get(&symbol) {
                    *value = pulse.begin(time);
                }
                if let Some((drives, order)) = self.drive(symbol) {
                    *value = drives.iter().map(|drive| drive_value(drive, order, time)).sum();
                }
            }
            let parameters = &self.parameters;
            let old = model
                .graph()
                .evaluate_all(&model.residuals(), &Values { time, symbols: &symbols, parameters });
            let waves: Vec<ExprId> = prepared.waves.iter().map(|wave| wave.expression).collect();
            let at = Values { time, symbols: &[], parameters: &[] };
            symbols.extend(prepared.graph.evaluate_all(&waves, &at));
            let at = Values { time, symbols: &symbols, parameters: &[] };
            let new = prepared.graph.evaluate_all(&prepared.rows, &at);
            for (row, (old, new)) in old.iter().zip(&new).enumerate() {
                if !old.is_finite() && !new.is_finite() {
                    continue;
                }
                compared[row] = true;
                let apart = (old - new).abs();
                let is_same = apart <= SAME_VALUE * (old.abs() + new.abs());
                if !is_same && (apart.is_nan() || apart > f64::MIN_POSITIVE) {
                    let text = "an equation depends on the time in a way that was not understood";
                    return Err(vec![self.at_row(refused(text), row)]);
                }
            }
        }
        match compared.iter().position(|is_compared| !is_compared) {
            Some(row) => {
                let text = "an equation has no finite value near the operating point";
                Err(vec![self.at_row(refused(text), row)])
            }
            None => Ok(()),
        }
    }
}

/// The symbols that events and charts change after the start.
fn changed(model: &CompiledModel) -> HashMap<usize, Origin> {
    let runtime = model.runtime();
    let mut changed = HashMap::new();
    for event in &runtime.events {
        if !only_at_ends(&event.trigger) {
            for (symbol, _) in &event.updates {
                changed.entry(symbol.index()).or_insert_with(|| event.origin.clone());
            }
        }
    }
    for chart in &runtime.charts {
        let entries = chart.entry.iter().flatten().map(|(symbol, _)| *symbol);
        for symbol in entries.chain([chart.active]) {
            let variable = model.symbol_info(symbol).variable.index();
            let origin = &model.model().variables[variable].origin;
            changed.entry(symbol.index()).or_insert_with(|| origin.clone());
        }
    }
    let slews = runtime.slews.iter().flat_map(|own| [(own.limited, own), (own.level, own)]);
    for (symbol, own) in slews {
        changed.entry(symbol.index()).or_insert_with(|| own.origin.clone());
    }
    changed
}

fn sorted<T>(map: &HashMap<usize, T>) -> impl Iterator<Item = (usize, &T)> {
    let mut list: Vec<(usize, &T)> = map.iter().map(|(key, value)| (*key, value)).collect();
    list.sort_by_key(|(key, _)| *key);
    list.into_iter()
}

/// The angular frequency of a wave to the power of an order, and how far a derivative
/// of this order is ahead.
fn differentiated(drive: &Drive, order: u32) -> (f64, f64) {
    let omega = TAU * drive.frequency;
    let size = (0..order).fold(drive.amplitude, |size, _| size * omega);
    (size, drive.phase + f64::from(order) * std::f64::consts::FRAC_PI_2)
}

fn drive_expression(graph: &mut Graph, drive: &Drive, order: u32) -> ExprId {
    let (size, phase) = differentiated(drive, order);
    let (omega, time) = (graph.constant(TAU * drive.frequency), graph.time());
    let phase = graph.constant(phase);
    let angle = binary(graph, BinaryOp::Multiply, omega, time);
    let angle = binary(graph, BinaryOp::Add, angle, phase);
    let (wave, size) = (graph.unary(UnaryOp::Cos, angle), graph.constant(size));
    let wave = binary(graph, BinaryOp::Multiply, size, wave);
    let mean = graph.constant(if order == 0 { drive.mean } else { 0.0 });
    binary(graph, BinaryOp::Add, mean, wave)
}

fn drive_value(drive: &Drive, order: u32, time: f64) -> f64 {
    let (size, phase) = differentiated(drive, order);
    let mean = if order == 0 { drive.mean } else { 0.0 };
    mean + size * libm::cos(TAU * drive.frequency * time + phase)
}
