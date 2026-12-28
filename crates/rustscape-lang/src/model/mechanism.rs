//! Mechanisms: bodies, joints and what else their sections list.
//!
//! The words come from a [`Mechanics`], which also makes the equations. Here
//! items are read with these words: names are looked up, numbers are converted,
//! and what is left out or too much is reported. The whole mechanism is put
//! together when something first uses one of its results, such as `elbow.q`.

use std::collections::{BTreeMap, BTreeSet};

use rustscape_ir::{
    Assembly, Count, Description, Diagnostic, Expr, ExprKind, Given, ItemClass, Mechanics, Setting,
    Severity, Wants, Word,
};
use rustscape_units::Unit;

use super::elaborate::{Elaborator, State};
use super::plan::{Variable, VariableClass};
use super::report::{Outcome, Reported};
use super::scope::{Binding, DomainMember, Scope};
use super::term::{Run, Term, Varies, quantity};
use crate::spelling::closest;
use crate::syntax::Span;
use crate::syntax::ast::{self, Argument, ExprKind as Kind, MemberClass, PartClass, Target};
use crate::value::Array;

/// The body that every mechanism has.
const GROUND: &str = "ground";

/// Names that a message lists.
const SHOWN: usize = 20;

/// An item of a section.
#[derive(Debug, Clone)]
struct Part<'p> {
    class: PartClass,
    name: &'p ast::Name,
    value: Option<&'p ast::Expr>,
    comment: &'p str,
    layer: usize,
    scope: Scope<'p>,
}

#[derive(Debug, Default)]
enum Stage {
    #[default]
    Waiting,
    Busy,
    /// Put together, with the names and units of the results once they have
    /// been asked for.
    Ready(Box<dyn Assembly>, Option<BTreeMap<String, Unit>>),
    Failed,
}

/// What the sections of a mechanism contain.
#[derive(Debug, Default)]
pub(super) struct Mechanism<'p> {
    parts: Vec<Part<'p>>,
    stage: Stage,
    /// Whether two items have one name, which was reported.
    repeated: bool,
}

impl Mechanism<'_> {
    /// The mechanism, once it is put together.
    pub fn assembly(&self) -> Option<&dyn Assembly> {
        match &self.stage {
            Stage::Ready(assembly, _) => Some(&**assembly),
            _ => None,
        }
    }

    fn names(&self, class: PartClass) -> Vec<&str> {
        let own = self.parts.iter().filter(|part| part.class == class);
        let ground = (class == PartClass::Bodies).then_some(GROUND);
        let mut names: Vec<&str> = ground.into_iter().collect();
        names.extend(own.map(|part| part.name.text.as_str()).filter(|name| *name != GROUND));
        names
    }
}

fn class_of(class: PartClass) -> ItemClass {
    match class {
        PartClass::Bodies => ItemClass::Body,
        PartClass::Joints => ItemClass::Joint,
        PartClass::Constraints => ItemClass::Constraint,
        PartClass::Contacts => ItemClass::Contact,
        PartClass::Ports => ItemClass::Port,
        PartClass::Sensors => ItemClass::Sensor,
    }
}

fn noun(class: ItemClass) -> &'static str {
    match class {
        ItemClass::Body => "body",
        ItemClass::Joint => "joint",
        ItemClass::Constraint => "constraint",
        ItemClass::Contact => "contact",
        ItemClass::Port => "port",
        ItemClass::Sensor => "sensor",
        ItemClass::Shape => "shape",
    }
}

/// Writes names for a message, perhaps not all.
fn listed(names: &[&str]) -> String {
    let mut shown: Vec<String> = names.iter().take(SHOWN).map(|name| format!("`{name}`")).collect();
    if names.len() > SHOWN {
        shown.push("...".to_owned());
    }
    shown.join(", ")
}

/// Which name was meant, and which there are.
fn known_names(name: &str, what: &str, names: &[&str]) -> String {
    let all = if names.is_empty() {
        format!("there are no {what}")
    } else {
        format!("the {what} are {}", listed(names))
    };
    match closest(name, names.iter().copied()) {
        Some(near) => format!("did you mean `{near}`? {all}"),
        None => all,
    }
}

