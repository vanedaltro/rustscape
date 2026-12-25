//! Giving something another name in all files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rustscape::language::model::File;
use rustscape::language::syntax::{Profile, Span, SyntaxKind, ast, parse};
use rustscape::{Diagnostic, Severity, verilog};

use crate::names::Target;
use crate::parts::is_unit;
use crate::snapshot::{Found, JOINED, Place, Snapshot, is_file, is_program, is_scape, path_in};
use crate::text::Text;
use crate::verilog::Sort;

/// What a new name changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Renaming {
    /// The places that get the new name, by path.
    pub edits: BTreeMap<String, Vec<Span>>,
    /// The new path of a file whose definition gets the name.
    pub moved: Option<(String, String)>,
}

/// What can be renamed at a place: its name there and what it stands for.
///
/// # Errors
///
/// Explains why it cannot.
pub fn prepare(files: &Snapshot, path: &str, offset: usize) -> Result<Found, String> {
    let found = files.at(path, offset).ok_or("there is no name here that can be changed")?;
    if found.alias.is_some() {
        return Ok(found);
    }
    match &found.target {
        Target::Builtin(name) => return Err(format!("`{name}` belongs to the language")),
        Target::Namespace(name) => {
            return Err(format!("`{name}` is a directory; rename that, and then its uses"));
        }
        Target::Declared(path, _) if is_unit(path) => {
            return Err("this belongs to a simulation unit".to_owned());
        }
        Target::Declared(path, _) if !is_file(path) => {
            return Err("this belongs to the built-in library".to_owned());
        }
        Target::Declared(..) => {}
    }
    if files.symbol(&found.target).is_some_and(|symbol| symbol.sort == Sort::Macro) {
        let reason = "macros can also be used in text that conditions leave out";
        return Err(format!("{reason}, so they cannot be renamed safely"));
    }
    Ok(found)
}

/// Finds all places that must change, and tries the new name.
///
/// # Errors
///
/// Explains why the name is not possible: if it is no name in one of the
/// languages, or if some name would mean something else after the change.
pub fn rename(files: &Snapshot, path: &str, offset: usize, name: &str) -> Result<Renaming, String> {
    let found = prepare(files, path, offset)?;
    if let Some(alias) = found.alias {
        return rename_alias(files, path, alias, name);
    }
    let target = &found.target;
    let old = files.name_of(target).ok_or("its declaration cannot be found")?;
    let mut renaming = Renaming::default();
    for (path, places) in files.references(target) {
        let text = files.text(&path).ok_or("a file has disappeared")?;
        for place in places.into_iter().filter(|place| place.alias.is_none()) {
            let written = &text.source()[place.span.start..place.span.end];
            if place.is_ambiguous || written != old {
                let line = text.source()[..place.span.start].matches('\n').count() + 1;
                let reason = "is also something else, because it comes from a macro";
                let reason = if place.is_ambiguous { reason } else { "is written differently" };
                return Err(format!("the name in line {line} of `{path}` {reason}"));
            }
            renaming.edits.entry(path.clone()).or_default().push(place.span);
        }
    }
    check_clear(files, &old, |_| true)?;
    let Target::Declared(declared, start) = target else { return Ok(renaming) };
    for path in renaming.edits.keys() {
        check_name(name, is_scape(path))?;
    }
    if name == old {
        return Ok(Renaming::default());
    }
    let main = files.files.file(declared).and_then(|file| file.ast().definition.as_ref());
    if main.is_some_and(|main| main.name().span.start == *start) {
        let new = moved(declared, name)?;
        // Where the case of letters does not count, a new spelling leads to the
        // same file.
        let real = |path: &str| std::fs::canonicalize(path).ok();
        let exists = Path::new(&new).exists() && real(&new) != real(declared);
        if files.text(&new).is_some() || exists {
            return Err(format!("there is already a file `{new}`"));
        }
        renaming.moved = Some((declared.clone(), new));
    }
    try_out(files, target, name, &renaming)?;
    Ok(renaming)
}

/// Another name that an import gives something is known only in its file.
fn rename_alias(files: &Snapshot, path: &str, alias: Span, name: &str) -> Result<Renaming, String> {
    check_name(name, true)?;
    let places = |files: &Snapshot| -> Vec<Found> {
        let Some(file) = files.files.file(path) else { return Vec::new() };
        let found = files.names().occurrences(file).into_iter();
        let found = found.filter(|found| found.alias.is_some_and(|a| a.start == alias.start));
        let found = found.map(|found| Found {
            span: found.span,
            target: found.target,
            alias: found.alias,
            is_ambiguous: false,
        });
        found.collect()
    };
    let spans: Vec<Span> = places(files).into_iter().map(|found| found.span).collect();
    let renaming = Renaming { edits: [(path.to_owned(), spans)].into(), moved: None };
    let text = files.text(path).ok_or("a file has disappeared")?;
    check_clear(files, &text.source()[alias.start..alias.end], |other| other == path)?;
    let new = files.with_changes(&texts(files, &renaming, name));
    let expected = shifted(&renaming.edits[path], name.len());
    let found: Vec<Span> = places(&new).into_iter().map(|found| found.span).collect();
    if found != expected {
        return Err(clash(name));
    }
    compare(files, &new, &renaming)?;
    Ok(renaming)
}

