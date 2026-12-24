//! Generated code compiles for processors of boards. These tests need a `clang`
//! that knows them and do nothing without one. Nothing is run here.
#![allow(clippy::unwrap_used)]

mod common;

#[path = "../examples/boards.rs"]
mod boards;

use std::path::Path;
use std::process::Command;

use common::compiler::{WARNINGS, both, execute, find, store};
use common::models::{self, HIT, MIXED};
use rustscape_codegen_c::{Number, generate};
use rustscape_realtime::{Initial, Settings, prepare};

const CORTEX_M7: [&str; 4] =
    ["--target=thumbv7em-none-eabihf", "-mcpu=cortex-m7", "-ffreestanding", "-O2"];

/// Compiles for a Cortex-M7 with the given floating-point unit and returns the
/// names of functions that calculate with doubles in software. All names of an
/// object file are in it as plain text.
fn compile(compiler: &str, name: &str, text: &str, number: Number, unit: &str) -> Vec<String> {
    let plan = prepare(&common::model(text), &Settings::new(1e-3), &Initial::default()).unwrap();
    let headers = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/freestanding");
    let place = common::directory(&format!("cortex-{name}-{number:?}-{unit}"));
    let mut found = Vec::new();
    for options in both(number) {
        let code = generate(&plan, &options).unwrap();
        let object = place.join(format!("{}.o", code.name));
        let mut command = Command::new(compiler);
        command.args(CORTEX_M7).arg(format!("-mfpu={unit}")).args(WARNINGS);
        command.args(["-I", headers, "-c", "-o"]).arg(&object).arg(store(&place, &code));
        execute(&mut command).unwrap();
        let bytes = std::fs::read(object).unwrap();
        let words = bytes.split(|byte| *byte == 0).map(String::from_utf8_lossy);
        found.extend(words.filter(|w| w.starts_with("__aeabi_d")).map(String::from));
        for name in ["malloc", "calloc", "realloc", "free"] {
            assert!(!bytes.split(|byte| *byte == 0).any(|word| word == name.as_bytes()));
        }
    }
    found
}

#[test]
fn cortex_m7() {
    let Some(compiler) = find() else { return };
    let mut probe = Command::new(&compiler);
    probe.args(CORTEX_M7).args(["-E", "-x", "c", "/dev/null"]);
    if execute(&mut probe).is_err() {
        eprintln!("not checked, because {compiler} does not know the Cortex-M7");
        return;
    }
    let kinds = [("linear", "linear"), ("smooth", "nearest")];
    for (name, text) in [
        ("mixed", MIXED.to_owned()),
        ("hit", HIT.to_owned()),
        ("functions", models::functions(&[])),
        ("tables", models::tables(&kinds, -1.0, 3.0)),
    ] {
        let none: [String; 0] = [];
        assert_eq!(compile(&compiler, name, &text, Number::Double, "fpv5-d16"), none);
        assert_eq!(compile(&compiler, name, &text, Number::Single, "fpv5-sp-d16"), none);
    }
    for (number, unit) in [(Number::Double, "fpv5-d16"), (Number::Single, "fpv5-sp-d16")] {
        measurement(&compiler, number, unit);
    }
    // Otherwise the search for such names would prove nothing.
    let doubles = compile(&compiler, "control", MIXED, Number::Double, "fpv5-sp-d16");
    assert_ne!(doubles, [""; 0]);
}

/// Compiles the program that measures steps on a Cortex-M7.
fn measurement(compiler: &str, number: Number, unit: &str) {
    let place = common::directory(&format!("cortex-measurement-{number:?}"));
    boards::write(&place, number).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let boards = root.join("../../boards");
    for source in
        [boards.join("cortex-m7/main.c"), boards.join("common/bench.c"), place.join("cases.c")]
    {
        let mut command = Command::new(compiler);
        command.args(CORTEX_M7).arg(format!("-mfpu={unit}")).args(WARNINGS);
        command.args(["-DCLOCK_HZ=64000000u", "-I"]).arg(root.join("tests/freestanding"));
        command.arg("-I").arg(boards.join("common")).arg("-I").arg(&place);
        execute(command.arg("-c").arg(source).arg("-o").arg(place.join("part.o"))).unwrap();
    }
}
