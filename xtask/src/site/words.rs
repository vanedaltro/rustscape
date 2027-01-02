//! The pages in other languages. They are made from the finished English pages
//! and a list of their texts, so a text without a translation fails the build.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use serde::Deserialize;

use super::check::{attribute, element};
use super::{read, write};

const PLAN: &str = "site/plan/words.toml";
const EXAMPLES: &str = "site/run/examples.txt";
/// The pages that have all languages, and the script with texts of each.
const PAGES: [(&str, Option<&str>); 3] =
    [("", None), ("tour/", Some("site/tour/tour.js")), ("run/", Some("site/run/run.js"))];
/// The address, the code, what the link shows and the name.
const LANGUAGES: [[&str; 4]; 3] = [
    ["", "en", "EN", "English"],
    ["pt-br/", "pt-BR", "PT", "Português (Brasil)"],
    ["es/", "es", "ES", "Español"],
];
/// Where the links to the other languages stand.
const PLACE: &str = "<!-- languages -->";
/// Elements that are part of a sentence.
const INLINE: [&str; 9] = ["a", "b", "br", "code", "em", "i", "small", "span", "strong"];
/// Elements that hold no text for readers.
const SILENT: [&str; 3] = ["script", "style", "pre"];
/// Values that readers see or hear.
const VALUES: [&str; 6] = ["alt", "aria-label", "data-name", "placeholder", "title", "content"];
/// Values of `content` that are texts.
const ABOUT: [&str; 4] = ["description", "og:title", "og:description", "og:image:alt"];
const HOME: &str = "https://vanedaltro.github.io/rustscape/";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    /// Texts that are the same in all languages.
    same: Vec<String>,
    text: Vec<Text>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Text {
    en: String,
    pt: String,
    es: String,
}

/// The texts of one language, with what was asked for.
struct Words<'t> {
    all: BTreeMap<&'t str, &'t str>,
    used: BTreeSet<String>,
    missing: BTreeSet<String>,
}