/// Refuses if a mistake in the syntax hides what a use of a name means, since
/// it would keep the old name.
fn check_clear(files: &Snapshot, old: &str, concerns: impl Fn(&str) -> bool) -> Result<(), String> {
    let mut places: BTreeSet<(String, usize)> = BTreeSet::new();
    let mut names = files.names();
    let own = files.files.files().filter(|file| {
        let is_own = !file.is_builtin() && file.interface().is_none() && concerns(file.path());
        is_own && file.mentions(old) && !file.parse().is_valid()
    });
    for file in own {
        let known: BTreeSet<usize> =
            names.occurrences(file).iter().map(|found| found.span.start).collect();
        let tokens = file.parse().tree().root().tokens();
        let uses = tokens.filter(|token| token.kind() == SyntaxKind::Ident && token.text() == old);
        let starts = uses.map(|token| token.span().start).filter(|start| !known.contains(start));
        places.extend(starts.map(|start| (file.path().to_owned(), start)));
    }
    for program in files.programs.values() {
        let unclear = program.unclear.iter().filter(|(path, _)| is_file(path) && concerns(path));
        let uses = unclear.filter(|(path, span)| {
            let text = &program.texts[path].source()[span.start..span.end];
            text.rsplit('.').next() == Some(old)
        });
        places.extend(uses.map(|(path, span)| (path.clone(), span.start)));
    }
    let Some((path, start)) = places.first() else { return Ok(()) };
    let text = files.text(path).ok_or("a file has disappeared")?;
    let line = text.source()[..*start].matches('\n').count() + 1;
    let reason = "is not understood because of a mistake in the syntax; correct that first";
    Err(format!("the name in line {line} of `{path}` {reason}"))
}

fn clash(name: &str) -> String {
    format!("`{name}` already has a meaning in one of the places")
}

/// The path of the file for a definition with another name.
fn moved(path: &str, name: &str) -> Result<String, String> {
    let path = Path::new(path);
    let ending = path.extension().and_then(|ending| ending.to_str()).unwrap_or("scape");
    let new = path.with_file_name(format!("{name}.{ending}"));
    new.to_str().map(ToOwned::to_owned).ok_or_else(|| "the path is not a text".to_owned())
}

/// Whether a text is a name in a language.
fn check_name(name: &str, scape: bool) -> Result<(), String> {
    let plain = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let fits = plain
        && if scape {
            let file = parse("name", &format!("component {name}\nend\n"), Profile::Native);
            let ast = file.ast();
            let found = ast.definition.as_ref().map(ast::Definition::name);
            file.is_valid() && found.is_some_and(|found| found.text == name)
        } else {
            let text = format!("module m; real {name}; endmodule\n");
            verilog::Project::new().source("name", text).parse().syntax_messages().is_empty()
        };
    let language = if scape { "Scape" } else { "Verilog-A" };
    fits.then_some(()).ok_or_else(|| format!("`{name}` cannot be a name in {language}"))
}

/// The places after a change, in a file where all given places get a text of
/// another length.
fn shifted(spans: &[Span], length: usize) -> Vec<Span> {
    let mut spans = spans.to_vec();
    spans.sort_by_key(|span| span.start);
    let mut removed = 0;
    let place = |(count, span): (usize, &Span)| {
        let start = span.start - removed + count * length;
        removed += span.end - span.start;
        Span::new(start, start + length)
    };
    spans.iter().enumerate().map(place).collect()
}

/// The new texts of all files that change.
fn texts(files: &Snapshot, renaming: &Renaming, name: &str) -> BTreeMap<String, Option<String>> {
    let mut result = BTreeMap::new();
    for (path, spans) in &renaming.edits {
        let mut spans = spans.clone();
        spans.sort_by_key(|span| std::cmp::Reverse(span.start));
        let text = files.text(path).unwrap_or_else(|| Text::new(""));
        let mut new = text.source().to_owned();
        for span in spans {
            new.replace_range(span.start..span.end, name);
        }
        result.insert(path.clone(), Some(new));
    }
    if let Some((from, to)) = &renaming.moved {
        let text = result.insert(from.clone(), None).flatten();
        result.insert(to.clone(), text);
    }
    result
}

