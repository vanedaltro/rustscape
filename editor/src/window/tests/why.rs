//! Questions about the curves, in the whole window and with the real engine.

use super::*;
use crate::why::{Question, Wish};
use crate::work::Work;

/// The models of the guide about explanations, in their order.
fn guide(number: usize) -> &'static str {
    let page = include_str!("../../../../docs/why.md");
    page.split("```scape\n").nth(number + 1).unwrap().split("```").next().unwrap()
}

/// The window after a run of a model with these curves.
fn ran<'c>(cx: &'c mut TestAppContext, text: &str, stop: &str, show: &[&str]) -> Desk<'c> {
    let mut desk = open(cx);
    let show: Vec<String> = show.iter().map(|own| (*own).to_owned()).collect();
    let work = Work::one(text, stop, &show);
    desk.shell(|own, window, cx| own.propose(work, window, cx));
    desk.settle();
    let said = desk.run();
    assert!(said.starts_with("Ended"), "{said}");
    desk
}

impl Desk<'_> {
    /// Presses keys on the curves.
    fn press(&mut self, keys: &str) {
        self.shell(|own, window, cx| {
            own.results.update(cx, |own, cx| own.focus(window, cx));
        });
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    /// Waits for the answer and gives its lines.
    fn answer(&mut self) -> Vec<String> {
        self.wait(|own, cx| own.results.read(cx).why().read(cx).read().is_some());
        self.shell(|own, _, cx| own.results.read(cx).why().read(cx).read().unwrap())
    }

    fn has_answers(&mut self) -> bool {
        self.cx.run_until_parked();
        self.shell(|own, _, cx| own.results.read(cx).why().read(cx).is_open())
    }

    fn follow(&mut self, name: &str, at: f64) -> Vec<String> {
        let question = Question { name: Some(name.to_owned()), span: (at, at) };
        self.shell(|own, _, cx| {
            let why = own.results.read(cx).why().clone();
            why.update(cx, |own, cx| own.next(question, cx));
        });
        self.answer()
    }

    fn marks(&mut self) -> Vec<String> {
        self.cx.run_until_parked();
        self.shell(|own, _, cx| own.diagram.read(cx).marks().iter().cloned().collect())
    }
}

#[gpui::test]
fn a_cause_is_followed_and_its_parts_are_marked(cx: &mut TestAppContext) {
    let mut desk = ran(cx, guide(1), "1 s", &["supply.i"]);
    assert!(!desk.has_answers() && desk.marks().is_empty());
    desk.press("end enter");
    let first = desk.answer();
    assert_eq!(first[0], "`supply.i` is -1.02424 A at 1 s");
    assert!(first.iter().any(|own| own == "-1 A `-upper.i`"), "{first:?}");
    assert_eq!(desk.marks(), ["series", "supply", "upper"]);
    let second = desk.follow("upper.i", 1.0);
    assert!(second[1].contains("None of them comes first"), "{second:?}");
    assert_eq!(desk.marks(), ["lower", "upper"]);
    // The lines of the library lead to the part that has them.
    let ways = desk.shell(|own, _, cx| own.results.read(cx).why().read(cx).ways());
    assert!(ways.contains(&("Show lower".to_owned(), Wish::Show(None, "lower".to_owned()))));
    desk.shell(|own, _, cx| {
        let why = own.results.read(cx).why().clone();
        why.update(cx, crate::why::WhyView::back);
    });
    assert_eq!(desk.answer(), first);
    // A name that is not there gets an answer too, and the way back stays.
    let none = desk.follow("nobody", 1.0);
    assert!(none[0].starts_with("There is no answer: "), "{none:?}");
    assert!(none[0].contains("nobody"), "{none:?}");
    // Another text has no answers, and its curves are of the old one.
    desk.change(
        serde_json::json!({"act": "set", "block": "upper", "parameter": "R", "value": "10", "unit": "kOhm"}),
    );
    desk.until(|own, _| own.now().contains("{10, 'kOhm'}"));
    desk.settle();
    assert!(!desk.has_answers() && desk.marks().is_empty());
    desk.press("end enter");
    assert!(!desk.has_answers());
    assert!(desk.told().contains("after this run"), "{}", desk.told());
    assert!(desk.run().starts_with("Ended"));
    desk.press("end enter");
    assert!(desk.answer()[0].contains("-0.025"), "{:?}", desk.answer());
    // The next run takes the answer away.
    desk.shell(|own, window, cx| own.begin(&Run, window, cx));
    assert!(!desk.has_answers() && desk.marks().is_empty());
    desk.wait(Shell::is_idle);
}

