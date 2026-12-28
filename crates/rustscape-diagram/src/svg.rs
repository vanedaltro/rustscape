//! Drawing.

use std::collections::BTreeSet;
use std::fmt::Write;

use crate::layout::{Frame, Layout, arrange, letters, short};
use crate::picture::{Block, BlockKind, Carrier, Diagram, End, Side};

/// Colours that can be told apart, also by people with colour blindness, and
/// that are dark enough on white.
const COLOURS: [&str; 8] =
    ["#0b5fa5", "#a8430a", "#0a7a5c", "#a3306b", "#6b4fb3", "#7a5c00", "#1b7f93", "#8c2f2f"];

/// The same colours for a dark background, in the same order.
const DARK_COLOURS: [&str; 8] =
    ["#4f9fe6", "#e5824a", "#35b08a", "#d877ab", "#a08fe8", "#b89a2e", "#45aebf", "#e07272"];

/// The colour of signals, on white and on a dark background.
const SIGNAL: (&str, &str) = ("#444444", "#b5b4ad");

/// The colours of the usual domains.
const KNOWN: [(&str, usize); 7] = [
    ("electrical", 0),
    ("thermal", 1),
    ("translational", 2),
    ("magnetic", 3),
    ("rotational", 4),
    ("gas", 5),
    ("mechanism", 7),
];

fn colour(carrier: &Carrier) -> &'static str {
    let Carrier::Domain(name) = carrier else { return SIGNAL.0 };
    let own = short(name);
    let known = KNOWN.iter().find(|(other, _)| *other == own).map(|(_, k)| *k);
    // The same name always has the same colour.
    let hash = || own.bytes().fold(0_usize, |sum, byte| (sum * 31 + usize::from(byte)) % 65_521);
    COLOURS[known.unwrap_or_else(|| hash() % COLOURS.len())]
}

fn carried(carrier: &Carrier) -> &str {
    match carrier {
        Carrier::Domain(name) => name,
        Carrier::Signal => "signal",
    }
}

/// Text that cannot be read as marks. Characters that XML does not allow are
/// left out.
pub fn escape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => result.push_str("&amp;"),
            '<' => result.push_str("&lt;"),
            '>' => result.push_str("&gt;"),
            '"' => result.push_str("&quot;"),
            '\u{fffe}' | '\u{ffff}' => {}
            _ if letter.is_control() => result.push(' '),
            _ => result.push(letter),
        }
    }
    result
}

/// Shortens a text that is longer than the layout allows for.
pub fn cut(text: &str) -> String {
    if text.chars().count() <= 200 {
        return escape(text);
    }
    let start: String = text.chars().take(199).collect();
    format!("{}…", escape(&start))
}

const STYLE: &str = "\
text{font:12px sans-serif;fill:#1a1a1a}\
.name{font-weight:bold;text-anchor:middle}\
.kind{fill:#555;text-anchor:middle;font-size:11px}\
.label{font-size:10px;fill:#333}\
.end{text-anchor:end}\
.block{fill:#fff;stroke:#333;stroke-width:1.2}\
.wire{fill:none;stroke-width:1.6;stroke-linecap:round}";

/// Rules that replace the colours where the reader prefers a dark background.
fn dark() -> String {
    let mut style = "@media (prefers-color-scheme:dark){\
        text{fill:#f2f1ed}\
        .kind,.label{fill:#b5b4ad}\
        .block{fill:#262625;stroke:#a9a8a2}\
        rect[fill=\"#fff\"]{fill:#1a1a19}"
        .to_owned();
    for (light, dark) in COLOURS.into_iter().zip(DARK_COLOURS).chain([SIGNAL]) {
        let _ =
            write!(style, "[stroke=\"{light}\"]{{stroke:{dark}}}[fill=\"{light}\"]{{fill:{dark}}}");
    }
    style.push('}');
    style
}

