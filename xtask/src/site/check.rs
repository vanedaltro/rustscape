//! Follows every link of the finished pages.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::pages::REPOSITORY;
use super::{inside, read};

/// What a page leads to and what it can be asked for.
#[derive(Debug, Default)]
struct Page {
    /// The element and the address of each link and each file that is loaded.
    links: Vec<(String, String)>,
    ids: BTreeSet<String>,
    /// Names that stand twice.
    twice: Vec<String>,
}

impl Page {
    fn read(html: &str) -> Self {
        let mut page = Self::default();
        let mut rest = html;
        while let Some((_, after)) = rest.split_once('<') {
            if let Some(own) = after.strip_prefix("!--") {
                rest = own.split_once("-->").map_or("", |(_, rest)| rest);
                continue;
            }
            let (tag, inner) = element(after);
            page.take(tag);
            // What a script holds are no elements.
            let script = tag.starts_with("script");
            rest =
                if script { inner.split_once("</script>").map_or("", |own| own.1) } else { inner };
        }
        page
    }

    fn take(&mut self, tag: &str) {
        let name = tag.split([' ', '\n', '/']).next().unwrap_or_default();
        for own in ["href", "src"] {
            if let Some(value) = attribute(tag, own) {
                self.links.push((name.to_owned(), value.replace("&amp;", "&")));
            }
        }
        if let Some(id) = attribute(tag, "id")
            && !self.ids.insert(id.to_owned())
        {
            self.twice.push(id.to_owned());
        }
    }
}

/// The text of an element up to `>`, which can also stand in its values, and
/// what follows.
pub(super) fn element(text: &str) -> (&str, &str) {
    let mut quoted = false;
    let end = text.find(|own| {
        quoted ^= own == '"';
        own == '>' && !quoted
    });
    end.map_or((text, ""), |end| (&text[..end], &text[end + 1..]))
}

pub(super) fn attribute<'t>(tag: &'t str, name: &str) -> Option<&'t str> {
    let mut rest = tag;
    loop {
        let (before, after) = rest.split_once(&format!("{name}=\""))?;
        let (value, next) = after.split_once('"')?;
        if before.ends_with([' ', '\n']) {
            return Some(value);
        }
        rest = next;
    }
}

fn pages(place: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    for path in inside(place)? {
        if path.is_dir() {
            pages(&path, found)?;
        } else if path.extension().is_some_and(|own| own == "html") {
            found.push(path);
        }
    }
    Ok(())
}

/// The file of an address in a page, without `..`.
fn target(page: &Path, address: &str) -> Option<PathBuf> {
    let mut path = page.parent()?.to_path_buf();
    for part in address.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            _ => path.push(part),
        }
    }
    Some(if path.is_dir() { path.join("index.html") } else { path })
}

/// Looks at every link of every page below a directory: a page or file of the
/// site, a heading in it, or a file of the repository. Nothing may be loaded
/// from elsewhere.
pub fn links(place: &Path) -> Result<usize, String> {
    let mut paths = Vec::new();
    pages(place, &mut paths)?;
    let mut known = BTreeMap::new();
    for path in paths {
        let page = Page::read(&read(&path)?);
        known.insert(path, page);
    }
    let mut problems = Vec::new();
    let mut count = 0;
    for (path, page) in &known {
        for id in &page.twice {
            problems.push(format!("{}: two elements are called `{id}`", path.display()));
        }
        for (element, address) in &page.links {
            count += 1;
            if let Some(why) = wrong(place, path, element, address, &known) {
                problems.push(format!("{}: `{address}` {why}", path.display()));
            }
        }
    }
    if problems.is_empty() { Ok(count) } else { Err(problems.join("\n")) }
}

fn wrong(
    place: &Path,
    page: &Path,
    element: &str,
    address: &str,
    known: &BTreeMap<PathBuf, Page>,
) -> Option<String> {
    if address.starts_with("data:") {
        return None;
    }
    if address.contains("://") || address.starts_with("//") {
        if element != "a" {
            return Some("would be loaded from another host".to_owned());
        }
        let file = ["blob", "tree"]
            .iter()
            .find_map(|kind| address.strip_prefix(&format!("{REPOSITORY}/{kind}/main/")));
        let file = file.map(|own| own.split('#').next().unwrap_or_default());
        return file
            .filter(|own| !Path::new(own).exists())
            .map(|_| "is no file of the repository".to_owned());
    }
    let (path, id) = address.split_once('#').map_or((address, None), |(a, b)| (a, Some(b)));
    let file = if path.is_empty() { page.to_path_buf() } else { target(page, path)? };
    if !file.starts_with(place) || !file.is_file() {
        return Some("leads to no page".to_owned());
    }
    let there = |id: &str| known.get(&file).is_some_and(|own| own.ids.contains(id));
    id.filter(|id| !there(id)).map(|_| "leads to no heading".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_names_of_a_page_are_found() {
        let html = "<!-- <a href=\"no\"> --><a class=\"x>y\" href=\"a&amp;b\" id=\"one\">\
                    <img data-src=\"no\" src=\"c.png\"><script id=\"two\">'<a href=\"no\">'</script>\
                    <p id=\"one\">";
        let page = Page::read(html);
        let links = [("a", "a&b"), ("img", "c.png")].map(|(a, b)| (a.to_owned(), b.to_owned()));
        assert_eq!(page.links, links);
        assert_eq!(page.ids.len(), 2);
        assert_eq!(page.twice, ["one"]);
    }

    #[test]
    fn links_that_lead_nowhere_are_named() {
        let place = std::env::temp_dir().join(format!("rustscape-site-{}", std::process::id()));
        std::fs::create_dir_all(place.join("b")).unwrap();
        std::fs::write(place.join("index.html"), "<a href=\"b/#there\"><a href=\"b/\">").unwrap();
        std::fs::write(place.join("b/index.html"), "<p id=\"there\"><a href=\"../\">").unwrap();
        assert_eq!(links(&place).unwrap(), 3);
        let bad = "<a href=\"b/#gone\"><a href=\"c.html\"><a href=\"../../x\">\
                   <img src=\"https://example.org/x.png\"><a href=\"https://example.org\">\
                   <a href=\"https://github.com/vanedaltro/rustscape/blob/main/gone.md\">";
        std::fs::write(place.join("index.html"), bad).unwrap();
        let problems = links(&place).unwrap_err();
        std::fs::remove_dir_all(&place).unwrap();
        for part in ["#gone` leads to no heading", "c.html", "../../x", "x.png", "gone.md"] {
            assert!(problems.contains(part), "{part}: {problems}");
        }
        assert_eq!(problems.lines().count(), 5, "{problems}");
    }
}
