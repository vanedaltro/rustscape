//! A document in a window without a screen, with the real engine.

use std::time::Instant;

use gpui::{Modifiers, TestAppContext, point, px};
use serde_json::json;

use super::*;
use crate::desk::{Desk, open};
use crate::diagram::{Face, grid};
use crate::work::FIRST;

#[gpui::test]
fn typing_changes_the_diagram_and_mistakes_keep_the_last_one(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    assert_eq!(desk.blocks().len(), 8);
    assert_eq!(desk.read(|own, _| own.state()), "No mistakes");
    desk.after("frame = foundation.mechanical.rotational.reference;");
    desk.cx.simulate_input("\nspare = resistor(R = R);");
    assert!(desk.read(|own, _| !own.is_checked() && !own.is_current()));
    desk.settle();
    assert_eq!(desk.blocks().len(), 9);
    desk.cx.simulate_input("\nother = ;");
    desk.settle();
    assert_eq!(desk.blocks().len(), 9, "the last good one stays");
    assert!(desk.read(|own, _| !own.is_current() && own.undrawn().is_some()));
    assert!(desk.read(|own, _| own.state().contains("error")));
}

#[gpui::test]
fn messages_are_underlined_behind_letters_of_several_bytes(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.after("K = ");
    desk.cx.simulate_input("nothing + ");
    desk.after("% Voltage of the battery");
    desk.cx.simulate_input(" \u{fc}ber \u{1f50b}\u{e9}");
    desk.after("parameters\n        ");
    desk.cx.simulate_input("s = \"\u{1f50b}\u{fc}\"; t = nowhere;\n        ");
    desk.settle();
    let marks = desk.marked();
    assert!(marks.contains(&"nothing".to_owned()), "{marks:?} {}", desk.said());
    assert!(marks.contains(&"nowhere".to_owned()), "{marks:?} {}", desk.said());
    // The list leads to the same places, and both move with the text at once.
    desk.after("import foundation");
    desk.cx.simulate_input("\u{20ac}");
    assert_eq!(desk.marked(), marks);
    let span = desk.read(|own, _| {
        let messages = own.messages();
        messages.iter().find(|own| own.text.contains("nowhere")).unwrap().range().unwrap()
    });
    assert_eq!(desk.read(|own, _| own.now()[span.clone()].to_owned()), "nowhere");
    let document = desk.document.clone();
    desk.cx.update(|window, cx| document.update(cx, |own, cx| own.go(span.start, window, cx)));
    let text = desk.text();
    assert_eq!(desk.cx.update(|_, cx| text.read(cx).cursor()), span.start);
}

#[gpui::test]
fn one_history_has_changes_of_text_and_diagram(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let first = desk.read(|own, _| own.now().to_owned());
    let mut texts = vec![first.clone()];
    for round in 0..2 {
        desk.after("% A DC motor");
        desk.cx.simulate_input("x\u{fc}");
        texts.push(desk.read(|own, _| own.now().to_owned()));
        desk.settle();
        let place = json!([["fan", [round, 5]], ["rotor", [round, 6]]]);
        desk.change(json!({"act": "move", "places": place}));
        desk.until(|own, _| own.now().contains(&format!("at({round}, 6)")));
        assert!(desk.read(|own, _| own.is_changeable()), "the change brings its diagram");
        let cell = desk.read(|own, _| {
            own.sheet().unwrap().blocks.iter().find(|own| own.name == "fan").unwrap().cell
        });
        assert_eq!((cell.column, cell.row), (round, 5));
        texts.push(desk.read(|own, _| own.now().to_owned()));
    }
    while let Some(text) = texts.pop() {
        assert_eq!(desk.read(|own, _| own.now().to_owned()), text);
        desk.undo();
    }
    assert_eq!(desk.read(|own, _| own.now().to_owned()), first);
    desk.settle();
    assert_eq!(desk.blocks().len(), 8);
}

