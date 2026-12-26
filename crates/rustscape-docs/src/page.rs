//! The pages of a package.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape_diagram::Diagram;
use rustscape_ir::{Diagnostic, Mechanics, Origin, Severity};
use rustscape_lang::model::{Listing, Project};
use rustscape_lang::syntax::ast::{Comment, Definition, MemberClass};

use crate::example::Example;
use crate::links::{Found, Places, anchor, headings, in_line, links};
use crate::part::{Content, Excerpt, Part, Row, area, is_public};

const NOTE: &str = "<!-- Made by `rustscape doc`. Change the source of the package instead. -->";

/// The largest file beside the guides, such as a picture.
const LARGEST: u64 = 16 << 20;

/// Where the parts of a package are and what it says about itself.
#[derive(Debug, Clone, Default)]
pub struct Package {
    /// The name.
    pub name: String,
    /// The version.
    pub version: String,
    /// What it is for, in one sentence.
    pub description: Option<String>,
    /// The licence.
    pub license: Option<String>,
    /// The directory with its models, or a single model file.
    pub models: PathBuf,
    /// The directory with its examples, which may not exist.
    pub examples: Option<PathBuf>,
    /// The directory with its guides, which may not exist.
    pub guides: Option<PathBuf>,
    /// The directories with the models of packages that it needs.
    pub libraries: Vec<PathBuf>,
    /// The names of these packages with their versions.
    pub needs: Vec<String>,
    /// What knows the words for mechanisms, if models can contain some.
    pub mechanics: Option<Arc<dyn Mechanics>>,
}

/// The files of the documentation, and what is wrong with it.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct Pages {
    /// The content by path, with `/` between its parts.
    pub files: BTreeMap<String, Vec<u8>>,
    /// Errors, such as broken links and examples with other results, and
    /// warnings, such as parameters without a description.
    pub messages: Vec<Diagnostic>,
    /// Addresses in links, which nobody has looked at.
    pub addresses: BTreeSet<String>,
}

impl Pages {
    /// Whether there are errors.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.messages.iter().any(|message| message.severity == Severity::Error)
    }
}

/// Keeps characters of plain text from being read as marks. Code between
/// backticks stays as it is, because nothing in it is a mark.
fn plain(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let marks = rest.len() - rest.trim_start_matches('`').len();
        if marks > 0 {
            let end = code_end(rest, marks).unwrap_or(marks);
            // A table ends its cells even in code.
            result.push_str(&rest[..end].replace('|', "\\|"));
            rest = &rest[end..];
            continue;
        }
        if matches!(letter, '*' | '_' | '<' | '>' | '|' | '[' | ']' | '\\' | '#') {
            result.push('\\');
        }
        result.push(letter);
        rest = &rest[letter.len_utf8()..];
    }
    result
}

/// Where code ends that begins with a number of backticks: after as many of
/// them.
fn code_end(text: &str, marks: usize) -> Option<usize> {
    let mut at = marks;
    while let Some(next) = text[at..].find('`') {
        let start = at + next;
        let count = text[start..].len() - text[start..].trim_start_matches('`').len();
        at = start + count;
        if count == marks {
            return Some(at);
        }
    }
    None
}

/// The names of headings with these titles on one page.
fn anchors<'t>(titles: impl Iterator<Item = &'t str>) -> Vec<String> {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    let number = |title| {
        let name = anchor(title);
        let count = count.entry(name.clone()).or_insert(0);
        *count += 1;
        if *count == 1 { name } else { format!("{name}-{}", *count - 1) }
    };
    titles.map(number).collect()
}

/// Text as code, also within a table.
fn code(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match (text.is_empty(), text.contains('`')) {
        (true, _) => String::new(),
        (_, true) => plain(&text),
        _ => format!("`{}`", text.replace('|', "\\|")),
    }
}

/// A text and where its lines are in a file.
struct Origins<'a> {
    file: &'a str,
    text: &'a str,
}

impl Origins<'_> {
    fn at(&self, offset: usize) -> Origin {
        let before = &self.text[..offset];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().map_or(0, |line| line.chars().count()) + 1;
        let number = |value| u32::try_from(value).unwrap_or(u32::MAX);
        Origin::Source { file: self.file.into(), line: number(line), column: number(column) }
    }
}

struct Writer<'a> {
    places: Places,
    pages: &'a mut Pages,
}

