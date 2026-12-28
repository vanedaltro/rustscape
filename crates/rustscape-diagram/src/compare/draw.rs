//! A picture of both versions.
//!
//! What both have is grey. Each kind of difference has a sign, a word in the
//! legend and lines of its own, so nobody needs to tell colours apart.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use super::matching::{NetMatch, Side};
use super::report::{cut_to, note, notes};
use super::{ChangeKind, Comparison, PartDifference};
use crate::layout::{Frame, Layout, Spot, arrange_with, letters, short};
use crate::picture::{Block, BlockKind, Diagram, End, Side as Edge, Wire};
use crate::svg::{cut, escape};

/// Height of a line of notes in a block.
const LINE: i32 = 14;
/// Height of a row below the picture.
const ROW: i32 = 18;
/// The most rows about what is not in the picture.
const MOST_ROWS: usize = 20;
/// The most letters in one of them.
const LONGEST_ROW: usize = 110;

/// The blocks and wires of both versions with what happened to them.
#[derive(Debug, Clone)]
pub struct Drawing {
    diagram: Diagram,
    /// The changes of each block and the lines in it that describe them.
    blocks: Vec<(Vec<ChangeKind>, Vec<String>)>,
    /// What happened to each wire, or nothing if both versions have it.
    wires: Vec<Option<ChangeKind>>,
}

/// The look of a kind of change: its class and word, its sign, its colour on
/// white and on a dark background, and how its lines are.
struct Look {
    word: &'static str,
    sign: &'static str,
    light: &'static str,
    dark: &'static str,
    line: &'static str,
}

const KINDS: [ChangeKind; 5] = [
    ChangeKind::New,
    ChangeKind::Removed,
    ChangeKind::Changed,
    ChangeKind::Renamed,
    ChangeKind::Moved,
];

fn look(kind: ChangeKind) -> Look {
    let (word, sign, light, dark, line) = match kind {
        ChangeKind::New => ("new", "+", "#0b5fa5", "#5aa9ee", "stroke-width:3"),
        ChangeKind::Removed => {
            ("removed", "\u{2212}", "#a8430a", "#ef8d55", "stroke-width:2;stroke-dasharray:6 5")
        }
        ChangeKind::Changed => ("changed", "\u{2260}", "#a3306b", "#e58abb", "stroke-width:2.4"),
        ChangeKind::Renamed => ("renamed", "~", "#333333", "#e4e3dd", "stroke-width:1.8"),
        ChangeKind::Moved => {
            ("moved", "\u{2192}", "#333333", "#e4e3dd", "stroke-width:1.8;stroke-dasharray:1 4")
        }
    };
    Look { word, sign, light, dark, line }
}

impl Drawing {
    pub fn new(
        old: &Side<'_>,
        new: &Side<'_>,
        nets: &[NetMatch],
        parts: &[PartDifference],
    ) -> Self {
        let name = new.diagram.or(old.diagram).map_or_default(|own| own.name.clone());
        let mut union = Union {
            diagram: Diagram { name, blocks: Vec::new(), wires: Vec::new() },
            wires: Vec::new(),
            old_blocks: BTreeMap::new(),
        };
        union.add_blocks(old, new);
        for net in nets {
            union.add_net(old, new, net);
        }
        let blocks = union.diagram.blocks.iter().map(|block| {
            // References are those of their wire.
            let own = parts.iter().filter(|_| block.kind != BlockKind::Reference);
            let own = own.filter(|part| part.name == block.name).collect::<Vec<_>>();
            own.first().map_or_default(|part| (part.changes.clone(), notes(part)))
        });
        let blocks = blocks.collect();
        Self { diagram: union.diagram, blocks, wires: union.wires }
    }
}

/// Puts the blocks and wires of both versions into one diagram.
struct Union {
    diagram: Diagram,
    wires: Vec<Option<ChangeKind>>,
    /// Where the blocks of the old version are.
    old_blocks: BTreeMap<usize, usize>,
}

impl Union {
    fn add_blocks(&mut self, old: &Side<'_>, new: &Side<'_>) {
        // The positions of the new version stay as they are.
        self.diagram.blocks = new.diagram.map_or_default(|own| own.blocks.clone());
        let Some(before) = old.diagram else { return };
        for (name, position) in &old.blocks {
            let partner = new.blocks.iter().find(|(other, _)| other == name);
            let place = partner.map_or(self.diagram.blocks.len(), |(_, own)| *own);
            if partner.is_none() {
                self.diagram.blocks.push(before.blocks[*position].clone());
            }
            self.old_blocks.insert(*position, place);
        }
    }

