//! Compares generated C code with the engine: every reference case and every
//! example of the library that can run at a fixed cost. Needs a C compiler.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use rustscape::compiler::{self, compile};
use rustscape::language::model::Project;
use rustscape::realtime::{Initial, Method, Settings, StepPlan, prepare};
use rustscape::{Diagnostic, codegen_c as generator, realtime};
use rustscape_conformance::engine;
use rustscape_conformance::manifest::Case;
use rustscape_conformance::suite::{load_cases, load_features};

use generator::{Number, Options};

#[path = "../../rustscape-codegen-c/tests/common/compiler.rs"]
#[allow(clippy::pedantic)]
mod compiler_c;

/// Largest difference relative to the largest size a value has had so far.
const TOLERANCE: f64 = 1e-9;
/// Steps in each run.
const STEPS: u32 = 2000;
/// Compilers that run at the same time.
const THREADS: usize = 4;

/// Oil is too stiff for the trapezoidal rule, which does not damp it: the run
/// swings ever more and is marked as not good, and then every digit matters.
const UNDAMPED: &str = "example hydraulic_actuator";

/// Something to run: a name, and how to prepare it.
struct Subject {
    name: String,
    duration: f64,
    model: Built,
}

type Built = Result<(std::sync::Arc<compiler::CompiledModel>, Initial), Vec<Diagnostic>>;

/// What came of a comparison.
enum Outcome {
    Same(String),
    Refused(String),
    Different(String),
}

fn main() -> ExitCode {
    let Some(compiler) = compiler_c::find() else {
        eprintln!("error: there is no C compiler; install one or name it in RUSTSCAPE_CC");
        return ExitCode::from(2);
    };
    match subjects().and_then(|subjects| run(&compiler, subjects)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(problem) => {
            eprintln!("error: {problem}");
            ExitCode::from(2)
        }
    }
}

/// The cases and the examples.
fn subjects() -> Result<Vec<Subject>, String> {
    let suite = Path::new("conformance");
    let features = load_features(&suite.join("features.toml"))?;
    let cases = load_cases(&suite.join("cases"), &features).map_err(|e| e.join("\n"))?;
    let mut subjects: Vec<Subject> = cases.iter().map(of_case).collect();
    let root = Path::new("crates/rustscape-lang/library/examples");
    let mut files = Vec::new();
    for directory in list(root)? {
        files.extend(list(&directory)?);
    }
    files.sort();
    for file in files {
        subjects.push(of_example(&file)?);
    }
    Ok(subjects)
}

fn list(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(directory).and_then(Iterator::collect::<Result<Vec<_>, _>>);
    let entries = entries.map_err(|error| format!("{}: {error}", directory.display()))?;
    Ok(entries.iter().map(std::fs::DirEntry::path).collect())
}

fn of_case(case: &Case) -> Subject {
    let stimulus = &case.manifest.stimulus;
    let parameters = stimulus.parameters.iter().map(|(n, v)| (n.clone(), *v)).collect();
    let model = engine::compiled(case)
        .map(|(model, start)| (model, Initial { parameters, start, ..Initial::default() }));
    Subject { name: case.name.clone(), duration: stimulus.stop_time, model }
}

/// An example says how long it runs, as in `% Run: 5 ms`.
fn of_example(file: &Path) -> Result<Subject, String> {
    let shown = file.display();
    let text = std::fs::read_to_string(file).map_err(|error| format!("{shown}: {error}"))?;
    let line = text.lines().find_map(|line| line.trim().strip_prefix("% Run:"));
    let duration = line.and_then(|line| {
        let (number, unit) = line.trim().split_once(' ')?;
        let unit = rustscape::units::Registry::standard().parse(unit).ok()?;
        let number = number.parse().ok()?;
        Some(unit.to_si(number, rustscape::units::Temperature::Difference))
    });
    let duration = duration.ok_or_else(|| format!("{shown}: there is no time after `% Run:`"))?;
    let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let model = Project::new().source(format!("{name}.scape"), text).model(&name, &[]);
    let model = model.and_then(|model| compile(&model, &compiler::Options::default()));
    let model = model.map(|model| (model.into(), Initial::default()));
    Ok(Subject { name: format!("example {name}"), duration, model })
}

