//! Fits in the whole window, with the real engine.

use std::fmt::Write as _;

use gpui::TestAppContext;

use super::*;
use crate::desk::{Desk, open};
use crate::work::{Opened, Work};

const COOLING: &str = include_str!("../../../docs/tutorial/measurement/cooling.scape");
const REST: &str = include_str!("../../../docs/tutorial/measurement/rest.json");
const TUTORIAL: &str = include_str!("../../../docs/tutorial/measurement.md");
const CELLS: [(&str, &str); 3] = [
    ("cell-2.csv", include_str!("../../../docs/tutorial/measurement/cell-2.csv")),
    ("cell-3.csv", include_str!("../../../docs/tutorial/measurement/cell-3.csv")),
    ("cell-4.csv", include_str!("../../../docs/tutorial/measurement/cell-4.csv")),
];
/// Two parameters of which only the product is known, and the first temperature.
const ALL: &str = r#"{"vary": ["R = 1 .. 100 K/W", "C = 10 .. 500 J/K",
    "start = 30 .. 50 degC"], "trials": [{"file": "cell-2.csv", "columns": ["time = time_s in s",
    "surface = surface_degC in degC", "chamber = chamber_degC in degC"]}]}"#;

fn given(all: &[(&str, &str)]) -> Given {
    all.iter().map(|own| (own.0.to_owned(), own.1.as_bytes().to_vec())).collect()
}

