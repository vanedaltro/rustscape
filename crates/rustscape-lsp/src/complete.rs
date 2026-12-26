//! What can be written at a place.

use rustscape::language::model::File;
use rustscape::language::syntax::ast::{Definition, MemberClass, Name, PartClass, Section};
use rustscape::language::syntax::{Profile, Span};
use rustscape::language::value::{functions, time_operators};
use rustscape::{ItemClass, Wants};
use serde_json::{Value, json};

use crate::hover::{UNITS, function_head, summary};
use crate::mechanism;
use crate::names::{Class, Declared, EQUATIONS, FAULTS, Names, Thing, sections};
use crate::snapshot::Snapshot;
use crate::verilog::{Sort, Verilog};

/// Kinds of proposals, with the numbers of the protocol.
mod kind {
    pub const METHOD: u32 = 2;
    pub const FUNCTION: u32 = 3;
    pub const FIELD: u32 = 5;
    pub const VARIABLE: u32 = 6;
    pub const CLASS: u32 = 7;
    pub const INTERFACE: u32 = 8;
    pub const MODULE: u32 = 9;
    pub const PROPERTY: u32 = 10;
    pub const UNIT: u32 = 11;
    pub const ENUM: u32 = 13;
    pub const KEYWORD: u32 = 14;
    pub const ENUM_MEMBER: u32 = 20;
    pub const CONSTANT: u32 = 21;
    pub const STRUCT: u32 = 22;
}

/// A list of proposals.
#[derive(Debug, Default)]
struct List(Vec<Value>);

impl List {
    fn add(&mut self, label: &str, kind: u32, detail: &str) {
        self.add_as(label, kind, detail, label, false);
    }

    fn add_as(&mut self, label: &str, kind: u32, detail: &str, text: &str, snippet: bool) {
        let mut item = json!({ "label": label, "kind": kind });
        if !detail.is_empty() {
            item["detail"] = detail.into();
        }
        if snippet {
            item["insertTextFormat"] = 2.into();
        }
        if text != label {
            item["insertText"] = text.into();
        }
        if !self.0.iter().any(|other| other["label"] == label) {
            self.0.push(item);
        }
    }

    fn words(&mut self, words: &[&str]) {
        for word in words {
            self.add(word, kind::KEYWORD, "");
        }
    }
}

/// Proposes texts for an offset of a file. `snippets` tells whether the editor
/// understands places to fill in.
#[must_use]
pub fn complete(files: &Snapshot, path: &str, offset: usize, snippets: bool) -> Vec<Value> {
    let mut list = List::default();
    let Some(text) = files.text(path) else { return list.0 };
    let before = &text.source()[..offset];
    if let Some(file) = files.files.file(path) {
        let place = Place::find(before, '%');
        let names = files.names();
        Scape { files, names, file, offset, snippets, list: &mut list }.at(&place);
    } else {
        let mut programs = files.programs.values();
        if let Some(program) = programs.find(|program| program.texts.contains_key(path)) {
            Outer { files, program, path, offset, list: &mut list }.at(&Place::find(before, '/'));
        }
    }
    list.0
}

/// What stands before the cursor.
#[derive(Debug, PartialEq, Eq)]
struct Place<'t> {
    /// Everything in the line before the word at the cursor.
    line: &'t str,
    /// In a comment.
    is_comment: bool,
    /// In a text in quotes.
    is_text: bool,
    /// The names before the last point, if the cursor is after `a.b.`.
    chain: Option<Vec<String>>,
    /// The names before each bracket that is still open, the innermost first,
    /// with the sign of the bracket. Nothing if there is no name.
    around: Vec<(char, Vec<String>)>,
}

/// How far back an open bracket is searched.
const FAR: usize = 4_000;

