//! Single actions on diagrams, with the exact text that comes of them.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::Arc;

use rustscape_diagram::{Action, BlockKind, Change, Sheet, apply};
use rustscape_ir::Severity;
use rustscape_lang::model::Project;
use rustscape_multibody::Vocabulary;

const CIRCUIT: &str = "\
import foundation.electrical.elements.*

component circuit
    % A small circuit

    parameters
        load = {10, 'Ohm'}; % The load
    end

    components (ExternalAccess = observe)
        % The source, with an odd  layout
        v1   =  foundation.electrical.sources.dc_voltage(v0 = {5, 'V'})  ; % Battery at(0, 1)
        r = resistor(R=load) % first
        c = capacitor;
        g = reference;
    end

    connections % who meets whom
        connect(v1.p, r.p)
        connect( r.n , c.p );   % the middle
        connect(v1.n, c.n, g.V);
    end
end
";

fn sheet(text: &str) -> Sheet {
    let name = text.split("component ").nth(1).unwrap().split_whitespace().next().unwrap();
    let project = Arc::new(Project::new().source(format!("{name}.scape"), text));
    match Sheet::new(&project, name) {
        Ok(sheet) => sheet,
        Err(errors) => panic!("{errors:?}\n{text}"),
    }
}

/// Does something, and checks that taking it back gives the same text.
fn done(sheet: &Sheet, action: &Action) -> Change {
    let change = match sheet.change(action) {
        Ok(change) => change,
        Err(errors) => panic!("{action:?}: {errors:?}"),
    };
    let new = apply(sheet.text(), &change.edits).unwrap();
    assert_eq!(new, change.sheet.text());
    assert_eq!(apply(&new, &change.undo).unwrap(), sheet.text());
    change
}

/// The code and the message of the first refusal.
fn refused(sheet: &Sheet, action: &Action) -> (String, String) {
    let refusal = sheet.change(action).expect_err("this has to be refused").swap_remove(0);
    (refusal.code.unwrap().into_owned(), refusal.message)
}

fn strings<const N: usize>(names: [&str; N]) -> Vec<String> {
    names.map(str::to_owned).to_vec()
}

fn add(component: &str) -> Action {
    Action::Add {
        component: component.to_owned(),
        name: None,
        place: None,
        turn: 0,
        parameters: Vec::new(),
    }
}

fn connect<const N: usize>(ends: [&str; N]) -> Action {
    Action::Connect { ends: strings(ends) }
}

fn remove<const N: usize>(blocks: [&str; N]) -> Action {
    Action::Remove { blocks: strings(blocks) }
}

fn rename(block: &str, name: &str) -> Action {
    Action::Rename { block: block.to_owned(), name: name.to_owned() }
}

fn place(block: &str, place: Option<(usize, usize)>) -> Action {
    Action::Move { places: vec![(block.to_owned(), place)] }
}

fn turn(block: &str, degrees: u16) -> Action {
    Action::Turn { block: block.to_owned(), degrees }
}

fn set(block: &str, parameter: &str, value: Option<&str>, unit: Option<&str>) -> Action {
    Action::Set {
        block: block.to_owned(),
        parameter: parameter.to_owned(),
        value: value.map(str::to_owned),
        unit: unit.map(str::to_owned),
    }
}

fn detach(end: &str, from: Option<&str>) -> Action {
    Action::Detach { end: end.to_owned(), from: from.map(str::to_owned) }
}

/// The lines that only the new text has, and those that only the old one had.
fn differences(old: &str, new: &str) -> (Vec<String>, Vec<String>) {
    let without = |list: &str, other: &str| {
        let mut other: Vec<&str> = other.lines().collect();
        let mut left = Vec::new();
        for line in list.lines() {
            match other.iter().position(|own| *own == line) {
                Some(position) => drop(other.remove(position)),
                None => left.push(line.trim().to_owned()),
            }
        }
        left
    };
    (without(new, old), without(old, new))
}

