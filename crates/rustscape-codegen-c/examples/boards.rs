//! Writes the models that boards run to measure their steps, with values to
//! check them. See `docs/realtime-boards.md`.
//!
//! ```text
//! cargo run -p rustscape-codegen-c --example boards -- boards/cases/single single
//! ```

use std::fmt::Write;
use std::path::Path;
use std::sync::Arc;

use rustscape_codegen_c::{Code, Number, Options, generate};
use rustscape_compile::compile;
use rustscape_ir::Diagnostic;
use rustscape_lang::model::Project;
use rustscape_realtime::{Initial, Role, Settings, StepPlan, Stepper, prepare};

macro_rules! example {
    ($name:literal, $directory:literal) => {
        (
            $name,
            include_str!(concat!(
                "../../rustscape-lang/library/examples/",
                $directory,
                "/",
                $name,
                ".scape"
            )),
        )
    };
}

/// Examples of the library, and how long each step is. The pulses of
/// `ripple_filter` repeat every 100 us. With steps that end at an edge, rounding
/// would decide in which step single precision sees it.
const MODELS: [((&str, &str), f64); 5] = [
    (example!("cooled_chip", "thermal"), 0.1),
    (example!("ripple_filter", "electrical"), 4.9e-6),
    (example!("motor_drive", "mechanical"), 1e-3),
    (example!("hoist", "mechanical"), 1e-3),
    (example!("position_control", "signal"), 1e-3),
];

/// Sections of a chain of resistors and capacitors, whose code has loops.
const SECTIONS: usize = 40;
const STEPS: u32 = 1000;
/// Values are checked this often.
const INTERVAL: u32 = 100;

#[allow(dead_code)] // A test uses the rest of this file.
fn main() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [directory, "single"] => write(Path::new(directory), Number::Single),
        [directory, "double"] => write(Path::new(directory), Number::Double),
        _ => Err("say where to write, and `single` or `double`".to_owned()),
    }
}

/// Writes the code of all models and the table of cases into a directory.
///
/// # Errors
///
/// Fails if a file cannot be written.
pub fn write(directory: &Path, number: Number) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let ladder = ladder();
    let models = MODELS.into_iter().chain([(("ladder", &*ladder), 1e-4)]);
    let mut includes = String::from("#include \"cases.h\"\n");
    let (mut text, mut entries) = (String::new(), String::new());
    let mut count = 0;
    for ((name, source), step) in models {
        let messages = |errors: Vec<Diagnostic>| {
            errors.iter().map(|error| format!("{name}: {error}\n")).collect::<Vec<_>>().concat()
        };
        let model = Project::new().source(format!("{name}.scape"), source).model(name, &[]);
        let plan = model
            .and_then(|model| compile(&model, &rustscape_compile::Options::default()))
            .and_then(|model| prepare(&Arc::new(model), &Settings::new(step), &Initial::default()))
            .map_err(messages)?;
        let options = Options { number, name: Some(name.to_owned()), ..Options::default() };
        let code = generate(&plan, &options).map_err(messages)?;
        store(directory, &format!("{name}.h"), &code.header)?;
        store(directory, &format!("{name}.c"), &code.source)?;
        let _ = writeln!(includes, "#include \"{name}.h\"");
        case(&mut text, &mut entries, &plan, &code, number);
        count += 1;
    }
    let _ = write!(
        text,
        "const bench_case bench_cases[] = {{\n{entries}}};\n\nconst size_t bench_case_count = \
         {count}u;\n"
    );
    store(directory, "cases.c", &format!("{ABOUT}\n{includes}\n{text}"))?;
    store(directory, "cases.h", &format!("{ABOUT}{CASES}"))?;
    // So that no build can forget which type the code has.
    let single = if number == Number::Single { "\n#define BENCH_SINGLE\n" } else { "" };
    store(directory, "bench_number.h", &format!("{ABOUT}{single}"))
}

