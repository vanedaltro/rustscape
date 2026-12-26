//! A diagram that is changed with the mouse and with keys, with the real engine.

use gpui::{Modifiers, MouseButton, TestAppContext, point, px};

use crate::desk::{Desk, open};
use crate::diagram::Item;

const SOURCE: &str = "foundation.electrical.sources.dc_voltage";
const RESISTOR: &str = "foundation.electrical.elements.resistor";
const INDUCTOR: &str = "foundation.electrical.elements.inductor";
const GROUND: &str = "foundation.electrical.elements.reference";

fn wires(desk: &mut Desk<'_>) -> usize {
    let diagram = desk.panels().0;
    desk.cx.update(|_, cx| diagram.read(cx).drawn().0.wires().count())
}

fn join(desk: &mut Desk<'_>, from: &str, to: &str) {
    let (from, to) = (desk.place(from), desk.place(to));
    desk.drag(from, to);
    desk.answered();
}

/// The cell of a block, and how its text turns it.
fn cell(desk: &mut Desk<'_>, name: &str) -> (usize, usize, u16) {
    desk.read(|own, _| {
        let sheet = own.sheet().unwrap();
        let own = sheet.blocks.iter().find(|own| own.name == name).unwrap();
        (own.cell.column, own.cell.row, own.turn)
    })
}

/// A source with a resistor and an inductor.
fn circuit(cx: &mut TestAppContext) -> Desk<'_> {
    let mut desk = open(cx);
    desk.library();
    desk.renew();
    assert_eq!(desk.blocks().len(), 0);
    desk.bring(SOURCE, (0, 1));
    desk.bring(RESISTOR, (1, 0));
    desk.bring(INDUCTOR, (2, 1));
    desk.bring(GROUND, (1, 2));
    assert_eq!(desk.trouble(), None);
    desk
}

#[gpui::test]
fn a_circuit_is_built_with_the_mouse_alone(cx: &mut TestAppContext) {
    let mut desk = circuit(cx);
    assert_eq!(desk.blocks(), ["dc_voltage", "resistor", "inductor", "reference"]);
    assert_eq!(desk.chosen(), ["reference"], "a new part is selected");
    join(&mut desk, "dc_voltage.p", "resistor.p");
    join(&mut desk, "resistor.n", "inductor.p");
    join(&mut desk, "inductor.n", "dc_voltage.n");
    assert_eq!(wires(&mut desk), 3);
    // To the middle of a line, and not to a port.
    let diagram = desk.panels().0;
    let to = desk.cx.update(|_, cx| {
        let own = diagram.read(cx);
        let (_, ways) = own.drawn().0.wires().last().unwrap();
        let long = |own: &&[(f32, f32)]| (own[0].0 - own[1].0).abs() + (own[0].1 - own[1].1).abs();
        let lines = ways.iter().flat_map(|own| own.windows(2));
        let line = lines.max_by(|a, b| long(a).total_cmp(&long(b))).unwrap();
        let middle = (f32::midpoint(line[0].0, line[1].0), f32::midpoint(line[0].1, line[1].1));
        own.window_place(middle)
    });
    let from = desk.place("reference.V");
    desk.drag(from, to);
    desk.answered();
    assert_eq!((wires(&mut desk), desk.trouble()), (3, None), "{}", desk.said());
    desk.settle();
    assert_eq!(desk.read(|own, _| own.state()), "No mistakes", "{}", desk.said());
    // One step for each change, back to the empty model.
    for _ in 0..8 {
        desk.keys("mod-z");
    }
    assert_eq!(desk.now(), "component model\nend\n");
    for _ in 0..8 {
        desk.keys("mod-shift-z");
    }
    desk.settle();
    assert_eq!((desk.blocks().len(), wires(&mut desk)), (4, 3));
}

#[gpui::test]
fn wrong_connections_say_why_where_they_were_tried(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let before = desk.now();
    join(&mut desk, "battery.p", "rotor.I");
    let why = desk.trouble().unwrap();
    assert!(why.contains("rotational"), "{why}");
    assert_eq!(desk.now(), before);
    desk.click("rotor", Modifiers::default());
    assert_eq!(desk.trouble(), None, "the next step takes it away");
}