#[gpui::test]
fn a_stretch_is_chosen_with_keys_or_with_the_mouse(cx: &mut TestAppContext) {
    let mut desk = ran(cx, guide(2), "1 s", &["w"]);
    // Everything that is seen, if nothing is chosen.
    desk.press("enter");
    assert!(desk.answer()[0].ends_with("from 0 s to 1 s"), "{:?}", desk.answer());
    desk.press("home pagedown pagedown pagedown pagedown shift-end enter");
    let keys = desk.answer();
    assert_eq!(keys[0], "`w` changes by -150.921 rad/s from 0.4 s to 1 s");
    assert!(keys[2].starts_with("-150.92 rad/s the condition `time > 0.5` at 0.5 s"), "{keys:?}");
    desk.press("escape");
    assert!(desk.has_answers(), "first only the choice goes");
    desk.press("escape");
    assert!(!desk.has_answers());
    desk.press("enter");
    assert!(desk.answer()[0].ends_with("from 0 s to 1 s"));
    desk.cx.update(|window, cx| window.draw(cx).clear(cx));
    let area = desk.shell(|own, _, cx| own.results.read(cx).place());
    let at = |part: f32| gpui::point(area.left() + area.size.width * part, area.center().y);
    desk.cx.simulate_click(at(0.25), gpui::Modifiers::default());
    desk.press("enter");
    let own = desk.answer();
    assert!(own[0].ends_with("at 0.25 s"), "{own:?}");
    // Dragging makes the stretch larger, as before, and the question is about it.
    let (from, to) = (at(0.4), at(0.8));
    desk.drag(from, to);
    let span = desk.shell(|own, _, cx| own.results.read(cx).span()).unwrap();
    assert!((span.0 - 0.4).abs() < 0.01 && (span.1 - 0.8).abs() < 0.01, "{span:?}");
    desk.press("enter");
    let own = desk.answer();
    assert!(own[0].contains("from 0.4 s to 0.8 s"), "{own:?}");
    // A double click shows all of it again and chooses nothing.
    let middle = at(0.5);
    let left = gpui::MouseButton::Left;
    desk.cx.simulate_click(middle, gpui::Modifiers::default());
    desk.cx.simulate_event(gpui::MouseDownEvent {
        position: middle,
        button: left,
        click_count: 2,
        ..Default::default()
    });
    desk.cx.simulate_mouse_up(middle, left, gpui::Modifiers::default());
    assert!(desk.shell(|own, _, cx| own.results.read(cx).span()).is_none());
    desk.press("enter");
    assert!(desk.answer()[0].ends_with("from 0 s to 1 s"), "{:?}", desk.answer());
    // A place in the text of the model is a line of it.
    let ways = desk.shell(|own, _, cx| own.results.read(cx).why().read(cx).ways());
    assert!(ways.iter().any(|own| own.0 == "line 18"), "{ways:?}");
}

#[gpui::test]
fn the_keys_belong_to_what_somebody_sees(cx: &mut TestAppContext) {
    let mut desk = ran(cx, guide(2), "1 s", &["w"]);
    let span = |desk: &mut Desk| desk.shell(|own, _, cx| own.results.read(cx).span());
    desk.cx.update(|window, cx| window.draw(cx).clear(cx));
    let area = desk.shell(|own, _, cx| own.results.read(cx).place());
    let at = |part: f32| gpui::point(area.left() + area.size.width * part, area.center().y);
    desk.drag(at(0.4), at(0.8));
    assert!(span(&mut desk).is_some());
    // Enter on a button in the curves presses it, and asks nothing.
    desk.press("tab tab");
    let keystroke = gpui::Keystroke::parse("enter").unwrap();
    desk.cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    desk.cx.simulate_event(gpui::KeyUpEvent { keystroke });
    assert!(span(&mut desk).is_none(), "the button shows the whole time");
    assert!(!desk.has_answers());
    desk.press("enter");
    desk.answer();
    // An answer in place of the curves has the keys, and the curves have them after it.
    desk.cx.simulate_resize(gpui::size(gpui::px(700.0), gpui::px(700.0)));
    desk.cx.run_until_parked();
    desk.cx.simulate_keystrokes("escape");
    assert!(!desk.has_answers());
    desk.cx.simulate_keystrokes("end enter");
    assert!(desk.answer()[0].ends_with("at 1 s"), "{:?}", desk.answer());
}

