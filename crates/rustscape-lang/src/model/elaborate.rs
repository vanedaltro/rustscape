//! Turns definitions into components and domains of the equation model.
//!
//! Work happens in three steps. First all sections are collected, base
//! components first; conditions and loops around sections are decided by the
//! values of parameters. Then every member is evaluated, each when it is first
//! needed. Last come branches, equations and connections, which use members
//! but declare none.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use rustscape_ir::{
    ComponentId, Diagnostic, Expr, ForeignParameter, ForeignPort, Origin, Severity,
};
use rustscape_units::Unit;

use super::attributes::{self, Access, Attributes, External, Place};
use super::changes::Change;
use super::connect::{SignalName, Wires};
use super::events::Writers;
use super::faults::{Active, Label};
use super::functions::Item;
use super::index::{SourceFile, Target};
use super::mechanism::Mechanism;
use super::parts::PartArray;
use super::plan::Plan;
use super::propagation::Block;
use super::report::{Attention, Outcome, Reported};
use super::scope::{Binding, Compiled, CompiledDomain, Frame, Member, Scope, Slot};
use super::session::{Given, Kind, Session};
use super::setup;
use super::term::{Needs, Term};
use crate::spelling::closest;
use crate::syntax::Span;
use crate::syntax::ast::{
    self, Argument, Branch, Conditional, Connect, Definition, ForSection, MemberClass, ModeChart,
    Section, Statement, When,
};
use crate::value::{Evaluator, Problem, Value};

/// Steps that may be nested. The stack is made large enough for them.
pub(super) const DEPTH_LIMIT: u32 = 2000;

/// Rounds of all loops of one component.
const ROUND_LIMIT: usize = 1_000_000;

/// A declared member.
#[derive(Debug)]
pub(super) struct Entry<'p> {
    pub name: &'p str,
    pub class: MemberClass,
    /// Which definition of the inheritance chain declares it.
    pub layer: usize,
    pub attributes: Attributes,
    /// What users may do, if an annotation says so.
    pub external: Option<External>,
    /// Several declarations if a loop declares the elements of an array.
    pub declarations: Vec<Declaration<'p>>,
    pub state: State,
}

#[derive(Debug, Clone)]
pub(super) struct Declaration<'p> {
    pub member: &'p ast::Member,
    pub span: Span,
    pub scope: Scope<'p>,
    /// The index in `name(index) = value`.
    pub index: Option<&'p [Argument]>,
    /// The position and number of results in `[a, b] = value`.
    pub output: Option<(usize, usize)>,
    /// What the elements of `repmat(definition, ...)` are.
    pub element: Option<&'p ast::Expr>,
}

#[derive(Debug, Clone)]
pub(super) enum State {
    Waiting,
    Busy,
    Ready(Binding),
    Failed,
}

/// Something that stands in a certain file and loop.
#[derive(Debug, Clone)]
pub(super) struct Placed<'p, T> {
    pub item: &'p T,
    pub layer: usize,
    pub scope: Scope<'p>,
}

