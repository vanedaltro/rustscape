//! The documentation: its chapters, the addresses of its pages, links between
//! them, and the index for the search.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use super::document::{self, Outline, Section, Site, Trial};
use super::engine::Command;
use super::{Frame, at, escaped, inside, name_of, quoted, read, write};

const PLAN: &str = "site/plan/documents.toml";
const DOCS: &str = "docs";
/// Where files are shown that are no pages of the site.
pub const REPOSITORY: &str = "https://github.com/vanedaltro/rustscape";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    chapter: Vec<PlannedChapter>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlannedChapter {
    name: String,
    about: String,
    pages: Vec<String>,
}

/// Pages that belong together. A package is a chapter of its own.
struct Chapter {
    name: String,
    about: String,
    pages: Vec<Page>,
    package: bool,
}

struct Page {
    /// The file in the repository.
    source: String,
    /// The address below the site, with `/` at the end for `index.html`.
    address: String,
    /// The name in lists of pages.
    name: String,
    text: String,
    outline: Outline,
}

/// The address of the page that is made from a file, if there is one.
fn address(source: &str) -> Option<String> {
    let page = source.strip_suffix(".md")?;
    let own = if let Some(rest) = page.strip_prefix("packs/") {
        // The guides are also among the reference pages, with their links resolved.
        let (package, rest) = rest.split_once('/')?;
        match (rest.strip_prefix("reference/"), rest.strip_prefix("docs/")) {
            (Some(own), _) => format!("docs/packs/{package}/{own}"),
            (_, Some(own)) => format!("docs/packs/{package}/guides/{own}"),
            _ => return None,
        }
    } else {
        page.strip_prefix("docs/")?;
        page.to_owned()
    };
    Some(own.strip_suffix("README").map_or_else(|| format!("{own}.html"), str::to_owned))
}

/// The way from one page to another, both below the site.
pub fn way(from: &str, to: &str) -> String {
    let (place, _) = from.rsplit_once('/').unwrap_or_default();
    let own: Vec<&str> = place.split('/').filter(|part| !part.is_empty()).collect();
    let (target, file) = to.rsplit_once('/').unwrap_or(("", to));
    let other: Vec<&str> = target.split('/').filter(|part| !part.is_empty()).collect();
    let same = own.iter().zip(&other).take_while(|(a, b)| a == b).count();
    let mut way = "../".repeat(own.len() - same);
    for part in &other[same..] {
        way.push_str(part);
        way.push('/');
    }
    way.push_str(file);
    if way.is_empty() { "./".to_owned() } else { way }
}

/// A path without `.` and `..`, or nothing if it leaves the repository.
fn normal(path: &str) -> Option<String> {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()?),
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// All files in Markdown below a directory.
fn markdown(place: &Path, files: &mut Vec<String>) -> Result<(), String> {
    for path in inside(place)? {
        if path.is_dir() {
            markdown(&path, files)?;
        } else if path.extension().is_some_and(|own| own == "md") {
            let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
            files.push(parts.join("/"));
        }
    }
    Ok(())
}

impl Page {
    fn read(source: String, name: Option<String>) -> Result<Self, String> {
        let text = read(Path::new(&source))?;
        let outline = Outline::read(&text);
        let address = address(&source).ok_or_else(|| format!("{source} is no page"))?;
        let name = name.unwrap_or_else(|| outline.title.clone());
        Ok(Self { source, address, name, text, outline })
    }
}

/// `fluid_power` as `Fluid power`.
fn spoken(name: &str) -> String {
    let mut letters = name.chars();
    let first = letters.next().map(|own| own.to_uppercase().to_string());
    first.unwrap_or_default() + &letters.as_str().replace('_', " ")
}

/// Sorts the pages of a package by their names below `reference`: its guides, of which `start.md`
/// is the first, the overview, the examples, the areas.
fn rank(page: &str) -> [bool; 4] {
    let first = ["guides/start.md", "README.md", "examples.md"].map(|own| page != own);
    [!page.starts_with("guides/"), first[0], first[1], first[2]]
}

