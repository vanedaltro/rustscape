//! Compiles generated code and compares what it computes with the engine.
#![allow(dead_code, clippy::unwrap_used, clippy::missing_panics_doc)]

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use super::generator::{Code, Number, Options, generate};
use super::realtime::{Role, StepPlan, Stepper, SymbolEntry};

/// Warnings that generated code must not cause.
pub const WARNINGS: [&str; 7] =
    ["-std=c99", "-Wall", "-Wextra", "-Wpedantic", "-Werror", "-Wconversion", "-Wdouble-promotion"];

/// Larger errors in single precision count as noise.
pub const NOISE: f64 = 1e-3;

/// The C compiler of this computer: `RUSTSCAPE_CC`, `CC`, or a usual name.
/// On Windows only the first two count, because what is installed there
/// differs too much. Without one, tests that need it do nothing, unless
/// `RUSTSCAPE_REQUIRE_CC` is set.
pub fn find() -> Option<String> {
    let works = |name: &String| {
        Command::new(name).arg("--version").output().is_ok_and(|output| output.status.success())
    };
    let given = ["RUSTSCAPE_CC", "CC"].into_iter().find_map(|name| std::env::var(name).ok());
    let usual = if cfg!(windows) { &[][..] } else { &["clang", "gcc", "cc"][..] };
    let names = given.map_or_else(|| usual.iter().map(ToString::to_string).collect(), |n| vec![n]);
    let found = names.into_iter().find(works);
    let required = std::env::var_os("RUSTSCAPE_REQUIRE_CC").is_some();
    assert!(found.is_some() || !required, "there is no C compiler");
    if found.is_none() {
        eprintln!("not checked, because there is no C compiler");
    }
    found
}

/// Runs a program and returns what it writes.
pub fn execute(command: &mut Command) -> Result<String, String> {
    let output = command.output().map_err(|error| format!("{command:?}: {error}"))?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        return Ok(text);
    }
    let errors = String::from_utf8_lossy(&output.stderr);
    Err(format!("{command:?} failed ({}):\n{errors}{text}", output.status))
}

/// Writes the two files of some code and returns the path of the source.
pub fn store(directory: &Path, code: &Code) -> PathBuf {
    std::fs::create_dir_all(directory).unwrap();
    std::fs::write(directory.join(format!("{}.h", code.name)), &code.header).unwrap();
    let source = directory.join(format!("{}.c", code.name));
    std::fs::write(&source, &code.source).unwrap();
    source
}

/// What happens just before a step.
#[derive(Debug, Clone, Copy)]
pub enum Change {
    /// The input at a position gets a value and a rate.
    Input(usize, f64, f64),
    /// The parameter at a position gets a value.
    Parameter(usize, f64),
    /// The next step uses no old rates.
    Restart,
}

/// What a step left behind.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub flags: u32,
    pub worst: i64,
    pub violated: i64,
    pub time: f64,
    pub residual: f64,
    pub correction: f64,
    pub values: Vec<f64>,
}

/// The run of the engine.
pub fn reference(plan: &StepPlan, changes: &[(usize, Change)], steps: usize) -> Vec<Row> {
    let mut run = Stepper::new(Arc::new(plan.clone()));
    let mut rows = Vec::new();
    for step in 0..steps {
        for (_, change) in changes.iter().filter(|(at, _)| *at == step) {
            match *change {
                Change::Input(k, value, rate) => {
                    run.set_input_with_rate(&plan.inputs[k].name, value, rate).unwrap();
                }
                Change::Parameter(k, value) => {
                    run.set_parameter(&plan.parameters[k].0, value).unwrap();
                }
                Change::Restart => run.restart(),
            }
        }
        let status = run.step();
        rows.push(Row {
            flags: status.flags.0,
            worst: i64::try_from(status.worst).unwrap(),
            violated: status.violated.map_or(-1, |k| i64::try_from(k).unwrap()),
            time: run.time(),
            residual: status.residual,
            correction: status.correction,
            values: run.values().to_vec(),
        });
    }
    rows
}

