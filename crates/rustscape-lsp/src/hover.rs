//! What a name is, in a few lines of Markdown.

use std::fmt::Write;
use std::sync::LazyLock;

use rustscape::language::model::{Fact, File};
use rustscape::language::syntax::Span;
use rustscape::language::syntax::ast::{
    self, Comment, Definition, ExprKind, MemberClass, Name, PartClass, Section,
};
use rustscape::language::value::{function, time_operator};
use rustscape::units::Registry;

use crate::mechanism;
use crate::names::{Class, Declared, EQUATIONS, FAULTS, Target, names_of, sections};
use crate::parts::is_unit;
use crate::snapshot::{Snapshot, is_file};
use crate::verilog::{Sort, Symbol};

/// The units of the language.
pub static UNITS: LazyLock<Registry> = LazyLock::new(Registry::standard);

/// The most characters of a declaration that are shown.
const LONGEST: usize = 300;

/// Describes the name at an offset, with the place of the name.
#[must_use]
pub fn hover(files: &Snapshot, path: &str, offset: usize) -> Option<(Span, String)> {
    if let Some(found) = unit_at(files, path, offset) {
        return Some(found);
    }
    let found = files.at(path, offset)?;
    Some((found.span, describe(files, path, &found.target)?))
}

/// The unit in a text in quotes.
fn unit_at(files: &Snapshot, path: &str, offset: usize) -> Option<(Span, String)> {
    use rustscape::language::syntax::SyntaxKind;
    let file = files.files.file(path)?;
    let mut tokens = file.parse().tree().root().tokens();
    let token = tokens.find(|token| token.span().start <= offset && offset < token.span().end)?;
    if !matches!(token.kind(), SyntaxKind::SingleString | SyntaxKind::DoubleString) {
        return None;
    }
    let text = token.text().trim_matches(['\'', '"']);
    let unit = UNITS.parse(text).ok()?;
    let mut shown = format!("Unit `{text}`");
    let si = rustscape::units::Unit::si(unit.dimension());
    if si.to_string() != text {
        let _ = write!(shown, " = `{} {si}`", unit.scale());
        if unit.offset() != 0.0 {
            let _ = write!(shown, ", with zero at `{} {si}`", unit.offset());
        }
    }
    Some((token.span(), shown))
}

fn fenced(language: &str, text: &str) -> String {
    let text = match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{} ...", &text[..end]),
        None => text.to_owned(),
    };
    format!("```{language}\n{text}\n```")
}

/// Describes what a name in a file stands for.
#[must_use]
pub fn describe(files: &Snapshot, path: &str, target: &Target) -> Option<String> {
    match target {
        Target::Builtin(name) => builtin(name),
        Target::Namespace(name) => Some(fenced("scape", &format!("namespace {name}"))),
        Target::Declared(declared, start) => {
            if let Some(symbol) = files.symbol(target) {
                return Some(in_verilog(files, symbol));
            }
            let file = files.files.file(declared)?;
            in_scape(files, path, file, *start)
        }
    }
}

fn builtin(name: &str) -> Option<String> {
    if let Some(found) = function(name) {
        return Some(format!("{}\n\n{}", fenced("scape", found.usage()), found.summary()));
    }
    if let Some((usage, text)) = mechanism::describe(name) {
        return Some(format!("{}\n\n{text}", fenced("scape", &usage)));
    }
    let summary = time_operator(name).map(|found| found.summary);
    let summary = summary.or_else(|| {
        EQUATIONS
            .iter()
            .chain(&FAULTS)
            .find(|(other, _)| *other == name)
            .map(|(_, summary)| *summary)
    })?;
    Some(format!("{}\n\n{summary}", fenced("scape", name)))
}

fn in_verilog(files: &Snapshot, symbol: &Symbol) -> String {
    let mut shown = fenced("verilog", &symbol.detail);
    let module = symbol.module.as_ref().and_then(|module| files.name_of(module));
    if let (Some(module), false) = (module, symbol.sort == Sort::Module) {
        let _ = write!(shown, "\n\nin module `{module}`");
    }
    let [description, units] = &symbol.about;
    if let Some(description) = description {
        let _ = write!(shown, "\n\n{description}");
    }
    if let Some(units) = units {
        let _ = write!(shown, "\n\nUnit: `{units}`");
    }
    shown
}

fn comments(comments: &[Comment]) -> String {
    let lines = comments.iter().map(|comment| comment.text.as_str());
    lines.collect::<Vec<_>>().join("  \n")
}

