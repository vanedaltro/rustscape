//! Tests of models that a program runs one at a time, also from texts that nobody has
//! saved.

use rustscape::analysis::Stop;
use rustscape::session::{
    FileReport, LimitAxis, Project, TestBench, TestCheck, TestFiles, TestReport, TestRun,
    TestStatus,
};

use super::model_tests::{Folder, HEATER};

const TESTS: &str = "stop = '30 s'\n[[test]]\nname = 'warm-up'\n\
     cases = ['light: load = 0.5', 'heavy: load = 1, tau = 8 s']\n\
     limits = [\n  'max(T) <= 80 degC',\n  'reaches(T, 60 degC) <= 5 s in heavy',\n  'integral(T) >= 0 K*s',\n]\n\
     curves = ['late within 0.01 and 1 ms', 'T within 0.1 K']\n\
     [[test]]\nname = 'names'\nlimits = ['max(t) <= 80 degC', 'tau >= 20 s']\n\
     [[test]]\nname = 'wants an error'\nset = ['moment = 1 V']\nerror = 'unit-mismatch'\n\
     [[test]]\nname = 'wants another one'\nerror = 'singular'\n\
     [[test]]\nname = 'a parameter'\nlimits = ['tau >= 20 s']\n";

/// All runs of a file.
fn all(bench: &TestBench) -> Vec<(usize, Option<usize>)> {
    let tests = bench.tests().tests.iter().enumerate();
    let runs = tests.flat_map(|(test, own)| {
        let cases = (0..own.cases.len()).map(Some);
        cases.chain(own.cases.is_empty().then_some(None)).map(move |case| (test, case))
    });
    runs.collect()
}

fn place(check: &TestCheck) -> (u32, u32) {
    (check.line, check.column)
}

fn report(bench: &TestBench) -> TestReport {
    let run = |(test, case)| bench.run(test, case, &Stop::default()).unwrap();
    let mut own = FileReport::default();
    own.path.clone_from(&bench.tests().path);
    own.runs = all(bench).into_iter().map(run).collect();
    own.unused = bench.unused();
    let mut report = TestReport::default();
    report.files.push(own);
    report
}

fn in_memory(all: &[(&str, &str)]) -> TestFiles {
    let mut files = TestFiles::in_memory(Project::new());
    for (path, text) in all {
        files.insert(*path, *text);
    }
    files
}

#[test]
fn texts_and_files_give_the_same_report() {
    let folder = Folder::new("bench", &[("heater.scape", HEATER), ("heater.test.toml", TESTS)]);
    folder.update();
    folder.write("heater.test/other.csv", "time [s]\n0\n");
    // Windows has two signs between folders, and a report can have both.
    let place = format!("{}/", folder.0.display()).replace('\\', "/");
    let without_place = |text: &str| text.replace('\\', "/").replace(&place, "");
    let light = folder.read("heater.test/warm-up.light.csv");
    let heavy =
        folder.read("heater.test/warm-up.heavy.csv").replacen("\n0.0,1.0,", "\n0.0,1.5,", 1);
    folder.write("heater.test/warm-up.heavy.csv", &heavy);
    let wanted = folder.run();
    let files = in_memory(&[
        ("heater.scape", HEATER),
        ("heater.test.toml", TESTS),
        ("heater.test/warm-up.light.csv", &light),
        ("heater.test/warm-up.heavy.csv", &heavy),
        ("heater.test/other.csv", ""),
    ]);
    let bench = TestBench::open("heater.test.toml", files).unwrap();
    let own = report(&bench);
    let wanted_text = without_place(&wanted.to_text());
    assert_eq!(without_place(&own.to_text()), wanted_text);
    assert!(wanted_text.contains("left the stored curve first at 0 s"), "{wanted_text}");
    assert!(wanted_text.contains("6 tests: 2 passed, 3 failed, 1 could not run"), "{wanted_text}");
    // Also the last bits, and what is not in the text.
    for (own, wanted) in own.runs().zip(wanted.runs()) {
        assert_eq!((&own.checks, own.status), (&wanted.checks, wanted.status));
    }
    assert_eq!(bench.stored_in(0, Some(1)), Some("heater.test/warm-up.heavy.csv".into()));
    assert_eq!(bench.stored_in(1, None), None);
}

