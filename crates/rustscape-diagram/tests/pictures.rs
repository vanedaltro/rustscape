//! Diagrams of whole models.
//!
//! What must be connected is written here by hand from the texts of the
//! models. The stored pictures show changes of the drawing; what can be wrong
//! about a drawing is checked on its lines.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape_diagram::{BlockKind, Carrier, Diagram};
use rustscape_lang::model::Project;
use rustscape_multibody::Vocabulary;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Two parts in a box with ports of its own, a domain of its own and hints.
const PLANT: [(&str, &str); 5] = [
    (
        "water.scape",
        "domain water\n variables\n  p = {0, 'Pa'};\n end\n \
         variables (Balancing = true)\n  q = {0, 'm^3/s'};\n end\nend",
    ),
    (
        "valve.scape",
        "component valve\n % A valve\n nodes\n  a = water; % A:left\n  b = water; % B:left\n end\n \
         inputs\n  s = 1; % opening\n end\n variables\n  q = {0, 'm^3/s'};\n end\n branches\n  \
         q : a.q -> b.q;\n end\n equations\n  \
         q == s*(a.p - b.p)*{1e-6, 'm^3/s/Pa'};\n end\n \
         annotations\n  b : Side = Right;\n end\nend",
    ),
    (
        "station.scape",
        "component station\n % Two valves in a row\n nodes\n  inlet = water;\n  outlet = water;\n \
         end\n inputs\n  opening = 1;\n end\n outputs\n  shown = 0;\n end\n components\n  \
         first = valve; % at(0, 1)\n  second = valve; % at(1, 0)\n end\n \
         connections\n  connect(inlet, first.a);\n  connect(first.b, second.a);\n  \
         connect(second.b, outlet);\n  connect(opening, first.s, second.s);\n end\n \
         equations\n  shown == opening;\n end\nend",
    ),
    (
        "source.scape",
        "component source\n nodes\n  a = water;\n end\n outputs\n  level = 1;\n end\n \
         variables\n  q = {0, 'm^3/s'};\n end\n branches\n  q : a.q -> *;\n end\n \
         equations\n  a.p == {1e5, 'Pa'};\n  level == 0.5;\n end\nend",
    ),
    (
        "plant.scape",
        "component plant\n % A station between a source and the open end\n components\n  \
         tank = source;\n  hall = station;\n end\n connections\n  \
         connect(tank.a, hall.inlet);\n  connect(hall.outlet, *);\n  \
         connect(tank.level, hall.opening);\n end\nend",
    ),
];

fn plant() -> Project {
    PLANT.iter().fold(Project::new(), |project, (path, text)| project.source(*path, *text))
}

fn example(path: &str) -> Project {
    Project::new().root(repository().join(path))
}

/// The ends of each wire by name, sorted, with what it carries.
fn wires(diagram: &Diagram) -> BTreeSet<String> {
    let name = |end: &rustscape_diagram::End| {
        let block = &diagram.blocks[end.block];
        match block.kind {
            BlockKind::Part => format!("{}.{}", block.name, block.ports[end.port].name),
            _ => block.name.clone(),
        }
    };
    let text = |wire: &rustscape_diagram::Wire| {
        let mut ends: Vec<String> = wire.ends.iter().map(name).collect();
        ends.sort();
        let carrier = match &wire.carrier {
            Carrier::Domain(domain) => domain.rsplit('.').next().unwrap_or(domain),
            Carrier::Signal => "signal",
        };
        format!("{carrier}: {}", ends.join(" "))
    };
    diagram.wires.iter().map(text).collect()
}

type Line = [i32; 4];

/// The rectangles of blocks and the lines of each wire on one level of a
/// picture without open blocks.
fn drawn(svg: &str) -> (Vec<Line>, Vec<Vec<Line>>) {
    let number = |line: &str, name: &str| -> i32 {
        let start = line.find(&format!(" {name}=\"")).unwrap() + name.len() + 3;
        line[start..].split('"').next().unwrap().parse().unwrap()
    };
    let (mut blocks, mut wires) = (Vec::new(), Vec::new());
    for line in svg.lines() {
        if line.starts_with("<g class=\"part\"") || line.starts_with("<g class=\"port\"") {
            let rectangle = &line[line.find("<rect class=\"block\"").unwrap()..];
            let (x, y) = (number(rectangle, "x"), number(rectangle, "y"));
            let size = (number(rectangle, "width"), number(rectangle, "height"));
            blocks.push([x, y, x + size.0, y + size.1]);
        }
        if line.starts_with("<g class=\"net\"") {
            let start = line.find(" d=\"").unwrap() + 4;
            let path = line[start..].split('"').next().unwrap();
            let segment = |text: &str| {
                let across = text.contains('H');
                let mut parts = text.split([' ', 'H', 'V']).map(|n| n.parse::<i32>().unwrap());
                let (x, y) = (parts.next().unwrap(), parts.next().unwrap());
                let end = parts.next().unwrap();
                if across { [x, y, end, y] } else { [x, y, x, end] }
            };
            wires.push(path.split('M').skip(1).map(segment).collect());
        }
    }
    (blocks, wires)
}