/// Draws a diagram as a whole file, which is `adaptive` if it also has colours
/// for a dark background.
pub fn draw(diagram: &Diagram, adaptive: bool) -> String {
    let style = if adaptive { STYLE.to_owned() + &dark() } else { STYLE.to_owned() };
    let layout = arrange(diagram);
    let mut carriers = BTreeSet::new();
    collect(diagram, &mut carriers);
    let rows = i32::try_from(carriers.len()).unwrap_or(0);
    let widest = carriers.iter().map(|carrier| letters(carried(carrier))).max();
    let width = layout.width.max(widest.unwrap_or(0) + 50).max(80);
    let legend = if rows > 0 { rows * 16 + 12 } else { 0 };
    let height = layout.height + legend;
    let mut text = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" \
         width=\"{width}\" height=\"{height}\" role=\"img\">\n<title>{}</title>\n\
         <style>{style}</style>\n<rect width=\"{width}\" height=\"{height}\" fill=\"#fff\"/>\n",
        escape(&diagram.name)
    );
    body(&mut text, diagram, &layout);
    for (row, carrier) in (0..).zip(&carriers) {
        let y = layout.height + 10 + row * 16;
        let _ = writeln!(
            text,
            "<path class=\"wire\" stroke=\"{}\" d=\"M14 {y}H34\"/>\
             <text class=\"label\" x=\"40\" y=\"{}\">{}</text>",
            colour(carrier),
            y + 4,
            escape(carried(carrier))
        );
    }
    text.push_str("</svg>\n");
    text
}

/// What the wires carry, also inside open blocks.
fn collect<'d>(diagram: &'d Diagram, found: &mut BTreeSet<&'d Carrier>) {
    found.extend(diagram.wires.iter().map(|wire| &wire.carrier));
    for inside in diagram.blocks.iter().filter_map(|block| block.inside.as_deref()) {
        collect(inside, found);
    }
}

fn body(text: &mut String, diagram: &Diagram, layout: &Layout) {
    for (position, wire) in diagram.wires.iter().enumerate() {
        let name = |end: &End| {
            let block = &diagram.blocks[end.block];
            match block.kind {
                BlockKind::Part => format!("{}.{}", block.name, block.ports[end.port].name),
                _ => block.name.clone(),
            }
        };
        let names: Vec<String> = wire.ends.iter().map(name).collect();
        let _ = write!(
            text,
            "<g class=\"net\" data-carrier=\"{}\"><title>{}</title><path class=\"wire\" \
             stroke=\"{}\" d=\"",
            escape(carried(&wire.carrier)),
            escape(&names.join(" - ")),
            colour(&wire.carrier),
        );
        for ((x0, y0), (x1, y1)) in &layout.lines[position] {
            let _ = if y0 == y1 {
                write!(text, "M{x0} {y0}H{x1}")
            } else {
                write!(text, "M{x0} {y0}V{y1}")
            };
        }
        text.push_str("\"/>");
        for (x, y) in &layout.joints[position] {
            let fill = colour(&wire.carrier);
            let _ = write!(text, "<circle cx=\"{x}\" cy=\"{y}\" r=\"3\" fill=\"{fill}\"/>");
        }
        text.push_str("</g>\n");
    }
    for (position, block) in diagram.blocks.iter().enumerate() {
        draw_block(text, block, position, layout);
    }
}