/// A program that runs generated code and writes every number as the bits of a
/// `double`.
pub fn driver(plan: &StepPlan, code: &Code, changes: &[(usize, Change)], steps: usize) -> String {
    let name = &code.name;
    let with_rate = plan.inputs.iter().any(|input| input.rate.is_some());
    let mut script = String::new();
    for (step, change) in changes {
        let action = match *change {
            Change::Input(k, value, rate) if with_rate => format!(
                "{name}_set_input_with_rate(&m, {}, ({name}_real){value:?}, ({name}_real){rate:?})",
                code.inputs[k]
            ),
            Change::Input(k, value, _) => {
                format!("{name}_set_input(&m, {}, ({name}_real){value:?})", code.inputs[k])
            }
            Change::Parameter(k, value) => {
                format!("{name}_set_parameter(&m, {}, ({name}_real){value:?})", code.parameters[k])
            }
            Change::Restart => format!("({name}_restart(&m), 1)"),
        };
        let _ = writeln!(script, "        if (n == {step} && !{action}) {{ return 2; }}");
    }
    format!(
        "#include <stdio.h>
#include <string.h>
#include \"{name}.h\"

static {name}_model m;

static void number(double value)
{{
    unsigned long long bits;
    memcpy(&bits, &value, sizeof bits);
    printf(\" %llx\", bits);
}}

int main(void)
{{
    long n;
    int k;
    {name}_init(&m);
    for (n = 0; n < {steps}; n++) {{
{script}        printf(\"%u\", {name}_step(&m));
        printf(\" %d %d\", {name}_worst(&m), {name}_violated(&m));
        number((double){name}_time(&m));
        number((double){name}_residual(&m));
        number((double){name}_correction(&m));
        for (k = 0; k < {}; k++) {{
            number((double){name}_value(&m, k));
        }}
        printf(\"\\n\");
    }}
    return 0;
}}
",
        plan.symbols.len()
    )
}

fn read(line: &str) -> Row {
    let mut words = line.split_whitespace();
    let mut whole = || words.next().unwrap().parse::<i64>().unwrap();
    let (flags, worst, violated) = (whole(), whole(), whole());
    let mut numbers = words.map(|word| f64::from_bits(u64::from_str_radix(word, 16).unwrap()));
    let mut next = || numbers.next().unwrap();
    let (time, residual, correction) = (next(), next(), next());
    let flags = u32::try_from(flags).unwrap();
    Row { flags, worst, violated, time, residual, correction, values: numbers.collect() }
}

/// Names a library with the functions of the engine, which then take the place
/// of those of the system. `cargo xtask generated-code` sets it.
const FUNCTIONS: &str = "RUSTSCAPE_C_FUNCTIONS";

/// The functions of the library, which have `rustscape_` before their names.
const NAMES: [&str; 19] = [
    "exp", "log", "log10", "sin", "cos", "tan", "asin", "acos", "atan", "sinh", "cosh", "tanh",
    "asinh", "acosh", "atanh", "erf", "erfc", "pow", "atan2",
];

/// A header that puts the functions of the library in place of others. It
/// includes `math.h` first, because that cannot be read with such macros.
fn replacements() -> String {
    let mut text = String::from("#include <math.h>\n");
    for name in NAMES {
        let values = if matches!(name, "pow" | "atan2") { "double, double" } else { "double" };
        writeln!(text, "double rustscape_{name}({values});\n#define {name} rustscape_{name}")
            .unwrap();
    }
    text
}

/// Compiles code with a driver, without warnings, and returns what it computes.
pub fn run(
    compiler: &str,
    directory: &Path,
    plan: &StepPlan,
    code: &Code,
    changes: &[(usize, Change)],
    steps: usize,
) -> Result<Vec<Row>, String> {
    let source = store(directory, code);
    let main = directory.join(format!("{}_main.c", code.name));
    std::fs::write(&main, driver(plan, code, changes, steps)).unwrap();
    let program = directory.join(format!("{}_run", code.name));
    let mut command = Command::new(compiler);
    command.args(WARNINGS).arg("-O1").arg("-o").arg(&program).arg(&main).arg(&source);
    if let Some(library) = std::env::var_os(FUNCTIONS) {
        let header = directory.join("functions.h");
        std::fs::write(&header, replacements()).unwrap();
        command.arg("-include").arg(header).arg(library);
    }
    command.arg("-lm");
    execute(&mut command)?;
    Ok(execute(&mut Command::new(&program))?.lines().map(read).collect())
}

/// How far two runs are apart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Difference {
    /// The largest difference of a value, relative to the largest size that it
    /// has had so far.
    pub largest: f64,
    /// The same for values that are neither integrated nor set by events, if
    /// they are judged on their own.
    pub other: f64,
    /// In how many steps such a value was off by more than `NOISE`, although no
    /// event has set anything in this step or next to it.
    pub noisy: usize,
    /// Where that was.
    pub place: String,
    /// Whether every bit of every value is the same.
    pub identical: bool,
    /// The first step with other flags, equation or condition.
    pub status: Option<String>,
}

/// The difference in single precision. It is relative to the largest plus the
/// typical size of each value, and does not count what is one step early or
/// late, as an event can be. Values that follow from the others are judged on
/// their own, because they can be noisy right after an event.
pub fn rough_difference(plan: &StepPlan, expected: &[Row], actual: &[Row]) -> Difference {
    let mut found = Difference::default();
    let mut sizes: Vec<f64> = plan.symbols.iter().map(|s| s.first.abs() + s.nominal).collect();
    for (step, row) in actual.iter().enumerate() {
        let near = &expected[step.saturating_sub(1)..(step + 2).min(expected.len())];
        if !near.iter().any(|near| (near.flags, near.violated) == (row.flags, row.violated)) {
            let text = format!("step {step}: {} instead of {}", row.flags, expected[step].flags);
            found.status.get_or_insert(text);
        }
        let mut noisy = false;
        for (k, (actual, size)) in row.values.iter().zip(&mut sizes).enumerate() {
            let (value, nominal) = (expected[step].values[k], plan.symbols[k].nominal);
            *size = size.max(value.abs() + nominal);
            let range = near.iter().map(|row| row.values[k]);
            let low = range.clone().fold(f64::INFINITY, f64::min);
            let high = range.fold(f64::NEG_INFINITY, f64::max);
            let error = (actual - actual.clamp(low, high)).abs() / *size;
            let error = if error.is_nan() { f64::INFINITY } else { error };
            if !matches!(plan.symbols[k].role, Role::Integrated | Role::Discrete) {
                found.other = found.other.max(error);
                noisy |= error > NOISE;
            } else if error > found.largest {
                found.largest = error;
                let name = &plan.symbols[k].name;
                found.place = format!("{name} in step {step}: {value} and {actual}");
            }
        }
        let calm = |k: usize| {
            near.iter().all(|row| row.values[k].to_bits() == near[0].values[k].to_bits())
        };
        let discrete = |k: &usize| plan.symbols[*k].role == Role::Discrete;
        noisy &= (0..plan.symbols.len()).filter(discrete).all(calm);
        found.noisy += usize::from(noisy);
    }
    found
}

/// How much less a difference counts after a step that both runs marked as not
/// good. Such a run is not to be relied on, and rounding can grow in it.
const AFTER_MARK: f64 = 1e-3;

/// The difference in double precision. It is relative to the largest size that a
/// value has had so far, or to a thousandth of its typical size if that is more.
pub fn difference(plan: &StepPlan, expected: &[Row], actual: &[Row]) -> Difference {
    assert_eq!(expected.len(), actual.len());
    let mut found = Difference { identical: true, ..Difference::default() };
    let first = |symbol: &SymbolEntry| symbol.first.abs().max(symbol.nominal * 1e-3);
    let mut sizes: Vec<f64> = plan.symbols.iter().map(first).collect();
    let mut marked = false;
    for (step, (one, other)) in expected.iter().zip(actual).enumerate() {
        marked |= one.flags != 0 && one.flags == other.flags;
        let status = |row: &Row| (row.flags, row.violated);
        let weight = if marked { AFTER_MARK } else { 1.0 };
        if status(one) != status(other) && found.status.is_none() {
            found.status = Some(format!("step {step}: {:?} and {:?}", status(one), status(other)));
        }
        let values = one.values.iter().zip(&other.values).zip(&mut sizes).enumerate();
        for (k, ((expected, actual), size)) in values {
            if expected.is_finite() {
                *size = size.max(expected.abs());
            }
            if expected.to_bits() == actual.to_bits() || expected.is_nan() && actual.is_nan() {
                continue;
            }
            found.identical = false;
            // Not a number if only one of them is, or infinite.
            let off = (expected - actual).abs() / *size * weight;
            let share = if expected == actual { 0.0 } else { off };
            if share > found.largest || share.is_nan() {
                let name = &plan.symbols[k].name;
                found.largest = if share.is_nan() { f64::INFINITY } else { share };
                found.place = format!("{name} in step {step}: {expected} and {actual}");
            }
        }
    }
    found
}

/// Generates code for a plan, runs it and compares.
pub fn compare(
    compiler: &str,
    directory: &Path,
    plan: &StepPlan,
    options: &Options,
    changes: &[(usize, Change)],
    steps: usize,
) -> Result<Difference, String> {
    let code = generate(plan, options)
        .map_err(|errors| errors.iter().map(|e| format!("{e}\n")).collect::<Vec<_>>().concat())?;
    let actual = run(compiler, directory, plan, &code, changes, steps)?;
    let expected = reference(plan, changes, steps);
    Ok(match options.number {
        Number::Double => difference(plan, &expected, &actual),
        Number::Single => rough_difference(plan, &expected, &actual),
    })
}

/// Both ways to write the solution of the linear equations.
pub fn both(number: Number) -> [Options; 2] {
    [usize::MAX, 0].map(|limit| Options {
        number,
        straight_line_limit: limit,
        name: Some(if limit == 0 { "looped" } else { "straight" }.to_owned()),
        ..Options::default()
    })
}
