//! A document in a window without a screen, with the real engine.

use std::time::Instant;

use gpui::{Focusable as _, Modifiers, TestAppContext, VisualTestContext, point, px};
use gpui_component::Root;
use gpui_component::input::Undo;
use serde_json::json;

use super::*;
use crate::diagram::{Face, grid, symbol};
use crate::window::{FIRST, Shell};

struct Desk<'c> {
    document: Entity<Document>,
    cx: &'c mut VisualTestContext,
}

fn open(cx: &mut TestAppContext) -> Desk<'_> {
    // The engine is in a thread that the test does not control.
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::bind_keys(cx);
    });
    let mut document = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let shell = cx.new(|cx| Shell::new(window, cx));
        document = Some(shell.read(cx).document().clone());
        Root::new(shell, window, cx)
    });
    let mut desk = Desk { document: document.unwrap(), cx };
    desk.until(|own, _| own.is_checked() && own.is_current());
    let text = desk.text();
    desk.cx.update(|window, cx| text.update(cx, |text, cx| text.focus(window, cx)));
    desk
}

impl Desk<'_> {
    fn text(&mut self) -> Entity<EditorState> {
        self.read(|own, _| own.text().clone())
    }

    fn read<R>(&mut self, act: impl FnOnce(&Document, &gpui::App) -> R) -> R {
        let document = self.document.clone();
        self.cx.update(|_, cx| act(document.read(cx), cx))
    }

    /// Lets time pass until something is so.
    fn until(&mut self, wanted: impl Fn(&Document, &gpui::App) -> bool) {
        let begin = Instant::now();
        loop {
            self.cx.executor().advance_clock(PAUSE);
            self.cx.run_until_parked();
            if self.read(&wanted) {
                return;
            }
            assert!(begin.elapsed().as_secs() < 120, "this did not happen: {}", self.said());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn settle(&mut self) {
        self.until(|own, _| own.is_checked() && (own.is_current() || own.undrawn().is_some()));
    }

    fn said(&mut self) -> String {
        self.read(|own, _| format!("{:?}\n{}", own.messages(), own.now()))
    }

    /// Puts the cursor behind a piece of the text.
    fn after(&mut self, piece: &str) {
        let at = self.read(|own, _| own.now().find(piece).unwrap() + piece.len());
        let document = self.document.clone();
        self.cx.update(|window, cx| document.update(cx, |own, cx| own.go(at, window, cx)));
    }

    fn change(&mut self, action: Value) {
        let document = self.document.clone();
        self.cx.update(|window, cx| document.update(cx, |own, cx| own.change(action, window, cx)));
    }

    fn undo(&mut self) {
        let text = self.text();
        self.cx.update(|window, cx| {
            text.read(cx).focus_handle(cx).dispatch_action(&Undo, window, cx);
        });
        self.cx.run_until_parked();
    }

    fn blocks(&mut self) -> Vec<String> {
        self.read(|own, _| own.sheet().unwrap().blocks.iter().map(|own| own.name.clone()).collect())
    }

    /// The pieces of the text that are underlined.
    fn marked(&mut self) -> Vec<String> {
        let text = self.text();
        self.cx.update(|_, cx| {
            let text = text.read(cx);
            let marks = text.diagnostics().unwrap().iter();
            marks.map(|own| text.text().slice(own.range.clone()).to_string()).collect()
        })
    }
}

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
        assert!(desk.read(|own, _| own.can_change()), "the change brings its diagram");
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
            if let News::Refused(why) = news {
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
    assert!(desk.read(|own, _| own.sheet().unwrap().name == name && !own.can_change()));
    show(&mut desk, None);
    assert!(desk.read(|own, _| own.is_current() && own.can_change()));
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
    let own = desk.read(|own, _| grid::diagram(own.sheet().unwrap()));
    let mut seen = 0;
    for block in own.blocks() {
        let Face::Symbol(face, quarters) = &block.face else { panic!("{} has none", block.name) };
        let area = block.area();
        let middle = (f32::midpoint(area.left, area.right), f32::midpoint(area.top, area.bottom));
        let strokes = symbol::strokes(*face).into_iter();
        let ends: Vec<_> = strokes
            .map(|own| symbol::turned(own, *quarters))
            .flat_map(|own| [own[0], own[own.len() - 1]])
            .collect();
        for port in &block.ports {
            let spot = block.spot(port);
            let spot = (spot.0 - middle.0, spot.1 - middle.1);
            assert!(ends.contains(&spot), "{}.{} at {spot:?}", block.name, port.name);
            seen += 1;
        }
    }
    assert_eq!(seen, 16);
}