/// The word for a member of a section.
#[must_use]
pub fn word(class: Class) -> &'static str {
    match class {
        Class::Chart => "mode chart",
        Class::Item(PartClass::Bodies) => "body",
        Class::Item(PartClass::Joints) => "joint",
        Class::Item(PartClass::Constraints) => "constraint",
        Class::Item(PartClass::Contacts) => "contact",
        Class::Item(PartClass::Ports) => "port",
        Class::Item(PartClass::Sensors) => "sensor",
        Class::Member(MemberClass::Parameters) => "parameter",
        Class::Member(MemberClass::Variables) => "variable",
        Class::Member(MemberClass::Inputs) => "input",
        Class::Member(MemberClass::Outputs) => "output",
        Class::Member(MemberClass::Nodes) => "node",
        Class::Member(MemberClass::Intermediates) => "intermediate",
        Class::Member(MemberClass::Components) => "component",
    }
}

fn in_scape<'s>(files: &'s Snapshot, path: &str, file: File<'s>, start: usize) -> Option<String> {
    let ast = file.ast();
    if let Some(definition) = &ast.definition
        && definition.name().span.start == start
    {
        return Some(definition_text(file, definition));
    }
    let table = files.names().members(file);
    let is_it = |member: &&Declared<'_>| {
        member.is_own() && matches!(&member.target, Some(Target::Declared(_, at)) if *at == start)
    };
    if let Some(member) = table.iter().find(is_it) {
        return Some(member_text(files, path, member));
    }
    for function in ast.functions.iter().chain(main_function(ast)) {
        if function.name.span.start == start {
            return Some(fenced("scape", &function_head(function)));
        }
    }
    let main = match &ast.definition {
        Some(Definition::Enumeration(enumeration)) => Some(enumeration),
        _ => None,
    };
    for enumeration in ast.enumerations.iter().chain(main) {
        if enumeration.name.span.start == start {
            return Some(fenced("scape", &format!("enumeration {}", enumeration.name.text)));
        }
        if let Some(member) = enumeration.members.iter().find(|m| m.name.span.start == start) {
            let text = file.parse().text(member.span).trim();
            let mut shown = fenced("scape", &format!("{}.{text}", enumeration.name.text));
            if let Some(comment) = &member.comment {
                let _ = write!(shown, "\n\n{}", comment.text);
            }
            return Some(shown);
        }
    }
    if let Some(fault) = fault_at(sections(file), start) {
        let shown = fenced("scape", &format!("fault {}", fault.name.text));
        return Some((shown + "\n\n" + &comments(&fault.description)).trim_end().to_owned());
    }
    if let Some(mode) = mode_at(sections(file), start) {
        return Some(fenced("scape", &format!("mode {mode}")));
    }
    let end = file.parse().tree().root().tokens().find(|token| token.span().start == start)?;
    let span = end.span();
    let mut shown = fenced("scape", &local_text(file, span));
    if let Some(fact) = files.files.facts(file.path()).name(span) {
        shown += &fact_text(fact, true);
    }
    Some(shown)
}

/// The definition of a name from `let` or a loop.
fn local_text(file: File<'_>, span: Span) -> String {
    let source = file.parse().tree().source();
    let rest = source[span.end..].lines().next().unwrap_or_default();
    let is_definition = rest.trim_start().starts_with('=') && !rest.trim_start().starts_with("==");
    let end = if is_definition { rest.find(['%', ';']).unwrap_or(rest.len()) } else { 0 };
    source[span.start..span.end + end].trim_end().to_owned()
}

fn main_function(file: &ast::File) -> Option<&ast::Function> {
    match &file.definition {
        Some(Definition::Function(function)) => Some(function),
        _ => None,
    }
}

/// How a function is called, such as `[a, b] = split(x)`.
#[must_use]
pub fn function_head(function: &ast::Function) -> String {
    let list = |names: &[Name]| -> String {
        names.iter().map(|name| name.text.as_str()).collect::<Vec<_>>().join(", ")
    };
    let outputs = match function.outputs.as_slice() {
        [one] => one.text.clone(),
        several => format!("[{}]", list(several)),
    };
    format!("function {outputs} = {}({})", function.name.text, list(&function.inputs))
}