/// Compiles one definition.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)] // They do not depend on each other.
pub(super) struct Elaborator<'s, 'p> {
    pub session: &'s mut Session<'p>,
    pub evaluator: Evaluator<'static>,
    pub given: &'s Given,
    /// The files of the inheritance chain, base first.
    pub layers: Vec<usize>,
    /// The layer whose text is being evaluated.
    pub layer: usize,
    pub scope: Scope<'p>,
    pub entries: Vec<Entry<'p>>,
    pub names: HashMap<&'p str, Vec<usize>>,
    /// Members being evaluated, outermost first.
    pub busy: Vec<usize>,
    /// Parameters whose values decided something for good.
    pub settled: BTreeSet<usize>,
    /// Sizes of the arrays around an index, for `end`.
    pub ends: Vec<(Vec<usize>, usize, usize)>,
    pub plan: Plan,
    pub wires: Wires<'p>,
    /// Arrays of components that are being evaluated, by name.
    pub arrays: HashMap<&'p str, PartArray<'p>>,
    pub branches: Vec<Placed<'p, Branch>>,
    pub equations: Vec<(Placed<'p, Statement>, bool)>,
    pub connections: Vec<Placed<'p, Connect>>,
    pub clauses: Vec<Placed<'p, When>>,
    pub charts: Vec<Placed<'p, ModeChart>>,
    /// The variables with the active modes of charts, and where these are.
    pub modes: BTreeMap<&'p str, (Expr, Origin)>,
    pub annotations: Vec<Placed<'p, ast::Annotation>>,
    /// Whether a domain is being compiled.
    pub in_domain: bool,
    /// Whether an expression is evaluated only for its type or its mistakes,
    /// so that it must add nothing to the plan.
    pub idle: bool,
    /// How many members were being looked at when an equation was read to find
    /// the unit of an output. That equation may contain `time`.
    pub reading: Option<usize>,
    pub failed: bool,
    /// User functions around the current text, with the places of the calls.
    pub calls: Vec<(Item, Origin)>,
    /// Whether members are missing because a condition or a range is wrong.
    pub incomplete: bool,
    /// Whether the outermost of `calls` is only a check, without a call.
    pub unasked: bool,
    /// How many calls there were.
    pub inlined: usize,
    /// Names given to variables that no member stands for.
    pub generated: usize,
    /// Which clause or chart assigns each event variable.
    pub writers: Writers,
    /// Event variables that hold members of an enumeration, with its name.
    pub enumerated: HashMap<usize, Arc<str>>,
    /// What components of the chain say about members of their bases.
    pub changes: Vec<Change<'p>>,
    /// The names of values for members of parts that found their part.
    pub reached: BTreeSet<String>,
    /// Sizes and units of open inputs of parts that lie in loops.
    pub loops: HashMap<SignalName, Kind>,
    /// Parts with open inputs, once they have been looked for.
    pub blocks: Option<Rc<Vec<Block<'p>>>>,
    /// Positions of blocks whose outputs are being looked at.
    pub visited: Vec<usize>,
    /// The bodies, joints and so on, if it is a mechanism.
    pub mechanism: Option<Mechanism<'p>>,
    /// The faults that the component states.
    pub faults: Vec<Placed<'p, ast::Fault>>,
    /// Statements with names, which faults can replace.
    pub labels: Vec<Label<'p>>,
    /// The faults that are chosen.
    pub active: Vec<Active<'p>>,
    /// The one whose text is being evaluated.
    pub fault: Option<usize>,
    rounds: usize,
}

/// Finds the sizes and units of the outputs of a component without compiling
/// it, as far as they follow from what is given.
pub(super) fn outputs(
    session: &mut Session<'_>,
    file: usize,
    given: &Given,
) -> BTreeMap<String, Kind> {
    let mut found = BTreeMap::new();
    let mut elaborator = Elaborator::new(session, given, false);
    if elaborator.collect(file).is_err() {
        return found;
    }
    for id in 0..elaborator.entries.len() {
        if elaborator.entries[id].class == MemberClass::Outputs
            && let Ok(Binding::Value(term)) = elaborator.entry(id)
        {
            let unit = term.run.as_ref().and_then(|run| run.unit.clone());
            let kind = (term.dims().to_vec(), unit.unwrap_or_else(Unit::one));
            found.insert(elaborator.entries[id].name.to_owned(), kind);
        }
    }
    found
}

/// The nodes and parameters of a component as other languages see them.
pub(super) fn outside(
    session: &mut Session<'_>,
    file: usize,
) -> Outcome<(Vec<ForeignPort>, Vec<ForeignParameter>)> {
    let given = Given::default();
    let mut elaborator = Elaborator::new(session, &given, false);
    elaborator.collect(file)?;
    elaborator.outside()
}

/// Compiles a component. Also returns the parameters that were consulted.
pub(super) fn component(
    session: &mut Session<'_>,
    file: usize,
    given: &Given,
) -> (Vec<String>, Outcome<Rc<Compiled>>) {
    let before = session.reports.count();
    let mut elaborator = Elaborator::new(session, given, false);
    let result = elaborator.component(file);
    if result.is_err() {
        elaborator.explain_failure(before);
    }
    let settled = elaborator.settled.iter();
    let mut consulted: Vec<String> =
        settled.map(|id| elaborator.entries[*id].name.to_owned()).collect();
    consulted.sort_unstable();
    consulted.dedup();
    (consulted, result)
}

/// The members of a component with what is known about each, as far as its
/// mistakes permit.
pub(super) fn members(session: &mut Session<'_>, file: usize) -> Vec<(String, Binding)> {
    let given = Given::default();
    let mut elaborator = Elaborator::new(session, &given, false);
    let _ = elaborator.component(file);
    let mut found = Vec::new();
    for id in 0..elaborator.entries.len() {
        if let Ok(binding) = elaborator.entry(id) {
            found.push((elaborator.entries[id].name.to_owned(), binding));
        }
    }
    found
}

/// Compiles a domain.
pub(super) fn domain(session: &mut Session<'_>, file: usize) -> Outcome<Rc<CompiledDomain>> {
    let given = Given::default();
    Elaborator::new(session, &given, true).domain(file)
}

/// The value of the only parameter of the only file, whose text must be
/// exactly at `range`.
pub(super) fn constant(session: &mut Session<'_>, range: std::ops::Range<usize>) -> Outcome<Value> {
    let (source, definition) = session.definition(0)?;
    let Definition::Component(component) = definition else { return Err(Reported) };
    let [Section::Members(section)] = component.sections.as_slice() else { return Err(Reported) };
    let [ast::Member { value: Some(value), .. }] = section.members.as_slice() else {
        return Err(Reported);
    };
    // Something after the value, such as a comment, would hide the rest.
    let (written, whole) = (source.parse.text(value.span).len(), range.len());
    if written > whole {
        return Err(Reported);
    }
    let given = Given::default();
    let mut elaborator = Elaborator::new(session, &given, false);
    elaborator.layers = vec![0];
    let term = elaborator.expr(value)?;
    elaborator.known(&term, value.span)
}

impl<'s, 'p> Elaborator<'s, 'p> {
    pub fn new(session: &'s mut Session<'p>, given: &'s Given, in_domain: bool) -> Self {
        Self {
            session,
            evaluator: Evaluator::new(super::units()),
            given,
            layers: Vec::new(),
            layer: 0,
            scope: None,
            entries: Vec::new(),
            names: HashMap::new(),
            busy: Vec::new(),
            settled: BTreeSet::new(),
            ends: Vec::new(),
            plan: Plan::default(),
            wires: Wires::default(),
            arrays: HashMap::new(),
            branches: Vec::new(),
            equations: Vec::new(),
            connections: Vec::new(),
            clauses: Vec::new(),
            charts: Vec::new(),
            modes: BTreeMap::new(),
            annotations: Vec::new(),
            in_domain,
            idle: false,
            reading: None,
            failed: false,
            calls: Vec::new(),
            incomplete: false,
            unasked: false,
            inlined: 0,
            generated: 0,
            writers: Writers::new(),
            enumerated: HashMap::new(),
            changes: Vec::new(),
            reached: BTreeSet::new(),
            loops: HashMap::new(),
            blocks: None,
            visited: Vec::new(),
            mechanism: None,
            faults: Vec::new(),
            labels: Vec::new(),
            active: Vec::new(),
            fault: None,
            rounds: 0,
        }
    }

