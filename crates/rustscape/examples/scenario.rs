//! The scenario that every language computes; `bindings/scenario/README.md`
//! describes it.
//!
//! ```text
//! cargo run -p rustscape --example scenario -- FILE
//! ```

use std::fmt::Write as _;
use std::path::Path;

use rustscape::analysis::{Design, Distribution, FitOptions, Measurement, Unknown};
use rustscape::results::ExportUnits;
use rustscape::rf::{
    Beyond, Complex, LineOptions, NoiseParameters, RationalOptions, Stability, Substrate,
};
use rustscape::session::{
    Analysis, Assembly, AssemblyOptions, CompileOptions, CompiledModel, Computed, Coverage,
    DesignCase, DesignParameter, DesignProblem, DesignStudy, DigitalOptions, Edge, End, Ending,
    Error, Explanation, FaultStudy, Goal, HostFunction, InputFunction, JointChoice, Limit,
    LineLosses, Link, Matrix, Measure, MixedOptions, ModelMessage, Netlist, NetlistOptions,
    OptimiseOptions, Optimum, Options, Outcome, Over, Part, Project, RadioFile, RadioLine,
    RadioNetwork, RadioOptions, RangeEnd, Reading, SampleOutcome, Simulation, SteadyDrive,
    SteadyRequest, SteadyShare, SteadyState, SweepOptions, TimeModel, Watch, WatchOptions, Way,
    Written, dialect, hertz, level, read_changes, sample_failed, write_changes, write_options,
};
use rustscape::solver::{Progress, Trim};
use rustscape::{Diagnostic, HostError};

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

    fn written(&mut self, messages: Vec<Written>) {
        for own in messages {
            self.value("message.time", own.time);
            self.text("message", &format!("{} {}", level(own.level), own.text.trim_end()));
        }
    }

    /// When pins changed, and to what.
    fn edges(&mut self, edges: &[Edge]) {
        for own in edges {
            let level = i32::from(own.level);
            self.text("edge", &format!("{} {} {level}", own.pin, own.time));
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

/// Section `mixed`.
fn charge(record: &mut Record, directory: &Path) -> Outcome<()> {
    let options = MixedOptions {
        links: vec![
            Link::new(End::pin("go"), End::net("charge.go")),
            Link::new(End::threshold("out.V", 2.5), End::pin("half")),
        ],
        ..MixedOptions::default()
    };
    let project = Project::open(directory.join("charge.vams"))?;
    let model = project.mixed(None, &[("r1.r", "1900")], &options)?;
    record.section("mixed");
    for own in model.converters() {
        record.text("converter", &format!("{} {} {}", own.path, own.module, own.above));
    }
    record.text("pins", &model.pins().join(" "));
    let own = Options {
        stop: 8e-3,
        rtol: 1e-8,
        atol: 1e-10,
        record: vec!["out.V".into()],
        ..Options::default()
    };
    let mut run = model.simulate(&own)?;
    run.record_digital(&["charge.*".into()], &[])?;
    let rise = Edge { time: 1_000_000_000, pin: 0, level: true };
    let mut seen = run.exchange(&[rise], 2_000_000_000)?;
    record.written(run.take_messages());
    let snapshot = run.snapshot();
    seen.extend(run.exchange(&[], 6_000_000_000)?);
    record.edges(&seen);
    record.value("out.V", run.analog().value("out.V", None)?);
    record.value("changes", run.digital_value("charge.changes")?);
    run.restore(&snapshot)?;
    let fall = Edge { time: 2_500_000_000, pin: 0, level: false };
    record.edges(&run.exchange(&[fall], 5_000_000_000)?);
    let progress = run.run()?;
    record.ended(progress, run.time());
    record.written(run.take_messages());
    let results = run.results();
    record.column("time", results.times()?);
    record.column("out.V", results.column("out.V")?);
    let trace = run.trace("charge.go")?;
    record.column("go.time", &trace.times);
    record.text("go", &trace.bits.join(" "));
    record.text("level", if run.level(1) == Some(true) { "1" } else { "0" });
    Ok(())
}

/// Section `coupled`.
fn relay(record: &mut Record, directory: &Path) -> Outcome<()> {
    let digital = Project::open(directory.join("relay.v"))?.digital(None, &[])?;
    let model = Project::open(directory.join("lag.scape"))?.model(None, &[])?;
    let links = [
        Link::new(End::net("relay.on"), End::levels("u", 0.0, 1.0)),
        Link::new(End::hysteresis("v", 0.6, 0.4), End::net("relay.high")),
        Link::new(End::net("relay.on"), End::pin("on")),
    ];
    let model = model.coupled(Some(&digital), &links, &CompileOptions::default())?;
    let own = Options { stop: 3e-3, rtol: 1e-8, atol: 1e-10, ..Options::default() };
    let mut run = model.simulate(&own)?;
    record.section("coupled");
    record.edges(&run.exchange(&[], 2_000_000_000)?);
    record.value("v", run.analog().value("v", None)?);
    record.value("switched", run.digital_value("relay.switched")?);
    run.set_digital_bits("relay.on", "0")?;
    run.advance_by(1e-4)?;
    record.value("v.later", run.analog().value("v", None)?);
    record.text("on", &run.digital_bits("relay.on")?);
    Ok(())
}

/// Section `netlist`.
fn filter(record: &mut Record, directory: &Path) -> Outcome<()> {
    let options = NetlistOptions {
        dialect: dialect("ltspice")?,
        parameters: vec![("c".into(), "2u".into())],
        ..NetlistOptions::default()
    };
    let netlist = Netlist::open(directory.join("filter.cir"), &options)?;
    record.section("netlist");
    for analysis in netlist.analyses() {
        let name = analysis.name();
        record.text("analysis", name);
        let own = Options { record: vec!["out.v".into()], ..netlist.options(analysis) };
        match netlist.run(analysis, &own)? {
            Computed::Table(table) => {
                for column in &table.columns {
                    record.column(&format!("{name}.{}", column.name), &column.values);
                }
            }
            Computed::Run(results) => {
                record.column(&format!("{name}.time"), results.times()?);
                record.column(&format!("{name}.out.v"), results.column("out.v")?);
            }
            _ => {}
        }
    }
    Ok(())
}

/// Sections `robot` and `simulator-value`.
fn parts(record: &mut Record, directory: &Path) -> Outcome<()> {
    let mut project = Project::open(directory.join("swing.scape"))?;
    project.add_robot(directory.join("arm.urdf"))?;
    let model = project.model(None, &[])?.compile(&CompileOptions::default())?;
    let own = Options { stop: 2.0, record: vec!["robot.hinge.q".into()], ..Options::default() };
    let mut run = model.simulate(&own)?;
    run.run()?;
    record.section("robot");
    record.column("time", run.results().times()?);
    record.column("robot.hinge.q", run.results().column("robot.hinge.q")?);

    let mut project = Project::open(directory.join("probe.scape"))?;
    project.add_verilog(directory.join("leak.va"))?;
    project.set_simulator_value("gmin", 0.001);
    let model = project.model(None, &[])?.compile(&CompileOptions::default())?;
    let mut run = model.simulate(&Options::default())?;
    run.start()?;
    record.section("simulator-value");
    record.value("source.i", run.value("source.i", None)?);
    Ok(())
}

/// Section `phasor`.
fn feeder(record: &mut Record, directory: &Path) -> Outcome<()> {
    let mut options = CompileOptions::default();
    options.set_phasor(Some(hertz("50 Hz")?), vec!["theta".into()])?;
    let model = Project::open(directory.join("feeder.scape"))?.model(None, &[])?;
    let mut run = model.compile(&options)?.simulate(&Options::until(0.5))?;
    run.run()?;
    let results = run.results();
    record.section("phasor");
    record.column("time", results.times()?);
    for name in ["i.re", "T", "P"] {
        record.column(name, results.column(name)?);
    }
    record.column("amplitude", &results.amplitude("i", Some("mA"))?);
    record.column("phase", &results.phase("i")?);
    let times = [0.0, 0.001, 0.25, 0.5];
    record.column("waveform", &results.waveform("i", &times, Some("mA"))?);
    record.value("frequency", results.phasor_frequency().unwrap_or(0.0));
    Ok(())
}

/// Section `mechanism`.
fn reach(record: &mut Record, directory: &Path) -> Outcome<()> {
    let model = Project::open(directory.join("reach"))?.model(Some("reach"), &[])?;
    let own = Options { stop: 1.0, record: vec!["arm.**".into()], ..Options::default() };
    let mut run = model.compile(&CompileOptions::default())?.simulate(&own)?;
    run.run()?;
    let results = run.results();
    record.section("mechanism");
    record.column("time", results.times()?);
    for name in ["arm.shoulder.q", "arm.elbow.effort", "arm.bearing.fz"] {
        record.column(name, results.column(name)?);
    }
    record.value("arm.tip.x", run.value("arm.tip.x", Some("mm"))?);
    Ok(())
}

/// Runs the motor with a text of the arm.
fn drive(record: &mut Record, folder: &Path, text: &str) -> Outcome<()> {
    let mut project = Project::open(folder)?;
    project.add_text(folder.join("arm.scape").to_string_lossy(), text);
    let name = "arm.shoulder.w";
    let own = Options { stop: 0.3, record: vec![name.into()], ..Options::default() };
    let compiled = project.model(Some("drive"), &[])?.compile(&CompileOptions::default())?;
    let mut run = compiled.simulate(&own)?;
    run.run()?;
    let results = run.results();
    record.column("time", results.times()?);
    record.column(name, results.column(name)?);
    Ok(())
}

/// Section `assembly`.
fn assembly(record: &mut Record, directory: &Path) -> Outcome<()> {
    let folder = directory.join("robot");
    let own = Assembly::open(folder.join("arm.step"))?;
    let options = AssemblyOptions {
        name: Some("arm".into()),
        masses: vec![("weight#1".into(), "5 g".into())],
        ..AssemblyOptions::with_density(2700.0)
    };
    record.section("assembly");
    for part in own.parts(&options)? {
        record.text("part", &part.name);
        record.value("volume", part.volume.map_or(0.0, |own| own.0));
        if let Some(mass) = part.mass {
            record.value("mass", mass.mass);
            record.column("centre", &mass.centre);
            record.column("inertia", &mass.inertia.concat());
        }
    }
    for feature in own.features(Some("arm"))? {
        record.text("feature", feature.kind.word());
        record.column("position", &feature.frame.position);
    }
    for joint in own.joints() {
        let (clear, [first, second]) = (i32::from(joint.clear), &joint.bodies);
        let text = format!("{} {} {clear} {first} {second}", joint.kind, joint.confidence);
        record.text("joint", &text);
        record.column("position", &joint.position);
        record.column("axis", &joint.axis);
    }
    let text = own.write(&options)?.text;
    let joints = [
        JointChoice::new(0).named("shoulder"),
        JointChoice::new(1).of_kind("fixed"),
        JointChoice::new(2).named("far_seat").of_kind("fixed"),
    ];
    let text = own.accept(&text, &joints, Some("stand"))?.text;
    text.lines().for_each(|line| record.text("line", line));
    drive(record, &folder, &text)?;

    let newer = Assembly::open(folder.join("arm_new.step"))?;
    let options = AssemblyOptions { file: Some("arm_new.step".into()), ..Default::default() };
    let found = newer.update(&text, &options)?;
    record.section("assembly-update");
    for change in &found.changes {
        record.text("change", &format!("{} {}", change.kind, change.bodies.join(" ")));
    }
    found.text.lines().for_each(|line| record.text("line", line));
    drive(record, &folder, &found.text)
}

/// Section `watch`.
fn watched(record: &mut Record, directory: &Path) -> Outcome<()> {
    let model = Project::open(directory.join("reach"))?.model(Some("reach"), &[])?;
    let compiled = model.compile(&CompileOptions::adjustable(&["winding.R"]))?;
    let own = Options { stop: 1.0, record: vec!["arm.shoulder.q".into()], ..Options::default() };
    let mut run = compiled.simulate(&own)?;
    let mut watch = run.watch(&WatchOptions::of(&["arm.tip.x"]))?;
    record.section("watch");
    watch.bodies().iter().for_each(|own| record.text("body", own));
    let show = |record: &mut Record, watch: &mut Watch| {
        let picture = watch.latest().expect("a run that rests has a picture");
        record.value("time", picture.time);
        record.column("values", &picture.values);
        let places = picture.places.iter();
        let places: Vec<f64> =
            places.flat_map(|own| own.position.into_iter().chain(own.turn)).collect();
        record.column("places", &places);
    };
    while run.advance_for(0.5, 0.0)?.is_none() {}
    show(record, &mut watch);
    watch.set("winding.R", 0.01, Some("kOhm"))?;
    while run.advance_for(1.0, 0.0)?.is_none() {}
    show(record, &mut watch);
    for own in run.changes() {
        record.text("change", &own.name);
        record.value("change.time", own.time);
        record.value("change.value", own.value);
    }
    let mut again = compiled.simulate(&own)?;
    again.repeat(&read_changes(&write_changes(run.changes()))?)?;
    again.advance_to(0.5)?;
    again.advance_to(1.0)?;
    let results = again.results();
    record.column("time", results.times()?);
    record.column("arm.shoulder.q", results.column("arm.shoulder.q")?);
    Ok(())
}

/// Section `faults`.
fn faults(record: &mut Record, project: &Project, options: &Options) -> Outcome<()> {
    let chosen = [
        "lamp.worn(factor = 5, from = coil.i > {2, 'A'}, growth = 1 ms)",
        "open(coil.p, from = call)",
    ];
    let model = project.model_with_faults(Some("circuit"), &[], &chosen)?;
    record.section("faults");
    for own in model.stated_faults() {
        let text = format!("{} {} {}", own.name, i32::from(own.grows), own.description);
        record.text("fault", &text);
        for (name, value, _) in own.parameters {
            record.text("parameter", &format!("{name} {value}"));
        }
    }
    let mut run = model.compile(&CompileOptions::default())?.simulate(options)?;
    run.advance_to(5e-3)?;
    run.start_fault("open(coil.p)")?;
    run.advance_to(6e-3)?;
    run.end_fault("open(coil.p)")?;
    run.run()?;
    let results = run.results();
    record.column("time", results.times()?);
    record.column("coil.i", results.column("coil.i")?);
    for own in run.fault_changes() {
        record.text("change", &format!("{} {}", own.fault, i32::from(own.began)));
        record.value("change.time", own.time);
    }
    Ok(())
}

/// Section `fault-study`.
fn fault_study(record: &mut Record, project: &Project, options: Options) -> Outcome<()> {
    let cases = [
        "lamp.worn",
        "lamp.dark(from = 3 ms) + touch(lamp.p, lamp.n, from = 5 ms, until = 6 ms)",
        "lamp.broken(from = 1 ms)",
    ];
    let table = project.fault_study(&FaultStudy {
        component: Some("circuit".into()),
        cases: cases.map(String::from).to_vec(),
        outputs: vec!["coil.i".into(), "max(lamp.v)".into()],
        run: options,
        sweep: SweepOptions { threads: 2, ..SweepOptions::default() },
        ..FaultStudy::default()
    })?;
    record.section("fault-study");
    for own in &table.cases {
        record.text("case", &format!("{} {}", own.status(), own.faults));
        record.column("values", own.values().unwrap_or_default());
        if let Some(error) = own.error() {
            record.text("code", error.code());
        }
    }
    for line in table.to_csv(ExportUnits::Declared).lines() {
        record.text("csv", line);
    }
    Ok(())
}

/// A number, or -1 if there is none.
fn known(value: Option<f64>) -> f64 {
    value.unwrap_or(-1.0)
}

/// Everything about the best design.
fn optimum(record: &mut Record, found: &Optimum) {
    let ending = match found.ending {
        Ending::Complete => "complete",
        Ending::Settled => "settled",
        Ending::RunsUsed => "runs-used",
        _ => "stopped",
    };
    let (kind, count) = match found.coverage {
        Coverage::All(count) => ("all", count),
        Coverage::Each(count) => ("each", count),
        _ => ("searched", 0),
    };
    let Optimum { starts, reached, runs, failed, .. } = found;
    record.text("found", &format!("{ending} {kind} {count} {starts} {reached} {runs} {failed}"));
    for position in &found.conflict {
        record.text("conflict", &position.to_string());
    }
    let kept = |kept: bool| if kept { "kept" } else { "missed" };
    let readings = |all: &[Reading]| -> Vec<f64> {
        all.iter().flat_map(|own| [known(own.value), known(own.time)]).collect()
    };
    for design in &found.designs {
        record.text("design", kept(design.kept));
        for own in &design.parameters {
            let unit = if own.unit.is_empty() { "-" } else { &own.unit };
            let at = match own.at {
                Some(RangeEnd::Lower) => "lowest",
                Some(RangeEnd::Upper) => "highest",
                None => "-",
            };
            let part = own.part.as_deref().unwrap_or("-");
            record.text("parameter", &format!("{} {unit} {part} {at}", own.name));
            record.value("value", own.value);
            record.column("slopes", &own.slopes);
            for other in &own.neighbours {
                let part = other.part.as_deref().unwrap_or("-");
                record.text("neighbour", &format!("{part} {}", kept(other.kept)));
                record.value("value", other.value);
                record.column("goals", &other.goals);
            }
        }
        for own in &design.goals {
            let case = own.case.map_or("mean".to_owned(), |case| case.to_string());
            record.text("goal", &case);
            record.value("value", known(own.value));
            record.column("readings", &readings(&own.readings));
        }
        for own in &design.limits {
            record.text("limit", &own.text);
            let decides = if own.decides { "decides" } else { "-" };
            record.text("state", &format!("{} {decides} {}", kept(own.kept), own.case));
            record.value("margin", known(own.margin));
            record.value("price", known(own.price));
            record.column("readings", &readings(&own.readings));
        }
    }
    for own in &found.failures {
        let code = own.errors.first().and_then(|own| own.code.as_deref());
        record.text("failure", &format!("{} {}", own.case, code.unwrap_or("-")));
        record.column("values", &own.values);
    }
    for own in &found.notes {
        record.text("note", own.code.as_deref().unwrap_or("-"));
    }
}

/// Sections `design`, `design-curve` and `design-conflict`.
fn designs(record: &mut Record, directory: &Path) -> Outcome<()> {
    let project = Project::open(directory.join("lift.scape"))?;
    let options = Options { stop: 1.0, rtol: 1e-8, atol: 1e-10, ..Options::default() };
    let compiled = project.model(None, &[])?.compile(&CompileOptions::adjustable(&[
        "damping",
        "stiffness",
        "load",
    ]))?;
    let run = compiled.simulate(&options)?;
    let mut problem = DesignProblem::new(
        vec![
            DesignParameter::between("damping", 1.0, 40.0).from(10.0),
            DesignParameter::list("stiffness", &[50.0, 100.0, 200.0]),
        ],
        Goal::small(Measure::reaches("x", 0.9)),
    )
    .subject_to(Limit::at_most(Measure::largest("x"), 1.05))
    .subject_to(Limit::at_most(Measure::end("v"), 0.2).within(0.001).only_in("heavy"))
    .subject_to(Limit::between(Measure::integral("v"), 0.9, 1.1))
    .in_case(DesignCase::new("light", &[("load", 1.0)]))
    .in_case(DesignCase::new("heavy", &[("load", 1.5)]));
    let search = OptimiseOptions { starts: 2, seed: 3, threads: 2, ..OptimiseOptions::default() };
    record.section("design");
    optimum(record, &run.optimise(&problem, &search)?);

    let study = DesignStudy {
        component: Some("lift".into()),
        overrides: vec![("lag".into(), "4 ms".into())],
        problem: DesignProblem::new(
            vec![
                DesignParameter::whole("filters", 2, 3),
                DesignParameter::list("damping", &[10.0, 15.0, 25.0]),
                DesignParameter::parts(
                    "motor",
                    vec![
                        Part::new("broken", &[("price", -1.0)]),
                        Part::new("small", &[("price", 1.0)]).with("strength", "1"),
                        Part::new("big", &[("price", 2.0)]).with("strength", "2.5"),
                    ],
                ),
            ],
            Goal::small(Measure::end("cost")),
        )
        .and(Goal::small(Measure::reaches_from("x", 0.9, Way::Rising)))
        .subject_to(Limit::at_most(Measure::largest("x"), 1.05))
        .subject_to(Limit::at_most(Measure::end("noise"), 1.5)),
        run: options,
        search: OptimiseOptions { points: 4, threads: 2, ..OptimiseOptions::default() },
        ..DesignStudy::default()
    };
    record.section("design-curve");
    optimum(record, &project.optimise(&study)?);

    problem.parameters = vec![DesignParameter::between("damping", 1.0, 3.0)];
    problem.goals = vec![Goal::large(Measure::mean("x")).over(Over::Mean)];
    record.section("design-conflict");
    optimum(record, &run.optimise(&problem, &search)?);
    Ok(())
}

/// Only the sections about designs, for a language without the others.
///
/// # Errors
///
/// Fails if something that should work does not.
#[allow(dead_code, reason = "the test of the command includes this file for it")]
pub fn only_designs(directory: &Path) -> Outcome<String> {
    let mut record = Record(String::new());
    designs(&mut record, directory)?;
    Ok(record.0)
}

/// An answer about a run.
fn answer(record: &mut Record, own: &Explanation) {
    let word = |text: &str| if text.is_empty() { "-".to_owned() } else { text.to_owned() };
    let known = |value: f64| if value.is_nan() { -1.0 } else { value };
    let (doubtful, solved) = (u8::from(own.doubtful), u8::from(own.solved));
    let determination = word(&own.determination);
    record.text("answer", &format!("{} {determination} {doubtful} {solved}", own.question));
    record.value("from", own.from);
    record.value("to", own.to);
    record.value("before", known(own.before));
    record.value("after", own.after);
    record.value("remainder", own.remainder);
    for own in &own.reasons {
        let (component, name) = (word(&own.component), word(&own.name));
        let place = format!("{} {}", own.line, own.column);
        let head = format!("{} {} {}", own.level, own.kind, own.count);
        record.text("reason", &format!("{head} {place} {component} {name}"));
        record.value("value", known(own.value));
        record.value("time", known(own.time));
        for name in &own.variables {
            record.text("variable", name);
        }
    }
}

fn why(record: &mut Record, compiled: &CompiledModel) -> Outcome<()> {
    let mut run = compiled.simulate(&Options { stop: 200.0, ..options() })?;
    run.set("draw", 1500.0, None)?;
    run.advance_to(60.0)?;
    run.set("G", 7.0, None)?;
    run.advance_to(120.0)?;
    run.set("draw", 400.0, None)?;
    run.run()?;
    answers(record, &run)
}

fn answers(record: &mut Record, run: &Simulation) -> Outcome<()> {
    record.section("why");
    answer(record, &(&run.explain_value("T", 200.0)?).into());
    answer(record, &(&run.explain_value("loss", 100.0)?).into());
    answer(record, &(&run.explain_change("T", 50.0, 200.0)?).into());
    answer(record, &(&run.explain_slow(100.0, 200.0)?).into());
    Ok(())
}

/// Writes complex numbers as two columns.
fn complex(record: &mut Record, name: &str, own: &[Complex]) {
    record.column(&format!("{name}.real"), &own.iter().map(|own| own.re).collect::<Vec<_>>());
    let imaginary: Vec<_> = own.iter().map(|own| own.im).collect();
    record.column(&format!("{name}.imaginary"), &imaginary);
}

fn lines(record: &mut Record, text: &str) {
    for line in text.lines().filter(|line| !line.is_empty()) {
        record.text("line", line);
    }
}

fn codes(record: &mut Record, warnings: &[Diagnostic]) {
    for own in warnings {
        record.text("warning", own.code.as_deref().unwrap_or("-"));
    }
}

fn over_time(record: &mut Record, own: &TimeModel) {
    lines(record, &own.text);
    record.value("error", own.error);
    record.value("worst", own.worst);
    record.value("states", f64::from(u32::try_from(own.states).unwrap()));
    record.column("delays", &own.delays);
}

fn radio(record: &mut Record, directory: &Path) -> Outcome<()> {
    let file = RadioNetwork::open(directory.join("radio/filter.s2p"))?;
    let project = Project::open(directory.join("radio"))?;
    let model = project.model(Some("front"), &[])?.compile(&CompileOptions::default())?;
    let run = model.simulate(&Options::until(1.0))?.operating_point()?.simulation;
    let filter =
        RadioFile { beyond: Beyond::Hold, ..RadioFile::new("filter", file.touchstone().clone()) };
    let options = RadioOptions {
        files: vec![filter],
        noise: true,
        temperature: 300.0,
        temperatures: [("amplifier.entry".into(), 77.0)].into(),
        group_delay: true,
    };
    let own = run.radio_network(&[0.5e9, 1.25e9, 3e9, 5e9], &options)?;
    record.section("radio");
    for port in own.ports() {
        record.text("port", port);
    }
    complex(record, "references", own.references());
    for to in 1..=2 {
        for from in 1..=2 {
            complex(record, "S", &own.element("S", to, from)?);
        }
    }
    record.column("decibels", &own.decibels(2, 1)?);
    record.column("delay", &own.group_delay(2, 1)?);
    record.column("gains", &own.largest_gains());
    let all = own.stability()?;
    let mut column = |name: &str, pick: fn(&Stability) -> f64| {
        record.column(name, &all.iter().map(pick).collect::<Vec<_>>());
    };
    column("k", |own| own.k);
    column("delta", |own| own.delta);
    column("mu", |own| own.mu);
    column("mu_source", |own| own.mu_source);
    column("available", |own| own.available_gain.unwrap_or(-1.0));
    column("stable", |own| own.stable_gain);
    let all: Vec<_> = own.noise(2, 1)?.into_iter().map(|own| own.parameters).collect();
    let mut column = |name: &str, pick: fn(&NoiseParameters) -> f64| {
        record.column(name, &all.iter().map(pick).collect::<Vec<_>>());
    };
    column("figure", NoiseParameters::figure);
    column("minimum_figure", NoiseParameters::minimum_figure);
    column("minimum", |own| own.minimum);
    complex(record, "best", &all.iter().map(|own| own.best_source).collect::<Vec<_>>());
    let resistance: Vec<_> = all.iter().map(NoiseParameters::resistance).collect();
    record.column("resistance", &resistance);
    codes(record, own.warnings());
    complex(record, "Y", &own.element("Y", 1, 2)?);
    let options = write_options(Some("2"), None, Some("MA"), Some("MHz"), Some(9))?;
    lines(record, &own.text(&options)?);
    let other = own.renormalised(&[Complex::new(60.0, 10.0)])?;
    complex(record, "other", &other.element("S", 2, 1)?);
    complex(record, "chain", &file.then(&file)?.element("S", 2, 1)?);
    record.text("error", own.element("S", 3, 1).err().as_ref().map_or("-", Error::code));

    record.section("network-file");
    let options = RationalOptions { error: 0.001, poles: 12, ..RationalOptions::default() };
    over_time(record, &file.over_time("filter", &options)?);
    Ok(())
}

fn waves(record: &mut Record, line: &RadioLine, frequency: f64) -> Outcome<()> {
    for own in line.waves(frequency)? {
        let all = [own.impedance, own.permittivity, own.conductor, own.dielectric, own.wavelength];
        record.column("wave", &all);
    }
    Ok(())
}

fn strips(record: &mut Record) -> Outcome<()> {
    record.section("line");
    let board = Substrate {
        permittivity: 4.3,
        height: 0.0016,
        thickness: 35e-6,
        loss_tangent: 0.02,
        conductivity: 5.8e7,
        roughness: 1e-6,
    };
    let strip = RadioLine::with_impedances("microstrip", &board, &[50.0], 2e9)?;
    record.value("width", strip.width().unwrap_or(-1.0));
    record.value("open_end", strip.open_end().unwrap_or(-1.0));
    waves(record, &strip, 2e9)?;
    let network = strip.network(0.03, &[1e9, 2e9, 20e9], &[50.0.into(), 75.0.into()])?;
    complex(record, "S", &network.element("S", 1, 1)?);
    complex(record, "S", &network.element("S", 2, 1)?);
    codes(record, &strip.warnings(0.1e9, 50e9));
    let options = LineOptions { highest: 10e9, error: 0.002, poles: 20 };
    over_time(record, &strip.over_time("strip", 0.03, Some(2e9), &options)?);

    let board = Substrate::new(2.2, 0.001);
    let pair = RadioLine::on_board("coupled-stripline", &board, 0.001, Some(0.0003))?;
    waves(record, &pair, 2e9)?;
    let losses = LineLosses {
        resistance: 5.0,
        skin: 0.001,
        conductance: 0.0001,
        loss_tangent: 0.01,
        frequency: 2e9,
    };
    let pair = RadioLine::new(&[60.0, 42.0], &[3.2, 2.8], &losses)?;
    waves(record, &pair, 1e9)?;
    let network = pair.network(0.1, &[1e9], &[50.0.into()])?;
    complex(record, "S", &network.element("S", 4, 1)?);
    Ok(())
}

fn share(record: &mut Record, name: &str, own: Option<&SteadyShare>) {
    record.value(name, own.map_or(-1.0, |own| own.value));
    let variable = own.map(|own| own.variable.as_str()).filter(|own| !own.is_empty());
    record.text(name, variable.unwrap_or("-"));
}

fn spectrum(record: &mut Record, state: &SteadyState, name: &str, unit: &str) -> Outcome<()> {
    let all = state.spectrum(name, (!unit.is_empty()).then_some(unit))?;
    complex(record, "spectrum", &all.iter().map(|own| own.amplitude).collect::<Vec<_>>());
    Ok(())
}

fn repeating(record: &mut Record, directory: &Path) -> Outcome<()> {
    let project = Project::open(directory.join("radio"))?;
    let load = |name: &str| -> Outcome<Simulation> {
        let model = project.model(Some(name), &[])?.compile(&CompileOptions::default())?;
        model.simulate(&Options::until(1.0))
    };
    let run = load("mixer")?;
    let request = SteadyRequest {
        harmonics: vec![5],
        order: Some(6),
        tolerance: 1e-10,
        drives: vec![
            SteadyDrive {
                input: "signal".into(),
                amplitude: 0.01,
                frequency: 1e9,
                phase: 0.0,
                mean: 0.0,
            },
            SteadyDrive {
                input: "carrier".into(),
                amplitude: 0.5,
                frequency: 1.1e9,
                phase: 0.25,
                mean: 0.02,
            },
        ],
        ..SteadyRequest::new(&[1e9, 1.1e9])
    };
    let state = run.steady_state(&request)?;
    record.section("periodic");
    record.column("tones", &state.tones());
    let products = state.products();
    for (name, k) in [("a", 0), ("b", 1)] {
        let list: Vec<_> = products.iter().map(|own| f64::from(own.0[k])).collect();
        record.column(name, &list);
    }
    record.column("frequency", &products.iter().map(|own| own.1).collect::<Vec<_>>());
    record.text("unit", &state.unit("output.v")?);
    spectrum(record, &state, "output.v", "mV")?;
    let own = state.amplitude("output.v", [-1, 2], None)?;
    record.value("amplitude.real", own.re);
    record.value("amplitude.imaginary", own.im);
    record.value("value", state.value("output.v", 1e-10, None)?);
    let (times, values) = state.waveform("output.v", 7, None)?;
    record.column("times", &times);
    record.column("values", &values);
    let power = state.power("output.v", "output.i")?;
    record.column("power", &power.iter().map(|own| own.power).collect::<Vec<_>>());
    let own = state.gain(("output.v", [-1, 2]), ("signal", [1, 0]))?;
    record.value("gain.real", own.re);
    record.value("gain.imaginary", own.im);
    let own = state.accuracy();
    share(record, "omitted", own.omitted.as_ref());
    share(record, "truncation", own.truncation.as_ref());
    share(record, "aliasing", own.aliasing.as_ref());
    share(record, "highest", Some(&own.highest));
    record.value("residual", own.residual);
    codes(record, &state.warnings());
    let own = run.follow_steady(&state, 2)?;
    share(record, "first", Some(&own.first));
    share(record, "last", Some(&own.last));
    record.text("error", state.unit("nothing").err().as_ref().map_or("-", Error::code));

    let request = SteadyRequest { oscillation: Some("x".into()), ..SteadyRequest::new(&[150e3]) };
    let state = load("beat")?.steady_state(&request)?;
    record.column("tones", &state.tones());
    spectrum(record, &state, "x", "")
}

fn boiler(directory: &Path) -> Outcome<CompiledModel> {
    let project = Project::open(directory.join("boiler.scape"))?;
    let model = project.model(None, &[("C", "8 kJ/K")])?;
    model.compile(&CompileOptions::adjustable(&["G"]))
}

/// Computes the section about reasons for a run with a list of changes, to compare it
/// with the command. Such a run can choose other steps than one that a program ends
/// at each change.
///
/// # Errors
///
/// Fails if something that should work does not.
#[allow(dead_code, reason = "the test of the command includes this file for it")]
pub fn only_why(directory: &Path, changes: &str) -> Outcome<String> {
    let mut run = boiler(directory)?.simulate(&Options { stop: 200.0, ..options() })?;
    run.set("draw", 1500.0, None)?;
    run.repeat(&read_changes(changes)?)?;
    run.run()?;
    let mut record = Record(String::new());
    answers(&mut record, &run)?;
    Ok(record.0)
}

/// Computes everything and returns the text of the file.
///
/// # Errors
///
/// Fails if something that should work does not.
pub fn compute(directory: &Path) -> Outcome<String> {
    let compiled = boiler(directory)?;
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
    charge(&mut record, directory)?;
    relay(&mut record, directory)?;
    filter(&mut record, directory)?;
    parts(&mut record, directory)?;
    feeder(&mut record, directory)?;
    reach(&mut record, directory)?;
    let project = Project::open(directory.join("faults"))?;
    let own = Options { stop: 8e-3, rtol: 1e-8, atol: 1e-10, ..Options::default() };
    let own = Options { record: vec!["coil.i".into()], ..own };
    faults(&mut record, &project, &own)?;
    fault_study(&mut record, &project, own)?;
    assembly(&mut record, directory)?;
    watched(&mut record, directory)?;
    designs(&mut record, directory)?;
    why(&mut record, &compiled)?;
    radio(&mut record, directory)?;
    strips(&mut record)?;
    repeating(&mut record, directory)?;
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
