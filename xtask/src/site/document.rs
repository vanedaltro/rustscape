//! A page of the documentation, from Markdown to HTML.

use std::collections::BTreeMap;

use pulldown_cmark::{
    BrokenLink, CodeBlockKind, CowStr, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd,
    html,
};

use super::{colour, escaped, flow};

/// What a page has, before links are followed.
#[derive(Debug, Default)]
pub struct Outline {
    /// The first heading of the first level. If others have the same level, all
    /// others are one level lower on the site: a page has one title.
    pub title: String,
    /// The first paragraph, which says what the page is for.
    pub about: String,
    pub headings: Vec<Heading>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub id: String,
    pub text: String,
}

/// Source text in a page.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub language: String,
    pub text: String,
    /// The paragraph that follows at once, and what it has as code.
    pub after: String,
    pub named: Vec<String>,
}

/// How a model in a page can be run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trial {
    pub stop: String,
    pub show: Vec<String>,
    /// The time between recorded moments, if not every step is wanted.
    pub every: Option<String>,
}

/// A part of a page, for the search.
#[derive(Debug, PartialEq, Eq)]
pub struct Section {
    /// Empty for what stands before the first heading.
    pub id: String,
    pub heading: String,
    pub text: String,
}

/// What a page needs to know about the others.
pub struct Site<'s> {
    /// The address for the target of a link or picture.
    pub follow: &'s dyn Fn(&str) -> Result<String, String>,
    /// Width and height of a picture.
    pub size: &'s dyn Fn(&str) -> Option<(String, String)>,
    pub trials: &'s BTreeMap<String, Trial>,
}

fn events(source: &str) -> Parser<'_> {
    Parser::new_ext(source, Options::ENABLE_TABLES)
}

/// Links such as `[text][name]` whose name stands nowhere. They would be shown
/// with their brackets.
fn unnamed(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let note = |link: BrokenLink| {
        // Brackets alone can also be meant as such.
        if matches!(link.link_type, LinkType::Reference | LinkType::Collapsed) {
            found.push(format!("  the link `{}` has no address", &source[link.span]));
        }
        None
    };
    Parser::new_with_broken_link_callback(source, Options::ENABLE_TABLES, Some(note))
        .for_each(drop);
    found
}

/// What a heading is called in a link, as on GitHub.
fn anchor(heading: &str) -> String {
    let kept = heading.trim().to_lowercase();
    let kept = kept.chars().filter(|own| own.is_alphanumeric() || matches!(own, ' ' | '-' | '_'));
    kept.map(|own| if own == ' ' { '-' } else { own }).collect()
}

/// Names for headings; the second with one text has a number.
#[derive(Default)]
struct Anchors(BTreeMap<String, usize>);

impl Anchors {
    fn next(&mut self, heading: &str) -> String {
        let name = anchor(heading);
        let count = self.0.entry(name.clone()).or_insert(0);
        *count += 1;
        if *count == 1 { name } else { format!("{name}-{}", *count - 1) }
    }
}

fn language(kind: &CodeBlockKind) -> String {
    match kind {
        CodeBlockKind::Fenced(text) => text.split([',', ' ']).next().unwrap_or_default().to_owned(),
        CodeBlockKind::Indented => String::new(),
    }
}