impl Writer<'_> {
    /// The target of a link as it is on the page, or nothing if it leads to
    /// something without a page.
    fn target(&mut self, from: &str, target: &str, origin: &Origin) -> Option<String> {
        match self.places.find(from, target) {
            Ok(Found::Address) => {
                self.pages.addresses.insert(target.to_owned());
                Some(target.to_owned())
            }
            Ok(Found::Local(target)) => Some(target),
            Ok(Found::Other) => None,
            Err(why) => {
                let text = format!("the link to `{target}` is broken: {why}");
                let error = Diagnostic::error("broken-link", text).at(origin, "this link");
                self.pages.messages.push(error);
                Some(target.to_owned())
            }
        }
    }

    /// A line of a description with its links.
    fn prose(&mut self, text: &str, origin: &Origin) -> String {
        let mut result = String::new();
        let mut last = 0;
        for link in in_line(text) {
            // The brackets with the text of the link lie before its target.
            let before = &text[last..link.start];
            let own = before.trim_end_matches('<').strip_suffix("](");
            let Some((words, label)) = own.and_then(|own| own.rsplit_once('[')) else { continue };
            result.push_str(&plain(words));
            let label = plain(label);
            let _ = match self.target("", &text[link.start..link.end], origin) {
                Some(target) => write!(result, "[{label}]({target})"),
                None => write!(result, "{label}"),
            };
            last = link.end + text[link.end..].find(')').map_or(0, |end| end + 1);
        }
        result.push_str(&plain(&text[last..]));
        result
    }

    /// Paragraphs of comments; an empty comment separates them.
    fn description(&mut self, part: &Part, page: &mut String) {
        let mut open = false;
        for Comment { text, span } in part.description {
            if text.trim().is_empty() {
                open = false;
                continue;
            }
            let origin = part.listing.parse.origin(*span);
            let (named, rest) = ["Assumptions:", "Equations:"]
                .iter()
                .find_map(|name| Some((Some(*name), text.strip_prefix(name)?)))
                .unwrap_or((None, text));
            page.push_str(if open && named.is_none() { "\n" } else { "\n\n" });
            if let Some(name) = named {
                let _ = write!(page, "**{name}** ");
            }
            let line = self.prose(rest.trim(), &origin);
            page.push_str(&line);
            open = true;
        }
        page.push('\n');
    }

    /// The name of a component or domain with a link, if it has a page.
    fn name(&self, name: &str) -> String {
        match self.places.parts.get(name) {
            Some((page, heading)) => format!("[`{name}`]({page}#{heading})"),
            None => code(name),
        }
    }

    fn table(&self, page: &mut String, heads: [&str; 4], rows: &[Row]) {
        if rows.is_empty() {
            return;
        }
        let shown = [true, !heads[1].is_empty(), !heads[2].is_empty(), true];
        let mut line = |cells: [String; 4]| {
            let cells = cells.iter().zip(shown).filter(|(_, shown)| *shown);
            let cells: Vec<&str> = cells.map(|(cell, _)| cell.as_str()).collect();
            let _ = writeln!(page, "| {} |", cells.join(" | "));
        };
        line(heads.map(str::to_owned));
        line([(); 4].map(|()| "---".to_owned()));
        for Row { name, value, kind, choices, text } in rows {
            let mut kind = if kind == "any" { "any".to_owned() } else { self.name(kind) };
            if !choices.is_empty() {
                let choices: Vec<String> = choices.iter().map(|choice| code(choice)).collect();
                let _ = write!(kind, ": {}", choices.join(", "));
            }
            line([code(name), code(value), kind, plain(text)]);
        }
    }

    fn component(&mut self, page: &mut String, part: &Part) {
        let Content::Component { ports, parameters, variables, parts, faults, equations } =
            &part.content
        else {
            return;
        };
        for (class, title, of) in [
            (MemberClass::Nodes, "Node", "Domain"),
            (MemberClass::Inputs, "Input", "Unit"),
            (MemberClass::Outputs, "Output", "Unit"),
        ] {
            let own: Vec<Row> =
                ports.iter().filter(|(own, _)| *own == class).map(|(_, row)| row.clone()).collect();
            if !own.is_empty() {
                page.push('\n');
                self.table(page, [title, "", of, "Meaning"], &own);
            }
        }
        for (rows, heads) in [
            (parameters, ["Parameter", "Default", "Unit", "Meaning"]),
            (variables, ["Variable", "Start", "Unit", "Meaning"]),
            (parts, ["Part", "", "Component", "Meaning"]),
            (faults, ["Fault", "Default", "Unit", "Meaning"]),
        ] {
            if !rows.is_empty() {
                page.push('\n');
                self.table(page, heads, rows);
            }
        }
        for Excerpt { from, text } in equations {
            let own = from == part.listing.name;
            let origin = if own { String::new() } else { format!(" from {}", self.name(from)) };
            let _ = write!(page, "\nEquations{origin}:\n\n```scape\n{text}\n```\n");
        }
    }

    fn part(&mut self, page: &mut String, part: &Part, diagram: Option<&str>) {
        let _ = write!(page, "\n## `{}`", part.short());
        self.description(part, page);
        if let Some(path) = diagram {
            let _ = writeln!(page, "\n![Parts and connections of `{}`]({path})", part.short());
        }
        match &part.content {
            Content::Component { .. } => self.component(page, part),
            Content::Domain { potentials, flows, parameters } => {
                for (rows, heads) in [
                    (potentials, ["Potential", "", "Unit", "Meaning"]),
                    (flows, ["Flow", "", "Unit", "Meaning"]),
                    (parameters, ["Parameter", "Default", "Unit", "Meaning"]),
                ] {
                    if !rows.is_empty() {
                        page.push('\n');
                        self.table(page, heads, rows);
                    }
                }
            }
            Content::Enumeration(rows) => {
                page.push('\n');
                self.table(page, ["Choice", "Value", "", "Meaning"], rows);
            }
            Content::Function(signature) => {
                let _ = write!(page, "\n```scape\n{signature}\n```\n");
            }
        }
    }

    /// Copies a guide and corrects links to definitions.
    fn guide(&mut self, path: &str, file: &str, text: &str) -> String {
        let origins = Origins { file, text };
        let mut result = String::with_capacity(text.len());
        let mut last = 0;
        for link in links(text) {
            let own = &text[link.start..link.end];
            result.push_str(&text[last..link.start]);
            let target = self.target(path, own, &origins.at(link.start));
            // Something without a page still has a name.
            result.push_str(target.as_deref().unwrap_or("#"));
            last = link.end;
        }
        result.push_str(&text[last..]);
        result
    }
}

