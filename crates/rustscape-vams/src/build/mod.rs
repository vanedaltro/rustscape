//! From a checked design to a model that can be simulated.
//!
//! Every instance of a module is run once with values that stand for whatever
//! the simulation will bring. What it contributes to its branches becomes
//! equations, and everything goes into one component without parts.

mod circuit;
mod event;
mod expression;
mod finish;
mod foreign;
mod frame;
mod integer;
mod message;
mod network;
mod number;
mod operator;
mod overrides;
mod statement;
mod survey;
mod system;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use rustscape_ir::{
    ComponentBuilder, Diagnostic, Expr, ExprId, ExprKind, Library, Message, Model, Op, Origin,
    VariableId,
};
use rustscape_units::Unit;

use crate::model::{Body, Design, Instance, Module, Program, Project, Range, SystemParameter};
use crate::preprocess::Input;
use crate::report::{Outcome, Reported, Reports, locate};
use crate::syntax::{Place, SyntaxTree};
pub use foreign::Modules;
pub(crate) use overrides::read as read_overrides;

use event::{Assigned, Named, Reaction, Retained};
use foreign::Outside;
use frame::Env;
use network::{Branches, Wire};
use number::{Lazy, Num, Truth};
use survey::Survey;

/// Steps for building one model. A large transistor model takes some hundred
/// thousand for each instance.
const MOST_WORK: u64 = 10_000_000;

/// The steps that stand for a message or event, which need more memory than
/// others.
const MESSAGE_STEPS: u64 = 32;

/// Entries that the graph of one model may have.
const MOST_ENTRIES: usize = 2_000_000;

/// What a model is built for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conditions {
    /// The temperature of the circuit in kelvin, which `$temperature` gives.
    pub temperature: f64,
}

impl Default for Conditions {
    /// 27 degrees Celsius.
    fn default() -> Self {
        Self { temperature: 300.15 }
    }
}

/// Texts by their number.
#[derive(Debug, Default)]
struct Texts {
    list: Vec<Arc<str>>,
    codes: HashMap<Arc<str>, usize>,
}

impl Texts {
    #[expect(clippy::cast_precision_loss, reason = "there are not that many texts")]
    fn code(&mut self, text: &str) -> f64 {
        if let Some(code) = self.codes.get(text) {
            return *code as f64;
        }
        let text: Arc<str> = text.into();
        self.list.push(Arc::clone(&text));
        self.codes.insert(text, self.list.len() - 1);
        (self.list.len() - 1) as f64
    }

    fn get(&self, code: f64) -> Option<&str> {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "saturates")]
        self.list.get(code as usize).map(|text| &**text)
    }
}

/// What belongs to the instance that is being run.
struct Own {
    /// Its position in the design.
    index: usize,
    /// What stands before all its names.
    prefix: String,
    survey: Rc<Survey>,
    /// The values from which its variables begin; nothing if the simulation
    /// has to calculate one.
    starts: Vec<Vec<Option<f64>>>,
    retained: BTreeMap<(u32, u32), Retained>,
    /// How many conditions lead to the event that is being run.
    path_start: usize,
    /// The event that is being run.
    reaction: Option<Reaction>,
    reactions: Vec<Reaction>,
    /// What is assigned after each solution, besides variables of the module.
    updates: Vec<(Assigned, Num)>,
    /// What is written after each solution.
    messages: Vec<Message<Expr>>,
    /// Which named events the next event waits for.
    answers: Vec<(Assigned, Num)>,
    named: Vec<Option<Named>>,
    /// Limits for the next step from events.
    bounds: Vec<Num>,
    /// Indirect contributions: a branch, and an equation that decides it.
    indirect: Vec<(usize, Num, Num)>,
}

