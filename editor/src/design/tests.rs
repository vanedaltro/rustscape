//! Searches in the whole window, with the real engine.

use std::time::{Duration, Instant};

use gpui::{Entity, Modifiers, TestAppContext};

use super::*;
use crate::desk::{Desk, open};
use crate::work::Work;

const POSITIONER: &str = "component positioner
  parameters
    damping = {2, 'N*s/m'};
    stiffness = {100, 'N/m'};
    load = {1, 'kg'};
  end
  inputs
    push = {0, 'N'};
  end
  variables
    x = {value = {0, 'm'}, priority = priority.high};
    v = {value = {0, 'm/s'}, priority = priority.high};
  end
  equations
    der(x) == v;
    load*der(v) == stiffness*({1, 'm'} - x) - damping*v + push;
  end
end
";
const QUESTION: &str = "{
  \"vary\": [
    \"damping = 1 .. 40 N*s/m\"
  ],
  \"goals\": [
    \"smallest reaches(x, 0.9 m)\"
  ],
  \"limits\": [
    \"max(x) <= 1.05 m\"
  ]
}
";

impl Desk<'_> {
    fn best(&mut self) -> Entity<DesignView> {
        let shell = self.shell.clone();
        self.cx.update(|_, cx| shell.read(cx).design().clone())
    }

    fn asks<R>(
        &mut self,
        act: impl FnOnce(&mut DesignView, &mut Window, &mut Context<DesignView>) -> R,
    ) -> R {
        let view = self.best();
        let done = self.cx.update(|window, cx| view.update(cx, |own, cx| act(own, window, cx)));
        self.cx.run_until_parked();
        done
    }

    /// Lets time pass until something is so in the view.
    fn is_so(&mut self, wanted: impl Fn(&DesignView, &gpui::App) -> bool) {
        let view = self.best();
        self.until(|_, cx| wanted(view.read(cx), cx));
    }

    /// The window with a model, a question about it, and the view of both.
    fn begin_with(&mut self, text: &str, question: &str) {
        let mut work = Work::one(text, "3 s", &["x".to_owned()]);
        work.settings.insert(KEY.to_owned(), question.to_owned());
        let shell = self.shell.clone();
        self.cx.update(|window, cx| shell.update(cx, |own, cx| own.propose(work, window, cx)));
        self.settle();
        self.asks(|own, _, cx| own.show(true, cx));
        self.is_so(|own, _| !own.names.parameters.is_empty());
    }

    /// Searches as the button does it, until there is an answer.
    fn search(&mut self) -> Rc<Answer> {
        self.asks(|_, _, cx| cx.emit(Wish::Search));
        self.is_so(|own, _| own.search.is_some() && !own.is_searching());
        let trouble = self.asks(|own, _, _| own.search.as_ref().unwrap().trouble.clone());
        assert_eq!(trouble, None);
        self.asks(|own, _, _| own.answer().unwrap())
    }

    fn draw(&mut self) {
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
    }
}

fn damping(answer: &Answer) -> f64 {
    answer.designs[0].parameters[0].value
}

#[gpui::test]
fn the_best_damping_goes_into_the_text_and_back(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.begin_with(POSITIONER, QUESTION);
    let answer = desk.search();
    // An overshoot of 5 % belongs to a damping ratio of 0.690.
    assert!((damping(&answer) / 20.0 - 0.690).abs() < 1e-3, "{answer:?}");
    assert_eq!(answer.designs[0].deciding(), "max(x) <= 1.05 m");
    assert!(answer.history()[0].contains("a better design can exist"));
    desk.draw();

    // Its curves are those of the model with this value, and the text stays.
    desk.asks(|own, _, cx| own.curves(None, cx));
    let shell = desk.shell.clone();
    desk.until(|_, cx| shell.read(cx).ended(cx).is_some());
    let said = desk.told();
    assert!(said.starts_with("Design with damping = 13.80"), "{said}");
    assert!(said.contains("Ended at 3 s"), "{said}");
    assert_eq!(desk.now(), POSITIONER);
    let last = desk.cx.update(|_, cx| {
        let results = shell.read(cx).ended(cx).unwrap().1.columns.clone();
        results.into_iter().find(|own| own.name == "x").unwrap().last.unwrap()
    });
    assert!((last - 1.0).abs() < 1e-3, "{last}");

    desk.asks(|own, _, cx| own.write(cx));
    desk.until(|own, _| own.now() != POSITIONER && own.is_checked() && !own.is_changing());
    let value = format!("damping = {{{}, 'N*s/m'}};", damping(&answer));
    assert_eq!(desk.now(), POSITIONER.replace("damping = {2, 'N*s/m'};", &value));
    assert!(desk.told().contains("Undo takes it back"));
    // The designs are those of the earlier text now, and this is seen.
    desk.asks(|own, _, cx| {
        assert_ne!(own.search.as_ref().unwrap().model, own.document.read(cx).model());
    });
    desk.undo();
    assert_eq!(desk.now(), POSITIONER);
}