#[test]
fn places_are_those_of_the_text() {
    let sheet = sheet(CIRCUIT);
    let text = |span: rustscape_lang::syntax::Span| &CIRCUIT[span.start..span.end];
    let block = sheet.diagram.blocks.iter().position(|block| block.name == "v1").unwrap();
    let own = &sheet.blocks[block];
    assert_eq!(text(own.name.unwrap()), "v1");
    assert_eq!(text(own.component.unwrap()), "foundation.electrical.sources.dc_voltage");
    assert_eq!(text(own.place.unwrap()), "at(0, 1)");
    assert_eq!(own.turn, None);
    assert_eq!(own.settings.len(), 1);
    assert_eq!((own.settings[0].name.as_str(), own.settings[0].value.as_str()), ("v0", "{5, 'V'}"));
    assert_eq!(text(own.settings[0].span), "v0 = {5, 'V'}");
    let connections: Vec<&str> = sheet.connections.iter().map(|own| text(own.span)).collect();
    assert_eq!(
        connections,
        ["connect(v1.p, r.p)", "connect( r.n , c.p )", "connect(v1.n, c.n, g.V)"]
    );
    for own in &sheet.connections {
        for end in &own.ends {
            let names: Vec<String> =
                end.ends.iter().map(|end| sheet.diagram.end_name(*end)).collect();
            assert_eq!(names, [text(end.span)]);
        }
        assert_eq!(own.wires.len(), 1);
    }
}

#[test]
fn adding_puts_one_line_behind_the_others() {
    let sheet = sheet(CIRCUIT);
    let change = done(&sheet, &add("foundation.electrical.elements.resistor"));
    assert_eq!(change.names, ["resistor2"]);
    let (new, old) = differences(CIRCUIT, change.sheet.text());
    assert_eq!((new, old), (strings(["resistor2 = resistor;"]), Vec::new()));
    // Only what the file does not import needs its full name.
    let change = done(
        &sheet,
        &Action::Add {
            component: "foundation.electrical.sources.dc_voltage".to_owned(),
            name: Some("v2".to_owned()),
            place: Some((3, 0)),
            turn: 90,
            parameters: vec![("v0".to_owned(), "{3, 'V'}".to_owned())],
        },
    );
    let line = "v2 = foundation.electrical.sources.dc_voltage(v0 = {3, 'V'}); % turn(90) at(3, 0)";
    assert_eq!(differences(CIRCUIT, change.sheet.text()).0, [line]);
    // Taking the part out again is the same as taking back.
    let again = done(&change.sheet, &remove(["v2"]));
    assert_eq!(again.sheet.text(), CIRCUIT);
}

#[test]
fn an_empty_component_gets_sections_and_loses_them() {
    for text in [
        "component c\nend\n",
        "component c\n  % A title\nend",
        "component c end",
        "component c\r\n\t% A title\r\n\tparameters\r\n\t\tR = 1; % one\r\n\tend\r\nend\r\n",
        "component c\n  components\n    % later\n  end\nend\n",
    ] {
        let empty = sheet(text);
        let one = done(&empty, &add("foundation.electrical.elements.resistor")).sheet;
        let two = done(&one, &add("foundation.electrical.elements.capacitor")).sheet;
        let joined = done(&two, &connect(["resistor.p", "capacitor.p"])).sheet;
        let grounded = done(&joined, &connect(["resistor.n", "*"])).sheet;
        assert!(!text.contains('\r') || !grounded.text().replace("\r\n", "").contains('\n'));
        let one = done(&grounded, &detach("resistor.n", None)).sheet;
        assert_eq!(one.text(), joined.text());
        let one = done(&one, &Action::Cut { end: "capacitor.p".to_owned() }).sheet;
        assert_eq!(one.text(), two.text());
        assert_eq!(done(&one, &remove(["capacitor", "resistor"])).sheet.text(), text);
        assert_eq!(done(&grounded, &remove(["capacitor", "resistor"])).sheet.text(), text);
    }
}