/// Whether two boxes share more than a point, where lines are thin boxes.
fn overlap(a: &Line, b: &Line) -> bool {
    let shared = |k: usize| a[k + 2].min(b[k + 2]) - a[k].max(b[k]);
    let (x, y) = (shared(0), shared(1));
    let line = |l: &Line| l[0] == l[2] || l[1] == l[3];
    if line(a) && line(b) {
        // Crossing is allowed, running along each other is not.
        return x >= 0 && y >= 0 && x.max(y) > 0;
    }
    if line(a) || line(b) {
        // A wire may end at the edge of a block.
        let (thin, thick) = if line(a) { (a, b) } else { (b, a) };
        let inside = |k: usize| thin[k + 2] > thick[k] && thin[k] < thick[k + 2];
        return inside(0) && inside(1);
    }
    x > 0 && y > 0
}

/// Checks that wires do not run through blocks or along each other, that
/// blocks do not cover each other, and that each wire is in one piece.
fn check_lines(name: &str, svg: &str) {
    let (blocks, wires) = drawn(svg);
    for (position, a) in blocks.iter().enumerate() {
        assert!(!blocks[..position].iter().any(|b| overlap(a, b)), "{name}: blocks overlap");
        for line in wires.iter().flatten() {
            assert!(!overlap(line, a), "{name}: {line:?} runs through {a:?}");
        }
    }
    for (position, own) in wires.iter().enumerate() {
        for other in wires[..position].iter().flatten() {
            for line in own {
                assert!(!overlap(line, other), "{name}: {line:?} runs along {other:?}");
            }
        }
        let touch =
            |a: &Line, b: &Line| a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3];
        let mut reached = vec![false; own.len()];
        let mut pending: Vec<usize> = if own.is_empty() { Vec::new() } else { vec![0] };
        while let Some(at) = pending.pop() {
            if !std::mem::replace(&mut reached[at], true) {
                pending.extend((0..own.len()).filter(|k| touch(&own[at], &own[*k])));
            }
        }
        assert!(reached.iter().all(|reached| *reached), "{name}: a wire has a gap");
    }
}

fn check(project: &Project, name: &str, levels: usize, wanted: &[&str]) {
    let diagram = Diagram::new(project, name, &[], levels).unwrap();
    let wanted: BTreeSet<String> = wanted.iter().map(|&wire| wire.to_owned()).collect();
    assert_eq!(wires(&diagram), wanted, "{name}");
    let svg = diagram.svg();
    if levels == 1 {
        check_lines(name, &svg);
    }
    let again = Diagram::new(project, name, &[], levels).unwrap().svg();
    assert_eq!(svg, again, "the picture of {name} depends on chance");
    let file = format!("tests/snapshots/{}-{levels}.svg", name.replace('.', "-"));
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    // Set UPDATE_SNAPSHOTS=1 to rewrite the files after a wanted change.
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, &svg).unwrap();
    }
    let stored = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(stored == svg, "the picture of {name} differs from {}", path.display());
}

#[test]
fn a_motor_has_electrical_and_mechanical_wires() {
    check(
        &example("docs/examples/motor.scape"),
        "motor",
        1,
        &[
            "electrical: battery.p winding.p",
            "electrical: coil.p winding.n",
            "electrical: coil.n machine.p",
            "electrical: battery.n ground.V machine.n",
            "rotational: machine.R rotor.I",
            "rotational: fan.R rotor.J",
            "rotational: fan.C frame.W machine.C",
        ],
    );
}

#[test]
fn a_mechanism_has_its_bodies_and_joints() {
    // A joint is between its two bodies, and a cable meets all that it touches.
    let mechanics = || Arc::new(Vocabulary);
    check(
        &example("docs/examples/mechanisms/arm.scape").mechanics(mechanics()),
        "arm",
        1,
        &[
            "mechanism: ground.shoulder shoulder.ground",
            "mechanism: shoulder.upper upper.shoulder",
            "mechanism: elbow.upper upper.elbow",
            "mechanism: elbow.lower lower.elbow",
            "rotational: motor shoulder.motor",
        ],
    );
    check(
        &example("docs/examples/mechanisms/hoist.scape").mechanics(mechanics()),
        "hoist",
        1,
        &[
            "mechanism: ground.left left.ground",
            "mechanism: left.left_weight left_weight.left",
            "mechanism: ground.right right.ground",
            "mechanism: right.right_weight right_weight.right",
            "mechanism: left_weight.rope rope.left_weight",
            "mechanism: ground.rope rope.ground",
            "mechanism: right_weight.rope rope.right_weight",
        ],
    );
}

#[test]
fn a_control_loop_has_signals() {
    check(
        &example("crates/rustscape-lang/library/examples/signal/speed_control.scape"),
        "speed_control",
        1,
        &[
            "signal: error.u1 wanted.y",
            "signal: drive.y error.u2",
            "signal: control.u error.y",
            "signal: control.y drive.u",
        ],
    );
}