impl<'t> Place<'t> {
    fn find(before: &'t str, comment: char) -> Self {
        let line_start = before.rfind(['\n', '\r']).map_or(0, |end| end + 1);
        let line = &before[line_start..];
        let word = line.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
        let (is_text, is_comment) = in_quotes(line, comment);
        let mut place = Self { line: word, is_comment, is_text, chain: None, around: Vec::new() };
        if is_text || is_comment {
            return place;
        }
        let all = &before[..line_start + word.len()];
        let mut start = all.len().saturating_sub(FAR);
        while !all.is_char_boundary(start) {
            start += 1;
        }
        let all = &all[start..];
        // `.name = ` after a bracket in Verilog-A has nothing before the point.
        place.chain = all.strip_suffix('.').map(names_before);
        let mut depth = 0_usize;
        for (index, sign) in all.char_indices().rev() {
            match sign {
                ')' | ']' | '}' => depth += 1,
                '(' | '[' | '{' if depth == 0 => {
                    place.around.push((sign, names_before(&all[..index])));
                }
                '(' | '[' | '{' => depth -= 1,
                ';' if depth == 0 && comment == '/' => break,
                '\n' if depth == 0
                        && comment == '%'
                        && place.around.is_empty()
                        // Only within brackets does a statement go on.
                        && !all[..index].trim_end().ends_with([',', '(', '.']) =>
                {
                    break;
                }
                _ => {}
            }
        }
        place
    }
}

/// Whether the end of a line is in quotes or in a comment.
fn in_quotes(line: &str, comment: char) -> (bool, bool) {
    let mut quote = None;
    let mut last = ' ';
    let mut after_value = false;
    for sign in line.chars() {
        match quote {
            Some(open) if sign == open => {
                (quote, after_value) = (None, true);
            }
            Some(_) => {}
            None if sign == comment && (comment == '%' || last == '/') => return (false, true),
            // After a value, one quote transposes it.
            None if sign == '"' || sign == '\'' && !after_value && comment == '%' => {
                quote = Some(sign);
            }
            None => {
                after_value = sign.is_ascii_alphanumeric() || "_)]}'".contains(sign);
            }
        }
        last = sign;
    }
    (quote.is_some(), false)
}

/// The names with points between them at the end of a text. Indices are passed
/// over.
fn names_before(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = text.trim_end_matches([' ', '\t']);
    loop {
        while rest.ends_with(')') {
            let mut depth = 0_usize;
            let open = rest.char_indices().rev().find(|(_, sign)| {
                depth = match sign {
                    ')' => depth + 1,
                    '(' => depth - 1,
                    _ => depth,
                };
                depth == 0
            });
            let Some((open, _)) = open else { return Vec::new() };
            rest = &rest[..open];
        }
        let word = rest.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
        if word.len() == rest.len() {
            return Vec::new();
        }
        names.insert(0, rest[word.len()..].to_owned());
        match word.strip_suffix('.') {
            Some(before) => rest = before,
            None => return names,
        }
    }
}

fn as_names(names: &[String]) -> Vec<Name> {
    names.iter().map(|text| Name { text: text.clone(), span: Span::default() }).collect()
}

const SECTIONS: [&str; 14] = [
    "annotations",
    "branches",
    "components",
    "connections",
    "equations",
    "events",
    "faults",
    "inputs",
    "intermediates",
    "modecharts",
    "nodes",
    "outputs",
    "parameters",
    "variables",
];

const DOMAIN_SECTIONS: [&str; 5] =
    ["equations", "intermediates", "nodes", "parameters", "variables"];

/// Attributes in the header of a section with their values.
const ATTRIBUTES: [(&str, &[&str]); 10] = [
    ("Access", &["public", "protected", "private"]),
    ("ExternalAccess", &["modify", "observe", "none"]),
    ("Conversion", &["absolute", "relative"]),
    ("Event", &["true", "false"]),
    ("Initial", &["true", "false"]),
    ("Balancing", &["true", "false"]),
    ("Hidden", &["true", "false"]),
    ("Propagation", &["propagates", "blocks"]),
    ("Unit", &["any"]),
    ("Energy", &["stored", "lost", "power", "product", "rate", "none"]),
];