    /// An end of the old version in this diagram.
    fn old_end(&mut self, before: &Diagram, end: End) -> End {
        let block = &before.blocks[end.block];
        let next = self.diagram.blocks.len();
        let place = *self.old_blocks.entry(end.block).or_insert(next);
        if place == next {
            self.diagram.blocks.push(block.clone());
        }
        let port = &block.ports[end.port];
        let ports = &mut self.diagram.blocks[place].ports;
        let known = ports.iter().position(|own| own.name == port.name);
        let position = known.unwrap_or_else(|| {
            // Another component can lack a port that the old one had.
            ports.push(port.clone());
            ports.len() - 1
        });
        End { block: place, port: position }
    }

    fn add_net(&mut self, old: &Side<'_>, new: &Side<'_>, net: &NetMatch) {
        let ends = |side: &Side<'_>, wire: Option<usize>, names: &[String]| -> Vec<End> {
            let own = wire.map_or_default(|wire| side.wires[wire].as_slice());
            own.iter().filter(|(name, _)| names.contains(name)).map(|(_, end)| *end).collect()
        };
        let kept = ends(new, net.new, &net.kept);
        let added = ends(new, net.new, &net.added);
        let removed = ends(old, net.old, &net.removed);
        let removed: Vec<End> = old.diagram.map_or_else(Vec::new, |own| {
            removed.into_iter().map(|end| self.old_end(own, end)).collect()
        });
        // A change hangs on an end that stays, best on a part.
        let is_part = |end: &&End| self.diagram.blocks[end.block].kind == BlockKind::Part;
        let start = kept.iter().find(is_part).or(kept.first()).copied();
        let with_start = |ends: Vec<End>| start.into_iter().chain(ends).collect::<Vec<End>>();
        let pieces = [
            (kept.clone(), None),
            (with_start(added), Some(ChangeKind::New)),
            (with_start(removed), Some(ChangeKind::Removed)),
        ];
        for (ends, change) in pieces {
            if ends.len() > 1 {
                self.diagram.wires.push(Wire { carrier: net.carrier.clone(), ends });
                self.wires.push(change);
            }
        }
    }
}

fn style(adaptive: bool) -> String {
    let mut style = "\
        text{font:12px sans-serif;fill:#666}\
        .name{font-weight:bold;text-anchor:middle}\
        .kind{text-anchor:middle;font-size:11px}\
        .label{font-size:10px}\
        .end{text-anchor:end}\
        .paper,.block{fill:#fff}\
        .block{stroke:#aaa;stroke-width:1.2}\
        .inner{fill:none;stroke:#bbb}\
        .wire{fill:none;stroke:#aaa;stroke-width:1.6;stroke-linecap:round}\
        .joint{fill:#aaa}\
        .note{font-size:11px}\
        .sign{fill:#fff;font-weight:bold;text-anchor:middle}\
        .row,.any .name,.any .note,.any .kind{fill:#1a1a1a}\
        .gone{text-decoration:line-through}"
        .to_owned();
    let add = |style: &mut String, dark: bool| {
        for kind in KINDS {
            let Look { word, light, dark: other, line, .. } = look(kind);
            let colour = if dark { other } else { light };
            let _ = write!(
                style,
                ".{word}>.block,.{word}>.wire{{stroke:{colour};{line}}}\
                 .{word}>.joint,.sign-{word}{{fill:{colour}}}"
            );
        }
    };
    add(&mut style, false);
    if adaptive {
        style.push_str(
            "@media (prefers-color-scheme:dark){\
             text{fill:#a5a49e}\
             .paper{fill:#1a1a19}\
             .block{fill:#262625;stroke:#77766f}\
             .inner{stroke:#66655f}\
             .wire{stroke:#77766f}\
             .joint{fill:#77766f}\
             .sign{fill:#1a1a19}\
             .row,.any .name,.any .note,.any .kind{fill:#f2f1ed}",
        );
        add(&mut style, true);
        style.push('}');
    }
    style
}

/// A disc with the sign of a kind of change.
fn sign(text: &mut String, kind: ChangeKind, (x, y): Spot) {
    let Look { word, sign, .. } = look(kind);
    let _ = write!(
        text,
        "<circle class=\"sign-{word}\" cx=\"{x}\" cy=\"{y}\" r=\"8\"/>\
         <text class=\"sign\" x=\"{x}\" y=\"{}\">{sign}</text>",
        y + 4
    );
}