impl Words<'_> {
    fn of(&mut self, text: &str) -> String {
        if let Some(own) = measure(text) {
            return own;
        }
        if !text.chars().any(char::is_alphabetic) {
            return text.to_owned();
        }
        if let Some(own) = self.all.get(text) {
            self.used.insert(text.to_owned());
            return (*own).to_owned();
        }
        self.missing.insert(text.to_owned());
        text.to_owned()
    }

    /// Translates what stands between elements that are no part of a sentence.
    fn run(&mut self, run: &str) -> String {
        let inner = run.trim();
        if inner.is_empty() {
            return run.to_owned();
        }
        let (before, after) = run.split_once(inner).unwrap_or_default();
        let parts = children(inner);
        let plain = |(tag, text, _): &(&str, &str, &str)| tag.is_empty() && !text.trim().is_empty();
        let words = |own: &(&str, &str, &str)| plain(own) && measure(own.1).is_none();
        let own = if parts.iter().any(words) {
            // Numbers of results can change, so the list has a star in their place.
            let (mut text, mut numbers) = (String::new(), Vec::new());
            for (tag, inner, end) in &parts {
                let number = measure(inner).filter(|_| !tag.is_empty());
                let _ = write!(text, "{tag}{}{end}", number.as_ref().map_or(*inner, |_| "*"));
                numbers.extend(number);
            }
            numbers
                .iter()
                .fold(self.of(&text), |own, number| own.replacen(">*<", &format!(">{number}<"), 1))
        } else {
            // Without words of its own, each element in it is a text for itself.
            let one = |words: &mut Self, (tag, text, end): &(&str, &str, &str)| {
                let text = if tag.is_empty() { words.of(text) } else { words.run(text) };
                format!("{tag}{text}{end}")
            };
            parts.iter().map(|own| one(self, own)).collect()
        };
        format!("{before}{own}{after}")
    }

    fn page(&mut self, html: &str) -> String {
        let (mut page, mut run, mut rest) = (String::new(), String::new(), html);
        while let Some((before, after)) = rest.split_once('<') {
            run.push_str(before);
            if let Some(own) = after.strip_prefix("!--") {
                let (note, next) = own.split_once("-->").unwrap_or((own, ""));
                let _ = write!(page, "{}<!--{note}-->", self.run(&std::mem::take(&mut run)));
                rest = next;
                continue;
            }
            let (tag, next) = element(after);
            rest = next;
            if INLINE.contains(&name(tag)) {
                let _ = write!(run, "<{tag}>");
                continue;
            }
            let _ = write!(page, "{}<{tag}>", self.run(&std::mem::take(&mut run)));
            if SILENT.contains(&tag.split([' ', '\n']).next().unwrap_or_default()) {
                let end = format!("</{}>", name(tag));
                let (own, next) = rest.split_once(&end).unwrap_or((rest, ""));
                page.push_str(own);
                page.push_str(&end);
                rest = next;
            }
        }
        page + &self.run(&run) + rest
    }

    /// Translates the values of an element and lets its links lead to the same pages.
    fn tag(&mut self, tag: &str, page: &str) -> String {
        let mut own = tag.to_owned();
        for name in VALUES {
            let Some(value) = attribute(tag, name) else { continue };
            let kind = attribute(tag, "name").or_else(|| attribute(tag, "property"));
            if name == "content" && !kind.is_some_and(|own| ABOUT.contains(&own)) {
                continue;
            }
            let text = self.of(value);
            own = own.replace(&format!("{name}=\"{value}\""), &format!("{name}=\"{text}\""));
        }
        for name in ["href", "src"] {
            let Some(value) = attribute(tag, name) else { continue };
            let Some((address, ours)) = moved(page, value) else { continue };
            let foreign = tag.starts_with("a ") && !ours;
            let more = if foreign { " hreflang=\"en\"" } else { "" };
            own =
                own.replace(&format!("{name}=\"{value}\""), &format!("{name}=\"{address}\"{more}"));
        }
        own
    }

    fn tags(&mut self, html: &str, page: &str) -> String {
        let (mut all, mut rest) = (String::new(), html);
        while let Some((before, after)) = rest.split_once('<') {
            all.push_str(before);
            all.push('<');
            if after.starts_with("!--") {
                let (note, next) = after.split_once("-->").unwrap_or((after, ""));
                let _ = write!(all, "{note}-->");
                rest = next;
                continue;
            }
            let (tag, next) = element(after);
            let _ = write!(all, "{}>", self.tag(tag, page));
            rest = next;
            if tag.starts_with("script") {
                let (own, next) = rest.split_once("</script>").unwrap_or((rest, ""));
                let _ = write!(all, "{}</script>", own.replace("from './", "from '../"));
                rest = next;
            }
        }
        all + rest
    }
}

fn name(tag: &str) -> &str {
    tag.trim_start_matches('/').split([' ', '\n', '/']).next().unwrap_or_default()
}

/// The elements and texts of a run: the first tag, what is inside, and the last tag.
/// A text has no tags.
fn children(run: &str) -> Vec<(&str, &str, &str)> {
    let (mut all, mut depth, mut first, mut begin) = (Vec::new(), 0_usize, 0..0, 0);
    let mut at = 0;
    while let Some(next) = run[at..].find('<').map(|own| own + at) {
        let (tag, _) = element(&run[next + 1..]);
        let end = (next + tag.len() + 2).min(run.len());
        at = end;
        if name(tag) == "br" {
            continue;
        }
        if tag.starts_with('/') {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                all.push((&run[first.clone()], &run[first.end..next], &run[next..end]));
                begin = end;
            }
        } else {
            if depth == 0 {
                if begin < next {
                    all.push(("", &run[begin..next], ""));
                }
                first = next..end;
            }
            depth += 1;
        }
    }
    if begin < run.len() {
        all.push(("", &run[begin..], ""));
    }
    all
}

/// A number with its unit, which needs only another sign before its decimals.
fn measure(text: &str) -> Option<String> {
    let end = text.find(|own: char| !matches!(own, '0'..='9' | '.' | '\u{2212}'));
    let (number, unit) = text.split_at(end.unwrap_or(text.len()));
    let short = unit.chars().count() <= 6 && !unit.trim().contains(' ');
    let whole = number.chars().any(|own| own.is_ascii_digit()) && number.matches('.').count() <= 1;
    (short && whole).then(|| format!("{}{unit}", number.replace('.', ",")))
}

