//! What the names in a program in Verilog-A stand for.
//!
//! As in [`crate::names`], the syntax tree alone decides, so that there is an
//! answer in every module and also in programs with mistakes.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use rustscape::language::syntax::Span;
use rustscape::session::{self, Netlist, NetlistOptions};
use rustscape::verilog::syntax::{Element, Kind, Leaf, Node};
use rustscape::verilog::{self, FileId, Program, TokenKind};
use rustscape::{Diagnostic, Origin, Severity};

use crate::names::Target;
use crate::text::Text;

/// A program and its names.
#[derive(Debug, Default)]
pub struct Verilog {
    /// The files that were asked for, without those that they include.
    pub files: Vec<String>,
    /// The texts that it consists of, by path.
    pub texts: BTreeMap<String, Text>,
    /// Names with a meaning, by the path of the text and the place in it.
    pub occurrences: BTreeMap<String, BTreeMap<(usize, usize), Vec<Meaning>>>,
    /// What is declared, by its target.
    pub symbols: HashMap<Target, Symbol>,
    /// Whether an included file is missing.
    pub is_incomplete: bool,
    /// The other names, whose meaning is not certain, if there are mistakes in
    /// the grammar.
    pub unclear: Vec<(String, Span)>,
}

/// Whether messages of the reader leave it uncertain how a text is built. Files
/// that are not found matter little.
#[must_use]
pub fn is_damaged(messages: &[Diagnostic]) -> bool {
    messages.iter().any(|message| {
        let missing = ["unknown-file", "unknown-macro", "unreadable-file"];
        let code = message.code.as_deref().unwrap_or_default();
        message.severity == Severity::Error && !missing.contains(&code)
    })
}

/// What a name stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Meaning {
    /// Something in a program.
    Here(Target),
    /// A component of another language, by its full name.
    Outside(String),
    /// A port or parameter of such a component.
    Inside(String, String),
}

/// What kind of thing is declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sort {
    /// A module or paramset.
    Module,
    /// A connection point of a module.
    Port,
    /// A net inside a module.
    Net,
    /// A parameter.
    Parameter,
    /// A variable, also one that counts in a loop.
    Variable,
    /// A named branch.
    Branch,
    /// A function.
    Function,
    /// An instance of a module.
    Instance,
    /// A named block.
    Block,
    /// A nature or an attribute of one.
    Nature,
    /// A discipline.
    Discipline,
    /// A name for the potentials or flows of a nature.
    Access,
    /// A macro.
    Macro,
}

/// Something that is declared.
#[derive(Debug, Clone)]
pub struct Symbol {
    /// Its name.
    pub name: String,
    /// What it is.
    pub sort: Sort,
    /// Where the name is in the first declaration.
    pub path: String,
    /// The place in that text.
    pub span: Span,
    /// The declaration as text.
    pub detail: String,
    /// The attributes `desc` and `units` of the declaration.
    pub about: [Option<String>; 2],
    /// The module in which it is declared.
    pub module: Option<Target>,
}

/// Names that are visible in one part of a program.
#[derive(Debug, Default)]
struct Scope {
    parent: Option<usize>,
    names: HashMap<String, Known>,
}

#[derive(Debug, Clone)]
struct Known {
    target: Option<Target>,
    sort: Sort,
    /// The names inside, for blocks.
    inside: Option<usize>,
    /// The module, for an instance.
    module: Option<String>,
}

struct Reader<'p> {
    program: &'p Program,
    paths: HashMap<FileId, String>,
    scopes: Vec<Scope>,
    /// The scope that a node opens, by the place of the node.
    opened: HashMap<(u32, u32), usize>,
    /// The scopes of modules and paramsets, by name.
    modules: HashMap<String, usize>,
    found: Verilog,
}

/// The uppermost scope, with modules, natures and disciplines.
const TOP: usize = 0;