#[gpui::test]
fn a_question_is_written_with_the_keyboard_and_the_mouse(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.begin_with(POSITIONER, "");
    desk.asks(|_, _, cx| cx.emit(Wish::Search));
    assert!(desk.asks(|own, _, _| own.refused.clone().unwrap()).contains("may change"));
    desk.asks(DesignView::add_choice);
    // Everything that can be chosen is there before somebody writes.
    let names = |own: &DesignView, search: &str, offer| -> Vec<String> {
        own.proposals(search, offer).into_iter().map(|own| own.name).collect()
    };
    desk.asks(|own, _, _| {
        assert_eq!(names(own, "", rows::Offer::Given), ["damping", "stiffness", "load", "push"]);
        assert_eq!(names(own, "", rows::Offer::All)[..2], ["x", "v"]);
        assert_eq!(names(own, "damping", rows::Offer::Given), Vec::<String>::new());
    });
    desk.cx.simulate_input("damp");
    desk.draw();
    let at = desk.cx.debug_bounds("offer-damping").unwrap().center();
    desk.cx.simulate_click(at, Modifiers::default());
    assert_eq!(desk.asks(|own, _, cx| own.written(cx).vary[0].clone()), "damping =  .. ");
    // The key takes the first name too.
    desk.asks(DesignView::add_choice);
    desk.cx.simulate_input("sti");
    desk.draw();
    desk.cx.simulate_keystrokes("enter");
    desk.asks(|own, _, cx| {
        assert_eq!(own.written(cx).vary[1], "stiffness =  .. ");
        own.problem.vary.pop();
    });
    let write = |own: &mut DesignView,
                 texts: [&str; 2],
                 window: &mut Window,
                 cx: &mut Context<DesignView>| {
        let problem::Choice::Values { low, high, .. } = &own.problem.vary[0] else { panic!() };
        for (field, text) in [low, high].into_iter().zip(texts) {
            let input = field.input.clone();
            input.update(cx, |own, cx| own.set_value(text.to_owned(), window, cx));
        }
        own.changed(cx);
    };
    desk.asks(|own, window, cx| write(own, ["1", "40 kg"], window, cx));
    desk.asks(DesignView::add_goal);
    desk.cx.simulate_input("x");
    desk.asks(|own, _, cx| {
        let problem::Goal::Measured { measure, .. } = &mut own.problem.goals[0] else { panic!() };
        measure.kind = problem::Kind::Largest;
        own.changed(cx);
    });
    desk.is_so(|own, _| own.checks.ok);
    desk.asks(|own, _, cx| {
        assert!(own.checks.vary[0].as_ref().unwrap().contains("cannot be converted"));
        assert_eq!((&own.checks.goals[..], own.checks.is_good()), (&[None][..], false));
        assert_eq!(own.written(cx).goals, ["smallest max(x)"]);
    });
    desk.asks(|own, window, cx| write(own, ["1", "40"], window, cx));
    desk.is_so(|own, _| own.checks.ok);
    desk.asks(|own, _, cx| {
        assert!(own.checks.is_good());
        assert_eq!(own.written(cx).vary, ["damping = 1 .. 40 N*s/m"]);
    });
    desk.draw();
}