impl Desk<'_> {
    fn fits(&mut self) -> Entity<FitView> {
        let shell = self.shell.clone();
        self.cx.update(|_, cx| shell.read(cx).fit().clone())
    }

    fn fitter<R>(
        &mut self,
        act: impl FnOnce(&mut FitView, &mut Window, &mut Context<FitView>) -> R,
    ) -> R {
        let view = self.fits();
        let done = self.cx.update(|window, cx| view.update(cx, |own, cx| act(own, window, cx)));
        self.cx.run_until_parked();
        done
    }

    fn fit_is(&mut self, wanted: impl Fn(&FitView, &gpui::App) -> bool) {
        let view = self.fits();
        for _ in 0..4000 {
            self.cx.executor().advance_clock(Duration::from_millis(300));
            self.cx.run_until_parked();
            if self.cx.update(|_, cx| wanted(view.read(cx), cx)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let state = self.fitter(|own, _, cx| {
            let fit = own.fit.as_ref().map(|own| (&own.trouble, own.task.is_some(), &own.progress));
            format!(
                "{} {fit:?} {:?} {:?} {:?}",
                own.is_ready(cx),
                own.wants,
                own.refused,
                own.trouble
            )
        });
        panic!("this did not happen: {state}");
    }

    /// Opens files as somebody does who drops them.
    fn drop_files(&mut self, files: &[(&str, &str)]) {
        let (shell, files) = (self.shell.clone(), given(files));
        self.cx.update(|window, cx| {
            shell.update(cx, |own, cx| own.take_files(Ok(files), window, cx));
        });
        self.cx.run_until_parked();
    }

    fn model(&mut self, text: &str) {
        let shell = self.shell.clone();
        let work = Work::one(text, "1 s", &[]);
        self.cx.update(|_, cx| shell.update(cx, |own, cx| own.replace(work, cx)));
        let text = text.to_owned();
        self.until(|own, _| own.now() == text && own.is_checked());
        self.settle();
    }

    fn read_all(&mut self) {
        self.fit_is(|own, cx| own.is_ready(cx) && !own.trials.is_empty());
    }

    /// Fits as the button does it, until there is an answer.
    fn fit(&mut self) -> Rc<Step> {
        self.fitter(|_, _, cx| cx.emit(Wish::Begin(true)));
        self.fit_is(|own, _| own.wants.is_none() && own.fit.is_some() && !own.is_fitting());
        let trouble = self.fitter(|own, _, _| own.fit.as_ref().unwrap().trouble.clone());
        assert_eq!(trouble, None);
        self.fit_drawn();
        self.fitter(|own, _, _| own.answer().unwrap())
    }

    fn fit_drawn(&mut self) {
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// Writes into a field as somebody does.
    fn fill(&mut self, find: impl Fn(&FitView) -> Entity<InputState>, text: &str) {
        self.fitter(|own, window, cx| {
            find(own).update(cx, |own, cx| own.set_value(text.to_owned(), window, cx));
            own.changed(cx);
        });
    }
}

#[gpui::test]
fn the_fit_of_the_tutorial_goes_into_the_text_and_back(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.model(COOLING);
    let mut files = vec![("rest.json", REST)];
    files.extend(CELLS);
    desk.drop_files(&files);
    assert!(desk.told().contains("question about measurements is open"), "{}", desk.told());
    desk.read_all();
    let answer = desk.fit();
    // The answer is that of the command, which the tutorial shows.
    assert!(TUTORIAL.contains(answer.text.trim_end()), "{}", answer.text);
    assert_eq!(answer.messages[0].severity, "warning");
    assert_eq!((answer.patterns[0], answer.after.len()), (true, 3));
    desk.fitter(|own, _, _| {
        let series = &own.fit.as_ref().unwrap().series;
        assert_eq!((series.len(), &series[0].used[..2]), (3, "ff"));
        assert!(series[1].used.chars().all(|own| own == 'c'));
    });
    // The question that is saved is that of the file.
    let file = desk.fitter(|own, _, cx| own.file(cx));
    let read = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    let expected = REST.replace("\"use\": \"fit\",", "");
    assert_eq!(read(&file), read(&expected));

    desk.fitter(|own, _, cx| own.write(cx));
    desk.until(|own, _| own.now() != COOLING && own.is_checked() && !own.is_changing());
    let value = format!("R = {{{}, 'K/W'}};", answer.values[0].value);
    assert_eq!(desk.now(), COOLING.replace("R = {5, 'K/W'};", &value));
    // No answer outlives its text.
    desk.fitter(|own, _, _| assert!(own.fit.is_none() && own.gone));
    desk.undo();
    assert_eq!(desk.now(), COOLING);
}

#[gpui::test]
fn parameters_that_hide_each_other_are_named(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.model(COOLING);
    desk.drop_files(&[("all.json", ALL), CELLS[0]]);
    // It waits for the model and the table by itself.
    let answer = desk.fit();
    assert!(answer.text.contains("R and C hide each other"), "{}", answer.text);
    // The tutorial names the table with its folder.
    let text = answer.text.replace("  cell-2.csv", "  measurement/cell-2.csv");
    assert!(TUTORIAL.contains(text.trim_end()), "{text}");
    // Only a comparison has curves and no answer.
    desk.fitter(|own, _, cx| own.begin(false, cx));
    desk.fit_is(|own, _| {
        own.fit.as_ref().is_some_and(|own| !own.series.is_empty()) && !own.is_fitting()
    });
    desk.fit_drawn();
    desk.fitter(|own, _, _| assert!(own.answer().is_none()));
    // Another table with the same name ends what was said about the first one.
    desk.drop_files(&[(CELLS[0].0, CELLS[1].1)]);
    desk.fitter(|own, _, _| assert!(own.fit.is_none() && own.gone && own.trials.len() == 1));
}

#[gpui::test]
fn two_meanings_are_asked_and_units_are_never_guessed(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.model(COOLING);
    let mut table = String::from("time_min;surface;chamber (°C)\n");
    for k in 0..30 {
        let time = 2.0 * f64::from(k);
        let body = 27.0 + 16.0 * (-time * 60.0 / 600.0).exp();
        let body = if k == 3 { String::new() } else { format!("{body:.3}").replace('.', ",") };
        writeln!(table, "{time};{body};27").unwrap();
    }
    desk.drop_files(&[("a.csv", &table)]);
    desk.read_all();
    desk.fit_drawn();
    let asked = desk.fitter(|own, _, _| own.trials[0].table.clone().unwrap().questions.clone());
    assert_eq!((asked.len(), &*asked[0].choice), (1, "decimal"));
    let name = |k: usize| move |own: &FitView| own.trials[0].own.columns[k].name.input.clone();
    let unit = |k: usize| move |own: &FitView| own.trials[0].own.columns[k].unit.input.clone();
    desk.fill(name(0), "time");
    desk.fill(name(1), "surface");
    desk.fill(name(2), "chamber");
    desk.fitter(FitView::add_unknown);
    desk.fill(|own| own.vary[0].name.input.clone(), "R");
    desk.fill(|own| own.vary[0].low.input.clone(), "1");
    desk.fill(|own| own.vary[0].high.input.clone(), "100");
    // Each mistake has its line.
    desk.fit_is(|own, cx| own.mistakes(cx).1[0].0[1].is_some());
    let wrong = desk.fitter(|own, _, cx| own.mistakes(cx).1[0].0.clone());
    assert!(wrong[0].as_ref().unwrap().contains("it can be `min`"), "{wrong:?}");
    assert!(wrong[1].as_ref().unwrap().contains("choose the decimal"), "{wrong:?}");
    assert_eq!(wrong[2], None);
    // An engine that is asked anyway says the same.
    desk.fitter(|own, _, cx| own.begin(true, cx));
    desk.fit_is(|own, _| own.fit.as_ref().is_some_and(|own| own.trouble.is_some()));
    desk.fitter(|own, _, cx| own.answer_reading(0, "decimal", Some(json!(",")), cx));
    desk.fill(unit(0), "min");
    desk.fill(unit(1), "V");
    desk.fit_is(|own, cx| {
        own.mistakes(cx).1[0].0[1].as_ref().is_some_and(|own| own.contains("`V`"))
    });
    desk.fill(unit(1), "degC");
    let answer = desk.fit();
    assert!((answer.values[0].value - 10.0).abs() < 1e-3, "{answer:?}");
    assert!(answer.text.contains("1 missing"), "{}", answer.text);
    let file = desk.fitter(|own, _, cx| own.file(cx));
    assert!(file.contains("\"decimal\": \",\"") && file.contains("R = 1 .. 100 K/W"), "{file}");
    // The same question from its file has the same answer.
    desk.fitter(|own, window, cx| own.take(&file, window, cx).unwrap());
    assert_eq!(desk.fit().text, answer.text);
}

#[gpui::test]
fn damaged_and_long_tables_have_a_reason(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.model(COOLING);
    let wide = format!("{}\n{}\n", vec!["a"; 300].join(","), vec!["1"; 300].join(","));
    let all = [("empty.csv", ""), ("odd.csv", "\u{0}\u{1}\"\n\"\"\"x;\n"), ("wide.csv", &wide)];
    for (count, own) in all.iter().enumerate() {
        desk.drop_files(&[*own]);
        desk.fit_is(|own, _| own.trials.len() == count + 1 && own.trials[count].table.is_some());
        desk.fit_drawn();
    }
    desk.fitter(|own, _, cx| {
        assert!(own.trials[0].table.as_ref().unwrap().trouble.is_some());
        assert_eq!(own.trials[2].own.columns.len(), COLUMNS);
        for _ in 0..3 {
            own.remove_trial(0, cx);
        }
        assert!(own.tables.is_empty() && own.file(cx).is_empty());
    });
    let mut table = String::from("time [s],surface [degC]\n");
    for k in 0..100_001 {
        writeln!(table, "{k},30").unwrap();
    }
    desk.drop_files(&[("long.csv", &table)]);
    let question = r#"{"vary": ["R"], "trials": [{"file": "long.csv", "columns":
        ["time = time", "surface = surface"]}]}"#;
    desk.fitter(|own, window, cx| own.take(question, window, cx).unwrap());
    desk.fitter(|own, _, cx| own.begin(true, cx));
    desk.fit_is(|own, _| own.fit.as_ref().is_some_and(|own| own.trouble.is_some()));
    let why = desk.fitter(|own, _, _| own.fit.as_ref().unwrap().trouble.clone().unwrap());
    assert!(why.contains("100001") && why.contains("rustscape fit"), "{why}");
    let large = vec![("large.csv".to_owned(), vec![b'1'; LARGEST + 1])];
    let why = desk.fitter(|own, window, cx| own.take_tables(large, window, cx).unwrap_err());
    assert!(why.contains("rustscape fit"), "{why}");
}