#[gpui::test]
fn changes_wait_for_each_other_and_are_refused_with_a_reason(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let refused = Rc::new(std::cell::RefCell::new(Vec::new()));
    let (heard, document) = (refused.clone(), desk.document.clone());
    let _heard = desk.cx.update(|_, cx| {
        cx.subscribe(&document, move |_, news, _| {
            if let News::Refused { why, .. } = news {
                heard.borrow_mut().push(why.clone());
            }
        })
    });
    desk.change(json!({"act": "rename", "block": "fan", "name": "blades"}));
    desk.change(json!({"act": "rename", "block": "blades", "name": "propeller"}));
    desk.until(|own, _| own.now().contains("propeller"));
    assert_eq!(refused.borrow().len(), 0);
    let before = desk.read(|own, _| own.now().to_owned());
    desk.change(json!({"act": "connect", "ends": ["battery.p", "rotor.I"]}));
    let begin = Instant::now();
    while refused.borrow().is_empty() && begin.elapsed().as_secs() < 60 {
        desk.cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(refused.borrow()[0].contains("rotational"), "{refused:?}");
    assert_eq!(desk.read(|own, _| own.now().to_owned()), before);
    // What is typed at the same time is never overwritten.
    desk.change(json!({"act": "remove", "blocks": ["propeller"]}));
    desk.after("% A DC motor");
    desk.cx.simulate_input("!");
    // The change is made in the new text, when that has its diagram.
    desk.until(|own, _| !own.is_changing());
    assert!(desk.read(|own, _| own.now().contains("motor!") && !own.now().contains("propeller")));
    assert_eq!(refused.borrow().len(), 1);
}

#[gpui::test]
fn the_name_in_the_text_decides_its_path(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.after("component motor");
    desk.cx.simulate_input("s");
    desk.settle();
    assert_eq!(desk.read(|own, _| (own.name(), own.state())).0, "motors");
    assert_eq!(desk.read(|own, _| own.state()), "No mistakes");
}

#[gpui::test]
fn components_of_parts_are_shown_for_reading(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let name = "foundation.mechanical.rotational.damper".to_owned();
    assert!(desk.read(|own, _| own.others().contains(&name)));
    let document = desk.document.clone();
    let show = |desk: &mut Desk<'_>, own| {
        desk.cx.update(|_, cx| document.update(cx, |document, cx| document.show(own, cx)));
    };
    show(&mut desk, Some(name.clone()));
    assert!(desk.read(|own, _| own.sheet().is_none()));
    desk.settle();
    assert!(desk.read(|own, _| own.sheet().unwrap().name == name && !own.is_changeable()));
    show(&mut desk, None);
    assert!(desk.read(|own, _| own.is_current() && own.is_changeable()));
}

#[gpui::test]
fn a_new_model_is_shown_whatever_was_shown_before(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let name = "foundation.mechanical.rotational.damper".to_owned();
    let document = desk.document.clone();
    desk.cx.update(|_, cx| document.update(cx, |own, cx| own.show(Some(name), cx)));
    desk.settle();
    desk.renew();
    assert!(desk.read(|own, _| own.shown().is_none() && own.is_changeable()));
    assert_eq!(desk.blocks().len(), 0);
}

/// The words below the text and their colour agree.
#[gpui::test]
fn what_a_run_said_is_no_mistake_of_the_text(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let document = desk.document.clone();
    let said =
        Message { severity: "error".into(), text: "no solution".into(), ..Message::default() };
    desk.cx.update(|_, cx| {
        document.update(cx, |own, cx| {
            let ran = own.now().to_owned();
            own.set_run(vec![said], &[File::new(ran)], cx);
        });
    });
    assert_eq!(desk.read(|own, _| (own.messages().len(), own.has_errors())), (1, false));
    assert_eq!(desk.read(|own, _| own.state()), "No mistakes");
    desk.after("K = ");
    desk.cx.simulate_input("nothing + ");
    desk.settle();
    assert!(desk.read(|own, _| own.has_errors()));
}

/// Places in lines with letters of several bytes, and lines with two marks at
/// their end.
#[gpui::test]
fn changes_are_right_beside_any_letters(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    for text in [
        "component a\n    components\n        r = foundation.electrical.elements.resistor; % \u{1f50b} \u{fc}\n    end\nend\n",
        "component a\r\n    components\r\n        r = foundation.electrical.elements.resistor; % \u{1f50b} \u{fc}\r\n    end\r\nend\r\n",
    ] {
        let editor = desk.text();
        desk.cx.update(|window, cx| editor.update(cx, |own, cx| own.replace_all(text, window, cx)));
        desk.settle();
        let first = desk.now();
        assert_eq!(desk.blocks(), ["r"], "{first:?}");
        desk.change(json!({"act": "move", "places": [["r", [2, 3]]]}));
        desk.until(|own, _| !own.is_changing());
        desk.change(json!({"act": "set", "block": "r", "parameter": "R", "value": "{5, 'Ohm'}"}));
        desk.until(|own, _| !own.is_changing());
        let wanted = first
            .replace("resistor;", "resistor(R = {5, 'Ohm'});")
            .replace("\u{fc}", "\u{fc} at(2, 3)");
        assert_eq!(desk.now(), wanted);
        desk.undo();
        desk.undo();
        assert_eq!(desk.now(), first);
    }
}