#[gpui::test]
fn parts_are_moved_turned_and_never_put_upon_each_other(cx: &mut TestAppContext) {
    let mut desk = circuit(cx);
    let (from, to) = (desk.place("resistor"), desk.cell((3, 0)));
    desk.drag(from, to);
    desk.answered();
    assert_eq!(cell(&mut desk, "resistor"), (3, 0, 0));
    // The cell of the inductor is taken.
    let (from, to) = (desk.place("resistor"), desk.place("inductor"));
    desk.drag(from, to);
    desk.answered();
    let own = cell(&mut desk, "resistor");
    assert_ne!((own.0, own.1), (2, 1));
    desk.keys("r");
    assert_eq!(cell(&mut desk, "resistor").2, 90);
    desk.keys("shift-r");
    assert_eq!(cell(&mut desk, "resistor").2, 0);
    // Two of them keep their distance.
    let old = [cell(&mut desk, "dc_voltage"), cell(&mut desk, "inductor")];
    desk.click("dc_voltage", Modifiers::default());
    desk.click("inductor", Modifiers::shift());
    assert_eq!(desk.chosen(), ["dc_voltage", "inductor"]);
    let from = desk.place("inductor");
    let to = desk.cell((old[1].0 + 1, old[1].1 + 2));
    desk.drag(from, to);
    desk.answered();
    let new = [cell(&mut desk, "dc_voltage"), cell(&mut desk, "inductor")];
    assert_eq!((new[1].0 - new[0].0, new[1].1 - new[0].1), (2, 0));
    assert_eq!((new[1].0, new[1].1), (3, 3));
    desk.keys("down");
    assert_eq!(cell(&mut desk, "inductor").1, 4);
    // Undo takes both back at once.
    desk.keys("mod-z mod-z");
    desk.settle();
    assert_eq!([cell(&mut desk, "dc_voltage"), cell(&mut desk, "inductor")], old);
}

#[gpui::test]
fn a_frame_selects_and_keys_copy_and_remove(cx: &mut TestAppContext) {
    let mut desk = circuit(cx);
    join(&mut desk, "dc_voltage.p", "resistor.p");
    let (from, to) = (desk.cell((0, 0)), desk.cell((3, 3)));
    let far = point(px(70.0), px(60.0));
    desk.drag(from - far, to);
    assert_eq!(desk.chosen().len(), 4);
    desk.keys("mod-c mod-v");
    assert_eq!((desk.blocks().len(), wires(&mut desk)), (8, 2), "{}", desk.said());
    assert_eq!(desk.chosen().len(), 4, "the new ones are selected");
    desk.keys("delete");
    assert_eq!((desk.blocks().len(), wires(&mut desk)), (4, 1));
    desk.keys("mod-a mod-x");
    assert!(desk.blocks().is_empty(), "{}", desk.now());
    desk.keys("mod-v");
    assert_eq!((desk.blocks().len(), wires(&mut desk)), (4, 1));
    assert_eq!(desk.blocks()[0], "dc_voltage", "names that are free stay");
    desk.keys("mod-z");
    desk.settle();
    assert!(desk.blocks().is_empty(), "one step");
    assert_eq!(desk.trouble(), None);
}

#[gpui::test]
fn a_wire_is_removed_alone(cx: &mut TestAppContext) {
    let mut desk = circuit(cx);
    join(&mut desk, "dc_voltage.p", "resistor.p");
    let diagram = desk.panels().0;
    desk.cx.update(|_, cx| diagram.update(cx, |own, cx| own.select([Item::Wire(0)].into(), cx)));
    desk.keys("backspace");
    assert_eq!((desk.blocks().len(), wires(&mut desk)), (4, 0), "{:?}", desk.trouble());
}

#[gpui::test]
fn a_part_gets_a_new_name(cx: &mut TestAppContext) {
    let mut desk = circuit(cx);
    desk.click("resistor", Modifiers::default());
    desk.keys("f2");
    desk.cx.simulate_input("load");
    desk.keys("enter");
    assert!(desk.blocks().contains(&"load".to_owned()), "{}", desk.now());
    assert_eq!(desk.chosen(), ["load"]);
    // A name that is taken stays in its field, with the reason beside it.
    desk.keys("f2");
    desk.cx.simulate_input("inductor");
    desk.keys("enter");
    assert!(desk.trouble().is_some());
    desk.keys("escape");
    assert_eq!(desk.trouble(), None);
    assert!(desk.blocks().contains(&"load".to_owned()));
    // Leaving the field is as good as the key.
    desk.keys("f2");
    desk.cx.simulate_input("heater");
    let free = desk.cell((3, 3));
    desk.cx.simulate_click(free, Modifiers::default());
    // A field hears with the next picture that it was left.
    desk.cx.update(|window, cx| window.draw(cx).clear(cx));
    desk.answered();
    assert!(desk.blocks().contains(&"heater".to_owned()), "{:?}", desk.trouble());
}