/// The pages of a package in their order.
fn package(name: &str) -> Result<Chapter, String> {
    let place = format!("packs/{name}/reference");
    let mut sources = Vec::new();
    markdown(Path::new(&place), &mut sources)?;
    sources.sort_by_key(|own| rank(&own[place.len() + 1..]));
    let mut pages = Vec::new();
    for source in sources {
        let known = match &source[place.len() + 1..] {
            "README.md" => Some("All parts".to_owned()),
            "guides/start.md" => Some("Start".to_owned()),
            _ => None,
        };
        pages.push(Page::read(source, known)?);
    }
    let own = pages.iter().find(|page| page.source.ends_with("/README.md"));
    let about = own.map_or_default(|page| page.outline.about.clone());
    Ok(Chapter { name: spoken(name), about, pages, package: true })
}

/// Reads all pages in their order, and fails if one was forgotten.
fn chapters(packages: &[String]) -> Result<Vec<Chapter>, String> {
    let plan: Plan =
        toml::from_str(&read(Path::new(PLAN))?).map_err(|problem| at(Path::new(PLAN), &problem))?;
    let mut missing = Vec::new();
    markdown(Path::new(DOCS), &mut missing)?;
    let mut chapters = Vec::new();
    for PlannedChapter { name, about, pages } in plan.chapter {
        missing.retain(|own| !pages.contains(own));
        let pages = pages.into_iter().map(|own| Page::read(own, None)).collect::<Result<_, _>>()?;
        chapters.push(Chapter { name, about, pages, package: false });
    }
    if !missing.is_empty() {
        return Err(format!("{PLAN} has no place for {}", missing.join(", ")));
    }
    let last = chapters.pop();
    for name in packages {
        chapters.push(package(name)?);
    }
    chapters.extend(last);
    Ok(chapters)
}

/// The documentation, read but not written yet.
pub struct Documents {
    chapters: Vec<Chapter>,
    /// The headings of each page by its file.
    anchors: BTreeMap<String, BTreeSet<String>>,
}

impl Documents {
    pub fn read(packages: &[String]) -> Result<Self, String> {
        let chapters = chapters(packages)?;
        let pages = chapters.iter().flat_map(|own| &own.pages);
        let names = |page: &Page| page.outline.headings.iter().map(|own| own.id.clone()).collect();
        let anchors = pages.map(|page| (page.source.clone(), names(page))).collect();
        Ok(Self { chapters, anchors })
    }

    /// The address of a link in a page, or what is wrong with it.
    fn follow(&self, page: &Page, target: &str) -> Result<String, String> {
        if target == "run/" {
            return Ok(way(&page.address, "run/"));
        }
        if target.starts_with("https://") || target.starts_with("http://") {
            return Ok(target.to_owned());
        }
        let wrong = |why: &str| format!("  the link to `{target}` {why}");
        let (path, anchor) = target.split_once('#').map_or((target, None), |(a, b)| (a, Some(b)));
        let (place, _) = page.source.rsplit_once('/').unwrap_or_default();
        let file = if path.is_empty() {
            page.source.clone()
        } else {
            normal(&format!("{place}/{path}")).ok_or_else(|| wrong("leaves the repository"))?
        };
        // The guides of a package are shown with their links resolved.
        let shown = file.replacen("/docs/", "/reference/guides/", 1);
        let file = if self.anchors.contains_key(&shown) { shown } else { file };
        let own = Path::new(&file);
        if !own.exists() {
            return Err(wrong("leads to no file"));
        }
        let known = self.anchors.get(&file);
        if let Some(anchor) = anchor {
            let there = match known {
                Some(names) => names.contains(anchor),
                None if own.extension().is_some_and(|own| own == "md") => {
                    Outline::read(&read(own)?).headings.iter().any(|own| own.id == anchor)
                }
                // Lines of source text, as in `#L10`.
                None => anchor.starts_with('L'),
            };
            if !there {
                return Err(wrong("leads to no heading"));
            }
        }
        let behind = anchor.map_or_default(|own| format!("#{own}"));
        if known.is_some() {
            if path.is_empty() {
                return Ok(behind);
            }
            let other = address(&file).ok_or_else(|| wrong("leads to no page"))?;
            return Ok(way(&page.address, &other) + &behind);
        }
        if own.extension().is_some_and(|own| own == "svg") {
            let there = pictures(&file).ok_or_else(|| wrong("leads to no picture of a package"))?;
            return Ok(way(&page.address, &there));
        }
        let kind = if own.is_dir() { "tree" } else { "blob" };
        Ok(format!("{REPOSITORY}/{kind}/main/{file}{behind}"))
    }

