//! Texts of mechanisms: what is written, what is found in one, and how it is
//! changed.
//!
//! What comes from a file has a mark in the comment behind it, such as
//! `%@(in 'arm/pin' at [0 0 5 0 0 90])`. It says where in the file something
//! was, so that a changed file can be compared with the text alone. All that
//! is outside the marks belongs to the user.

use std::fmt::Write as _;

use rustscape_ir::{Diagnostic, Origin};
use rustscape_lang::syntax::ast::{Component, Definition, ExprKind, PartClass, Section, Target};
use rustscape_lang::syntax::{Parse, Profile, Span, SyntaxKind, parse};
use rustscape_multibody::{Frame, MassProperties};

use crate::Feature;
use crate::features::FeatureKind;
use crate::vector::Vector;

pub(crate) const NATIVE: Profile = Profile::Native;

/// How a mark begins, within a comment.
const MARK: &str = "@(";

/// A number without the digits that rounding leaves, for lengths in mm and
/// angles in degrees.
pub(crate) fn number(x: f64) -> String {
    let rounded = (x * 1e10).round() / 1e10 + 0.0;
    if rounded.is_finite() { rounded.to_string() } else { "0".into() }
}

pub(crate) fn list(values: &[f64]) -> String {
    let own: Vec<String> = values.iter().map(|x| number(*x)).collect();
    format!("[{}]", own.join(" "))
}

/// A number with all its digits.
pub(crate) fn exact(x: f64) -> String {
    if x == 0.0 || (1e-3..1e6).contains(&x.abs()) {
        (x + 0.0).to_string()
    } else {
        format!("{x:e}")
    }
}

/// A text in quotes.
pub(crate) fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The turns about the fixed axes x, y and z in degrees, as they are written.
fn angles(frame: &Frame) -> Vector {
    let m = &frame.rotation;
    let round = |x: f64| (x.to_degrees() * 1e10).round() / 1e10 + 0.0;
    let across = libm::hypot(m[2][1], m[2][2]);
    let pitch = round(libm::atan2(-m[2][0], across));
    let roll = if across > 1e-12 { round(libm::atan2(m[2][1], m[2][2])) } else { 0.0 };
    // From the rounded one, so that both are right together where the pitch is
    // a quarter turn.
    let (sin, cos) = (libm::sin(roll.to_radians()), libm::cos(roll.to_radians()));
    let yaw = libm::atan2(sin * m[0][2] - cos * m[0][1], cos * m[1][1] - sin * m[1][2]);
    [roll, pitch, round(yaw)]
}

/// Place in mm and turns in degrees.
pub(crate) fn six(frame: &Frame) -> [f64; 6] {
    let (place, turn) = (frame.position.map(|x| x * 1e3), angles(frame));
    let round = |x: f64| (x * 1e10).round() / 1e10 + 0.0;
    std::array::from_fn(|k| round(if k < 3 { place[k] } else { turn[k - 3] }))
}

/// The frame that such numbers describe.
pub(crate) fn frame(own: [f64; 6]) -> Frame {
    let place = [own[0], own[1], own[2]].map(|x| x / 1e3);
    Frame::from_angles(place, [own[3], own[4], own[5]].map(f64::to_radians))
}

/// The settings of a joint on one of its bodies, without those that say
/// nothing.
pub(crate) fn seat_settings(own: &Frame, side: &str) -> Vec<(String, String)> {
    let six = six(own);
    let mut found = Vec::new();
    if six[..3].iter().any(|x| *x != 0.0) {
        found.push((format!("on_{side}"), format!("{{{}, 'mm'}}", list(&six[..3]))));
    }
    if six[3..].iter().any(|x| *x != 0.0) {
        found.push((format!("turn_{side}"), format!("{{{}, 'deg'}}", list(&six[3..]))));
    }
    found
}

/// The settings that say where a joint is.
pub(crate) const SEATS: [&str; 4] = ["on_parent", "turn_parent", "on_child", "turn_child"];

