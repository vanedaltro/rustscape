//! The panel in the window without a screen, with the real engine.

use gpui::{Modifiers, TestAppContext};

use super::*;
use crate::desk::{Desk, open};

impl Desk<'_> {
    fn add(&mut self, component: &str) {
        let diagram = self.panels().0;
        self.cx.update(|_, cx| diagram.update(cx, |own, cx| own.add(component, cx)));
        self.answered();
    }

    /// Writes into the fields of a parameter, as somebody does.
    fn set(&mut self, name: &str, value: &str, unit: &str) {
        let panel = self.panels().2;
        self.cx.update(|window, cx| {
            panel.update(cx, |own, cx| own.write(name, value, unit, window, cx));
        });
        self.changed();
    }

    fn reset(&mut self, name: &str) {
        let panel = self.panels().2;
        self.cx.update(|window, cx| {
            panel.update(cx, |own, cx| own.reset_named(name, window, cx));
        });
        self.changed();
    }

    /// Lets time pass until the last value is in the text or refused.
    fn changed(&mut self) {
        let panel = self.panels().2;
        self.until(|_, cx| panel.read(cx).lines.iter().all(|own| own.number.is_none()));
    }

    fn line(&mut self, name: &str) -> (Option<(String, String)>, Option<SharedString>) {
        let panel = self.panels().2;
        let lines = self.cx.update(|_, cx| panel.read(cx).read().1);
        let own = lines.into_iter().find(|own| own.0.name == name).unwrap();
        (own.1, own.2)
    }
}

#[expect(clippy::unnecessary_wraps, reason = "it is compared with what may be missing")]
fn given(value: &str, unit: &str) -> Option<(String, String)> {
    Some((value.to_owned(), unit.to_owned()))
}

#[gpui::test]
fn values_are_checked_by_the_engine_and_go_back_to_the_default(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.library();
    desk.renew();
    desk.add("foundation.electrical.elements.resistor");
    let empty = desk.now();
    desk.set("R", "4.7", "kOhm");
    assert!(desk.now().contains("resistor(R = {4.7, 'kOhm'});"), "{}", desk.now());
    assert_eq!(desk.line("R"), (given("4.7", "kOhm"), None));
    // Without a unit, the usual one is meant.
    desk.set("R", "12", "");
    assert!(desk.now().contains("{12, 'Ohm'}"), "{}", desk.now());
    // A wrong unit is refused with the words of the engine, and the text stays.
    let before = desk.now();
    desk.set("R", "12", "V");
    let (value, trouble) = desk.line("R");
    assert_eq!((desk.now(), value), (before, given("12", "Ohm")));
    let trouble = trouble.unwrap();
    assert!(trouble.contains('V') && trouble.contains("Ohm"), "{trouble}");
    desk.reset("R");
    assert_eq!((desk.now(), desk.line("R")), (empty, (None, None)));
    // The history is that of the text.
    desk.undo();
    desk.settle();
    assert!(desk.now().contains("{12, 'Ohm'}"));
    assert_eq!(desk.line("R").0, given("12", "Ohm"));
}

#[gpui::test]
fn what_was_written_is_kept_when_another_part_is_selected(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.library();
    desk.click("winding", Modifiers::default());
    let panel = desk.panels().2;
    let name = desk.cx.update(|window, cx| {
        panel.update(cx, |own, cx| {
            let line = own.lines.iter().find(|own| own.field.name == "R").unwrap();
            line.value.update(cx, |own, cx| own.set_value("7", window, cx));
            own.block.as_ref().unwrap().name.clone()
        })
    });
    assert_eq!(name, "winding");
    desk.click("fan", Modifiers::default());
    desk.until(|own, _| own.now().contains("{7, 'Ohm'}"));
    let shown = desk.cx.update(|_, cx| panel.read(cx).read().0);
    assert_eq!(shown.unwrap(), "fan");
}

/// Puts the cursor into the value of a parameter, as a click does.
fn enter(desk: &mut Desk<'_>, name: &str) -> Entity<InputState> {
    let panel = desk.panels().2;
    desk.cx.update(|window, cx| {
        let own = &panel.read(cx).lines;
        let value = own.iter().find(|own| own.field.name == name).unwrap().value.clone();
        value.update(cx, |own, cx| own.focus(window, cx));
        window.draw(cx).clear(cx);
        value
    })
}

