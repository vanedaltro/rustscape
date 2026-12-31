//! Tests that stand beside models.

use std::path::{Path, PathBuf};

use rustscape::session::{
    CheckKind, ModelTests, TestOptions, TestReport, TestRun, TestStatus, find_tests, run_tests,
};
use serde_json::Value;

/// A directory that is removed at the end of a test.
pub(super) struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let own = Self(Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tests-{name}")));
        let _ = std::fs::remove_dir_all(&own.0);
        for (name, text) in files {
            own.write(name, text);
        }
        own
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap()
    }

    pub fn run(&self) -> TestReport {
        run_tests(&[&self.0], &TestOptions::default()).unwrap()
    }

    pub fn update(&self) -> TestReport {
        run_tests(&[&self.0], &TestOptions { update: true, ..TestOptions::default() }).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `T` is `20 degC + 80 K (1 - exp(-t/tau))` times the load.
pub(super) const HEATER: &str = "component heater
  inputs
    load = 1;
  end
  parameters
    tau = {10, 's'};
    moment = {5, 's'};
  end
  variables
    T = {value = {20, 'degC'}, priority = priority.high};
    on = 0;
    late = 0;
  end
  equations
    tau*der(T) == {20, 'degC'} + load*{80, 'K'} - T;
    on == if time > moment, 1 else 0 end;
    late == on + load;
  end
end
";

fn heater(name: &str, tests: &str) -> Folder {
    Folder::new(name, &[("heater.scape", HEATER), ("heater.test.toml", tests)])
}

fn only(report: &TestReport) -> &TestRun {
    let runs: Vec<&TestRun> = report.runs().collect();
    assert_eq!(runs.len(), 1, "{}", report.to_text());
    runs[0]
}

/// Whether two reports are the same but for the last digits of numbers, which other
/// computers calculate in another way.
fn assert_same(own: &Value, wanted: &Value, place: &str) {
    match (own, wanted) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            assert!((a - b).abs() <= 1e-6 * a.abs().max(b.abs()), "{place}: {a} and {b}");
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{place}");
            for (k, (a, b)) in a.iter().zip(b).enumerate() {
                assert_same(a, b, &format!("{place}[{k}]"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>(), "{place}");
            for (name, a) in a {
                assert_same(a, &b[name], &format!("{place}.{name}"));
            }
        }
        _ => assert_eq!(own, wanted, "{place}"),
    }
}

#[test]
fn all_languages_give_the_same_report() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bindings/scenario/tests");
    let report = run_tests(&[&folder], &TestOptions::default()).unwrap();
    // Paths begin where the program was started, which is another place here.
    // JSON writes the separators of Windows twice.
    let place = folder.display().to_string().replace('\\', "/");
    let own = report.to_json().replace("\\\\", "/");
    let own = own.replace(&format!("{place}/"), "").replace(&place, "");
    let wanted = std::fs::read_to_string(folder.join("report.json")).unwrap();
    let read = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    assert_same(&read(&own), &read(&wanted), "report");
}