/// Which attributes a section or definition can have.
fn attributes_of(head: &str, in_domain: bool) -> &'static [&'static str] {
    match (head, in_domain) {
        ("component", _) => &["Hidden", "Propagation"],
        ("domain", _) => &["Hidden"],
        ("equations", _) => &["Initial"],
        ("parameters", false) => &["Access", "ExternalAccess", "Conversion", "Unit"],
        ("variables", true) => &["Balancing", "Energy"],
        ("variables", false) => &["Access", "ExternalAccess", "Event", "Conversion"],
        ("inputs" | "outputs", _) => &["Access", "ExternalAccess", "Conversion"],
        ("intermediates", false) => &["Access", "ExternalAccess", "Energy"],
        ("nodes" | "components" | "modecharts", false) => &["Access", "ExternalAccess"],
        _ => &[],
    }
}

/// Fields of the start value of a variable.
const FIELDS: [&str; 5] = ["value", "priority", "nominal", "imin", "imax"];

struct Scape<'s, 'l> {
    files: &'s Snapshot,
    names: Names<'s>,
    file: File<'s>,
    offset: usize,
    snippets: bool,
    list: &'l mut List,
}

impl Scape<'_, '_> {
    fn at(&mut self, place: &Place<'_>) {
        if place.is_comment {
            return;
        }
        if place.is_text {
            for (symbol, definition) in UNITS.symbols() {
                self.list.add(symbol, kind::UNIT, definition);
            }
            return;
        }
        let first = place.line.split_whitespace().next().unwrap_or_default();
        if first == "import" {
            return self.import(place);
        }
        if let Some(chain) = &place.chain {
            return self.after_point(chain);
        }
        let in_domain = matches!(&self.file.ast().definition, Some(Definition::Domain(_)));
        if let Some((bracket, before)) = place.around.first() {
            let after_equals = place.line.trim_end().ends_with('=');
            if let ('(', [head]) = (bracket, before.as_slice()) {
                let attributes = attributes_of(head, in_domain);
                let starts = first.trim_end_matches('(').starts_with(head.as_str());
                if !attributes.is_empty() && starts {
                    return self.attributes(place, attributes);
                }
            }
            if !after_equals {
                match bracket {
                    '(' if self.arguments(before) => return,
                    '{' => FIELDS.iter().for_each(|field| self.assigned(field, "")),
                    _ => {}
                }
            }
        } else if self.is_outside_of_sections() {
            return self.sections(in_domain, place.line.trim().is_empty());
        }
        if let Some(own) = mechanism::around(self.file, self.offset) {
            return self.item(place, own.class);
        }
        self.values(place.around.is_empty() && place.line.trim().is_empty());
    }

    /// Proposes `name = `.
    fn assigned(&mut self, name: &str, detail: &str) {
        self.list.add_as(name, kind::PROPERTY, detail, &format!("{name} = "), false);
    }

    fn attributes(&mut self, place: &Place<'_>, allowed: &[&str]) {
        let line = place.line.trim_end();
        if let Some(before) = line.strip_suffix('=') {
            let start = before.trim_end().rfind(|c: char| !c.is_ascii_alphanumeric());
            let name = &before.trim_end()[start.map_or(0, |start| start + 1)..];
            let values = ATTRIBUTES.iter().find(|(other, _)| *other == name);
            for value in values.map_or(&[][..], |(_, values)| *values) {
                self.list.add(value, kind::ENUM_MEMBER, "");
            }
            return;
        }
        for (name, values) in ATTRIBUTES.iter().filter(|(name, _)| allowed.contains(name)) {
            self.assigned(name, &values.join(", "));
        }
    }

    /// The names of the values that a component takes, if there is one before
    /// the bracket.
    fn arguments(&mut self, before: &[String]) -> bool {
        let Some(Thing::Definition(file)) = self.names.thing(self.file, &as_names(before)) else {
            return false;
        };
        if !matches!(&file.ast().definition, Some(Definition::Component(_)))
            && file.interface().is_none()
        {
            return false;
        }
        for member in self.names.members(file).iter() {
            let settable = matches!(
                member.class,
                Class::Member(MemberClass::Parameters | MemberClass::Variables)
            );
            if settable {
                self.assigned(member.name, &summary(member));
            }
        }
        true
    }

