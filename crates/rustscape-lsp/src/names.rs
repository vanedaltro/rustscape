//! What the names in a model file in Scape stand for, without compiling it.
//!
//! The compiler looks names up while it computes values, and only in the parts
//! of a component that its parameters choose. A reader wants an answer for every
//! name, also in files with mistakes, so this module follows the same rules on
//! the syntax tree alone: names from `let` and loops, then members, then the
//! functions of the file, then those of the language, then imports, and last
//! full names.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use rustscape::language::model::{File, Reference, Workspace};
use rustscape::language::syntax::Span;
use rustscape::language::syntax::ast::{
    self, Argument, Attribute, Definition, Expr, ExprKind, MemberClass, Name, PartClass, Path,
    Section, Statement,
};
use rustscape::{Interface, Origin, Wants};

use crate::mechanism;

/// Something that has a name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Target {
    /// What is declared in a file: the path and the offset of the name in its
    /// first declaration.
    Declared(String, usize),
    /// A namespace.
    Namespace(String),
    /// A function, operator or constant of the language.
    Builtin(String),
}

/// A name in a file and what it stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    /// Where the name is.
    pub span: Span,
    /// What it stands for.
    pub target: Target,
    /// The place in the same file where an import gives it this other name.
    pub alias: Option<Span>,
}

/// Turns places of declarations in other languages into targets.
pub type Outer<'w> = Box<dyn Fn(&Origin) -> Option<Target> + 'w>;

/// What a member is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// A member of a section.
    Member(MemberClass),
    /// A mode chart, which is a variable with the number of the mode.
    Chart,
    /// A body, joint or another part of a mechanism.
    Item(PartClass),
}

/// A member of a component or domain.
#[derive(Debug, Clone)]
pub struct Declared<'w> {
    /// Its name.
    pub name: &'w str,
    /// What identifies it.
    pub target: Option<Target>,
    /// What kind of member it is.
    pub class: Class,
    /// The file that declares it; a base, if it is inherited.
    pub file: File<'w>,
    /// The declaration, unless it is a chart or stands in another language.
    pub member: Option<&'w ast::Member>,
    /// Whether components that extend this one cannot see it.
    private: bool,
    /// Whether the file itself declares it.
    own: bool,
}

/// The members of a component or domain.
pub type Table<'w> = Rc<Vec<Declared<'w>>>;

/// What an expression of names and points refers to.
#[derive(Debug, Clone)]
pub enum Thing<'w> {
    /// A part: the file of its component.
    Part(File<'w>),
    /// A node: the file of its domain.
    Node(File<'w>),
    /// The main definition of a file.
    Definition(File<'w>),
    /// An enumeration and the file that contains it.
    Enumeration(File<'w>, &'w ast::Enumeration),
    /// A namespace.
    Namespace(String),
    /// A part of a mechanism: its section and its kind.
    Item(&'static str, &'w str),
    /// Something without names inside.
    Other,
}

/// Finds what names stand for.
pub struct Names<'w> {
    files: &'w Workspace,
    outer: Outer<'w>,
    tables: HashMap<&'w str, Table<'w>>,
}

/// The first declaration of a name.
fn at(file: File<'_>, name: &Name) -> Target {
    Target::Declared(file.path().to_owned(), name.span.start)
}

/// All members that the sections of a file declare, also under conditions.
fn declared<'w>(sections: &'w [Section], found: &mut dyn FnMut(Class, bool, Item<'w>)) {
    for section in sections {
        match section {
            Section::Members(members) => {
                let private = is_private(&members.attributes);
                for member in &members.members {
                    let class = Class::Member(members.class);
                    for name in names_of(&member.target) {
                        found(class, private, (name, Some(member)));
                    }
                }
            }
            // What is in `ports` has the names of nodes.
            Section::Mechanism(own) if own.class != PartClass::Ports => {
                for member in &own.members {
                    for name in names_of(&member.target) {
                        found(Class::Item(own.class), false, (name, Some(member)));
                    }
                }
            }
            Section::ModeCharts(charts) => {
                let private = is_private(&charts.attributes);
                for chart in &charts.items {
                    found(Class::Chart, private, (&chart.name, None));
                }
            }
            Section::If(conditional) => {
                let clauses = conditional.clauses.iter().map(|clause| &clause.items);
                for items in clauses.chain(&conditional.otherwise) {
                    declared(items, found);
                }
            }
            Section::For(repeated) => declared(&repeated.sections, found),
            _ => {}
        }
    }
}

/// The name of a statement in the equations of a component.
fn named_statement<'w>(sections: &'w [Section], name: &str) -> Option<&'w Name> {
    sections.iter().find_map(|section| match section {
        Section::Equations(block) => block.items.iter().find_map(|statement| match statement {
            Statement::Named(named) if named.name.text == name => Some(&named.name),
            _ => None,
        }),
        Section::If(conditional) => {
            let clauses = conditional.clauses.iter().map(|clause| &clause.items);
            let mut all = clauses.chain(&conditional.otherwise);
            all.find_map(|items| named_statement(items, name))
        }
        _ => None,
    })
}