/// The middle of the longest line of a wire.
fn middle(lines: &[(Spot, Spot)]) -> Option<Spot> {
    let length = |((x0, y0), (x1, y1)): &(Spot, Spot)| x1 - x0 + y1 - y0;
    // Of equal ones it is the first.
    let ((x0, y0), (x1, y1)) =
        lines.iter().rev().max_by_key(|line| length(line)).filter(|line| length(line) > 0)?;
    Some((i32::midpoint(*x0, *x1), i32::midpoint(*y0, *y1)))
}

/// What the picture says below the parts.
fn rows(comparison: &Comparison) -> Vec<String> {
    let mut rows = Vec::new();
    if comparison.is_same() {
        let moved = !comparison.parts.is_empty();
        rows.push("Both versions are the same model.".to_owned());
        rows.extend(moved.then(|| "Only places in the picture differ.".to_owned()));
    }
    let others = comparison.others.iter().map(note);
    let definitions = comparison
        .definitions
        .iter()
        .map(|name| format!("The definition `{name}`, which this model uses, has changed."));
    let all: Vec<String> = others.chain(definitions).collect();
    rows.extend(all.iter().take(MOST_ROWS).cloned());
    if all.len() > MOST_ROWS {
        rows.push(format!("and {} more", all.len() - MOST_ROWS));
    }
    rows.extend(
        comparison
            .unread
            .iter()
            .map(|name| format!("`{name}` is in another language and was not compared.")),
    );
    rows.iter().map(|row| cut_to(row, LONGEST_ROW)).collect()
}

impl Comparison {
    /// The picture as SVG, with the parts and connections of both versions. What
    /// differs has a sign, lines of its own and the old and new values.
    #[must_use]
    pub fn svg(&self) -> String {
        self.draw(false)
    }

    /// The picture as SVG with two sets of colours: the reader gets a dark
    /// background where dark pages are preferred, and that of [`svg`](Self::svg)
    /// elsewhere.
    #[must_use]
    pub fn adaptive_svg(&self) -> String {
        self.draw(true)
    }

    fn draw(&self, adaptive: bool) -> String {
        let Drawing { diagram, blocks, wires } = &self.drawing;
        let space = |(_, notes): &(Vec<ChangeKind>, Vec<String>)| {
            let widest = notes.iter().map(|note| letters(note)).max();
            let lines = i32::try_from(notes.len()).unwrap_or(0);
            widest.map_or((0, 0), |widest| (widest + 20, lines * LINE + 6))
        };
        let layout = arrange_with(diagram, &blocks.iter().map(space).collect::<Vec<_>>());
        let used: BTreeSet<ChangeKind> =
            blocks.iter().flat_map(|own| &own.0).chain(wires.iter().flatten()).copied().collect();
        let legend: Vec<ChangeKind> =
            KINDS.into_iter().filter(|kind| used.contains(kind)).collect();
        let rows = rows(self);
        let count = |length: usize| i32::try_from(length).unwrap_or(0);
        let below = count(rows.len() + usize::from(!legend.is_empty())) * ROW;
        let widest = rows.iter().map(|row| letters(row)).max().unwrap_or(0);
        let width = layout.width.max(widest + 28).max(count(legend.len()) * 90 + 28);
        let height = layout.height + below + 14;
        let title = format!("Differences between two versions of {}", self.name());
        let mut text = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" \
             width=\"{width}\" height=\"{height}\" role=\"img\">\n<title>{}</title>\n\
             <style>{}</style>\n<rect class=\"paper\" width=\"{width}\" height=\"{height}\"/>\n",
            escape(&title),
            style(adaptive)
        );
        // What differs is drawn over what does not.
        let mut order: Vec<usize> = (0..wires.len()).collect();
        order.sort_by_key(|wire| wires[*wire].is_some());
        for wire in order {
            draw_wire(&mut text, diagram, wire, wires[wire], &layout);
        }
        for (position, (block, (changes, notes))) in diagram.blocks.iter().zip(blocks).enumerate() {
            draw_block(&mut text, block, position, &layout, (changes, notes));
        }
        for (wire, change) in wires.iter().enumerate() {
            if let Some((change, spot)) = change.zip(middle(&layout.lines[wire])) {
                sign(&mut text, change, spot);
                text.push('\n');
            }
        }
        let mut y = layout.height + 10;
        for (position, kind) in legend.iter().enumerate() {
            let x = 20 + count(position) * 90;
            sign(&mut text, *kind, (x, y));
            let word = look(*kind).word;
            let _ = writeln!(
                text,
                "<text class=\"row\" x=\"{}\" y=\"{}\">{word}</text>",
                x + 13,
                y + 4
            );
        }
        y += if legend.is_empty() { 0 } else { ROW + 4 };
        for row in &rows {
            let _ = writeln!(text, "<text class=\"row\" x=\"14\" y=\"{y}\">{}</text>", escape(row));
            y += ROW;
        }
        text.push_str("</svg>\n");
        text
    }
}