impl Verilog {
    /// Finds all names in a program.
    #[must_use]
    pub fn new(program: &Program) -> Self {
        let sources = program.syntax().sources();
        let mut paths = HashMap::new();
        let mut found = Self::default();
        for id in sources.ids() {
            let path = path_of(sources.name(id));
            let text = || Text::stored(sources.text_of(id));
            found.texts.entry(path.clone()).or_insert_with(text);
            if sources.included(id).is_none() && crate::snapshot::is_file(&path) {
                found.files.push(path.clone());
            }
            paths.insert(id, path);
        }
        let messages = program.syntax_messages();
        found.is_incomplete = messages.iter().any(|message| {
            matches!(message.code.as_deref(), Some("unknown-file" | "unreadable-file"))
        });
        let mut reader = Reader {
            program,
            paths,
            scopes: vec![Scope::default()],
            opened: HashMap::new(),
            modules: HashMap::new(),
            found,
        };
        let root = program.syntax().root();
        reader.declare_all(root, TOP, None);
        reader.visit(root, TOP);
        reader.definitions_of_macros();
        reader.macros();
        if is_damaged(&messages) {
            reader.found.unclear = reader.unclear();
        }
        reader.found
    }

    /// The target that is declared at a place that a message or an interface
    /// names.
    #[must_use]
    pub fn target_at(&self, origin: &Origin) -> Option<Target> {
        let Origin::Source { file, .. } = origin else { return None };
        let path = path_of(file);
        let offset = self.texts.get(&path)?.at_origin(origin)?;
        let here = self.meanings(&path, offset).find_map(|(_, meaning)| match meaning {
            Meaning::Here(target) => Some(target.clone()),
            _ => None,
        });
        // The place of a module is the word before its name.
        let is_module = self.texts[&path].source()[offset..]
            .split(|sign: char| !sign.is_ascii_alphanumeric())
            .next()
            .is_some_and(|word| word.ends_with("module"));
        here.or_else(|| {
            if !is_module {
                return None;
            }
            let modules = self.symbols.iter().filter(|(_, symbol)| {
                symbol.sort == Sort::Module && symbol.path == path && symbol.span.start > offset
            });
            let next = modules.min_by_key(|(_, symbol)| symbol.span.start);
            next.map(|(target, _)| target.clone())
        })
    }

    /// What the name at an offset of a text stands for, with its place. There
    /// are several answers if the text of a macro is used in several places.
    pub fn meanings(&self, path: &str, offset: usize) -> impl Iterator<Item = (Span, &Meaning)> {
        let names = self.occurrences.get(path);
        let before = names.and_then(|names| names.range(..=(offset, usize::MAX)).next_back());
        let around = before.filter(|((_, end), _)| offset <= *end);
        around.into_iter().flat_map(|((start, end), meanings)| {
            meanings.iter().map(|meaning| (Span::new(*start, *end), meaning))
        })
    }

    /// All names of a text with a meaning.
    pub fn names_in(&self, path: &str) -> impl Iterator<Item = (Span, &Meaning)> {
        let names = self.occurrences.get(path).into_iter().flatten();
        names.flat_map(|((start, end), meanings)| {
            meanings.iter().map(|meaning| (Span::new(*start, *end), meaning))
        })
    }

    /// The symbols that a module declares.
    pub fn inside<'v>(&'v self, module: &'v Target) -> impl Iterator<Item = &'v Symbol> {
        self.symbols.values().filter(move |symbol| symbol.module.as_ref() == Some(module))
    }

    /// The module whose text contains an offset: the last that begins before.
    #[must_use]
    pub fn module_at(&self, path: &str, offset: usize) -> Option<(&Target, &Symbol)> {
        let modules = self.symbols.iter().filter(|(_, symbol)| {
            symbol.sort == Sort::Module && symbol.path == path && symbol.span.start <= offset
        });
        modules.max_by_key(|(_, symbol)| symbol.span.start)
    }

    /// The module or paramset with a name.
    #[must_use]
    pub fn module(&self, name: &str) -> Option<(&Target, &Symbol)> {
        let mut symbols = self.symbols.iter();
        symbols.find(|(_, symbol)| symbol.sort == Sort::Module && symbol.name == name)
    }
}

/// A path as the front end writes it, in the spelling of the system.
#[must_use]
pub fn path_of(name: &str) -> String {
    if cfg!(windows) { name.replace('/', "\\") } else { name.to_owned() }
}

/// A project for a file with its include directories, or netlists among them, and
/// the texts that are not saved.
#[must_use]
pub fn project(
    files: &[String],
    directories: &[PathBuf],
    unsaved: &BTreeMap<String, Text>,
) -> verilog::Project {
    let project = files.iter().fold(verilog::Project::new(), verilog::Project::file);
    // Netlists are named one by one, like on the command line.
    let project = project.circuits(session::circuits(directories, &NetlistOptions::default()));
    let directories = directories.iter().filter(|path| !Netlist::is_netlist(path));
    let project = directories.fold(project, verilog::Project::include_directory);
    unsaved
        .iter()
        .fold(project, |project, (path, text)| project.unsaved(path.as_str(), text.source()))
}