/// A value is refused after another part was selected: the diagram says it.
#[gpui::test]
fn a_refusal_is_said_even_if_the_part_was_left(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.library();
    desk.click("winding", Modifiers::default());
    let before = desk.now();
    enter(&mut desk, "R");
    desk.cx.simulate_input("12 13");
    desk.click("fan", Modifiers::default());
    desk.answered();
    desk.until(|own, _| !own.is_changing());
    assert_eq!(desk.now(), before);
    let why = desk.trouble().expect("somebody has to hear it");
    assert!(why.starts_with("R of winding was not changed. "), "{why}");
}

#[gpui::test]
fn a_refused_value_keeps_its_reason_until_it_is_another_one(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.library();
    desk.click("winding", Modifiers::default());
    desk.set("R", "12", "V");
    let why = desk.line("R").1;
    assert!(why.is_some());
    // Leaving the field changes nothing about it.
    let panel = desk.panels().2;
    desk.cx.update(|_, cx| panel.update(cx, Parameters::commit_all));
    desk.changed();
    assert_eq!(desk.line("R").1, why);
    desk.set("R", "12", "Ohm");
    assert_eq!(desk.line("R"), (given("12", "Ohm"), None));
}

#[gpui::test]
fn what_is_written_during_an_answer_stays(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.library();
    desk.renew();
    desk.add("foundation.electrical.elements.resistor");
    let value = enter(&mut desk, "R");
    desk.cx.simulate_input("4");
    // The engine has no time to answer before the next letters.
    let panel = desk.panels().2;
    desk.cx.update(|window, cx| {
        panel.update(cx, |own, cx| own.commit(0, true, cx));
        value.update(cx, |own, cx| own.set_value("47", window, cx));
    });
    desk.changed();
    assert!(desk.now().contains("{4, 'Ohm'}"), "{}", desk.now());
    assert_eq!(desk.cx.update(|_, cx| value.read(cx).value()), "47");
    desk.keys("enter");
    desk.changed();
    assert!(desk.now().contains("{47, 'Ohm'}"), "{}", desk.now());
}

/// From the value to its unit with the key for that: one step with both.
#[gpui::test]
fn a_value_and_its_unit_are_written_together(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.library();
    desk.renew();
    desk.add("foundation.electrical.elements.resistor");
    let empty = desk.now();
    enter(&mut desk, "R");
    desk.cx.simulate_input("4.7");
    desk.cx.simulate_keystrokes("tab");
    desk.cx.update(|window, cx| window.draw(cx).clear(cx));
    desk.changed();
    assert_eq!(desk.now(), empty, "somebody is still in the line");
    desk.cx.simulate_input("kOhm");
    desk.keys("enter");
    desk.changed();
    assert!(desk.now().contains("{4.7, 'kOhm'}"), "{}", desk.now());
}

/// A choice has no field, and what its line had before is not written back.
#[gpui::test]
fn a_choice_stays_when_the_part_is_left_at_once(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let all = desk.library();
    desk.renew();
    let fits = |own: &&std::rc::Rc<Entry>| own.parameters.iter().any(|own| own.choices.len() > 1);
    let own = all.iter().find(fits).unwrap();
    desk.add(&own.name);
    let number = own.parameters.iter().position(|own| own.choices.len() > 1).unwrap();
    let all = choices(&own.parameters[number]);
    let panel = desk.panels().2;
    let choose = |desk: &mut Desk<'_>, value: &String| {
        let value = Some((value.clone(), String::new()));
        desk.cx.update(|_, cx| panel.update(cx, |own, cx| own.set(number, value, cx)));
    };
    choose(&mut desk, &all[0]);
    desk.changed();
    choose(&mut desk, &all[1]);
    let diagram = desk.panels().0;
    desk.cx.update(|_, cx| diagram.update(cx, |own, cx| own.select([].into(), cx)));
    desk.until(|own, _| !own.is_changing());
    assert!(desk.now().contains(&format!("= {}", all[1])), "{}", desk.now());
}