/// What a mark says.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Mark {
    /// The density of parts for which nothing else is said.
    Density,
    /// A body: the path of the use of a part, its place, and what tells whether
    /// the part is still the same, if this text declares it.
    Body { path: String, at: [f64; 6], shape: Option<Vec<f64>> },
    /// A part that has no joint yet and stays at its place. The number tells
    /// whether someone changed the place.
    Place { sum: u32 },
    /// An accepted joint with its features on the parent and on the child.
    Joint { features: [Vec<Feature>; 2], sum: u32 },
}

/// Volume, centre and moments of inertia of a part with a density of one.
pub(crate) fn shape(own: &MassProperties) -> Vec<f64> {
    let i = &own.inertia;
    let [x, y, z] = own.centre;
    let all = [own.mass, x, y, z, i[0][0], i[1][1], i[2][2], i[0][1], i[1][2], i[2][0]];
    let size = libm::cbrt(own.mass);
    let most = i[0][0].max(i[1][1]).max(i[2][2]);
    let tidy = |(k, x): (usize, &f64)| {
        // What rounding leaves of zero says nothing.
        let small = 1e-12 * if k < 4 { size } else { most };
        let kept = k == 0 || x.abs() > small;
        if kept { format!("{x:.8e}").parse().unwrap_or(*x) } else { 0.0 }
    };
    all.iter().enumerate().map(tidy).collect()
}

/// Whether two parts are the same as far as mass goes.
pub(crate) fn same_shape(a: &[f64], b: &[f64]) -> bool {
    let ([a, b], true) = ([a, b], a.len() == 10 && b.len() == 10) else { return false };
    let volume = a[0].max(b[0]);
    let size = libm::cbrt(volume);
    let near = |range: std::ops::Range<usize>, most: f64| {
        a[range.clone()].iter().zip(&b[range]).all(|(a, b)| (a - b).abs() <= most)
    };
    // Another export may write other digits. Long thin parts have moments far
    // larger than those of a cube.
    let moment = a[4..7].iter().fold(volume * size * size, |most, x| most.max(*x));
    let far = a[1..4].iter().fold(size, |most, x| most.max(x.abs()));
    near(0..1, 1e-6 * volume) && near(1..4, 1e-6 * far) && near(4..10, 1e-6 * moment)
}

impl Mark {
    pub fn write(&self) -> String {
        let inner = match self {
            Self::Density => "density".into(),
            Self::Body { path, at, shape } => {
                let mut own = format!("in {} at {}", quoted(path), list(at));
                if let Some(shape) = shape {
                    let shape: Vec<String> = shape.iter().map(|x| exact(*x)).collect();
                    let _ = write!(own, " is [{}]", shape.join(" "));
                }
                own
            }
            Self::Place { sum } => format!("place {sum}"),
            Self::Joint { features, sum } => {
                let side = |own: &[Feature]| {
                    let own = own.iter().map(|own| {
                        let mut values = own.near.map(|x| x * 1e3).to_vec();
                        values.extend(own.radius.map(|x| x * 1e3));
                        let kind = if own.kind == FeatureKind::Axis { "axis" } else { "face" };
                        format!("{kind} {}", list(&values))
                    });
                    own.collect::<Vec<_>>().join(" ")
                };
                let [parent, child] = features;
                format!("parent {} child {} place {sum}", side(parent), side(child))
            }
        };
        format!("{MARK}{inner})")
    }

    /// Finds a mark in a comment, and where it is there. One that is damaged
    /// is `Err`.
    pub fn find(comment: &str) -> Option<(Result<Self, ()>, Span)> {
        let start = comment.find(MARK)?;
        let mut words = Words(&comment[start + MARK.len()..]);
        let own = Self::read(&mut words);
        let end = comment.len() - words.0.len();
        Some((own.ok_or(()), Span::new(start, end)))
    }

