//! Tests of models in the whole window, with the real engine.

use gpui::{TestAppContext, Window};

use super::*;
use crate::desk::{Desk, open};
use crate::work::{Opened, Work};

const HEATER: &str = "component heater
  parameters
    load = 1;
    tau = {10, 's'};
  end
  variables
    T = {value = {20, 'degC'}, priority = priority.high};
  end
  equations
    tau*der(T) == {load*80, 'K'} - (T - {20, 'degC'});
  end
end
";
const TESTS: &str = "stop = '30 s'\n[[test]]\nname = 'warm-up'\n\
     cases = ['light: load = 0.5', 'heavy: load = 1, tau = 8 s']\n\
     limits = ['max(T) <= 80 degC']\n\
     [[test]]\nname = 'names'\nlimits = ['max(t) <= 80 degC']\n\
     [[test]]\nname = 'wants an error'\nset = ['moment = 1 V']\nerror = 'unknown-name'\n\
     [[test]]\nname = 'as before'\ncurves = ['T within 0.1 K']\n";
const ENDLESS: &str = "component endless\n variables\n \
    x = {value = 1, priority = priority.high};\n y = {value = 0, priority = priority.high};\n \
    end\n equations\n der(x) == {1e4, '1/s'}*y;\n der(y) == -{1e4, '1/s'}*x;\n end\nend\n";

fn work(all: &[(&str, &str)]) -> Work {
    let given = all.iter().map(|own| (own.0.to_owned(), own.1.as_bytes().to_vec())).collect();
    let Ok(Opened::Work(own)) = Work::given(given) else { panic!("{all:?}") };
    own
}

fn wanted(title: &str) -> Key {
    ("heater.test.toml".to_owned(), title.to_owned())
}