/// The state of building one model.
struct Lowering<'a> {
    c: ComponentBuilder<'a>,
    library: &'a Library,
    tree: &'a SyntaxTree,
    design: &'a Design,
    /// What the parts and nets of another language are.
    outside: &'a Outside,
    /// The name of the whole model, if this is it.
    whole: String,
    input: &'a Input,
    conditions_of_use: Conditions,
    reports: Reports,
    work: u64,
    /// Whether going on would only take more time.
    aborted: bool,
    texts: Texts,
    files: HashMap<String, Rc<str>>,
    /// How many hidden things there are.
    count: usize,
    /// Where the part of the program is that is being built.
    present: Origin,
    names: HashSet<String>,

    lazies: Vec<Lazy>,
    facts: HashMap<ExprId, bool>,
    assumed: Vec<(ExprId, Option<bool>)>,
    path: Vec<(ExprId, bool)>,
    /// For numbers that are one while a condition holds, the condition.
    conditions: HashMap<ExprId, ExprId>,
    ranges: HashMap<ExprId, (f64, f64)>,
    /// How large potentials and flows typically are.
    sizes: HashMap<ExprId, f64>,
    /// Derivatives that start at zero if nothing else is asked for.
    resting: HashSet<ExprId>,
    /// Variables that change only at events.
    still: HashSet<VariableId>,
    /// Those that tell which analysis runs.
    phases: HashSet<VariableId>,
    /// For each entry whether it changes gradually.
    moving: Vec<bool>,
    /// Entries with all of their conditions watched.
    loud: HashMap<ExprId, ExprId>,

    wires: Vec<Wire>,
    branches: Vec<Branches>,
    /// The inputs for digital values, by item, element, bits and plane.
    digital: BTreeMap<DigitalKey, ExprId>,
    inputs: Vec<crate::DigitalInput>,
    /// The items that count digital events.
    counts: Vec<u32>,
    own: Own,
}

/// The item, the element, the lowest bit, the number of bits and the plane.
type DigitalKey = (u32, u32, u32, u32, crate::Plane);

/// The name of an element of a variable.
fn element_name(name: &str, dimensions: &[Range], mut element: usize) -> String {
    let mut indices = Vec::new();
    for range in dimensions.iter().rev() {
        indices.push(range.index(element % range.len()));
        element /= range.len();
    }
    // Names with this sign are hidden.
    let name = name.replace('#', "\u{ff03}");
    indices.iter().rev().fold(name, |name, index| format!("{name}[{index}]"))
}

/// The path of an instance without the name of the uppermost module.
fn short_path(design: &Design, path: &str, wrapped: bool) -> String {
    let mut rest = path;
    let known = design.instances.first().map_or("", |instance| &instance.path);
    // Converters stand alone, but below another instance.
    let below = |path: &str| path.strip_prefix(known).is_some_and(|rest| rest.starts_with('.'));
    let tops = design.instances.iter().filter(|instance| instance.parent.is_none());
    let single = tops.filter(|instance| !below(&instance.path)).count() == 1;
    if single {
        rest = rest.strip_prefix(known).unwrap_or(rest).trim_start_matches('.');
        if wrapped {
            rest = rest.split_once('.').map_or("", |(_, rest)| rest);
        }
    }
    rest.replace('#', "\u{ff03}")
}

impl Program {
    /// Builds the model below an uppermost module. `overrides` gives
    /// parameters of it new values, written as in the program: a number such
    /// as `4.7k`, a text in double quotes, or `{1, 2, 3}` for an array.
    ///
    /// Parameters are fixed in the model. To change one, build it again.
    ///
    /// # Errors
    ///
    /// All mistakes that were found.
    pub fn model(
        &self,
        top: &str,
        overrides: &[(&str, &str)],
        conditions: &Conditions,
    ) -> Result<Model, Vec<Diagnostic>> {
        let overrides = overrides::read(overrides).map_err(|error| vec![error])?;
        let overrides: Vec<_> =
            overrides.iter().map(|(name, values)| (*name, values.clone())).collect();
        self.model_of(&self.design(&[top], &overrides)?, *conditions, false)
    }

    /// Brings a design into the form of a model.
    ///
    /// # Errors
    ///
    /// All mistakes that were found.
    pub fn lower(
        &self,
        design: &Design,
        conditions: &Conditions,
    ) -> Result<Model, Vec<Diagnostic>> {
        self.model_of(design, *conditions, false)
    }

    /// `wrapped` if the uppermost module only holds the real one.
    fn model_of(
        &self,
        design: &Design,
        conditions: Conditions,
        wrapped: bool,
    ) -> Result<Model, Vec<Diagnostic>> {
        check_conditions(conditions)?;
        let built = crate::model::with_stack(|| build(self, design, conditions, wrapped, &[]));
        built.map(|(model, _)| model)
    }

    /// Like [`Program::lower`] for the analog part of a program with both.
    /// `counts` are the items that count digital events.
    pub(crate) fn mixed_model(
        &self,
        design: &Design,
        conditions: Conditions,
        counts: &[u32],
    ) -> Result<(Model, Vec<crate::DigitalInput>), Vec<Diagnostic>> {
        check_conditions(conditions)?;
        crate::model::with_stack(|| build(self, design, conditions, false, counts))
    }
}