#[test]
fn removing_a_part_keeps_the_others_connected() {
    let sheet = sheet(CIRCUIT);
    let new = done(&sheet, &remove(["r"])).sheet;
    let (added, gone) = differences(CIRCUIT, new.text());
    assert_eq!(added, Vec::<String>::new());
    assert_eq!(
        gone,
        [
            "r = resistor(R=load) % first",
            "connect(v1.p, r.p)",
            "connect( r.n , c.p );   % the middle",
        ]
    );
    // One end that held two connections together leaves them connected.
    let text = "component c\n components\n  a = foundation.electrical.elements.resistor;\n  \
                b = foundation.electrical.elements.resistor;\n  \
                d = foundation.electrical.elements.resistor;\n end\n connections\n  \
                connect(a.p, b.p); % one\n  connect(b.p, d.p); % two\n end\nend\n";
    let new = done(&self::sheet(text), &remove(["b"])).sheet;
    assert!(new.text().contains("connect(a.p, d.p); % two"), "{}", new.text());
}

#[test]
fn renaming_changes_every_use_and_nothing_else() {
    let sheet = sheet(CIRCUIT);
    let new = done(&sheet, &rename("r", "wire")).sheet;
    let (added, _) = differences(CIRCUIT, new.text());
    assert_eq!(
        added,
        [
            "wire = resistor(R=load) % first",
            "connect(v1.p, wire.p)",
            "connect( wire.n , c.p );   % the middle"
        ]
    );
    assert_eq!(done(&new, &rename("wire", "r")).sheet.text(), CIRCUIT);
    assert_eq!(refused(&sheet, &rename("r", "c")).0, "duplicate-name");
    assert_eq!(refused(&sheet, &rename("r", "load")).0, "duplicate-name");
    assert_eq!(refused(&sheet, &rename("r", "2x")).0, "not-changeable");
    assert_eq!(refused(&sheet, &rename("r", "end")).0, "not-changeable");
    assert_eq!(refused(&sheet, &rename("q", "x")).0, "unknown-name");
}

#[test]
fn hints_stand_at_the_end_of_comments() {
    let sheet = sheet(CIRCUIT);
    let line = |action: &Action| {
        let new = done(&sheet, action).sheet;
        differences(CIRCUIT, new.text()).0.join("|")
    };
    let v1 = "v1   =  foundation.electrical.sources.dc_voltage(v0 = {5, 'V'})  ; % Battery";
    assert_eq!(line(&place("v1", Some((4, 5)))), format!("{v1} at(4, 5)"));
    assert_eq!(line(&place("v1", None)), v1);
    assert_eq!(line(&turn("v1", 270)), format!("{v1} turn(270) at(0, 1)"));
    assert_eq!(line(&place("r", Some((1, 0)))), "r = resistor(R=load) % first at(1, 0)");
    assert_eq!(line(&turn("c", 90)), "c = capacitor; % turn(90)");
    assert_eq!(line(&place("v1", Some((0, 1)))), "");
    let both =
        Action::Move { places: vec![("r".into(), Some((1, 0))), ("c".into(), Some((2, 0)))] };
    let new = done(&sheet, &both).sheet;
    let new = done(&new, &place("c", None)).sheet;
    let new = done(&new, &place("r", None)).sheet;
    assert_eq!(new.text(), CIRCUIT);
    assert_eq!(refused(&sheet, &turn("r", 45)).0, "not-changeable");
    assert_eq!(refused(&sheet, &place("r", Some((1000, 0)))).0, "not-changeable");
}

#[test]
fn values_are_set_and_cleared() {
    let sheet = sheet(CIRCUIT);
    let line = |action: &Action| {
        let new = done(&sheet, action).sheet;
        differences(CIRCUIT, new.text()).0.join("|")
    };
    assert_eq!(line(&set("c", "c", Some("3"), Some("uF"))), "c = capacitor(c = {3, 'uF'});");
    assert_eq!(line(&set("r", "R", Some("2*load"), None)), "r = resistor(R=2*load) % first");
    assert_eq!(line(&set("r", "R", None, None)), "r = resistor % first");
    assert_eq!(line(&set("c", "c", None, None)), "");
    for value in ["", "1; x = 2", "1 % no", "(1", "1)", "1\n2"] {
        assert_eq!(refused(&sheet, &set("r", "R", Some(value), None)).0, "not-changeable");
    }
    // Other mistakes come from the compiler.
    let errors = sheet.change(&set("r", "R", Some("{1, 'V'}"), None)).unwrap_err();
    assert!(errors.len() > 1, "{errors:?}");
    let errors = sheet.change(&set("r", "Q", Some("1"), None)).unwrap_err();
    assert!(errors.len() > 1, "{errors:?}");
}

