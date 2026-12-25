//! Measures how much faster native code computes the equations of a model and
//! their derivatives than bytecode does.
//!
//! Names of models select what to measure: `cargo bench -p rustscape-jit -- motors`.
#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]

#[path = "../tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::hint::black_box;
use std::sync::Arc;

use rustscape_compile::CompiledModel;
use rustscape_compile::native::Acceleration;
use rustscape_ir::{BinaryOp, UnaryOp};
use rustscape_jit::Jit;
use rustscape_realtime::{Initial, Operand, Operation, Program, Settings, Stepper, prepare};
use rustscape_solve::Simulator;
use rustscape_solve::tape::{Inputs, Tape};

/// How often both sides are measured, one after the other.
const ROUNDS: usize = 15;

/// The seconds that the processor spent on this thread. Unlike that of a clock it does
/// not grow while other programs run.
#[cfg(unix)]
fn processor_time() -> f64 {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    std::time::Duration::try_from(now).unwrap().as_secs_f64()
}

#[cfg(not(unix))]
fn processor_time() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

/// Nanoseconds for one evaluation.
fn time(tape: &Tape, now: f64, values: &[f64], repeats: u32) -> f64 {
    let (mut work, mut results) = (Vec::new(), Vec::new());
    let start = processor_time();
    for _ in 0..repeats {
        let symbols = black_box(values);
        let inputs = Inputs { time: now, symbols, parameters: &[], fixed: &[], host: None };
        tape.run(&inputs, &mut work, &mut results);
        black_box(&results);
    }
    (processor_time() - start) * 1e9 / f64::from(repeats)
}

/// Calls a function with the stack a few hundred bytes further down for each level.
///
/// Where the stack begins depends on the names and values in the environment. At
/// unlucky places each evaluation takes 20 nanoseconds longer, as bytecode and as
/// native code, which would hide what a small program takes.
#[inline(never)]
fn further_down(levels: usize, function: &mut dyn FnMut()) {
    let space = black_box([0_u8; 600]);
    if levels == 0 {
        function();
    } else {
        further_down(levels - 1, function);
    }
    black_box(&space);
}

