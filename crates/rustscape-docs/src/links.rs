//! Links in guides and descriptions.
//!
//! A target is an address, a place in the same file as `#title`, another file
//! with or without such a place, or the full name of a definition.

use std::collections::{BTreeMap, BTreeSet};

/// A link in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Where the target is, in bytes.
    pub start: usize,
    pub end: usize,
}

/// Everything that links can lead to.
#[derive(Debug, Default)]
pub struct Places {
    /// The page and heading of each definition of the package.
    pub parts: BTreeMap<String, (String, String)>,
    /// Definitions of other packages.
    pub others: BTreeSet<String>,
    /// The guides and other files with the headings in them.
    pub files: BTreeMap<String, BTreeSet<String>>,
}

/// What a heading is called in a link, as on GitHub.
pub fn anchor(heading: &str) -> String {
    let kept = heading.trim().to_lowercase();
    let kept = kept.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
    kept.map(|c| if c == ' ' { '-' } else { c }).collect()
}

/// The lines of a text with where they begin and whether they are code.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str, bool)> {
    let mut fence: Option<&str> = None;
    let mut start = 0;
    text.split_inclusive('\n').map(move |line| {
        let own = start;
        start += line.len();
        let trimmed = line.trim_start();
        let mark = ["```", "~~~"].into_iter().find(|mark| trimmed.starts_with(mark));
        let code = fence.is_some() || mark.is_some();
        match (fence, mark) {
            (None, Some(mark)) => fence = Some(mark),
            (Some(open), Some(mark)) if open == mark => fence = None,
            _ => {}
        }
        (own, line, code)
    })
}

/// The names of all headings.
pub fn headings(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for (_, line, code) in lines(text) {
        let title = line.trim_start_matches('#');
        let level = line.len() - title.len();
        if code || !(1..=6).contains(&level) || !title.starts_with(' ') {
            continue;
        }
        let name = anchor(&without_targets(title));
        let count = count.entry(name.clone()).or_insert(0);
        // The second heading with one text has a number.
        found.insert(if *count == 0 { name } else { format!("{name}-{count}") });
        *count += 1;
    }
    found
}

/// The text without the targets of its links, which a heading does not show.
fn without_targets(text: &str) -> String {
    let mut result = String::new();
    let mut last = 0;
    for Link { start, end } in in_line(text) {
        result.push_str(&text[last..start]);
        last = end;
    }
    result.push_str(&text[last..]);
    result
}

/// The links in one line, without those in code.
pub fn in_line(line: &str) -> Vec<Link> {
    let bytes = line.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'`' => {
                // Code ends with as many marks as it begins with.
                let marks = bytes[at..].iter().take_while(|byte| **byte == b'`').count();
                let close = "`".repeat(marks);
                let end = line[at + marks..].find(&close);
                at += end.map_or(marks, |end| 2 * marks + end);
            }
            b']' if bytes.get(at + 1) == Some(&b'(') => {
                let start = at + 2;
                let Some(length) = closing(&line[start..]) else { break };
                let inside = &line[start..start + length];
                // A title can follow the target.
                let target = inside.trim_start().split([' ', '\t']).next().unwrap_or_default();
                let start = start + inside.len() - inside.trim_start().len();
                let bare = target.strip_prefix('<').and_then(|own| own.strip_suffix('>'));
                let skip = usize::from(bare.is_some());
                let own = bare.unwrap_or(target);
                found.push(Link { start: start + skip, end: start + skip + own.len() });
                at += 2 + length + 1;
            }
            _ => at += 1,
        }
    }
    found
}