    /// Finds out which models in the pages can run by themselves. Those of the
    /// examples are run by other checks, and the others here.
    fn trials(&self, command: &Command) -> Result<BTreeMap<String, Trial>, String> {
        let mut trials = BTreeMap::new();
        for page in self.chapters.iter().flat_map(|own| &own.pages) {
            for block in page.outline.blocks.iter().filter(|own| own.language == "scape") {
                let every = recorded(&block.text);
                let trial = if let Some(trial) = example(&block.after, &block.named) {
                    Some(Trial { every, ..trial })
                } else if complete(&block.text) {
                    let stop = stated(&block.text).unwrap_or("1 s");
                    let trial = Trial { stop: stop.to_owned(), show: Vec::new(), every };
                    command
                        .runs(&block.text, stop)
                        .map_err(|problem| format!("{}: {problem}", page.source))?
                        .then_some(trial)
                } else {
                    None
                };
                trials.extend(trial.map(|own| (block.text.clone(), own)));
            }
        }
        Ok(trials)
    }

    /// Names every problem of the pages, such as links that lead nowhere.
    pub fn check(&self) -> Result<(), String> {
        let trials = BTreeMap::new();
        let mut problems = Vec::new();
        for page in self.chapters.iter().flat_map(|own| &own.pages) {
            problems.extend(self.body(page, &trials).err());
        }
        if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
    }

    fn body(
        &self,
        page: &Page,
        trials: &BTreeMap<String, Trial>,
    ) -> Result<(String, Vec<Section>), String> {
        let follow = |target: &str| self.follow(page, target);
        let size = |target: &str| size(page, target);
        document::write(&page.text, &Site { follow: &follow, size: &size, trials })
            .map_err(|own| format!("{}:\n{own}", page.source))
    }

    /// Writes all pages. The result is their part of the index.
    pub fn write(&self, place: &Path, command: &Command, frame: &Frame) -> Result<String, String> {
        let trials = self.trials(command)?;
        let mut index = Vec::new();
        for (number, chapter) in self.chapters.iter().enumerate() {
            for (k, page) in chapter.pages.iter().enumerate() {
                let (body, sections) = self.body(page, &trials)?;
                let html = self.page(number, k, &body, frame);
                write(&file(place, &page.address), html.as_bytes())?;
                index.push(entry(chapter, page, &sections));
            }
        }
        write(&file(place, "docs/"), self.home(frame).as_bytes())?;
        eprintln!("{} pages of documentation, with {} models that run", index.len(), trials.len());
        Ok(index.join(",\n"))
    }

    /// The list of all chapters, open where the visitor is.
    fn contents(&self, here: usize, page: &Page) -> String {
        let mut html = String::from("<ul class=\"chapters\">");
        let mut packages = false;
        for (k, chapter) in self.chapters.iter().enumerate() {
            if chapter.package != packages {
                // The packages are one level lower.
                let open = if self.chapters[here].package { " open" } else { "" };
                let start = format!("<li><details{open}><summary>Packages</summary><ul>");
                html.push_str(if packages { "</ul></details></li>" } else { &start });
                packages = chapter.package;
            }
            let open = if k == here { " open" } else { "" };
            let name = escaped(&chapter.name);
            let _ = write!(html, "<li><details{open}><summary>{name}</summary><ul>");
            for own in &chapter.pages {
                let (way, name) = (way(&page.address, &own.address), escaped(&own.name));
                let (mark, inner) = if own.address == page.address {
                    (" aria-current=\"page\"", parts(page))
                } else {
                    ("", String::new())
                };
                let _ = write!(html, "<li><a href=\"{way}\"{mark}>{name}</a>{inner}</li>");
            }
            html.push_str("</ul></details></li>");
        }
        html + "</ul>"
    }

    fn page(&self, number: usize, k: usize, body: &str, frame: &Frame) -> String {
        let chapter = &self.chapters[number];
        let page = &chapter.pages[k];
        let name = escaped(&chapter.name);
        let above = if chapter.package { format!("Packages, {name}") } else { name };
        let home = way(&page.address, "docs/");
        let title = escaped(&page.outline.title);
        let head = format!(
            "<div class=\"head\"><div><p><a href=\"{home}\">Documentation</a>, {above}</p>\
             <h1>{title}</h1></div>{SEARCH}</div>"
        );
        let mut near = String::new();
        let mut step = |own: Option<&Page>, text: &str, class: &str| {
            if let Some(own) = own {
                let (way, name) = (way(&page.address, &own.address), escaped(&own.name));
                let _ = write!(
                    near,
                    "<a class=\"{class}\" href=\"{way}\"><small>{text}</small>{name}</a>"
                );
            }
        };
        step(k.checked_sub(1).map(|k| &chapter.pages[k]), "Before", "before");
        step(chapter.pages.get(k + 1), "Next", "next");
        let main = format!(
            "<div class=\"book\"><nav class=\"contents\" aria-label=\"Documentation\">\
             <details id=\"site-contents\"><summary>Contents</summary>{}</details></nav>\n\
             <main class=\"text\" id=\"content\" tabindex=\"-1\">{body}\
             <div class=\"near\">{near}</div></main></div>",
            self.contents(number, page)
        );
        let source = format!(
            "This page is made from <a href=\"{REPOSITORY}/blob/main/{0}\">{0}</a>.",
            page.source
        );
        let about = short(&page.outline.about);
        frame.fill(&page.address, &page.outline.title, &about, [&head, &main, &source], "docs")
    }