fn draw_wire(
    text: &mut String,
    diagram: &Diagram,
    wire: usize,
    change: Option<ChangeKind>,
    layout: &Layout,
) {
    let class = change.map_or("same", |own| look(own).word);
    let ends = diagram.wires[wire].ends.iter().map(|end| diagram.end_name(*end));
    let names = ends.collect::<Vec<_>>().join(" - ");
    let _ = write!(
        text,
        "<g class=\"net {class}\"><title>{}: {class}</title><path class=\"wire\" d=\"",
        escape(&names)
    );
    for ((x0, y0), (x1, y1)) in &layout.lines[wire] {
        let _ = if y0 == y1 {
            write!(text, "M{x0} {y0}H{x1}")
        } else {
            write!(text, "M{x0} {y0}V{y1}")
        };
    }
    text.push_str("\"/>");
    for (x, y) in &layout.joints[wire] {
        let _ = write!(text, "<circle class=\"joint\" cx=\"{x}\" cy=\"{y}\" r=\"3\"/>");
    }
    text.push_str("</g>\n");
}

fn draw_block(
    text: &mut String,
    block: &Block,
    position: usize,
    layout: &Layout,
    (changes, notes): (&[ChangeKind], &[String]),
) {
    let Frame { x, y, width, height } = layout.blocks[position];
    let center = x + width / 2;
    if block.kind == BlockKind::Reference {
        let (left, _) = layout.ports[position].first().copied().unwrap_or((x, y));
        let way = if left == x { 1 } else { -1 };
        text.push_str("<g class=\"reference\"><title>reference</title><path class=\"block\" d=\"");
        for (step, half) in [(0, 10), (5, 6), (10, 2)] {
            let _ = write!(text, "M{} {}V{}", left + way * step, y + 12 - half, y + 12 + half);
        }
        text.push_str("\"/></g>\n");
        return;
    }
    let mut class = if block.kind == BlockKind::Port { "port" } else { "part" }.to_owned();
    if let Some(first) = changes.first() {
        let _ = write!(class, " any {}", look(*first).word);
    }
    let words: Vec<&str> = changes.iter().map(|own| look(*own).word).collect();
    let _ = write!(
        text,
        "<g class=\"{class}\" data-name=\"{}\" data-change=\"{}\">",
        escape(&block.name),
        words.join(" ")
    );
    let gone = if changes == [ChangeKind::Removed] { " gone" } else { "" };
    let port = block.kind == BlockKind::Port;
    let (tall, round, name_at) = if port { (24, 12, 16) } else { (height, 4, 18) };
    if !port {
        let _ = write!(text, "<title>{}</title>", escape(&block.component));
    }
    let _ = write!(
        text,
        "<rect class=\"block\" x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{tall}\" \
         rx=\"{round}\"/>"
    );
    if block.composite {
        let _ = write!(
            text,
            "<rect class=\"inner\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"2\"/>",
            x + 3,
            y + 3,
            width - 6,
            height - 6
        );
    }
    let _ = write!(
        text,
        "<text class=\"name{gone}\" x=\"{center}\" y=\"{}\">{}</text>",
        y + name_at,
        cut(&block.name)
    );
    if !port {
        let _ = write!(
            text,
            "<text class=\"kind\" x=\"{center}\" y=\"{}\">{}</text>",
            y + 32,
            cut(short(&block.component))
        );
    }
    for (own, (at, y)) in block.ports.iter().zip(&layout.ports[position]) {
        let _ = write!(text, "<circle class=\"joint\" cx=\"{at}\" cy=\"{y}\" r=\"3\"/>");
        if !port {
            let left = (own.side == Edge::Left) != layout.turned[position];
            let (class, x) = if left { ("label", at + 6) } else { ("label end", at - 6) };
            let _ = write!(
                text,
                "<text class=\"{class}\" x=\"{x}\" y=\"{}\">{}</text>",
                y + 3,
                cut(&own.label)
            );
        }
    }
    let lines = i32::try_from(notes.len()).unwrap_or(0);
    for (line, note) in (0..).zip(notes) {
        let _ = write!(
            text,
            "<text class=\"note\" x=\"{}\" y=\"{}\">{}</text>",
            x + 8,
            y + height - (lines - line) * LINE + 6,
            cut(note)
        );
    }
    for (place, change) in (0..).zip(changes) {
        sign(text, *change, (x + width - 8 - place * 18, y));
    }
    text.push_str("</g>\n");
}
