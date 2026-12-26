//! Parts that were copied, and how they get into a diagram again.

use serde_json::{Value, json};

use super::grid::Cell;
use crate::document::Act;
use crate::engine::{BlockKind, Sheet, SheetBlock};
use crate::scape;

/// A part as it was when it was copied.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    name: String,
    component: String,
    cell: Cell,
    turn: u16,
    settings: Vec<(String, String)>,
}

/// A connection among copied parts: their numbers with the names of the ports.
#[derive(Clone, Debug, PartialEq)]
struct Wire {
    ends: Vec<(usize, String)>,
    /// Whether it leads to the reference.
    reference: bool,
}

/// Some parts with the connections among them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    /// In the order of the text.
    parts: Vec<Part>,
    wires: Vec<Wire>,
}

fn part(own: &SheetBlock) -> Part {
    Part {
        name: own.name.clone(),
        component: own.component.clone(),
        cell: (own.cell.column, own.cell.row),
        turn: own.turn,
        settings: own.settings.iter().map(|own| (own.name.clone(), own.value.clone())).collect(),
    }
}

/// Whether a text without comments has a name as a whole word.
fn uses(text: &str, name: &str) -> bool {
    text.split(|own: char| !own.is_alphanumeric() && own != '_').any(|own| own == name)
}