#[gpui::test]
fn proposals_come_while_typing_and_replace_the_word(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let text = desk.text();
    let menu = |desk: &mut Desk<'_>| {
        desk.cx.update(|_, cx| {
            let own = text.read(cx).completion_menu_state().clone();
            own.open.then(|| own.items.iter().map(|own| own.label.clone()).collect::<Vec<_>>())
        })
    };
    let begin = "frame = foundation.mechanical.rotational.reference;";
    desk.after(begin);
    desk.cx.simulate_input("\nspare = foundation.electrical.elements.re");
    desk.until(|own, cx| own.text().read(cx).completion_menu_state().open);
    let labels = menu(&mut desk).unwrap();
    assert!(labels[0].starts_with("re") && labels.contains(&"resistor".to_owned()), "{labels:?}");
    // The answer is known for the next letter, so the menu does not go away.
    desk.cx.simulate_input("s");
    assert_eq!(menu(&mut desk).unwrap()[0], "resistor");
    desk.cx.simulate_keystrokes("enter");
    desk.cx.run_until_parked();
    let line = format!("{begin}\nspare = foundation.electrical.elements.resistor");
    assert!(desk.read(|own, _| own.now().contains(&line)), "{}", desk.said());
    assert_eq!(menu(&mut desk), None);
    // Behind a complete word, the key makes a new line.
    desk.cx.simulate_input(";\nend");
    desk.settle();
    assert_eq!(menu(&mut desk), None);
    desk.cx.simulate_keystrokes("enter");
    assert!(desk.read(|own, _| own.now().contains(&format!("{line};\nend\n"))));
    // Letters that are typed while the mouse chooses are not lost in the menu.
    desk.cx.simulate_input("\nother = foundation.electrical.elements.re");
    desk.until(|own, cx| own.text().read(cx).completion_menu_state().open);
    let place = desk.cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        let own = text.read(cx);
        own.range_to_bounds(&(own.cursor() - 1..own.cursor())).unwrap().bottom_left()
    });
    let place = place + point(px(20.0), px(24.0));
    desk.cx.simulate_mouse_move(place, None, Modifiers::default());
    desk.cx.simulate_mouse_down(place, gpui::MouseButton::Left, Modifiers::default());
    assert!(desk.cx.update(|window, cx| text.focus_handle(cx).is_focused(window)));
    desk.cx.simulate_mouse_up(place, gpui::MouseButton::Left, Modifiers::default());
    desk.cx.simulate_input(";");
    assert_eq!(menu(&mut desk), None);
    let now = desk.now();
    let line = now.lines().find(|own| own.trim_start().starts_with("other = ")).unwrap();
    assert!(line.ends_with("elements.reference;"), "{line}");
    // Everything can be asked for.
    desk.cx.simulate_keystrokes("ctrl-space");
    desk.until(|own, cx| own.text().read(cx).completion_menu_state().open);
    desk.cx.simulate_keystrokes("escape");
    assert_eq!(menu(&mut desk), None);
}

#[gpui::test]
fn names_have_documentation_below_the_mouse(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let text = desk.text();
    let at = FIRST.find("= resistor(").unwrap() + 4;
    let place = desk.cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        text.read(cx).range_to_bounds(&(at..at + 1)).unwrap().center()
    });
    desk.cx.simulate_mouse_move(place, None, Modifiers::default());
    desk.until(|own, cx| own.text().read(cx).hover_popover().is_some());
    let shown = desk.cx.update(|_, cx| format!("{:?}", text.read(cx).hover_popover()));
    assert!(shown.contains("resistor"), "{shown}");
    desk.cx.simulate_mouse_move(point(px(5.0), px(5.0)), None, Modifiers::default());
}

/// The symbols are drawn for the ports that the engine gives.
#[gpui::test]
fn lines_of_symbols_lead_to_the_ports(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let (own, _) = desk.read(|own, _| grid::diagram(own.sheet().unwrap()));
    let mut seen = 0;
    for block in own.blocks() {
        let Face::Drawing(strokes) = &block.face else { panic!("{} has none", block.name) };
        let middle = block.middle();
        for port in &block.ports {
            let spot = block.spot(port);
            let is_there = |own: &(f32, f32)| {
                (own.0 + middle.0 - spot.0).hypot(own.1 + middle.1 - spot.1) < 1e-3
            };
            assert!(strokes.iter().flatten().any(is_there), "{}.{}", block.name, port.name);
            seen += 1;
        }
    }
    assert_eq!(seen, 16);
}