    fn read(words: &mut Words) -> Option<Self> {
        let own = match words.word()? {
            "density" => Self::Density,
            "in" => {
                let path = words.text()?;
                (words.word()? == "at").then_some(())?;
                let at = words.numbers()?.try_into().ok()?;
                let shape = if words.closes() {
                    None
                } else {
                    (words.word()? == "is").then_some(())?;
                    Some(words.numbers()?)
                };
                Self::Body { path, at, shape }
            }
            "place" => Self::Place { sum: words.word()?.parse().ok()? },
            "parent" => {
                let mut features = [Vec::new(), Vec::new()];
                let mut side = 0;
                loop {
                    let kind = match words.word()? {
                        "axis" => FeatureKind::Axis,
                        "face" => FeatureKind::Face,
                        "child" if side == 0 => {
                            side = 1;
                            continue;
                        }
                        "place" if side == 1 => break,
                        _ => return None,
                    };
                    let values = words.numbers()?;
                    let values: Vec<f64> = values.into_iter().map(|x| x / 1e3).collect();
                    let near = *values.first_chunk()?;
                    let radius = values.get(3).copied();
                    features[side].push(Feature { kind, near, radius, within: None });
                    if features[side].len() > 2 {
                        return None;
                    }
                }
                Self::Joint { features, sum: words.word()?.parse().ok()? }
            }
            _ => return None,
        };
        words.close().then_some(own)
    }
}

/// The words of a mark that are still to be read.
struct Words<'a>(&'a str);

impl<'a> Words<'a> {
    fn word(&mut self) -> Option<&'a str> {
        let rest = self.0.trim_start();
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len());
        let (own, rest) = rest.split_at(end);
        self.0 = rest;
        (!own.is_empty()).then_some(own)
    }

    fn text(&mut self) -> Option<String> {
        let mut rest = self.0.trim_start().strip_prefix('\'')?;
        let mut own = String::new();
        loop {
            let (head, tail) = rest.split_once('\'')?;
            own += head;
            let Some(more) = tail.strip_prefix('\'') else {
                self.0 = tail;
                return Some(own);
            };
            own.push('\'');
            rest = more;
        }
    }

    fn numbers(&mut self) -> Option<Vec<f64>> {
        let (own, rest) = self.0.trim_start().strip_prefix('[')?.split_once(']')?;
        self.0 = rest;
        let own = own.split_whitespace().map(|x| x.parse::<f64>().ok().filter(|x| x.is_finite()));
        own.collect()
    }

    fn closes(&self) -> bool {
        self.0.trim_start().starts_with(')')
    }

    fn close(&mut self) -> bool {
        let rest = self.0.trim_start().strip_prefix(')');
        self.0 = rest.unwrap_or(self.0);
        rest.is_some()
    }
}

/// A setting of an item: its name, unless it is given by its order.
#[derive(Debug, Clone)]
pub(crate) struct Given {
    pub name: Option<String>,
    /// Where the value is.
    pub value: Span,
    /// The value, if it is only a name.
    pub names: Option<String>,
    /// The value, if it is a text.
    pub text: Option<String>,
}

/// One item of a section of a mechanism.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub class: PartClass,
    pub name: String,
    pub named: Span,
    pub kind: String,
    pub settings: Vec<Given>,
    /// Without the `;` behind it.
    pub span: Span,
    pub value: Span,
    pub comment: Option<Span>,
    /// Its mark and where that is.
    pub mark: Option<(Mark, Span)>,
}

impl Item {
    /// A setting by its name or its place in the order.
    pub fn setting(&self, name: &str, place: usize) -> Option<&Given> {
        let named = self.settings.iter().find(|own| own.name.as_deref() == Some(name));
        named.or_else(|| self.settings.get(place).filter(|own| own.name.is_none()))
    }

    /// The bodies of a joint.
    pub fn ends(&self) -> Option<[&str; 2]> {
        let own = |name, place| self.setting(name, place)?.names.as_deref();
        Some([own("parent", 0)?, own("child", 1)?])
    }

    /// The body that this keeps at its place in the file until it has a joint.
    /// Something else that someone wrote in its place is a joint.
    pub fn holds(&self) -> Option<&str> {
        let waits = matches!(self.mark, Some((Mark::Place { .. }, _))) && self.kind == "fixed";
        self.ends().filter(|own| waits && own[0] == "ground").map(|own| own[1])
    }

    /// The body that this is a copy of.
    pub fn copied(&self) -> Option<&str> {
        if self.kind != "copy" || self.class != PartClass::Bodies {
            return None;
        }
        self.setting("body", 0)?.names.as_deref()
    }
}