    /// A line in a section of a mechanism.
    fn item(&mut self, place: &Place<'_>, class: PartClass) {
        let (section, own) = mechanism::section_of(class);
        let line = place.line.trim_end();
        if place.around.is_empty() {
            if line.ends_with('=') {
                self.kinds(own);
            } else if line.is_empty() && class == PartClass::Ports {
                let members = self.names.members(self.file);
                let nodes = members.iter();
                for node in nodes.filter(|own| own.class == Class::Member(MemberClass::Nodes)) {
                    self.assigned(node.name, &summary(node));
                }
            } else if line.is_empty() {
                self.list.words(&["end"]);
            }
            return;
        }
        // The brackets of a shape are inside those of the contact.
        let kind = place.around.iter().find_map(|(bracket, before)| match before.as_slice() {
            [name] if *bracket == '(' => {
                mechanism::kind(section, name).or_else(|| mechanism::kind(mechanism::SHAPES, name))
            }
            _ => None,
        });
        let before = line.trim_end_matches('=').trim_end();
        let last = before.rfind(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        let last = &before[last.map_or(0, |at| at + 1)..];
        let settings = kind.map_or(&[][..], |word| &word.settings);
        if line.ends_with('=') {
            let own = settings.iter().find(|setting| setting.name == last);
            if own.is_some_and(|setting| matches!(setting.wants, Wants::Shape)) {
                return self.kinds(ItemClass::Shape);
            }
        } else if matches!(place.around.first(), Some(('(', _))) {
            for setting in settings {
                self.assigned(&setting.name, &setting.text);
            }
        }
        self.list.add("ground", kind::STRUCT, "what does not move");
        self.values(false);
    }

    fn kinds(&mut self, class: ItemClass) {
        for word in mechanism::kinds(class) {
            self.list.add(&word.name, kind::FUNCTION, &word.text);
        }
    }

    fn import(&mut self, place: &Place<'_>) {
        let namespace = place.chain.as_ref().map(|names| names.join("."));
        self.children(namespace.as_deref().unwrap_or_default());
        if namespace.is_some() {
            self.list.add_as("*", kind::KEYWORD, "all names in it", "*", false);
        }
    }

    /// The names in a namespace.
    fn children(&mut self, namespace: &str) {
        for name in self.files.files.children(namespace) {
            let full =
                if namespace.is_empty() { name.clone() } else { format!("{namespace}.{name}") };
            self.definition(&name, &full);
        }
    }

    /// Proposes a name that a file or directory defines.
    fn definition(&mut self, name: &str, full: &str) {
        let Some(file) = self.files.files.defining(full).next() else {
            return self.list.add(name, kind::MODULE, full);
        };
        let kind = match &file.ast().definition {
            Some(Definition::Domain(_)) => kind::INTERFACE,
            Some(Definition::Function(_)) => kind::FUNCTION,
            Some(Definition::Enumeration(_)) => kind::ENUM,
            _ => kind::CLASS,
        };
        self.list.add(name, kind, full);
    }

    fn after_point(&mut self, chain: &[String]) {
        if chain == ["priority"] {
            for name in ["high", "low", "none"] {
                self.list.add(name, kind::ENUM_MEMBER, "");
            }
        }
        match self.names.thing(self.file, &as_names(chain)) {
            Some(Thing::Part(file) | Thing::Node(file)) => {
                for member in self.names.members(file).iter() {
                    self.member(member);
                }
            }
            Some(Thing::Enumeration(_, enumeration)) => {
                for member in &enumeration.members {
                    let comment = member.comment.as_ref().map_or("", |comment| &comment.text);
                    self.list.add(&member.name.text, kind::ENUM_MEMBER, comment);
                }
            }
            Some(Thing::Namespace(name)) => self.children(&name),
            Some(Thing::Item(section, kind)) => {
                let word = mechanism::kind(section, kind);
                for (name, text) in word.iter().flat_map(|word| &word.results) {
                    self.list.add(name, kind::FIELD, text);
                }
            }
            Some(Thing::Definition(_) | Thing::Other) | None => {}
        }
    }

    fn member(&mut self, member: &Declared<'_>) {
        let kind = match member.class {
            Class::Member(MemberClass::Parameters) => kind::CONSTANT,
            Class::Member(MemberClass::Nodes) => kind::INTERFACE,
            Class::Member(MemberClass::Components) => kind::CLASS,
            Class::Chart => kind::ENUM,
            Class::Item(_) => kind::STRUCT,
            Class::Member(_) => kind::FIELD,
        };
        self.list.add(member.name, kind, &summary(member));
    }

    /// Whether the cursor is between the sections of the definition or before
    /// it.
    fn is_outside_of_sections(&self) -> bool {
        fn inside(sections: &[Section], offset: usize) -> bool {
            sections.iter().any(|section| {
                let span = match section {
                    Section::Members(block) => block.span,
                    Section::Mechanism(block) => block.span,
                    Section::Branches(block) => block.span,
                    Section::Connections(block) => block.span,
                    Section::Equations(block) => block.span,
                    Section::Events(block) => block.span,
                    Section::ModeCharts(block) => block.span,
                    Section::Faults(block) => block.span,
                    Section::Annotations(block) => block.span,
                    Section::Function(function) => function.span,
                    Section::If(conditional) => {
                        let clauses = conditional.clauses.iter().map(|clause| &clause.items);
                        let mut all = clauses.chain(&conditional.otherwise);
                        return all.any(|items| inside(items, offset));
                    }
                    Section::For(repeated) => return inside(&repeated.sections, offset),
                };
                span.start < offset && offset < span.end
            })
        }
        let ast = self.file.ast();
        let in_function = ast
            .functions
            .iter()
            .any(|function| function.span.start < self.offset && self.offset < function.span.end);
        let is_other = matches!(&ast.definition, Some(Definition::Function(_)));
        !inside(sections(self.file), self.offset) && !in_function && !is_other
    }

    fn sections(&mut self, in_domain: bool, at_start: bool) {
        if !at_start {
            return self.values(false);
        }
        let Some(definition) = &self.file.ast().definition else {
            self.list.words(&["component", "domain", "function", "import"]);
            if self.file.parse().profile() == Profile::Native {
                self.list.words(&["edition 2026", "enumeration", "mechanism"]);
            }
            return;
        };
        if self.offset <= definition.name().span.start {
            return self.list.words(&["import", "component", "domain", "mechanism"]);
        }
        let sections: &[&str] = if in_domain { &DOMAIN_SECTIONS } else { &SECTIONS };
        let parts = match definition {
            Definition::Component(own) if own.mechanism => &mechanism::PARTS[..],
            _ => &[],
        };
        let parts = parts.iter().map(|(section, ..)| section);
        let is_native = self.file.parse().profile() == Profile::Native;
        let sections = sections.iter().filter(|own| is_native || **own != "faults");
        for section in sections.chain(parts) {
            let text = format!("{section}\n\t$0\nend");
            let text = if self.snippets { text.as_str() } else { section };
            self.list.add_as(section, kind::KEYWORD, "section", text, self.snippets);
        }
        self.list.words(&["end", "if", "for"]);
    }

    /// Everything that can be part of an expression.
    fn values(&mut self, at_start: bool) {
        for name in self.names.local_names(self.file, self.offset) {
            self.list.add(&name.text, kind::VARIABLE, "defined here");
        }
        for member in self.names.members(self.file).iter() {
            self.member(member);
        }
        let ast = self.file.ast();
        for function in &ast.functions {
            self.list.add(&function.name.text, kind::FUNCTION, &function_head(function));
        }
        for enumeration in &ast.enumerations {
            self.list.add(&enumeration.name.text, kind::ENUM, "");
        }
        for import in &ast.imports {
            let path = import.path.text();
            if import.wildcard {
                self.children(&path);
            } else if let Some(name) = import.alias.as_ref().or(import.path.names.last()) {
                self.definition(&name.text, &path);
            }
        }
        self.children("");
        for function in functions() {
            self.list.add(function.name(), kind::FUNCTION, function.summary());
        }
        for operator in time_operators() {
            self.list.add(operator.name, kind::METHOD, operator.summary);
        }
        for (name, summary) in EQUATIONS {
            self.list.add(name, kind::METHOD, summary);
        }
        self.list.words(&["if", "else", "elseif", "end", "let", "in", "true", "false"]);
        let mut faults = sections(self.file).iter().filter_map(|section| match section {
            Section::Faults(block) => Some(block.span),
            _ => None,
        });
        if faults.any(|span| span.start < self.offset && self.offset <= span.end) {
            for (name, summary) in FAULTS {
                self.list.add(name, kind::METHOD, summary);
            }
            if at_start {
                self.list.words(&["fault", "parameters", "changes", "equations"]);
            }
        }
        if at_start {
            self.list.words(&["assert", "connect", "when", "elsewhen", "for", "mode", "modechart"]);
        }
    }
}

const VERILOG_WORDS: [&str; 45] = [
    "analog",
    "analysis",
    "begin",
    "branch",
    "case",
    "ddt",
    "ddx",
    "default",
    "discipline",
    "electrical",
    "else",
    "end",
    "endcase",
    "endfunction",
    "endgenerate",
    "endmodule",
    "exclude",
    "exp",
    "for",
    "from",
    "function",
    "generate",
    "genvar",
    "ground",
    "idt",
    "idtmod",
    "if",
    "inf",
    "inout",
    "input",
    "integer",
    "laplace_nd",
    "limexp",
    "ln",
    "localparam",
    "module",
    "output",
    "parameter",
    "real",
    "slew",
    "sqrt",
    "string",
    "transition",
    "while",
    "white_noise",
];

const SYSTEM_NAMES: [&str; 14] = [
    "$abstime",
    "$bound_step",
    "$debug",
    "$display",
    "$error",
    "$fatal",
    "$finish",
    "$limit",
    "$param_given",
    "$port_connected",
    "$simparam",
    "$strobe",
    "$temperature",
    "$vt",
];

struct Outer<'s, 'l> {
    files: &'s Snapshot,
    program: &'s Verilog,
    path: &'s str,
    offset: usize,
    list: &'l mut List,
}

impl Outer<'_, '_> {
    fn at(&mut self, place: &Place<'_>) {
        if place.is_comment || place.is_text {
            return;
        }
        if place.line.ends_with('`') {
            for symbol in self.program.symbols.values().filter(|s| s.sort == Sort::Macro) {
                self.list.add(&symbol.name, kind::CONSTANT, &symbol.detail);
            }
            self.list.words(&["include", "define", "ifdef", "ifndef", "else", "endif", "undef"]);
        } else if place.line.ends_with('$') {
            for name in SYSTEM_NAMES {
                self.list.add_as(name, kind::FUNCTION, "", &name[1..], false);
            }
        } else if let Some(chain) = &place.chain {
            self.after_point(place, chain);
        } else {
            self.names();
        }
        self.list.0.sort_by_cached_key(|item| item["label"].to_string());
    }

