//! One run of the compiler over a project.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write;
use std::rc::Rc;

use rustscape_ir::{Diagnostic, DomainId, Expr, HostId, Interface, Library, Origin, Priority};
use rustscape_units::Unit;

use super::choice::Choice;
use super::elaborate;
use super::functions::{Item, Members};
use super::hosts::Signature;
use super::index::{self, Index, SourceFile};
use super::inside::Inside;
use super::report::{Attention, Outcome, Reported, Reports};
use super::scope::{Binding, Compiled, CompiledDomain, Member};
use super::term::Term;
use crate::syntax::Span;
use crate::syntax::ast::{self, Definition, MemberClass, Section, Target};
use crate::value::Value;

/// A parameter value from the parent or the user.
#[derive(Debug, Clone)]
pub(super) struct GivenValue {
    /// The value, unless it depends on something only a run can tell.
    pub known: Option<Value>,
    pub dims: Vec<usize>,
    /// The unit; `None` for truth values, text and so on.
    pub unit: Option<Unit>,
    /// Whether the parameter takes on this unit, whatever its default has.
    pub any_unit: bool,
    pub origin: Origin,
}

/// The size and unit of something, without its value.
pub(super) type Kind = (Vec<usize>, Unit);

/// A size, one expression for each element, and their unit.
pub(super) type Start = (Vec<usize>, Vec<Expr>, Unit);

/// An initial value from the user.
#[derive(Debug, Clone)]
pub(super) struct GivenTarget {
    pub value: Option<Start>,
    pub priority: Option<Priority>,
    pub origin: Origin,
}

/// What an instance of a component gets from outside.
#[derive(Debug, Clone, Default)]
pub(super) struct Given {
    pub parameters: BTreeMap<String, GivenValue>,
    /// Sizes and units of inputs that leave them open.
    pub inputs: BTreeMap<String, Kind>,
    /// Open inputs whose size and unit are not known yet.
    pub unknown: BTreeSet<String>,
    /// Initial values; only for the outermost component.
    pub targets: BTreeMap<String, GivenTarget>,
    /// What the user says about members of parts.
    pub inside: Vec<Inside>,
    /// Faults that are chosen in it.
    pub faults: Vec<Choice>,
    /// Whether this is the whole model, whose parameters keep the given values.
    pub outermost: bool,
}

impl Given {
    /// Everything but the parameter values that matters for the result.
    fn signature(&self) -> String {
        let mut text = String::new();
        for (name, given) in &self.parameters {
            let unit = given.unit.as_ref().map(|unit| {
                if given.any_unit { unit.to_string() } else { unit.dimension().to_string() }
            });
            let unit = unit
                .unwrap_or_else(|| given.known.as_ref().map_or_else(String::new, Value::describe));
            let _ = write!(text, "{name}:{:?}:{unit};", given.dims);
        }
        for (name, (dims, unit)) in &self.inputs {
            let _ = write!(text, "{name}={dims:?}:{unit};");
        }
        for Inside { name, path, text: value } in &self.inside {
            let _ = write!(text, "{name:?}{path:?}{value:?};");
        }
        for choice in &self.faults {
            let _ = write!(text, "{choice:?};");
        }
        text
    }

    fn values(&self, names: &[String]) -> String {
        let mut text = String::new();
        for name in names {
            let known = self.parameters.get(name).map(|given| &given.known);
            let _ = write!(text, "{known:?};");
        }
        text
    }
}

/// Results for one component that depend on the same parameters.
#[derive(Debug)]
struct Group {
    consulted: Vec<String>,
    results: HashMap<String, Outcome<Rc<Compiled>>>,
}

/// What can be said about a member without compiling its component.
#[derive(Debug, Clone, Copy)]
pub(super) struct Outlined {
    pub class: MemberClass,
    /// Whether it has no value, so its size and unit follow from its use.
    pub open: bool,
    /// Whether it is a parameter that takes any unit.
    pub any_unit: bool,
}

pub(super) type Outline<'p> = BTreeMap<&'p str, Outlined>;

/// Adds the members of sections and of the sections inside them.
fn outline<'p>(sections: &'p [Section], found: &mut Outline<'p>) {
    for section in sections {
        match section {
            Section::Members(block) => {
                let any_unit = block.attributes.iter().any(|a| a.name.text == "Unit");
                for member in &block.members {
                    let outlined =
                        Outlined { class: block.class, open: member.value.is_none(), any_unit };
                    let names: Vec<&ast::Name> = match &member.target {
                        Target::Name(name) | Target::Element(name, _) => vec![name],
                        Target::List(names) => names.iter().flatten().collect(),
                        Target::Other(_) => Vec::new(),
                    };
                    found.extend(names.into_iter().map(|name| (name.text.as_str(), outlined)));
                }
            }
            Section::If(conditional) => {
                let branches = conditional.clauses.iter().map(|clause| &clause.items);
                branches.chain(&conditional.otherwise).for_each(|items| outline(items, found));
            }
            Section::For(block) => outline(&block.sections, found),
            _ => {}
        }
    }
}