/// Where a link of an English page leads from the same page in another language,
/// and whether that page has this language. Links within a page and to other
/// hosts stay as they are.
fn moved(page: &str, address: &str) -> Option<(String, bool)> {
    if address.starts_with('#') || address.starts_with("data:") || address.contains("://") {
        return None;
    }
    let (path, id) = address.find('#').map_or((address, ""), |at| address.split_at(at));
    let mut parts: Vec<&str> = page.split_terminator('/').collect();
    let depth = parts.len();
    for part in path.split_terminator('/') {
        match part {
            "." => {}
            ".." => drop(parts.pop()),
            _ => parts.push(part),
        }
    }
    let end = if path.ends_with('/') && !parts.is_empty() { "/" } else { "" };
    let target = parts.join("/") + end;
    let ours = PAGES.iter().any(|(own, _)| *own == target);
    let up = "../".repeat(depth + usize::from(!ours));
    let way = format!("{up}{target}");
    Some((if way.is_empty() { format!("./{id}") } else { way + id }, ours))
}

/// The texts that a script asks for: what stands in `word('…')`.
fn asked(script: &str) -> Result<Vec<String>, String> {
    let mut all = Vec::new();
    for (k, part) in script.split("word(").enumerate().skip(1) {
        let Some(own) = part.strip_prefix('\'') else { continue };
        let (text, _) = own.split_once('\'').ok_or_else(|| format!("`word` {k} has no end"))?;
        if text.contains('\\') {
            return Err(format!("`{text}`: write ’ in texts of `word`"));
        }
        all.push(text.to_owned());
    }
    Ok(all)
}

/// The names of the groups of examples.
fn groups() -> Result<Vec<String>, String> {
    let text = read(Path::new(EXAMPLES))?;
    let names = text.lines().filter(|own| !own.is_empty() && !own.starts_with('#'));
    Ok(names.filter(|own| !own.contains(".scape")).map(str::to_owned).collect())
}

/// Links to the page in all languages, for its head and for its readers.
fn links(page: &str, language: usize) -> [String; 2] {
    let up = "../".repeat(page.matches('/').count() + usize::from(language > 0));
    let (mut head, mut shown) = (String::new(), String::from("<span class=\"langs\">"));
    for (k, [place, code, short, name]) in LANGUAGES.iter().enumerate() {
        let way = format!("{up}{place}{page}");
        let way = if way.is_empty() { "./" } else { &way };
        let _ = writeln!(head, "<link rel=\"alternate\" hreflang=\"{code}\" href=\"{way}\">");
        let now = if k == language { " aria-current=\"true\"" } else { "" };
        let _ = write!(
            shown,
            "<a href=\"{way}\" hreflang=\"{code}\" lang=\"{code}\" aria-label=\"{name}\" \
             title=\"{name}\"{now}>{short}</a>"
        );
    }
    [head, shown + "</span>"]
}

fn with_links(html: &str, page: &str, language: usize) -> Result<String, String> {
    let [head, shown] = links(page, language);
    if html.matches(PLACE).count() != 1 {
        return Err(format!("`{page}index.html` needs one `{PLACE}`"));
    }
    Ok(html.replace(PLACE, &shown).replacen("</head>", &format!("{head}</head>"), 1))
}

