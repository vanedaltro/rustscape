//! Drawings in Mermaid as pictures, for the kinds that the documentation uses:
//! boxes and arrows from left to right.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::escaped;

/// The height of a box, its smallest distance to others, and that of columns.
const BOX: f64 = 40.0;
const GAP: f64 = 18.0;
const COLUMNS: f64 = 34.0;
/// About the width of a letter, and the empty space beside a text.
const LETTER: f64 = 7.9;
const EDGE: f64 = 14.0;

#[derive(Debug, PartialEq)]
struct Arrow {
    from: usize,
    to: usize,
    text: String,
    both: bool,
}

#[derive(Debug, Default, PartialEq)]
struct Drawing {
    boxes: Vec<String>,
    arrows: Vec<Arrow>,
}

/// The names of boxes with their places, while a drawing is read.
#[derive(Default)]
struct Names(BTreeMap<String, usize>);

impl Names {
    /// Reads a box such as `A` or `A[Its text]`.
    fn read(&mut self, text: &str, drawing: &mut Drawing) -> Option<usize> {
        let (name, label) = match text.split_once('[') {
            Some((name, rest)) => (name.trim(), Some(rest.trim().strip_suffix(']')?)),
            None => (text.trim(), None),
        };
        if name.is_empty() || !name.chars().all(|own| own.is_alphanumeric() || own == '_') {
            return None;
        }
        let place = *self.0.entry(name.to_owned()).or_insert_with(|| {
            drawing.boxes.push(name.to_owned());
            drawing.boxes.len() - 1
        });
        if let Some(label) = label {
            label.trim_matches('"').clone_into(&mut drawing.boxes[place]);
        }
        Some(place)
    }
}

/// Reads a drawing, or nothing if it has something that is not known here.
fn read(source: &str) -> Option<Drawing> {
    let mut lines = source.lines().map(str::trim).filter(|line| !line.is_empty());
    if !matches!(lines.next()?, "graph LR" | "flowchart LR") {
        return None;
    }
    let (mut drawing, mut names) = (Drawing::default(), Names::default());
    for line in lines {
        let (from, rest) = line.split_once("--")?;
        let (from, both) = from.strip_suffix('<').map_or((from, false), |own| (own, true));
        let rest = rest.strip_prefix('>')?;
        let (text, to) = match rest.strip_prefix('|') {
            Some(rest) => rest.split_once('|')?,
            None => ("", rest),
        };
        let from = names.read(from, &mut drawing)?;
        let to = names.read(to, &mut drawing)?;
        drawing.arrows.push(Arrow { from, to, text: text.trim().to_owned(), both });
    }
    Some(drawing)
}

impl Drawing {
    /// The column of each box, as far right as its arrows allow, or nothing if
    /// the arrows go around.
    fn columns(&self) -> Option<Vec<usize>> {
        let mut behind = vec![0; self.boxes.len()];
        for round in 0..=self.boxes.len() {
            let mut same = true;
            for own in &self.arrows {
                if behind[own.from] < behind[own.to] + 1 {
                    behind[own.from] = behind[own.to] + 1;
                    same = false;
                }
            }
            if same {
                let most = behind.iter().max()?;
                return Some(behind.iter().map(|own| most - own).collect());
            }
            if round == self.boxes.len() {
                break;
            }
        }
        None
    }

    /// The picture, whose colours come from the page.
    #[allow(clippy::cast_precision_loss)]
    fn picture(&self) -> Option<String> {
        let columns = self.columns()?;
        let count = columns.iter().max()? + 1;
        let width = |text: &str| text.chars().count() as f64 * LETTER + 2.0 * EDGE;
        let mut members = vec![Vec::new(); count];
        for (k, column) in columns.iter().enumerate() {
            members[*column].push(k);
        }
        let columns = members;
        let most = columns.iter().map(Vec::len).max()?;
        let height = most as f64 * (BOX + GAP) - GAP + 4.0;
        // The left side, the middle and the width of each box.
        let mut places = vec![(0.0, 0.0, 0.0); self.boxes.len()];
        let mut left = 2.0;
        for (k, column) in columns.iter().enumerate() {
            let wide = column.iter().map(|own| width(&self.boxes[*own])).fold(0.0, f64::max);
            let tall = column.len() as f64 * (BOX + GAP) - GAP;
            for (row, own) in column.iter().enumerate() {
                let middle = f64::midpoint(height, -tall) + row as f64 * (BOX + GAP) + BOX / 2.0;
                places[*own] = (left, middle, wide);
            }
            let leaving = self.arrows.iter().filter(|own| column.contains(&own.from));
            let text = leaving.map(|own| own.text.chars().count()).max().unwrap_or(0);
            left += wide;
            if k + 1 < count {
                left += COLUMNS + text as f64 * LETTER * 0.9;
            }
        }
        Some(self.drawn(&places, left + 2.0, height))
    }

