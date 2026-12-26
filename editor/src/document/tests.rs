//! A document in a window without a screen, with the real engine.

use std::time::Instant;

use gpui::{Modifiers, TestAppContext, point, px};
use serde_json::json;

use super::*;
use crate::desk::{Desk, open};
use crate::diagram::{Face, grid};
use crate::window::FIRST;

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
    desk.settle();
    assert!(desk.read(|own, _| own.now().contains("motor!") && own.now().contains("propeller")));
}

#[gpui::test]
fn the_name_in_the_text_decides_its_path(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.after("component motor");
    desk.cx.simulate_input("s");
    desk.settle();
    assert_eq!(desk.read(|own, _| (own.name().to_owned(), own.state())).0, "motors");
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
            own.set_run(vec![said], &ran, cx);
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