/// Looks whether every name still means the same, and whether there are new
/// mistakes.
fn try_out(
    files: &Snapshot,
    target: &Target,
    name: &str,
    renaming: &Renaming,
) -> Result<(), String> {
    let mut new = files.with_changes(&texts(files, renaming, name));
    refresh(files, &mut new);
    // Two files or modules can define one name without a message as long as
    // nothing uses it.
    let several = |files: &Snapshot, name: &str| files.files.defining(name).nth(1).is_some();
    let mut names = new.files.files().map(File::name);
    if let Some(twice) = names.find(|name| several(&new, name) && !several(files, name)) {
        return Err(format!("there is already something called `{twice}`"));
    }
    let moved = |path: &String| match &renaming.moved {
        Some((from, to)) if from == path => to.clone(),
        _ => path.clone(),
    };
    let place = files.declaration(target).ok_or("its declaration cannot be found")?;
    let Place { path, start, .. } = place;
    let before = renaming.edits.get(&path).into_iter().flatten();
    let before: usize =
        before.filter(|span| span.start < start).map(|span| span.end - span.start).sum();
    let count = renaming.edits.get(&path).into_iter().flatten().filter(|s| s.start < start).count();
    let target = Target::Declared(moved(&path), start - before + count * name.len());
    let found: BTreeMap<String, Vec<Span>> = new
        .references(&target)
        .into_iter()
        .map(|(path, found)| {
            let found = found.into_iter().filter(|found| found.alias.is_none());
            (path, found.map(|found| found.span).collect::<Vec<Span>>())
        })
        .filter(|(_, found)| !found.is_empty())
        .collect();
    let expected: BTreeMap<String, Vec<Span>> = renaming
        .edits
        .iter()
        .map(|(path, spans)| (moved(path), shifted(spans, name.len())))
        .collect();
    if found != expected {
        return Err(clash(name));
    }
    compare(files, &new, renaming)
}

/// Gives the components the changed modules of a program.
fn refresh(old: &Snapshot, new: &mut Snapshot) {
    let changed = |key: &str| match (old.programs.get(key), new.programs.get(key)) {
        (Some(old), Some(new)) => !std::sync::Arc::ptr_eq(old, new),
        _ => false,
    };
    if changed(JOINED)
        && let Some(joined) = new.joined()
    {
        let modules = new.modules(&joined.files);
        new.files.set_foreign(vec![std::sync::Arc::new(modules)]);
    }
}

/// Refuses a change after which there are more mistakes.
fn compare(old: &Snapshot, new: &Snapshot, renaming: &Renaming) -> Result<(), String> {
    let errors = |list: Vec<Diagnostic>| -> Vec<Diagnostic> {
        list.into_iter().filter(|message| message.severity == Severity::Error).collect()
    };
    let changed = |path: &str| {
        let moved = renaming.moved.as_ref().is_some_and(|(_, to)| to == path);
        moved || renaming.edits.contains_key(path)
    };
    // Whatever the names say may be wrong now.
    let mut after = new.files.clone();
    let pending: BTreeSet<String> = after.pending().into_iter().collect();
    for path in &pending {
        if let Some(check) = after.check(path) {
            after.accept(check.run());
        }
    }
    let mut before = old.files.clone();
    for path in before.pending() {
        if let Some(check) = before.check(&path) {
            before.accept(check.run());
        }
    }
    let programs = |files: &Snapshot| -> Vec<Diagnostic> {
        let keys = files.programs.iter().filter(|(key, program)| {
            is_program(key) && program.texts.keys().any(|path| changed(path))
        });
        keys.flat_map(|(key, _)| files.project(std::slice::from_ref(key)).parse().check()).collect()
    };
    let mut before = errors(before.messages());
    before.extend(errors(programs(old)));
    let mut after = errors(after.messages());
    after.extend(errors(programs(new)));
    // Messages contain names, so those before and after differ in words. What
    // counts is whether a file has more of one kind.
    let kind = |message: &Diagnostic| {
        let path = message.labels.first().and_then(|(origin, _)| path_in(origin));
        let moved = renaming.moved.as_ref().filter(|(from, _)| path.as_ref() == Some(from));
        (message.code.clone(), moved.map(|(_, to)| to.clone()).or(path))
    };
    let mut known: BTreeMap<_, usize> = BTreeMap::new();
    for message in &before {
        *known.entry(kind(message)).or_default() += 1;
    }
    for message in &after {
        match known.get_mut(&kind(message)) {
            Some(count) if *count > 0 => *count -= 1,
            _ => return Err(format!("the change would cause a mistake: {}", message.message)),
        }
    }
    Ok(())
}