    /// The file whose text is being evaluated.
    pub fn file(&self) -> &'p SourceFile {
        &self.session.index.files[self.file_index()]
    }

    pub fn file_index(&self) -> usize {
        self.calls.last().map_or_else(|| self.layers[self.layer], |(item, _)| item.file)
    }

    pub fn origin(&self, span: Span) -> Origin {
        self.file().parse.origin(span)
    }

    /// An error at a place in the current file. It still has to be reported.
    pub fn error(
        &self,
        code: &'static str,
        span: Span,
        message: impl Into<String>,
        label: impl Into<String>,
    ) -> Diagnostic {
        self.file().error(code, span, message, label)
    }

    pub fn report(&mut self, diagnostic: Diagnostic) -> Reported {
        if self.calls.is_empty() {
            return self.session.report(diagnostic);
        }
        // A mistake in a function is the same whoever calls it.
        let key = diagnostic.to_string();
        let diagnostic = self.with_calls(self.session.index.with_line(diagnostic));
        self.session.reports.push_as(key, diagnostic);
        Reported
    }

    /// Reports an error at a place in the current file.
    pub fn fail(
        &mut self,
        code: &'static str,
        span: Span,
        message: impl Into<String>,
        label: impl Into<String>,
    ) -> Reported {
        let error = self.error(code, span, message, label);
        self.report(error)
    }

    /// Reports what is wrong with an operation.
    pub fn problem(&mut self, problem: Problem, whole: Span, operands: &[Origin]) -> Reported {
        let diagnostic = problem.locate(&self.origin(whole), operands);
        self.report(diagnostic)
    }

