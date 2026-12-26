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