/// Compares all, and returns whether none was different.
fn run(compiler: &str, subjects: Vec<Subject>) -> Result<bool, String> {
    let output = Path::new("target/generated-code");
    let subjects: Vec<Mutex<Subject>> = subjects.into_iter().map(Mutex::new).collect();
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(subject) = subjects.get(index) else { break };
                    let Ok(subject) = subject.lock() else { break };
                    let outcome = compare(compiler, output, &subject);
                    if let Ok(mut done) = done.lock() {
                        done.push((index, subject.name.clone(), outcome));
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().map_err(|error| error.to_string())?;
    if done.len() < subjects.len() {
        return Err("a comparison ended with a panic".to_owned());
    }
    done.sort_by_key(|(index, ..)| *index);
    let mut counts = [0; 3];
    for (_, name, outcome) in &done {
        let (kind, word, text) = match outcome {
            Outcome::Same(text) => (0, "same", text),
            Outcome::Refused(text) => (1, "not eligible", text),
            Outcome::Different(text) => (2, "DIFFERENT", text),
        };
        counts[kind] += 1;
        println!("{name}: {word}: {text}");
    }
    let [same, refused, different] = counts;
    println!("{same} compute the same as C, {refused} are not eligible, {different} differ");
    Ok(different == 0)
}

/// Compares one model: with backward Euler and a line for each operation, and
/// with the trapezoidal rule, if possible, and loops.
fn compare(compiler: &str, output: &Path, subject: &Subject) -> Outcome {
    let (model, initial) = match &subject.model {
        Ok(model) => model,
        Err(errors) => return Outcome::Refused(format!("the model has errors: {}", first(errors))),
    };
    if subject.duration <= 0.0 {
        return Outcome::Refused("the case does not run".to_owned());
    }
    let step = subject.duration / f64::from(STEPS);
    let directory = output.join(subject.name.replace(' ', "-"));
    let mut texts = Vec::new();
    for (method, limit) in [(Method::BackwardEuler, usize::MAX), (Method::Trapezoidal, 0)] {
        let euler = method == Method::BackwardEuler;
        let name = if euler { "euler" } else { "trapezoidal" };
        if !euler && subject.name == UNDAMPED {
            texts.push(format!("{name}: left out, because it does not damp this model"));
            continue;
        }
        let plan = match prepare(model, &Settings { method, ..Settings::new(step) }, initial) {
            Ok(plan) => plan,
            Err(errors) if euler => return Outcome::Refused(first(&errors)),
            Err(errors) => {
                texts.push(format!("{name}: not eligible: {}", first(&errors)));
                continue;
            }
        };
        let options = Options {
            number: Number::Double,
            name: Some(name.to_owned()),
            straight_line_limit: limit,
            ..Options::default()
        };
        match check(compiler, &directory, &plan, &options) {
            Ok(text) => texts.push(format!("{name}: {text}")),
            Err(text) => return Outcome::Different(format!("{name}: {text}")),
        }
    }
    Outcome::Same(texts.join("; "))
}

fn check(
    compiler: &str,
    directory: &Path,
    plan: &StepPlan,
    options: &Options,
) -> Result<String, String> {
    let steps = STEPS as usize;
    let found = compiler_c::compare(compiler, directory, plan, options, &[], steps)?;
    if let Some(status) = found.status {
        return Err(format!("other flags in {status}"));
    }
    if found.identical {
        return Ok("every bit".to_owned());
    }
    let text = format!("{:.1e} for {}", found.largest, found.place);
    if found.largest <= TOLERANCE { Ok(text) } else { Err(text) }
}

/// The first line of the first message and how many others there are.
fn first(errors: &[Diagnostic]) -> String {
    let text = errors.first().map_or("", |error| error.message.lines().next().unwrap_or(""));
    if errors.len() > 1 {
        format!("{text} (and {} more)", errors.len() - 1)
    } else {
        text.to_owned()
    }
}