    /// Reports the warnings of the last operation.
    pub fn warnings(&mut self, whole: Span, operands: &[Origin]) {
        for warning in self.evaluator.take_warnings() {
            self.problem(warning, whole, operands);
        }
    }

    /// Notes that a part failed, so that the whole has no result.
    pub fn note<T>(&mut self, result: Outcome<T>) -> Option<T> {
        self.failed |= result.is_err();
        result.ok()
    }

    /// Fixes parameters: from now on their values cannot be changed without
    /// compiling again.
    pub fn settle(&mut self, needs: &BTreeSet<usize>) {
        self.settled.extend(needs);
    }

    /// The value of a term that must be known now.
    pub fn known(&mut self, term: &Term, span: Span) -> Outcome<Value> {
        self.settle(&term.needs.clone());
        if let Some(known) = &term.known {
            return Ok(known.clone());
        }
        let mut error = self.error(
            "not-fixed",
            span,
            "this value must be known before the run",
            format!("is {}", term.describe()),
        );
        for need in term.needs.iter() {
            if let Some(given) = self.given.parameters.get(self.entries[*need].name) {
                error = error.at(&given.origin, "depends on this value");
            }
        }
        Err(self.report(error))
    }

    /// Runs `step` in the file and scope that something was written in.
    pub fn within<T>(
        &mut self,
        layer: usize,
        scope: Scope<'p>,
        step: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let outer =
            (std::mem::replace(&mut self.layer, layer), std::mem::replace(&mut self.scope, scope));
        let result = step(self);
        (self.layer, self.scope) = outer;
        result
    }

    /// Runs `step`, which may call itself, unless that has gone on for too
    /// long.
    pub fn nested<T>(
        &mut self,
        span: Span,
        step: impl FnOnce(&mut Self) -> Outcome<T>,
    ) -> Outcome<T> {
        if self.session.depth >= DEPTH_LIMIT {
            if self.session.reports.attention() == Attention::Nothing {
                return Err(Reported);
            }
            // The same chain would come up again from every link of it.
            if std::mem::replace(&mut self.session.exhausted, true) {
                return Err(Reported);
            }
            return Err(self.fail(
                "too-complex",
                span,
                "these definitions depend on each other through too many steps",
                "is needed here",
            ));
        }
        self.session.depth += 1;
        let result = step(self);
        self.session.depth -= 1;
        result
    }

    /// Runs `step` for something that will never be used: like
    /// [`Elaborator::unused`], and nothing is added to the plan.
    pub fn dropped<T>(&mut self, step: impl FnOnce(&mut Self) -> Outcome<T>) -> Outcome<T> {
        let before = std::mem::replace(&mut self.idle, true);
        let result = self.unused(step);
        self.idle = before;
        result
    }

    /// Runs `step` for something that is not used with the current parameter
    /// values: of its mistakes, only wrong names are reported.
    pub fn unused<T>(&mut self, step: impl FnOnce(&mut Self) -> Outcome<T>) -> Outcome<T> {
        let before = match self.session.reports.attention() {
            Attention::Full => self.session.reports.attend(Attention::Names),
            other => other,
        };
        let result = step(self);
        self.session.reports.attend(before);
        result
    }

    /// Collects the sections of a component and of those that it extends.
    fn collect(&mut self, file: usize) -> Outcome {
        let layers = self.chain(file)?;
        self.layers = layers;
        let mut later = Vec::new();
        for layer in 0..self.layers.len() {
            self.layer = layer;
            let (_, definition) = self.session.definition(self.layers[layer])?;
            let Definition::Component(component) = definition else { return Err(Reported) };
            if component.mechanism && self.mechanism.is_none() {
                self.mechanism = Some(Mechanism::default());
            }
            let read = self.read_attributes(&component.attributes, Place::Component);
            self.plan.blocks |= read.blocks;
            if let Some(base) = &component.base {
                self.collect_changes(base);
            }
            // Members that always exist come first, so that conditions and
            // loops can use them wherever they stand.
            for section in &component.sections {
                match section {
                    Section::If(_) | Section::For(_) => later.push((layer, section)),
                    section => self.section(section),
                }
            }
        }
        for (layer, section) in later {
            self.layer = layer;
            self.section(section);
        }
        Ok(())
    }

