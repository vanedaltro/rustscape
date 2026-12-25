//! Builds and runs programs.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use rustscape::digital::Value;
use rustscape::session::{MixedModel, MixedOptions, MixedSimulation, Options, Outcome, Project};

/// A directory that is removed at the end.
pub struct Directory(PathBuf);

impl Directory {
    pub fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("rustscape-mixed-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Resistors, capacitors and sources, and the usual converters.
const PARTS: &str = r#"
`include "connect_modules.vams"
`timescale 1ns/1ps
module resistor(inout p, inout n);
    electrical p, n;
    parameter real r = 1k;
    analog I(p, n) <+ V(p, n) / r;
endmodule
module capacitor(inout p, inout n);
    electrical p, n;
    parameter real c = 1n;
    analog I(p, n) <+ c * ddt(V(p, n));
endmodule
module supply(inout p, inout n);
    electrical p, n;
    parameter real dc = 1;
    analog V(p, n) <+ dc;
endmodule
"#;

pub fn build_with(
    text: &str,
    overrides: &[(&str, &str)],
    options: &MixedOptions,
) -> Outcome<MixedModel> {
    let directory = Directory::new();
    let rules = if text.contains("connectrules") { "" } else { "`include \"connect.vams\"\n" };
    let path = directory.write("test.vams", &format!("{rules}{PARTS}{text}"));
    Project::open(path)?.mixed(Some("top"), overrides, options)
}

pub fn build(text: &str) -> MixedModel {
    build_with(text, &[], &MixedOptions::default()).unwrap_or_else(|error| panic!("{error}"))
}

pub fn start(text: &str, stop: f64) -> MixedSimulation {
    build(text).simulate(&Options::until(stop)).unwrap()
}

/// Runs a program to its end.
pub fn run(text: &str, stop: f64) -> MixedSimulation {
    let mut run = start(text, stop);
    run.run().unwrap_or_else(|error| panic!("{error}"));
    run
}

/// What a program writes.
pub fn written(run: &mut MixedSimulation) -> String {
    run.take_messages().into_iter().map(|own| own.text).collect()
}

/// The numbers that a program writes, one in each line.
pub fn numbers(run: &mut MixedSimulation) -> Vec<f64> {
    written(run).lines().map(|line| line.trim().parse().unwrap()).collect()
}

pub fn real(run: &MixedSimulation, path: &str) -> f64 {
    let engine = run.digital().unwrap();
    match engine.value(engine.find(path).unwrap_or_else(|| panic!("no {path}"))) {
        Some(Value::Real(value)) => value,
        other => panic!("{other:?}"),
    }
}

/// The error of building or running a program, with its code.
pub fn fails(text: &str, stop: f64) -> (String, String) {
    let error = build_with(text, &[], &MixedOptions::default())
        .and_then(|model| model.simulate(&Options::until(stop)))
        .and_then(|mut run| run.run())
        .expect_err("this must fail");
    (error.code().to_owned(), error.to_string())
}

pub fn close(value: f64, expected: f64, tolerance: f64) {
    assert!((value - expected).abs() <= tolerance, "{value} instead of {expected}");
}

/// A small generator of random numbers.
pub struct SplitMix(pub u64);

impl SplitMix {
    /// A number below a limit, which must not be zero.
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        usize::try_from((mixed ^ (mixed >> 31)) % limit as u64).unwrap()
    }
}
