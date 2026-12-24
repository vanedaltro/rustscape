//! The scenario that every language computes; `bindings/scenario/README.md`
//! describes it.
//!
//! ```text
//! cargo run -p rustscape --example scenario -- FILE
//! ```

use std::fmt::Write as _;
use std::path::Path;

use rustscape::HostError;
use rustscape::analysis::{Design, FitOptions, Measurement, Unknown};
use rustscape::session::{
    CompileOptions, CompiledModel, Error, InputFunction, Options, Outcome, Project, SweepOptions,
};

/// Lines of the file format.
struct Record(String);

impl Record {
    fn line(&mut self, text: &str) {
        let _ = writeln!(self.0, "{text}");
    }

    fn section(&mut self, name: &str) {
        self.line(&format!("section {name}"));
    }

    fn column(&mut self, name: &str, values: &[f64]) {
        self.line(&format!("column {name} {}", values.len()));
        for value in values {
            self.line(&format!("{:016x}", value.to_bits()));
        }
    }

    fn value(&mut self, name: &str, value: f64) {
        self.line(&format!("value {name} {:016x}", value.to_bits()));
    }

    fn text(&mut self, name: &str, text: &str) {
        self.line(&format!("text {name} {text}"));
    }
}

fn options() -> Options {
    Options {
        stop: 300.0,
        rtol: 1e-7,
        atol: 1e-10,
        max_step: Some(5.0),
        record: vec!["T".into(), "on".into(), "loss".into()],
        ..Options::default()
    }
}

/// The shower: 100 W, and 2 W more each second.
fn draw(time: f64) -> f64 {
    100.0 + 2.0 * time
}

/// The room in degrees Celsius, along a parabola.
fn room(time: f64) -> f64 {
    let part = time / 300.0;
    let rest = 1.0 - part;
    20.0 + part * rest
}

/// A function that never fails.
fn supplied(function: fn(f64) -> f64) -> InputFunction {
    InputFunction::new(move |time| Ok::<_, HostError>(function(time)))
}

/// Sections `run`, `other` and `again`.
fn runs(record: &mut Record, compiled: &CompiledModel) -> Outcome<()> {
    let mut run = compiled.simulate(&options())?;
    run.set_input_function("draw", supplied(draw).every(10.0))?;
    run.set_input_function("room", supplied(room).in_unit("degC").continuous())?;
    run.advance_to(60.0)?;
    let snapshot = run.snapshot();
    for (section, conductance) in [("run", 8.0), ("other", 6.0), ("again", 8.0)] {
        if section != "run" {
            run.restore(&snapshot)?;
        }
        run.set("G", conductance / 1000.0, Some("kW/K"))?;
        run.run()?;
        let results = run.results();
        record.section(section);
        record.column("time", results.times()?);
        for name in ["T", "on", "loss"] {
            record.column(name, results.column(name)?);
        }
        record.value("T", run.value("T", Some("degC"))?);
    }
    Ok(())
}

/// Section `steps`.
fn steps(record: &mut Record, compiled: &CompiledModel) -> Outcome<()> {
    let mut run = compiled.simulate(&options())?;
    run.start()?;
    let (mut times, mut values) = (Vec::new(), Vec::new());
    for k in 0..40 {
        run.set("draw", if k % 2 == 0 { 500.0 } else { 1500.0 }, None)?;
        run.advance_by(0.25)?;
        times.push(run.time());
        values.push(run.value("T", None)?);
    }
    record.section("steps");
    record.column("time", &times);
    record.column("T", &values);
    Ok(())
}