#[test]
fn a_parameter_of_the_component_gets_a_value() {
    let give = |parameter: &str, value: &str, unit: Option<&str>| Action::Value {
        parameter: parameter.to_owned(),
        value: value.to_owned(),
        unit: unit.map(str::to_owned),
    };
    let circuit = sheet(CIRCUIT);
    let new = done(&circuit, &give("load", "4.7", Some("kOhm"))).sheet;
    let (added, _) = differences(CIRCUIT, new.text());
    assert_eq!(added, ["load = {4.7, 'kOhm'}; % The load"]);
    for (name, value) in [("R", "1"), ("c.c", "1"), ("load", "1; x = 2")] {
        assert_eq!(refused(&circuit, &give(name, value, None)).0, "not-changeable", "{name}");
    }
    // Nothing but equations, and a value with a comment.
    let text = "component a\n parameters\n  k = 2;\n  m = {1, ... % the mass\n  'kg'};\n \
                end\n variables\n  x = 1;\n end\n equations\n  x == k*m/{1, 'kg'};\n end\nend\n";
    let plain = sheet(text);
    let new = done(&plain, &give("k", "2.5", None)).sheet;
    assert_eq!(differences(text, new.text()).0, ["k = 2.5;"]);
    let (_, why) = refused(&plain, &give("m", "2", Some("kg")));
    assert!(why.contains("comments"), "{why}");
}

#[test]
fn a_part_becomes_one_of_another_component() {
    let own = "component my_resistor\n parameters\n  R = {1, 'Ohm'};\n end\n nodes\n  \
               p = foundation.electrical.electrical;\n  n = foundation.electrical.electrical;\n \
               end\n components\n  r = foundation.electrical.elements.resistor(R = R);\n end\n \
               connections\n  connect(p, r.p);\n  connect(r.n, n);\n end\nend\n";
    let project = Project::new().source("circuit.scape", CIRCUIT);
    let project = Arc::new(project.source("my_resistor.scape", own));
    let sheet = Sheet::new(&project, "circuit").unwrap();
    let replace = |block: &str, component: &str| Action::Replace {
        block: block.to_owned(),
        component: component.to_owned(),
    };
    let new = done(&sheet, &replace("r", "my_resistor")).sheet;
    let (added, gone) = differences(CIRCUIT, new.text());
    assert_eq!(added, ["r = my_resistor(R=load) % first"], "{gone:?}");
    let look = new.diagram.blocks.iter().find(|own| own.name == "r").unwrap();
    assert!(look.component == "my_resistor" && look.composite);
    assert_eq!(new.diagram.wires, sheet.diagram.wires);
    // The connections and values have to fit the other component too.
    for component in ["nothing", "foundation.mechanical.rotational.inertia", "a b"] {
        assert!(sheet.change(&replace("r", component)).is_err(), "{component}");
    }
}

#[test]
fn ports_of_different_domains_are_not_connected() {
    let text = "component c\n components\n  r = foundation.electrical.elements.resistor;\n  \
                j = foundation.mechanical.rotational.inertia;\n  \
                k = foundation.signal.sources.constant;\n  \
                m = foundation.signal.sources.constant;\n  \
                g = foundation.signal.arithmetic.gain;\n end\nend\n";
    let sheet = sheet(text);
    let port = |block: &str, input: bool| {
        let own = sheet.diagram.blocks.iter().find(|own| own.name == block).unwrap();
        let side =
            if input { rustscape_diagram::Role::Input } else { rustscape_diagram::Role::Output };
        format!("{block}.{}", own.ports.iter().find(|port| port.role == side).unwrap().name)
    };
    let (code, message) = refused(&sheet, &connect(["r.p", "j.I"]));
    assert_eq!(code, "domain-mismatch");
    assert!(message.contains("foundation.electrical.electrical"), "{message}");
    assert!(message.contains("foundation.mechanical.rotational.rotational"), "{message}");
    let (one, two, into) = (port("k", false), port("m", false), port("g", true));
    assert_eq!(refused(&sheet, &connect([one.as_str(), "r.p"])).0, "domain-mismatch");
    assert_eq!(refused(&sheet, &connect([one.as_str(), "*"])).0, "domain-mismatch");
    let (_, message) = refused(&sheet, &connect([one.as_str(), two.as_str()]));
    assert!(message.contains("both supply"), "{message}");
    // The source comes first, whatever the order of the ends.
    let new = done(&sheet, &connect([into.as_str(), one.as_str()])).sheet;
    assert!(new.text().contains(&format!("connect({one}, {into});")));
    let (_, message) = refused(&new, &connect([two.as_str(), into.as_str()]));
    assert!(message.contains("already"), "{message}");
    assert_eq!(refused(&sheet, &connect(["r.p", "r.p"])).0, "not-changeable");
    assert_eq!(refused(&sheet, &connect(["r.p", "r.x"])).0, "unknown-name");
}