    fn component(&mut self, file: usize) -> Outcome<Rc<Compiled>> {
        self.collect(file)?;
        for Placed { item, layer, scope } in std::mem::take(&mut self.annotations) {
            let result = self.within(layer, scope, |this| this.annotation(item));
            self.note(result);
        }
        self.declare_charts();
        self.declare_faults();
        self.check_changes();
        self.check_given();
        self.find_loops();
        for id in 0..self.entries.len() {
            let result = self.entry(id);
            self.note(result);
        }
        self.check_reached();
        self.check_fault_parts();
        self.assemble_all();
        self.state_energies();
        self.relations();
        self.finish(file)
    }

    /// The files from the base of a component to itself.
    fn chain(&mut self, file: usize) -> Outcome<Vec<usize>> {
        let mut layers = vec![file];
        let mut file = file;
        loop {
            let (source, definition) = self.session.definition(file)?;
            let Definition::Component(component) = definition else { return Err(Reported) };
            let Some(base) = &component.base else { break };
            let found = self.session.index.resolve(file, &base.path);
            let found = found.map_err(|error| self.report(error))?;
            let whole = found.used == base.path.names.len();
            let next = match found.target {
                Target::File(next) if whole => next,
                _ => {
                    let message = "only a component can be extended";
                    let label = format!("`{}` is no component", base.path.text());
                    let error = source.error("type-mismatch", base.path.span, message, label);
                    return Err(self.report(error));
                }
            };
            if let Some(position) = layers.iter().position(|other| *other == next) {
                let names: Vec<&str> = layers[position..]
                    .iter()
                    .chain([&next])
                    .map(|file| self.session.index.files[*file].name.as_str())
                    .collect();
                let message = format!("a component extends itself: `{}`", names.join("` -> `"));
                let label = "leads back to the start";
                let error = source.error("cyclic-inheritance", base.path.span, message, label);
                return Err(self.report(error));
            }
            let (_, definition) = self.session.definition(next)?;
            let outer = self.session.index.files[next].outer.is_some();
            if outer || !matches!(definition, Definition::Component(_)) {
                let label = if outer {
                    "is written in another language".to_owned()
                } else {
                    format!("is {}", super::index::kind(definition))
                };
                let message = "only a component can be extended";
                let error = source.error("type-mismatch", base.path.span, message, label);
                return Err(self.report(error));
            }
            layers.push(next);
            file = next;
        }
        layers.reverse();
        Ok(layers)
    }

    pub fn read_attributes(&mut self, list: &[ast::Attribute], place: Place) -> Attributes {
        let mut found = Vec::new();
        let result = attributes::read(self.file(), list, place, &mut found);
        self.failed |= found.iter().any(|found| found.severity == Severity::Error);
        for found in found {
            self.report(found);
        }
        result
    }

    /// Collects what a section contains.
    pub fn section(&mut self, section: &'p Section) {
        let (layer, scope) = (self.layer, self.scope.clone());
        match section {
            Section::Members(section) => self.members(section),
            Section::Mechanism(section) => self.mechanism_section(section),
            Section::Branches(block) => {
                self.read_attributes(&block.attributes, Place::Other);
                let placed = |item| Placed { item, layer, scope: scope.clone() };
                self.branches.extend(block.items.iter().map(placed));
            }
            Section::Connections(block) => {
                self.read_attributes(&block.attributes, Place::Other);
                let placed = |item| Placed { item, layer, scope: scope.clone() };
                self.connections.extend(block.items.iter().map(placed));
            }
            Section::Equations(block) => {
                let initial = self.read_attributes(&block.attributes, Place::Equations).initial;
                for item in &block.items {
                    let item = match item {
                        Statement::Named(named) => {
                            self.label(&named.name, initial);
                            &named.statement
                        }
                        item => item,
                    };
                    self.equations.push((Placed { item, layer, scope: scope.clone() }, initial));
                }
            }
            Section::Annotations(block) => {
                // They may name members that are declared further on.
                let placed = |item| Placed { item, layer, scope: scope.clone() };
                self.annotations.extend(block.items.iter().map(placed));
            }
            Section::Events(block) => {
                self.read_attributes(&block.attributes, Place::Other);
                let placed = |item| Placed { item, layer, scope: scope.clone() };
                self.clauses.extend(block.items.iter().map(placed));
            }
            Section::ModeCharts(block) => {
                self.read_attributes(&block.attributes, Place::ModeCharts);
                let placed = |item| Placed { item, layer, scope: scope.clone() };
                self.charts.extend(block.items.iter().map(placed));
            }
            Section::Faults(block) => {
                self.read_attributes(&block.attributes, Place::Other);
                let placed = |item| Placed { item, layer, scope: scope.clone() };
                self.faults.extend(block.items.iter().map(placed));
            }
            Section::If(conditional) => {
                let result = self.conditional_sections(conditional);
                self.incomplete |= result.is_err();
                self.note(result);
            }
            Section::For(section) => {
                let result = self.repeated_sections(section);
                self.incomplete |= result.is_err();
                self.note(result);
            }
            Section::Function(function) => {
                let error = setup::obsolete(self.file(), function, |name| {
                    self.names
                        .get(name)
                        .and_then(|ids| ids.first())
                        .map(|id| self.entries[*id].class)
                });
                self.failed = true;
                self.report(error);
            }
        }
    }

