//! A program that may not make memory executable still runs its models. On
//! macOS a signature with the hardened runtime makes such a program.
#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used)]

mod common;

use std::process::Command;
use std::sync::Arc;

use rustscape_jit::Jit;
use rustscape_solve::{Settings, Simulator};

const DECAY: &str = "
component decay
  variables
    x = {value = 1, priority = priority.high};
  end
  equations
    {1, 's'}*der(x) == -x;
  end
end";

/// The number of native programs, the codes of the notes, and the result.
fn run() -> (usize, Vec<String>, f64) {
    let mut run = Simulator::new(common::model(DECAY), Settings::default()).unwrap();
    run.set_accelerator(Arc::new(Jit::new()));
    run.advance(1.0).unwrap();
    let codes = run.warnings().iter().filter_map(|note| note.code.as_deref());
    let codes = codes.map(ToOwned::to_owned).collect();
    (run.acceleration().programs, codes, run.value("x").unwrap())
}

#[test]
fn native_code_is_allowed_here() {
    let (programs, codes, x) = run();
    assert!(programs > 0 && codes.is_empty(), "{codes:?}");
    assert!((x - (-1.0_f64).exp()).abs() < 1e-5);
}

/// Started by the test below in a program with fewer rights.
#[test]
#[ignore = "needs a program without the right to execute new code"]
fn child() {
    let (programs, codes, x) = run();
    assert_eq!((programs, &codes[..]), (0, &["no-native-code".to_owned()][..]));
    assert!((x - (-1.0_f64).exp()).abs() < 1e-5);
}

#[test]
fn a_program_that_may_not_execute_new_code_uses_bytecode() {
    // Another run of this test can be going on at the same time.
    let name = format!("forbidden-{}", std::process::id());
    let copy = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    // The system remembers what it knows about an old file.
    let _ = std::fs::remove_file(&copy);
    std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
    let mut sign = Command::new("/usr/bin/codesign");
    let signed = sign.args(["-f", "-s", "-", "-o", "runtime"]).arg(&copy).output().unwrap();
    assert!(signed.status.success(), "{signed:?}");
    let child = Command::new(&copy).args(["--ignored", "--exact", "child"]).output().unwrap();
    std::fs::remove_file(&copy).unwrap();
    let text = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success() && text.contains("1 passed"), "{child:?}");
}
