//! Bodies and joints of a mechanism, as its file lists them.

use std::collections::BTreeMap;

use rustscape_lang::model::Project;
use rustscape_lang::syntax::ast::{Expr, ExprKind, PartClass, Section, Target};

use crate::chain::{chain, sections};
use crate::hints::Hints;
use crate::picture::{Block, BlockKind, BlockPort, Carrier, End, Role, Side, Wire};

/// What wires between bodies stand for.
const FRAME: &str = "mechanism";

/// Something in a mechanism, with the names of others that it needs.
struct Item {
    class: PartClass,
    name: String,
    kind: String,
    needs: Vec<String>,
}

/// The names in an argument.
fn names<'e>(value: &'e Expr, found: &mut Vec<&'e str>) {
    match &value.kind {
        ExprKind::Name(name) => found.push(name),
        ExprKind::Matrix(rows) => rows.iter().flatten().for_each(|item| names(item, found)),
        _ => {}
    }
}

fn items(project: &Project, component: &str) -> Vec<Item> {
    let mut found: Vec<Item> = Vec::new();
    for (_, component) in chain(project, component).iter().rev() {
        sections(&component.sections, &mut |section| {
            let Section::Mechanism(section) = section else { return };
            for member in &section.members {
                let (Target::Name(name), Some(value)) = (&member.target, &member.value) else {
                    continue;
                };
                let (kind, arguments) = match &value.kind {
                    ExprKind::Call(kind, arguments) => (&**kind, arguments.as_slice()),
                    _ => (value, &[][..]),
                };
                let ExprKind::Name(kind) = &kind.kind else { continue };
                let same = |own: &Item| {
                    let port = |class| class == PartClass::Ports;
                    own.name == name.text && port(own.class) == port(section.class)
                };
                // Sections under other conditions may have one name again.
                if found.iter().any(same) {
                    continue;
                }
                let mut needs = Vec::new();
                for argument in arguments {
                    names(&argument.value, &mut needs);
                }
                found.push(Item {
                    class: section.class,
                    name: name.text.clone(),
                    kind: kind.clone(),
                    needs: needs.into_iter().map(str::to_owned).collect(),
                });
            }
        });
    }
    found
}

/// Adds blocks for bodies, joints and what else connects them. `node` gives the
/// end of a wire at a node of the mechanism.
pub fn draw(
    (project, hints): (&Project, &Hints),
    component: &str,
    blocks: &mut Vec<Block>,
    wires: &mut Vec<Wire>,
    mut node: impl FnMut(&mut Vec<Block>, &str) -> Option<End>,
) {
    let items = items(project, component);
    let frame = || Carrier::Domain(FRAME.to_owned());
    let mut known: BTreeMap<&str, usize> = BTreeMap::new();
    let add = |blocks: &mut Vec<Block>, name: &str, kind: &str| {
        blocks.push(Block {
            name: name.to_owned(),
            component: kind.to_owned(),
            kind: BlockKind::Part,
            ports: Vec::new(),
            composite: false,
            inside: None,
            place: hints.places.get(name).copied(),
            turn: hints.turn(name),
        });
        blocks.len() - 1
    };
    let listed = items.iter().filter(|item| {
        !matches!(item.class, PartClass::Ports | PartClass::Sensors) && item.name != "ground"
    });
    if items.iter().any(|item| item.needs.iter().any(|name| name == "ground")) {
        known.insert("ground", add(blocks, "ground", "world"));
    }
    for item in listed {
        known.insert(&item.name, add(blocks, &item.name, &item.kind));
    }
    // Every wire has ports of its own, so that none can be read as two.
    let port = |blocks: &mut Vec<Block>, block: usize, side: Side, other: &str, carrier| {
        let (name, label) = (other.to_owned(), String::new());
        let ports = &mut blocks[block].ports;
        ports.push(BlockPort { name, label, side, carrier, role: Role::Node });
        End { block, port: ports.len() - 1 }
    };
    for item in items.iter().filter(|item| item.class != PartClass::Sensors) {
        let mut needs: Vec<usize> =
            item.needs.iter().filter_map(|name| known.get(name.as_str()).copied()).collect();
        needs.dedup();
        if item.class == PartClass::Ports {
            let Some(end) = node(blocks, &item.name) else { continue };
            for block in needs {
                let carrier = blocks[end.block].ports[end.port].carrier.clone();
                let other = port(blocks, block, Side::Left, &item.name, carrier.clone());
                wires.push(Wire { carrier, ends: vec![end, other] });
            }
            continue;
        }
        let Some(own) = known.get(item.name.as_str()).copied() else { continue };
        // A joint is between its parent at the left and its child at the right.
        for (position, block) in needs.into_iter().enumerate() {
            let (from, to) = if position == 0 { (block, own) } else { (own, block) };
            let (left, right) = (blocks[from].name.clone(), blocks[to].name.clone());
            let ends = vec![
                port(blocks, from, Side::Right, &right, frame()),
                port(blocks, to, Side::Left, &left, frame()),
            ];
            wires.push(Wire { carrier: frame(), ends });
        }
    }
}
