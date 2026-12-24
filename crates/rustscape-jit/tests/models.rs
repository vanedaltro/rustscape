//! Models run with native code as they do with bytecode.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use rustscape_compile::CompiledModel;
use rustscape_compile::native::{Accelerator, Listing, Native};
use rustscape_ir::Diagnostic;
use rustscape_jit::Jit;
use rustscape_realtime::{Initial, Settings, SplitSettings, Stepper, prepare, prepare_split};
use rustscape_solve::{Sampling, Simulator};

/// Runs with variable steps, also from a start that was found before the
/// accelerator was set.
fn simulate(model: &Arc<CompiledModel>, time: f64, jit: Option<Jit>, late: bool) -> Simulator {
    let mut run = Simulator::new(Arc::clone(model), rustscape_solve::Settings::default()).unwrap();
    run.record(&[], Sampling::Steps).unwrap();
    if late {
        run.advance(time * 0.1).unwrap();
    }
    if let Some(jit) = jit {
        run.set_accelerator(Arc::new(jit));
    }
    run.advance(time).unwrap();
    run
}

/// The largest difference between two runs at the end, relative to the largest
/// value that a variable had plus its typical size.
fn difference(model: &CompiledModel, a: &Simulator, b: &Simulator) -> (f64, String) {
    let mut worst = (0.0, String::new());
    for (name, values) in a.trace().names.iter().zip(&a.trace().values) {
        let nominal = model.symbol(name, 0).map_or(1.0, |id| model.scaling(id).0);
        let largest = values.iter().fold(0.0_f64, |largest, x| largest.max(x.abs()));
        let (x, y) = (a.value(name).unwrap(), b.value(name).unwrap());
        let off = (x - y).abs() / (largest + nominal);
        if off > worst.0 || off.is_nan() {
            worst = (off, format!("{name}: {x} and {y}"));
        }
    }
    worst
}

/// The relative tolerance of the solver.
const TOLERANCE: f64 = 1e-6;

/// How much more a model may differ. Oil is so stiff that rounding of its
/// pressure changes the flows, and with them the choice of steps.
fn stiffness(name: &str) -> f64 {
    if name == "hydraulic_actuator" { 100.0 } else { 1.0 }
}

#[test]
fn every_example_gives_the_same_with_variable_steps() {
    for file in common::examples() {
        let text = std::fs::read_to_string(&file).unwrap();
        let model = common::model(&text);
        let time = common::duration(&text);
        let slow = simulate(&model, time, None, false);
        for late in [false, true] {
            let slow = if late { &simulate(&model, time, None, true) } else { &slow };
            let fast = simulate(&model, time, Some(Jit::new()), late);
            let account = fast.acceleration();
            assert_eq!((account.refused, &account.notes[..]), (0, &[][..]), "{}", file.display());
            assert_eq!(fast.warnings(), slow.warnings());
            let (worst, place) = difference(&model, slow, &fast);
            let limit = TOLERANCE * stiffness(&file.file_stem().unwrap().to_string_lossy());
            assert!(worst <= limit, "{}: {worst:e} at {place}", file.display());
        }
    }
}

/// Ordinary steps only differ by rounding, which many steps can add up.
const ROUNDING: f64 = 1e-9;

fn same_steps(name: &str, slow: &mut Stepper, steps: u32) {
    let mut fast = slow.clone();
    let account = fast.accelerate(&Jit::new());
    assert_eq!(account.refused, 0, "{name}: {:?}", account.notes);
    // Once more changes nothing.
    assert_eq!(fast.accelerate(&Jit::new()).programs, 0);
    let limit = ROUNDING * stiffness(name);
    for step in 0..steps {
        let (a, b) = (slow.step(), fast.step());
        assert_eq!(a.flags, b.flags, "{name} in step {step}");
        let plan = slow.plan();
        for ((symbol, a), b) in plan.symbols.iter().zip(slow.values()).zip(fast.values()) {
            // Rates of stiff parts magnify rounding by the inverse of a step.
            if symbol.name.contains("der(") {
                continue;
            }
            let size = a.abs().max(b.abs()) + symbol.nominal;
            let off = (a - b).abs() / size;
            assert!(off <= limit, "{name} in step {step}: {} is {a} and {b}", symbol.name);
        }
    }
    assert_eq!(slow.work(), fast.work(), "{name}");
}

#[test]
fn every_example_gives_the_same_with_a_fixed_cost() {
    let mut count = 0;
    for file in common::examples() {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&file).unwrap();
        let model = common::model(&text);
        let settings = Settings::new(common::duration(&text) / 20_000.0);
        let Ok(plan) = prepare(&model, &settings, &Initial::default()) else { continue };
        same_steps(&name, &mut Stepper::new(Arc::new(plan)), 2000);
        let split =
            prepare_split(&model, &settings, &Initial::default(), &SplitSettings::default());
        same_steps(&name, &mut Stepper::split(Arc::new(split.unwrap())), 1000);
        count += 1;
    }
    assert!(count >= 40, "only {count} examples ran");
}

#[test]
fn networks_give_the_same() {
    for (name, step, model) in common::networks::networks() {
        let plan = prepare(&model, &Settings::new(step), &Initial::default()).unwrap();
        same_steps(name, &mut Stepper::new(Arc::new(plan)), 200);
        let slow = simulate(&model, 200.0 * step, None, false);
        let fast = simulate(&model, 200.0 * step, Some(Jit::new()), false);
        assert!(fast.acceleration().programs > 0);
        let (worst, place) = difference(&model, &slow, &fast);
        assert!(worst <= TOLERANCE, "{name}: {worst:e} at {place}");
    }
}

/// A computer that allows no native code.
#[derive(Debug)]
struct Forbidden;

impl Accelerator for Forbidden {
    fn compile(&self, _: &Listing) -> Result<Arc<dyn Native>, Diagnostic> {
        Err(Diagnostic::note("no-native-code", "native code is not used: not allowed"))
    }
}

/// Without native code everything is as if none had been asked for, except for
/// one note.
#[test]
fn a_run_without_native_code_says_so() {
    let model = common::networks::networks().swap_remove(0).2;
    let reference = simulate(&model, 1e-3, None, false);
    let accelerators: [(Arc<dyn Accelerator>, _); 2] = [
        (Arc::new(Forbidden), "no-native-code"),
        (Arc::new(Jit::new().with_limit(0)), "native-code-limit"),
    ];
    for (accelerator, code) in accelerators {
        let settings = rustscape_solve::Settings::default();
        let mut run = Simulator::new(Arc::clone(&model), settings).unwrap();
        run.set_accelerator(accelerator);
        // Starting drops older warnings, but not this one.
        for _ in 0..2 {
            run.start(&rustscape_solve::Start::Targets).unwrap();
            let codes: Vec<_> =
                run.warnings().iter().filter_map(|note| note.code.as_deref()).collect();
            assert_eq!(codes, [code]);
        }
        run.advance(1e-3).unwrap();
        assert_eq!(run.acceleration().programs, 0);
        assert!(run.acceleration().refused > 0);
        let (a, b) = (reference.trace(), run.trace());
        assert_eq!(a.names, b.names);
        for name in &a.names {
            assert_eq!(a.get(name), b.get(name), "{name}");
        }
    }
    let plan = prepare(&model, &Settings::new(1e-5), &Initial::default()).unwrap();
    let account = Stepper::new(Arc::new(plan)).accelerate(&Forbidden);
    assert_eq!((account.programs, account.notes.len()), (0, 1));
}