#[gpui::test]
fn a_run_is_asked_only_about_the_time_that_it_has(cx: &mut TestAppContext) {
    let mut desk = ran(cx, guide(2), "1 s", &["w"]);
    let whole = desk.shell(|own, _, cx| own.results.read(cx).last().clone());
    // Somebody has stopped the run with faults.
    let short = crate::engine::Results { time: 0.3, why: Some("asked".into()), ..whole };
    desk.shell(|own, _, cx| {
        own.results.update(cx, |own, cx| own.set(Which::Faulty, short, cx));
    });
    let offered = |desk: &mut Desk| desk.shell(|own, _, cx| own.results.read(cx).offered());
    let said = |which, text: &str| (which, text.to_owned());
    let all = offered(&mut desk);
    assert_eq!(all[0], said(Which::Faulty, "What changes w from 0 s to 0.3 s?"));
    assert_eq!(all[1], said(Which::Faulty, "What takes the steps from 0 s to 0.3 s?"));
    assert_eq!(all[2], said(Which::Healthy, "What changes w from 0 s to 1 s?"));
    desk.press("end");
    assert_eq!(offered(&mut desk), [said(Which::Healthy, "Why w at 1 s?")]);
}

#[gpui::test]
fn marks_and_lines_belong_to_the_file_that_is_open(cx: &mut TestAppContext) {
    use crate::document::{File, Shapes};
    let model = "component bench
  components
    supply = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
    inside = divider;
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(supply.p, inside.p);
    connect(supply.n, inside.n, ground.V);
  end
end
";
    let divider = "component divider
  nodes
    p = foundation.electrical.electrical;
    n = foundation.electrical.electrical;
  end
  components
    upper = foundation.electrical.elements.resistor(R = {10, 'Ohm'});
    lower = foundation.electrical.elements.resistor(R = {2, 'Ohm'});
  end
  variables
    v = {0, 'V'};
  end
  equations
    v == upper.v;
  end
  connections
    connect(p, upper.p);
    connect(upper.n, lower.p);
    connect(lower.n, n);
  end
end
";
    let mut desk = open(cx);
    let files = [model, divider].map(File::new).to_vec();
    let document = desk.document.clone();
    desk.cx.update(|_, cx| {
        document.update(cx, |own, cx| own.load(files, Shapes::default(), true, cx));
    });
    desk.settle();
    assert!(desk.run().starts_with("Ended"), "{}", desk.said());
    desk.press("end enter");
    desk.answer();
    let first = desk.follow("inside.v", 1.0e-3);
    assert!(first[0].starts_with("`inside.v` is 10 V"), "{first:?}");
    assert_eq!(desk.marks(), ["inside"]);
    let ways = desk.shell(|own, _, cx| own.results.read(cx).why().read(cx).ways());
    let (said, way) = ways[0].clone();
    assert_eq!(said, "divider.scape line 14");
    // Marks have the names of the diagram that is open.
    desk.cx.update(|_, cx| document.update(cx, |own, cx| own.enter("inside", cx)));
    desk.settle();
    assert_eq!(desk.marks(), ["upper"]);
    desk.cx.update(|_, cx| document.update(cx, |own, cx| own.up(0, cx)));
    desk.settle();
    assert_eq!(desk.marks(), ["inside"]);
    desk.shell(|own, _, cx| own.hear_why(&way, cx));
    desk.settle();
    assert!(desk.read(|own, _| own.now().starts_with("component divider")));
    assert!(desk.has_answers(), "the text is the same");
}