#[test]
fn limits_name_the_case_the_variable_the_value_and_the_time() {
    let folder = heater(
        "limits",
        "stop = '30 s'\n[[test]]\nname = 'warm-up'\n\
         cases = ['light: load = 0.5', 'heavy: load = 1, tau = 8 s']\n\
         limits = [\n  'max(T) <= 80 degC',\n  'falls(T, 0 degC) >= 1 s',\n  'T = 90 .. 99 degC in heavy',\n]\n",
    );
    let report = folder.run();
    assert_eq!(report.status(), TestStatus::Failed);
    let runs: Vec<&TestRun> = report.runs().collect();
    assert_eq!(
        runs.iter().map(|run| run.title()).collect::<Vec<_>>(),
        ["warm-up / light", "warm-up / heavy"]
    );
    assert_eq!((runs[0].status, runs[0].checks.len()), (TestStatus::Passed, 2));
    // What never came is not too early.
    assert_eq!(runs[0].checks[1].value, None);
    let heavy = &runs[1].checks;
    assert_eq!((heavy.len(), runs[1].status), (3, TestStatus::Failed));
    let check = &heavy[0];
    let end = 20.0 + 80.0 * (1.0 - (-30.0 / 8.0_f64).exp());
    assert_eq!((check.kind, check.status), (CheckKind::Limit, TestStatus::Failed));
    assert_eq!((&*check.variable, &*check.unit, check.upper), ("T", "degC", Some(80.0)));
    assert!((check.value.unwrap() - end).abs() < 0.01, "{check:?}");
    assert_eq!((check.time, check.line, check.column), (Some(30.0), 6, 3));
    let text = report.to_text();
    assert!(text.contains("wanted at most 80 degC, but got 98.1"), "{text}");
    assert!(text.contains(" degC at 30 s"), "{text}");
    assert!(text.contains("FAIL ") && text.contains("warm-up / heavy"), "{text}");
}

#[test]
fn a_misspelt_name_has_its_line_and_similar_names() {
    let folder = heater(
        "names",
        "[[test]]\nname = 'a'\nlimits = ['max(t) <= 80 degC', 'T <= 3 V']\n\
         curves = ['lat within 1']\n\
         [[test]]\nname = 'b'\ncases = ['x: tauu = 3 s']\nlimits = ['T <= 100 degC']\n\
         [[test]]\nname = 'c'\nset = ['moment = 3 s', 'momend = 4 s']\nlimits = ['T <= 100 degC']\n\
         [[test]]\nname = 'd'\ncomponent = 'heaters'\nlimits = ['T <= 100 degC']\n",
    );
    let report = folder.run();
    assert_eq!(report.status(), TestStatus::Broken);
    let runs: Vec<&TestRun> = report.runs().collect();
    let place = |run: &TestRun, message: usize| {
        let own = run.messages[message].to_string();
        let line = own.lines().find(|line| line.contains("heater.test.toml:")).unwrap().to_owned();
        line.rsplit("heater.test.toml:").next().unwrap().to_owned()
    };
    // All mistakes of a test come together.
    let codes: Vec<_> = runs[0].messages.iter().map(|own| own.code.as_deref().unwrap()).collect();
    assert_eq!(codes, ["unknown-name", "unit-mismatch", "unknown-name"]);
    assert_eq!(runs[0].messages[0].help.as_deref(), Some("similar names: `T`"));
    assert_eq!(runs[0].messages[2].help.as_deref(), Some("similar names: `late`"));
    assert_eq!(place(runs[0], 0), "3:11: here");
    assert_eq!(place(runs[0], 1), "3:32: here");
    assert_eq!(place(runs[0], 2), "4:11: here");
    assert_eq!(place(runs[1], 0), "7:10: here");
    assert_eq!(place(runs[2], 0), "11:24: here");
    assert_eq!(place(runs[3], 0), "15:13: here");
    assert!(runs.iter().all(|run| run.status == TestStatus::Broken && run.checks.is_empty()));
}