    /// The first page, with everything that there is.
    fn home(&self, frame: &Frame) -> String {
        let mut rows = String::new();
        let list = |pages: &[Page]| {
            let line = |own: &Page| {
                let (way, name) = (way("docs/", &own.address), escaped(&own.name));
                format!("<li><a href=\"{way}\">{name}</a></li>")
            };
            pages.iter().map(line).collect::<String>()
        };
        for chapter in self.chapters.iter().filter(|own| !own.package) {
            if chapter.name == self.chapters[self.chapters.len() - 1].name {
                rows.push_str(&self.packages());
            }
            let _ = write!(
                rows,
                "<section><div><h2>{}</h2><p>{}</p></div><ul>{}</ul></section>",
                escaped(&chapter.name),
                escaped(&chapter.about),
                list(&chapter.pages)
            );
        }
        let head = format!("<div class=\"head\"><div><h1>Documentation</h1></div>{SEARCH}</div>");
        let main = format!("<main class=\"home\" id=\"content\" tabindex=\"-1\">{rows}</main>");
        let source = format!(
            "These pages are made from <a href=\"{REPOSITORY}/tree/main/docs\">docs</a> and \
             <a href=\"{REPOSITORY}/tree/main/packs\">packs</a>."
        );
        let about = "The tutorial, guides, the language, the library, and the packages of models.";
        frame.fill("docs/", "Documentation", about, [&head, &main, &source], "docs")
    }

    fn packages(&self) -> String {
        let mut rows = String::from(
            "<section><div><h2>Packages</h2><p>Models for whole fields, each with a guide, all its \
             parts and examples that run.</p></div><ul class=\"packages\">",
        );
        for chapter in self.chapters.iter().filter(|own| own.package) {
            if let Some(first) = chapter.pages.first() {
                let (way, name) = (way("docs/", &first.address), escaped(&chapter.name));
                let about = escaped(&chapter.about);
                let _ = write!(rows, "<li><a href=\"{way}\">{name}</a><p>{about}</p></li>");
            }
        }
        rows + "</ul></section>"
    }
}

const SEARCH: &str = "<search class=\"find\"><label for=\"site-find\">Search the documentation\
    </label><input id=\"site-find\" type=\"search\" autocomplete=\"off\" spellcheck=\"false\" \
    placeholder=\"resistor, --stop, der\"><div id=\"site-found\" hidden></div></search>";

/// The headings of a page below its name, with those of the next level if they
/// are not too many.
fn parts(page: &Page) -> String {
    let headings = &page.outline.headings;
    let first = headings.iter().filter(|own| own.level == 2);
    let count = first.count();
    let all = headings.iter().filter(|own| matches!(own.level, 2 | 3)).count();
    let most = if count <= 8 && all <= 70 { 3 } else { 2 };
    let shown = headings.iter().filter(|own| (2..=most).contains(&own.level));
    let line = |own: &document::Heading| {
        let class = if own.level == 3 { " class=\"lower\"" } else { "" };
        format!("<li{class}><a href=\"#{}\">{}</a></li>", own.id, escaped(&own.text))
    };
    let lines: String = shown.map(line).collect();
    if lines.is_empty() { lines } else { format!("<ul>{lines}</ul>") }
}

/// The first sentences of a text, for lists of other programs.
fn short(text: &str) -> String {
    let mut end = 0;
    for (place, _) in text.match_indices(". ").chain([(text.len(), "")]) {
        if end > 0 && place > 200 {
            break;
        }
        end = (place + 1).min(text.len());
    }
    text[..end].to_owned()
}