impl Outline {
    pub fn read(source: &str) -> Self {
        let (mut outline, mut anchors) = (Self::default(), Anchors::default());
        // The text of the element that is read now.
        let mut text = String::new();
        let (mut named, mut in_code, mut follows) = (Vec::new(), false, false);
        for event in events(source) {
            match event {
                Event::Start(Tag::Heading { .. } | Tag::Paragraph) => {
                    text.clear();
                    named.clear();
                }
                Event::Start(Tag::CodeBlock(kind)) => {
                    text.clear();
                    in_code = true;
                    let language = language(&kind);
                    outline.blocks.push(Block { language, ..Block::default() });
                }
                Event::Text(own) => text.push_str(&own),
                Event::Code(own) => {
                    text.push_str(&own);
                    named.push(own.into_string());
                }
                Event::SoftBreak | Event::HardBreak => text.push(' '),
                Event::End(TagEnd::CodeBlock) if in_code => {
                    in_code = false;
                    follows = true;
                    if let Some(block) = outline.blocks.last_mut() {
                        block.text = std::mem::take(&mut text);
                    }
                }
                Event::End(TagEnd::Heading(level)) => {
                    follows = false;
                    let id = anchors.next(&text);
                    if outline.title.is_empty() && level as u8 == 1 {
                        text.clone_into(&mut outline.title);
                    }
                    outline.headings.push(Heading { level: level as u8, id, text: text.clone() });
                }
                Event::End(TagEnd::Paragraph) => {
                    if outline.about.is_empty() {
                        text.clone_into(&mut outline.about);
                    }
                    if let Some(block) = outline.blocks.last_mut().filter(|_| follows) {
                        text.clone_into(&mut block.after);
                        block.named = std::mem::take(&mut named);
                    }
                    follows = false;
                }
                _ => {}
            }
        }
        let lower = u8::from(titles(source) > 1);
        for own in outline.headings.iter_mut().skip(1) {
            own.level = (own.level + lower).min(6);
        }
        outline
    }
}

/// The headings of the first level.
fn titles(source: &str) -> usize {
    let title = |own: &Event| matches!(own, Event::End(TagEnd::Heading(HeadingLevel::H1)));
    events(source).filter(title).count()
}

/// The frame of source text. A model that can run has a link, which `site.js`
/// completes with the text.
fn block(text: &str, language: &str, trials: &BTreeMap<String, Trial>, run: &str) -> String {
    let source = colour::coloured(text, language);
    let Some(trial) = trials.get(text).filter(|_| matches!(language, "scape")) else {
        return format!("<pre>{source}</pre>\n");
    };
    let (stop, show) = (escaped(&trial.stop), escaped(&trial.show.join("\n")));
    let every = trial.every.as_deref().map(|own| format!(" data-every=\"{}\"", escaped(own)));
    let every = every.unwrap_or_default();
    format!(
        "<div class=\"model\"><pre>{source}</pre>\
         <a class=\"try\" href=\"{run}\" data-stop=\"{stop}\"{every} data-show=\"{show}\">\
         Run this model in the browser</a></div>\n"
    )
}

/// Writes the body of a page, without its title, and the parts for the search.
///
/// # Errors
///
/// Names every link that leads nowhere, unknown languages and elements in HTML.
pub fn write(source: &str, site: &Site) -> Result<(String, Vec<Section>), String> {
    let mut writer = Writer {
        site,
        out: Vec::new(),
        anchors: Anchors::default(),
        sections: vec![Section { id: String::new(), heading: String::new(), text: String::new() }],
        problems: unnamed(source),
        titled: false,
        lower: u8::from(titles(source) > 1),
        heading: None,
        code: None,
    };
    for event in events(source) {
        writer.take(event);
    }
    if !writer.problems.is_empty() {
        return Err(writer.problems.join("\n"));
    }
    let mut body = String::new();
    html::push_html(&mut body, writer.out.into_iter());
    writer.sections.retain(|own| !own.text.trim().is_empty() || !own.heading.is_empty());
    Ok((body, writer.sections))
}

struct Writer<'s, 'e> {
    site: &'s Site<'s>,
    out: Vec<Event<'e>>,
    anchors: Anchors,
    sections: Vec<Section>,
    problems: Vec<String>,
    /// Whether the title of the page was found, which stands elsewhere.
    titled: bool,
    /// How much lower the other headings are.
    lower: u8,
    /// Where the open heading begins, and its text.
    heading: Option<(usize, String)>,
    /// The language and the text of the open block.
    code: Option<(String, String)>,
}