fn sort_of(kind: Kind) -> Option<Sort> {
    Some(match kind {
        Kind::PortDeclaration => Sort::Port,
        Kind::NetDeclaration => Sort::Net,
        Kind::VariableDeclaration | Kind::GenvarDeclaration | Kind::EventDeclaration => {
            Sort::Variable
        }
        Kind::Parameter | Kind::SpecParameter => Sort::Parameter,
        Kind::BranchDeclaration => Sort::Branch,
        _ => return None,
    })
}

/// Whether a node has names of its own that are not seen outside of it.
fn opens(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Module
            | Kind::Paramset
            | Kind::Block
            | Kind::Fork
            | Kind::AnalogFunction
            | Kind::Function
            | Kind::Task
    )
}

/// The text without breaks and repeated spaces, up to a sensible length.
fn short(text: &str) -> String {
    const LENGTH: usize = 120;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.trim_end_matches(';').trim_end();
    match text.char_indices().nth(LENGTH) {
        Some((end, _)) => format!("{} ...", &text[..end]),
        None => text.to_owned(),
    }
}

impl<'p> Reader<'p> {
    /// The place of a token in its text, unless it was made by the compiler.
    fn place(&self, leaf: Leaf<'p>) -> Option<(String, Span)> {
        let tree = self.program.syntax();
        let token = tree.tokens().get(leaf.place().first as usize)?;
        let path = self.paths.get(&token.span.file)?;
        self.found.texts.get(path)?;
        let mark = usize::from(leaf.raw().len() > leaf.text().len());
        let span = Span::new(token.span.start as usize + mark, token.span.end as usize);
        Some((path.clone(), span))
    }

    /// All names without a meaning.
    fn unclear(&self) -> Vec<(String, Span)> {
        let tokens = self.program.syntax().tokens().iter().filter(|token| !token.replaced);
        let names = tokens.filter_map(|token| {
            let mark = match token.kind {
                TokenKind::Identifier => 0,
                TokenKind::EscapedIdentifier => 1,
                _ => return None,
            };
            let path = self.paths.get(&token.span.file)?;
            let span = Span::new(token.span.start as usize + mark, token.span.end as usize);
            let known = self.found.occurrences.get(path);
            let is_known = known.is_some_and(|known| known.contains_key(&(span.start, span.end)));
            (!is_known).then(|| (path.clone(), span))
        });
        names.collect()
    }

    fn note(&mut self, leaf: Leaf<'p>, meaning: Meaning) {
        if let Some((path, span)) = self.place(leaf) {
            self.note_at(path, span, meaning);
        }
    }

    fn note_at(&mut self, path: String, span: Span, meaning: Meaning) {
        let names = self.found.occurrences.entry(path).or_default();
        let list = names.entry((span.start, span.end)).or_default();
        if !list.contains(&meaning) {
            list.push(meaning);
        }
    }

    fn note_known(&mut self, leaf: Leaf<'p>, known: &Known) {
        if let Some(target) = &known.target {
            self.note(leaf, Meaning::Here(target.clone()));
        }
    }