impl Desk<'_> {
    fn tested<R>(
        &mut self,
        act: impl FnOnce(&mut TestsView, &mut Window, &mut Context<TestsView>) -> R,
    ) -> R {
        let shell = self.shell.clone();
        let view = self.cx.update(|_, cx| shell.read(cx).tests().clone());
        let done = self.cx.update(|window, cx| view.update(cx, |own, cx| act(own, window, cx)));
        self.cx.run_until_parked();
        done
    }

    fn view_is(&mut self, wanted: impl Fn(&TestsView) -> bool) {
        for _ in 0..6000 {
            self.cx.executor().advance_clock(Duration::from_millis(300));
            self.cx.run_until_parked();
            if self.tested(|own, _, _| wanted(own)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let state = self.tested(|own, _, _| {
            format!("{:?} {:?} {:?} {}", own.trouble, own.todo, own.count, own.report())
        });
        panic!("this did not happen: {state}");
    }

    fn open_tests(&mut self, work: Work) {
        let shell = self.shell.clone();
        self.cx.update(|_, cx| {
            shell.update(cx, |own, cx| {
                own.replace(work, cx);
                own.look_at_tests(true, cx);
            });
        });
        self.cx.run_until_parked();
    }

    fn test(&mut self, which: Which) -> Vec<String> {
        self.tested(|own, _, cx| own.want(which, cx));
        self.view_is(|own| own.task.is_none() && own.asked.is_none());
        self.states()
    }

    fn states(&mut self) -> Vec<String> {
        self.tested(|own, _, _| own.tests.iter().map(|test| own.state(&key(test)).0).collect())
    }

    fn curve(&mut self) -> Rc<Curve> {
        self.view_is(|own| own.seen.as_ref().is_some_and(|own| own.curve.is_some()));
        self.tested(|own, _, _| own.seen.as_ref().unwrap().curve.clone().unwrap().unwrap())
    }

    fn rewrite(&mut self, old: &str, new: &str) {
        let text = self.text();
        self.cx.update(|window, cx| {
            text.update(cx, |own, cx| {
                let now = own.value().replace(old, new);
                own.replace_all(now, window, cx);
            });
        });
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn all_tests_run_and_a_failure_shows_its_curve_and_its_line(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.open_tests(work(&[("heater.scape", HEATER), ("heater.test.toml", TESTS)]));
    desk.view_is(|own| own.tests.len() == 5);
    assert_eq!(desk.states(), ["not run"; 5]);
    let states = desk.test(Which::All);
    // A curve that was never stored cannot be compared.
    let some = ["passed", "failed", "could not run", "passed", "could not run"];
    assert_eq!(states, some);
    let report = desk.tested(|own, _, _| own.report());
    for own in [
        "FAIL  heater.test.toml:3: warm-up / heavy\n      line 5: max(T) <= 80 degC\n",
        "wanted at most 80 degC, but got 98.1",
        "help: similar names: `T`",
        "\n5 tests: 2 passed, 1 failed, 2 could not run\n",
    ] {
        assert!(report.contains(own), "{own}\n{report}");
    }
    desk.tested(|own, _, cx| own.select(Some(Chosen::Test(wanted("warm-up / heavy"))), cx));
    let curve = desk.curve();
    assert_eq!((curve.limits, curve.unit.as_str()), ([None, Some(80.0)], "degC"));
    assert!(curve.point.unwrap().1 > 98.0 && !curve.is_good && curve.run.0.len() > 10);

    // A press on the place of the misspelt name leads there.
    let place = desk.tested(|own, _, cx| {
        let place = own.ended[&wanted("names")].answer.messages[0].places[0].clone();
        own.go(&place, cx);
        place
    });
    assert_eq!((&*place.file, place.line), ("heater.test.toml", 8));
    desk.until(|own, _| own.is_test() && own.is_checked());
    let text = desk.text();
    let line = desk.cx.update(|_, cx| text.read(cx).cursor_position().line);
    assert_eq!(line, 7);
    assert!(desk.read(|own, _| own.messages().is_empty() && !own.is_changeable()));

    // The text of the tests makes only its own results old.
    desk.rewrite("max(t)", "max(T)");
    assert_eq!(desk.states()[1..3], ["failed (old)", "could not run (old)"]);
    desk.view_is(|own| own.task.is_none() && own.ready);
    let states = desk.test(Which::Open);
    assert_eq!(states[2], "failed");
    assert!(desk.tested(|own, _, _| own.report()).contains("got 96.0"), "tau is 10 s here");
    // A test that is gone takes its result along.
    desk.rewrite("name = 'names'", "name = 'new'");
    desk.view_is(|own| own.tests.iter().any(|own| own.title == "new"));
    assert!(desk.tested(|own, _, _| !own.ended.contains_key(&wanted("names"))));
    // Undo leads back to the model through both changes.
    for _ in 0..3 {
        desk.cx.update(|window, cx| Document::undo(&desk.document, window, cx));
        desk.cx.run_until_parked();
    }
    assert_eq!(desk.read(|own, _| own.now().to_owned()), HEATER);
}

#[gpui::test]
fn stored_curves_change_only_when_asked_and_come_back(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let folder = "tests/";
    let test = "models = '..'\ncomponent = 'heater'\nstop = '30 s'\n[[test]]\nname = 'as before'\ncurves = ['T within 0.1 K']\n";
    let path = format!("{folder}heater.test.toml");
    let mut own = work(&[("heater.scape", HEATER), ("other.scape", "component other\nend\n")]);
    own.files.push(File { path: path.clone(), text: test.to_owned() });
    desk.open_tests(own);
    let which = (path.clone(), "as before".to_owned());
    assert_eq!(desk.test(Which::All), ["could not run"]);
    let count = desk.read(|own, _| own.files().len());
    desk.tested(|own, _, cx| own.update(&which, cx));
    desk.view_is(|own| own.task.is_none() && own.asked.is_none() && !own.ended.is_empty());
    desk.view_is(|own| own.ended.values().all(|own| !own.old));
    let report = desk.tested(|own, _, _| own.report());
    assert_eq!(desk.states(), ["passed"], "{report}");
    let stored = "tests/heater.test/as-before.csv";
    let first = desk.read(|own, _| own.text_of(stored).map(str::to_owned)).unwrap();
    assert_eq!(desk.read(|own, _| own.files().len()), count + 1);

    // Another model leaves the curve, and the picture shows where.
    desk.rewrite("load*80", "load*81");
    assert_eq!(desk.states(), ["passed (old)"]);
    assert_eq!(desk.test(Which::All), ["failed"]);
    desk.tested(|own, _, cx| own.select(Some(Chosen::Test(which.clone())), cx));
    let curve = desk.curve();
    assert!(curve.stored.is_some() && curve.near.0 == 0.1);
    assert!(curve.first.unwrap()[0] < curve.largest.unwrap()[0]);
    desk.tested(|own, _, cx| own.update(&which, cx));
    desk.view_is(|own| {
        own.ended.values().all(|own| own.answer.status == Status::Passed && !own.old)
    });
    let second = desk.read(|own, _| own.text_of(stored).map(str::to_owned)).unwrap();
    assert_ne!(first, second);
    // Undo of the text keeps the curve, and the panel brings the old one back.
    desk.cx.update(|window, cx| Document::undo(&desk.document, window, cx));
    desk.cx.run_until_parked();
    assert!(desk.read(|own, _| own.now().contains("load*80")));
    assert_eq!(desk.read(|own, _| own.text_of(stored).map(str::to_owned)), Some(second));
    desk.tested(|own, _, cx| own.put_back(stored, which.clone(), cx));
    desk.view_is(|own| {
        own.ended.values().all(|own| own.answer.status == Status::Passed && !own.old)
    });
    assert_eq!(desk.read(|own, _| own.text_of(stored).map(str::to_owned)), Some(first));
}

#[gpui::test]
fn a_model_without_tests_gets_a_first_one_that_passes(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let shell = desk.shell.clone();
    desk.cx.update(|_, cx| shell.update(cx, |own, cx| own.look_at_tests(true, cx)));
    desk.cx.run_until_parked();
    assert!(desk.tested(|own, _, _| own.task.is_none()), "no engine is needed yet");
    desk.tested(|own, _, cx| own.want(Which::First, cx));
    desk.view_is(|own| !own.ended.is_empty() && own.task.is_none());
    assert_eq!(desk.states(), ["passed"]);
    let text = desk.read(|own, _| own.now().to_owned());
    assert!(text.contains("max(rotor.w) <= ") && text.contains("stop = \"0.5 s\""), "{text}");
    // One step back it is gone.
    desk.cx.update(|window, cx| Document::undo(&desk.document, window, cx));
    desk.cx.run_until_parked();
    assert!(desk.read(|own, _| own.tests().is_empty() && !own.is_test()));
    desk.view_is(|own| own.tests.is_empty());
}

#[gpui::test]
fn a_run_ends_at_once_and_mistakes_of_a_file_stay_in_it(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let long = "stop = '1e6 s'\n[[test]]\nname = 'long'\nlimits = ['max(x) <= 2']\n";
    let files = [
        ("endless.scape", ENDLESS),
        ("endless.test.toml", long),
        ("bad.test.toml", "stop = = 1\n"),
    ];
    desk.open_tests(work(&files));
    desk.view_is(|own| own.listed.len() == 2 && own.task.is_none());
    desk.tested(|own, _, cx| own.want(Which::All, cx));
    desk.view_is(|own| own.runs.is_some());
    desk.tested(|own, _, cx| own.halt(cx));
    assert!(desk.tested(|own, _, _| own.task.is_none() && own.ended.is_empty()));
    let report = desk.tested(|own, _, _| own.report());
    assert!(report.starts_with("ERROR bad.test.toml\n      error[invalid-toml]"), "{report}");
    assert!(
        report.ends_with("1 test: 0 passed, 0 failed, 1 could not run (1 did not run yet)\n"),
        "{report}"
    );
    // The next run has a new engine. A change of the text ends it too.
    desk.tested(|own, _, cx| own.want(Which::All, cx));
    desk.view_is(|own| own.runs.is_some());
    desk.rewrite("value = 0", "value = 0.5");
    let why = Some("The tests were stopped, since a file was changed.".into());
    let said = desk.tested(|own, _, _| (own.runs, own.trouble.clone()));
    assert_eq!(said, (None, why.clone()));
    // The list is read again, and somebody can still see why nothing runs.
    desk.view_is(|own| own.ready && own.task.is_none());
    assert_eq!(desk.tested(|own, _, _| own.trouble.clone()), why);
}

#[gpui::test]
fn two_hundred_tests_run_and_keys_choose_them(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let one = |own: usize| {
        format!(
            "[[test]]\nname = 'number {own}'\nset = ['load = 0.{own:03}']\nlimits = ['max(T) <= 30 degC']\n"
        )
    };
    let tests: Vec<String> = (0..200).map(one).collect();
    let tests = format!("stop = '30 s'\n{}", tests.concat());
    desk.open_tests(work(&[("heater.scape", HEATER), ("heater.test.toml", &tests)]));
    let states = desk.test(Which::All);
    let count = |wanted: &str| states.iter().filter(|own| *own == wanted).count();
    assert_eq!((states.len(), count("passed") + count("failed")), (200, 200));
    assert!(count("failed") > 0);
    desk.tested(|own, window, cx| window.focus(&own.focus, cx));
    desk.cx.simulate_keystrokes("down down");
    let chosen = desk.tested(|own, _, _| own.chosen.clone());
    assert_eq!(chosen, Some(Chosen::Test(wanted("number 0"))));
    desk.cx.simulate_keystrokes("end escape");
    assert_eq!(desk.tested(|own, _, _| own.chosen.clone()), None);
}

#[gpui::test]
fn a_question_about_the_old_list_is_about_the_same_test(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let one = |name: &str, most: u32| {
        format!("[[test]]\nname = '{name}'\nlimits = ['max(T) <= {most} degC']\n")
    };
    let head = "component = 'heater'\nstop = '30 s'\n";
    let first = [head, &one("a", 90), &one("b", 91), &one("c", 92)].concat();
    let second = [head, &one("last", 40)].concat();
    let files = [("heater.scape", HEATER), ("a.test.toml", &*first), ("b.test.toml", &*second)];
    desk.open_tests(work(&files));
    desk.view_is(|own| own.tests.len() == 4);
    assert_eq!(desk.test(Which::All), ["failed"; 4]);
    let last = ("b.test.toml".to_owned(), "last".to_owned());
    let place =
        |file: &str| Place { file: file.to_owned(), line: 1, column: 1, text: String::new() };
    desk.tested(|own, _, cx| own.go(&place("a.test.toml"), cx));
    desk.until(|own, _| own.is_test());
    // Two tests go. Before the list is read again, somebody asks for a curve of a result
    // that still counts.
    desk.rewrite(&[one("b", 91), one("c", 92)].concat(), "");
    let states = ["failed (old)", "failed (old)", "failed (old)", "failed"];
    assert_eq!(desk.states(), states);
    let report = desk.tested(|own, _, _| own.report());
    assert_eq!(report.matches("this result is old").count(), 3, "{report}");
    assert!(report.ends_with("4 tests: 0 passed, 4 failed (3 old)\n"), "{report}");
    desk.tested(|own, _, cx| own.select(Some(Chosen::Test(last.clone())), cx));
    let curve = desk.curve();
    assert_eq!((curve.limits[1], &*curve.name), (Some(40.0), "max(T) <= 40 degC"));
    assert_eq!(desk.tested(|own, _, _| own.tests.len()), 2);
}

#[gpui::test]
fn tests_with_one_title_have_their_own_results(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let tests = "stop = '30 s'\n[[test]]\nname = 'a / b'\nlimits = ['max(T) <= 80 degC']\n\
         [[test]]\nname = 'a'\ncases = ['b: load = 0.5']\nlimits = ['max(T) <= 80 degC']\n";
    desk.open_tests(work(&[("heater.scape", HEATER), ("heater.test.toml", tests)]));
    desk.view_is(|own| own.tests.len() == 2);
    assert_eq!(desk.test(Which::All), ["failed", "passed"]);
}
