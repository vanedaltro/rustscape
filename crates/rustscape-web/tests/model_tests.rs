//! Tests that stand beside models, asked as the model editor does.
#![cfg(feature = "tests")]

use std::collections::BTreeMap;
use std::path::PathBuf;

use rustscape::session::{TestOptions, TestReport, run_tests};
use rustscape_web::Engine;
use serde_json::{Value, json};

const HEATER: &str = "component heater
  parameters
    load = 1;
    tau = {10, 's'};
  end
  variables
    T = {value = {20, 'degC'}, priority = priority.high};
    late = 0;
  end
  equations
    tau*der(T) == {load*80, 'K'} - (T - {20, 'degC'});
    late == if time < {5, 's'}, 1 else 0 end;
  end
end
";

const TESTS: &str = "stop = '30 s'\n[[test]]\nname = 'warm-up'\n\
     cases = ['light: load = 0.5', 'heavy: load = 1, tau = 8 s']\n\
     limits = [\n  'max(T) <= 80 degC',\n  'reaches(T, 60 degC) <= 6 s in heavy',\n]\n\
     curves = ['T within 0.1 K']\n\
     [[test]]\nname = 'names'\nlimits = ['max(t) <= 80 degC']\n\
     [[test]]\nname = 'wants an error'\nset = ['moment = 1 V']\nerror = 'unknown-name'\n\
     [[test]]\nname = 'wants another one'\nerror = 'singular'\n";

type Files = BTreeMap<String, String>;

fn files(all: &[(&str, &str)]) -> Files {
    all.iter().map(|(path, text)| ((*path).to_owned(), (*text).to_owned())).collect()
}