/// The file of an address.
pub fn file(place: &Path, address: &str) -> std::path::PathBuf {
    let own = place.join(address);
    if address.is_empty() || address.ends_with('/') { own.join("index.html") } else { own }
}

/// Where a picture of a package is in the site.
fn pictures(file: &str) -> Option<String> {
    let (package, rest) = file.strip_prefix("packs/")?.split_once('/')?;
    Some(format!("docs/packs/{package}/{}", rest.strip_prefix("reference/")?))
}

/// The width and height that a picture states.
fn size(page: &Page, target: &str) -> Option<(String, String)> {
    let (place, _) = page.source.rsplit_once('/')?;
    let text = fs::read_to_string(normal(&format!("{place}/{target}"))?).ok()?;
    let tag = &text[..text.find('>')?];
    let value = |name: &str| {
        let rest = tag.split_once(&format!(" {name}=\""))?.1;
        Some(rest.split_once('"')?.0.trim_end_matches("px").to_owned())
    };
    Some((value("width")?, value("height")?))
}

/// Copies the pictures of a package.
pub fn copy_pictures(place: &Path, package: &str) -> Result<(), String> {
    let from = format!("packs/{package}/reference/diagrams");
    if !Path::new(&from).is_dir() {
        return Ok(());
    }
    for path in inside(Path::new(&from))? {
        let text = read(&path)?;
        let target = place.join(format!("docs/packs/{package}/diagrams")).join(name_of(&path));
        write(&target, text.as_bytes())?;
    }
    Ok(())
}

/// Whether source text may be a whole model, and not a part of one or a file
/// with several.
fn complete(text: &str) -> bool {
    let first = |line: &&str| !line.trim_start().starts_with(['%']) && !line.trim().is_empty();
    let begins = text
        .lines()
        .filter(first)
        .any(|line| ["component ", "mechanism "].iter().any(|own| line.starts_with(own)));
    begins && text.trim_end().ends_with("end")
}

/// The time in a line such as `% Run: 20 ms`.
pub fn stated(text: &str) -> Option<&str> {
    text.lines().find_map(|line| line.trim().strip_prefix("% Run:")).map(str::trim)
}

/// The time between recorded moments that the comments of a model advise for the
/// command line, as in `--interval 1e-3`. A run with tiny steps has too many
/// moments for the memory of a page otherwise.
fn recorded(text: &str) -> Option<String> {
    let mut comments = text.lines().filter_map(|line| line.trim().strip_prefix('%'));
    let (_, after) = comments.find_map(|line| line.split_once("--interval "))?;
    let time: String = after
        .chars()
        .take_while(|own| own.is_ascii_alphanumeric() || "+-.".contains(*own))
        .collect();
    let time = time.trim_end_matches('.');
    (!time.is_empty()).then(|| time.to_owned())
}

/// Reads what stands below an example, such as `After 1 s, a.b is 2.0 V.`
fn example(after: &str, named: &[String]) -> Option<Trial> {
    let (stop, rest) = after.strip_prefix("After ")?.split_once(", ")?;
    let first = named.first()?;
    rest.starts_with(&format!("{first} is ")).then(|| {
        // The page that runs models shows up to six curves.
        let show = named.iter().take(6).cloned().collect();
        Trial { stop: stop.to_owned(), show, every: None }
    })
}