#[gpui::test]
fn two_goals_give_a_curve_whose_points_can_be_chosen(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let question = r#"{"vary": ["damping = 4 .. 40 N*s/m"],
        "goals": ["smallest reaches(x, 0.9 m) in light", "smallest max(x) in light"],
        "cases": ["light: load = 1 kg, push = 0 N", "heavy: load = 2 kg, push = 1 N"]}"#;
    desk.begin_with(POSITIONER, question);
    let answer = desk.search();
    let count = answer.designs.len();
    assert!(count > 5, "{answer:?}");
    // None is better than another in both.
    for pair in answer.designs.windows(2) {
        let [a, b] =
            [&pair[0], &pair[1]].map(|own| [0, 1].map(|goal| own.goals[goal].value.unwrap()));
        assert!((a[0] < b[0]) != (a[1] < b[1]), "{a:?} {b:?}");
    }
    desk.draw();
    let at = desk.asks(|own, _, _| own.spot(count - 2));
    desk.cx.simulate_click(at, Modifiers::default());
    assert_eq!(desk.asks(|own, _, _| own.design), count - 2);
    // The curves are those of a case, whose values belong to no text.
    desk.asks(|own, _, cx| own.curves(Some(1), cx));
    let shell = desk.shell.clone();
    desk.until(|_, cx| shell.read(cx).ended(cx).is_some());
    assert!(desk.told().contains(", heavy: Ended at 3 s"), "{}", desk.told());
    let last = desk.cx.update(|_, cx| {
        let results = shell.read(cx).ended(cx).unwrap().1.columns.clone();
        results.into_iter().find(|own| own.name == "push").unwrap().last
    });
    assert_eq!(last, Some(1.0));
}

#[gpui::test]
fn limits_that_exclude_each_other_and_failures_are_said(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let question = r#"{"vary": ["damping = 1, 10, 40 N*s/m"], "goals": ["smallest reaches(x, 0.9 m)"],
        "limits": ["max(x) <= 1.01 m", "reaches(x, 0.9 m) <= 0.2 s"]}"#;
    desk.begin_with(POSITIONER, question);
    let answer = desk.search();
    assert!(answer.title().starts_with("No design was found"));
    assert_eq!(answer.conflict, [0, 1]);
    assert_eq!(answer.history()[0], "All 3 combinations were computed, so no better one exists.");
    desk.draw();
    // Above 30 N*s/m, this model has no solution.
    let text = POSITIONER.replace(
        "  equations\n",
        "  equations\n    assert(damping < {30, 'N*s/m'}, 'too much damping');\n",
    );
    let question =
        r#"{"vary": ["damping = 1, 10, 40 N*s/m"], "goals": ["smallest reaches(x, 0.9 m)"]}"#;
    desk.begin_with(&text, question);
    assert!(desk.asks(|own, _, _| own.search.is_none()), "another model has another search");
    let answer = desk.search();
    assert_eq!((answer.failed, answer.designs[0].said()), (1, "damping = 1 N*s/m".to_owned()));
    assert!(answer.failures[0].errors[0].message.contains("too much damping"), "{answer:?}");
    desk.draw();
}

#[gpui::test]
fn a_search_can_be_ended_and_given_up(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    // Two goals need many runs, and these are slow.
    let question = r#"{"vary": ["damping = 4 .. 40 N*s/m", "stiffness = 50 .. 200 N/m"],
        "goals": ["smallest reaches(x, 0.9 m)", "smallest max(x)"]}"#;
    desk.begin_with(POSITIONER, question);
    let shell = desk.shell.clone();
    desk.cx.update(|window, cx| {
        shell.update(cx, |own, cx| {
            own.settings().update(cx, |own, cx| {
                own.write(&[("max-step", "0.1 ms")], window, cx);
            });
        });
    });
    let begin = |own: &mut Desk<'_>| {
        own.asks(|_, _, cx| cx.emit(Wish::Search));
        own.is_so(|own, _| own.search.as_ref().unwrap().progress.runs > 0);
    };
    begin(&mut desk);
    desk.draw();
    // The text can be changed meanwhile, and a second search does not begin.
    desk.after("component positioner");
    desk.cx.simulate_input(" % mine");
    desk.asks(|own, _, cx| {
        own.begin(cx);
        assert!(own.is_searching());
        own.halt(cx);
    });
    desk.is_so(|own, _| !own.is_searching());
    let answer = desk.asks(|own, _, _| own.answer().unwrap());
    assert_eq!(answer.ending, "stopped");
    assert_ne!(answer.designs, []);
    desk.settle();
    begin(&mut desk);
    let start = Instant::now();
    desk.asks(|own, _, cx| {
        own.halt(cx);
        own.halt(cx);
        assert!(!own.is_searching() && own.answer().is_none());
    });
    assert!(start.elapsed() < Duration::from_secs(2));
    // The engine starts again for the next question.
    desk.is_so(|own, _| own.asked.is_some() && own.trouble.is_none());
}