impl Project {
    /// Reads the program and builds the model below an uppermost module, for
    /// 27 degrees Celsius. `overrides` gives parameters new values, as for
    /// [`Program::model`]. Those of instances have their path in front, as in
    /// `amplifier.r1.r`.
    ///
    /// Warnings are part of the result.
    ///
    /// # Errors
    ///
    /// All mistakes that were found.
    pub fn model(&self, top: &str, overrides: &[(&str, &str)]) -> Result<Model, Vec<Diagnostic>> {
        self.model_at(top, overrides, &Conditions::default())
    }

    /// Like [`Project::model`] for other conditions.
    ///
    /// # Errors
    ///
    /// All mistakes that were found.
    pub fn model_at(
        &self,
        top: &str,
        overrides: &[(&str, &str)],
        conditions: &Conditions,
    ) -> Result<Model, Vec<Diagnostic>> {
        if !overrides.iter().any(|(name, _)| name.contains('.')) {
            return self.parse().model(top, overrides, conditions);
        }
        let plain = self.parse();
        if !plain.modules().contains(&top) {
            return plain.model(top, &[], conditions);
        }
        let (name, text) =
            overrides::wrapper(top, &plain.modules(), overrides).map_err(|error| vec![error])?;
        let program = self.clone().source("<overrides>", text).parse();
        let design = program.design(&[&name], &[])?;
        program.model_of(&design, *conditions, true)
    }
}

fn check_conditions(conditions: Conditions) -> Result<(), Vec<Diagnostic>> {
    if conditions.temperature.is_finite() && conditions.temperature > 0.0 {
        return Ok(());
    }
    let message = "the temperature must be positive and finite, in kelvin";
    Err(vec![Diagnostic::error("invalid-value", message)])
}

fn build(
    program: &Program,
    design: &Design,
    conditions: Conditions,
    wrapped: bool,
    counts: &[u32],
) -> Result<(Model, Vec<crate::DigitalInput>), Vec<Diagnostic>> {
    let mut library = Library::new();
    let domains = network::domains(&mut library, design).map_err(|error| vec![error])?;
    let name = design.instances.get(usize::from(wrapped)).map_or("", |top| &*top.module.name);
    let (outside, notes) = program.with_circuits(design, &domains, &mut library, conditions)?;
    let (component, mut reports, inputs) = {
        let mut lowering = Lowering::new(program, design, &library, name, conditions, &outside);
        lowering.reports.extend(design.warnings.iter().cloned().chain(notes));
        lowering.counts = counts.to_vec();
        let done = lowering.everything(&domains, wrapped);
        let Lowering { c, mut reports, inputs, .. } = lowering;
        let component = done.and_then(|()| c.finish().map_err(|error| reports.push(error)));
        (component, reports, inputs)
    };
    let (Ok(component), false) = (component, reports.has_errors()) else {
        return Err(reports.into_list());
    };
    let id = library.add(component);
    match library.flatten(id) {
        Ok(mut model) => {
            reports.extend(std::mem::take(&mut model.warnings));
            model.warnings = reports.into_list();
            Ok((model, inputs))
        }
        Err(errors) => {
            reports.extend(errors);
            Err(reports.into_list())
        }
    }
}

impl<'a> Lowering<'a> {
    fn new(
        program: &'a Program,
        design: &'a Design,
        library: &'a Library,
        name: &str,
        conditions: Conditions,
        outside: &'a Outside,
    ) -> Self {
        let mut c = ComponentBuilder::new(library, name);
        c.permit_any_names();
        let (tree, input) = program.sources_of();
        Self {
            c,
            library,
            tree,
            design,
            outside,
            whole: name.to_owned(),
            input,
            conditions_of_use: conditions,
            reports: Reports::default(),
            work: 0,
            aborted: false,
            texts: Texts::default(),
            files: HashMap::new(),
            count: 0,
            present: Origin::caller(),
            names: HashSet::new(),
            lazies: Vec::new(),
            facts: HashMap::new(),
            assumed: Vec::new(),
            path: Vec::new(),
            conditions: HashMap::new(),
            ranges: HashMap::new(),
            sizes: HashMap::new(),
            resting: HashSet::new(),
            still: HashSet::new(),
            phases: HashSet::new(),
            moving: Vec::new(),
            loud: HashMap::new(),
            wires: Vec::new(),
            branches: Vec::new(),
            digital: BTreeMap::new(),
            inputs: Vec::new(),
            counts: Vec::new(),
            own: Own::new(0, String::new(), Rc::default(), Vec::new()),
        }
    }