#[test]
fn a_group_is_copied_with_its_connections() {
    let sheet = sheet(CIRCUIT);
    let copy = Action::Copy { blocks: strings(["r", "c", "v1"]), by: (0, 2) };
    let change = done(&sheet, &copy);
    assert_eq!(change.names, ["v2", "r2", "c2"]);
    let (added, gone) = differences(CIRCUIT, change.sheet.text());
    assert_eq!(gone, Vec::<String>::new());
    assert_eq!(
        added,
        [
            "v2 = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'}); % Battery at(0, 3)",
            "r2 = resistor(R=load); % first",
            "c2 = capacitor;",
            "connect(v2.p, r2.p);",
            "connect(r2.n, c2.p);",
            "connect(v2.n, c2.n);",
        ]
    );
    let back = done(&change.sheet, &remove(["r2", "c2", "v2"]));
    assert_eq!(back.sheet.text(), CIRCUIT);
}

#[test]
fn what_has_no_text_of_its_own_is_refused_with_a_reason() {
    // Arrays, loops, conditions and lists of ports.
    let text = "component c\n parameters\n  n = 3;\n end\n components\n  \
                x = repmat(foundation.electrical.elements.resistor, 1, 3);\n  \
                a = foundation.electrical.elements.resistor;\n  \
                b = foundation.electrical.elements.resistor;\n end\n \
                if n > 2\n  components\n   d = foundation.electrical.elements.resistor;\n  end\n  \
                connections\n   connect(d.p, a.p);\n  end\n end\n connections\n  \
                connect([a.n, b.n], [x(2).n, x(3).n]);\n  connect(x(1).n, x(2).p);\n end\n \
                for i = 1:3\n  connections\n   connect(x(i).p, b.p);\n  end\n end\nend\n";
    let sheet = sheet(text);
    let why = |action: &Action| refused(&sheet, action).1;
    assert!(why(&remove(["x(1)"])).contains("one of several"), "{}", why(&remove(["x(1)"])));
    assert!(why(&place("x(2)", Some((1, 1)))).contains("one of several"));
    assert!(why(&set("x(2)", "R", Some("1"), None)).contains("one of several"));
    assert!(why(&remove(["d"])).contains("under a condition"));
    assert!(why(&detach("d.p", None)).contains("under a condition"));
    assert!(why(&detach("x(3).p", None)).contains("in a loop"), "{}", why(&detach("x(3).p", None)));
    assert!(
        why(&detach("a.n", None)).contains("connects more than"),
        "{}",
        why(&detach("a.n", None))
    );
    // Around them, everything is possible.
    let new = done(&sheet, &connect(["x(1).n", "a.n"])).sheet;
    let new = done(&new, &detach("x(1).n", None)).sheet;
    assert!(new.text().contains("connect(x(2).p, a.n);"), "{}", new.text());
    done(&sheet, &place("d", Some((3, 3))));
    done(&sheet, &add("foundation.electrical.elements.resistor"));
}

