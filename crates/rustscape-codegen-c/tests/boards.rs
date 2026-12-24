//! The part of the measurements for boards that is the same for all of them. It
//! runs here with a simulated clock, so no time in these tests is one of a
//! processor. Without a C compiler, nothing is checked.
#![allow(clippy::unwrap_used)]

mod common;

#[path = "../examples/boards.rs"]
mod boards;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::compiler::{WARNINGS, execute, find};
use rustscape_codegen_c::Number;

/// Compiles the common part with a program from `boards/simulated`, and with
/// the files of a directory.
fn build(compiler: &str, place: &Path, program: &str, files: &[&str]) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../boards");
    let output = place.join(program);
    let mut command = Command::new(compiler);
    command.args(WARNINGS).args(["-O1", "-I"]).arg(root.join("common")).arg("-I").arg(place);
    command.arg(root.join("common/bench.c")).arg(root.join(format!("simulated/{program}.c")));
    command.args(files.iter().map(|file| place.join(file))).arg("-o").arg(&output).arg("-lm");
    execute(&mut command).unwrap();
    output
}

fn numbers(report: &str, name: &str) -> Vec<u64> {
    let key = format!("\"{name}\":");
    let parts = report.split(&key).skip(1);
    parts.map(|part| part.split([',', '}']).next().unwrap().parse().unwrap()).collect()
}

/// The steps take 5000, 100, 101, 102, 103, 100, 101, 102 and 103 cycles.
#[test]
fn cycles_are_counted_without_the_cost_of_counting() {
    let Some(compiler) = find() else { return };
    let place = common::directory("boards-clock");
    std::fs::write(place.join("bench_number.h"), "").unwrap();
    let program = build(&compiler, &place, "clock", &[]);
    let output = Command::new(&program).output().unwrap();
    let report = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(0), "{report}");
    assert_eq!(report.lines().count(), 1);
    assert_eq!(numbers(&report, "removed_cycles"), [7]);
    assert_eq!(numbers(&report, "first_cycles"), [5000; 3]);
    assert_eq!(numbers(&report, "smallest_cycles"), [100; 3]);
    // 5812/9 = 645.8
    assert_eq!(numbers(&report, "mean_cycles"), [646; 3]);
    assert_eq!(numbers(&report, "largest_cycles"), [5000; 3]);
    assert_eq!(numbers(&report, "stack_bytes"), [320; 3]);
    assert_eq!(numbers(&report, "flags"), [2; 3]);
    // Of the bad limits, one is too high, one is right, one is never reached.
    assert_eq!(numbers(&report, "failed_checks"), [0, 2, 0]);
    let good: Vec<bool> =
        report.split("\"good\":").skip(1).map(|part| part.starts_with("true")).collect();
    // The third case may not set its flag.
    assert_eq!(good, [true, false, false, false]);

    // A counter that stands still gives no times.
    let output = Command::new(&program).arg("stopped").output().unwrap();
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("does not run") && !report.contains("mean_cycles"), "{report}");
}

/// The cases themselves are right on this computer, with both types.
#[test]
fn cases_give_the_expected_values() {
    let Some(compiler) = find() else { return };
    for number in [Number::Double, Number::Single] {
        let place = common::directory(&format!("boards-{number:?}"));
        boards::write(&place, number).unwrap();
        let mut files: Vec<String> = std::fs::read_dir(&place)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| Path::new(name).extension().is_some_and(|ending| ending == "c"))
            .collect();
        files.sort();
        let names: Vec<&str> = files.iter().map(String::as_str).collect();
        let program = build(&compiler, &place, "models", &names);
        let report = execute(&mut Command::new(program)).unwrap();
        assert_eq!(numbers(&report, "failed_checks"), [0; 6], "{report}");
        assert!(numbers(&report, "checks").iter().all(|count| *count >= 10), "{report}");
        assert!(report.trim_end().ends_with("\"good\":true}"), "{report}");
    }
}