fn draw_block(text: &mut String, block: &Block, position: usize, layout: &Layout) {
    let Frame { x, y, width, height } = layout.blocks[position];
    let middle = x + width / 2;
    let _ = write!(text, "<g class=\"{}\" data-name=\"{}\">", kind(block), escape(&block.name));
    match block.kind {
        BlockKind::Reference => {
            // Three shorter and shorter lines.
            let (left, _) = layout.ports[position].first().copied().unwrap_or((x, y));
            let way = if left == x { 1 } else { -1 };
            let _ = write!(text, "<title>reference</title><path class=\"block\" d=\"");
            for (step, half) in [(0, 10), (5, 6), (10, 2)] {
                let _ = write!(text, "M{} {}V{}", left + way * step, y + 12 - half, y + 12 + half);
            }
            text.push_str("\"/></g>\n");
            return;
        }
        BlockKind::Port => {
            let _ = write!(
                text,
                "<rect class=\"block\" x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" \
                 rx=\"12\"/><text class=\"name\" x=\"{middle}\" y=\"{}\">{}</text>",
                y + 16,
                cut(&block.name)
            );
        }
        BlockKind::Part => {
            let _ = write!(
                text,
                "<title>{}</title><rect class=\"block\" x=\"{x}\" y=\"{y}\" width=\"{width}\" \
                 height=\"{height}\" rx=\"4\"/>",
                escape(&block.component)
            );
            if block.composite {
                // A second frame shows that there is more inside.
                let _ = write!(
                    text,
                    "<rect fill=\"none\" stroke=\"#999\" x=\"{}\" y=\"{}\" width=\"{}\" \
                     height=\"{}\" rx=\"2\"/>",
                    x + 3,
                    y + 3,
                    width - 6,
                    height - 6
                );
            }
            let _ = write!(
                text,
                "<text class=\"name\" x=\"{middle}\" y=\"{}\">{}</text>\
                 <text class=\"kind\" x=\"{middle}\" y=\"{}\">{}</text>",
                y + 18,
                cut(&block.name),
                y + 32,
                cut(short(&block.component))
            );
        }
    }
    for (port, (at, y)) in block.ports.iter().zip(&layout.ports[position]) {
        let left = (port.side == Side::Left) != layout.turned[position];
        let _ = write!(
            text,
            "<circle cx=\"{at}\" cy=\"{y}\" r=\"3\" fill=\"{}\"/>",
            colour(&port.carrier)
        );
        if block.kind == BlockKind::Part {
            let (class, x) = if left { ("label", at + 6) } else { ("label end", at - 6) };
            let _ = write!(
                text,
                "<text class=\"{class}\" x=\"{x}\" y=\"{}\">{}</text>",
                y + 3,
                cut(&port.label)
            );
        }
    }
    if let (Some(inside), Some(own)) = (&block.inside, &layout.inside[position]) {
        let _ =
            writeln!(text, "<g transform=\"translate({} {})\">", middle - own.width / 2, y + 40);
        body(text, inside, own);
        text.push_str("</g>");
    }
    text.push_str("</g>\n");
}

fn kind(block: &Block) -> &'static str {
    match block.kind {
        BlockKind::Part => "part",
        BlockKind::Port => "port",
        BlockKind::Reference => "reference",
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn text_cannot_become_marks() {
        assert_eq!(escape("a<b & \"c\">\u{1}"), "a&lt;b &amp; &quot;c&quot;&gt; ");
        assert_eq!(cut(&"x".repeat(500)).chars().count(), 200);
    }

    #[test]
    fn usual_domains_have_colours_of_their_own() {
        let colours: BTreeSet<&str> = KNOWN
            .iter()
            .map(|(name, _)| colour(&Carrier::Domain(format!("foundation.x.{name}"))))
            .collect();
        assert_eq!(colours.len(), KNOWN.len());
    }

    #[test]
    fn dark_colours_can_be_seen_and_told_apart() {
        // The contrast of WCAG 2 with the dark background; pictures need 3.
        let brightness = |colour: &str| {
            let part = |k: usize| {
                let own = f64::from(u8::from_str_radix(&colour[k..k + 2], 16).unwrap()) / 255.0;
                if own <= 0.040_45 { own / 12.92 } else { ((own + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5)
        };
        let page = brightness("#1a1a19");
        for own in DARK_COLOURS.into_iter().chain([SIGNAL.1]) {
            assert!((brightness(own) + 0.05) / (page + 0.05) > 4.5, "{own}");
        }
        assert_eq!(BTreeSet::from(DARK_COLOURS).len(), COLOURS.len());
    }
}