impl<'e> Writer<'_, 'e> {
    fn html(&mut self, text: impl Into<CowStr<'e>>) {
        self.out.push(Event::Html(text.into()));
    }

    fn note(&mut self, text: &str) {
        if let Some((_, heading)) = &mut self.heading {
            heading.push_str(text);
        } else if let Some(section) = self.sections.last_mut() {
            section.text.push_str(text);
        }
    }

    fn follow(&mut self, target: &CowStr<'e>) -> CowStr<'e> {
        (self.site.follow)(target).map_or_else(
            |problem| {
                self.problems.push(problem);
                target.clone()
            },
            CowStr::from,
        )
    }

    fn take(&mut self, event: Event<'e>) {
        match event {
            Event::Start(Tag::Heading { .. }) => {
                self.heading = Some((self.out.len(), String::new()));
            }
            Event::End(TagEnd::Heading(level)) => self.end_heading(level as u8),
            Event::Start(Tag::CodeBlock(kind)) => {
                self.code = Some((language(&kind), String::new()));
            }
            Event::End(TagEnd::CodeBlock) => self.end_code(),
            Event::Text(text) => {
                if let Some((_, code)) = &mut self.code {
                    code.push_str(&text);
                } else {
                    self.note(&text);
                    self.out.push(Event::Text(text));
                }
            }
            Event::Code(text) => {
                self.note(&text);
                // An option should not break behind its hyphens.
                if text.starts_with('-') && text.len() <= 24 {
                    self.html(format!("<code class=\"whole\">{}</code>", escaped(&text)));
                } else {
                    self.out.push(Event::Code(text));
                }
            }
            Event::Start(Tag::Table(columns)) => {
                self.html("<div class=\"wide\">");
                self.out.push(Event::Start(Tag::Table(columns)));
            }
            Event::End(TagEnd::Table) => {
                self.out.push(event);
                self.html("</div>\n");
            }
            Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
                let dest_url = self.follow(&dest_url);
                self.out.push(Event::Start(Tag::Link { link_type, dest_url, title, id }));
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                let address = self.follow(&dest_url);
                let (width, height) = (self.site.size)(&dest_url).unwrap_or_default();
                self.html(format!(
                    "<span class=\"picture\"><img src=\"{}\" width=\"{width}\" height=\"{height}\" \
                     loading=\"lazy\" alt=\"",
                    escaped(&address)
                ));
            }
            Event::End(TagEnd::Image) => self.html("\"></span>"),
            // Code with a `|` in a table can only be written this way.
            Event::InlineHtml(text) if matches!(&*text, "<code>" | "</code>") => self.html(text),
            Event::Html(text) | Event::InlineHtml(text) => {
                // Notes for authors are not for visitors.
                if text.contains('<') && !text.trim_start().starts_with("<!--") {
                    self.problems.push(format!("  HTML is not possible here: {}", text.trim()));
                }
            }
            event => {
                if matches!(
                    event,
                    Event::SoftBreak
                        | Event::HardBreak
                        | Event::End(TagEnd::TableCell | TagEnd::Paragraph | TagEnd::Item)
                ) {
                    self.note(" ");
                }
                self.out.push(event);
            }
        }
    }

    fn end_heading(&mut self, level: u8) {
        let Some((start, text)) = self.heading.take() else { return };
        let id = self.anchors.next(&text);
        let inner: Vec<_> = self.out.drain(start..).collect();
        self.sections.push(Section { id: id.clone(), heading: text.clone(), text: String::new() });
        if level == 1 && !self.titled {
            self.titled = true;
            return;
        }
        let level = (level + self.lower).min(6);
        self.html(format!("<h{level} id=\"{id}\">"));
        self.out.extend(inner);
        self.html(format!(
            " <a class=\"here\" href=\"#{id}\" aria-label=\"Link to “{}”\">#</a></h{level}>\n",
            escaped(&text)
        ));
    }

    fn end_code(&mut self) {
        let Some((language, text)) = self.code.take() else { return };
        if !colour::known(&language) {
            self.problems.push(format!("  the language `{language}` has no colours in the site"));
        }
        if language == "mermaid"
            && let Some(picture) = flow::picture(&text)
        {
            self.html(format!("<div class=\"wide\">{picture}</div>\n"));
            return;
        }
        let run = (self.site.follow)("run/").unwrap_or_default();
        self.html(block(&text, &language, self.site.trials, &run));
        self.note(&text);
        self.note(" ");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<!-- made -->\n\n# The `page`\n\nWhat it is\nfor.\n\n## A [b](x.md#c), c.d_e\n\n\
        | A | B |\n|---|---|\n| `a\\|b` | 2 |\n\n## A b, c.d_e\n\n```scape\ncomponent a\nend\n```\n\n\
        After 1 s, `a.b` is 2 and `c` is 3.\n\n![Parts](p.svg)\n";

    fn site<'s>(
        follow: &'s dyn Fn(&str) -> Result<String, String>,
        trials: &'s BTreeMap<String, Trial>,
    ) -> Site<'s> {
        Site { follow, size: &|_| Some(("3".to_owned(), "4".to_owned())), trials }
    }

    #[test]
    fn an_outline_has_what_other_pages_need() {
        let outline = Outline::read(PAGE);
        assert_eq!((&*outline.title, &*outline.about), ("The page", "What it is for."));
        let names: Vec<_> = outline.headings.iter().map(|own| &*own.id).collect();
        assert_eq!(names, ["the-page", "a-b-cd_e", "a-b-cd_e-1"]);
        let [block] = &outline.blocks[..] else { panic!() };
        assert_eq!((&*block.language, &*block.text), ("scape", "component a\nend\n"));
        assert_eq!(block.after, "After 1 s, a.b is 2 and c is 3.");
        assert_eq!(block.named, ["a.b", "c"]);
    }

    #[test]
    fn pages_have_anchors_colours_and_links() {
        let show = vec!["a.b".to_owned(), "c".to_owned()];
        let trial = Trial { stop: "1 s".to_owned(), show, every: Some("1e-3".to_owned()) };
        let trials = BTreeMap::from([("component a\nend\n".to_owned(), trial)]);
        let follow = |target: &str| Ok(format!("to/{target}"));
        let (html, sections) = write(PAGE, &site(&follow, &trials)).unwrap();
        assert!(!html.contains("made") && !html.contains("<h1"), "{html}");
        assert!(
            html.contains("<h2 id=\"a-b-cd_e\">A <a href=\"to/x.md#c\">b</a>, c.d_e"),
            "{html}"
        );
        assert!(html.contains("<h2 id=\"a-b-cd_e-1\">"), "{html}");
        assert!(html.contains("<code>a|b</code>"), "{html}");
        assert!(
            html.contains("data-stop=\"1 s\" data-every=\"1e-3\" data-show=\"a.b\nc\""),
            "{html}"
        );
        assert!(html.contains("<img src=\"to/p.svg\" width=\"3\" height=\"4\""), "{html}");
        assert!(html.contains("alt=\"Parts\""), "{html}");
        assert_eq!(sections.len(), 3);
        assert_eq!(sections[0].heading, "The page");
        assert!(sections[1].text.contains("a|b 2"), "{sections:?}");
    }

    #[test]
    fn every_problem_of_a_page_is_named() {
        let follow = |target: &str| Err(format!("no {target}"));
        let text = "[a](one) and [b](two), [c][three] and [four][], [5]\n\n<div>x</div>\n\n```cobol\n```\n";
        let problems = write(text, &site(&follow, &BTreeMap::new())).unwrap_err();
        for part in ["no one", "no two", "`[c][three]`", "`[four]`", "<div>", "cobol"] {
            assert!(problems.contains(part), "{problems}");
        }
        assert!(!problems.contains("[5]"), "{problems}");
    }

    #[test]
    fn a_page_has_one_title() {
        let text = "# One\n\n# Two\n\n## Three\n";
        let levels: Vec<_> = Outline::read(text).headings.iter().map(|own| own.level).collect();
        assert_eq!(levels, [1, 2, 3]);
        let (html, _) = write(text, &site(&|own| Ok(own.to_owned()), &BTreeMap::new())).unwrap();
        assert!(html.contains("<h2 id=\"two\">") && html.contains("<h3 id=\"three\">"), "{html}");
    }
}