#[gpui::test]
fn a_question_that_no_longer_fits_says_so(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.begin_with(POSITIONER, QUESTION);
    desk.is_so(|own, _| own.checks.ok && own.checks.is_good());
    let text = desk.text();
    let other = POSITIONER.replace("damping", "friction");
    desk.cx.update(|window, cx| {
        text.update(cx, |own, cx| own.replace_all(other.clone(), window, cx));
    });
    desk.is_so(|own, _| own.checks.ok && !own.checks.is_good());
    desk.asks(|own, _, _| {
        assert!(own.checks.vary[0].as_ref().unwrap().contains("no parameter, input or variable"));
    });
    desk.asks(|_, _, cx| cx.emit(Wish::Search));
    desk.is_so(|own, _| !own.is_searching());
    let why = desk.asks(|own, _, _| own.search.as_ref().unwrap().trouble.clone().unwrap());
    assert!(why.contains("damping"), "{why}");
    // A text with a mistake has no names.
    desk.cx.update(|window, cx| {
        text.update(cx, |own, cx| own.replace_all(other.replace("== v", "== w"), window, cx));
    });
    desk.is_so(|own, _| own.trouble.is_some());
    desk.draw();
}

#[gpui::test]
fn a_question_is_kept_linked_and_saved_with_its_model(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.begin_with(POSITIONER, QUESTION);
    let shell = desk.shell.clone();
    let work = |own: &mut Desk<'_>| own.cx.update(|_, cx| shell.update(cx, |own, cx| own.work(cx)));
    let kept = work(&mut desk);
    assert_eq!((&*kept.settings[KEY], kept.saved), (QUESTION, true));
    assert_eq!(Work::linked(&kept.plan()), Some(kept.clone()));
    // A change of the question alone is one that is in no file yet.
    desk.asks(DesignView::add_limit);
    assert!(!work(&mut desk).saved);
    desk.asks(|own, window, cx| own.take(QUESTION, window, cx)).unwrap();
    assert!(work(&mut desk).saved);
    // A file with a question leaves the model alone.
    let give = |own: &mut Desk<'_>, text: &str| {
        let given = vec![("other.json".to_owned(), text.as_bytes().to_vec())];
        let shell = own.shell.clone();
        own.cx
            .update(|window, cx| shell.update(cx, |own, cx| own.take_files(Ok(given), window, cx)));
        own.cx.run_until_parked();
    };
    let other = r#"{"vary": [{"name": "spring", "parts": [{"name": "soft", "values": {"stiffness": "50 N/m"}},
        {"name": "stiff", "values": {"stiffness": "200 N/m"}}]}], "goals": ["smallest reaches(x, 0.9 m)"]}"#;
    give(&mut desk, other);
    assert_eq!(desk.now(), POSITIONER);
    let answer = desk.search();
    assert_eq!(answer.designs[0].said(), "spring = stiff");
    desk.draw();
    desk.asks(|own, _, cx| own.write(cx));
    desk.until(|own, _| own.now().contains("stiffness = {200, 'N/m'};") && !own.is_changing());
    desk.undo();
    give(&mut desk, "{\"goal\": 3}");
    assert!(desk.told().contains("no question"), "{}", desk.told());
    assert!(work(&mut desk).settings[KEY].contains("spring"));
}

#[gpui::test]
fn values_of_parts_go_into_the_text_and_others_are_refused(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let motor = crate::work::FIRST;
    let question = r#"{"vary": ["winding.R = 1, 2 Ohm", "rotor.inertia = 0.01, 0.02 kg*m^2"], "goals": ["largest rotor.w"]}"#;
    desk.begin_with(motor, question);
    let answer = desk.search();
    let before = desk.now();
    desk.asks(|own, _, cx| own.write(cx));
    desk.until(|own, _| own.now() != before && !own.is_changing());
    let said = answer.designs[0].said();
    let now = desk.now();
    assert!(said.contains("winding.R = 1 Ohm") && now.contains("R = {1, 'Ohm'}"), "{said}: {now}");
    // One step takes both back.
    desk.undo();
    assert_eq!(desk.now(), before);
    let question = r#"{"vary": ["push = 1, 2 N"], "goals": ["largest x"]}"#;
    desk.begin_with(POSITIONER, question);
    desk.search();
    desk.asks(|own, _, cx| own.write(cx));
    assert!(desk.told().contains("push is an input"), "{}", desk.told());
    assert_eq!(desk.now(), POSITIONER);
}