/// A text with a mechanism.
pub(crate) struct Text {
    pub parse: Parse,
    pub own: Component,
    pub items: Vec<Item>,
    /// The parameter with the density of parts for which nothing else is said.
    pub density: Option<String>,
    /// What marks are damaged.
    pub damaged: Vec<Diagnostic>,
}

/// An error about a text that cannot be changed.
pub(crate) fn refused(text: impl Into<String>) -> Diagnostic {
    Diagnostic::error("not-changeable", text)
}

impl Text {
    pub fn new(text: &str) -> Result<Self, Vec<Diagnostic>> {
        let parse = parse("mechanism.scape", text, NATIVE);
        if !parse.is_valid() {
            return Err(parse.diagnostics());
        }
        let Some(Definition::Component(own)) = parse.ast().definition else {
            return Err(vec![refused("the text has no mechanism")]);
        };
        if !own.mechanism {
            return Err(vec![refused("the text is no mechanism but a component")]);
        }
        let mut all = Self { parse, own, items: Vec::new(), density: None, damaged: Vec::new() };
        let mut open: Vec<Section> = all.own.sections.iter().rev().cloned().collect();
        while let Some(section) = open.pop() {
            match section {
                Section::Mechanism(section) => {
                    for member in &section.members {
                        all.member(section.class, member);
                    }
                }
                Section::Members(section) => {
                    for member in &section.members {
                        let (Target::Name(name), Some(comment)) = (&member.target, &member.comment)
                        else {
                            continue;
                        };
                        if let Some((Mark::Density, _)) = all.mark(comment.span) {
                            all.density = Some(name.text.clone());
                        }
                    }
                }
                Section::If(own) => {
                    let mut inner: Vec<Section> =
                        own.clauses.into_iter().flat_map(|own| own.items).collect();
                    inner.extend(own.otherwise.into_iter().flatten());
                    open.extend(inner.into_iter().rev());
                }
                _ => {}
            }
        }
        Ok(all)
    }

    fn member(&mut self, class: PartClass, member: &rustscape_lang::syntax::ast::Member) {
        let (Target::Name(name), Some(value)) = (&member.target, &member.value) else { return };
        let (callee, arguments) = match &value.kind {
            ExprKind::Call(callee, arguments) => (&**callee, arguments.as_slice()),
            _ => (value, [].as_slice()),
        };
        let settings = arguments.iter().map(|own| Given {
            name: own.name.as_ref().map(rustscape_lang::syntax::ast::Path::text),
            value: own.value.span,
            names: if let ExprKind::Name(name) = &own.value.kind {
                Some(name.clone())
            } else {
                None
            },
            text: if let ExprKind::Text(text) = &own.value.kind {
                Some(text.clone())
            } else {
                None
            },
        });
        let settings = settings.collect();
        let comment = member.comment.as_ref().map(|own| own.span);
        let mark = comment.and_then(|own| self.mark(own));
        self.items.push(Item {
            class,
            name: name.text.clone(),
            named: name.span,
            kind: self.parse.text(callee.span).to_owned(),
            settings,
            span: member.span,
            value: value.span,
            comment,
            mark,
        });
    }

    /// The mark in a comment.
    pub fn mark(&mut self, comment: Span) -> Option<(Mark, Span)> {
        let (own, at) = Mark::find(self.parse.text(comment))?;
        let span = Span::new(comment.start + at.start, comment.start + at.end);
        if let Ok(own) = own {
            return Some((own, span));
        }
        let text = "this mark cannot be read, so the item is not compared with the file";
        self.damaged.push(self.at(Diagnostic::warning("damaged-mark", text), comment));
        None
    }

    /// A message with a place in the text.
    pub fn at(&self, own: Diagnostic, span: Span) -> Diagnostic {
        let origin: Origin = self.parse.origin(span);
        own.at(&origin, "is here").with_excerpt(self.parse.line(span))
    }

    pub fn source(&self) -> &str {
        self.parse.tree().source()
    }