/// Writes the pages of all languages into the finished site.
pub fn build(place: &Path) -> Result<(), String> {
    let plan: Plan =
        toml::from_str(&read(Path::new(PLAN))?).map_err(|own| format!("{PLAN}: {own}"))?;
    let mut problems = BTreeSet::new();
    let mut pages = Vec::new();
    for (page, script) in PAGES {
        let html = read(&place.join(page).join("index.html"))?;
        let mut texts = asked(&script.map_or(Ok(html.clone()), |own| read(Path::new(own)))?)?;
        if page == "run/" {
            texts.extend(groups()?);
        }
        pages.push((page, html, texts));
    }
    for (k, [folder, code, ..]) in LANGUAGES.iter().enumerate().skip(1) {
        let same = plan.same.iter().map(|own| (own.as_str(), own.as_str()));
        let texts =
            plan.text.iter().map(|own| (own.en.as_str(), [&own.pt, &own.es][k - 1].as_str()));
        let mut words = Words {
            all: same.chain(texts).collect(),
            used: BTreeSet::new(),
            missing: BTreeSet::new(),
        };
        if words.all.len() < plan.same.len() + plan.text.len() {
            return Err(format!("{PLAN}: a text stands there twice"));
        }
        for (page, html, texts) in &pages {
            let own = words.page(html);
            let own = words.tags(&own, page);
            let list: BTreeMap<_, _> = texts.iter().map(|own| (own, words.of(own))).collect();
            let list = serde_json::to_string(&list).map_err(|own| own.to_string())?;
            // No text can end the element.
            let list = list.replace('<', "\\u003c");
            let list = format!("<script type=\"application/json\" id=\"words\">{list}</script>\n");
            let own = own
                .replacen("<html lang=\"en\">", &format!("<html lang=\"{code}\">"), 1)
                .replace(&format!("content=\"{HOME}\""), &format!("content=\"{HOME}{folder}\""))
                .replacen("</head>", &format!("{list}</head>"), 1);
            let path = place.join(folder).join(page).join("index.html");
            write(&path, with_links(&own, page, k)?.as_bytes())?;
        }
        problems.extend(words.missing.iter().map(|own| format!("{PLAN} lacks: {own}")));
        let unused = words.all.keys().filter(|own| !words.used.contains(**own));
        problems.extend(unused.map(|own| format!("{PLAN} has, but no page: {own}")));
    }
    if !problems.is_empty() {
        return Err(problems.into_iter().collect::<Vec<_>>().join("\n"));
    }
    for (page, html, _) in &pages {
        let path = place.join(page).join("index.html");
        write(&path, with_links(html, page, 0)?.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words<'t>(all: &[(&'t str, &'t str)]) -> Words<'t> {
        let all = all.iter().copied().collect();
        Words { all, used: BTreeSet::new(), missing: BTreeSet::new() }
    }

    #[test]
    fn sentences_keep_their_links_and_numbers() {
        let mut own = words(&[
            ("See <a href=\"docs/\">this</a> now", "Veja <a href=\"docs/\">isto</a> agora"),
            ("Docs", "Textos"),
            ("Run", "Executar"),
            ("Sun: <b>*</b>", "Sol: <b>*</b>"),
        ]);
        let html = "<p>See <a href=\"docs/\">this</a> now</p> <nav><a href=\"docs/\">Docs</a>\
                    <a class=\"go\" href=\"run/\">Run</a></nav><p>Sun: <b>2.5 kWh</b></p>\
                    <pre>Docs</pre><script>'<p>Docs'</script><b>1.036</b>";
        let made = own.page(html);
        assert_eq!(
            own.tags(&made, ""),
            "<p>Veja <a href=\"../docs/\" hreflang=\"en\">isto</a> agora</p> <nav>\
             <a href=\"../docs/\" hreflang=\"en\">Textos</a><a class=\"go\" href=\"run/\">Executar</a>\
             </nav><p>Sol: <b>2,5 kWh</b></p><pre>Docs</pre><script>'<p>Docs'</script><b>1,036</b>"
        );
        assert!(own.missing.is_empty());
        own.page("<p>New</p>");
        assert_eq!(own.missing.into_iter().collect::<Vec<_>>(), ["New"]);
    }

    #[test]
    fn links_lead_to_the_same_language_where_there_is_one() {
        for (page, address, way) in [
            ("", "#start", None),
            ("", "https://example.org/", None),
            ("", "run/", Some(("run/", true))),
            ("", "style.css", Some(("../style.css", false))),
            ("tour/", "../", Some(("../", true))),
            ("tour/", "../docs/a.html#b", Some(("../../docs/a.html#b", false))),
            ("tour/", "tour.js", Some(("../../tour/tour.js", false))),
            ("run/", "./", Some(("../run/", true))),
        ] {
            let way = way.map(|(own, ours)| (own.to_owned(), ours));
            assert_eq!(moved(page, address), way, "{page} {address}");
        }
    }

    #[test]
    fn only_numbers_with_units_change_by_themselves() {
        assert_eq!(measure("0.3%").unwrap(), "0,3%");
        assert_eq!(measure("\u{2212}1.5 kW").unwrap(), "\u{2212}1,5 kW");
        for text in ["21 equations", "Volt", "1.2.3", "3 of 4"] {
            assert_eq!(measure(text), None, "{text}");
        }
    }

    #[test]
    fn scripts_name_their_texts() {
        let script = "word('One') + word(name) + word('{a} of b', { a })";
        assert_eq!(asked(script).unwrap(), ["One", "{a} of b"]);
        assert!(asked("word('It\\'s')").is_err());
    }
}