    /// Adds a name to a scope. A name that is already there is declared in
    /// several parts, such as a port and its discipline.
    fn declare(
        &mut self,
        name: Leaf<'p>,
        (sort, node): (Sort, Node<'p>),
        scope: usize,
        about: &[Option<String>; 2],
    ) {
        let text = name.text().to_owned();
        // The arguments of functions are declared like ports.
        let of_module = self.modules.values().any(|inside| *inside == scope);
        let sort = if sort == Sort::Port && !of_module { Sort::Variable } else { sort };
        let place = self.place(name);
        let target = place.as_ref().map(|(path, span)| Target::Declared(path.clone(), span.start));
        let module = self.module_of(scope);
        let known = self.scopes[scope].names.entry(text.clone()).or_insert_with(|| Known {
            target: target.clone(),
            sort,
            inside: None,
            module: None,
        });
        if sort == Sort::Port {
            known.sort = Sort::Port;
        }
        let first = known.target.clone();
        let (Some(first), Some((path, span))) = (first, place) else { return };
        let detail = match sort {
            Sort::Module => format!("module {text}"),
            Sort::Block => format!("begin : {text}"),
            _ => short(&node.text()),
        };
        let symbol = self.found.symbols.entry(first).or_insert_with(|| Symbol {
            name: text,
            sort,
            path,
            span,
            detail: String::new(),
            about: [None, None],
            module,
        });
        if sort == Sort::Port {
            symbol.sort = Sort::Port;
        }
        // The last declaration says the most: the discipline of a port.
        if !detail.is_empty() && detail != symbol.name {
            symbol.detail = detail;
        }
        for (old, new) in symbol.about.iter_mut().zip(about) {
            if new.is_some() {
                old.clone_from(new);
            }
        }
    }

    /// The module that a scope belongs to.
    fn module_of(&self, mut scope: usize) -> Option<Target> {
        while let Some(parent) = self.scopes[scope].parent {
            if parent == TOP {
                let (name, _) = self.modules.iter().find(|(_, inside)| **inside == scope)?;
                return self.scopes[TOP].names.get(name)?.target.clone();
            }
            scope = parent;
        }
        None
    }

    fn open(&mut self, node: Node<'p>, parent: usize) -> usize {
        self.scopes.push(Scope { parent: Some(parent), names: HashMap::new() });
        let scope = self.scopes.len() - 1;
        self.opened.insert((node.place().first, node.place().last), scope);
        scope
    }

    /// Declares what a node contains, before any name is looked up.
    fn declare_all(&mut self, node: Node<'p>, scope: usize, module: Option<usize>) {
        let mut about = [None, None];
        for child in node.nodes() {
            if child.kind() == Kind::Attributes {
                about = described(child);
                continue;
            }
            self.declare_one(child, scope, module, &std::mem::take(&mut about));
        }
    }

    fn declare_one(
        &mut self,
        node: Node<'p>,
        scope: usize,
        module: Option<usize>,
        about: &[Option<String>; 2],
    ) {
        let kind = node.kind();
        if let Some(sort) = sort_of(kind) {
            for name in node.all(Kind::Declarator).filter_map(Node::name) {
                self.declare(name, (sort, node), scope, about);
            }
            return;
        }
        match kind {
            Kind::Port => {
                let own = node.child(Kind::Name).filter(|_| !node.has(".")).and_then(Node::name);
                if let Some(name) = own.or_else(|| node.name()) {
                    self.declare(name, (Sort::Port, node), scope, about);
                }
            }
            Kind::AliasParameter => {
                if let Some(name) = node.name() {
                    self.declare(name, (Sort::Parameter, node), scope, about);
                }
            }
            Kind::Nature | Kind::Discipline => self.nature(node, about),
            Kind::Instantiation => {
                let of = node.name();
                for instance in node.all(Kind::Instance) {
                    let Some(name) = instance.name() else { continue };
                    self.declare(name, (Sort::Instance, node), scope, about);
                    if let Some(known) = self.scopes[scope].names.get_mut(name.text()) {
                        known.module = of.map(|of| of.text().to_owned());
                    }
                }
            }
            kind if opens(kind) => {
                let sort = match kind {
                    Kind::Module | Kind::Paramset => Sort::Module,
                    Kind::Block | Kind::Fork => Sort::Block,
                    _ => Sort::Function,
                };
                let inside = self.open(node, scope);
                if let Some(name) = node.name() {
                    if sort == Sort::Module {
                        self.modules.entry(name.text().to_owned()).or_insert(inside);
                    }
                    self.declare(name, (sort, node), scope, about);
                    if sort == Sort::Function {
                        self.head_of(name, node);
                    }
                    if let Some(known) = self.scopes[scope].names.get_mut(name.text()) {
                        known.inside.get_or_insert(inside);
                    }
                }
                self.declare_all(node, inside, module.or(Some(inside)));
            }
            _ => self.declare_all(node, scope, module),
        }
    }

    /// A function shows only its head.
    fn head_of(&mut self, name: Leaf<'p>, node: Node<'p>) {
        let words = node.leaves().take_while(|leaf| !leaf.is(";"));
        let words: Vec<&str> = words.map(Leaf::text).collect();
        let target = self.place(name).map(|(path, span)| Target::Declared(path, span.start));
        if let Some(symbol) = target.and_then(|target| self.found.symbols.get_mut(&target)) {
            symbol.detail = words.join(" ");
        }
    }

    fn nature(&mut self, node: Node<'p>, about: &[Option<String>; 2]) {
        let sort = if node.kind() == Kind::Nature { Sort::Nature } else { Sort::Discipline };
        if let Some(name) = node.name() {
            self.declare(name, (sort, node), TOP, about);
        }
        let named = |wanted: &str| {
            let mut items = node.all(Kind::NatureItem);
            items.find(|item| item.leaves().next().is_some_and(|leaf| leaf.is(wanted)))
        };
        let units = named("units").and_then(|item| item.child(Kind::Text));
        let units = units.map(|text| text.text().trim_matches('"').to_owned());
        // `access = V;` makes `V` a name for the potentials.
        if let Some(name) = named("access").and_then(|item| item.child(Kind::Name)?.name()) {
            self.declare(name, (Sort::Access, node), TOP, &[None, units]);
            if let Some(place) = self.place(name) {
                let target = Target::Declared(place.0, place.1.start);
                if let Some(symbol) = self.found.symbols.get_mut(&target) {
                    let nature = node.name().map_or("", Leaf::text);
                    symbol.detail = format!("access function of the nature {nature}");
                }
            }
        }
    }

    fn lookup(&self, name: &str, mut scope: usize) -> Option<&Known> {
        loop {
            if let Some(known) = self.scopes[scope].names.get(name) {
                return Some(known);
            }
            scope = self.scopes[scope].parent?;
        }
    }

    /// Finds the meaning of the names in a node.
    fn visit(&mut self, node: Node<'p>, scope: usize) {
        let place = (node.place().first, node.place().last);
        let inside = opens(node.kind()).then(|| self.opened.get(&place).copied()).flatten();
        if inside.is_some()
            && let Some(name) = node.name()
        {
            self.single(name, scope);
        }
        let scope = inside.unwrap_or(scope);
        match node.kind() {
            Kind::Name => self.path(node, scope),
            Kind::Attribute | Kind::NatureItem | Kind::ParamsetAssignment | Kind::Error => {}
            Kind::Instantiation => return self.instantiation(node, scope),
            Kind::Paramset => {
                let base = node.leaves().filter(|leaf| leaf.is_name()).nth(1);
                if let Some(base) = base {
                    self.single(base, TOP);
                }
                for item in node.all(Kind::ParamsetAssignment) {
                    self.member(item, base.map(Leaf::text));
                }
            }
            kind if inside.is_none() && !matches!(kind, Kind::Port) => {
                for leaf in node.leaves().filter(|leaf| leaf.is_name()) {
                    self.single(leaf, scope);
                }
            }
            _ => {}
        }
        for child in node.nodes() {
            self.visit(child, scope);
        }
    }

    fn single(&mut self, leaf: Leaf<'p>, scope: usize) {
        if let Some(known) = self.lookup(leaf.text(), scope).cloned() {
            self.note_known(leaf, &known);
        }
    }

    /// A name with points, where the first part is an instance or a block.
    fn path(&mut self, node: Node<'p>, scope: usize) {
        let names = node.children().filter_map(|child| match child {
            Element::Leaf(leaf) if leaf.is_name() => Some(leaf),
            _ => None,
        });
        let mut names = names.collect::<Vec<_>>().into_iter();
        let Some(first) = names.next() else { return };
        let mut current = self.lookup(first.text(), scope).cloned();
        if let Some(known) = &current {
            self.note_known(first, known);
        }
        for name in names {
            let Some(known) = current.take() else { return };
            match (known.inside, &known.module) {
                (Some(inside), _) => {
                    current = self.scopes[inside].names.get(name.text()).cloned();
                }
                (None, Some(module)) => {
                    if let Some(inside) = self.modules.get(module) {
                        current = self.scopes[*inside].names.get(name.text()).cloned();
                    } else {
                        let meaning = Meaning::Inside(module.clone(), name.text().to_owned());
                        self.note(name, meaning);
                    }
                }
                (None, None) => return,
            }
            if let Some(known) = &current {
                self.note_known(name, known);
            }
        }
    }

    fn instantiation(&mut self, node: Node<'p>, scope: usize) {
        let module = node.name();
        if let Some(name) = module {
            match self.lookup(name.text(), TOP).cloned() {
                Some(known) => self.note_known(name, &known),
                None => self.note(name, Meaning::Outside(name.text().to_owned())),
            }
        }
        let module = module.map(Leaf::text);
        for child in node.nodes() {
            if child.kind() == Kind::Instance
                && let Some(name) = child.name()
            {
                self.single(name, scope);
            }
            for item in child.nodes() {
                if item.kind() == Kind::Connection {
                    self.member(item, module);
                }
                self.visit_inside(item, scope);
            }
        }
    }

    fn visit_inside(&mut self, node: Node<'p>, scope: usize) {
        for child in node.nodes() {
            self.visit(child, scope);
        }
        if node.kind() == Kind::Name {
            self.path(node, scope);
        }
    }

    /// `.name(value)`: a port or parameter of a module.
    fn member(&mut self, item: Node<'p>, module: Option<&str>) {
        let (Some(module), true, Some(name)) = (module, item.has("."), item.name()) else {
            return;
        };
        if let Some(inside) = self.modules.get(module) {
            let known = self.scopes[*inside].names.get(name.text()).cloned();
            if let Some(known) = known {
                self.note_known(name, &known);
            }
        } else if !self.scopes[TOP].names.contains_key(module) {
            self.note(name, Meaning::Inside(module.to_owned(), name.text().to_owned()));
        }
    }

    /// The definitions of macros, also of those that nothing uses.
    fn definitions_of_macros(&mut self) {
        const WORD: &str = "`define";
        let mut found = Vec::new();
        for (path, text) in &self.found.texts {
            for line in text.source().split_inclusive('\n') {
                let Some(rest) = line.trim_start().strip_prefix(WORD) else { continue };
                let name = rest.trim_start();
                if name.len() == rest.len() {
                    continue;
                }
                let end = name.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
                let name = &name[..end.unwrap_or(name.len())];
                // All of these are parts of one text.
                let start = name.as_ptr() as usize - text.source().as_ptr() as usize;
                if !name.is_empty() {
                    let span = Span::new(start, start + name.len());
                    found.push((path.clone(), span, short(line)));
                }
            }
        }
        for (path, span, detail) in found {
            let name = self.found.texts[&path].source()[span.start..span.end].to_owned();
            let target = Target::Declared(path.clone(), span.start);
            let place = path.clone();
            let about = [None, None];
            let sort = Sort::Macro;
            let symbol = Symbol { name, sort, path, span, detail, about, module: None };
            self.found.symbols.insert(target.clone(), symbol);
            self.note_at(place, span, Meaning::Here(target));
        }
    }

    /// The uses of macros. Those in text that conditions leave out are not
    /// known.
    fn macros(&mut self) {
        let tree = self.program.syntax();
        let sources = tree.sources();
        let mut seen = BTreeSet::new();
        for expansion in tree.expansions().iter() {
            let Some(defined) = expansion.defined else { continue };
            let place = |span: verilog::Span| {
                let path = self.paths.get(&span.file)?;
                let text = self.found.texts.get(path)?.source();
                let start = span.start as usize;
                // The use begins with a grave accent.
                let start = start + usize::from(text[start..].starts_with('`'));
                let whole = text[start..].starts_with(&*expansion.name);
                whole.then(|| (path.clone(), Span::new(start, start + expansion.name.len())))
            };
            let (Some((path, span)), used) = (place(defined), place(expansion.used)) else {
                continue;
            };
            let target = Target::Declared(path.clone(), span.start);
            if seen.insert(target.clone()) {
                let line = sources.text_of(defined.file)[span.start..].lines().next();
                let symbol = Symbol {
                    name: expansion.name.to_string(),
                    sort: Sort::Macro,
                    path: path.clone(),
                    span,
                    detail: format!("`define {}", short(line.unwrap_or_default())),
                    about: [None, None],
                    module: None,
                };
                self.found.symbols.insert(target.clone(), symbol);
                self.note_at(path, span, Meaning::Here(target.clone()));
            }
            if let Some((path, span)) = used {
                self.note_at(path, span, Meaning::Here(target));
            }
        }
    }
}

/// The texts of the attributes `desc` and `units`.
fn described(attributes: Node<'_>) -> [Option<String>; 2] {
    ["desc", "units"].map(|wanted| {
        let mut items = attributes.all(Kind::Attribute);
        let item = items.find(|item| item.leaves().next().is_some_and(|leaf| leaf.is(wanted)))?;
        let text = item.child(Kind::Text)?.text();
        Some(text.trim_matches('"').to_owned())
    })
}

/// The part of an escaped name such as `\pumps.gear` that names the definition
/// itself.
#[must_use]
pub fn last_part(span: Span, name: &str) -> Span {
    let start = name.rfind('.').map_or(0, |point| point + 1);
    Span::new(span.start + start, span.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Verilog {
        Verilog::new(&verilog::Project::new().source("/t.va", text).parse())
    }

    /// The line of the declaration that a name leads to, by its text and
    /// number.
    fn leads(verilog: &Verilog, name: &str, number: usize) -> Option<(Sort, usize)> {
        let text = verilog.texts[&path_of("/t.va")].source();
        let (offset, _) = text.match_indices(name).nth(number).unwrap();
        let (_, meaning) = verilog.meanings(&path_of("/t.va"), offset).next()?;
        let Meaning::Here(target) = meaning else { return None };
        let symbol = &verilog.symbols[target];
        let own = &verilog.texts[&symbol.path];
        Some((symbol.sort, own.source()[..symbol.span.start].lines().count()))
    }

    const PROGRAM: &str = "`include \"disciplines.vams\"
`define TWICE(x) (2*(x)*gain)
module top(a, b);
    inout a, b;
    electrical a, b;
    (* desc = \"a factor\", units = \"S\" *) parameter real gain = 1;
    part #(.size(gain)) first(.p(a), .n(b));
    \\pumps.gear #(.teeth(3)) other(.axis(a));
    analog function real square;
        input v; real v;
        square = v*v;
    endfunction
    analog begin : main
        real v;
        v = V(a, b);
        I(a, b) <+ `TWICE(square(v)) + first.size;
    end
endmodule
module part(p, n);
    inout electrical p, n;
    parameter real size = 1;
endmodule
";

    #[test]
    fn finds_declarations() {
        let verilog = read(PROGRAM);
        for (name, number, expected) in [
            ("a, b", 2, Some((Sort::Port, 3))),
            ("gain", 0, Some((Sort::Parameter, 6))),
            ("gain", 2, Some((Sort::Parameter, 6))),
            ("part #", 0, Some((Sort::Module, 19))),
            ("size", 0, Some((Sort::Parameter, 21))),
            ("p(a)", 0, Some((Sort::Port, 19))),
            ("first.", 0, Some((Sort::Instance, 7))),
            ("size;", 0, Some((Sort::Parameter, 21))),
            ("v*v", 0, Some((Sort::Variable, 10))),
            ("v =", 0, Some((Sort::Variable, 14))),
            ("v))", 0, Some((Sort::Variable, 14))),
            ("square(", 0, Some((Sort::Function, 9))),
            ("square =", 0, Some((Sort::Function, 9))),
            ("TWICE", 1, Some((Sort::Macro, 2))),
            ("pumps.gear", 0, None),
        ] {
            assert_eq!(leads(&verilog, name, number), expected, "{name} {number}");
        }
        assert!(matches!(leads(&verilog, "V(a", 0), Some((Sort::Access, _))));
        assert!(matches!(leads(&verilog, "electrical", 0), Some((Sort::Discipline, _))));
    }

    #[test]
    fn describes_what_is_declared() {
        let verilog = read(PROGRAM);
        let gain = verilog.symbols.values().find(|symbol| symbol.name == "gain").unwrap();
        assert_eq!(gain.about, [Some("a factor".to_owned()), Some("S".to_owned())]);
        assert_eq!(gain.detail, "parameter real gain = 1");
        let (target, _) = verilog.module("part").unwrap();
        let mut inside: Vec<&str> = verilog.inside(target).map(|s| s.name.as_str()).collect();
        inside.sort_unstable();
        assert_eq!(inside, ["n", "p", "size"]);
    }

    #[test]
    fn knows_what_belongs_to_other_languages() {
        let verilog = read(PROGRAM);
        let outside: Vec<&Meaning> = verilog
            .names_in(&path_of("/t.va"))
            .map(|(_, meaning)| meaning)
            .filter(|meaning| !matches!(meaning, Meaning::Here(_)))
            .collect();
        let name = "pumps.gear".to_owned();
        let inside = |member: &str| Meaning::Inside(name.clone(), member.to_owned());
        assert_eq!(outside, [&Meaning::Outside(name.clone()), &inside("teeth"), &inside("axis")]);
    }

    #[test]
    fn reads_damaged_programs() {
        for end in (0..PROGRAM.len()).filter(|end| PROGRAM.is_char_boundary(*end)).step_by(7) {
            read(&PROGRAM[..end]);
            read(&PROGRAM[end..]);
        }
    }
}