#[gpui::test]
fn a_design_goes_from_a_part_into_the_model_and_into_no_other(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let motor = crate::work::FIRST;
    let question = r#"{"vary": ["winding.R = 1, 2 Ohm"], "goals": ["largest rotor.w"]}"#;
    desk.begin_with(motor, question);
    desk.search();
    let look = |own: &mut Desk<'_>| {
        let document = own.document.clone();
        own.cx.update(|_, cx| document.update(cx, |own, cx| own.enter("winding", cx)));
        own.until(|own, _| !own.is_model());
    };
    look(&mut desk);
    desk.asks(|own, _, cx| own.write(cx));
    desk.until(|own, _| own.is_model() && own.now() != motor && !own.is_changing());
    assert!(desk.now().contains("R = {1, 'Ohm'}"), "{}", desk.now());
    desk.undo();
    desk.settle();
    // What waits for the way back is forgotten when another model is opened.
    look(&mut desk);
    let other = motor.replace("component motor", "component other");
    desk.asks(|own, _, _| {
        own.waiting = own.acts(&own.chosen().unwrap()).ok();
        assert!(own.waiting.is_some());
    });
    let shell = desk.shell.clone();
    let work = Work::one(&other, "1 s", &[]);
    desk.cx.update(|_, cx| shell.update(cx, |own, cx| own.replace(work, cx)));
    desk.until(|own, _| own.name() == "other" && own.is_checked() && own.is_current());
    assert_eq!(desk.now(), other);
    assert!(desk.asks(|own, _, _| own.waiting.is_none() && own.taking.is_none()));
}

#[gpui::test]
fn parts_that_fail_and_other_settings_are_named(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let text = POSITIONER.replace(
        "  equations\n",
        "  equations\n    assert(stiffness < {150, 'N/m'}, 'too stiff');\n",
    );
    let question = r#"{"vary": [{"name": "spring", "parts": [
        {"name": "soft", "values": {"stiffness": "50 N/m"}}, {"name": "stiff", "values": {"stiffness": "200 N/m"}}]}],
        "goals": ["smallest reaches(x, 0.9 m)"]}"#;
    desk.begin_with(&text, question);
    let answer = desk.search();
    assert_eq!(answer.failures.len(), 1, "{answer:?}");
    desk.asks(|own, _, cx| {
        let search = own.search.as_ref().unwrap();
        assert_eq!(search.question.shown(0, answer.failures[0].values[0], ""), "stiff");
        assert_eq!(search.plan, own.plan(search.model.clone(), cx));
    });
    // The answer is about a run with another end now.
    let shell = desk.shell.clone();
    desk.cx.update(|window, cx| {
        shell.update(cx, |own, cx| {
            own.settings().update(cx, |own, cx| own.write(&[("stop", "9 s")], window, cx));
        });
    });
    desk.asks(|own, _, cx| {
        let search = own.search.as_ref().unwrap();
        assert_ne!(search.plan, own.plan(search.model.clone(), cx));
    });
    desk.draw();
    // Without any design, the reason of the runs is said.
    let question = question.replace("50 N/m", "300 N/m");
    desk.begin_with(&text, &question);
    desk.asks(|_, _, cx| cx.emit(Wish::Search));
    desk.is_so(|own, _| own.search.is_some() && !own.is_searching());
    let why = desk.asks(|own, _, _| own.search.as_ref().unwrap().trouble.clone().unwrap());
    assert!(why.contains("every run failed") && why.contains("too stiff"), "{why}");
}

#[gpui::test]
fn a_question_is_not_replaced_without_asking(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.begin_with(POSITIONER, QUESTION);
    let other = r#"{"vary": ["load = 1, 2 kg"], "goals": ["smallest x"]}"#;
    let give = |own: &mut Desk<'_>| {
        let given = vec![("other.json".to_owned(), other.as_bytes().to_vec())];
        let shell = own.shell.clone();
        own.cx
            .update(|window, cx| shell.update(cx, |own, cx| own.take_files(Ok(given), window, cx)));
        own.cx.run_until_parked();
    };
    let is_asked = |own: &mut Desk<'_>| own.cx.update(gpui_component::WindowExt::has_active_dialog);
    desk.asks(DesignView::add_limit);
    let before = desk.asks(|own, _, cx| own.file(cx));
    give(&mut desk);
    assert!(is_asked(&mut desk));
    assert_eq!(desk.asks(|own, _, cx| own.file(cx)), before);
    desk.cx.simulate_keystrokes("escape");
    desk.cx.run_until_parked();
    assert!(!is_asked(&mut desk));
    assert_eq!(desk.asks(|own, _, cx| own.file(cx)), before);
    give(&mut desk);
    let place = desk.cx.debug_bounds("dialog-0").unwrap().bottom_right();
    let button = place - gpui::point(gpui::px(50.0), gpui::px(35.0));
    desk.cx.simulate_click(button, Modifiers::default());
    desk.cx.run_until_parked();
    assert!(desk.asks(|own, _, cx| own.file(cx)).contains("load = 1, 2 kg"));
}