type Item<'w> = (&'w Name, Option<&'w ast::Member>);

/// The names on the left side of a declaration.
pub fn names_of(target: &ast::Target) -> Vec<&Name> {
    match target {
        ast::Target::Name(name) | ast::Target::Element(name, _) => vec![name],
        ast::Target::List(names) => names.iter().flatten().collect(),
        ast::Target::Other(_) => Vec::new(),
    }
}

fn is_private(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.name.text == "Access"
            && matches!(&attribute.value.kind, ExprKind::Name(name) if name == "private")
    })
}

/// The sections of a component or domain.
pub fn sections(file: File<'_>) -> &[Section] {
    match &file.ast().definition {
        Some(Definition::Component(component)) => &component.sections,
        Some(Definition::Domain(domain)) => &domain.sections,
        _ => &[],
    }
}

/// The expression that names the definition in the declaration of a part or
/// node: `f` in `f(x = 1)` and in `repmat(f(x = 1), 1, 3)`.
fn definition_in(value: &Expr) -> Option<Path> {
    match &value.kind {
        ExprKind::Call(callee, arguments) => match &callee.kind {
            ExprKind::Name(name) if name == "repmat" => definition_in(&arguments.first()?.value),
            _ => definition_in(callee),
        },
        ExprKind::Paren(inner) => definition_in(inner),
        ExprKind::Matrix(rows) => definition_in(rows.first()?.first()?),
        _ => value.as_path(),
    }
}

/// The names that statements define, in order.
fn defined<'w>(statements: &'w [Statement], found: &mut Vec<&'w Name>) {
    for statement in statements {
        match statement {
            Statement::Assignment(assignment) => found.extend(names_of(&assignment.target)),
            Statement::If(conditional) => {
                let clauses = conditional.clauses.iter().map(|clause| &clause.items);
                clauses.chain(&conditional.otherwise).for_each(|items| defined(items, found));
            }
            Statement::For(repeated) => {
                found.push(&repeated.index);
                defined(&repeated.statements, found);
            }
            _ => {}
        }
    }
}

impl<'w> Names<'w> {
    /// Prepares for the files of a workspace.
    pub fn new(files: &'w Workspace, outer: Outer<'w>) -> Self {
        Self { files, outer, tables: HashMap::new() }
    }

    /// The members of the definition in a file. Inherited ones come after its
    /// own.
    pub fn members(&mut self, file: File<'w>) -> Table<'w> {
        self.members_below(file, &mut BTreeSet::new())
    }

    fn members_below(&mut self, file: File<'w>, below: &mut BTreeSet<&'w str>) -> Table<'w> {
        if let Some(table) = self.tables.get(file.path()) {
            return Rc::clone(table);
        }
        // Components that extend each other in a circle.
        if !below.insert(file.path()) {
            return Table::default();
        }
        let mut table: Vec<Declared<'w>> = Vec::new();
        if let Some(interface) = file.interface() {
            table.extend(self.outer_members(file, interface));
        }
        let mut positions: HashMap<&str, usize> = HashMap::new();
        declared(sections(file), &mut |class, private, (name, member)| {
            positions.entry(name.text.as_str()).or_insert_with(|| {
                table.push(Declared {
                    name: &name.text,
                    target: Some(at(file, name)),
                    class,
                    file,
                    member,
                    private,
                    own: true,
                });
                table.len()
            });
        });
        if let Some(base) = self.base(file) {
            let inherited = self.members_below(base, below);
            let visible = inherited.iter().filter(|member| !member.private);
            let new = visible.filter(|member| !positions.contains_key(member.name));
            table.extend(new.map(|member| Declared { own: false, ..member.clone() }));
        }
        let table = Rc::new(table);
        self.tables.insert(file.path(), Rc::clone(&table));
        table
    }

