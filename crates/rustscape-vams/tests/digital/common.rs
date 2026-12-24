//! Runs small programs and returns what they write.

use rustscape_digital::{Engine, Settings, Status, Value};
use rustscape_vams::Project;

/// Builds an engine with all modules that no other one uses.
pub fn engine(text: &str) -> Engine {
    engine_with(text, &[])
}

pub fn engine_with(text: &str, overrides: &[(&str, &str)]) -> Engine {
    let program = Project::new().source("test.v", text).parse();
    let design = program.digital(&[], overrides).unwrap_or_else(|errors| {
        let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
        panic!("{}", errors.join("\n"));
    });
    Engine::new(design.program, Settings::default()).unwrap()
}

/// What an engine writes up to a time.
pub fn written(engine: &mut Engine, time: u64) -> String {
    match engine.advance(time) {
        Ok(Status::Finished | Status::Idle | Status::Reached | Status::Stopped) => {}
        Err(error) => panic!("{error}"),
    }
    engine.take_messages().into_iter().map(|(_, text)| text).collect()
}

/// What a program writes until it ends.
pub fn run(text: &str) -> String {
    written(&mut engine(text), 1_000_000)
}

/// What statements write in a module of their own.
pub fn say(declarations: &str, statements: &str) -> String {
    run(&format!("module t;\n{declarations}\ninitial begin\n{statements}\nend\nendmodule\n"))
}

/// The letters of a vector.
pub fn letters(engine: &Engine, path: &str) -> String {
    let item = engine.find(path).unwrap_or_else(|| panic!("there is no {path}"));
    match engine.value(item) {
        Some(Value::Bits(bits)) => bits.to_letters(),
        other => panic!("{path}: {other:?}"),
    }
}

/// The codes and texts of all errors.
pub fn errors(text: &str) -> Vec<(String, String)> {
    let program = Project::new().source("test.v", text).parse();
    let list = program.check().into_iter();
    list.map(|error| {
        let code = error.code.as_deref().unwrap_or_default().to_owned();
        (code, error.to_string())
    })
    .collect()
}
