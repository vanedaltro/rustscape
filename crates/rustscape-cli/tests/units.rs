//! Simulation units on the command line, and in processes of their own.
#![cfg(unix)]

mod common;
#[path = "../../rustscape-fmi/tests/unit/mod.rs"]
#[allow(dead_code)]
mod unit;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{Directory, Done};
use unit::Kind;

const LINE: &str = "component line
  components
    first = part(p = 0.25);
    second = part;
  end
  inputs
    w = 1.5;
  end
  connections
    connect(w, first.u);
    connect(first.y, second.u);
  end
end
";

/// A unit with the name `part`, in a directory of its own.
fn part(kind: Kind) -> Directory {
    let here = Directory::new();
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustscape-fmi/tests/unit/library.rs");
    let place = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let file = unit::archive(place, &source, &unit::description(kind));
    std::fs::copy(&file.0, here.0.join("part.fmu")).unwrap();
    here
}

/// The processes that match and are not zombies.
fn processes(matches: &dyn Fn(&str) -> bool) -> Vec<String> {
    let list = Command::new("ps").args(["-A", "-o", "pid=,stat=,command="]).output().unwrap();
    let list = String::from_utf8_lossy(&list.stdout).into_owned();
    let alive = |line: &&str| !line.split_whitespace().nth(1).unwrap_or("").starts_with('Z');
    list.lines().filter(alive).filter(|line| matches(line)).map(str::to_owned).collect()
}