#[test]
fn a_check_has_the_curve_that_it_is_about() {
    let files = in_memory(&[("heater.scape", HEATER), ("heater.test.toml", TESTS)]);
    let bench = TestBench::open("heater.test.toml", files.clone()).unwrap();
    let stop = Stop::default();
    let run = bench.run(0, Some(1), &stop).unwrap();
    assert_eq!(run.messages[0].code.as_deref(), Some("no-stored-curve"));
    let curve =
        |run: &TestRun, check: usize| bench.curve(0, Some(1), place(&run.checks[check]), &stop);
    let limit = curve(&run, 0).unwrap().unwrap();
    assert_eq!(
        (&limit.check, limit.axis, &*limit.unit),
        (&run.checks[0], LimitAxis::Value, "degC")
    );
    // The curve goes through the value of the report at its time.
    let (time, value) = (run.checks[0].time.unwrap(), run.checks[0].value.unwrap());
    let at = limit.times.iter().position(|own| *own == time).unwrap();
    assert!((limit.values[at] - value).abs() < 1e-9, "{} {value}", limit.values[at]);
    assert!(limit.times.len() > 200 && limit.values[0] == 20.0);
    let time = curve(&run, 1).unwrap().unwrap();
    assert_eq!((time.axis, &*time.unit, &*time.check.unit), (LimitAxis::Time, "degC", "s"));
    let (at, level) = time.point.unwrap();
    assert!((at - run.checks[1].value.unwrap()).abs() < 1e-9 && (level - 60.0).abs() < 1e-9);
    assert_eq!((time.limits, limit.limits), ((None, Some(5.0)), (None, Some(80.0))));
    assert_eq!(limit.point.unwrap().1, value);
    assert!((time.level.unwrap() - 60.0).abs() < 1e-9 && time.check.upper == Some(5.0));
    assert_eq!(curve(&run, 2).unwrap().unwrap().axis, LimitAxis::Neither);

    // The stored curves are given and not written.
    let (updated, written) = bench.update(0, Some(1), &stop).unwrap();
    let (path, text) = written.unwrap();
    assert_eq!(path, std::path::Path::new("heater.test/warm-up.heavy.csv"));
    assert!(updated.checks[3].updated && !path.exists());
    let mut files = files;
    files.insert(path, text.replacen("\n0.0,1.0,", "\n0.0,1.5,", 1));
    let bench = TestBench::open("heater.test.toml", files).unwrap();
    let run = bench.run(0, Some(1), &stop).unwrap();
    let check = run.checks.iter().find(|own| own.first.is_some()).unwrap();
    let own = bench.curve(0, Some(1), place(check), &stop).unwrap().unwrap();
    let stored = own.stored.unwrap();
    assert_eq!(
        (&own.check, stored.values[0], stored.near, stored.near_time),
        (check, 1.5, 0.01, 1e-3)
    );
    assert_eq!(stored.times, own.times);
}

#[test]
fn what_has_no_curve_says_so() {
    let files = in_memory(&[("heater.scape", HEATER), ("heater.test.toml", TESTS)]);
    let bench = TestBench::open("heater.test.toml", files).unwrap();
    let stop = Stop::default();
    let run = bench.run(4, None, &stop).unwrap();
    assert_eq!(run.status, TestStatus::Failed);
    let error = bench.curve(4, None, place(&run.checks[0]), &stop).unwrap_err();
    assert!(error.message().contains("`tau` does not change"), "{error}");
    let run = bench.run(3, None, &stop).unwrap();
    let error = bench.curve(3, None, place(&run.checks[0]), &stop).unwrap_err();
    assert!(error.message().contains("no curve for line 20"), "{error}");
    let stop = Stop::default();
    stop.stop();
    assert_eq!(bench.run(0, Some(0), &stop), None);
    assert_eq!(bench.curve(4, None, place(&run.checks[0]), &stop).unwrap(), None);
}

#[test]
fn texts_that_nobody_saved_count_more_than_files() {
    let tests = "[[test]]\nname = 'a'\nlimits = ['max(T) <= 80 degC']\n";
    let folder = Folder::new("covered", &[("heater.scape", HEATER), ("heater.test.toml", tests)]);
    let path = |name: &str| folder.0.join(name);
    let run = |files: TestFiles, name: &str| {
        TestBench::open(path(name), files).unwrap().run(0, None, &Stop::default()).unwrap()
    };
    assert_eq!(run(TestFiles::on_disk(), "heater.test.toml").status, TestStatus::Passed);
    let mut files = TestFiles::on_disk();
    files.insert(path("heater.scape"), HEATER.replace("{80, 'K'}", "{90, 'K'}"));
    // One that is not on the disk at all.
    files.insert(path("cooler.scape"), HEATER.replace("heater", "cooler").replace("80", "8"));
    files.insert(path("cooler.test.toml"), tests);
    let own = run(files.clone(), "heater.test.toml");
    assert_eq!((own.status, own.checks[0].value.unwrap() > 76.0), (TestStatus::Passed, true));
    assert_eq!(run(files.clone(), "cooler.test.toml").status, TestStatus::Passed);
    files.insert(path("heater.test.toml"), tests.replace("80", "70"));
    let own = run(files, "heater.test.toml");
    assert_eq!(own.status, TestStatus::Failed, "{own:?}");
    assert!(folder.read("heater.scape").contains("{80, 'K'}"));
}