#[test]
fn mistakes_of_a_file_have_lines() {
    let read = |text: &str| ModelTests::from_text("a.test.toml", text);
    let test = "[[test]]\nname = 'a'\nlimits = ['T <= 1 K']\n";
    assert_eq!(read(test).unwrap().tests.len(), 1);
    for (text, line, part) in [
        ("[[test]]\nname = 'a'\nlimits = [", 3, "cannot be read"),
        ("", 1, "no test"),
        ("test = 3\n", 1, "[[test]]"),
        ("stops = '1 s'\n[[test]]\nname = 'a'\nlimits = ['T <= 1 K']\n", 1, "`stops`"),
        ("stop = '1 K'\n[[test]]\nname = 'a'\nlimits = ['T <= 1 K']\n", 1, "`stop` needs a time"),
        ("stop = -1\n[[test]]\nname = 'a'\nlimits = ['T <= 1 K']\n", 1, "`stop` needs a time"),
        ("[[test]]\nlimits = ['T <= 1 K']\n", 1, "no `name`"),
        ("[[test]]\nname = 'a'\n", 1, "checks nothing"),
        ("[[test]]\nname = 'a'\nlimits = []\n", 3, "checks nothing"),
        ("[[test]]\nname = 'a'\nlimits = [3]\n", 3, "needs a text"),
        ("[[test]]\nname = '?'\nlimits = ['T <= 1 K']\n", 2, "a letter or a digit"),
        ("[[test]]\nname = \"a\\nb\\u0007\"\nlimits = ['T <= 1 K']\n", 2, "needs a text"),
        ("[[test]]\nname = 'a'\nerror = 'x'\nlimits = ['T <= 1 K']\n", 3, "either an error"),
        ("[[test]]\nname = 'a'\nmessage = 'x'\nlimits = ['T <= 1 K']\n", 3, "only with `error`"),
        ("[[test]]\nname = 'a'\nlimits = ['T <= 1 K']\ncases = ['b']\n", 4, "no case"),
        ("[[test]]\nname = 'a'\nlimits = ['x <= 1']\ncases = ['b:', 'B:']\n", 4, "two cases"),
        ("[[test]]\nname = 'a'\nlimits = ['T <= 1 K']\nset = 'R'\n", 4, "`R = 4.7 kOhm`"),
        ("[[test]]\nname = 'a'\nlimits = ['T <= 1 K']\nmethod = 'x'\n", 4, "no method"),
        ("[[test]]\nname = 'a'\nlimits = ['T <= 1 K']\nrtol = 0\n", 4, "positive number"),
        (
            "[[test]]\nname = 'a b'\nlimits = ['x <= 1']\n[[test]]\nname = 'A-b'\nlimits = ['x <= 1']\n",
            5,
            "two tests",
        ),
    ] {
        let error = read(text).unwrap_err();
        assert!(error.to_string().contains(part), "{text}\n{error}");
        assert_eq!(
            (error.file(), error.line()),
            (Some("a.test.toml"), Some(line)),
            "{text}\n{error}"
        );
    }
    let all = read("a = 1\nb = 2\n[[test]]\nname = 'a'\nlimits = ['T <= 1 K']\n").unwrap_err();
    assert_eq!(all.messages().len(), 2);
}

#[test]
fn stored_curves_do_not_depend_on_the_steps() {
    let text = |own: &str| {
        format!(
            "stop = '20 s'\n[[test]]\nname = 'Curves of it'\n{own}\ncurves = ['T within 0.01 K', 'on within 0.01 and 1 ms']\n"
        )
    };
    let folder = heater("steps", &text(""));
    let run = only(&folder.run()).clone();
    assert_eq!(run.status, TestStatus::Broken);
    assert_eq!(run.messages[0].code.as_deref(), Some("no-stored-curve"));
    assert!(!folder.0.join("heater.test").exists(), "only `update` writes files");

    assert!(folder.update().passed());
    let stored = folder.read("heater.test/curves-of-it.csv");
    assert!(stored.starts_with("time [s],T [degC],on [1]\n0.0,20."), "{stored}");
    assert!(folder.run().passed());
    // Steps, tolerances, the method and the interval have no influence.
    for own in ["rtol = 1e-9\nmax-step = '10 ms'", "method = 'trapezoidal'", "interval = '0.17 s'"]
    {
        folder.write("heater.test.toml", &text(own));
        let report = folder.run();
        assert!(report.passed(), "{own}\n{}", report.to_text());
    }
    // An update keeps what is still near.
    assert!(folder.update().passed());
    assert_eq!(folder.read("heater.test/curves-of-it.csv"), stored);
}