const ABOUT: &str = "/* Models for boards. Written by the example `boards`. */\n";

const CASES: &str = "
#ifndef BENCH_CASES_H
#define BENCH_CASES_H

#include \"bench.h\"

extern const bench_case bench_cases[];
extern const size_t bench_case_count;

#endif
";

fn store(directory: &Path, name: &str, text: &str) -> Result<(), String> {
    let path = directory.join(name);
    std::fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))
}

/// The functions, limits and entry of a model. The limits come from the engine
/// on this computer: 1e-9 of the largest size for double precision, and what
/// the documentation of the crate promises for single precision.
fn case(text: &mut String, entries: &mut String, plan: &StepPlan, code: &Code, number: Number) {
    let name = &code.name;
    let mut run = Stepper::new(Arc::new(plan.clone()));
    let mut flags = 0;
    let mut rows: Vec<Vec<f64>> = Vec::new();
    // One more, because an event may come a step later.
    for _ in 0..=STEPS {
        flags |= run.step().flags.0;
        rows.push(run.values().to_vec());
    }
    let single = number == Number::Single;
    let (tolerance, near) = if single { (2e-3, 1) } else { (1e-9, 0) };
    let literal = |value: f64| if single { format!("{value:e}f") } else { format!("{value:e}") };
    let _ = write!(text, "{}", FUNCTIONS.replace("NAME", name));
    let mut checks = 0;
    for step in (INTERVAL..=STEPS).step_by(INTERVAL as usize) {
        let row = step as usize - 1;
        let symbols = plan.symbols.iter().enumerate();
        for (k, symbol) in symbols.filter(|(_, symbol)| symbol.role == Role::Integrated) {
            let sizes = rows[..=row].iter().map(|row| row[k].abs());
            let largest = sizes.fold(symbol.first.abs(), f64::max);
            let error = tolerance * if single { largest + symbol.nominal } else { largest };
            let values = rows[row - near..=row + near].iter().map(|row| row[k]);
            let low = literal(values.clone().fold(f64::INFINITY, f64::min) - error);
            let high = literal(values.fold(f64::NEG_INFINITY, f64::max) + error);
            let _ = writeln!(text, "    {{{step}u, {}, {low}, {high}}},", code.values[k]);
            checks += 1;
        }
    }
    let _ = write!(text, "}};\n\n");
    let _ = writeln!(
        entries,
        "    {{\"{name}\", {name}_start, {name}_next, {name}_get, {STEPS}u, {:.0}u, {flags}u,\n     \
         sizeof({name}_model), {name}_checks, {checks}u}},",
        plan.settings.step * 1e9
    );
}

const FUNCTIONS: &str = "\
static NAME_model NAME_run;

static void NAME_start(void)
{
    NAME_init(&NAME_run);
}

static unsigned int NAME_next(void)
{
    return NAME_step(&NAME_run);
}

static bench_real NAME_get(int value)
{
    return NAME_value(&NAME_run, value);
}

static const bench_check NAME_checks[] = {
";

fn ladder() -> String {
    let mut text = String::from("component ladder\n  variables\n    i0 = {0, 'A'};\n");
    for k in 1..=SECTIONS {
        let _ = writeln!(
            text,
            "    v{k} = {{value = {{0, 'V'}}, priority = priority.high}};\n    i{k} = {{0, 'A'}};"
        );
    }
    text += "  end\n  equations\n    {5, 'V'} - v1 == i0*{1, 'Ohm'};\n";
    for k in 1..=SECTIONS {
        let _ = writeln!(text, "    {{1, 'mF'}}*der(v{k}) == i{} - i{k};", k - 1);
        let next = if k < SECTIONS { format!("v{}", k + 1) } else { "{0, 'V'}".to_owned() };
        let _ = writeln!(text, "    v{k} - {next} == i{k}*{{1, 'Ohm'}};");
    }
    text + "  end\nend\n"
}
