//! The Rust example of the front page is `examples/motor.rs`, and it works.

use std::path::Path;

#[path = "../examples/motor.rs"]
mod motor;

// The only test here, because it changes the directory of the process.
#[test]
fn the_example_of_the_front_page_runs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let page = std::fs::read_to_string(root.join("README.md")).unwrap().replace("\r\n", "\n");
    let shown = page.split("```rust\n").nth(1).unwrap().split("```").next().unwrap();
    let program = include_str!("../examples/motor.rs").replace("\r\n", "\n");
    // The test has to reach it.
    let program = program.replace("/// Runs it.\npub fn main", "fn main");
    assert!(program.ends_with(shown), "`examples/motor.rs` is not what README.md shows");
    std::env::set_current_dir(root).unwrap();
    motor::main().unwrap();
}