/// The files below a directory with their paths, without hidden ones.
fn files(root: &Path) -> Result<Vec<(String, PathBuf)>, Diagnostic> {
    let mut found = Vec::new();
    let mut pending = vec![(String::new(), root.to_owned())];
    while let Some((inner, directory)) = pending.pop() {
        let failed = |problem: std::io::Error| {
            let text = format!("cannot read `{}`: {problem}", directory.display());
            Diagnostic::error("unreadable", text)
        };
        for entry in std::fs::read_dir(&directory).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            // Links could lead in circles or out of the package.
            let kind = entry.file_type().map_err(failed)?;
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let own = if inner.is_empty() { name } else { format!("{inner}/{name}") };
            if kind.is_dir() {
                pending.push((own, entry.path()));
            } else {
                found.push((own, entry.path()));
            }
        }
    }
    found.sort();
    Ok(found)
}

fn is_guide(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|ending| ending.eq_ignore_ascii_case("md"))
}

/// The files of the guides: the path in the pages, the path on this computer
/// and the content.
type Guides = Vec<(String, String, Vec<u8>)>;

impl Package {
    fn project(&self) -> Project {
        let project = match &self.mechanics {
            Some(mechanics) => Project::new().mechanics(Arc::clone(mechanics)),
            None => Project::new(),
        };
        self.libraries.iter().fold(project.root(&self.models), Project::root)
    }