impl Clip {
    /// Copies those of some blocks that are parts.
    pub fn new(sheet: &Sheet, blocks: &[usize]) -> Self {
        let is_part =
            |own: &usize| sheet.blocks.get(*own).is_some_and(|own| own.kind == BlockKind::Part);
        let mut chosen: Vec<usize> = blocks.iter().copied().filter(is_part).collect();
        chosen.sort_by_key(|own| sheet.blocks[*own].span);
        let wires = sheet.wires.iter().filter_map(|wire| {
            let kind = |end: &(usize, usize)| sheet.blocks[end.0].kind;
            let others = wire.ends.iter().filter(|own| kind(own) != BlockKind::Reference);
            let mut ends = Vec::new();
            let mut whole = true;
            for (block, port) in others {
                match chosen.iter().position(|own| own == block) {
                    Some(own) => ends.push((own, sheet.blocks[*block].ports[*port].name.clone())),
                    None => whole = false,
                }
            }
            let source = wire.ends.first().is_some_and(|own| chosen.contains(&own.0));
            let grounded = wire.ends.iter().any(|own| kind(own) == BlockKind::Reference);
            let reference = grounded && whole;
            let is_there = ends.len() + usize::from(reference) > 1;
            (is_there && !ends.is_empty() && (wire.domain.is_some() || source))
                .then_some(Wire { ends, reference })
        });
        let wires = wires.collect();
        Self { parts: chosen.iter().map(|own| part(&sheet.blocks[*own])).collect(), wires }
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// Where the parts stood.
    pub fn cells(&self) -> Vec<Cell> {
        self.parts.iter().map(|own| own.cell).collect()
    }

    /// The names that the parts had.
    pub fn names(&self) -> Vec<String> {
        self.parts.iter().map(|own| own.name.clone()).collect()
    }

    /// What adds the parts to a diagram, in the places `cells`.
    pub fn paste(&self, sheet: &Sheet, text: &str, cells: &[Cell]) -> Vec<Act> {
        let is_same = |own: &Part| {
            sheet.blocks.iter().any(|other| {
                let new = part(other);
                new.name == own.name
                    && new.component == own.component
                    && new.settings == own.settings
            })
        };
        if self.parts.iter().all(is_same) {
            // The engine copies also the comments, and needs only two steps.
            let cells = cells.to_vec();
            return vec![
                json!({"act": "copy", "blocks": self.names()}).into(),
                Act::with(move |names| {
                    let places: Vec<_> = names.iter().zip(&cells).collect();
                    json!({"act": "move", "places": places})
                }),
            ];
        }
        let code = scape::without_comments(text);
        let add = |(own, cell): (&Part, &Cell)| -> Act {
            let mut action = json!({
                "act": "add", "component": own.component, "place": cell, "turn": own.turn,
                "parameters": own.settings
            });
            // Otherwise the engine finds a free name.
            if !uses(&code, &own.name) {
                action["name"] = json!(own.name);
            }
            action.into()
        };
        let connect = |own: &Wire| {
            let own = own.clone();
            Act::with(move |names| {
                let name = |(part, port): &(usize, String)| {
                    names.get(*part).map(|own| format!("{own}.{port}"))
                };
                let mut ends: Vec<String> = own.ends.iter().filter_map(name).collect();
                if own.reference {
                    ends.push("*".to_owned());
                }
                json!({"act": "connect", "ends": ends})
            })
        };
        self.parts.iter().zip(cells).map(add).chain(self.wires.iter().map(connect)).collect()
    }
}

/// What removes some blocks and wires. `wires` has an end for each.
pub fn removal(blocks: &[String], references: &[String], wires: &[String]) -> Vec<Act> {
    let cut = |end: &String| json!({"act": "cut", "end": end});
    let loose = |from: &String| json!({"act": "detach", "end": "*", "from": from});
    let rest = references.iter().filter(|own| !wires.contains(own));
    let mut all: Vec<Value> = wires.iter().map(cut).chain(rest.map(loose)).collect();
    if !blocks.is_empty() {
        all.push(json!({"act": "remove", "blocks": blocks}));
    }
    all.into_iter().map(Act::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{SheetPort, SheetWire};

    fn sheet() -> Sheet {
        let block = |name: &str, kind, start| SheetBlock {
            name: name.to_owned(),
            kind,
            component: "x.part".to_owned(),
            ports: vec![SheetPort { name: "p".to_owned(), ..SheetPort::default() }],
            span: Some((start, start + 1)),
            ..SheetBlock::default()
        };
        let domain = Some("x.electrical".to_owned());
        Sheet {
            blocks: vec![
                block("a", BlockKind::Part, 9),
                block("b", BlockKind::Part, 5),
                block("*", BlockKind::Reference, 0),
                block("c", BlockKind::Part, 20),
            ],
            wires: vec![
                SheetWire { domain: domain.clone(), ends: vec![(0, 0), (1, 0), (2, 0)] },
                SheetWire { domain, ends: vec![(0, 0), (3, 0)] },
            ],
            ..Sheet::default()
        }
    }

    fn actions(all: Vec<Act>, names: &[&str]) -> Vec<Value> {
        let names: Vec<String> = names.iter().map(|own| (*own).to_owned()).collect();
        all.into_iter().map(|own| own.action(&names)).collect()
    }

    #[test]
    fn copies_have_the_connections_among_them() {
        let own = Clip::new(&sheet(), &[0, 1, 2]);
        assert_eq!(own.names(), ["b", "a"], "in the order of the text");
        assert_eq!(own.wires.len(), 1);
        assert!(own.wires[0].reference);
        assert!(!Clip::new(&sheet(), &[0]).wires.iter().any(|own| own.reference));
        assert!(Clip::new(&sheet(), &[2]).is_empty());
    }

    #[test]
    fn parts_that_are_gone_are_added_again() {
        let own = Clip::new(&sheet(), &[0, 1]);
        let cells = [(1, 1), (2, 1)];
        let known = actions(own.paste(&sheet(), "", &cells), &["b2", "a2"]);
        assert_eq!(known[0], json!({"act": "copy", "blocks": ["b", "a"]}));
        assert_eq!(known[1], json!({"act": "move", "places": [["b2", [1, 1]], ["a2", [2, 1]]]}));
        let gone = actions(own.paste(&Sheet::default(), "x = a + 1 % and b", &cells), &["b", "a2"]);
        assert_eq!((&gone[0]["name"], &gone[1]["name"]), (&json!("b"), &Value::Null));
        assert_eq!(gone[2], json!({"act": "connect", "ends": ["a2.p", "b.p", "*"]}));
    }

    #[test]
    fn wires_go_before_their_blocks() {
        let own = |list: &[&str]| list.iter().map(|own| (*own).to_owned()).collect::<Vec<_>>();
        let all = actions(removal(&own(&["a"]), &own(&["a.p", "b.p"]), &own(&["a.p"])), &[]);
        let acts: Vec<_> = all.iter().map(|own| own["act"].as_str().unwrap()).collect();
        assert_eq!(acts, ["cut", "detach", "remove"]);
        assert_eq!(all[1]["from"], "b.p");
    }
}