#[gpui::test]
fn an_engine_that_ends_is_no_mistake_of_the_text(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.begin_with(POSITIONER, QUESTION);
    desk.asks(|own, _, cx| {
        own.asked = None;
        own.look(cx);
        own.helper.update(cx, |own, _| own.end());
    });
    let why = desk.asks(|own, _, _| own.trouble.clone().unwrap());
    assert!(why.contains("open it to try again") && !why.contains("mistake"), "{why}");
    desk.asks(|own, _, cx| {
        own.show(false, cx);
        own.show(true, cx);
    });
    desk.is_so(|own, _| own.trouble.is_none() && own.checks.ok);
    // What is said about lines that are gone comes too late.
    desk.asks(|own, window, cx| {
        own.changed(cx);
        own.take("", window, cx).unwrap();
    });
    for _ in 0..20 {
        desk.cx.executor().advance_clock(PAUSE);
        desk.cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(desk.asks(|own, _, _| !own.checks.ok));
}

#[test]
fn steps_become_longer_and_do_not_waste_time() {
    let mut pace = Pace::new(1);
    // Runs of 1 ms, without the time for what is known.
    assert_eq!(
        [(1, 0.001), (2, 0.002), (4, 0.004)].map(|(new, took)| pace.next(new, took)),
        [2, 4, 8]
    );
    for (new, took) in [(8, 0.008), (16, 0.016), (32, 0.032), (64, 0.064)] {
        pace.next(new, took);
    }
    let runs = pace.next(128, 0.128);
    assert_eq!(runs, 250);
    // Where that takes a second, as long is computed anew.
    assert_eq!(pace.next(250, 1.25), 500);
    assert_eq!(pace.next(500, 1.5), 1000);
    // At least one for each processor.
    assert_eq!(Pace::new(8).next(8, 100.0), 8);
}

/// Needs the command line in `RUSTSCAPE_COMMAND`, such as `target/debug/rustscape`.
#[gpui::test]
#[ignore = "needs the command line"]
fn the_saved_question_gives_the_same_bits_with_the_command_line(cx: &mut TestAppContext) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let command = root.join(std::env::var("RUSTSCAPE_COMMAND").unwrap());
    let folder = root.join("target/design-of-the-editor");
    std::fs::create_dir_all(&folder).unwrap();
    let two = r#"{"vary": ["damping = 4 .. 40", {"name": "spring", "parts": [
        {"name": "soft", "values": {"stiffness": "50 N/m"}}, {"name": "stiff", "values": {"stiffness": "200 N/m"}}]}],
        "goals": ["smallest reaches(x, 0.9)", "smallest max(x)"], "limits": ["x = 0.99 .. 1.01 in heavy"],
        "cases": ["light: load = 1", "heavy: load = 1.5 kg, push = 1 N"]}"#;
    let mut desk = open(cx);
    for question in [QUESTION, two] {
        desk.begin_with(POSITIONER, question);
        desk.search();
        let (own, file) = desk.asks(|own, _, cx| {
            let answer = own.search.as_ref().unwrap().answer.as_ref().unwrap();
            (answer.1.clone(), own.file(cx))
        });
        std::fs::write(folder.join("positioner.scape"), POSITIONER).unwrap();
        std::fs::write(folder.join("positioner.json"), file).unwrap();
        let done = std::process::Command::new(&command)
            .args(["optimise", "positioner.scape", "--stop", "3 s", "--problem", "positioner.json"])
            .args(["--format", "json"])
            .current_dir(&folder)
            .output()
            .unwrap();
        // The window library changes the order of names, and nothing else. Numbers are
        // read to their last bit.
        let [own, other] = [own.as_bytes(), &done.stdout]
            .map(|text| serde_json::from_slice::<Value>(text).unwrap());
        assert_eq!(own, other, "{done:?}");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