#[derive(Debug)]
pub(super) struct Session<'p> {
    pub index: &'p Index,
    pub library: Library,
    pub reports: Reports,
    /// Functions of the program that something calls, as the library has them.
    hosts: HashMap<String, HostId>,
    /// Files whose definitions are being compiled, outermost first.
    pub stack: Vec<usize>,
    /// Whether components are compiled on their own, only to find mistakes.
    pub checking: bool,
    /// Whether components are only asked for the units of their outputs.
    pub probing: bool,
    /// Nested steps, to stop before memory runs out.
    pub depth: u32,
    /// Whether that limit was reached.
    pub exhausted: bool,
    /// Members of enumerations; nothing while they are evaluated.
    pub enumerations: HashMap<Item, Option<Outcome<Members>>>,
    /// Functions that were evaluated for some call.
    pub called: HashSet<Item>,
    /// Files that the results depend on.
    pub touched: BTreeSet<usize>,
    /// The largest component that is expanded, as [`Library::size`] counts.
    pub largest: usize,
    /// The values of names from `let`, for an editor that asks for them.
    pub noted: Option<Vec<(usize, Span, Term)>>,
    used: HashMap<usize, Outcome>,
    outlines: HashMap<usize, Rc<Outline<'p>>>,
    domains: HashMap<usize, Outcome<Rc<CompiledDomain>>>,
    /// Components as other languages see them.
    pub described: HashMap<usize, Rc<Interface>>,
    /// Compiled components by file and kind of arguments. Most parameters do
    /// not matter for what is compiled, so many instances share one result.
    components: HashMap<(usize, String), Vec<Group>>,
    /// Functions of external components that are in the library, by file and
    /// position.
    pub externals: HashMap<(usize, usize), HostId>,
}

impl<'p> Session<'p> {
    pub fn new(index: &'p Index) -> Self {
        Self {
            index,
            library: Library::new(),
            hosts: HashMap::new(),
            reports: Reports::new(),
            stack: Vec::new(),
            checking: false,
            probing: false,
            depth: 0,
            exhausted: false,
            enumerations: HashMap::new(),
            called: HashSet::new(),
            touched: BTreeSet::new(),
            largest: usize::MAX,
            noted: None,
            used: HashMap::new(),
            outlines: HashMap::new(),
            domains: HashMap::new(),
            described: HashMap::new(),
            components: HashMap::new(),
            externals: HashMap::new(),
        }
    }

    /// A function of the program as expressions name it. A model needs only
    /// those that are called.
    pub fn host(&mut self, own: &Signature) -> Outcome<HostId> {
        if let Some(id) = self.hosts.get(&own.name) {
            return Ok(*id);
        }
        let units: Vec<&str> = own.arguments.iter().map(String::as_str).collect();
        let partials = vec![None; units.len()];
        let made = self.library.add_host_function(&own.name, &units, &own.result, &partials);
        let id = made.map_err(|problem| self.report(problem))?;
        self.hosts.insert(own.name.clone(), id);
        Ok(id)
    }

    pub fn report(&mut self, diagnostic: Diagnostic) -> Reported {
        self.reports.push(self.index.with_line(diagnostic));
        Reported
    }

    /// The definition in a file. Reports what is wrong with the file itself
    /// when it is first used.
    pub fn definition(&mut self, file: usize) -> Outcome<(&'p SourceFile, &'p Definition)> {
        let index: &'p Index = self.index;
        let source: &'p SourceFile = &index.files[file];
        self.touched.insert(file);
        if self.reports.attention() == Attention::Nothing && !self.used.contains_key(&file) {
            // What is wrong is reported when the file is used in earnest.
            let definition = source.ast.definition.as_ref().filter(|_| source.parse.is_valid());
            return definition.map(|definition| (source, definition)).ok_or(Reported);
        }
        if let std::collections::hash_map::Entry::Vacant(entry) = self.used.entry(file) {
            entry.insert(if source.parse.is_valid() { Ok(()) } else { Err(Reported) });
            for problem in index.check_file(file) {
                self.reports.push(problem);
            }
        }
        self.used[&file]?;
        source.ast.definition.as_ref().map(|definition| (source, definition)).ok_or(Reported)
    }

    /// The names from a file on the stack down to itself, if using it now
    /// would never end.
    pub fn circle(&self, file: usize) -> Option<String> {
        let first = self.stack.iter().position(|other| *other == file)?;
        let names = self.stack[first..].iter().chain([&file]);
        let names: Vec<&str> = names.map(|file| self.index.files[*file].name.as_str()).collect();
        Some(names.join("` -> `"))
    }