#[test]
fn a_curve_that_left_its_band_says_when_and_how_far() {
    let text = |own: &str| {
        format!(
            "stop = '20 s'\n[[test]]\nname = 'c'\n{own}\ncurves = ['T within 1 K', 'on within 0.1 and 0.5 s']\n"
        )
    };
    let folder = heater("band", &text(""));
    assert!(folder.update().passed());
    // The jump may move by half a second, and not more.
    folder.write("heater.test.toml", &text("set = 'moment = 5.4 s'"));
    assert!(folder.run().passed());
    folder.write("heater.test.toml", &text("set = 'moment = 5.6 s'"));
    let run = only(&folder.run()).clone();
    assert_eq!(
        (run.checks[0].status, run.checks[1].status),
        (TestStatus::Passed, TestStatus::Failed)
    );
    let first = run.checks[1].first.unwrap();
    assert!((first.time - 5.0).abs() < 0.11, "{first:?}");
    // With another time constant, the difference is the largest at its peak.
    folder.write("heater.test.toml", &text("set = 'tau = 11 s'"));
    let run = only(&folder.run()).clone();
    let check = &run.checks[0];
    let far = |time: f64| 80.0 * ((-time / 11.0).exp() - (-time / 10.0).exp());
    let (first, most) = (check.first.unwrap(), check.largest.unwrap());
    assert_eq!(check.status, TestStatus::Failed);
    assert!(far(first.time) > 0.99 && far(first.time - 0.1) < 1.01, "{first:?}");
    assert!((first.stored - first.value - far(first.time)).abs() < 0.01, "{first:?}");
    assert!((first.difference - far(first.time)).abs() < 0.01, "a difference has no 273.15");
    assert!((most.difference - far(most.time)).abs() < 0.01 && (most.time - 10.5).abs() < 0.5);
    // Another end is a difference too.
    folder.write("heater.test.toml", &text("").replace("20 s", "19 s"));
    let run = only(&folder.run()).clone();
    assert_eq!(run.status, TestStatus::Failed);
    assert!(run.checks[0].message.contains("ends at 20 s and the run at 19 s"), "{run:?}");
    // And an update accepts it.
    assert!(folder.update().passed() && folder.run().passed());
}

#[test]
fn damaged_and_forgotten_curves_are_named() {
    let text = "stop = '1 s'\n[[test]]\nname = 'c'\ncases = ['a:', 'b: load = 2']\ncurves = ['T within 1 K in a']\nlimits = ['T >= 0 degC']\n";
    let folder = heater("damaged", text);
    let report = folder.update();
    assert!(report.passed(), "{}", report.to_text());
    // The other case has no curve, so it has no file.
    assert!(folder.0.join("heater.test/c.a.csv").is_file());
    assert!(!folder.0.join("heater.test/c.b.csv").exists());
    let good = folder.read("heater.test/c.a.csv");
    for (damage, part) in [
        ("", "first column"),
        ("time [s],T [degC]\n0,1\nx,2\n", "line 3"),
        ("time [s],late [1]\n0,1\n1,2\n", "`T` is not stored"),
        ("time [s],T [V]\n0,1\n1,2\n", "cannot be converted"),
    ] {
        folder.write("heater.test/c.a.csv", damage);
        let report = folder.run();
        assert_eq!(report.status(), TestStatus::Broken);
        assert!(report.to_text().contains(part), "{}", report.to_text());
    }
    // Kelvins mean the same, and line ends do not matter.
    folder.write("heater.test/c.a.csv", &good.replace('\n', "\r\n"));
    assert!(folder.run().passed());
    assert!(folder.update().passed());
    folder.write("heater.test/old.csv", &good);
    let report = folder.run();
    assert!(report.passed());
    assert_eq!(report.files[0].unused, [folder.0.join("heater.test/old.csv")]);
    assert!(report.to_text().contains("no test uses"), "{}", report.to_text());
}