#[test]
fn unsaved_texts_count_whatever_the_way_to_the_models() {
    let limit = "[[test]]\nname = 'a'\nlimits = ['max(T) <= 60 degC']\n";
    let up = format!("models = '../models'\n{limit}");
    let library = format!("component = 'heater'\nlibrary = ['../models/heater.scape']\n{limit}");
    let folder = Folder::new(
        "ways",
        &[
            ("models/heater.scape", HEATER),
            ("tests/heater.test.toml", &up),
            ("tests/other.test.toml", &library),
            ("tests/cooler.test.toml", &up),
        ],
    );
    let run = |files: &TestFiles, name: &str| {
        let bench = TestBench::open(folder.0.join(name), files.clone()).unwrap();
        bench.run(0, None, &Stop::default()).unwrap()
    };
    for name in ["tests/heater.test.toml", "tests/other.test.toml"] {
        assert_eq!(run(&TestFiles::on_disk(), name).status, TestStatus::Failed);
    }
    let mut files = TestFiles::on_disk();
    files.insert(folder.0.join("models/heater.scape"), HEATER.replace("80, 'K'", "8, 'K'"));
    // This one is in no file yet.
    let cooler = HEATER.replace("heater", "cooler").replace("80, 'K'", "8, 'K'");
    files.insert(folder.0.join("models/cooler.scape"), cooler);
    for name in ["tests/heater.test.toml", "tests/other.test.toml", "tests/cooler.test.toml"] {
        let own = run(&files, name);
        assert_eq!(own.status, TestStatus::Passed, "{own:?}");
    }
}

#[test]
fn names_begin_where_the_file_says_so() {
    let part = "component pair\n components\n  a = parts.heater;\n end\nend\n";
    let mut files = in_memory(&[
        ("src/parts/heater.scape", HEATER),
        ("src/pair.scape", part),
        ("src/pair.test.toml", "[[test]]\nname = 'a'\nlimits = ['max(a.T) <= 80 degC']\n"),
        (
            "src/parts/heater.test.toml",
            "models = '..'\n[[test]]\nname = 'a'\nlimits = ['max(T) <= 80 degC']\n",
        ),
        ("src/x.test.toml", "models = 'none'\n[[test]]\nname = 'a'\nlimits = ['T <= 80 degC']\n"),
        ("src/y.test.toml", "verilog = 'a.va'\n[[test]]\nname = 'a'\nlimits = ['T <= 80 degC']\n"),
    ]);
    let run = |files: &TestFiles, name: &str| {
        TestBench::open(name, files.clone()).unwrap().run(0, None, &Stop::default()).unwrap()
    };
    for name in ["src/pair.test.toml", "src/parts/heater.test.toml"] {
        let own = run(&files, name);
        assert_eq!(own.status, TestStatus::Passed, "{own:?}");
    }
    let code = |own: &TestRun| own.messages[0].code.as_deref().map(ToOwned::to_owned);
    let own = run(&files, "src/x.test.toml");
    assert_eq!((own.status, code(&own).unwrap()), (TestStatus::Broken, "unreadable".to_owned()));
    let own = run(&files, "src/y.test.toml");
    assert_eq!(code(&own).as_deref(), Some("not-in-this-build"));
    // Messages about a model have its whole path.
    files.insert("src/parts/heater.scape", HEATER.replace("on + load", "on + lod"));
    let own = run(&files, "src/parts/heater.test.toml");
    assert!(own.messages[0].to_string().contains("src/parts/heater.scape:"), "{own:?}");
    let bench = TestBench::open("src/pair.test.toml", files).unwrap();
    assert!(bench.names(0).is_err());
}

#[test]
fn names_of_a_model_are_known() {
    let files = in_memory(&[("heater.scape", HEATER), ("heater.test.toml", TESTS)]);
    let bench = TestBench::open("heater.test.toml", files).unwrap();
    let names = bench.names(0).unwrap();
    let names: Vec<(&str, &str)> = names.iter().map(|own| (&*own.name, &*own.unit)).collect();
    for own in [("T", "degC"), ("load", "1"), ("tau", "s")] {
        assert!(names.contains(&own), "{names:?}");
    }
}

#[test]
fn a_check_finds_the_same_mistakes_without_a_run() {
    let text = format!(
        "{TESTS}[[test]]\nname = 'a value'\ncases = ['a: load = 1', 'b: lod = 1']\nlimits = ['T >= 0 K']\n"
    );
    let files = in_memory(&[("heater.scape", HEATER), ("heater.test.toml", &text)]);
    let bench = TestBench::open("heater.test.toml", files.clone()).unwrap();
    let mut count = 0;
    for (test, case) in all(&bench) {
        let run = bench.run(test, case, &Stop::default()).unwrap();
        let found = bench.check(test, case);
        // Stored curves are missing, which only a run sees, and errors can be wanted.
        let is_mistake = run.checks.is_empty();
        assert_eq!(found, if is_mistake { run.messages } else { Vec::new() }, "{test} {case:?}");
        count += usize::from(is_mistake);
    }
    assert_eq!(count, 2);
    let files = in_memory(&[("heater.test.toml", TESTS)]);
    let bench = TestBench::open("heater.test.toml", files).unwrap();
    assert_eq!(bench.check(0, Some(0))[0].code.as_deref(), Some("unknown-name"));
}
