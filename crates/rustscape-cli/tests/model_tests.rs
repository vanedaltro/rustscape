//! `rustscape test`.

mod common;

use common::{Directory, check_page, repository};
use serde_json::Value;

/// `y` is twice the time.
const RAMP: &str = "component ramp
  parameters
    rate = {2, 'V/s'};
  end
  variables
    y = {value = {0, 'V'}, priority = priority.high};
  end
  equations
    der(y) == rate;
  end
end
";

const GOOD: &str = "stop = '1 s'\n[[test]]\nname = 'good'\nlimits = ['max(y) <= 3 V']\n";
const BAD: &str = "[[test]]\nname = 'bad'\nlimits = [\n  'max(y) <= 1 V',\n]\n";
const TYPO: &str = "[[test]]\nname = 'typo'\nlimits = ['max(z) <= 1 V']\n";

fn ramp(tests: &[&str]) -> Directory {
    Directory::with(&[("ramp.scape", RAMP), ("ramp.test.toml", &tests.concat())])
}

#[test]
fn the_exit_code_tells_a_failed_test_from_one_that_could_not_run() {
    for (tests, code, last) in [
        (vec![GOOD], 0, "1 test: 1 passed, 0 failed"),
        (vec![GOOD, BAD], 1, "2 tests: 1 passed, 1 failed"),
        (vec![GOOD, TYPO], 3, "2 tests: 1 passed, 0 failed, 1 could not run"),
        (vec![GOOD, BAD, TYPO], 1, "3 tests: 1 passed, 1 failed, 1 could not run"),
        (vec!["x = 1"], 3, "1 test: 0 passed, 0 failed, 1 could not run"),
    ] {
        let done = ramp(&tests).run(&["test"]).with(code);
        assert_eq!(done.output.lines().next_back(), Some(last), "{done:?}");
        assert_eq!(done.errors, "");
    }
    // One mistake keeps nothing else from running, also in another file.
    let here = ramp(&[GOOD]);
    here.write("a.test.toml", "nonsense");
    assert!(here.run(&["test"]).with(3).output.contains("ok    ramp.test.toml:3: good"));

    let empty = Directory::with(&[("ramp.scape", RAMP)]);
    let done = empty.run(&["test"]).with(2);
    assert!(done.errors.contains("there are no tests in `.`"), "{done:?}");
    let here = ramp(&[GOOD]);
    for wrong in [
        &["test", "none"][..],
        &["test", "ramp.scape"],
        &["test", "--name", "none"],
        &["test", "--format", "xml"],
        &["test", "--threads", "0"],
        &["test", "--github", "--format", "json"],
        &["test", "--list", "--update"],
        &["test", "--junit", "no/such/folder.xml"],
    ] {
        let done = here.run(wrong).with(2);
        assert!(done.output.is_empty() && !done.errors.is_empty(), "{wrong:?} {done:?}");
    }
}

#[test]
fn a_failure_says_what_was_wanted_what_came_and_when() {
    let done = ramp(&[GOOD, BAD, TYPO]).run(&["test"]).with(1);
    let wanted = "\
ok    ramp.test.toml:3: good
FAIL  ramp.test.toml:6: bad
      line 8: max(y) <= 1 V
        wanted at most 1 V, but got 2 V at 1 s
ERROR ramp.test.toml:11: typo
      error[unknown-name]: there is no parameter, input or variable `z`
        ramp.test.toml:12:11: here
          | limits = ['max(z) <= 1 V']
          |           ^
        help: similar names: `y`

3 tests: 1 passed, 1 failed, 1 could not run
";
    assert_eq!(done.output, wanted);
}

#[test]
fn tests_are_chosen_by_name() {
    let here = ramp(&[GOOD, BAD, TYPO]);
    let done = here.run(&["test", "--list"]).with(0);
    let all = "ramp.test.toml: good\nramp.test.toml: bad\nramp.test.toml: typo\n";
    assert_eq!(done.output, all);
    assert!(here.run(&["test", "--name", "goo"]).with(0).output.ends_with("1 passed, 0 failed\n"));
    let done = here.run(&["test", "ramp.test.toml", "--name", "good", "--name", "typo"]).with(3);
    assert!(done.output.contains("2 tests:"), "{done:?}");
}