    fn everything(&mut self, domains: &network::Domains, wrapped: bool) -> Outcome {
        let paths: Vec<String> = self
            .design
            .instances
            .iter()
            .map(|instance| short_path(self.design, &instance.path, wrapped))
            .collect();
        let surveys = self.connect(domains, &paths, wrapped)?;
        for (index, survey) in surveys.into_iter().enumerate() {
            let prefix = network::prefix(&paths[index]);
            // A mistake in one instance does not hide those of others.
            let _ = self.instance(index, prefix, survey);
            if self.aborted {
                break;
            }
        }
        if self.reports.has_errors() {
            Err(Reported)
        } else {
            self.float();
            Ok(())
        }
    }

    // --- The instance

    fn instance_now(&self) -> &'a Instance {
        &self.design.instances[self.own.index]
    }

    fn module(&self) -> &'a Module {
        &self.instance_now().module
    }

    fn system(&self) -> crate::model::SystemValues {
        self.instance_now().system
    }

    /// How many equal devices the instance stands for.
    fn multiplicity(&self) -> f64 {
        self.system().get(SystemParameter::Multiplicity)
    }

    /// The values with which variables begin, if they are the same each time.
    fn initial_values(&mut self, body: &Body) -> Env {
        let texts = &mut self.texts;
        let values = body.variables.iter().map(|variable| {
            let values = variable.initial.iter();
            let values = values.map(|v| Num::Known(frame::number(v, &mut |text| texts.code(text))));
            Rc::new(values.collect())
        });
        values.collect()
    }

    // --- Messages

    fn error(&mut self, place: Place, code: &'static str, message: impl Into<String>) -> Reported {
        let error = self.placed(Diagnostic::error(code, message), place);
        self.reports.push(error)
    }

    fn error_help(
        &mut self,
        place: Place,
        code: &'static str,
        message: impl Into<String>,
        help: &str,
    ) -> Reported {
        let error = self.placed(Diagnostic::error(code, message), place).help(help);
        self.reports.push(error)
    }

    fn warning(&mut self, place: Place, code: &'static str, message: &str, help: &str) {
        let warning = self.placed(Diagnostic::warning(code, message), place).help(help);
        self.reports.push(warning);
    }

    /// Something must be known before the simulation and is not.
    fn not_known(&mut self, place: Place, what: &str) -> Reported {
        let message = format!("{what} depends on the simulation");
        let help = "it has to be known when the model is built: use parameters and numbers only";
        self.error_help(place, "not-constant", message, help)
    }

    fn placed(&self, diagnostic: Diagnostic, place: Place) -> Diagnostic {
        match self.tree.tokens().get(place.first as usize) {
            Some(token) => {
                locate(diagnostic, self.tree.sources(), self.tree.expansions(), *token, "")
            }
            None => diagnostic,
        }
    }

    fn origin(&self, place: Place) -> Origin {
        self.tree.sources().origin(self.tree.span(place))
    }

    /// Lets messages about what follows name a place.
    fn locate(&mut self, place: Place) {
        let origin = self.origin(place);
        self.c.locate(&origin);
        self.present = origin;
    }

    /// Reports the error of a step of the builder.
    fn built<T>(&mut self, place: Place, result: Result<T, Diagnostic>) -> Outcome<T> {
        result.map_err(|error| {
            let error = if error.labels.is_empty() { self.placed(error, place) } else { error };
            self.reports.push(error)
        })
    }

    /// Counts what is done, against programs that would take for ever.
    fn spend(&mut self, steps: u64, place: Place) -> Outcome {
        self.work = self.work.saturating_add(steps);
        self.room(0, place)
    }

    /// Makes sure that a number of entries still fit, before they take memory.
    fn room(&mut self, more: usize, place: Place) -> Outcome {
        let entries = self.c.graph().len() + self.lazies.len();
        if self.work <= MOST_WORK && entries.saturating_add(more) <= MOST_ENTRIES {
            return Ok(());
        }
        if self.aborted {
            return Err(Reported);
        }
        self.aborted = true;
        let message = "the model is too large";
        let help = "loops are repeated for each pass, and functions for each call; use fewer \
            passes, smaller arrays or fewer instances";
        Err(self.error_help(place, "too-large", message, help))
    }

    // --- Expressions for the builder

    /// The entry of a variable.
    fn kept(&mut self, expr: &Expr) -> ExprId {
        match self.c.keep(expr).map(|kept| kept.kind().clone()) {
            Ok(ExprKind::Kept(id, ..)) => id,
            // Everything that comes here was made by the builder.
            _ => self.c.graph_mut().constant(0.0),
        }
    }

    /// An entry as an expression, which is a condition or not.
    fn entry(&self, id: ExprId, unit: Unit, condition: bool) -> Expr {
        Expr::new(ExprKind::Kept(id, unit, condition), self.present.clone())
    }

    /// The same expression at the present place of the program. The builder
    /// takes the place of the caller, which means nothing to the user.
    fn placed_here(&self, expr: &Expr) -> Expr {
        Expr::new(expr.kind().clone(), self.present.clone())
    }

    fn with_unit(&mut self, value: Num, unit: &str) -> Expr {
        match self.read(value) {
            Num::Known(value) if unit == "1" => self.placed_here(&Expr::from(value)),
            Num::Known(value) => self.placed_here(&Expr::quantity(value, unit)),
            other => {
                let id = self.id(other);
                let unit = self.library.units.parse(unit).unwrap_or_else(|_| Unit::one());
                self.entry(id, unit, false)
            }
        }
    }

    fn plain(&mut self, value: Num) -> Expr {
        self.with_unit(value, "1")
    }

    /// The input of an operator. Conditions in it do not stop a step.
    fn calm_expr(&mut self, value: Num) -> Expr {
        self.plain(value)
    }

    /// The input of an operator that has to know when its input jumps.
    fn watched_expr(&mut self, value: Num) -> Expr {
        match self.read(value) {
            Num::Id(id) => {
                let id = self.watched(id);
                self.plain(Num::Id(id))
            }
            other => self.plain(other),
        }
    }

    fn seconds(&mut self, value: Num) -> Expr {
        self.with_unit(value, "s")
    }

    /// An integral over time of a plain number.
    fn plain_seconds(&mut self, value: Num) -> Expr {
        self.with_unit(value, "s")
    }

    fn per_second(&mut self, value: Num) -> Expr {
        self.with_unit(value, "1/s")
    }

    /// The density of noise in the square of a plain number per hertz.
    fn density(&mut self, value: Num) -> Expr {
        self.with_unit(value, "s")
    }

    /// A condition for a trigger.
    fn condition_expr(&mut self, truth: Truth) -> Expr {
        let id = self.truth_id(truth);
        let id = self.watched(id);
        self.entry(id, Unit::one(), true)
    }

    /// A name that nothing else has, and that is not shown.
    fn fresh(&mut self, what: &str) -> String {
        self.count += 1;
        format!("{}{what}#{}", self.own.prefix, self.count)
    }

    /// A name for something that is shown, changed if it is used already.
    fn unique(&mut self, name: &str) -> String {
        let mut result = name.to_owned();
        let mut number = 1;
        while !self.names.insert(result.clone()) {
            number += 1;
            result = format!("{name}~{number}");
        }
        result
    }

    /// A variable that only events change, and that is not shown.
    fn hidden(&mut self, name: &str, start: f64, place: Place) -> Expr {
        let name = self.fresh(&format!("{name}."));
        let made = self.c.discrete(&name, "1", start);
        let Ok(made) = self.built(place, made) else {
            self.aborted = true;
            return Expr::from(0.0);
        };
        if let ExprKind::Variable(id) = made.kind() {
            self.still.insert(*id);
        }
        made
    }

    /// The input for something of the digital part. It changes only at events.
    fn digital_input(&mut self, input: crate::DigitalInput, place: Place) -> ExprId {
        let key = (input.item, input.element, input.offset, input.width, input.plane);
        if let Some(known) = self.digital.get(&key) {
            return *known;
        }
        let made = self.c.input(&input.input, "1", 0.0);
        let Ok(made) = self.built(place, made) else {
            self.aborted = true;
            return self.c.graph_mut().constant(0.0);
        };
        if let ExprKind::Variable(id) = made.kind() {
            self.still.insert(*id);
        }
        let id = self.kept(&made);
        self.digital.insert(key, id);
        self.inputs.push(input);
        id
    }

    /// The value of the digital part that an analog block reads.
    fn digital_value(&mut self, index: u32, wanted: crate::Plane, place: Place) -> Num {
        use crate::Plane;
        let own = &self.module().digital[index as usize];
        let one = |lowering: &mut Self, plane: Plane| {
            let input = crate::DigitalInput {
                input: format!("#digital{}", lowering.inputs.len()),
                item: own.item,
                element: own.element,
                offset: own.offset,
                width: own.width,
                signed: own.signed,
                plane,
            };
            let id = lowering.digital_input(input, place);
            if !own.real {
                let range = if own.width == 32 {
                    number::WHOLE
                } else {
                    let size = 2_f64.powi(own.width.cast_signed());
                    if own.signed { (-size / 2.0, size / 2.0 - 1.0) } else { (0.0, size - 1.0) }
                };
                lowering.ranges.insert(id, range);
            }
            Num::Id(id)
        };
        if wanted != Plane::Known || own.real {
            return one(self, wanted);
        }
        let value = one(self, Plane::Known);
        for (plane, letter) in [(Plane::Unknown, 'x'), (Plane::Off, 'z')] {
            let bits = one(self, plane);
            let known = self.compare(rustscape_ir::BinaryOp::Equal, bits, Num::Known(0.0));
            let text = format!(
                "the digital value `{}` is unknown (`{letter}`) where a number is needed",
                own.name
            );
            self.demand(known, &text, place);
        }
        value
    }

    /// Whether the present analysis has one of the names.
    fn analysis(&mut self, names: &[Arc<str>]) -> Truth {
        let names: Vec<&str> = names.iter().map(|name| &**name).collect();
        let made = self.c.analysis(&names);
        if !names.iter().any(|name| {
            matches!(*name, "ac" | "dc" | "ic" | "noise" | "nodeset" | "static" | "tran")
        }) {
            return Truth::Known(false);
        }
        let id = self.kept(&made);
        for used in self.c.graph().reachable(&[id]) {
            if let Op::Variable(variable) = self.c.graph().op(used) {
                self.still.insert(*variable);
                self.phases.insert(*variable);
            }
        }
        Truth::Id(id)
    }

    /// The simulation ends with an error if something does not hold where the
    /// program is.
    fn demand(&mut self, holds: Truth, text: &str, place: Place) {
        let holds = self.settled(holds);
        if holds == Truth::YES {
            return;
        }
        let fails = self.not(holds);
        let path = self.here();
        let when = self.and_all(path, fails);
        if when == Truth::YES && self.own.reaction.is_none() {
            self.error(place, "invalid-value", text);
            return;
        }
        let when = self.condition_expr(when);
        let message = Message {
            when,
            level: rustscape_ir::Level::Fatal,
            parts: vec![rustscape_ir::Part::Text(text.to_owned())],
            changes_only: false,
            stop: None,
            origin: self.origin(place),
        };
        self.say(message);
    }

    /// Writes a message at the present event or after each solution.
    fn say(&mut self, message: Message<Expr>) {
        self.work += MESSAGE_STEPS;
        match &mut self.own.reaction {
            Some(reaction) => reaction.messages.push(message),
            None => self.own.messages.push(message),
        }
    }
}

