//! The scenario that every language computes; `bindings/scenario/README.md`
//! describes it.
//!
//! ```text
//! cargo run -p rustscape --example scenario -- FILE
//! ```

use std::fmt::Write as _;
use std::path::Path;

use rustscape::HostError;
use rustscape::analysis::{Design, Distribution, FitOptions, Measurement, Unknown};
use rustscape::session::{
    Analysis, CompileOptions, CompiledModel, DigitalOptions, Error, HostFunction, InputFunction,
    Matrix, ModelMessage, Options, Outcome, Project, SampleOutcome, Simulation, SweepOptions,
    level, sample_failed,
};
use rustscape::solver::{Progress, Trim};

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

    fn matrices(&mut self, all: &[(&str, &Matrix)]) {
        for (name, matrix) in all {
            self.column(name, &matrix.values);
        }
    }

    fn ended(&mut self, progress: Progress, time: f64) {
        let name = match progress {
            Progress::Reached => "reached",
            Progress::Paused => "paused",
            Progress::Finished => "finished",
            Progress::Cancelled => "cancelled",
        };
        self.text("ended", name);
        self.value("time", time);
    }

    fn messages(&mut self, messages: &[ModelMessage]) {
        for own in messages {
            self.value("message.time", own.time);
            let text = own.text.trim_end_matches('\n');
            self.text("message", &format!("{} {text}", level(own.level)));
        }
    }

    /// The number that an error carries.
    fn original(&mut self, error: &Error) {
        self.text("original", &error.original::<i32>().map_or(0, |own| *own).to_string());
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
    let run = pattern(compiled)?;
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

/// The pattern of the sections from `rest` on.
fn pattern(compiled: &CompiledModel) -> Outcome<Simulation> {
    let mut run = compiled.simulate(&Options { stop: 100.0, ..options() })?;
    run.set("draw", 1.8, Some("kW"))?;
    Ok(run)
}

/// Sections `trim`, `state-space` and `descriptor`.
fn matrices(record: &mut Record, run: &Simulation) -> Outcome<()> {
    let request = Trim::default().fix("T", 330.0).free_within("draw", 0.0, 2000.0);
    let point = run.trim(&request)?.simulation;
    record.section("trim");
    record.value("draw", point.value("draw", None)?);
    record.value("loss", point.value("loss", None)?);

    let linear = point.linearise(&["draw", "room"], &["T", "loss"])?;
    let space = linear.state_space()?;
    record.section("state-space");
    record.matrices(&[("a", &space.a), ("b", &space.b), ("c", &space.c), ("d", &space.d)]);
    for (real, imaginary) in linear.zeros("loss", "room")? {
        record.value("zero.real", real);
        record.value("zero.imaginary", imaginary);
    }
    let own = linear.descriptor()?;
    record.section("descriptor");
    record.matrices(&[("e", &own.e), ("a", &own.a), ("b", &own.b), ("c", &own.c), ("d", &own.d)]);
    Ok(())
}

/// Sections `random` and `study`.
fn studies(record: &mut Record, run: &Simulation) -> Outcome<()> {
    let conductance = Distribution::normal(5.0, 1.0).within(4.0, 6.0);
    let taken = Distribution::uniform(1000.0, 1500.0);
    let design = Design::random(7, 6, &[("G", conductance), ("draw", taken)]);
    let samples = run.sweep(&design, &["T"], &SweepOptions { threads: 2, ..Default::default() })?;
    record.section("random");
    for (position, name) in ["G", "draw"].into_iter().enumerate() {
        let tried = samples.iter().map(|sample| sample.values[position].1);
        record.column(name, &tried.collect::<Vec<_>>());
    }
    let ends = samples.iter().filter_map(|sample| Some(sample.done()?.outputs[0]));
    record.column("T", &ends.collect::<Vec<_>>());

    let rows = vec![vec![5.0, 1800.0], vec![8.0, 1700.0], vec![10.0, 1600.0]];
    let design = Design::list(&["G", "draw"], rows);
    let samples = run.sweep_with(&design, &SweepOptions::default(), |own| {
        if own.value("G", None)?.total_cmp(&8.0).is_eq() {
            return Err(sample_failed(HostError::new("no such wall", 42_i32), own.time()));
        }
        let rest = own.operating_point()?.simulation;
        Ok((rest.value("T", None)?, rest.value("loss", None)?))
    })?;
    let done: Vec<(f64, f64)> = samples.iter().filter_map(|own| own.done().copied()).collect();
    record.section("study");
    record.column("T", &done.iter().map(|own| own.0).collect::<Vec<_>>());
    record.column("loss", &done.iter().map(|own| own.1).collect::<Vec<_>>());
    for sample in &samples {
        if let SampleOutcome::Failed(error) = &sample.outcome {
            record.original(error);
        }
    }
    Ok(())
}

/// Section `equation-function`.
fn sail(record: &mut Record, directory: &Path) -> Outcome<()> {
    let mut project = Project::open(directory.join("sail.scape"))?;
    project.add_function("push", &["s", "m/s"], "m/s")?;
    let compiled = project.model(None, &[])?.compile(&CompileOptions::default())?;
    let own = Options { stop: 4.0, rtol: 1e-7, atol: 1e-10, ..Options::default() };
    let mut run = compiled.simulate(&own)?;
    let push = |own: &[f64]| {
        if own[0] > 3.0 {
            Err(HostError::new("no wind", 42_i32))
        } else {
            Ok(3.0 * own[1] - own[0])
        }
    };
    run.set_function("push", HostFunction::new(push))?;
    run.advance_to(2.0)?;
    record.section("equation-function");
    record.value("v", run.value("v", None)?);
    if let Err(error) = run.run() {
        record.text("code", error.code());
        record.original(&error);
        record.value("time", error.time().unwrap_or(f64::NAN));
    }
    let results = run.results();
    record.column("time", results.times()?);
    record.column("v", results.column("v")?);
    Ok(())
}

/// Sections `verilog-a`, `noise` and `stimulated`.
fn bench(record: &mut Record, directory: &Path) -> Outcome<()> {
    const OUTPUT: &str = "stage.b.v";
    let mut project = Project::open(directory.join("bench.scape"))?;
    project.add_verilog(directory.join("filter.va"))?;
    let compiled = project.model(None, &[])?.compile(&CompileOptions::default())?;
    let own = Options { stop: 0.01, record: vec![OUTPUT.into()], ..Options::default() };
    let mut run = compiled.simulate(&own)?;
    record.section("verilog-a");
    for _ in 0..2 {
        let progress = run.run()?;
        record.ended(progress, run.time());
    }
    run.finish()?;
    record.messages(&run.take_messages());
    let results = run.results();
    record.column("time", results.times()?);
    record.column(OUTPUT, results.column(OUTPUT)?);

    let run = compiled.simulate(&own)?;
    let point = run.operating_point_for(Analysis::Noise)?.simulation;
    let noise = point.noise(OUTPUT, None, &[1.0, 100.0, 10000.0])?;
    record.section("noise");
    record.column("density", &noise.density);
    for (source, own) in noise.sources.iter().zip(noise.contributions.values.chunks(3)) {
        record.column(&source.label, own);
    }
    let total = point.noise_total(OUTPUT, 1.0, 1000.0)?;
    record.value("rms", total.rms);
    record.column("powers", &total.powers);

    let point = run.operating_point_for(Analysis::Frequency)?.simulation;
    let found = point.stimulated(OUTPUT, "ac", &[0.0, 100.0])?;
    record.section("stimulated");
    record.column("real", &found.real);
    record.column("imaginary", &found.imaginary);
    Ok(())
}

/// Section `digital`.
fn counter(record: &mut Record, directory: &Path) -> Outcome<()> {
    let model = Project::open(directory.join("counter.v"))?.digital(None, &[("LAST", "6")])?;
    let own = DigitalOptions {
        stop: Some(60e-9),
        record: vec!["counter.*".into()],
        ..DigitalOptions::default()
    };
    let mut run = model.simulate(&own)?;
    run.set("counter.enable", 1.0)?;
    record.section("digital");
    for _ in 0..2 {
        let progress = run.run()?;
        record.ended(progress, run.time());
    }
    record.messages(&run.take_messages());
    let trace = run.trace("counter.count")?;
    record.column("time", &trace.times);
    record.column("count", &trace.values);
    record.text("count", trace.bits.last().map_or("-", String::as_str));
    run.set("counter.enable", 0.0)?;
    run.set_bits("counter.bus", "01xz")?;
    run.advance_by(0.0)?;
    record.text("bus", &run.bits("counter.bus")?);
    record.text("level", &run.bits("counter.level")?);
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
    let run = pattern(&compiled)?;
    matrices(&mut record, &run)?;
    studies(&mut record, &run)?;
    sail(&mut record, directory)?;
    bench(&mut record, directory)?;
    counter(&mut record, directory)?;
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