#[gpui::test]
fn the_question_stays_with_the_model_and_the_tables_do_not(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.model(COOLING);
    desk.drop_files(&[("all.json", ALL), CELLS[0]]);
    desk.read_all();
    let shell = desk.shell.clone();
    let work = desk.cx.update(|_, cx| shell.update(cx, |own, cx| own.work(cx)));
    assert!(work.settings[KEY].contains("surface_degC") && !work.saved);
    assert!(!work.text().contains("43.7") && !work.plan().contains("surface_degC"));
    // From its file, with a table or without one.
    let packed = Work::packed(&work.files, &work.shapes, ["", &work.settings[KEY]]).unwrap();
    assert_eq!(packed.0, "cooling.zip");
    let Ok(Opened::Work(read)) = Work::given(vec![(packed.0, packed.2)]) else { panic!() };
    assert_eq!(read.settings[KEY], work.settings[KEY]);
    desk.cx.update(|_, cx| shell.update(cx, |own, cx| own.replace(read, cx)));
    desk.cx.run_until_parked();
    desk.fit_is(|own, _| own.trials.len() == 1);
    desk.fitter(|own, _, cx| {
        own.show(true, cx);
        assert!(!own.is_there(&own.trials[0].own));
        assert!(own.missing(cx).unwrap().contains("cell-2.csv is not open"));
    });
    desk.fit_drawn();
    desk.drop_files(&CELLS[..1]);
    assert!(desk.fit().text.contains("hide each other"));
}