    /// The members of a component and of those it extends.
    pub fn outline(&mut self, file: usize) -> Rc<Outline<'p>> {
        if let Some(known) = self.outlines.get(&file) {
            return Rc::clone(known);
        }
        let index: &'p Index = self.index;
        let (mut found, mut seen) = (Outline::new(), Vec::new());
        let mut next = Some(file);
        while let Some(file) = next.filter(|file| !seen.contains(file)) {
            seen.push(file);
            self.touched.insert(file);
            next = None;
            if let Some(Definition::Component(component)) = &index.files[file].ast.definition {
                let mut own = Outline::new();
                outline(&component.sections, &mut own);
                own.append(&mut found);
                found = own;
                let base = component.base.as_ref();
                let base = base.and_then(|base| index.resolve(file, &base.path).ok());
                if let Some(index::Target::File(base)) = base.map(|found| found.target) {
                    next = Some(base);
                }
            }
        }
        let found = Rc::new(found);
        self.outlines.insert(file, Rc::clone(&found));
        found
    }

    /// What to report about a component. If nobody says what type an input has,
    /// a guess may give errors that are none.
    fn base(&mut self, file: usize, given: &Given) -> Attention {
        if self.probing {
            return Attention::Nothing;
        }
        let guessed = self.checking
            && self.outline(file).iter().any(|(name, member)| {
                let typed =
                    given.inputs.contains_key(*name) && self.reports.base == Attention::Full;
                member.open && member.class == MemberClass::Inputs && !typed
            });
        if guessed { Attention::Untyped } else { Attention::Full }
    }

    /// Compiles a component, or finds an earlier result that fits.
    pub fn component(&mut self, file: usize, given: &Given) -> Outcome<Rc<Compiled>> {
        self.touched.insert(file);
        if self.index.files[file].outer.is_some() {
            self.no_faults(file, &given.faults)?;
        }
        let key = (file, given.signature());
        if !given.outermost {
            for group in self.components.get(&key).into_iter().flatten() {
                if let Some(result) = group.results.get(&given.values(&group.consulted)) {
                    return result.clone();
                }
            }
        }
        let base = self.base(file, given);
        let outer = std::mem::replace(&mut self.reports.base, base);
        let attention = self.reports.attend_base();
        self.stack.push(file);
        let (consulted, result) = if self.index.files[file].outer.is_some() {
            self.outer(file, given)
        } else {
            elaborate::component(self, file, given)
        };
        self.stack.pop();
        self.reports.attend(attention);
        self.reports.base = outer;
        // A mistake must be reported when the component is needed in earnest.
        if !given.outermost && !self.probing {
            let values = given.values(&consulted);
            let groups = self.components.entry(key).or_default();
            let position = groups.iter().position(|group| group.consulted == consulted);
            let position = position.unwrap_or_else(|| {
                groups.push(Group { consulted, results: HashMap::new() });
                groups.len() - 1
            });
            groups[position].results.insert(values, result.clone());
        }
        result
    }

    /// Refuses faults of a part that comes from another language.
    pub fn no_faults(&mut self, file: usize, faults: &[Choice]) -> Outcome {
        let Some(choice) = faults.first() else { return Ok(()) };
        let message = format!("`{}` states no faults", self.index.files[file].name);
        let error = Diagnostic::error("unknown-fault", message);
        let help = "it is in another language; `open` and `touch` work with its connections";
        Err(self.report(error.at(&choice.origin(), "is chosen here").help(help)))
    }

    /// The sizes and units of the outputs of a component, as far as they
    /// follow from what is given. Nothing is reported unless all is given.
    pub fn outputs(&mut self, file: usize, given: &Given) -> BTreeMap<String, Kind> {
        if given.unknown.is_empty() {
            let Ok(compiled) = self.component(file, given) else { return BTreeMap::new() };
            let outputs =
                compiled.members.iter().filter(|(_, member)| member.class == MemberClass::Outputs);
            let kind = |member: &Member| match &member.binding {
                Binding::Value(term) => {
                    let unit = term.run.as_ref()?.unit.clone();
                    Some((term.dims().to_vec(), unit.unwrap_or_else(Unit::one)))
                }
                _ => None,
            };
            return outputs.filter_map(|(name, m)| Some((name.clone(), kind(m)?))).collect();
        }
        if self.stack.contains(&file) {
            return BTreeMap::new();
        }
        let probing = std::mem::replace(&mut self.probing, true);
        let outer = std::mem::replace(&mut self.reports.base, Attention::Nothing);
        let attention = self.reports.attend_base();
        self.stack.push(file);
        let found = elaborate::outputs(self, file, given);
        self.stack.pop();
        self.reports.attend(attention);
        self.reports.base = outer;
        self.probing = probing;
        found
    }

    /// A compiled domain by its place in the library.
    pub fn domain_with(&self, id: DomainId) -> Option<Rc<CompiledDomain>> {
        self.domains.values().flatten().find(|domain| domain.id == id).cloned()
    }

    /// Compiles a domain once.
    pub fn domain(&mut self, file: usize) -> Outcome<Rc<CompiledDomain>> {
        if let Some(result) = self.domains.get(&file) {
            return result.clone();
        }
        let outer = std::mem::replace(&mut self.reports.base, Attention::Full);
        let attention = self.reports.attend_base();
        self.stack.push(file);
        let result = elaborate::domain(self, file);
        self.stack.pop();
        self.reports.attend(attention);
        self.reports.base = outer;
        self.domains.insert(file, result.clone());
        result
    }
}