#[test]
fn curves_are_stored_only_on_request() {
    let curve = "[[test]]\nname = 'c'\nstop = '1 s'\ncurves = ['y within 1 mV']\n";
    let here = ramp(&[curve]);
    let done = here.run(&["test"]).with(3);
    assert!(done.output.contains("`rustscape test --update` stores"), "{done:?}");
    assert!(!here.0.join("ramp.test").exists());
    here.run(&["test", "--update"]).with(0);
    let stored = here.read("ramp.test/c.csv");
    here.run(&["test"]).with(0);

    here.write("ramp.scape", RAMP.replace("{2, 'V/s'}", "{2.01, 'V/s'}"));
    let done = here.run(&["test"]).with(1);
    let wanted = "left the stored curve first at 0.105 s: wanted 0.21 V, but got 0.21105 V; the \
                  largest difference is 0.01 V at 1 s";
    assert!(done.output.contains(wanted), "{done:?}");
    assert_eq!(here.read("ramp.test/c.csv"), stored);
    here.run(&["test", "--update"]).with(0);
    assert_ne!(here.read("ramp.test/c.csv"), stored);
    here.run(&["test"]).with(0);
}

#[test]
fn services_get_their_reports() {
    let here = ramp(&[GOOD, BAD, "[[test]]\nname = '::error::x'\nlimits = ['y <= 1 V']\n"]);
    let mut command = here.command();
    command.env("GITHUB_WORKSPACE", here.0.parent().unwrap());
    let done = command.args(["test", "--github", "--junit", "results.xml"]).output().unwrap();
    let done = common::Done::from(done).with(1);
    let folder = here.0.file_name().unwrap().to_str().unwrap();
    let lines: Vec<&str> = done.output.lines().collect();
    let token = lines[0].strip_prefix("::stop-commands::").unwrap();
    assert!(token.len() == 32 && done.output.matches(token).count() == 2);
    let end = lines.iter().position(|line| *line == format!("::{token}::")).unwrap();
    let place =
        "line=8,col=3,title=Failed%3A bad::max(y) <= 1 V%0Awanted at most 1 V, but got 2 V at 1 s";
    assert_eq!(lines[end + 1], format!("::error file={folder}/ramp.test.toml,{place}"));
    assert_eq!(lines.len(), end + 3);
    let results = here.read("results.xml");
    assert!(results.contains("<testsuites tests=\"3\" failures=\"2\" errors=\"0\""), "{results}");
}

#[test]
fn the_report_is_the_same_for_every_number_of_threads_and_in_all_languages() {
    let scenario = repository().join("bindings/scenario/tests");
    let run = |threads: &str| {
        let mut command = Directory::new().command();
        command.current_dir(&scenario);
        let done = command.args(["test", "--format", "json", "--threads", threads]);
        common::Done::from(done.output().unwrap()).with(1).output
    };
    let one = run("1");
    assert_eq!(one, run("7"));
    // Other languages compare the numbers; the rest is the same on every computer.
    let wanted = std::fs::read_to_string(scenario.join("report.json")).unwrap();
    let read = |text: &str| -> Value { serde_json::from_str(text).unwrap() };
    let (own, wanted) = (read(&one), read(&wanted));
    for name in ["status", "passed", "failed", "broken", "stopped", "version"] {
        assert_eq!(own[name], wanted[name], "{name}");
    }
}

/// The models of the guides do what these say.
#[test]
fn the_examples_of_the_documentation_pass() {
    let done = Directory::new().run(&["test", repository().join("docs").to_str().unwrap()]);
    let done = done.with(0);
    assert!(!done.output.contains("note:"), "{done:?}");
}

#[test]
fn the_guide_shows_what_the_commands_print() {
    let page = std::fs::read_to_string(repository().join("docs/model-tests.md")).unwrap();
    let model = page.replace("\r\n", "\n");
    let model = model.split("```scape\n").nth(1).unwrap().split("```").next().unwrap();
    let old = model.replace("{40, 'W/(m^2*K)'}", "{25, 'W/(m^2*K)'}");
    assert_ne!(old, model);
    let here = Directory::with(&[("old/motor.scape", &old)]);
    check_page("model-tests.md", 3, &here, &here.0);
}