#[test]
fn wanted_errors_are_told_from_others() {
    let folder = Folder::new(
        "errors",
        &[
            (
                "tank.scape",
                "component tank\n parameters\n  most = {1, 'm'};\n end\n variables\n  h = {value = {0, 'm'}, priority = priority.high};\n end\n equations\n  assert(h < most, 'the tank is full');\n  der(h) == {1, 'm/s'};\n end\nend\n",
            ),
            (
                "tank.test.toml",
                "stop = '2 s'\n[[test]]\nname = 'right'\nerror = 'assertion'\nmessage = 'is full'\n\
             [[test]]\nname = 'other text'\nerror = 'assertion'\nmessage = 'is empty'\n\
             [[test]]\nname = 'other code'\nerror = 'singular'\n\
             [[test]]\nname = 'none'\nerror = 'assertion'\nset = 'most = 3 m'\n\
             [[test]]\nname = 'typo'\nerror = 'assertion'\nset = 'mist = 3 m'\n\
             [[test]]\nname = 'compiler'\nerror = 'unit-mismatch'\nset = 'most = 3 V'\n\
             [[test]]\nname = 'limit'\nlimits = ['h <= 9 m']\n",
            ),
        ],
    );
    let report = folder.run();
    let found: Vec<_> = report.runs().map(|run| run.status).collect();
    let [passed, failed, broken] = [TestStatus::Passed, TestStatus::Failed, TestStatus::Broken];
    let wanted = [passed, failed, failed, failed, broken, passed, broken];
    assert_eq!(found, wanted, "{}", report.to_text());
    let runs: Vec<&TestRun> = report.runs().collect();
    assert!((runs[0].checks[0].time.unwrap() - 1.0).abs() < 1e-6);
    assert!(runs[2].checks[0].message.contains("but `assertion` came at 1 s"), "{:?}", runs[2]);
    assert!(runs[3].checks[0].message.contains("had none"));
}

/// They would fail for every model, or for reasons that nobody sees.
#[test]
fn limits_that_make_no_sense_are_mistakes() {
    let limits = ["T = 90 .. 20 degC", "max(T) <= 200 degC within -150 K"];
    let text = format!("stop = '1 s'\n[[test]]\nname = 'a'\nlimits = {limits:?}\n");
    let report = heater("senseless", &text).run();
    let run = only(&report);
    assert_eq!(run.status, TestStatus::Broken, "{}", report.to_text());
    let messages: Vec<&str> = run.messages.iter().map(|own| &*own.message).collect();
    let wanted = [
        "the limit for `T` at the end makes no sense",
        "the tolerance for the largest value of `T` makes no sense",
    ];
    assert_eq!(messages, wanted);
    assert!(run.messages.iter().all(|own| own.code.as_deref() == Some("invalid-test")));
}

/// A mistake in the test is not a model that does something else than wanted.
#[test]
fn a_mistake_beside_a_wanted_error_is_no_failure() {
    let folder = heater(
        "mistakes",
        "stop = '1 s'\n[[test]]\nname = 'component'\ncomponent = 'heeter'\nerror = 'assertion'\n\
         [[test]]\nname = 'input'\ncases = ['a: load = 3 V']\nerror = 'assertion'\n",
    );
    let report = folder.run();
    let text = report.to_text();
    for (run, line) in report.runs().zip([4, 8]) {
        assert_eq!(run.status, TestStatus::Broken, "{text}");
        assert!(text.contains(&format!("heater.test.toml:{line}:")), "{text}");
    }
    assert_eq!(report.runs().count(), 2);
}