/// The best times of the bytecode and of native code, and by how much the
/// median was above the best, relative to it.
fn compare(slow: &Tape, fast: &Tape, now: f64, values: &[f64]) -> ([f64; 2], f64) {
    let once = time(slow, now, values, 100).max(10.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let repeats = (2e5 / once).max(10.0) as u32;
    let mut all = [Vec::new(), Vec::new()];
    for round in 0..ROUNDS {
        further_down(round % 5, &mut || {
            all[0].push(time(slow, now, values, repeats));
            all[1].push(time(fast, now, values, repeats * 4));
        });
    }
    for times in &mut all {
        times.sort_by(f64::total_cmp);
    }
    let spread = all.iter().map(|times| times[ROUNDS / 2] / times[0] - 1.0).fold(0.0, f64::max);
    ([all[0][0], all[1][0]], spread)
}

/// The operations of a program that take longest, with how often each occurs.
fn slow_operations(program: &Program) -> String {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for operation in &program.operations {
        let name = match operation {
            Operation::Unary(op, _) => match op {
                UnaryOp::Negate | UnaryOp::Not | UnaryOp::Abs | UnaryOp::Sign => continue,
                op => format!("{op:?}"),
            },
            Operation::Binary(op, _, b) => match (op, b) {
                (BinaryOp::Power, Operand::Constant(b)) => format!("Power {b}"),
                (BinaryOp::Power | BinaryOp::Atan2 | BinaryOp::Modulo | BinaryOp::Divide, _) => {
                    format!("{op:?}")
                }
                _ => continue,
            },
            Operation::Lookup { .. } | Operation::Inside { .. } => "table".to_owned(),
            Operation::Select(..) => continue,
        };
        *counts.entry(name).or_default() += 1;
    }
    let list: Vec<String> = counts.iter().map(|(name, count)| format!("{count} {name}")).collect();
    list.join(", ")
}

/// Measures a model and prints a line. Returns the factor.
fn measure(name: &str, step: f64, model: &Arc<CompiledModel>) -> Option<f64> {
    let plan = match prepare(model, &Settings::new(step), &Initial::default()) {
        Ok(plan) => plan,
        Err(errors) => {
            println!("{name:<26} left out: {}", errors[0].message);
            return None;
        }
    };
    let mut run = Stepper::new(Arc::new(plan));
    (0..200).for_each(|_| {
        run.step();
    });
    let slow = common::tape(run.plan(), &run.plan().linearised);
    let steps = run.plan().linearised.operations.len();
    let mut fast = slow.clone();
    let mut account = Acceleration::default();
    fast.accelerate(&Jit::new(), &mut account);
    if account.programs == 0 {
        println!("{name:<26} {steps:>5}  nothing to compute");
        return None;
    }
    let ([old, new], spread) = compare(&slow, &fast, run.time(), &common::values(&run));
    let factor = old / new;
    let mut compile = f64::INFINITY;
    for _ in 0..3 {
        let start = processor_time();
        slow.clone().accelerate(&Jit::new(), &mut Acceleration::default());
        compile = compile.min((processor_time() - start) * 1e6);
    }
    let kinds = slow_operations(&run.plan().linearised);
    println!(
        "{name:<26} {steps:>5} {old:>12.1} {new:>10.1} {factor:>7.2} {:>6.0}% {compile:>11.0} {kinds}",
        spread * 100.0,
    );
    Some(factor)
}

fn mean(factors: &[f64]) -> f64 {
    (factors.iter().map(|factor| factor.ln()).sum::<f64>() / factors.len() as f64).exp()
}

/// The best time of whole runs with and without native code, in milliseconds,
/// and that of the translation.
fn whole(name: &str, step: f64, model: &Arc<CompiledModel>) {
    const STEPS: u32 = 2000;
    let plan = prepare(model, &Settings::new(step), &Initial::default());
    let plan = Arc::new(plan.unwrap_or_else(|errors| panic!("{}", common::text(&errors))));
    let mut best = [f64::INFINITY; 5];
    for round in 0..6 {
        let native = round % 2;
        let mut run = Stepper::new(Arc::clone(&plan));
        if native == 1 {
            run.accelerate(&Jit::new());
        }
        let start = processor_time();
        (0..STEPS).for_each(|_| {
            run.step();
        });
        best[native] = best[native].min((processor_time() - start) * 1e3);
        let mut run = Simulator::new(Arc::clone(model), rustscape_solve::Settings::default());
        let run = run.as_mut().unwrap();
        let start = processor_time();
        if native == 1 {
            run.set_accelerator(Arc::new(Jit::new()));
        }
        run.advance(step * f64::from(STEPS)).unwrap();
        best[2 + native] = best[2 + native].min((processor_time() - start) * 1e3);
        if native == 1 {
            best[4] = best[4].min(run.acceleration().cost.time.as_secs_f64() * 1e3);
        }
    }
    let [fixed, fixed_native, variable, variable_native, translation] = best;
    println!(
        "{name:<26} {fixed:>10.1} {fixed_native:>8.1} {variable:>16.1} {variable_native:>8.1} \
         {translation:>12.1}"
    );
}

fn main() {
    let names: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with("--")).collect();
    let wanted = |name: &str| names.is_empty() || names.iter().any(|own| own == name);
    println!(
        "model                      steps  bytecode ns  native ns  factor  spread  compile us"
    );
    let mut small = Vec::new();
    for file in common::examples() {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        if !wanted(&name) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        small.extend(measure(&name, common::duration(&text) / 20_000.0, &common::model(&text)));
    }
    println!("geometric mean of {} examples: {:.2}", small.len(), mean(&small));
    let mut networks = common::networks::networks();
    networks.retain(|(name, ..)| wanted(name));
    let large: Vec<f64> =
        networks.iter().filter_map(|(name, step, model)| measure(name, *step, model)).collect();
    println!("geometric mean of {} networks: {:.2}", large.len(), mean(&large));
    println!(
        "\nwhole runs, ms             fixed step   native  variable step   native  translation"
    );
    for (name, step, model) in &networks {
        whole(name, *step, model);
    }
}