/// A box with a part that has parts, as a file beside the model.
const MODEL: &str = "component room
    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {10, 'V'});
        inside = chamber;
    end
    connections
        connect(supply.p, inside.p);
        connect(supply.n, inside.n, *);
    end
end
";
const CHAMBER: &str = "component chamber
    nodes
        p = foundation.electrical.electrical; % p:left
        n = foundation.electrical.electrical; % n:right
    end
    components
        lamp = foundation.electrical.elements.resistor(R = {5, 'Ohm'});
    end
    connections
        connect(p, lamp.p);
        connect(lamp.n, n);
    end
end
";

impl Desk<'_> {
    fn act(&mut self, act: impl FnOnce(&mut Document, &mut Context<Document>)) {
        let document = self.document.clone();
        self.cx.update(|_, cx| document.update(cx, act));
        self.cx.run_until_parked();
        self.until(|own, _| !own.is_changing());
        self.settle();
    }

    fn load_files(&mut self, texts: &[&str]) {
        let files = texts.iter().map(|own| File::new(*own)).collect();
        self.act(|own, cx| own.load(files, Shapes::default(), true, cx));
    }

    fn way(&mut self) -> Vec<String> {
        self.read(|own, _| own.way())
    }
}

#[gpui::test]
fn own_components_are_opened_and_changed_with_one_history(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let first = desk.now();
    desk.load_files(&[MODEL, CHAMBER]);
    assert!(desk.read(|own, _| !own.is_changed() && own.messages().is_empty()), "{}", desk.said());
    assert!(desk.read(|own, _| own.entry("chamber").is_some_and(|own| own.ports.len() == 2)));
    desk.act(|own, cx| own.enter("inside", cx));
    assert_eq!((desk.way(), desk.now()), (vec!["room".into(), "chamber".into()], CHAMBER.into()));
    assert_eq!(desk.read(|own, _| own.prefix()).as_deref(), Some("inside."));
    assert!(desk.read(|own, _| own.is_changeable() && own.shown().is_none()));
    desk.change(
        json!({"act": "set", "block": "lamp", "parameter": "R", "value": "2", "unit": "Ohm"}),
    );
    desk.until(|own, _| own.now().contains("{2, 'Ohm'}"));
    let changed = desk.now();
    assert!(
        desk.read(|own, _| own.is_changed() && own.model().files["chamber.scape"] == own.now())
    );
    // A change that waits is made before somebody leaves.
    let document = desk.document.clone();
    desk.cx.update(|_, cx| {
        document.update(cx, |own, cx| {
            own.change(vec![json!({"act": "turn", "block": "lamp", "degrees": 90}).into()], cx);
            own.up(0, cx);
        });
    });
    desk.until(|own, _| own.is_model() && own.is_current());
    assert_eq!(desk.now(), MODEL);
    assert!(desk.read(|own, _| own.model().files["chamber.scape"].contains("90")));
    // Undo goes back the way that somebody came.
    desk.undo();
    assert!(desk.now().contains("90") && desk.way().len() == 2);
    desk.undo();
    assert_eq!(desk.now(), changed);
    desk.undo();
    assert_eq!(desk.now(), CHAMBER);
    desk.undo();
    assert_eq!((desk.now(), desk.way().len()), (MODEL.to_owned(), 1));
    assert!(desk.read(|own, _| !own.is_changed()));
    desk.undo();
    assert_eq!((desk.now(), desk.read(|own, _| own.files().len())), (first, 1));
    let text = desk.text();
    for _ in 0..3 {
        let focus = desk.cx.update(|_, cx| text.focus_handle(cx));
        desk.cx.update(|window, cx| focus.dispatch_action(&Redo, window, cx));
        desk.cx.run_until_parked();
    }
    assert_eq!((desk.now(), desk.way().len()), (changed, 2));
    desk.settle();
    assert_eq!(desk.blocks(), ["lamp", "p", "n"]);
}