/// Sections `rest`, `linear`, `sweep`, `sensitivities` and `fit`.
fn analyses(record: &mut Record, compiled: &CompiledModel) -> Outcome<()> {
    let mut run = compiled.simulate(&Options { stop: 100.0, ..options() })?;
    run.set("draw", 1.8, Some("kW"))?;
    let point = run.operating_point()?.simulation;
    record.section("rest");
    record.value("T", point.value("T", None)?);
    record.value("loss", point.value("loss", None)?);

    let linear = point.linearise(&["draw"], &["T"])?;
    record.section("linear");
    for (real, imaginary) in linear.poles()? {
        record.value("pole.real", real);
        record.value("pole.imaginary", imaginary);
    }
    let response = linear.frequency_response("T", "draw", &[0.0, 1e-4, 1e-3])?;
    record.column("real", &response.real);
    record.column("imaginary", &response.imaginary);

    let design = Design::grid(&[("G", &[4.0, 8.0]), ("draw", &[1000.0, 1500.0])]);
    let samples = run.sweep(&design, &["T"], &SweepOptions { threads: 2, ..Default::default() })?;
    let ends = samples.iter().filter_map(|sample| Some(sample.done()?.outputs[0]));
    record.section("sweep");
    record.column("T", &ends.collect::<Vec<_>>());

    let found = run.sensitivities(&["T"], &["G", "draw"], &[50.0, 100.0])?;
    record.section("sensitivities");
    record.column("T", &found.values.values);
    record.column("G", &found.of("T", "G")?);
    record.column("draw", &found.of("T", "draw")?);

    let points = vec![(25.0, 320.25), (50.0, 320.5), (75.0, 320.625), (100.0, 320.75)];
    let unknown = Unknown::new("G").within(1.0, 20.0);
    let fit = run.fit(&[Measurement::new("T", points)], &[unknown], &FitOptions::default())?;
    record.section("fit");
    record.value("G", fit.parameters[0].value);
    record.value("deviation", fit.parameters[0].deviation.unwrap_or(f64::NAN));
    record.value("sum_of_squares", fit.sum_of_squares);
    Ok(())
}

/// Sections `function-error` and `model-error`.
fn errors(record: &mut Record, compiled: &CompiledModel, wrong: &str) -> Outcome<()> {
    let mut run = compiled.simulate(&options())?;
    let broken = |time: f64| {
        if time > 25.0 { Err(HostError::new("tap closed", 42_i32)) } else { Ok(1000.0) }
    };
    run.set_input_function("draw", InputFunction::new(broken).every(10.0))?;
    record.section("function-error");
    if let Err(error) = run.run() {
        record.text("code", error.code());
        record.value("time", error.time().unwrap_or(f64::NAN));
        record.text("original", &error.original::<i32>().map_or(0, |own| *own).to_string());
    }
    let results = run.results();
    record.column("time", results.times()?);
    record.column("T", results.column("T")?);

    record.section("model-error");
    if let Err(error) = Project::from_text("wrong.scape", wrong).model(None, &[]) {
        record.text("code", error.code());
        record.text("file", error.file().unwrap_or("-"));
        record.text("line", &error.line().unwrap_or(0).to_string());
        record.text("column", &error.column().unwrap_or(0).to_string());
    }
    Ok(())
}

/// Computes everything and returns the text of the file.
///
/// # Errors
///
/// Fails if something that should work does not.
pub fn compute(directory: &Path) -> Outcome<String> {
    let project = Project::open(directory.join("boiler.scape"))?;
    let model = project.model(None, &[("C", "8 kJ/K")])?;
    let compiled = model.compile(&CompileOptions::adjustable(&["G"]))?;
    let wrong = std::fs::read_to_string(directory.join("wrong.scape")).unwrap_or_default();
    let mut record = Record(String::new());
    record.line("rustscape-scenario 1");
    runs(&mut record, &compiled)?;
    steps(&mut record, &compiled)?;
    analyses(&mut record, &compiled)?;
    errors(&mut record, &compiled, &wrong)?;
    record.line("end");
    Ok(record.0)
}

/// Where the models are.
#[must_use]
pub fn directory() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bindings/scenario")
}

#[allow(dead_code, reason = "a test includes this file for `compute`")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(file) = std::env::args_os().nth(1) else {
        return Err("name the file to write".into());
    };
    let text = compute(&directory()).map_err(|error: Error| error.to_string())?;
    if let Some(parent) = Path::new(&file).parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(std::fs::write(file, text)?)
}