impl Own {
    fn new(
        index: usize,
        prefix: String,
        survey: Rc<Survey>,
        starts: Vec<Vec<Option<f64>>>,
    ) -> Self {
        Self {
            index,
            prefix,
            survey,
            starts,
            retained: BTreeMap::new(),
            path_start: 0,
            reaction: None,
            reactions: Vec::new(),
            updates: Vec::new(),
            messages: Vec::new(),
            answers: Vec::new(),
            named: Vec::new(),
            bounds: Vec::new(),
            indirect: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An array at a place that is not known needs entries for each element. A
    /// test once took gigabytes before the limit was found.
    #[test]
    fn the_limit_is_found_before_the_memory_is_taken() {
        let text = "`include \"disciplines.vams\"
            module top; electrical a; real x[0:999999]; integer i;
            analog begin i = V(a); x[i] = 1; I(a) <+ x[i + 1]; end
            endmodule";
        let program = Project::new().source("a.va", text).parse();
        let design = program.design(&["top"], &[]).unwrap_or_else(|list| panic!("{list:?}"));
        let mut library = Library::new();
        let domains = network::domains(&mut library, &design).unwrap_or_default();
        let outside = Outside::default();
        let conditions = Conditions::default();
        let mut lowering = Lowering::new(&program, &design, &library, "top", conditions, &outside);
        assert!(lowering.everything(&domains, false).is_err());
        assert!(lowering.c.graph().len() < 1000, "{}", lowering.c.graph().len());
        let list = lowering.reports.into_list();
        assert!(list.iter().any(|own| own.code.as_deref() == Some("too-large")), "{list:?}");
    }
}