    /// Writes all pages, checks all links and runs all examples.
    ///
    /// # Errors
    ///
    /// Fails if the models have errors or a file cannot be read. What is wrong
    /// with the documentation is in [`Pages::messages`].
    pub fn pages(&self) -> Result<Pages, Vec<Diagnostic>> {
        let project = self.project();
        let own = Project::new().root(&self.models);
        let names: BTreeSet<&str> =
            own.listings().filter(|own| !own.builtin).map(|own| own.name).collect();
        let mut pages = Pages::default();
        let (mut parts, mut errors) = (Vec::new(), Vec::new());
        for listing in project.listings().filter(|listing| names.contains(listing.name)) {
            if !listing.parse.is_valid() {
                errors.extend(listing.parse.diagnostics());
                continue;
            }
            if !is_public(&listing) {
                continue;
            }
            match Self::described(&project, listing, &mut pages) {
                Ok(part) => parts.extend(part),
                Err(problems) => errors.extend(problems),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let guides = self.read_guides().map_err(|error| vec![error])?;
        let examples = self.read_examples(&mut pages).map_err(|error| vec![error])?;
        let places = Self::places(&project, &parts, &guides);
        let mut writer = Writer { places, pages: &mut pages };
        let mut texts: BTreeMap<String, String> = BTreeMap::new();
        for part in &parts {
            let page = page_of(area(part.listing.name));
            let mut text = String::new();
            let diagram = diagram_path(part.listing.name);
            let diagram = writer.pages.files.contains_key(&diagram).then_some(diagram);
            writer.part(&mut text, part, diagram.as_deref());
            let start = || format!("{NOTE}\n\n# {}\n", plain(area(part.listing.name)));
            texts.entry(page).or_insert_with(start).push_str(&text);
        }
        for (path, file, bytes) in &guides {
            let copy = match std::str::from_utf8(bytes) {
                Ok(text) if is_guide(path) => writer.guide(path, file, text).into_bytes(),
                _ => bytes.clone(),
            };
            writer.pages.files.insert(format!("guides/{path}"), copy);
        }
        let contents = self.contents(&parts, &guides, &examples);
        pages.files.insert("README.md".into(), contents.into_bytes());
        if !examples.is_empty() {
            pages.files.insert("examples.md".into(), examples_page(&examples).into_bytes());
        }
        pages.files.extend(texts.into_iter().map(|(path, text)| (path, text.into_bytes())));
        Ok(pages)
    }

    /// Describes a definition and draws its diagram.
    fn described<'p>(
        project: &'p Project,
        listing: Listing<'p>,
        pages: &mut Pages,
    ) -> Result<Option<Part<'p>>, Vec<Diagnostic>> {
        let component = matches!(listing.file.definition, Some(Definition::Component(_)));
        let built = if component { project.build(listing.name, &[])? } else { None };
        let part = Part::new(project, listing, built.as_ref().map(|own| &own.members));
        if let Some(part) = &part {
            pages.messages.extend(part.missing.iter().cloned());
        }
        if built.is_some() {
            let diagram = Diagram::new(project, listing.name, &[], 1)?;
            if !diagram.is_empty() {
                pages.files.insert(diagram_path(listing.name), diagram.svg().into_bytes());
            }
        }
        Ok(part)
    }

    /// Everything that links can name.
    fn places(project: &Project, parts: &[Part], guides: &Guides) -> Places {
        let mut places = Places::default();
        for part in parts {
            let place = (page_of(part.area()), anchor(part.short()));
            places.parts.insert(part.listing.name.to_owned(), place);
        }
        let public = project.listings().filter(is_public);
        places.others = public
            .map(|listing| listing.name.to_owned())
            .filter(|name| !places.parts.contains_key(name))
            .collect();
        for (path, _, bytes) in guides {
            let text = std::str::from_utf8(bytes).ok().filter(|_| is_guide(path));
            places.files.insert(path.clone(), text.map_or_default(headings));
        }
        places
    }

    fn read_guides(&self) -> Result<Guides, Diagnostic> {
        let Some(root) = self.guides.as_ref().filter(|root| root.is_dir()) else {
            return Ok(Vec::new());
        };
        let mut found = Vec::new();
        for (path, file) in files(root)? {
            let shown = file.display().to_string();
            let failed = |why: String| {
                Diagnostic::error("unreadable", format!("cannot read `{shown}`: {why}"))
            };
            let size = std::fs::metadata(&file).map_err(|error| failed(error.to_string()))?.len();
            if size > LARGEST {
                return Err(failed(format!("it has more than {} MiB", LARGEST >> 20)));
            }
            let bytes = std::fs::read(&file).map_err(|error| failed(error.to_string()))?;
            if is_guide(&path) && std::str::from_utf8(&bytes).is_err() {
                return Err(failed("it is not UTF-8 text".to_owned()));
            }
            found.push((path, shown, bytes));
        }
        Ok(found)
    }

    /// Reads and runs the examples.
    fn read_examples(&self, pages: &mut Pages) -> Result<Vec<Shown>, Diagnostic> {
        let Some(root) = self.examples.as_ref().filter(|root| root.is_dir()) else {
            return Ok(Vec::new());
        };
        files(root)?;
        let project = self.project().root(root);
        let own = Project::new().root(root);
        let mut found = Vec::new();
        for listing in own.listings().filter(|listing| !listing.builtin && is_public(listing)) {
            if !listing.parse.is_valid() {
                pages.messages.extend(listing.parse.diagnostics());
                continue;
            }
            match Example::read(listing) {
                Ok(example) => {
                    let own = project.listing(example.name).is_some();
                    if own {
                        pages.messages.extend(example.run(&project));
                    } else {
                        let text = format!(
                            "the example `{}` has the name of something else",
                            example.name
                        );
                        pages.messages.push(Diagnostic::error("ambiguous-name", text));
                    }
                    let diagram = Diagram::new(&project, example.name, &[], 1).ok();
                    let diagram = diagram.filter(|diagram| !diagram.is_empty()).map(|diagram| {
                        let path = diagram_path(&format!("examples.{}", example.name));
                        pages.files.insert(path.clone(), diagram.svg().into_bytes());
                        path
                    });
                    let results = example.results();
                    let Example { title, text, duration, .. } = example;
                    found.push(Shown { title, text, duration, results, diagram });
                }
                Err(error) => pages.messages.push(error),
            }
        }
        Ok(found)
    }