/// A condition that is not met leaves nothing in the diagram, but its text
/// still names the part.
#[test]
fn connections_under_a_condition_that_is_not_met_keep_a_part() {
    let text = "component c\n parameters\n  n = 1;\n end\n components\n  \
                r = foundation.electrical.elements.resistor;\n  \
                q = foundation.electrical.elements.resistor;\n end\n if n > 2\n  \
                connections\n   connect(r.p, q.p);\n  end\n end\nend\n";
    let sheet = sheet(text);
    assert_eq!(sheet.diagram.wires, []);
    assert!(refused(&sheet, &remove(["r"])).1.contains("under a condition"));
    let new = done(&sheet, &rename("r", "wire")).sheet;
    assert!(new.text().contains("connect(wire.p, q.p);"));
}

#[test]
fn comments_behind_the_end_of_a_section_stay() {
    let text = "component c\n components\n  r = foundation.electrical.elements.resistor;\n  \
                q = foundation.electrical.elements.resistor;\n end\n connections\n  \
                connect(r.p, q.p);\n end % of all wires\nend\n";
    let new = done(&sheet(text), &Action::Cut { end: "r.p".to_owned() }).sheet;
    assert_eq!(new.text(), text.replace("  connect(r.p, q.p);\n", ""));
}

#[test]
fn a_hint_does_not_swallow_the_rest_of_a_line() {
    let text = "component c\n components r = foundation.electrical.elements.resistor; end\nend\n";
    let action = Action::Add {
        component: "foundation.electrical.elements.resistor".to_owned(),
        name: Some("q".to_owned()),
        place: Some((1, 2)),
        turn: 0,
        parameters: Vec::new(),
    };
    let new = done(&sheet(text), &action).sheet;
    assert!(new.text().contains("resistor; % at(1, 2)\n end\nend\n"), "{}", new.text());
}

#[test]
fn uses_in_equations_keep_a_part() {
    let text = "component c\n outputs\n  v = {0, 'V'}; % V:right\n end\n components\n  \
                r = foundation.electrical.elements.resistor;\n end\n equations\n  \
                v == r.v;\n end\nend\n";
    let sheet = sheet(text);
    let refusal = sheet.change(&remove(["r"])).unwrap_err().swap_remove(0);
    assert!(refusal.message.contains("outside of connections"), "{refusal:?}");
    let new = done(&sheet, &rename("r", "wire")).sheet;
    assert!(new.text().contains("v == wire.v;"));
    assert!(refused(&sheet, &rename("v", "u")).1.contains("by its name"));
    let new = done(&sheet, &place("v", Some((2, 0)))).sheet;
    assert!(new.text().contains("% V:right at(2, 0)\n"));
    let side = |sheet: &Sheet| {
        let own = sheet.diagram.blocks.iter().find(|own| own.name == "v").unwrap();
        own.place
    };
    assert_eq!(side(&new), Some((2, 0)));
}

#[test]
fn inherited_parts_and_the_library_cannot_be_changed() {
    let project = Project::new()
        .source(
            "base.scape",
            "component base\n components\n  r = foundation.electrical.elements.resistor;\n  \
             q = foundation.electrical.elements.resistor;\n end\n connections\n  \
             connect(r.p, q.p);\n end\nend\n",
        )
        .source("own.scape", "component own < base\nend\n");
    let project = Arc::new(project);
    let sheet = Sheet::new(&project, "own").unwrap();
    assert!(refused(&sheet, &remove(["r"])).1.contains("comes from `base`"));
    assert!(refused(&sheet, &detach("r.p", None)).1.contains("no `connect` of this text"));
    let new = done(&sheet, &connect(["r.n", "q.n"])).sheet;
    assert!(new.text().contains("connect(r.n, q.n);"));
    let sheet = Sheet::new(&project, "foundation.electrical.sources.dc_voltage").unwrap();
    assert!(refused(&sheet, &add("base")).1.contains("built-in library"));
    let errors = Sheet::new(&project, "nothing").unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some("unknown-name"));
}

#[test]
fn mistakes_in_the_text_are_told() {
    for text in [
        "component c\n components\n  r = ;\n end\nend\n",
        "component c\n components\n  r = nothing.here;\n end\nend\n",
        "component c\n components\n  r = foundation.electrical.elements.resistor;\n",
    ] {
        let project = Arc::new(Project::new().source("c.scape", text));
        let errors = Sheet::new(&project, "c").unwrap_err();
        assert_eq!(errors[0].severity, Severity::Error);
        assert_ne!(errors[0].message, "");
    }
}