    fn members(&mut self, section: &'p ast::MemberSection) {
        let place = if self.in_domain {
            Place::DomainMembers(section.class)
        } else {
            Place::Members(section.class)
        };
        let attributes = self.read_attributes(&section.attributes, place);
        for member in &section.members {
            match &member.target {
                ast::Target::Name(name) => {
                    self.declare(section.class, attributes, member, name, None, None);
                }
                ast::Target::Element(name, index) => {
                    self.declare(section.class, attributes, member, name, Some(index), None);
                }
                ast::Target::List(names) => {
                    for (position, name) in names.iter().enumerate() {
                        let output = Some((position, names.len()));
                        if let Some(name) = name {
                            self.declare(section.class, attributes, member, name, None, output);
                        }
                    }
                }
                ast::Target::Other(expr) => {
                    self.failed = true;
                    self.fail(
                        "invalid-name",
                        expr.span,
                        "expected a name to declare",
                        "is no name",
                    );
                }
            }
        }
    }

    fn declare(
        &mut self,
        class: MemberClass,
        attributes: Attributes,
        member: &'p ast::Member,
        name: &'p ast::Name,
        index: Option<&'p [Argument]>,
        output: Option<(usize, usize)>,
    ) {
        let scope = self.scope.clone();
        let declaration =
            Declaration { member, span: name.span, scope, index, output, element: None };
        // A condition may add a member to a base component after those of the
        // components that extend it.
        let above = self.names.get(name.text.as_str()).and_then(|ids| {
            let shown = attributes.access != Access::Private;
            ids.iter().copied().find(|id| shown && self.entries[*id].layer > self.layer)
        });
        let visible = self.visible(&name.text).or(above);
        if let Some(id) = visible {
            let layer = self.layer;
            let entry = &mut self.entries[id];
            let element = index.is_some() && entry.declarations[0].index.is_some();
            if element && entry.class == class && entry.layer == layer {
                entry.declarations.push(declaration);
                return;
            }
            let (first, inherited) = (entry.declarations[0].span, entry.layer != self.layer);
            let source = &self.session.index.files[self.layers[self.entries[id].layer]];
            let message = format!("`{}` is declared twice", name.text);
            let mut error = self
                .error("duplicate-name", name.span, message, "declared again here")
                .at(&source.parse.origin(first), "first declared here");
            if inherited {
                error = error.help("members of a base component cannot be declared again");
            }
            self.failed = true;
            self.report(error);
            return;
        }
        self.names.entry(&name.text).or_default().push(self.entries.len());
        self.entries.push(Entry {
            name: &name.text,
            class,
            layer: self.layer,
            attributes,
            external: None,
            declarations: vec![declaration],
            state: State::Waiting,
        });
    }

    /// The member that a name means in the current file. Private members of
    /// other components of the chain are hidden, and functions see none.
    pub fn visible(&self, name: &str) -> Option<usize> {
        if !self.calls.is_empty() {
            return None;
        }
        let ids = self.names.get(name)?;
        ids.iter().copied().filter(|id| self.entries[*id].layer <= self.layer).find(|id| {
            let entry = &self.entries[*id];
            entry.layer == self.layer || entry.attributes.access != Access::Private
        })
    }

    /// The member that others mean by a name: the one of the component itself
    /// if a component that it extends has a private one with the same name.
    pub fn outward(&self, name: &str) -> Option<usize> {
        let ids = self.names.get(name)?;
        ids.iter().copied().max_by_key(|id| self.entries[*id].layer)
    }