    /// All names in the text, wherever they are, without comments.
    pub fn words(&self) -> impl Iterator<Item = (&str, Span)> {
        let tokens = self.parse.tree().root().tokens();
        tokens.filter(|own| own.kind() == SyntaxKind::Ident).map(|own| (own.text(), own.span()))
    }

    /// All places that use something by its name. A setting or a kind of item
    /// may have the same name as a part.
    pub fn used(&self) -> impl Iterator<Item = (&str, Span)> {
        self.words().filter(|(_, at)| {
            let before = self.source()[..at.start].trim_end();
            let after = self.source()[at.end..].trim_start();
            let is_setting = after.starts_with('=') && !after.starts_with("==");
            !before.ends_with('.') && !after.starts_with('(') && !is_setting
        })
    }

    /// All texts in quotes, wherever they are, without comments.
    pub fn quotes(&self) -> impl Iterator<Item = (String, Span)> {
        self.parse.tree().root().tokens().filter_map(|own| {
            let (mark, twice) = match own.kind() {
                SyntaxKind::SingleString => ('\'', "''"),
                SyntaxKind::DoubleString => ('"', "\"\""),
                _ => return None,
            };
            let text = own.text().strip_prefix(mark)?.strip_suffix(mark)?;
            Some((text.replace(twice, &twice[1..]), own.span()))
        })
    }

    /// Whether someone wrote something beside the mark of an item.
    pub fn has_words(&self, item: &Item) -> bool {
        item.comment.zip(item.mark.as_ref()).is_some_and(|(all, (_, own))| {
            let beside = [&self.source()[all.start..own.start], &self.source()[own.end..all.end]];
            beside.iter().any(|own| !own.trim_matches(['%', ' ', '\t', '\r']).is_empty())
        })
    }