    fn drawn(&self, places: &[(f64, f64, f64)], width: f64, height: f64) -> String {
        let mut picture = format!(
            "<svg class=\"flow\" style=\"--wide:{width:.0}px\" viewBox=\"0 0 {width:.0} {height:.0}\" width=\"{width:.0}\" \
             height=\"{height:.0}\" role=\"img\" aria-label=\"{}\">",
            escaped(&self.words())
        );
        for own in &self.arrows {
            let ((left, start, wide), (end, stop, _)) = (places[own.from], places[own.to]);
            let start_x = left + wide + if own.both { 9.0 } else { 0.0 };
            let (stop_x, middle) = (end - 9.0, f64::midpoint(start_x, end - 9.0));
            let _ = write!(
                picture,
                "<path d=\"M{start_x:.0} {start:.0}C{middle:.0} {start:.0} {middle:.0} {stop:.0} \
                 {stop_x:.0} {stop:.0}\"/><path class=\"tip\" d=\"M{end:.0} {stop:.0}l-10-5v10z\"/>"
            );
            if own.both {
                let tip = left + wide;
                let _ =
                    write!(picture, "<path class=\"tip\" d=\"M{tip:.0} {start:.0}l10-5v10z\"/>");
            }
            if !own.text.is_empty() {
                let y = f64::midpoint(start, stop) - 7.0;
                let text = escaped(&own.text);
                let _ = write!(
                    picture,
                    "<text class=\"on\" x=\"{middle:.0}\" y=\"{y:.0}\">{text}</text>"
                );
            }
        }
        for (text, (left, middle, wide)) in self.boxes.iter().zip(places) {
            let (top, x, y) = (middle - BOX / 2.0, left + wide / 2.0, middle + 5.0);
            let _ = write!(
                picture,
                "<rect x=\"{left:.0}\" y=\"{top:.0}\" width=\"{wide:.0}\" height=\"{BOX}\" rx=\"4\"/>\
                 <text x=\"{x:.0}\" y=\"{y:.0}\">{}</text>",
                escaped(text)
            );
        }
        picture + "</svg>"
    }

    /// The drawing in words, for those who do not see it.
    fn words(&self) -> String {
        let words = self.arrows.iter().map(|own| {
            let how = if own.both { "to and from" } else { "to" };
            let text = if own.text.is_empty() { String::new() } else { format!(" ({})", own.text) };
            format!("{} {how} {}{text}", self.boxes[own.from], self.boxes[own.to])
        });
        words.collect::<Vec<_>>().join("; ")
    }
}

/// The picture of a drawing, or nothing if it has parts that are not known
/// here. Its text is then shown as it is.
pub fn picture(source: &str) -> Option<String> {
    read(source)?.picture()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_stand_before_what_they_lead_to() {
        let drawing =
            read("graph LR\n A[One] --> B\n C[Three: x] -->|by, way| B\n B <--> D").unwrap();
        assert_eq!(drawing.boxes, ["One", "B", "Three: x", "D"]);
        assert_eq!(drawing.columns().unwrap(), [0, 1, 0, 2]);
        assert!(drawing.arrows[2].both);
        assert_eq!(drawing.arrows[1].text, "by, way");
        assert_eq!(drawing.words(), "One to B; Three: x to B (by, way); B to and from D");
        let picture = drawing.picture().unwrap();
        assert_eq!(picture.matches("<rect").count(), 4);
        assert_eq!(picture.matches("class=\"tip\"").count(), 4);
    }

    #[test]
    fn unknown_drawings_are_left_alone() {
        assert_eq!(picture("sequenceDiagram\n A->>B: hello"), None);
        assert_eq!(picture("graph LR\n subgraph x\n A --> B\n end"), None);
        assert_eq!(picture("graph LR\n A --> B\n B --> A"), None);
        assert_eq!(picture("graph LR"), None);
        assert_eq!(picture(""), None);
    }
}