    /// The first page, with a list of all others.
    fn contents(&self, parts: &[Part], guides: &Guides, examples: &[Shown]) -> String {
        let mut page = format!("{NOTE}\n\n# {} {}\n", plain(&self.name), plain(&self.version));
        if let Some(text) = &self.description {
            let _ = write!(page, "\n{}\n", plain(text));
        }
        let about = [
            ("Licence", self.license.clone()),
            ("Uses", Some(self.needs.join(", ")).filter(|needs| !needs.is_empty())),
        ];
        for (title, text) in about.into_iter().filter_map(|(title, text)| Some((title, text?))) {
            let _ = write!(page, "\n{title}: {}\n", plain(&text));
        }
        let mut titles = Vec::new();
        for (path, _, bytes) in guides.iter().filter(|(path, ..)| is_guide(path)) {
            let text = String::from_utf8_lossy(bytes);
            let title = text.lines().find_map(|line| line.strip_prefix("# "));
            titles.push(format!("- [{}](guides/{path})\n", plain(title.unwrap_or(path).trim())));
        }
        if !titles.is_empty() {
            let _ = write!(page, "\n## Guides\n\n{}", titles.concat());
        }
        let mut last = None;
        for part in parts {
            let own = part.area();
            if last != Some(own) {
                let _ = write!(page, "\n## [{}]({})\n\n", plain(own), page_of(own));
                page.push_str("| Name | Meaning |\n| --- | --- |\n");
                last = Some(own);
            }
            let title = part.description.first().map_or("", |comment| comment.text.trim());
            // A link has its place on the page of the part.
            let title = if in_line(title).is_empty() { plain(title) } else { String::new() };
            let (page_name, heading) = (page_of(own), anchor(part.short()));
            let _ = writeln!(page, "| [`{}`]({page_name}#{heading}) | {title} |", part.short());
        }
        if !examples.is_empty() {
            page.push_str("\n## [Examples](examples.md)\n\n");
            let places = anchors(examples.iter().map(|example| &*example.title));
            for (example, place) in examples.iter().zip(places) {
                let _ = writeln!(page, "- [{}](examples.md#{place})", plain(&example.title));
            }
        }
        page
    }
}

/// An example as it is on the page.
struct Shown {
    title: String,
    text: String,
    duration: String,
    results: String,
    diagram: Option<String>,
}

fn examples_page(examples: &[Shown]) -> String {
    let mut page = format!("{NOTE}\n\n# Examples\n");
    for Shown { title, text, duration, results, diagram } in examples {
        let _ = write!(page, "\n## {}\n", plain(title));
        if let Some(path) = diagram {
            let _ = write!(page, "\n![Parts and connections]({path})\n");
        }
        let _ = write!(page, "\n```scape\n{}\n```\n", text.trim_end());
        let _ = write!(page, "\nAfter {duration}, {results}.\n");
    }
    page
}

/// The file of an area. `README` and `examples` have another meaning.
fn page_of(area: &str) -> String {
    let taken = area.eq_ignore_ascii_case("readme") || area.eq_ignore_ascii_case("examples");
    format!("{area}{}.md", if taken { "_" } else { "" })
}

fn diagram_path(name: &str) -> String {
    format!("diagrams/{name}.svg")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_in_plain_text_are_kept() {
        assert_eq!(plain("i_s*2 < |v|"), "i\\_s\\*2 \\< \\|v\\|");
        assert_eq!(plain("a_b `op_amp` ``c`_d`` e_f"), "a\\_b `op_amp` ``c`_d`` e\\_f");
        assert_eq!(plain("`a|b` `open_"), "`a\\|b` `open\\_");
        assert_eq!(code("a|b"), "`a\\|b`");
        assert_eq!(code("[1, ...\n   2]"), "`[1, ... 2]`");
    }
}