/// Where the parenthesis closes that was opened before.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0;
    for (at, letter) in text.char_indices() {
        match letter {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(at),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// All links in a text, also those in lines such as `[name]: target`.
pub fn links(text: &str) -> Vec<Link> {
    let mut found = Vec::new();
    for (offset, line, code) in lines(text) {
        if code {
            continue;
        }
        let own = in_line(line);
        found.extend(own.iter().map(|l| Link { start: l.start + offset, end: l.end + offset }));
        let trimmed = line.trim_start();
        let is_definition = trimmed.starts_with('[') && !trimmed.starts_with("[^");
        if let Some(at) = trimmed.find("]:").filter(|_| is_definition && own.is_empty()) {
            let rest = &trimmed[at + 2..];
            let target = rest.trim().split([' ', '\t']).next().unwrap_or_default();
            let start = offset + line.len() - rest.trim_start().len();
            if !target.is_empty() {
                found.push(Link { start, end: start + target.len() });
            }
        }
    }
    found
}

/// What a link leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// An address, which is not looked at.
    Address,
    /// This target, seen from the page with the link.
    Local(String),
    /// Something that has no page here.
    Other,
}

impl Places {
    /// Finds what a target means in the file `from` of the guides, which can
    /// be empty for a page about definitions.
    ///
    /// # Errors
    ///
    /// Says what is missing.
    pub fn find(&self, from: &str, target: &str) -> Result<Found, String> {
        let schemes = ["https://", "http://", "mailto:"];
        if schemes.iter().any(|scheme| target.starts_with(scheme)) {
            return Ok(Found::Address);
        }
        // Guides lie in a directory of their own.
        let depth = from.matches('/').count() + usize::from(!from.is_empty());
        let (path, title) = target.split_once('#').unwrap_or((target, ""));
        if path.is_empty() && !from.is_empty() {
            return self.heading(from, title).map(|()| Found::Local(target.to_owned()));
        }
        if title.is_empty()
            && let Some((page, heading)) = self.parts.get(path)
        {
            return Ok(Found::Local(format!("{}{page}#{heading}", "../".repeat(depth))));
        }
        if title.is_empty() && self.others.contains(path) {
            return Ok(Found::Other);
        }
        let mut parts: Vec<&str> = from.split('/').collect();
        parts.pop();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop().ok_or_else(|| format!("`{path}` is outside the guides"))?;
                }
                part => parts.push(part),
            }
        }
        let file = parts.join("/");
        if path.is_empty() || !self.files.contains_key(&file) {
            return Err(format!("there is no file or definition `{path}`"));
        }
        if !title.is_empty() {
            self.heading(&file, title)?;
        }
        let place = if from.is_empty() { format!("guides/{target}") } else { target.to_owned() };
        Ok(Found::Local(place))
    }

    fn heading(&self, file: &str, title: &str) -> Result<(), String> {
        let known = self.files.get(file).is_some_and(|headings| headings.contains(title));
        if known { Ok(()) } else { Err(format!("`{file}` has no heading `#{title}`")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(text: &str) -> Vec<&str> {
        links(text).iter().map(|link| &text[link.start..link.end]).collect()
    }

    #[test]
    fn links_are_found_but_not_those_in_code() {
        let text = "See [a](x.md) and ![b](<y z.png> \"title\"), `[c](no)`, \\[d](e(1).md).\n\
                    ```\n[no](no)\n```\n[f]: ../z.md\n~~~\n```\n[no](no)\n~~~\n[g](h)\n";
        assert_eq!(targets(text), ["x.md", "<y", "e(1).md", "../z.md", "h"]);
        assert_eq!(targets("[a](<x.md>) [ä](ö.md)"), ["x.md", "ö.md"]);
        assert_eq!(targets("[a]( [b](c"), Vec::<&str>::new());
    }

    #[test]
    fn headings_have_the_names_that_links_use() {
        let text = "# A lamp, dimmed\n## `op_amp`\n#no\n```\n# no\n```\n## [X](y.md) z\n# A lamp, dimmed\n";
        let own: Vec<String> = headings(text).into_iter().collect();
        assert_eq!(own, ["a-lamp-dimmed", "a-lamp-dimmed-1", "op_amp", "x-z"]);
    }

    #[test]
    fn targets_lead_to_pages_files_and_headings() {
        let mut places = Places::default();
        places.parts.insert("valves.check".into(), ("valves.md".into(), "check".into()));
        places.others.insert("foundation.electrical".into());
        let title = BTreeSet::from(["start".to_owned()]);
        places.files.insert("deep/one.md".into(), title.clone());
        places.files.insert("two.md".into(), title);
        let local = |text: &str| Ok(Found::Local(text.into()));
        assert_eq!(places.find("deep/one.md", "valves.check"), local("../../valves.md#check"));
        assert_eq!(places.find("deep/one.md", "../two.md#start"), local("../two.md#start"));
        assert_eq!(places.find("two.md", "#start"), local("#start"));
        assert_eq!(places.find("", "two.md"), local("guides/two.md"));
        assert_eq!(places.find("two.md", "foundation.electrical"), Ok(Found::Other));
        assert_eq!(places.find("two.md", "https://example.org/#x"), Ok(Found::Address));
        for wrong in ["#end", "three.md", "../two.md", "deep/one.md#end", "valves.chek", ""] {
            assert!(places.find("two.md", wrong).is_err(), "{wrong}");
        }
    }
}