#[test]
fn the_model_is_found_in_a_package_and_a_library() {
    let gain = "component gain\n outputs\n  y = {0, 'm'};\n end\n parameters\n  k = 2;\n end\n equations\n  y == k*{1, 'm'};\n end\nend\n";
    let test = "[[test]]\nname = 'a'\nstop = 0\nlimits = ['y = 2 m', 'k = 2']\n";
    let whole = "component whole\n components\n  g = drive.gain(k = 3);\n end\nend\n";
    let folder = Folder::new(
        "package",
        &[
            ("rustscape.toml", "[package]\nname = \"pack\"\nversion = \"1.0.0\"\n"),
            ("models/drive/gain.scape", gain),
            ("models/drive/gain.test.toml", test),
            ("examples/whole.scape", whole),
            (
                "examples/whole.test.toml",
                "[[test]]\nname = 'b'\nstop = 0\nlimits = ['g.y = 3 m']\n",
            ),
            (
                "tests/far.test.toml",
                "component = 'drive.gain'\nmodels = '../models'\n[[test]]\nname = 'c'\nstop = 0\nlimits = ['y = 2 m']\n",
            ),
            (".hidden/x.test.toml", "nothing"),
            ("build/CACHEDIR.TAG", "Signature: 8a477f597d28d172789f06886806bc55"),
            ("build/x.test.toml", "nothing"),
        ],
    );
    let report = folder.run();
    assert!(report.passed(), "{}", report.to_text());
    let names: Vec<_> = report.runs().map(|run| &*run.test).collect();
    assert_eq!(names, ["b", "a", "c"]);
    // A file for itself is the same as in the whole folder.
    let file = folder.0.join("models/drive/gain.test.toml");
    assert_eq!(find_tests(&file).unwrap(), std::slice::from_ref(&file));
    let twice = run_tests(&[&file, &file], &TestOptions::default()).unwrap();
    assert_eq!(twice.runs().count(), 1);
    let error = run_tests(&[folder.0.join(".hidden/none")], &TestOptions::default()).unwrap_err();
    assert_eq!(error.code(), "unreadable");
    let error = run_tests(&[folder.0.join("models/drive/gain.scape")], &TestOptions::default());
    assert_eq!(error.unwrap_err().code(), "unreadable");
}

#[test]
fn a_program_in_verilog_a_can_have_tests() {
    let folder = Folder::new(
        "verilog",
        &[
            (
                "rc.va",
                "`include \"disciplines.vams\"\nmodule rc;\n parameter real r = 1k;\n electrical a, gnd;\n ground gnd;\n analog begin\n  V(a, gnd) <+ r*1m;\n end\nendmodule\n",
            ),
            (
                "rc.test.toml",
                "stop = '1 s'\n[[test]]\nname = 'a'\ncases = ['one: r = 2k', 'two: r = 3k']\nlimits = ['a.V <= 2.5 V']\n",
            ),
        ],
    );
    let report = folder.run();
    let found: Vec<_> = report.runs().map(|run| run.status).collect();
    assert_eq!(found, [TestStatus::Passed, TestStatus::Failed], "{}", report.to_text());
}

#[test]
fn threads_change_nothing_and_a_stop_ends_all() {
    let cases: Vec<String> = (1..30).map(|k| format!("'c{k}: tau = {k} s'")).collect();
    let text = format!(
        "[[test]]\nname = 'many'\ncases = [{}]\nlimits = ['T <= 90 degC', 'late = 2']\n",
        cases.join(", ")
    );
    let folder = heater("threads", &text);
    let report = |threads| {
        let options = TestOptions { threads, ..TestOptions::default() };
        run_tests(&[&folder.0], &options).unwrap()
    };
    let one = report(1);
    assert_eq!(one.status(), TestStatus::Failed);
    assert_eq!((one.to_json(), one.to_text()), (report(8).to_json(), report(8).to_text()));
    let options =
        TestOptions { names: vec!["/ c7".into(), "c12".into()], ..TestOptions::default() };
    assert_eq!(run_tests(&[&folder.0], &options).unwrap().runs().count(), 2);
    let options = TestOptions { names: vec!["c99".into()], ..TestOptions::default() };
    assert_eq!(run_tests(&[&folder.0], &options).unwrap_err().code(), "no-tests");
    let options = TestOptions::default();
    options.stop.stop();
    let stopped = run_tests(&[&folder.0], &options).unwrap();
    assert!(stopped.stopped && !stopped.passed());
}