#[gpui::test]
fn a_pasted_table_is_read_and_a_fit_can_be_ended(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.model(COOLING);
    let shell = desk.shell.clone();
    desk.cx.update(|window, cx| {
        let fit = shell.read(cx).fit().clone();
        fit.update(cx, |own, cx| {
            own.show(true, cx);
            own.show_paste(window, cx);
            let field = own.paste.clone().unwrap();
            field.update(cx, |own, cx| own.set_value("time [s]\tT\n0\t40\n600\t33\n", window, cx));
            own.take_pasted(window, cx);
        });
    });
    desk.read_all();
    desk.fitter(|own, _, _| {
        let table = own.trials[0].table.as_ref().unwrap();
        assert_eq!((&*own.trials[0].own.file, &*table.separator), ("pasted.csv", "tab"));
        assert_eq!((own.paste.is_none(), table.columns.len()), (true, 2));
    });
    desk.fit_drawn();
    // Change something while a fit goes on: nobody gets an answer about another question.
    desk.fitter(|own, window, cx| {
        own.take(ALL, window, cx).unwrap();
        own.take_tables(given(&CELLS[..1]), window, cx).unwrap();
    });
    desk.read_all();
    desk.fitter(|own, _, cx| {
        own.begin(true, cx);
        assert!(own.is_fitting(), "{:?} {:?}", own.wants, own.refused);
        own.changed(cx);
        assert!(own.is_fitting(), "the question is the same");
        own.trials[0].own.only_checks = true;
        own.changed(cx);
        assert!(own.fit.is_none() && own.gone);
        own.trials[0].own.only_checks = false;
        own.changed(cx);
    });
    // The first click ends it with what it has.
    desk.fitter(|own, _, cx| own.begin(true, cx));
    desk.fit_is(|own, _| own.fit.is_some());
    desk.fitter(|own, _, cx| own.halt(cx));
    desk.fit_is(|own, _| own.fit.is_some() && !own.is_fitting());
    let done = desk.fitter(|own, _, _| own.fit.as_ref().unwrap().trouble.clone());
    assert!(done.is_none() || desk.fitter(|own, _, _| own.answer().is_none()), "{done:?}");
    // The second one gives up.
    desk.fitter(|own, _, cx| {
        own.begin(true, cx);
        own.halt(cx);
        own.halt(cx);
        assert!(own.fit.is_none() && own.refused.as_ref().unwrap().contains("given up"));
    });
    assert!(desk.fit().text.contains("hide each other"));
}