    /// The name of a member in the finished component. Private members of a
    /// base component give way to later ones with the same name.
    pub fn built_name(&self, id: usize) -> String {
        let (name, layer) = (self.entries[id].name, self.entries[id].layer);
        if self.outward(name) == Some(id) {
            return name.to_owned();
        }
        let mut names = (layer + 1..).step_by(self.layers.len()).map(|k| format!("{name}_{k}"));
        let free = names.find(|name| !self.names.contains_key(name.as_str()));
        free.unwrap_or_else(|| name.to_owned())
    }

    /// Uses the sections of the first branch whose condition holds.
    fn conditional_sections(&mut self, conditional: &'p Conditional<Section>) -> Outcome {
        for clause in &conditional.clauses {
            let term = self.expr(&clause.condition)?;
            let value = self.known(&term, clause.condition.span)?;
            let holds = self.evaluator.condition(&value);
            let origin = self.origin(clause.condition.span);
            let holds =
                holds.map_err(|problem| self.problem(problem, clause.condition.span, &[origin]))?;
            if holds {
                self.sections(&clause.items);
                return Ok(());
            }
        }
        self.sections(conditional.otherwise.as_deref().unwrap_or_default());
        Ok(())
    }

    /// Members first, as for a whole component.
    fn sections(&mut self, sections: &'p [Section]) {
        let nested = |section: &&Section| matches!(section, Section::If(_) | Section::For(_));
        sections
            .iter()
            .filter(|section| !nested(section))
            .for_each(|section| self.section(section));
        sections.iter().filter(nested).for_each(|section| self.section(section));
    }

    fn repeated_sections(&mut self, section: &'p ForSection) -> Outcome {
        let term = self.expr(&section.range)?;
        let range = self.known(&term, section.range.span)?;
        // A loop runs over columns.
        let columns: usize = range.dims()[1..].iter().product();
        self.rounds += columns;
        if range.dims()[0] != 1 && columns > 0 || self.rounds > ROUND_LIMIT {
            let label = format!("is {}", range.describe());
            let message = format!("a loop needs one row of at most {ROUND_LIMIT} values");
            return Err(self.fail("invalid-range", section.range.span, message, label));
        }
        let mut values = Vec::with_capacity(columns);
        for column in 0..columns {
            let value = range.gather(vec![1, 1], &[column]);
            let whole = value.as_quantity().is_some_and(|quantity| {
                let number = quantity.values.items()[0];
                quantity.measure.is_dimensionless() && number.fract() == 0.0
            });
            if !whole {
                let label = format!("contains {}", value.describe());
                let message = "the index of a loop must be a whole number";
                return Err(self.fail("invalid-range", section.range.span, message, label));
            }
            values.push(value);
        }
        let outer = self.scope.clone();
        for value in values {
            let index = Slot::Ready(Term::constant(value));
            let names =
                std::cell::RefCell::new(HashMap::from([(section.index.text.as_str(), index)]));
            self.scope = Some(Rc::new(Frame { names, outer: outer.clone(), idle: false }));
            self.sections(&section.sections);
        }
        self.scope = outer;
        Ok(())
    }

    /// An error about a name that no member has.
    pub fn unknown_member(&self, name: &ast::Name) -> Diagnostic {
        let message = format!("there is no member `{}`", name.text);
        let error = self.error("unknown-name", name.span, message, "is not declared");
        let near = closest(&name.text, self.entries.iter().map(|entry| entry.name));
        match near {
            Some(near) => error.help(format!("did you mean `{near}`?")),
            None => error,
        }
    }

    /// Evaluates a member when it is first needed.
    pub fn entry(&mut self, id: usize) -> Outcome<Binding> {
        let entry = &mut self.entries[id];
        match &entry.state {
            State::Ready(binding) => return Ok(binding.clone()),
            State::Failed => return Err(Reported),
            State::Busy => return Err(self.circular(id)),
            State::Waiting => {}
        }
        entry.state = State::Busy;
        let (layer, span) = (entry.layer, entry.declarations[0].span);
        // Mistakes in a member count even if the part that needs it does not.
        let attention = self.session.reports.attend_base();
        self.busy.push(id);
        let idle = std::mem::replace(&mut self.idle, false);
        let ends = std::mem::take(&mut self.ends);
        let result = self.nested(span, |this| {
            this.within(layer, None, |this| {
                if this.in_domain { this.domain_member(id) } else { this.member(id) }
            })
        });
        self.ends = ends;
        self.idle = idle;
        self.busy.pop();
        self.session.reports.attend(attention);
        self.failed |= result.is_err();
        self.entries[id].state = match &result {
            Ok(binding) => State::Ready(binding.clone()),
            Err(Reported) => State::Failed,
        };
        result
    }