/// The elements and attributes that readers of this format know, which came from
/// Ant: `testsuites` with `testsuite` with `testcase` with `failure` or `error`.
#[test]
fn junit_reports_have_the_usual_form_whatever_the_names_are() {
    let folder = heater(
        "junit",
        "stop = '1 s'\n[[test]]\nname = '<a> & \"b\" ]]> é'\ncases = [\"it's: load = 1\", '--> b: load = 2']\n\
         limits = ['late <= 1.5']\n\
         [[test]]\nname = 'typo'\nlimits = ['x < 3']\n",
    );
    folder.write("wrong.test.toml", "x = \"\\u001b\u{7f}<\" = 3");
    let report = folder.run();
    let text = report.to_junit();
    let page = roxmltree::Document::parse(&text).unwrap();
    let root = page.root_element();
    assert_eq!(root.tag_name().name(), "testsuites");
    let number = |node: roxmltree::Node, name: &str| -> f64 {
        node.attribute(name).unwrap_or_else(|| panic!("no `{name}`")).parse().unwrap()
    };
    let suites: Vec<_> = root.children().filter(roxmltree::Node::is_element).collect();
    let mut all = [0.0; 3];
    for suite in &suites {
        assert_eq!(suite.tag_name().name(), "testsuite");
        assert!(suite.attribute("name").is_some() && number(*suite, "time") >= 0.0);
        let cases: Vec<_> = suite.children().filter(roxmltree::Node::is_element).collect();
        let having = |name: &str| {
            cases.iter().filter(|own| own.children().any(|own| own.has_tag_name(name))).count()
        };
        #[expect(clippy::cast_precision_loss, reason = "there are few")]
        let counts = [cases.len(), having("failure"), having("error")].map(|own| own as f64);
        assert_eq!(counts, ["tests", "failures", "errors"].map(|name| number(*suite, name)));
        all.iter_mut().zip(counts).for_each(|(all, own)| *all += own);
        for case in &cases {
            assert_eq!(case.tag_name().name(), "testcase");
            assert!(case.attribute("classname").is_some() && number(*case, "time") >= 0.0);
            let inside: Vec<_> = case.children().filter(roxmltree::Node::is_element).collect();
            assert!(inside.len() <= 1);
            for own in inside {
                assert!(own.attribute("message").is_some() && own.attribute("type").is_some());
                assert!(own.text().is_some_and(|text| !text.is_empty()));
            }
        }
    }
    assert_eq!(all, ["tests", "failures", "errors"].map(|name| number(root, name)));
    assert_eq!(all, [4.0, 1.0, 2.0], "{text}");
    let names: Vec<_> = page.descendants().filter(|own| own.has_tag_name("testcase")).collect();
    assert_eq!(names[0].attribute("name"), Some("<a> & \"b\" ]]> é / it's"));
}

#[test]
fn notes_for_github_cannot_be_forged() {
    let folder = heater(
        "github",
        "stop = '1 s'\n[[test]]\nname = '100%, a::b::error::c'\nlimits = [\n  'late <= 1.5',\n  'T <= 1 K',\n]\n",
    );
    let report = folder.run();
    let text = report.to_github(&folder.0);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "::error file=heater.test.toml,line=6,col=3,title=Failed%3A 100%25%2C a%3A%3Ab%3A%3Aerror%3A%3Ac::T <= 1 K%0Awanted at most 1 K, but got 300.763 K"
        ]
    );
    let (begin, end) = TestReport::github_pause("abc");
    assert_eq!((&*begin, &*end), ("::stop-commands::abc\n", "::abc::\n"));
}