fn definition_text(file: File<'_>, definition: &Definition) -> String {
    let mut shown = match definition {
        Definition::Component(component) => {
            let base = component.base.as_ref().map(|base| format!(" < {}", base.path.text()));
            let word = if component.mechanism { "mechanism" } else { "component" };
            let head = format!("{word} {}{}", file.name(), base.unwrap_or_default());
            fenced("scape", &head) + "\n\n" + &comments(&component.description)
        }
        Definition::Domain(domain) => {
            fenced("scape", &format!("domain {}", file.name()))
                + "\n\n"
                + &comments(&domain.description)
        }
        Definition::Function(function) => {
            fenced("scape", &function_head(function)) + "\n\n" + &comments(&function.description)
        }
        Definition::Enumeration(own) => {
            fenced("scape", &format!("enumeration {}", file.name()))
                + "\n\n"
                + &comments(&own.description)
        }
    };
    if is_unit(file.path()) {
        shown += "\n\nfrom a simulation unit";
    } else if !is_file(file.path()) {
        shown += "\n\nfrom the built-in library";
    }
    shown.trim_end().to_owned()
}

fn member_text(files: &Snapshot, path: &str, member: &Declared<'_>) -> String {
    let word = word(member.class);
    let file = member.file;
    let mut shown = match member.member {
        Some(declaration) => {
            fenced("scape", &format!("{word} {}", file.parse().text(declaration.span).trim()))
        }
        None => fenced("scape", &format!("{word} {}", member.name)),
    };
    let _ = write!(shown, "\n\nin `{}`", file.name());
    if let Some(comment) = member.member.and_then(|member| member.comment.as_ref())
        && !comment.text.is_empty()
    {
        let _ = write!(shown, ": {}", comment.text);
    }
    // In a component that extends another, it can have another value.
    let user = files.files.file(path).filter(|user| {
        let table = files.names().members(*user);
        table.iter().any(|other| other.target == member.target)
    });
    let known = files.files.facts(user.unwrap_or(file).path());
    let changes = matches!(
        member.class,
        Class::Member(MemberClass::Variables | MemberClass::Inputs | MemberClass::Outputs)
    );
    if let Some(fact) = known.member(member.name) {
        shown += &fact_text(fact, !changes);
    } else if let Some(unit) = declared_unit(member) {
        let _ = write!(shown, "\n\nUnit: `{unit}`");
    }
    shown
}

/// The unit that is written in a declaration, for files that cannot be
/// understood completely.
fn declared_unit(member: &Declared<'_>) -> Option<String> {
    let mut value = member.member?.value.as_ref()?;
    if let ExprKind::Fields(fields) = &value.kind {
        let is_value =
            |field: &&ast::Argument| field.name.as_ref().is_some_and(|name| name.text() == "value");
        value = &fields.iter().find(is_value)?.value;
    }
    match &value.kind {
        ExprKind::Quantity(_, unit) => match &unit.kind {
            ExprKind::Text(unit) => Some(unit.clone()),
            _ => None,
        },
        _ => None,
    }
}

fn fact_text(fact: &Fact, with_value: bool) -> String {
    let mut shown = String::new();
    if let Some(unit) = &fact.unit {
        let unit = unit.to_string();
        let _ = match unit.as_str() {
            "1" => write!(shown, "\n\nUnit: none"),
            unit => write!(shown, "\n\nUnit: `{unit}`"),
        };
    }
    if fact.size.iter().any(|size| *size != 1) {
        let size = fact.size.iter().map(ToString::to_string).collect::<Vec<_>>().join("x");
        let _ = write!(shown, "\n\nSize: {size}");
    }
    if let (true, Some(value)) = (with_value, &fact.value) {
        let _ = write!(shown, "\n\nValue: `{value}`");
    }
    shown
}

fn mode_at(sections: &[Section], start: usize) -> Option<&str> {
    sections.iter().find_map(|section| match section {
        Section::ModeCharts(block) => {
            let mut modes = block.items.iter().flat_map(|chart| &chart.modes);
            modes.find(|mode| mode.name.span.start == start).map(|mode| mode.name.text.as_str())
        }
        Section::If(conditional) => {
            let clauses = conditional.clauses.iter().map(|clause| &clause.items);
            let mut all = clauses.chain(&conditional.otherwise);
            all.find_map(|items| mode_at(items, start))
        }
        _ => None,
    })
}

fn fault_at(sections: &[Section], start: usize) -> Option<&ast::Fault> {
    sections.iter().find_map(|section| match section {
        Section::Faults(block) => block.items.iter().find(|own| own.name.span.start == start),
        _ => None,
    })
}

/// A line about a member for lists.
#[must_use]
pub fn summary(member: &Declared<'_>) -> String {
    let declaration = member.member.map(|declared| member.file.parse().text(declared.span).trim());
    let names = member.member.map_or(0, |member| names_of(&member.target).len());
    match declaration.and_then(|text| text.lines().next()).filter(|_| names == 1) {
        Some(text) => format!("{} {text}", word(member.class)),
        None => word(member.class).to_owned(),
    }
}