/// The library arrives while somebody writes: the field stays the same one.
#[gpui::test]
fn the_library_does_not_take_a_field_away(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let diagram = desk.panels().0;
    let block = desk.read(|own, _| {
        own.sheet().unwrap().blocks.iter().position(|own| own.name == "winding").unwrap()
    });
    let item = crate::diagram::Item::Block(block);
    desk.cx.update(|_, cx| diagram.update(cx, |own, cx| own.select([item].into(), cx)));
    let panel = desk.panels().2;
    assert!(!desk.cx.update(|_, cx| panel.read(cx).known), "the library is not there yet");
    let before = desk.now();
    let value = enter(&mut desk, "R");
    desk.cx.update(|window, cx| value.update(cx, |own, cx| own.set_value("7", window, cx)));
    desk.library();
    let (known, is_focused) = desk
        .cx
        .update(|window, cx| (panel.read(cx).known, value.focus_handle(cx).is_focused(window)));
    assert!(known && is_focused);
    assert_eq!((desk.cx.update(|_, cx| value.read(cx).value()), desk.now()), ("7".into(), before));
    desk.keys("enter");
    desk.changed();
    assert!(desk.now().contains("{7, 'Ohm'}"), "{}", desk.now());
}

/// The model that runs has the value that stands in the field.
#[gpui::test]
fn a_run_has_the_value_that_was_just_written(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.library();
    desk.click("winding", Modifiers::default());
    let value = enter(&mut desk, "R");
    desk.cx.update(|window, cx| value.update(cx, |own, cx| own.set_value("7", window, cx)));
    desk.keys("mod-enter");
    let shell = desk.shell.clone();
    desk.until(|_, cx| !shell.read(cx).ran().is_empty());
    let ran = desk.cx.update(|_, cx| shell.read(cx).ran().to_owned());
    assert!(ran.contains("{7, 'Ohm'}"), "{ran}");
    assert_eq!(ran, desk.now());
}

/// The same way as in the window: from the palette to the diagram, and from the
/// panel into the text.
#[gpui::test]
fn every_component_can_be_placed_and_changed(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let all = desk.library();
    assert!(all.len() > 500, "{}", all.len());
    let panel = desk.panels().2;
    let (mut changed, mut wrong) = (0, Vec::new());
    for own in &all {
        let document = desk.document.clone();
        desk.cx.update(|window, cx| document.update(cx, |own, cx| own.renew(window, cx)));
        desk.until(|own, _| own.is_current());
        desk.add(&own.name);
        if let Some(why) = desk.trouble() {
            wrong.push(format!("{} is not placed: {why}", own.name));
            continue;
        }
        let (block, lines) = desk.cx.update(|_, cx| panel.read(cx).read());
        let (block, empty) = (block.unwrap(), desk.now());
        assert_eq!(lines.len(), own.parameters.len(), "{}", own.name);
        assert!(desk.chosen() == [block], "{}", own.name);
        // Many defaults are calculated from other parameters.
        let is_simple = |own: &&Field| is_number(&own.value) || !choices(own).is_empty();
        let field = own.parameters.iter().find(is_simple).or(own.parameters.first());
        if let Some(field) = field {
            let usual = || if is_simple(&field) { plain(&field.value) } else { "2".to_owned() };
            let value = choices(field).pop().unwrap_or_else(usual);
            desk.set(&field.name, &value, "");
            let (new, trouble) = desk.line(&field.name);
            if let Some(why) = trouble {
                wrong.push(format!("{}.{} = {value}: {why}", own.name, field.name));
                continue;
            }
            assert_eq!(new.unwrap().0, value, "{}.{}", own.name, field.name);
            assert!(desk.now().contains(&format!("{} = ", field.name)), "{}", desk.now());
            desk.reset(&field.name);
            assert_eq!(desk.now(), empty, "{}.{}", own.name, field.name);
            changed += 1;
        }
    }
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    assert_eq!(changed, all.iter().filter(|own| !own.parameters.is_empty()).count());
}