    /// Reports a member that needs its own value.
    fn circular(&mut self, id: usize) -> Reported {
        let start = self.busy.iter().position(|other| *other == id).unwrap_or(0);
        let circle: Vec<usize> = self.busy[start..].to_vec();
        let names: Vec<&str> =
            circle.iter().chain([&id]).map(|id| self.entries[*id].name).collect();
        let message = format!("a value depends on itself: `{}`", names.join("` -> `"));
        let mut error = Diagnostic::error("cyclic-value", message);
        for id in circle {
            let entry = &self.entries[id];
            let source = &self.session.index.files[self.layers[entry.layer]];
            error = error.at(&source.parse.origin(entry.declarations[0].span), "declared here");
        }
        self.report(error)
    }

    /// Hands the plan to the builder.
    fn build(&mut self, name: &str, origin: &Origin) -> Outcome<ComponentId> {
        let settled = &self.settled;
        let fixed = |member: usize| settled.contains(&member);
        let plan = std::mem::take(&mut self.plan);
        let mechanism = self.mechanism.as_ref().and_then(Mechanism::assembly);
        let built = plan.build(&self.session.library, name, origin, fixed, mechanism);
        let mut built = built.map_err(|errors| {
            for error in errors {
                self.session.report(error);
            }
            Reported
        })?;
        for warning in std::mem::take(&mut built.warnings) {
            self.report(warning);
        }
        Ok(self.session.library.add(built))
    }

    /// Makes the component, and what others see of it.
    fn finish(&mut self, file: usize) -> Outcome<Rc<Compiled>> {
        if self.failed {
            return Err(Reported);
        }
        let source = &self.session.index.files[file];
        let span = source.ast.definition.as_ref().map_or(source.ast.span, |d| d.name().span);
        let origin = source.parse.origin(span);
        let id = match &source.supplied {
            Some(supplied) => self.build_supplied(source, supplied)?,
            None => self.build(&source.name, &origin)?,
        };
        let mut members = HashMap::new();
        for entry in &self.entries {
            // Of members with one name, the last is that of the component.
            let hidden =
                entry.layer + 1 != self.layers.len() && entry.attributes.access == Access::Private;
            let State::Ready(binding) = &entry.state else { continue };
            let source = &self.session.index.files[self.layers[entry.layer]];
            let member = Member {
                class: entry.class,
                access: entry.attributes.access,
                external: entry.external.unwrap_or_else(|| entry.attributes.external()),
                relative: entry.attributes.relative,
                origin: source.parse.origin(entry.declarations[0].span),
                binding: exposed(binding),
                choice: enumeration(binding),
            };
            if !hidden || !members.contains_key(entry.name) {
                members.insert(entry.name.to_owned(), member);
            }
        }
        for (name, (_, origin)) in &self.modes {
            // Nobody else can set it, like an intermediate.
            let Some(term) = self.active_mode(name) else { continue };
            members.entry((*name).to_owned()).or_insert(Member {
                class: MemberClass::Intermediates,
                access: Access::Public,
                external: External::None,
                relative: false,
                origin: origin.clone(),
                binding: Binding::Value(term),
                choice: None,
            });
        }
        let consulted = self.settled.iter().map(|id| self.entries[*id].name.to_owned()).collect();
        Ok(Rc::new(Compiled { id, file, members, consulted }))
    }
}

/// The enumeration that a value is from.
fn enumeration(binding: &Binding) -> Option<Arc<str>> {
    let Binding::Value(Term { known: Some(Value::Members(members)), .. }) = binding else {
        return None;
    };
    members.items().first().map(|member| Arc::clone(&member.enumeration))
}

/// A value as others see it: they do not know it before the run, because it
/// may be different in each instance.
fn exposed(binding: &Binding) -> Binding {
    match binding {
        Binding::Value(term) if !term.is_constant() => {
            Binding::Value(Term { known: None, needs: Needs::default(), ..term.clone() })
        }
        other => other.clone(),
    }
}