/// Waits until no process is left that matches.
#[track_caller]
fn gone(matches: &dyn Fn(&str) -> bool, within: Duration) {
    let end = Instant::now() + within;
    while !processes(matches).is_empty() {
        assert!(Instant::now() < end, "{:?}", processes(matches));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Runs a unit that fails after half a second. Every program here has a name of
/// its own, so that what it leaves behind can be seen.
fn failing(token: &'static str, more: &[&str]) -> (Done, Duration) {
    let here = part(unit::unit(3, token));
    let program = format!("rustscape-{token}-{}", std::process::id());
    let own = env!("CARGO_BIN_EXE_rustscape");
    // While hard links to a program come and go, macOS now and then kills it as it
    // starts. Linux tells a program where a symbolic link leads, not its name.
    if cfg!(target_os = "macos") {
        std::os::unix::fs::symlink(own, here.0.join(&program)).unwrap();
    } else {
        std::fs::hard_link(own, here.0.join(&program)).unwrap();
    }
    let before = Instant::now();
    let mut command = Command::new(here.0.join(&program));
    command.current_dir(&here.0).args(["run", "part.fmu", "--stop", "2", "--isolate"]);
    let done = Done::from(command.args(more).output().unwrap()).with(1);
    let time = before.elapsed();
    gone(&|line| line.contains(&program), Duration::ZERO);
    assert!(done.errors.contains("error[unit-failed]"), "{done:?}");
    assert!(done.errors.contains("part.fmu"), "{done:?}");
    // What was computed before is there.
    assert!(done.last("time [s]") > 0.3, "{done:?}");
    (done, time)
}

#[test]
fn a_crash_ends_only_the_run() {
    for kind in ["me", "cs"] {
        let (done, _) = failing("crash", &["--unit-kind", kind]);
        assert!(done.errors.contains("signal: 6"), "{done:?}");
    }
}

#[test]
fn a_unit_that_never_answers_ends_the_run() {
    let (done, time) = failing("hang", &["--unit-timeout", "3 s"]);
    assert!(done.errors.contains("it gave no answer within 3 s"), "{done:?}");
    assert!(time < Duration::from_secs(30), "{time:?}");
}

#[test]
fn endless_output_ends_the_run() {
    let (done, _) = failing("print", &[]);
    assert!(done.errors.contains("it printed more than 16 MB without an answer"), "{done:?}");
    assert!(done.errors.len() < 5000);
}

#[test]
fn what_a_unit_started_does_not_stay() {
    // The crash shows at once, though the other process keeps the output open.
    let (_, time) = failing("spawn", &[]);
    assert!(time < Duration::from_secs(30), "{time:?}");
    gone(&|line| line.ends_with(" sleep 86399"), Duration::ZERO);
}

#[test]
fn nothing_stays_if_the_program_is_killed() {
    let here = part(unit::unit(3, "linger"));
    let started = |line: &str| line.ends_with(" sleep 86398");
    let mut command = here.command();
    command.args(["run", "part.fmu", "--stop", "2", "--isolate"]);
    let mut child = command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while processes(&started).is_empty() {
        assert!(Instant::now() < end, "the unit did not start its process");
        std::thread::sleep(Duration::from_millis(20));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    gone(&started, Duration::from_secs(10));
}

#[test]
fn isolation_changes_no_result() {
    for (token, version, kind) in [("ball", 2, "me"), ("follow", 3, "cs"), ("meter", 3, "me")] {
        let here = part(unit::unit(version, token));
        let base = ["run", "part.fmu", "--stop", "2", "--set", "p=0.3", "--unit-kind", kind];
        let one = here.run(&base).with(0);
        let two = here.run(&[&base[..], &["--isolate"]].concat()).with(0);
        assert!(one.output.lines().count() > 10);
        assert_eq!(one.output, two.output);
    }
}

#[test]
fn a_model_uses_units_under_the_name_of_a_component() {
    let here = part(unit::unit(3, "follow"));
    here.write("line.scape", LINE);
    std::fs::rename(here.0.join("part.fmu"), here.0.join("other name.fmu")).unwrap();
    let model = ["line.scape", "--unit", "part=other name.fmu"];
    here.run(&[&["check"], &model[..]].concat()).with(0);
    // The first is at rest. Its output is 2 w, and that of the second 4 w.
    let more = ["--stop", "1", "--isolate", "--unit-kind", "cs"];
    let done = here.run(&[&["run"], &model[..], &more].concat()).with(0);
    assert!((done.last("second.y [1]") - 6.0).abs() < 1e-12, "{done:?}");
    // Without the unit there is no such component.
    let done = here.run(&["check", "line.scape"]).with(1);
    assert!(done.output.contains("nothing is called `part` here"), "{done:?}");
}

#[test]
fn a_unit_can_be_looked_at() {
    let here = part(Kind { can_save: false, ..unit::unit(2, "crash") });
    let shown = here.run(&["unit", "part.fmu"]).with(0).output;
    for text in ["component part\n", "FMI 2.0, Model Exchange", "cannot save its state", "inputs:"]
    {
        assert!(shown.contains(text), "{shown}");
    }
    let shown = here.run(&["unit", "part.fmu", "--unit-kind", "cs"]).with(0).output;
    assert!(shown.contains("FMI 2.0, Co-Simulation"), "{shown}");
    assert!(shown.contains("every 0.125 s"), "{shown}");
    let shown = here.run(&["unit", "part.fmu", "--source"]).with(0).output;
    assert!(shown.starts_with("component part\n"), "{shown}");
}

#[test]
fn wrong_arguments_are_refused() {
    let here = part(unit::unit(3, "follow"));
    here.write("text.fmu", "no archive");
    let run = ["run", "part.fmu", "--stop", "1"];
    for (more, text) in [
        (&["--unit-kind", "both"][..], "`me` or `cs`"),
        (&["--unit-timeout", "1"], "only with `--isolate`"),
        (&["--isolate", "--unit-timeout", "0"], "needs a positive time"),
        (&["--unit", "a b=part.fmu"], "a b"),
        (&["--unit", "absent.fmu"], "absent.fmu"),
        (&["--unit", "text.fmu"], "text.fmu"),
        (&["--unit-kind", "cs", "--unit-step", "0"], "step"),
    ] {
        let done = here.run(&[&run[..], more].concat());
        assert!(matches!(done.code, Some(1 | 2)), "{done:?}");
        assert!(done.errors.contains(text), "{text}: {done:?}");
    }
    here.run(&["unit"]).with(2);
    here.run(&["unit", "text.fmu"]).with(1);
    here.run(&["unit", "absent.fmu"]).with(2);
}

/// A change waits for the end of the step, since a unit may be unable to go back
/// over an event at its end.
#[test]
fn inputs_change_during_a_watched_run_with_units() {
    use rustscape::session::{
        CompileOptions, Options, Project, Turn, UnitKind, UnitOptions, WatchOptions,
    };
    use rustscape::solver::Progress;

    let kinds = [UnitKind::CoSimulation, UnitKind::ModelExchange];
    let all = ["follow", "clock"].into_iter().flat_map(|own| [(own, true), (own, false)]);
    for (token, can_save) in all {
        for kind in kinds {
            let here = part(Kind { can_save, ..unit::unit(3, token) });
            let mut project = Project::from_text("line.scape", LINE);
            let options = UnitOptions { kind: Some(kind), ..UnitOptions::default() };
            project.add_unit(here.0.join("part.fmu"), Some("part"), options).unwrap();
            let model = project.model(Some("line"), &[]).unwrap();
            let model = model.compile(&CompileOptions::default()).unwrap();
            let options = Options::until(1.0);
            let mut run = model.simulate(&options).unwrap();
            let watch = run.watch(&WatchOptions::default().at_pace(0.1)).unwrap();
            for part in 0..1000_u32 {
                match part {
                    40 => watch.pause(),
                    50 => watch.resume(),
                    // Somewhere within a step, long before its end.
                    _ if part % 9 == 4 => watch.set("w", f64::from(part), None).unwrap(),
                    _ => {}
                }
                let now = 0.1 * f64::from(part);
                let turn = run.advance_while(1.0, &mut || Some(now)).unwrap();
                if turn == Turn::Done(Progress::Reached) {
                    break;
                }
            }
            assert_eq!(run.time(), 1.0);
            let changes = run.changes().to_vec();
            assert!(changes.len() > 4, "{changes:?}");
            let mut again = model.simulate(&options).unwrap();
            again.repeat(&changes).unwrap();
            again.run().unwrap();
            assert_eq!(again.changes(), changes);
            for name in ["first.y", "second.y"] {
                let values = |run: &rustscape::session::Simulation| {
                    let own = run.results().values(name, None).unwrap();
                    own.into_iter().map(f64::to_bits).collect::<Vec<_>>()
                };
                assert_eq!(values(&run), values(&again), "{name}, {token}, {can_save}, {kind:?}");
            }
        }
    }
}