/// A folder with the files, which goes with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &Files) -> Self {
        let own = std::env::temp_dir().join(format!("rustscape-web-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&own);
        for (path, text) in files {
            let path = own.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self(own)
    }

    fn run(&self, update: bool) -> TestReport {
        run_tests(&[&self.0], &TestOptions { update, ..TestOptions::default() }).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ask(engine: &mut Engine, action: &Value) -> Value {
    let request = json!({"do": "tests", "action": action});
    serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap()
}

/// All answers of the runs, in the order of the report.
fn all(engine: &mut Engine, files: &Files) -> (Value, Vec<Value>) {
    let opened = ask(engine, &json!({"act": "open", "files": files}));
    assert_eq!(opened["ok"], true, "{opened}");
    let mut runs = Vec::new();
    for file in opened["files"].as_array().unwrap() {
        for (test, own) in file["tests"].as_array().unwrap().iter().enumerate() {
            let cases = own["cases"].as_array().unwrap().len();
            let cases: Vec<_> =
                if cases == 0 { vec![None] } else { (0..cases).map(Some).collect() };
            for case in cases {
                let action =
                    json!({"act": "run", "path": file["path"], "test": test, "case": case});
                runs.push(ask(engine, &action));
            }
        }
    }
    (opened, runs)
}

/// The engine gives what the command line gives, up to the last bit.
fn same(name: &str, files: &Files) -> (TestReport, Value, Vec<Value>) {
    let folder = Folder::new(name, files);
    let report = folder.run(false);
    let mut engine = Engine::new();
    let (opened, runs) = all(&mut engine, files);
    // Windows has two signs between folders, and a report can have both.
    let place = format!("{}/", folder.0.display()).replace('\\', "/");
    let wanted: Vec<_> = report.runs().collect();
    assert_eq!(runs.len(), wanted.len());
    let mut texts = String::new();
    for (own, wanted) in runs.iter().zip(&wanted) {
        assert_eq!(own["status"], wanted.status.name(), "{own}");
        let checks = own["checks"].as_array().unwrap();
        assert_eq!(checks.len(), wanted.checks.len(), "{own}");
        for (own, wanted) in checks.iter().zip(&wanted.checks) {
            assert_eq!(own["message"], wanted.message);
            assert_eq!(own["value"].as_f64().map(f64::to_bits), wanted.value.map(f64::to_bits));
            assert_eq!(own["time"].as_f64().map(f64::to_bits), wanted.time.map(f64::to_bits));
        }
        texts += own["text"].as_str().unwrap();
    }
    let notes: String = opened["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|own| own["text"].as_str().unwrap())
        .collect();
    // The texts of all answers have the lines of the report, except for the last one.
    let texts = texts.replace('\\', "/");
    let notes = notes.replace('\\', "/");
    let report_text = report.to_text().replace('\\', "/").replace(&place, "");
    let (lines, _) = report_text.trim_end().rsplit_once("\n\n").unwrap();
    let mut wanted: Vec<_> = lines.lines().collect();
    let mut own: Vec<_> = texts.lines().chain(notes.lines()).collect();
    wanted.sort_unstable();
    own.sort_unstable();
    assert_eq!(own, wanted);
    (report, opened, runs)
}

/// The project with its stored curves.
fn updated(name: &str, mut all: Files) -> Files {
    let folder = Folder::new(name, &all);
    folder.run(true);
    for path in ["heater.test/warm-up.light.csv", "heater.test/warm-up.heavy.csv"] {
        all.insert(path.to_owned(), std::fs::read_to_string(folder.0.join(path)).unwrap());
    }
    all
}

#[test]
fn the_engine_gives_what_the_command_line_gives() {
    let mut own =
        updated("stored", files(&[("heater.scape", HEATER), ("heater.test.toml", TESTS)]));
    // Other steps keep the curve in its band, and another model does not.
    own.insert(
        "heater.test.toml".to_owned(),
        TESTS.replacen("stop = '30 s'\n", "stop = '30 s'\nrtol = 1e-4\n", 1),
    );
    let (report, opened, runs) = same("steps", &own);
    assert_eq!(runs[0]["status"], "passed", "{}", runs[0]);
    assert_eq!(opened["files"][0]["tests"][0]["cases"][1]["name"], "heavy");
    let stored = &opened["files"][0]["tests"][0]["cases"][1]["stored"];
    assert_eq!(stored, "heater.test/warm-up.heavy.csv");
    let names = runs[2]["messages"][0].to_string();
    assert!(names.contains("similar names: `T`") && names.contains("\"line\":13"), "{names}");
    assert_eq!(report.runs().filter(|own| own.status.is_good()).count(), 2);

    own.insert("heater.scape".to_owned(), HEATER.replace("load*80", "load*81"));
    let (_, _, runs) = same("left", &own);
    assert_eq!(runs[0]["status"], "failed", "{}", runs[0]);
}

#[test]
fn a_curve_shows_the_failure_and_stored_ones_are_given_and_not_written() {
    let own = updated("curve", files(&[("heater.scape", HEATER), ("heater.test.toml", TESTS)]));
    let mut other = own.clone();
    other.insert("heater.scape".to_owned(), HEATER.replace("load*80", "load*81"));
    let mut engine = Engine::new();
    let (_, runs) = all(&mut engine, &other);
    let check = &runs[1]["checks"][2];
    assert_eq!((&check["kind"], &check["status"]), (&json!("curve"), &json!("failed")), "{check}");
    let run = json!({"path": "heater.test.toml", "test": 0, "case": 1});
    let asked = |act: &str| {
        let mut own = run.clone();
        own["act"] = act.into();
        own["place"] = json!([check["line"], check["column"]]);
        own
    };
    let curve = ask(&mut engine, &asked("curve"));
    assert_eq!(curve["ok"], true, "{curve}");
    assert_eq!(curve["point"], Value::Null);
    assert!(curve["stored"]["values"].as_array().unwrap().len() > 10);
    assert!(curve["largest"][0].as_f64().unwrap() > 1.0 && curve["near"][0] == 0.1, "{curve}");
    let updated = ask(&mut engine, &asked("update"));
    assert_eq!(updated["path"], "heater.test/warm-up.heavy.csv");
    other.insert(
        "heater.test/warm-up.heavy.csv".to_owned(),
        updated["content"].as_str().unwrap().into(),
    );
    let (_, runs) = all(&mut engine, &other);
    assert_eq!(runs[1]["checks"][2]["status"], "passed", "{}", runs[1]);
    let again = ask(&mut engine, &asked("update"));
    assert_eq!((&again["ok"], &again["path"]), (&json!(true), &Value::Null), "{again}");
}

#[test]
fn mistakes_have_answers_and_the_engine_goes_on() {
    let mut engine = Engine::new();
    let run = json!({"act": "run", "path": "heater.test.toml", "test": 0});
    let early = ask(&mut engine, &run);
    assert_eq!(early["messages"][0]["code"], "invalid-request", "{early}");
    let own = files(&[
        ("heater.scape", HEATER),
        ("bad.test.toml", "stop = = 1\n"),
        ("odd.test.toml", "[[test]]\nname = 'a'\nlimts = ['max(T) <= 1 K']\n"),
        (
            "lost.test.toml",
            "stop = '1 s'\n[[test]]\nname = 'no model'\nlimits = ['max(T) <= 1 K']\n",
        ),
    ]);
    let (_, opened, runs) = same("damaged", &own);
    let list = opened["files"].as_array().unwrap();
    assert_eq!(list[0]["messages"][0]["code"], "invalid-toml", "{opened}");
    assert_eq!(list[0]["messages"][0]["places"][0]["line"], 1, "{opened}");
    assert!(list[2]["messages"][0]["places"][0]["line"] == 3, "{opened}");
    assert_eq!(runs[0]["status"], "broken", "{}", runs[0]);
    all(&mut engine, &own);
    for (path, test, case) in
        [("no.test.toml", 0, None), ("lost.test.toml", 7, None), ("lost.test.toml", 0, Some(0))]
    {
        let own =
            ask(&mut engine, &json!({"act": "run", "path": path, "test": test, "case": case}));
        assert_eq!(own["ok"], false, "{own}");
    }
    assert_eq!(ask(&mut engine, &json!({"act": "drop"}))["ok"], true);
    assert_eq!(ask(&mut engine, &run)["ok"], false);
}

/// Models with water need a build that has it, and packages are there without a file.
#[cfg(feature = "water")]
#[test]
fn water_has_tests_too() {
    let buoy = include_str!("../../../docs/examples/mechanisms/buoy.scape");
    let test = "stop = '2 s'\n[[test]]\nname = 'floats'\nlimits = ['max(wake.power) <= 1 kW']\n";
    let (_, _, runs) = same("water", &files(&[("buoy.scape", buoy), ("buoy.test.toml", test)]));
    assert_ne!(runs[0]["status"], "broken", "{}", runs[0]);
}

#[test]
fn the_first_test_of_a_model_passes() {
    let mut engine = Engine::new();
    let first = |engine: &mut Engine, text: &str, names: &[&str]| {
        let action = json!({"act": "first", "files": {"heater.scape": text},
            "component": "heater", "stop": "3 s", "names": names});
        ask(engine, &action)
    };
    for names in [&["T"][..], &[]] {
        let own = first(&mut engine, HEATER, names);
        let text = own["text"].as_str().unwrap_or_else(|| panic!("{own}"));
        assert!(names.is_empty() || text.contains("  \"max(T) <= 45 degC\",\n"), "{text}");
        let all = files(&[("heater.scape", HEATER), ("heater.test.toml", text)]);
        let (_, _, runs) = same("first", &all);
        assert_eq!(runs[0]["status"], "passed", "{text}{}", runs[0]);
    }
    let own = first(&mut engine, &HEATER.replace("late = 0", "late = 1 +"), &[]);
    assert_eq!(own["ok"], false, "{own}");
    assert!(own["messages"][0]["places"][0]["line"].is_u64(), "{own}");
}

#[test]
fn many_tests_run_one_after_the_other() {
    let mut tests = "stop = '30 s'\n".to_owned();
    for own in 0..200 {
        let limits = "limits = ['max(T) <= 30 degC']";
        let name = format!("name = 'number {own}'\nset = ['load = 0.{own:03}']");
        tests = [&*tests, "[[test]]\n", &name, "\n", limits, "\n"].concat();
    }

    let own = files(&[("heater.scape", HEATER), ("heater.test.toml", &tests)]);
    let (report, _, _) = same("many", &own);
    let failed = report.runs().filter(|own| !own.status.is_good()).count();
    assert!((1..200).contains(&failed), "{failed}");
}

#[test]
fn another_thread_ends_a_test() {
    let endless = "component endless\n variables\n x = {value = 1, priority = priority.high};\n \
        y = {value = 0, priority = priority.high};\n end\n equations\n der(x) == {1e4, '1/s'}*y;\n \
        der(y) == -{1e4, '1/s'}*x;\n end\nend\n";
    let own = files(&[
        ("endless.scape", endless),
        (
            "endless.test.toml",
            "stop = '1e6 s'\n[[test]]\nname = 'long'\nlimits = ['max(x) <= 2']\n",
        ),
    ]);
    let mut engine = Engine::new();
    let end = engine.end_of_tests();
    let (heard, begun) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        begun.recv().unwrap();
        end();
    });
    ask(&mut engine, &json!({"act": "open", "files": own}));
    heard.send(()).unwrap();
    let ended = ask(&mut engine, &json!({"act": "run", "path": "endless.test.toml", "test": 0}));
    assert_eq!(
        (&ended["ok"], &ended["messages"][0]["text"]),
        (&json!(false), &json!("the test was stopped"))
    );
    thread.join().unwrap();
}

#[test]
fn the_first_test_is_about_a_variable_and_not_a_parameter() {
    // In the order of names, both parameters come before the variable.
    let model = HEATER
        .replace("    late = 0;\n", "")
        .replace("    late == if time < {5, 's'}, 1 else 0 end;\n", "");
    let model = model
        .replace("T =", "warmth =")
        .replace("der(T)", "der(warmth)")
        .replace("(T -", "(warmth -");
    let mut engine = Engine::new();
    let action = json!({"act": "first", "files": {"heater.scape": model},
        "component": "heater", "stop": "3 s", "names": []});
    let own = ask(&mut engine, &action);
    let text = own["text"].as_str().unwrap_or_else(|| panic!("{own}"));
    assert!(text.contains("max(warmth)") && !text.contains("tau"), "{text}");
}

#[test]
fn damaged_and_missing_things_are_said_as_the_command_says_them() {
    let test = |head: &str| {
        format!(
            "{head}component = 'heater'\n[[test]]\nname = 'a'\ncurves = ['T within 1 K', 'late within 1']\n"
        )
    };
    let own = files(&[
        ("heater.scape", HEATER),
        ("a.test.toml", &test("")),
        ("a.test/a.csv", "time [s],T [K]\n0,x\n"),
        ("b.test.toml", &test("")),
        ("b.test/a.csv", "time [s],T [K]\r\n0,293\r\n10,350\r\n"),
        ("c.test.toml", &test("")),
        ("c.test/a.csv", ""),
        ("d.test.toml", &test("")),
        ("d.test/a.csv", "time [s],T [m],late [1]\n0,1,1\n"),
        ("e.test.toml", &test("stop = '1 ms'\n")),
        ("e.test/unused.csv", "time [s]\n0\n"),
        ("f/g.test.toml", &test("models = '..'\n")),
        ("f/h.test.toml", &test("")),
        ("f-g.test.toml", &test("rtol = -1\n")),
        ("f/B.test.toml", &test("models = '..'\nmethod = 'none'\n")),
    ]);
    let (report, opened, _) = same("missing", &own);
    println!("{}", report.to_text());
    let paths = |file: &Value| file["path"].as_str().unwrap().to_owned();
    let own: Vec<_> = opened["files"].as_array().unwrap().iter().map(paths).collect();
    let wanted: Vec<_> = report.files.iter().map(|own| own.path.display().to_string()).collect();
    assert!(
        own.iter().zip(&wanted).all(|(own, wanted)| wanted.ends_with(&format!("/{own}"))),
        "{own:?} {wanted:?}"
    );
}

#[test]
fn libraries_in_the_project_count_as_for_the_command() {
    let pair = "component pair\n components\n  a = heater;\n end\nend\n";
    let test = "library = ['parts', 'parts/heater.scape']\n[[test]]\nname = 'a'\nlimits = ['max(a.T) <= 70 degC']\n";
    let own = files(&[
        ("parts/heater.scape", HEATER),
        ("top/pair.scape", pair),
        ("top/pair.test.toml", &test.replace("'parts", "'../parts")),
        ("pair.scape", pair),
        ("pair.test.toml", test),
    ]);
    let (report, _, _) = same("library", &own);
    assert!(report.to_text().contains("2 tests: 0 passed, 2 failed"), "{}", report.to_text());
}