    fn outer_members(&self, file: File<'w>, interface: &'w Interface) -> Vec<Declared<'w>> {
        let ports = interface.ports.iter().map(|port| (&port.name, &port.origin, true));
        let parameters = interface.parameters.iter();
        let parameters = parameters.map(|parameter| (&parameter.name, &parameter.origin, false));
        let member = |(name, origin, port): (&'w String, &Origin, bool)| Declared {
            name,
            target: (self.outer)(origin),
            class: Class::Member(if port { MemberClass::Nodes } else { MemberClass::Parameters }),
            file,
            member: None,
            private: false,
            own: true,
        };
        ports.chain(parameters).map(member).collect()
    }

    /// The component that the one in a file extends.
    pub fn base(&self, file: File<'w>) -> Option<File<'w>> {
        let Some(Definition::Component(component)) = &file.ast().definition else { return None };
        match self.path(file, &component.base.as_ref()?.path)? {
            (Thing::Definition(base), _) => Some(base),
            _ => None,
        }
    }

    /// The declaration of the statement with a name, in a component or in what
    /// it extends.
    fn statement(&self, file: File<'w>, name: &str) -> Option<Target> {
        let mut seen = BTreeSet::new();
        let mut current = Some(file);
        while let Some(file) = current.filter(|file| seen.insert(file.path())) {
            if let Some(found) = named_statement(sections(file), name) {
                return Some(at(file, found));
            }
            current = self.base(file);
        }
        None
    }

    /// The target of the main definition of a file.
    pub fn definition(&self, file: File<'w>) -> Option<Target> {
        match file.interface() {
            Some(interface) => (self.outer)(&interface.origin),
            None => file.ast().definition.as_ref().map(|definition| at(file, definition.name())),
        }
    }

    /// The full name that a path has when the imports of a file are applied.
    fn qualified(&self, file: File<'w>, names: &[Name]) -> String {
        let Some((first, rest)) = names.split_first() else { return String::new() };
        let mut result = first.text.clone();
        for import in &file.ast().imports {
            let path = import.path.text();
            let own = import.alias.as_ref().or(import.path.names.last());
            if import.wildcard {
                let member = format!("{path}.{}", first.text);
                if self.exists(&member) {
                    result = member;
                    break;
                }
            } else if own.is_some_and(|name| name.text == first.text) {
                result = path;
                break;
            }
        }
        rest.iter().fold(result, |result, name| result + "." + &name.text)
    }

    fn exists(&self, name: &str) -> bool {
        self.files.is_namespace(name) || self.files.defining(name).next().is_some()
    }

    /// What a path means that does not begin with a name of the component, and
    /// how many of its names say so.
    fn path(&self, file: File<'w>, path: &Path) -> Option<(Thing<'w>, usize)> {
        let (found, used) = self.files.resolve(file.path(), path)?;
        let thing = match found {
            Reference::File(found) => Self::defined_by(found),
            Reference::Namespace => Thing::Namespace(self.qualified(file, &path.names[..used])),
            Reference::Local => {
                let name = &path.names[0].text;
                let own = file.ast().enumerations.iter().find(|own| own.name.text == *name);
                own.map_or(Thing::Other, |own| Thing::Enumeration(file, own))
            }
        };
        Some((thing, used))
    }

    fn defined_by(file: File<'w>) -> Thing<'w> {
        match &file.ast().definition {
            Some(Definition::Enumeration(found)) => Thing::Enumeration(file, found),
            _ => Thing::Definition(file),
        }
    }

    /// What a member is made from.
    fn inside_of(&self, member: &Declared<'w>) -> Thing<'w> {
        if let Class::Item(class) = member.class {
            let kind = member.member.and_then(mechanism::kind_of);
            let (section, _) = mechanism::section_of(class);
            return kind.map_or(Thing::Other, |kind| Thing::Item(section, kind));
        }
        let part = match member.class {
            Class::Member(MemberClass::Components) => true,
            Class::Member(MemberClass::Nodes) => false,
            _ => return Thing::Other,
        };
        let value = member.member.and_then(|member| member.value.as_ref());
        let path = value.and_then(definition_in);
        match path.and_then(|path| self.path(member.file, &path)) {
            Some((Thing::Definition(file), _)) if part => Thing::Part(file),
            Some((Thing::Definition(file), _)) => Thing::Node(file),
            _ => Thing::Other,
        }
    }

    /// What names with points between them refer to in a file. Indices do not
    /// matter.
    pub fn thing(&mut self, file: File<'w>, names: &[Name]) -> Option<Thing<'w>> {
        let first = names.first()?;
        let own = self.members(file);
        let mut current;
        let mut used = 1;
        if let Some(member) = own.iter().find(|member| member.name == first.text) {
            current = self.inside_of(member);
        } else {
            let path = Path {
                names: names.to_vec(),
                span: first.span.to(names.last().map_or(first.span, |last| last.span)),
            };
            (current, used) = self.path(file, &path)?;
        }
        for name in &names[used..] {
            current = self.member_of(&current, &name.text)?.0;
        }
        Some(current)
    }

    /// A name after a point.
    fn member_of(&mut self, thing: &Thing<'w>, name: &str) -> Option<(Thing<'w>, Option<Target>)> {
        match thing {
            Thing::Part(file) | Thing::Node(file) | Thing::Definition(file) => {
                let table = self.members(*file);
                let member = table.iter().find(|member| member.name == name)?;
                Some((self.inside_of(member), member.target.clone()))
            }
            Thing::Enumeration(file, enumeration) => {
                let member = enumeration.members.iter().find(|member| member.name.text == name)?;
                Some((Thing::Other, Some(at(*file, &member.name))))
            }
            Thing::Item(section, kind) => {
                let word = mechanism::kind(section, kind)?;
                word.results.iter().find(|(result, _)| result == name)?;
                Some((Thing::Other, Some(Target::Builtin(format!("{section}.{kind}.{name}")))))
            }
            Thing::Namespace(_) | Thing::Other => None,
        }
    }

    /// All names in a file that stand for something.
    pub fn occurrences(&mut self, file: File<'w>) -> Vec<Occurrence> {
        self.walk(file).found
    }

    /// The names that `let`, loops and functions define around a place.
    pub fn local_names(&mut self, file: File<'w>, offset: usize) -> Vec<&'w Name> {
        let blocks = self.walk(file).blocks;
        let around = blocks.into_iter().filter(|(span, _)| {
            // At its end, a block that is still being written goes on.
            span.start <= offset && offset <= span.end
        });
        around.flat_map(|(_, names)| names).collect()
    }

    fn walk(&mut self, file: File<'w>) -> Walk<'w> {
        let own = self.members(file);
        let mut walk = Walk {
            file,
            own,
            frames: Vec::new(),
            found: Vec::new(),
            blocks: vec![],
            in_fault: false,
        };
        if file.interface().is_none() {
            Walker { names: self, walk: &mut walk }.file();
        }
        walk.found.sort_by_key(|found| found.span.start);
        walk
    }
}

struct Walk<'w> {
    file: File<'w>,
    own: Table<'w>,
    /// Names from `let`, loops and functions, the innermost last.
    frames: Vec<Vec<&'w Name>>,
    found: Vec<Occurrence>,
    /// Where such names can be used.
    blocks: Vec<(Span, Vec<&'w Name>)>,
    /// Whether the words of `FAULTS` have their meaning.
    in_fault: bool,
}

/// Goes through one file.
struct Walker<'n, 'w> {
    names: &'n mut Names<'w>,
    walk: &'n mut Walk<'w>,
}

impl<'w> Walker<'_, 'w> {
    fn note(&mut self, span: Span, target: Option<Target>) {
        if let (Some(target), false) = (target, span.is_empty()) {
            self.walk.found.push(Occurrence { span, target, alias: None });
        }
    }

    /// Notes the declaration of a name that the definition itself has.
    fn declaration(&mut self, name: &Name) {
        self.note(name.span, Some(at(self.walk.file, name)));
    }

    fn file(&mut self) {
        let file = self.walk.file.ast();
        for import in &file.imports {
            self.import(import);
        }
        match &file.definition {
            Some(Definition::Component(component)) => {
                self.declaration(&component.name);
                if let Some(base) = &component.base {
                    let thing = self.outside(&base.path);
                    self.arguments_of(&thing, &base.overrides);
                }
                self.sections(&component.sections);
            }
            Some(Definition::Domain(domain)) => {
                self.declaration(&domain.name);
                self.sections(&domain.sections);
            }
            Some(Definition::Function(function)) => self.function(function),
            Some(Definition::Enumeration(enumeration)) => self.enumeration(enumeration),
            None => {}
        }
        // Functions of a file do not see the members of its component.
        self.walk.own = Table::default();
        file.functions.iter().for_each(|function| self.function(function));
        file.enumerations.iter().for_each(|enumeration| self.enumeration(enumeration));
    }

    fn import(&mut self, import: &'w ast::Import) {
        let names = &import.path.names;
        let mut whole = None;
        for count in 1..=names.len() {
            let path: Vec<&str> = names[..count].iter().map(|name| name.text.as_str()).collect();
            let path = path.join(".");
            let file = self.names.files.defining(&path).next();
            let target = match file.and_then(|file| self.names.definition(file)) {
                None if self.names.files.is_namespace(&path) => Some(Target::Namespace(path)),
                found => found,
            };
            whole.clone_from(&target);
            self.note(names[count - 1].span, target);
        }
        if let (Some(alias), Some(target)) = (&import.alias, whole) {
            let alias = alias.span;
            self.walk.found.push(Occurrence { span: alias, target, alias: Some(alias) });
        }
    }

    fn enumeration(&mut self, enumeration: &'w ast::Enumeration) {
        self.declaration(&enumeration.name);
        for member in &enumeration.members {
            self.declaration(&member.name);
            if let Some(value) = &member.value {
                self.expr(value);
            }
        }
    }

    /// Runs `step` while some names have a meaning.
    fn within(&mut self, span: Span, names: Vec<&'w Name>, step: impl FnOnce(&mut Self)) {
        self.walk.blocks.push((span, names.clone()));
        self.walk.frames.push(names);
        step(self);
        self.walk.frames.pop();
    }

    fn function(&mut self, function: &'w ast::Function) {
        self.declaration(&function.name);
        let mut names: Vec<&Name> = function.inputs.iter().chain(&function.outputs).collect();
        defined(&function.body, &mut names);
        // In the obsolete `setup`, assignments are about the members.
        names.retain(|name| !self.walk.own.iter().any(|member| member.name == name.text));
        self.within(function.span, names, |this| {
            for name in function.outputs.iter().chain(&function.inputs) {
                this.name(&name.text, name.span);
            }
            this.statements(&function.body);
        });
    }

    fn sections(&mut self, sections: &'w [Section]) {
        for section in sections {
            match section {
                Section::Members(members) => {
                    for member in &members.members {
                        self.target(&member.target);
                        self.exprs(&member.value);
                    }
                }
                Section::Mechanism(own) => {
                    let (section, _) = mechanism::section_of(own.class);
                    for member in &own.members {
                        self.target(&member.target);
                        if let Some(value) = &member.value {
                            self.item(section, value);
                        }
                    }
                }
                Section::Branches(block) => {
                    for branch in &block.items {
                        self.exprs([&branch.variable, &branch.from, &branch.to]);
                    }
                }
                Section::Connections(block) => {
                    let ports = block.items.iter().flat_map(|connect| &connect.ports);
                    self.exprs(ports.map(|port| &port.value));
                }
                Section::Equations(block) => self.statements(&block.items),
                Section::Events(block) => {
                    for clause in block.items.iter().flat_map(|when| &when.clauses) {
                        self.expr(&clause.event);
                        clause.updates.iter().for_each(|update| self.assignment(update));
                    }
                }
                Section::ModeCharts(block) => {
                    block.items.iter().for_each(|chart| self.chart(chart));
                }
                Section::Faults(block) => block.items.iter().for_each(|fault| self.fault(fault)),
                Section::Annotations(block) => {
                    block.items.iter().for_each(|annotation| self.annotation(annotation));
                }
                Section::If(conditional) => {
                    for clause in &conditional.clauses {
                        self.expr(&clause.condition);
                        self.sections(&clause.items);
                    }
                    conditional.otherwise.iter().for_each(|items| self.sections(items));
                }
                Section::For(repeated) => {
                    self.expr(&repeated.range);
                    self.within(repeated.span, vec![&repeated.index], |this| {
                        this.name(&repeated.index.text, repeated.index.span);
                        this.sections(&repeated.sections);
                    });
                }
                Section::Function(function) => self.function(function),
            }
        }
    }

    /// The kind and the settings of a part of a mechanism.
    fn item(&mut self, section: &'static str, value: &'w Expr) {
        let word = mechanism::made_of(value)
            .and_then(|(callee, name, list)| Some((callee, mechanism::kind(section, name)?, list)));
        let Some((callee, word, arguments)) = word else { return drop(self.expr(value)) };
        let path = format!("{section}.{}", word.name);
        self.note(callee.span, Some(Target::Builtin(path.clone())));
        for (position, argument) in arguments.iter().enumerate() {
            let name = argument.name.as_ref().and_then(|path| path.names.first());
            let setting = match name {
                Some(name) => word.settings.iter().find(|own| own.name == name.text),
                None => word.settings.get(position),
            };
            if let (Some(name), Some(_)) = (name, setting) {
                self.note(name.span, Some(Target::Builtin(format!("{path}.{}", name.text))));
            }
            if setting.is_some_and(|setting| matches!(setting.wants, Wants::Shape)) {
                self.item(mechanism::SHAPES, &argument.value);
            } else {
                self.expr(&argument.value);
            }
        }
    }

    fn chart(&mut self, chart: &'w ast::ModeChart) {
        self.name(&chart.name.text, chart.name.span);
        let file = self.walk.file;
        let mode = |this: &mut Self, name: &Name| {
            let found = chart.modes.iter().find(|mode| mode.name.text == name.text);
            this.note(name.span, found.map(|mode| at(file, &mode.name)));
        };
        for item in &chart.modes {
            mode(self, &item.name);
            item.entry.iter().for_each(|entry| self.assignment(entry));
            item.equations.iter().for_each(|block| self.statements(&block.items));
        }
        for transition in &chart.transitions {
            let names = [Some(&transition.from), transition.through.as_ref(), Some(&transition.to)];
            names.into_iter().flatten().for_each(|name| mode(self, name));
            self.expr(&transition.condition);
        }
        for initial in &chart.initial {
            mode(self, &initial.mode);
            self.expr(&initial.condition);
        }
    }

    fn fault(&mut self, fault: &'w ast::Fault) {
        self.declaration(&fault.name);
        let names = fault.parameters.iter().flat_map(|member| names_of(&member.target)).collect();
        self.walk.in_fault = true;
        self.within(fault.span, names, |this| {
            for member in &fault.parameters {
                this.target(&member.target);
                this.exprs(&member.value);
            }
            for change in &fault.changes {
                for name in names_of(&change.target) {
                    this.own_member(name);
                }
                this.expr(&change.value);
            }
            fault.equations.iter().for_each(|block| this.statements(&block.items));
        });
        self.walk.in_fault = false;
    }

    fn annotation(&mut self, annotation: &'w ast::Annotation) {
        annotation.members.iter().for_each(|name| self.own_member(name));
        // Groups in the layout of a dialog list members by name.
        let layouts = annotation.settings.iter().filter(|setting| setting.name.text == "UILayout");
        for setting in layouts {
            let mut open = vec![&setting.value];
            while let Some(expr) = open.pop() {
                match &expr.kind {
                    ExprKind::Name(text) => {
                        self.own_member(&Name { text: text.clone(), span: expr.span });
                    }
                    ExprKind::Call(_, arguments) => {
                        open.extend(arguments.iter().map(|argument| &argument.value));
                    }
                    ExprKind::Matrix(rows) => open.extend(rows.iter().flatten()),
                    ExprKind::Paren(inner) => open.push(inner),
                    _ => {}
                }
            }
        }
    }

    fn own_member(&mut self, name: &Name) {
        let member = self.walk.own.iter().find(|member| member.name == name.text);
        let target = member.and_then(|member| member.target.clone());
        self.note(name.span, target);
    }

    fn target(&mut self, target: &'w ast::Target) {
        for name in names_of(target) {
            self.name(&name.text, name.span);
        }
        match target {
            ast::Target::Element(_, index) => self.exprs(index.iter().map(|index| &index.value)),
            ast::Target::Other(expr) => drop(self.expr(expr)),
            _ => {}
        }
    }

    fn assignment(&mut self, assignment: &'w ast::Assignment) {
        self.target(&assignment.target);
        self.expr(&assignment.value);
    }

    fn statements(&mut self, statements: &'w [Statement]) {
        for statement in statements {
            match statement {
                Statement::Equation(equation) => self.exprs([&equation.left, &equation.right]),
                Statement::Named(named) => {
                    let target = self.names.statement(self.walk.file, &named.name.text);
                    self.note(named.name.span, target);
                    self.statements(std::slice::from_ref(&named.statement));
                }
                Statement::Assert(assert) => {
                    self.exprs(assert.arguments.iter().map(|argument| &argument.value));
                }
                Statement::If(conditional) => {
                    for clause in &conditional.clauses {
                        self.expr(&clause.condition);
                        self.statements(&clause.items);
                    }
                    conditional.otherwise.iter().for_each(|items| self.statements(items));
                }
                Statement::Let(block) => {
                    self.definitions(block.span, &block.definitions, |this| {
                        this.statements(&block.items);
                    });
                }
                Statement::Assignment(assignment) => self.assignment(assignment),
                Statement::For(repeated) => {
                    self.expr(&repeated.range);
                    self.within(repeated.span, vec![&repeated.index], |this| {
                        this.name(&repeated.index.text, repeated.index.span);
                        this.statements(&repeated.statements);
                    });
                }
                Statement::Expression(expr) => drop(self.expr(expr)),
            }
        }
    }

    fn definitions(
        &mut self,
        span: Span,
        definitions: &'w [Statement],
        step: impl FnOnce(&mut Self),
    ) {
        let mut names = Vec::new();
        defined(definitions, &mut names);
        self.within(span, names, |this| {
            this.statements(definitions);
            step(this);
        });
    }

    fn exprs(&mut self, list: impl IntoIterator<Item = &'w Expr>) {
        for expr in list {
            self.expr(expr);
        }
    }

    /// The names of the arguments that a component takes are its members.
    fn arguments_of(&mut self, thing: &Thing<'w>, arguments: &'w [Argument]) {
        for argument in arguments {
            if let Some(name) = argument.name.as_ref().and_then(|path| path.names.first())
                && let Some((_, target)) = self.names.member_of(thing, &name.text)
            {
                self.note(name.span, target);
            }
            self.expr(&argument.value);
        }
    }

    /// Whether `let`, a loop, a function or the component itself defines a name.
    fn is_local(&self, name: &str) -> bool {
        let inside = self.walk.frames.iter().flatten().any(|other| other.text == name);
        inside || self.walk.own.iter().any(|member| member.name == name)
    }

    /// A single name.
    fn name(&mut self, text: &str, span: Span) -> Thing<'w> {
        let file = self.walk.file;
        for frame in self.walk.frames.iter().rev() {
            if let Some(first) = frame.iter().find(|name| name.text == text) {
                let target = at(file, first);
                self.note(span, Some(target));
                return Thing::Other;
            }
        }
        if self.walk.in_fault && FAULTS.iter().any(|(word, _)| *word == text) {
            self.note(span, Some(Target::Builtin(text.to_owned())));
            return Thing::Other;
        }
        let own = Rc::clone(&self.walk.own);
        if let Some(member) = own.iter().find(|member| member.name == text) {
            self.note(span, member.target.clone());
            return self.names.inside_of(member);
        }
        if let Some(function) = file.ast().functions.iter().find(|own| own.name.text == text) {
            self.note(span, Some(at(file, &function.name)));
            return Thing::Other;
        }
        if is_builtin(text) {
            self.note(span, Some(Target::Builtin(text.to_owned())));
            return Thing::Other;
        }
        self.outside(&Path { names: vec![Name { text: text.to_owned(), span }], span })
    }

    /// A path that begins outside of the component.
    fn outside(&mut self, path: &Path) -> Thing<'w> {
        let file = self.walk.file;
        let Some((thing, used)) = self.names.path(file, path) else { return Thing::Other };
        let first = &path.names[0];
        let mut alias = file.ast().imports.iter().filter_map(|import| import.alias.as_ref());
        let alias = alias.find(|alias| alias.text == first.text).map(|alias| alias.span);
        let whole = match &thing {
            Thing::Definition(found) => self.names.definition(*found),
            Thing::Enumeration(found, enumeration) => Some(at(*found, &enumeration.name)),
            Thing::Namespace(name) => Some(Target::Namespace(name.clone())),
            Thing::Part(_) | Thing::Node(_) | Thing::Item(..) | Thing::Other => {
                let functions = &file.ast().functions;
                let function = functions.iter().find(|own| own.name.text == first.text);
                function.map(|function| at(file, &function.name))
            }
        };
        for count in 1..=used {
            let name = &path.names[count - 1];
            let target = if count == used {
                whole.clone()
            } else {
                Some(Target::Namespace(self.names.qualified(file, &path.names[..count])))
            };
            if let (1, Some(alias), Some(target)) = (count, alias, &target) {
                let target = target.clone();
                self.walk.found.push(Occurrence { span: name.span, target, alias: Some(alias) });
            } else {
                self.note(name.span, target);
            }
        }
        path.names[used..].iter().fold(thing, |thing, name| self.field(&thing, name))
    }

    /// A name after a point.
    fn field(&mut self, thing: &Thing<'w>, name: &Name) -> Thing<'w> {
        let Some((inside, target)) = self.names.member_of(thing, &name.text) else {
            return Thing::Other;
        };
        self.note(name.span, target);
        inside
    }

    fn expr(&mut self, expr: &'w Expr) -> Thing<'w> {
        match &expr.kind {
            ExprKind::Name(name) => return self.name(name, expr.span),
            ExprKind::Field(object, name) => {
                if let Some(path) = expr.as_path()
                    && !self.is_local(&path.names[0].text)
                {
                    return self.outside(&path);
                }
                let thing = self.expr(object);
                return self.field(&thing, name);
            }
            ExprKind::Call(callee, arguments) => {
                let thing = self.expr(callee);
                self.arguments_of(&thing, arguments);
                return thing;
            }
            ExprKind::Paren(inner) => return self.expr(inner),
            ExprKind::Matrix(rows) => self.exprs(rows.iter().flatten()),
            ExprKind::Quantity(value, unit) => self.exprs([&**value, &**unit]),
            ExprKind::Fields(fields) => {
                let is_priority = |field: &&Argument| {
                    let last = field.name.as_ref().and_then(|path| path.names.last());
                    last.is_some_and(|name| name.text == "priority")
                };
                let fields = fields.iter().filter(|field| !is_priority(field));
                self.exprs(fields.map(|field| &field.value));
            }
            ExprKind::Cell(rows) => {
                self.exprs(rows.iter().flatten().map(|field| &field.value));
            }
            ExprKind::Unary(_, operand) | ExprKind::Transpose(operand) => {
                self.expr(operand);
            }
            ExprKind::Binary(_, left, right) => self.exprs([&**left, &**right]),
            ExprKind::Range { start, step, stop } => {
                self.exprs([Some(&**start), step.as_deref(), Some(&**stop)].into_iter().flatten());
            }
            ExprKind::If(conditional) => {
                for clause in &conditional.clauses {
                    self.expr(&clause.condition);
                    self.exprs(&clause.items);
                }
                self.exprs(conditional.otherwise.iter().flatten());
            }
            ExprKind::Let(block) => {
                self.definitions(block.span, &block.definitions, |this| this.exprs(&block.items));
            }
            ExprKind::Number(_)
            | ExprKind::Text(_)
            | ExprKind::All
            | ExprKind::Last
            | ExprKind::Reference
            | ExprKind::Placeholder
            | ExprKind::Missing => {}
        }
        Thing::Other
    }
}

/// Whether the language itself defines a name.
fn is_builtin(name: &str) -> bool {
    use rustscape::language::value::{function, time_operator};
    let equations = EQUATIONS.iter().any(|(other, _)| *other == name);
    equations || function(name).is_some() || time_operator(name).is_some()
}

/// Functions that exist only in equations, with what they do.
pub const EQUATIONS: [(&str, &str); 3] = [
    ("nozc", "a condition or value whose jumps are not searched for"),
    ("tablelookup", "interpolation in a table on a grid"),
    ("scatteredlookup", "interpolation between scattered points"),
];

/// Words with a meaning only in faults.
pub const FAULTS: [(&str, &str); 2] = [
    ("severity", "the size of the fault: 1, or from 0 to 1 while it grows"),
    ("frozen", "the value just before the fault began"),
];

impl Declared<'_> {
    /// Whether the file itself declares it, and no base.
    pub fn is_own(&self) -> bool {
        self.own
    }
}