impl<'p> Elaborator<'_, 'p> {
    /// Collects the items of a section.
    pub fn mechanism_section(&mut self, section: &'p ast::MechanismSection) {
        for member in &section.members {
            let name = match &member.target {
                Target::Name(name) => name,
                Target::Element(name, _) => {
                    let message = "the items of a mechanism have single names";
                    let error = self.error("invalid-name", name.span, message, "has an index");
                    self.report(error.help("write one item for each"));
                    self.failed = true;
                    continue;
                }
                Target::List(_) | Target::Other(_) => {
                    self.failed = true;
                    let message = "expected a name to declare";
                    self.fail("invalid-name", member.span, message, "is no name");
                    continue;
                }
            };
            self.check_free(section.class, name);
            let (layer, scope) = (self.layer, self.scope.clone());
            let part = Part {
                class: section.class,
                name,
                value: member.value.as_ref(),
                comment: member.comment.as_ref().map_or("", |own| &own.text),
                layer,
                scope,
            };
            if let Some(mechanism) = &mut self.mechanism {
                mechanism.parts.push(part);
            }
        }
    }

    /// Reports a second item with one name. A port has the name of its node.
    fn check_free(&mut self, class: PartClass, name: &'p ast::Name) {
        let port = |class: PartClass| class == PartClass::Ports;
        let Some(mechanism) = &mut self.mechanism else { return };
        let same = |part: &&Part| part.name.text == name.text && port(part.class) == port(class);
        let Some(first) = mechanism.parts.iter().find(same) else { return };
        mechanism.repeated = true;
        let source = &self.session.index.files[self.layers[first.layer]];
        let place = source.parse.origin(first.name.span);
        let message = format!("`{}` is declared twice", name.text);
        let error = self.error("duplicate-name", name.span, message, "declared again here");
        self.report(error.at(&place, "first declared here"));
        self.failed = true;
    }

    /// Puts the mechanism together, if the component is one.
    pub fn assemble_all(&mut self) {
        let Some(mechanism) = &self.mechanism else { return };
        if let Stage::Waiting = mechanism.stage {
            let result = self.assemble();
            self.note(result);
        }
    }

    fn assemble(&mut self) -> Outcome {
        self.set_stage(Stage::Busy);
        // What asks for a result has nothing to do with how it is found.
        let attention = self.session.reports.attend_base();
        let busy = std::mem::take(&mut self.busy);
        let idle = std::mem::replace(&mut self.idle, false);
        let ends = std::mem::take(&mut self.ends);
        let result = self.assembled();
        (self.busy, self.idle, self.ends) = (busy, idle, ends);
        self.session.reports.attend(attention);
        self.failed |= result.is_err();
        let (stage, result) = match result {
            Ok(assembly) => (Stage::Ready(assembly, None), Ok(())),
            Err(Reported) => (Stage::Failed, Err(Reported)),
        };
        self.set_stage(stage);
        result
    }

    fn set_stage(&mut self, stage: Stage) {
        if let Some(mechanism) = &mut self.mechanism {
            mechanism.stage = stage;
        }
    }

    fn assembled(&mut self) -> Outcome<Box<dyn Assembly>> {
        let file = self.layers.last().copied().ok_or(Reported)?;
        let source = &self.session.index.files[file];
        let span = source.ast.definition.as_ref().map_or(source.ast.span, |d| d.name().span);
        let origin = source.parse.origin(span);
        let Some(mechanics) = self.session.index.mechanics.clone() else {
            let error = Diagnostic::error("unsupported", "this program cannot build mechanisms");
            return Err(self.report(error.at(&origin, "is a mechanism")));
        };
        let parts = self.mechanism.as_ref().map_or_else(Vec::new, |own| own.parts.clone());
        let mut items = Vec::new();
        let mut failed = self.mechanism.as_ref().is_some_and(|own| own.repeated);
        for part in &parts {
            let item = self.within(part.layer, part.scope.clone(), |this| {
                this.check_name(part)?;
                this.item(&*mechanics, part)
            });
            match item {
                Ok(item) => items.push(item),
                Err(Reported) => failed = true,
            }
        }
        failed |= self.bind_nodes(&parts).is_err();
        if failed {
            return Err(Reported);
        }
        let description = Description { name: source.name.clone(), items, origin };
        let assembly = mechanics.assemble(&description).map_err(|errors| {
            for error in errors {
                self.report(error);
            }
            Reported
        })?;
        for warning in assembly.warnings() {
            self.report(warning);
        }
        Ok(assembly)
    }

    /// Checks that no parameter, variable or signal has the name of an item.
    fn check_name(&mut self, part: &Part<'p>) -> Outcome {
        let Some(id) = self.visible(&part.name.text) else { return Ok(()) };
        let entry = &self.entries[id];
        if entry.class == MemberClass::Nodes {
            return Ok(());
        }
        let source = &self.session.index.files[self.layers[entry.layer]];
        let place = source.parse.origin(entry.declarations[0].span);
        let message = format!("`{}` is declared twice", part.name.text);
        let error = self.error("duplicate-name", part.name.span, message, "declared again here");
        Err(self.report(error.at(&place, "first declared here")))
    }

    /// Finds the node of each port, and nodes that have none.
    fn bind_nodes(&mut self, parts: &[Part<'p>]) -> Outcome {
        let mut result = Ok(());
        let mut bound = BTreeSet::new();
        for part in parts.iter().filter(|part| part.class == PartClass::Ports) {
            let own = self.within(part.layer, None, |this| this.bind(part));
            match own {
                Ok(id) => {
                    bound.insert(id);
                }
                Err(Reported) => result = Err(Reported),
            }
        }
        if !self.branches.is_empty() {
            return result;
        }
        for id in 0..self.entries.len() {
            let entry = &self.entries[id];
            if entry.class == MemberClass::Nodes && !bound.contains(&id) {
                let (layer, span) = (entry.layer, entry.declarations[0].span);
                let text = format!("the node `{}` acts on nothing", entry.name);
                let mut warning = self.within(layer, None, |this| {
                    this.error("unused-node", span, text, "has no item in `ports`")
                });
                warning.severity = Severity::Warning;
                let help = format!("write `{} = joint(...)` in `ports`", self.entries[id].name);
                self.report(warning.help(help));
            }
        }
        result
    }

    fn bind(&mut self, part: &Part<'p>) -> Outcome<usize> {
        let name = part.name;
        let id = self.visible(&name.text);
        let Some(id) = id.filter(|id| self.entries[*id].class == MemberClass::Nodes) else {
            let nodes = self.entries.iter().filter(|entry| entry.class == MemberClass::Nodes);
            let names: Vec<&str> = nodes.map(|entry| entry.name).collect();
            let help = known_names(&name.text, "nodes", &names);
            let message = format!("there is no node `{}` for this port", name.text);
            let error = self.error("unknown-name", name.span, message, "is no node");
            return Err(self.report(error.help(format!("declare it in `nodes`; {help}"))));
        };
        let binding = self.entry(id)?;
        let single = match &binding {
            Binding::Node(node) => node.single().map(|(at, domain)| (at, domain.id)),
            _ => None,
        };
        let Some(single) = single else {
            let message = "a port acts on a single node";
            return Err(self.fail("type-mismatch", name.span, message, "is an array or bundle"));
        };
        self.plan.ports.insert(name.text.clone(), single);
        Ok(id)
    }

    fn item(&mut self, mechanics: &dyn Mechanics, part: &Part<'p>) -> Outcome<rustscape_ir::Item> {
        let class = class_of(part.class);
        let name = part.name;
        let Some(value) = part.value else {
            let message = format!("`{}` needs a kind, as in `{0} = ...`", name.text);
            return Err(self.fail("no-value", name.span, message, "is declared without one"));
        };
        let mut item = self.worded(mechanics, class, value)?;
        item.name.clone_from(&name.text);
        part.comment.clone_into(&mut item.comment);
        item.origin = self.origin(name.span);
        Ok(item)
    }

    /// Reads `kind(argument, name = value, ...)`.
    fn worded(
        &mut self,
        mechanics: &dyn Mechanics,
        class: ItemClass,
        value: &'p ast::Expr,
    ) -> Outcome<rustscape_ir::Item> {
        let none: &[Argument] = &[];
        let (callee, arguments) = match &value.kind {
            Kind::Call(callee, arguments) => (&**callee, arguments.as_slice()),
            _ => (value, none),
        };
        let words = || mechanics.words().iter().filter(|word| word.class == class);
        let what = noun(class);
        let Kind::Name(kind) = &callee.kind else {
            let names: Vec<&str> = words().map(|word| word.name.as_str()).collect();
            let message = format!("expected a kind of {what}, as in `{}(...)`", names[0]);
            let error = self.error("type-mismatch", callee.span, message, "is something else");
            return Err(self.report(error.help(format!("the kinds are {}", listed(&names)))));
        };
        let Some(word) = words().find(|word| word.name == *kind) else {
            let names: Vec<&str> = words().map(|word| word.name.as_str()).collect();
            let message = format!("there is no kind of {what} `{kind}`");
            let error = self.error("unknown-name", callee.span, message, "is not known");
            return Err(self.report(error.help(known_names(kind, "kinds", &names))));
        };
        let settings = self.item_settings(mechanics, word, arguments, callee.span)?;
        let origin = self.origin(value.span);
        let (name, comment) = (String::new(), String::new());
        Ok(rustscape_ir::Item { class, kind: kind.clone(), name, settings, comment, origin })
    }

    fn item_settings(
        &mut self,
        mechanics: &dyn Mechanics,
        word: &Word,
        arguments: &'p [Argument],
        span: Span,
    ) -> Outcome<BTreeMap<String, (Given, rustscape_ir::Origin)>> {
        let mut found = BTreeMap::new();
        let mut places: BTreeMap<&str, Span> = BTreeMap::new();
        let mut result = Ok(());
        for (position, argument) in arguments.iter().enumerate() {
            let Ok(setting) = self.named_setting(word, position, argument) else {
                result = Err(Reported);
                continue;
            };
            if let Some(first) = places.insert(&setting.name, argument.span) {
                let message = format!("`{}` is given twice", setting.name);
                let error =
                    self.error("duplicate-name", argument.span, message, "given again here");
                self.report(error.at(&self.origin(first), "first given here"));
                result = Err(Reported);
                continue;
            }
            match self.given_setting(mechanics, setting, &argument.value) {
                Ok(given) => {
                    let origin = self.origin(argument.value.span);
                    found.insert(setting.name.clone(), (given, origin));
                }
                Err(Reported) => result = Err(Reported),
            }
        }
        let missing = |own: &&Setting| own.needed && !places.contains_key(own.name.as_str());
        let missing: Vec<&str> =
            word.settings.iter().filter(missing).map(|own| own.name.as_str()).collect();
        if !missing.is_empty() && result.is_ok() {
            let message = format!("`{}` needs {}", word.name, listed(&missing));
            let error = self.error("argument-count", span, message, "is not complete");
            return Err(self.report(error.help(format!("write `{}`", usage(word)))));
        }
        result.map(|()| found)
    }

    /// The setting that an argument is for.
    fn named_setting<'w>(
        &mut self,
        word: &'w Word,
        position: usize,
        argument: &'p Argument,
    ) -> Outcome<&'w Setting> {
        let Some(path) = &argument.name else {
            return word.settings.get(position).ok_or_else(|| {
                let message = format!("`{}` has only {} settings", word.name, word.settings.len());
                self.fail("argument-count", argument.span, message, "is too much")
            });
        };
        let name = path.text();
        word.settings.iter().find(|own| own.name == name).ok_or_else(|| {
            let names: Vec<&str> = word.settings.iter().map(|own| own.name.as_str()).collect();
            let message = format!("`{}` has no setting `{name}`", word.name);
            let error = self.error("unknown-name", path.span, message, "is not known");
            self.report(error.help(known_names(&name, "settings", &names)))
        })
    }

    fn given_setting(
        &mut self,
        mechanics: &dyn Mechanics,
        setting: &Setting,
        value: &'p ast::Expr,
    ) -> Outcome<Given> {
        match &setting.wants {
            Wants::Body => {
                self.part_name(value, PartClass::Bodies).map(|own| Given::Names(vec![own]))
            }
            Wants::Joint => {
                self.part_name(value, PartClass::Joints).map(|own| Given::Names(vec![own]))
            }
            Wants::Bodies => self.part_names(value, PartClass::Bodies),
            Wants::Joints => self.part_names(value, PartClass::Joints),
            Wants::Numbers(units, count) => self.numbers(setting, value, units, *count),
            Wants::Truth => {
                let term = self.expr(value)?;
                let known = self.known(&term, value.span)?;
                let origin = self.origin(value.span);
                let truth = self.evaluator.condition(&known);
                let truth =
                    truth.map_err(|problem| self.problem(problem, value.span, &[origin]))?;
                Ok(Given::Truth(truth))
            }
            Wants::Motion(unit) => self.motion(setting, value, unit),
            Wants::Shape => {
                let item = self.worded(mechanics, ItemClass::Shape, value)?;
                Ok(Given::Shape(Box::new(item)))
            }
            Wants::File => {
                let term = self.expr(value)?;
                let known = self.known(&term, value.span)?;
                known.as_text().map(Given::File).ok_or_else(|| {
                    let message = format!("`{}` must be the path of a file", setting.name);
                    let label = format!("is {}", known.describe());
                    let error = self.error("type-mismatch", value.span, message, label);
                    self.report(error.help("write it in quotes, as in `'part.stl'`"))
                })
            }
        }
    }

    /// The name of a body or joint, which must exist.
    fn part_name(&mut self, value: &'p ast::Expr, class: PartClass) -> Outcome<String> {
        let (one, all) = match class {
            PartClass::Bodies => ("body", "bodies"),
            _ => ("joint", "joints"),
        };
        let mechanism = self.mechanism.as_ref().ok_or(Reported)?;
        let names = mechanism.names(class);
        let Kind::Name(name) = &value.kind else {
            let help = format!("the {all} are {}", listed(&names));
            let message = format!("expected the name of a {one}");
            let error = self.error("type-mismatch", value.span, message, "is something else");
            return Err(self.report(error.help(help)));
        };
        if names.contains(&name.as_str()) {
            return Ok(name.clone());
        }
        let help = known_names(name, all, &names);
        let message = format!("there is no {one} `{name}`");
        let error = self.error("unknown-name", value.span, message, format!("is no {one}"));
        Err(self.report(error.help(help)))
    }

    fn part_names(&mut self, value: &'p ast::Expr, class: PartClass) -> Outcome<Given> {
        let Kind::Matrix(rows) = &value.kind else {
            return self.part_name(value, class).map(|own| Given::Names(vec![own]));
        };
        let names: Vec<Outcome<String>> =
            rows.iter().flatten().map(|item| self.part_name(item, class)).collect();
        names.into_iter().collect::<Outcome<_>>().map(Given::Names)
    }

    fn numbers(
        &mut self,
        setting: &Setting,
        value: &'p ast::Expr,
        units: &[&str],
        count: Count,
    ) -> Outcome<Given> {
        let term = self.expr(value)?;
        let known = self.known(&term, value.span)?;
        let label = format!("is {}", known.describe());
        let Some(found) = known.to_quantity() else {
            let message = format!("`{}` must be a number", setting.name);
            return Err(self.fail("type-mismatch", value.span, message, label));
        };
        let unit = found.measure.unit().clone();
        self.check_unit(setting, value.span, &unit, units)?;
        let (rows, columns) = match found.values.dims() {
            [rows, columns] => (*rows, *columns),
            _ => (0, 0),
        };
        let (fits, wanted) = match count {
            Count::One => (rows * columns == 1, "a single number".to_owned()),
            Count::Exactly(n) => {
                (rows * columns == n && rows.min(columns) == 1, format!("{n} numbers in a row"))
            }
            Count::Any => (rows.min(columns) == 1, "numbers in a row".to_owned()),
            Count::Rows(n) => (columns == n && rows > 0, format!("rows of {n} numbers")),
        };
        if !fits {
            let message = format!("`{}` must be {wanted}", setting.name);
            return Err(self.fail("size-mismatch", value.span, message, label));
        }
        let si = found.to_si();
        let items = si.items();
        let ordered = (0..rows).flat_map(|row| (0..columns).map(move |k| items[k * rows + row]));
        Ok(Given::Numbers(ordered.collect(), unit))
    }

    fn check_unit(
        &mut self,
        setting: &Setting,
        span: Span,
        unit: &Unit,
        units: &[&str],
    ) -> Outcome {
        let fits = |own: &&&str| {
            super::units().parse(own).is_ok_and(|wanted| wanted.is_commensurate(unit))
        };
        if let Some(own) = units.iter().find(|own| fits(own)) {
            if super::units().parse(own).is_ok_and(|wanted| wanted.mixes_cycles_and_angle(unit)) {
                let message =
                    format!("`{unit}` and `{own}` differ by a factor of 2*pi that is not applied");
                let warning = Diagnostic::warning("suspicious-value", message)
                    .at(&self.origin(span), format!("has unit {unit}"))
                    .help("multiply the frequency by 2*pi to get an angular velocity");
                self.report(warning);
            }
            return Ok(());
        }
        let message = format!("`{}` must have the unit {}", setting.name, listed(units));
        let error = self.error("unit-mismatch", span, message, format!("has unit {unit}"));
        Err(self.report(if unit.dimension().is_none() {
            error.help(format!("give the number a unit, as in `{{1, '{}'}}`", units[0]))
        } else {
            error
        }))
    }

    /// A value that may change, and the same as it is now.
    fn motion(&mut self, setting: &Setting, value: &'p ast::Expr, unit: &str) -> Outcome<Given> {
        let term = self.expr(value)?;
        let run = self.run(&term, value.span)?;
        let (items, own) = Run::clone(&run).into_numbers(&self.origin(value.span));
        let [item] = items.items() else {
            let message = format!("`{}` must be a single value", setting.name);
            let label = format!("is {}", term.describe());
            return Err(self.fail("size-mismatch", value.span, message, label));
        };
        self.check_unit(setting, value.span, &own, &[unit])?;
        let used = std::cell::RefCell::new(BTreeSet::new());
        let now = Expr::rename(std::slice::from_ref(item), |atom| {
            let ExprKind::Parameter(id) = atom.kind() else { return atom.clone() };
            let Some(parameter) = self.plan.parameters.get(id.index()) else { return atom.clone() };
            used.borrow_mut().insert(parameter.member);
            self.parameter_now(parameter.member, atom).unwrap_or_else(|| atom.clone())
        });
        // Loops are closed for the start, which must stay as it is then.
        let closed = self
            .mechanism
            .as_ref()
            .is_some_and(|own| own.parts.iter().any(|part| part.class == PartClass::Constraints));
        if closed {
            self.settle(&used.into_inner());
        }
        let now = now.into_iter().next().ok_or(Reported)?;
        Ok(Given::Motion(item.clone(), now))
    }

    /// The value of one element of a parameter, if it is known.
    fn parameter_now(&self, member: usize, atom: &Expr) -> Option<Expr> {
        let State::Ready(Binding::Value(term)) = &self.entries[member].state else { return None };
        let run = term.run.as_ref()?;
        let same = |own: &Expr| match (own.kind(), atom.kind()) {
            (ExprKind::Parameter(a), ExprKind::Parameter(b)) => a == b,
            _ => false,
        };
        let position = run.items.items().iter().position(same)?;
        let known = term.known.as_ref()?.to_quantity()?;
        let value = known.to_si().items().get(position).copied()?;
        Some(quantity(value, known.measure.unit(), atom.origin()))
    }

    /// A result of the mechanism such as `elbow.q`, if a point stands for one.
    pub fn mechanism_result(
        &mut self,
        object: &'p ast::Expr,
        name: &'p ast::Name,
    ) -> Outcome<Option<Term>> {
        let (Some(mechanism), Kind::Name(head)) = (&self.mechanism, &object.kind) else {
            return Ok(None);
        };
        if !self.calls.is_empty() || self.is_defined_inside(head) {
            return Ok(None);
        }
        let inner = |own: &str| head.strip_prefix(own).is_some_and(|rest| rest.starts_with('_'));
        let own = mechanism.parts.iter().any(|part| part.name.text == *head);
        if !own && !mechanism.parts.iter().any(|part| inner(&part.name.text)) {
            return Ok(None);
        }
        let member = self.visible(head);
        if let Some(id) = member {
            // The variables of a node come first; for a joint, both are equal.
            let Binding::Node(node) = self.entry(id)? else { return Ok(None) };
            let has = |node: &super::scope::NodeValue| {
                node.single().is_some_and(|(_, domain)| {
                    matches!(domain.members.get(&name.text), Some(DomainMember::Value(..)))
                })
            };
            if has(&node) {
                return Ok(None);
            }
        }
        self.look_at_results(object.span)?;
        let full = format!("{head}.{}", name.text);
        let Some(Mechanism { stage: Stage::Ready(_, Some(results)), .. }) = &self.mechanism else {
            return Err(Reported);
        };
        let Some(unit) = results.get(&full).cloned() else {
            if !own || member.is_some() {
                return Ok(None);
            }
            let first = format!("{head}.");
            let names: Vec<&str> =
                results.keys().filter_map(|own| own.strip_prefix(&first)).collect();
            let help = known_names(&name.text, "results", &names);
            let message = format!("`{head}` has no result `{}`", name.text);
            let error = self.error("unknown-name", name.span, message, "is not known");
            return Err(self.report(error.help(help)));
        };
        let origin = self.origin(object.span);
        let known = self.plan.results.get(&full);
        let item = known.map(|item| Expr::new(item.kind().clone(), origin.clone()));
        let item = item.unwrap_or_else(|| {
            let item = self.plan.variable(Variable {
                name: full.clone(),
                unit: unit.clone(),
                class: VariableClass::Continuous,
                initial: None,
                nominal: None,
                bounds: None,
                origin,
            });
            self.plan.results.insert(full, item.clone());
            item
        });
        let run = Run { items: Array::scalar(item), unit: Some(unit) };
        Ok(Some(Term::running(run, Varies::Always)))
    }

    /// Makes sure that the names of the results are known.
    fn look_at_results(&mut self, span: Span) -> Outcome {
        let stage = self.mechanism.as_ref().map(|own| &own.stage);
        match stage {
            Some(Stage::Waiting) => self.assemble()?,
            Some(Stage::Busy) => {
                let message = "a motion that is given cannot depend on the mechanism itself";
                return Err(self.fail("cyclic-value", span, message, "belongs to the mechanism"));
            }
            Some(Stage::Failed) | None => return Err(Reported),
            Some(Stage::Ready(..)) => {}
        }
        if let Some(Mechanism { stage: Stage::Ready(assembly, results), .. }) = &mut self.mechanism
            && results.is_none()
        {
            *results = Some(assembly.results().into_iter().collect());
        }
        Ok(())
    }
}

/// How a word is written, with what it needs.
fn usage(word: &Word) -> String {
    let needed = word.settings.iter().filter(|own| own.needed);
    let needed: Vec<String> = needed
        .map(|own| match own.wants {
            Wants::Body | Wants::Joint => own.name.clone(),
            _ => format!("{} = ...", own.name),
        })
        .collect();
    format!("{}({})", word.name, needed.join(", "))
}