#[test]
fn actions_are_objects_in_json() {
    let read = |text: &str| serde_json::from_str::<Action>(text).unwrap();
    assert_eq!(read(r#"{"act": "remove", "blocks": ["r"]}"#), remove(["r"]));
    assert_eq!(
        read(r#"{"act": "move", "places": [["r", [1, 2]], ["c", null]]}"#),
        Action::Move { places: vec![("r".into(), Some((1, 2))), ("c".into(), None)] }
    );
    assert_eq!(read(r#"{"act": "add", "component": "a.b"}"#), add("a.b"));
    assert!(serde_json::from_str::<Action>(r#"{"act": "cut", "ends": "r.p"}"#).is_err());
}

#[test]
fn a_mechanism_is_shown_and_its_bodies_can_be_moved() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/mechanisms");
    let project = Project::new().mechanics(Arc::new(Vocabulary)).root(folder);
    let project = Arc::new(project);
    let sheet = Sheet::new(&project, "arm").unwrap();
    let parts = sheet.diagram.blocks.iter().zip(&sheet.blocks);
    let parts: Vec<_> = parts.filter(|(block, _)| block.kind == BlockKind::Part).collect();
    assert!(parts.len() > 2);
    for (block, text) in parts {
        if block.name == "ground" {
            assert!(!text.movable);
            continue;
        }
        let new = done(&sheet, &place(&block.name, Some((3, 2)))).sheet;
        let new = done(&new, &turn(&block.name, 90)).sheet;
        let look = new.diagram.blocks.iter().find(|own| own.name == block.name).unwrap();
        assert_eq!((look.place, look.turn), (Some((3, 2)), 90));
        assert!(refused(&sheet, &remove([&block.name])).1.contains("mechanism"));
        assert!(refused(&sheet, &rename(&block.name, "other")).1.contains("mechanism"));
    }
    let line =
        |action: &Action| differences(sheet.text(), done(&sheet, action).sheet.text()).0.join("|");
    // Values are known by their places too, and names of bodies are none.
    let lower = &sheet.blocks[sheet.diagram.blocks.iter().position(|b| b.name == "lower").unwrap()];
    let names: Vec<&str> = lower.settings.iter().map(|own| own.name.as_str()).collect();
    assert_eq!(names, ["mass", "size", "at"]);
    assert!(lower.word.as_ref().is_some_and(|own| own.name == "block"));
    let new = line(&set("lower", "mass", Some("4"), Some("kg")));
    assert!(new.starts_with("lower = block({4, 'kg'}, [l2,"), "{new}");
    let new = line(&set("elbow", "damping", None, None));
    assert_eq!(new, "elbow = revolute(upper, lower, [0 -1 0], on_parent = l1 * [1 0 0]);");
    let new = line(&set("elbow", "stiffness", Some("2"), Some("N*m/rad")));
    assert!(new.ends_with("damping = rub, stiffness = {2, 'N*m/rad'});"), "{new}");
    let (_, why) = refused(&sheet, &set("lower", "mass", None, None));
    assert!(why.contains("by its place"), "{why}");
    assert!(sheet.change(&set("lower", "mass", Some("4"), Some("V"))).is_err());
    assert!(
        refused(&sheet, &add("foundation.electrical.elements.resistor")).1.contains("mechanism")
    );
}

#[test]
fn a_picture_shows_what_is_turned() {
    let sheet = sheet(CIRCUIT);
    let new = done(&sheet, &turn("r", 180)).sheet;
    let turns =
        |sheet: &Sheet| sheet.diagram.cells().iter().map(|cell| cell.turn).collect::<Vec<_>>();
    let block = sheet.diagram.blocks.iter().position(|block| block.name == "r").unwrap();
    assert_eq!((turns(&sheet)[block], turns(&new)[block]), (0, 180));
    assert_ne!(sheet.diagram.svg(), new.diagram.svg());
}