    /// The module of an instance, or the component from another language.
    fn inside(&mut self, module: &str, wanted: &[Sort]) {
        if let Some((target, _)) = self.program.module(module) {
            for symbol in self.program.inside(target).filter(|s| wanted.contains(&s.sort)) {
                self.list.add(&symbol.name, kind::PROPERTY, &symbol.detail);
            }
        } else if let Some(file) = self.files.component(module) {
            for member in self.files.names().members(file).iter() {
                let sort = match member.class {
                    Class::Member(MemberClass::Parameters) => Sort::Parameter,
                    Class::Member(MemberClass::Nodes) => Sort::Port,
                    _ => continue,
                };
                if wanted.contains(&sort) {
                    self.list.add(member.name, kind::PROPERTY, &summary(member));
                }
            }
        }
    }

    fn after_point(&mut self, place: &Place<'_>, chain: &[String]) {
        if let [.., name] = chain {
            let module = self.program.module_at(self.path, self.offset);
            let own = module.and_then(|(module, _)| {
                self.program.inside(module).find(|symbol| symbol.name == *name)
            });
            let own = own.filter(|symbol| symbol.sort == Sort::Instance);
            let of = own.map_or(name.clone(), |symbol| module_of(&symbol.detail));
            return self.inside(&of, &[Sort::Parameter]);
        }
        // `module #(.parameter(1)) instance(.port(net));`
        let Some(text) = self.files.text(self.path) else { return };
        let before = &text.source()[..self.offset];
        let start = before.rfind(';').map_or(0, |end| end + 1);
        let statement = before[start..].trim_start();
        let statement = statement.lines().rfind(|line| !line.trim_start().starts_with('`'));
        let all = before[start..].trim_start();
        let head = if all.contains('\n') { all } else { statement.unwrap_or_default() };
        let module = module_of(head);
        let in_parameters = matches!(place.around.first(), Some((_, names)) if names.is_empty());
        let wanted = if in_parameters { Sort::Parameter } else { Sort::Port };
        self.inside(&module, &[wanted]);
    }