#[gpui::test]
fn a_part_of_the_library_becomes_an_own_one(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let motor = "component drive\n    components\n        lamp = \
                 foundation.electrical.elements.resistor;\n    end\nend\n";
    desk.load_files(&[motor]);
    desk.act(|own, cx| own.show(Some("foundation.electrical.elements.resistor".into()), cx));
    assert!(desk.read(|own, _| own.shown().is_some() && !own.is_changeable()));
    assert_eq!(desk.read(|own, _| own.prefix()).as_deref(), Some("lamp."));
    desk.act(Document::copy_own);
    assert_eq!(desk.way(), ["drive", "my_resistor"]);
    assert!(desk.now().contains("component my_resistor"), "{}", desk.now());
    assert!(desk.read(|own, _| own.is_changeable() && own.own() == ["my_resistor"]));
    let files = desk.read(|own, _| own.files());
    assert!(files[0].text.contains("lamp = my_resistor;"), "{files:?}");
    // The same step of the history has both files.
    desk.undo();
    assert_eq!((desk.now(), desk.read(|own, _| own.files().len())), (motor.to_owned(), 1));
    // A component that nobody uses has no part that could use the copy.
    desk.act(|own, cx| own.show(Some("foundation.electrical.elements.diode".into()), cx));
    desk.act(Document::copy_own);
    assert_eq!(desk.read(|own, _| own.files().len()), 1);
}

#[gpui::test]
fn names_of_own_components_belong_to_one_file(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.load_files(&[MODEL, CHAMBER]);
    desk.act(|own, cx| own.enter("inside", cx));
    desk.after("component chamber");
    desk.cx.simulate_input("s");
    desk.settle();
    assert_eq!(desk.way(), ["room", "chambers"]);
    desk.act(|own, cx| own.up(0, cx));
    assert!(desk.read(|own, _| own.messages()[0].text.contains("chamber")), "{}", desk.said());
    // Two files with one name would be one file for the engine.
    desk.act(|own, cx| own.open_file(&place("chambers.scape", 1), cx));
    let text = desk.now().replace("component chambers", "component room");
    let editor = desk.text();
    desk.cx.update(|window, cx| editor.update(cx, |own, cx| own.replace_all(text, window, cx)));
    desk.settle();
    desk.act(|own, cx| own.up(0, cx));
    assert!(desk.now().contains("lamp"), "it stays open: {}", desk.now());
}

fn place(file: &str, line: u32) -> Place {
    Place { file: file.to_owned(), line, column: 1, text: String::new() }
}

#[gpui::test]
fn bodies_of_a_mechanism_are_set_and_moved_but_not_removed(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.load_files(&[include_str!("../../../docs/examples/mechanisms/arm.scape")]);
    let lower = desk.read(|own, _| {
        let blocks = &own.sheet().unwrap().blocks;
        blocks.iter().find(|own| own.name == "lower").unwrap().clone()
    });
    assert!(lower.fixed.is_none() && lower.locked.is_some());
    let names: Vec<&str> =
        lower.fields.as_ref().unwrap().iter().map(|own| own.name.as_str()).collect();
    assert!(names.contains(&"mass"), "{names:?}");
    desk.change(
        json!({"act": "set", "block": "lower", "parameter": "mass", "value": "4", "unit": "kg"}),
    );
    desk.until(|own, _| own.now().contains("lower = block({4, 'kg'}"));
    desk.change(json!({"act": "move", "places": [["lower", [4, 3]]]}));
    desk.until(|own, _| own.now().contains("at(4, 3)"));
    let before = desk.now();
    desk.act(|own, cx| {
        own.change(vec![json!({"act": "remove", "blocks": ["lower"]}).into()], cx);
    });
    assert_eq!(desk.now(), before);
}

#[gpui::test]
fn letters_typed_right_after_another_file_was_opened_are_a_step_of_their_own(
    cx: &mut TestAppContext,
) {
    let mut desk = open(cx);
    desk.load_files(&[MODEL, CHAMBER]);
    desk.after("component room");
    desk.cx.simulate_input("s");
    desk.act(|own, cx| own.enter("inside", cx));
    desk.after("component chamber");
    desk.cx.simulate_input("x");
    desk.act(|own, cx| own.up(0, cx));
    for wanted in
        ["component chamberx", "component chamber\n", "component rooms", "component room\n"]
    {
        desk.undo();
        assert!(desk.now().starts_with(wanted), "{wanted}: {}", desk.now());
        assert_eq!(desk.read(|own, _| own.files().len()), 2);
    }
    assert!(desk.read(|own, _| !own.is_changed()));
}