    /// A number that changes when someone changes where a joint is.
    pub fn sum(&self, item: &Item) -> u32 {
        // Places of settings in the order in which they can be given.
        let axis = match item.kind.as_str() {
            "fixed" | "spherical" | "free" => 0,
            "universal" | "screw" | "curve" => 2,
            _ => 1,
        };
        let mut own = String::new();
        for (name, place) in SEATS.iter().zip([2, 4, 3, 5]) {
            own += name;
            if let Some(setting) = item.setting(name, place + axis) {
                let tokens = rustscape_lang::syntax::tokenize(self.parse.text(setting.value));
                let text = self.parse.text(setting.value);
                for token in tokens.0 {
                    let skip =
                        [SyntaxKind::Whitespace, SyntaxKind::Newline, SyntaxKind::Continuation];
                    if !skip.contains(&token.kind) {
                        own.push(' ');
                        own += text.get(token.span.start..token.span.end).unwrap_or_default();
                    }
                }
            }
            own.push(';');
        }
        own.bytes().fold(0x811c_9dc5, |sum, byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193))
    }

    /// How lines end here.
    pub fn newline(&self) -> &'static str {
        if self.source().contains("\r\n") { "\r\n" } else { "\n" }
    }

    /// The beginning of the line of a place.
    fn line_start(&self, at: usize) -> usize {
        self.source()[..at].rfind(['\n', '\r']).map_or(0, |own| own + 1)
    }

    /// Where the item ends with its `;` and its comment.
    pub fn end_of(&self, item: &Item) -> usize {
        if let Some(comment) = item.comment {
            return comment.end;
        }
        let rest = &self.source()[item.span.end..];
        let space = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        let more = usize::from(rest[space..].starts_with([';', ',']));
        item.span.end + if more == 1 { space + 1 } else { 0 }
    }

    /// Whether nothing else is on the lines of an item.
    fn is_alone(&self, item: &Item) -> bool {
        let source = self.source();
        let before = &source[self.line_start(item.span.start)..item.span.start];
        let after = source[self.end_of(item)..].trim_start_matches([' ', '\t']);
        before.trim().is_empty() && (after.is_empty() || after.starts_with(['\n', '\r']))
    }

    /// Takes an item away.
    pub fn delete(&self, item: &Item) -> (Span, String) {
        let (mut start, mut end) = (item.span.start, self.end_of(item));
        if self.is_alone(item) {
            start = self.line_start(start);
            let rest = &self.source()[end..];
            end += rest.find('\n').map_or(rest.len(), |own| own + 1);
        }
        (Span::new(start, end), String::new())
    }

    /// Makes an item a comment, so that nothing that someone wrote is lost.
    pub fn silence(&self, item: &Item) -> Vec<(Span, String)> {
        let (start, end) = (item.span.start, self.end_of(item));
        let text = &self.source()[start..end];
        if self.is_alone(item) {
            let lines = std::iter::once(start)
                .chain(text.match_indices('\n').map(|(at, _)| start + at + 1));
            return lines.map(|at| (Span::new(at, at), "% ".to_owned())).collect();
        }
        // What follows on the line must not become a comment too.
        let newline = self.newline();
        let text = text.replace("\r\n", "\n").replace('\n', &format!("{newline}% "));
        vec![(Span::new(start, end), format!("{newline}% {text}{newline}"))]
    }

    /// Puts items at the end of a section, which is made if there is none.
    pub fn add(&self, class: PartClass, items: &[String]) -> Option<(Span, String)> {
        if items.is_empty() {
            return None;
        }
        let newline = self.newline();
        let own = self.own.sections.iter().rev().find_map(|own| match own {
            Section::Mechanism(own) if own.class == class => Some(own),
            _ => None,
        });
        let indented = |indent: &str| -> String {
            let line = |own: &String| {
                let own = own.replace('\n', &format!("{newline}{indent}"));
                format!("{indent}{own}{newline}")
            };
            items.iter().map(line).collect()
        };
        if let Some(own) = own {
            let first = own.members.first().map(|own| own.span.start);
            let first =
                first.filter(|at| self.source()[self.line_start(*at)..*at].trim().is_empty());
            let indent = first.map_or("    ", |at| &self.source()[self.line_start(at)..at]);
            let at = own.span.end - "end".len();
            return Some(self.before(at, &indented(indent)));
        }
        let word = match class {
            PartClass::Bodies => "bodies",
            PartClass::Joints => "joints",
            PartClass::Constraints => "constraints",
            _ => return None,
        };
        let text = format!("  {word}{newline}{}  end{newline}", indented("    "));
        // Constraints come behind the joints; what else is there does not matter.
        let last = self.own.sections.iter().rev().find_map(|own| match own {
            Section::Mechanism(own) if own.class != PartClass::Sensors => Some(own.span.end),
            _ => None,
        });
        let Some(last) = last else {
            return Some(self.before(self.own.span.end - "end".len(), &text));
        };
        let rest = &self.source()[last..];
        // Behind the line, whose comment belongs to it.
        let line = rest.find('\n').map(|own| last + own + 1);
        let clear = line.filter(|line| {
            let rest = self.source()[last..*line].trim();
            rest.is_empty() || rest.starts_with('%')
        });
        Some(match clear {
            Some(at) => (Span::new(at, at), text),
            None => (Span::new(last, last), format!("{newline}{text}")),
        })
    }

    /// Puts whole lines before the line of a word, or before the word if other
    /// things are on its line.
    fn before(&self, at: usize, text: &str) -> (Span, String) {
        let start = self.line_start(at);
        if self.source()[start..at].trim().is_empty() {
            return (Span::new(start, start), text.to_owned());
        }
        (Span::new(at, at), format!("{}{text}", self.newline()))
    }

    /// The text with changes, which must not overlap.
    pub fn changed(&self, mut edits: Vec<(Span, String)>) -> Result<String, Vec<Diagnostic>> {
        edits.sort_by_key(|(span, _)| (span.start, span.end));
        let mut new = String::with_capacity(self.source().len());
        let mut done = 0;
        for (span, text) in &edits {
            let Some(between) = self.source().get(done..span.start) else {
                return Err(vec![refused("two changes of the text overlap")]);
            };
            new += between;
            new += text;
            done = span.end;
        }
        new += &self.source()[done..];
        // A mistake here must not leave a broken text.
        let parse = parse("mechanism.scape", &new, NATIVE);
        if parse.is_valid() {
            return Ok(new);
        }
        let mut errors = vec![refused("the text would not be valid after the change")];
        errors.extend(parse.diagnostics());
        Err(errors)
    }
}