#[gpui::test]
fn what_the_mouse_began_can_be_ended_by_a_key(cx: &mut TestAppContext) {
    let mut desk = circuit(cx);
    let before = desk.now();
    let (from, to) = (desk.place("resistor"), desk.cell((3, 3)));
    let none = Modifiers::default();
    desk.cx.simulate_mouse_move(from, None, none);
    desk.cx.simulate_mouse_down(from, MouseButton::Left, none);
    desk.cx.simulate_mouse_move(to, MouseButton::Left, none);
    desk.keys("escape");
    desk.cx.simulate_mouse_up(to, MouseButton::Left, none);
    desk.answered();
    assert_eq!(desk.now(), before);
}

/// Somebody is faster than the engine: what the mouse holds is not lost.
#[gpui::test]
fn an_answer_does_not_take_a_wire_from_the_mouse(cx: &mut TestAppContext) {
    let mut desk = circuit(cx);
    let (none, left) = (Modifiers::default(), MouseButton::Left);
    let (from, to) = (desk.place("dc_voltage.p"), desk.place("resistor.p"));
    desk.cx.simulate_mouse_move(from, None, none);
    desk.cx.simulate_mouse_down(from, left, none);
    desk.cx.simulate_mouse_move(to, left, none);
    // The blocks have other numbers after this.
    desk.change(serde_json::json!({"act": "remove", "blocks": ["inductor"]}));
    desk.until(|own, _| !own.is_changing());
    assert_eq!(desk.blocks().len(), 3);
    desk.cx.simulate_mouse_up(to, left, none);
    desk.answered();
    assert_eq!((wires(&mut desk), desk.trouble()), (1, None), "{}", desk.now());
}

#[gpui::test]
fn an_answer_does_not_change_what_is_moved(cx: &mut TestAppContext) {
    let mut desk = circuit(cx);
    let (none, left) = (Modifiers::default(), MouseButton::Left);
    let old = cell(&mut desk, "inductor");
    let (from, to) = (desk.place("resistor"), desk.cell((3, 3)));
    desk.cx.simulate_mouse_move(from, None, none);
    desk.cx.simulate_mouse_down(from, left, none);
    desk.cx.simulate_mouse_move(to, left, none);
    let diagram = desk.panels().0;
    // A new part, which would be selected otherwise, comes to the same cell.
    desk.cx.update(|_, cx| {
        let at = diagram.read(cx).drawn().1.middle((3, 3));
        diagram.update(cx, |own, cx| own.put(GROUND, at, cx));
    });
    desk.answered();
    desk.cx.simulate_mouse_up(to, left, none);
    desk.answered();
    let new = cell(&mut desk, "resistor");
    let other = cell(&mut desk, "reference2");
    assert_ne!((new.0, new.1), (1, 0), "it was moved");
    assert_eq!((other.0, other.1), (3, 3));
    assert_ne!((new.0, new.1), (3, 3), "not upon the other one");
    assert_eq!(cell(&mut desk, "inductor"), old);
}

/// Words of a comment are no names, so parts that were cut keep theirs.
#[gpui::test]
fn cut_parts_come_back_with_their_names(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let names = desk.blocks();
    desk.click("rotor", Modifiers::default());
    desk.keys("mod-a mod-x");
    assert!(desk.blocks().is_empty(), "{}", desk.now());
    desk.keys("mod-v");
    assert_eq!((desk.blocks(), wires(&mut desk)), (names, 7), "{}", desk.now());
}

/// Every cell around is taken, and the part goes to the nearest free one.
#[gpui::test]
fn a_part_is_placed_in_the_middle_of_a_large_model(cx: &mut TestAppContext) {
    use std::fmt::Write as _;
    let mut desk = open(cx);
    let mut text = "component big\n    components\n".to_owned();
    for own in 0..400 {
        writeln!(text, "        r{own} = {RESISTOR}; % at({}, {})", own % 20, own / 20).unwrap();
    }
    text.push_str("    end\nend\n");
    let editor = desk.text();
    desk.cx.update(|window, cx| editor.update(cx, |own, cx| own.replace_all(text, window, cx)));
    desk.settle();
    desk.click("r210", Modifiers::default());
    desk.keys("+ + + + + +");
    let diagram = desk.panels().0;
    desk.cx.update(|_, cx| {
        let at = diagram.read(cx).drawn().1.middle((1, 1));
        diagram.update(cx, |own, cx| own.put(INDUCTOR, at, cx));
    });
    desk.answered();
    assert_eq!((desk.trouble(), desk.blocks().len()), (None, 401));
    assert_eq!(desk.chosen(), ["inductor"]);
    // It is far away, and is shown all the same.
    let bounds = desk.cx.update(|_, cx| diagram.read(cx).canvas());
    assert!(bounds.contains(&desk.place("inductor")), "{:?}", desk.place("inductor"));
}