    fn names(&mut self) {
        if let Some((module, _)) = self.program.module_at(self.path, self.offset) {
            for symbol in self.program.inside(module) {
                let kind = match symbol.sort {
                    Sort::Parameter => kind::CONSTANT,
                    Sort::Function => kind::FUNCTION,
                    Sort::Instance => kind::CLASS,
                    _ => kind::VARIABLE,
                };
                self.list.add(&symbol.name, kind, &symbol.detail);
            }
        }
        for symbol in self.program.symbols.values().filter(|symbol| symbol.module.is_none()) {
            let kind = match symbol.sort {
                Sort::Module => kind::CLASS,
                Sort::Discipline | Sort::Nature => kind::INTERFACE,
                Sort::Access => kind::FUNCTION,
                _ => continue,
            };
            self.list.add(&symbol.name, kind, &symbol.detail);
        }
        self.list.words(&VERILOG_WORDS);
    }
}

/// The first name of an instantiation, which is that of the module. An escaped
/// name can have points.
fn module_of(text: &str) -> String {
    let text = text.trim_start();
    match text.strip_prefix('\\') {
        Some(rest) => rest.split_whitespace().next().unwrap_or_default().to_owned(),
        None => text.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn finds_what_stands_before_the_cursor() {
        let place = Place::find("x = a.b(2, c(1)).de", '%');
        assert_eq!(place.chain, Some(names(&["a", "b"])));
        let place = Place::find("  r = lib.resistor(R = 1, v", '%');
        assert_eq!(place.around, [('(', names(&["lib", "resistor"]))]);
        assert_eq!(place.chain, None);
        assert!(Place::find("x = {1, 'k", '%').is_text);
        assert!(!Place::find("x = a' + b", '%').is_text);
        assert!(!Place::find("x = {1, 'm'} + b", '%').is_text);
        assert!(Place::find("x = 1; % it's", '%').is_comment);
        assert!(Place::find("x = 1; // no", '/').is_comment);
        assert!(!Place::find("x = 1 / n", '/').is_comment);
        assert_eq!(Place::find("f(a,\n  b", '%').around.len(), 1);
        assert_eq!(Place::find("f(a\nb", '%').around.len(), 0);
        assert_eq!(Place::find("part #(.", '/').chain, Some(Vec::new()));
    }

    #[test]
    fn survives_unmatched_brackets() {
        for text in [")", "a).", "(((", "))((", "a.)b", ".", "\u{e9}.", "a(\u{e9}).x"] {
            Place::find(text, '%');
            Place::find(text, '/');
        }
    }
}