#[test]
fn three_phases_are_one_wire() {
    check(
        &example("crates/rustscape-lang/library/examples/electrical/three_phase_loads.scape"),
        "three_phase_loads",
        1,
        &[
            "three_phase: in_delta.p in_star.p mains.p split.p",
            "three_phase: in_star.n star.p",
            "three_phase: delta.p in_delta.n",
            "electrical: ground.V mains.n small.n star.n",
            "three_phase: earth.V in_idle.p",
            "three_phase: idle.p in_idle.n",
            "electrical: small.p split.a",
        ],
    );
}

#[test]
fn a_part_with_ports_of_its_own_and_hints() {
    let project = plant();
    let wanted = [
        "water: first.a inlet",
        "water: first.b second.a",
        "water: outlet second.b",
        "signal: first.s opening second.s",
    ];
    check(&project, "station", 1, &wanted);
    let diagram = Diagram::new(&project, "station", &[], 1).unwrap();
    let first = &diagram.blocks[0];
    assert_eq!((first.name.as_str(), first.place), ("first", Some((0, 1))));
    let sides: Vec<_> = first.ports.iter().map(|port| (port.label.as_str(), port.side)).collect();
    // The annotation counts more than the comment.
    let (left, right) = (rustscape_diagram::Side::Left, rustscape_diagram::Side::Right);
    assert_eq!(sides, [("A", left), ("B", right), ("s", left)]);
}

#[test]
fn a_part_is_closed_unless_more_levels_are_wanted() {
    let project = plant();
    let wanted =
        ["water: hall.inlet tank.a", "water: * hall.outlet", "signal: hall.opening tank.level"];
    check(&project, "plant", 1, &wanted);
    check(&project, "plant", 2, &wanted);
    let closed = Diagram::new(&project, "plant", &[], 1).unwrap();
    assert!(closed.blocks[1].composite && closed.blocks[1].inside.is_none());
    assert!(!closed.svg().contains(">second<"));
    let open = Diagram::new(&project, "plant", &[], 2).unwrap();
    let inside = open.blocks[1].inside.as_deref().unwrap();
    assert_eq!(wires(inside), wires(&Diagram::new(&project, "station", &[], 1).unwrap()));
    assert!(open.svg().contains(">second<"));
}

/// Each level has twice the parts of the one below it.
#[test]
fn a_picture_with_too_many_parts_is_refused() {
    let mut project = Project::new().source("l0.scape", "component l0\nend");
    for level in 1..=40 {
        let text = format!(
            "component l{level}\n components\n  a = l{0};\n  b = l{0};\n end\nend",
            level - 1
        );
        project = project.source(format!("l{level}.scape"), text);
    }
    assert_eq!(Diagram::new(&project, "l40", &[], 1).unwrap().blocks.len(), 2);
    assert!(Diagram::new(&project, "l40", &[], 5).unwrap().svg().contains(">l35<"));
    // 2 + 4 + ... + 2^40 parts.
    let error = Diagram::new(&project, "l40", &[], usize::MAX).unwrap_err();
    assert_eq!(error[0].code.as_deref(), Some("not-drawable"));
    assert!(error[0].message.contains("2199023255550 parts"), "{}", error[0]);
}

/// Every model of the library is drawn without wires on top of each other.
#[test]
fn no_drawing_is_ambiguous() {
    let root = repository().join("crates/rustscape-lang/library/examples");
    let mut count = 0;
    let mut project = Project::new();
    for area in std::fs::read_dir(root).unwrap() {
        project = project.root(area.unwrap().path());
    }
    for name in project.components() {
        let diagram = Diagram::new(&project, &name, &[], 1).unwrap();
        check_lines(&name, &diagram.svg());
        count += 1;
    }
    assert!(count >= 40, "only {count} models");
}

#[test]
fn mistakes_and_missing_names_are_errors() {
    let project = plant();
    let error = Diagram::new(&project, "plnt", &[], 1).unwrap_err();
    assert_eq!(error[0].code.as_deref(), Some("unknown-name"));
    assert!(Diagram::new(&project, "valve", &[], 1).unwrap().is_empty());
    let wrong = project.source("bad.scape", "component bad\n components\n  a = none;\n end\nend");
    assert!(Diagram::new(&wrong, "bad", &[], 1).is_err());
}

/// Every colour of the picture has another one for dark pages.
#[test]
fn a_picture_for_dark_pages_differs_only_in_its_style() {
    let diagram = Diagram::new(&plant(), "plant", &[], 2).unwrap();
    let (usual, adaptive) = (diagram.svg(), diagram.adaptive_svg());
    let without_style = |svg: &str| {
        let (start, rest) = svg.split_once("<style>").unwrap();
        let (style, end) = rest.split_once("</style>").unwrap();
        (style.to_owned(), format!("{start}{end}"))
    };
    let ((usual, body), (adaptive, same)) = (without_style(&usual), without_style(&adaptive));
    assert_eq!(body, same);
    let dark = adaptive.strip_prefix(&usual).unwrap();
    assert!(dark.starts_with("@media (prefers-color-scheme:dark){"));
    for part in body.split("stroke=\"").skip(1) {
        let colour = &part[..part.find('"').unwrap()];
        assert!(colour == "#999" || dark.contains(&format!("[stroke=\"{colour}\"]")), "{colour}");
    }
}