/// The entry of a page in the index: its title, address, chapter and parts.
fn entry(chapter: &Chapter, page: &Page, sections: &[Section]) -> String {
    let above =
        if chapter.package { format!("{} package", chapter.name) } else { chapter.name.clone() };
    let parts = sections.iter().map(|own| {
        let words: Vec<&str> = own.text.split_whitespace().collect();
        format!("[{},{},{}]", quoted(&own.id), quoted(&own.heading), quoted(&words.join(" ")))
    });
    let parts: Vec<String> = parts.collect();
    let (title, address) = (quoted(&page.outline.title), quoted(&page.address));
    format!("[{title},{address},{},[{}]]", quoted(&above), parts.join(",\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advice_about_recording_goes_to_the_page() {
        assert_eq!(
            recorded("% `rustscape run --split --interval 1e-3`. At").as_deref(),
            Some("1e-3")
        );
        assert_eq!(recorded("% see --interval 60.").as_deref(), Some("60"));
        assert_eq!(recorded("x --interval 60"), None);
        assert_eq!(recorded("% --interval `"), None);
    }

    #[test]
    fn files_have_addresses_in_the_site() {
        let own = |source| address(source).unwrap_or_default();
        assert_eq!(own("docs/language/events.md"), "docs/language/events.html");
        assert_eq!(own("docs/library/README.md"), "docs/library/");
        assert_eq!(own("packs/a/reference/a.b.md"), "docs/packs/a/a.b.html");
        assert_eq!(own("packs/a/docs/start.md"), own("packs/a/reference/guides/start.md"));
        assert_eq!(own("README.md"), "");
    }

    #[test]
    fn a_package_begins_with_its_start() {
        let order =
            ["guides/start.md", "guides/a.md", "README.md", "examples.md", "a.md", "a.b.md"];
        let mut pages =
            ["README.md", "a.md", "a.b.md", "examples.md", "guides/a.md", "guides/start.md"];
        pages.sort_by_key(|own| rank(own));
        assert_eq!(pages, order);
    }

    #[test]
    fn ways_lead_from_page_to_page() {
        assert_eq!(way("docs/a/b.html", "docs/a/c.html"), "c.html");
        assert_eq!(way("docs/a/b.html", "docs/c/"), "../c/");
        assert_eq!(way("docs/a/", "docs/a/"), "./");
        assert_eq!(way("docs/a/b.html", "run/"), "../../run/");
        assert_eq!(way("", "gallery/x/"), "gallery/x/");
        assert_eq!(normal("docs/a/../../README.md").as_deref(), Some("README.md"));
        assert_eq!(normal("docs/../../x"), None);
    }

    fn documents(text: &str) -> Documents {
        let page = |source: &str, text: &str| Page {
            source: source.to_owned(),
            address: address(source).unwrap(),
            name: String::new(),
            text: text.to_owned(),
            outline: Outline::read(text),
        };
        let pages = vec![
            page("docs/command-line.md", text),
            page("docs/library/README.md", "# Library\n\n## All `parts.x`\n"),
        ];
        let ids = |own: &Page| own.outline.headings.iter().map(|own| own.id.clone()).collect();
        let anchors = pages.iter().map(|own| (own.source.clone(), ids(own))).collect();
        let chapter = Chapter { name: "A".into(), about: String::new(), pages, package: false };
        Documents { chapters: vec![chapter], anchors }
    }

    #[test]
    fn links_between_files_stay_on_the_site() {
        crate::at_root();
        let text =
            "# A\n\n[a](library/README.md#all-partsx) [b](#a) [c](../LICENSE) [d](../packs)\n";
        let own = documents(text);
        let (html, _) = own.body(&own.chapters[0].pages[0], &BTreeMap::new()).unwrap();
        assert!(
            html.contains("<a href=\"library/#all-partsx\">a</a> <a href=\"#a\">b</a>"),
            "{html}"
        );
        assert!(
            html.contains("blob/main/LICENSE\"") && html.contains("tree/main/packs\""),
            "{html}"
        );
    }

    #[test]
    fn links_that_lead_nowhere_are_named() {
        crate::at_root();
        for (link, why) in [
            ("library/README.md#gone", "no heading"),
            ("#gone", "no heading"),
            ("gone.md", "no file"),
            ("../../../x.md", "leaves"),
        ] {
            let problem = documents(&format!("# A\n\n[a]({link})\n")).check().unwrap_err();
            assert!(problem.contains("docs/command-line.md"), "{problem}");
            assert!(problem.contains(link) && problem.contains(why), "{problem}");
        }
    }

    #[test]
    fn examples_say_how_they_run() {
        let named = ["a.b".to_owned(), "c".to_owned()];
        let trial = example("After 10 ms, a.b is 2 V and c is 3.", &named).unwrap();
        assert_eq!((&*trial.stop, trial.show.len()), ("10 ms", 2));
        assert_eq!(example("After 10 ms, something else happens to a.b.", &named), None);
        assert_eq!(example("The value a.b is 2.", &named), None);
        assert!(complete("import a.b;\n\ncomponent c\nend\n"));
        assert!(!complete("  parameters\n  end\n") && !complete("domain d\nend"));
        assert_eq!(stated("component a\n% Run: 20 ms\nend"), Some("20 ms"));
    }

    #[test]
    fn descriptions_end_with_a_sentence() {
        assert_eq!(short("One. Two."), "One. Two.");
        assert_eq!(short(&format!("One. {}. Three.", "x".repeat(300))), "One.");
        assert_eq!(spoken("fluid_power"), "Fluid power");
    }
}
