//! Units of other tools in models. The units come from `unit/library.rs`, whose
//! equations have solutions in closed form.
#![cfg(feature = "import")]

mod unit;

use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::sync::Arc;

use rustscape_analysis::{Experiment, linearise, sensitivities};
use rustscape_compile::{Options, compile};
use rustscape_fmi::import::{Imported, Kind, UnitOptions, Units};
use rustscape_ir::Diagnostic;
use rustscape_lang::model::Project;
use rustscape_solve::{Settings, Simulator};
use unit::{File, archive, description, unit};

const EXCHANGE: Kind = Kind::ModelExchange;
const SIMULATION: Kind = Kind::CoSimulation;

fn file(description: &str) -> File {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/unit/library.rs");
    archive(Path::new(env!("CARGO_TARGET_TMPDIR")), &source, description)
}

fn options(kind: Kind) -> UnitOptions {
    UnitOptions { kind: Some(kind), ..UnitOptions::default() }
}

/// A model with a unit, which is named `part`.
struct Bench {
    experiment: Experiment,
    units: Units,
    file: Arc<File>,
}

/// A run that keeps the file of its unit.
struct Run(Simulator, #[allow(dead_code, reason = "it is removed at the end")] Arc<File>);

impl Deref for Run {
    type Target = Simulator;

    fn deref(&self) -> &Simulator {
        &self.0
    }
}

impl DerefMut for Run {
    fn deref_mut(&mut self) -> &mut Simulator {
        &mut self.0
    }
}

impl Bench {
    fn new(own: unit::Kind, kind: Kind, text: Option<&str>, settings: Settings) -> Self {
        let file = file(&description(own));
        let part = Arc::new(Imported::open(&file.0, Some("part"), options(kind)).unwrap());
        assert_eq!(part.notes(), []);
        let project = Project::new().external(
            part.name(),
            part.path().display().to_string(),
            part.source(),
            part.functions().to_vec(),
        );
        let (name, project) = match text {
            Some(text) => ("whole", project.source("whole.scape", text)),
            None => ("part", project),
        };
        let mut model = project.model(name, &[]).unwrap();
        let units = Units::find(&mut model, &[part]);
        let adjustable = if text.is_none() { vec!["p".to_owned(), "q".to_owned()] } else { vec![] };
        let compiled = compile(&model, &Options { adjustable, ..Options::default() }).unwrap();
        let mut experiment = Experiment::new(Arc::new(compiled)).with_settings(settings);
        let own = units.clone();
        experiment.prepare = Some(Arc::new(move |run| {
            own.attach(run, None);
            Ok(())
        }));
        Self { experiment, units, file: Arc::new(file) }
    }

    fn simple(own: unit::Kind, kind: Kind) -> Self {
        Self::new(own, kind, None, fine())
    }

    fn run(&self) -> Run {
        Run(self.experiment.simulator().unwrap(), Arc::clone(&self.file))
    }
}

fn fine() -> Settings {
    Settings { relative_tolerance: 1e-9, absolute_tolerance: 1e-12, ..Settings::default() }
}

fn near(run: &Simulator, name: &str, expected: f64, tolerance: f64) {
    let found = run.value(name).unwrap();
    assert!((found - expected).abs() <= tolerance, "{name}: {found} instead of {expected}");
}

fn fails<T>(result: Result<T, Vec<Diagnostic>>, code: &str, text: &str) {
    let errors = result.err().expect("this fails");
    let first = &errors[0];
    assert_eq!(first.code.as_deref(), Some(code), "{first}");
    assert!(first.message.contains(text), "{first}");
}

/// The height and the speed of a ball that falls from 1 m and keeps half of its
/// speed. Each flight lasts half as long as the one before.
fn ball(time: f64) -> (f64, f64, f64) {
    const G: f64 = 9.81;
    let fall = (2.0 / G).sqrt();
    if time < fall {
        return (1.0 - 0.5 * G * time * time, -G * time, 0.0);
    }
    let (mut start, mut speed, mut count) = (fall, 0.5 * G * fall, 1.0);
    while time > start + 2.0 * speed / G {
        start += 2.0 * speed / G;
        speed *= 0.5;
        count += 1.0;
    }
    let since = time - start;
    (speed * since - 0.5 * G * since * since, speed - G * since, count)
}

#[test]
fn events_happen_at_the_right_time() {
    for version in [2, 3] {
        for can_save in [true, false] {
            let own = unit::Kind { can_save, ..unit(version, "ball") };
            let mut run = Bench::simple(own, EXCHANGE).run();
            for time in [0.3, 0.7, 1.0, 1.2] {
                run.advance(time).unwrap();
                let (height, speed, count) = ball(time);
                near(&run, "x", height, 1e-7);
                near(&run, "v", speed, 1e-7);
                near(&run, "n", count, 0.0);
            }
        }
    }
}

#[test]
fn a_unit_begins_at_its_inputs_and_follows_them() {
    for version in [2, 3] {
        let mut run = Bench::simple(unit(version, "follow"), EXCHANGE).run();
        run.set_input("u", 3.0).unwrap();
        run.advance(1.0).unwrap();
        near(&run, "x", 3.0, 1e-9);
        near(&run, "y", 6.0, 1e-9);
        run.set_input("u", 5.0).unwrap();
        run.set_input("d", 4.0).unwrap();
        run.advance(1.5).unwrap();
        // The time constant is half a second.
        let expected = 5.0 - 2.0 * (-1.0_f64).exp();
        near(&run, "x", expected, 1e-7);
        near(&run, "y", 5.0 + expected, 1e-7);
        near(&run, "n", 40.0, 0.0);
        // A parameter that can change during a run.
        run.set_parameter("p", 0.25).unwrap();
        run.advance(2.0).unwrap();
        near(&run, "x", 5.0 - (5.0 - expected) * (-2.0_f64).exp(), 1e-7);
        // One that cannot.
        run.set_parameter("q", 1.0).unwrap();
        fails(run.advance(3.0), "unit-failed", "`q` cannot change during a run");
        // The run goes on once the cause is removed.
        run.set_parameter("q", 9.81).unwrap();
        run.advance(3.0).unwrap();
    }
}

#[test]
fn announced_events_are_met_exactly_and_a_unit_can_end_a_run() {
    for version in [2, 3] {
        for kind in [EXCHANGE, SIMULATION] {
            let mut run = Bench::simple(unit(version, "clock"), kind).run();
            run.advance(1.1).unwrap();
            near(&run, "n", 4.0, 0.0);
            run.advance(1.9).unwrap();
            near(&run, "n", 7.0, 0.0);
            // It wants to end at 2 s, which is allowed.
            run.advance(2.0).unwrap();
            fails(run.advance(2.5), "unit-ended", "ended the run at 2 s");
            assert!((run.time() - 2.0).abs() < 1e-12);
        }
    }
}

/// 3*0.1 is 0.30000000000000004. Something else that happens at 0.3 s
/// brings the unit to its event, which must not go on forever.
#[test]
fn other_events_can_come_a_rounding_error_before_an_announced_one() {
    for version in [2, 3] {
        for can_save in [true, false] {
            let own = unit::Kind { can_save, ..unit(version, "tenth") };
            let mut run = Bench::simple(own, EXCHANGE).run();
            run.advance(0.3).unwrap();
            run.set_input("d", 1.0).unwrap();
            run.advance(0.35).unwrap();
            near(&run, "n", 3.0, 0.0);
            run.advance(1.05).unwrap();
            near(&run, "n", 10.0, 0.0);
        }
    }
}

#[test]
fn completed_steps_can_lead_to_events() {
    let settings = Settings { max_step: Some(0.01), ..fine() };
    for version in [2, 3] {
        for can_save in [true, false] {
            let own = unit::Kind { can_save, ..unit(version, "meter") };
            let mut run = Bench::new(own, EXCHANGE, None, settings.clone()).run();
            run.advance(5.0).unwrap();
            // It rises by 2.5 in all and falls by a little more than 1 twice,
            // because the event follows only at the end of a step.
            near(&run, "n", 2.0, 0.0);
            near(&run, "x", 0.495, 0.0051);
        }
    }
}

#[test]
fn co_simulation_exchanges_values_at_fixed_times() {
    for version in [2, 3] {
        let mut run = Bench::simple(unit(version, "follow"), SIMULATION).run();
        run.set_input("u", 3.0).unwrap();
        run.advance(1.0).unwrap();
        near(&run, "y", 6.0, 1e-12);
        near(&run, "steps", 8.0, 0.0);
        // Between two exchanges nothing happens.
        run.advance(1.05).unwrap();
        run.set_input("u", 5.0).unwrap();
        run.set_input("d", 4.0).unwrap();
        run.advance(1.12).unwrap();
        near(&run, "y", 6.0, 1e-12);
        // At 1.125 s the input arrives, and with it the part of the output that
        // does not wait.
        run.advance(1.2).unwrap();
        near(&run, "y", 8.0, 1e-12);
        near(&run, "n", 0.0, 0.0);
        run.advance(2.0).unwrap();
        near(&run, "y", 10.0 - 2.0 * (-(2.0 - 1.125) / 0.5_f64).exp(), 1e-12);
        near(&run, "n", 40.0, 0.0);
        near(&run, "steps", 16.0, 0.0);
        // What is set at the time of an exchange arrives then, everything at
        // once: x' = (u - x)/p, and n = 10 d.
        let x = run.value("y").unwrap() - 5.0;
        run.set_input("u", 1.0).unwrap();
        run.set_input("d", 2.0).unwrap();
        run.set_parameter("p", 0.25).unwrap();
        run.advance(3.0).unwrap();
        near(&run, "y", 2.0 + (x - 1.0) * (-4.0_f64).exp(), 1e-12);
        near(&run, "n", 20.0, 0.0);
    }
}

#[test]
fn an_empty_list_of_dependencies_is_not_believed() {
    let text = description(unit(3, "follow")).replace("\"1 2\"", "\"\"");
    assert!(text.contains("<Output valueReference=\"8\" dependencies=\"\"/>"));
    let file = file(&text);
    let part = Imported::open(&file.0, Some("part"), options(EXCHANGE)).unwrap();
    let line = part.source().lines().find(|line| line.contains("y == ")).unwrap();
    assert!(line.contains('x') && line.contains('u'), "{line}");
}

#[test]
fn a_run_can_return() {
    for (token, kind) in [("ball", EXCHANGE), ("meter", EXCHANGE), ("follow", SIMULATION)] {
        let bench = Bench::simple(unit(3, token), kind);
        let mut run = bench.run();
        run.set_input("u", 2.0).unwrap();
        run.advance(0.4).unwrap();
        run.set_input("u", 7.0).unwrap();
        let snapshot = run.snapshot();
        let finish = |run: &mut Simulator| {
            run.advance(1.7).unwrap();
            ["x", "n", "y", "steps"].map(|name| run.value(name).map(f64::to_bits))
        };
        let first = finish(&mut run);
        // Several times, and in another run, which leaves the first as it is.
        for _ in 0..2 {
            run.restore(&snapshot).unwrap();
            assert_eq!(finish(&mut run), first);
        }
        run.restore(&snapshot).unwrap();
        run.advance(1.0).unwrap();
        let mut other = bench.run();
        other.restore(&snapshot).unwrap();
        assert_eq!(finish(&mut other), first);
        // It paused at another time, so its steps are others.
        run.advance(1.7).unwrap();
        for (name, value) in ["x", "n", "y", "steps"].into_iter().zip(first) {
            // In Co-Simulation the states stay inside.
            if let Some(value) = value {
                near(&run, name, f64::from_bits(value), 1e-7);
            }
        }
    }
}

#[test]
fn a_unit_that_cannot_save_its_state_does_not_return() {
    for (token, kind) in [("ball", EXCHANGE), ("follow", SIMULATION)] {
        let own = unit::Kind { can_save: false, ..unit(3, token) };
        let mut run = Bench::simple(own, kind).run();
        run.advance(0.3).unwrap();
        let snapshot = run.snapshot();
        run.advance(0.31).unwrap();
        // Nothing has happened in the unit since.
        run.restore(&snapshot).unwrap();
        run.advance(0.7).unwrap();
        let value = run.value("y");
        fails(run.restore(&snapshot), "unit-cannot-return", "it cannot save its state");
        // The run is where it was and goes on.
        assert_eq!(run.value("y"), value);
        run.advance(0.8).unwrap();
    }
}

const WHOLE: &str = "component whole
  components
    a = part(p = 0.25);
    b = part;
  end
  inputs
    w = 0;
  end
  connections
    connect(w, a.u);
    connect(a.y, b.u);
  end
end";

#[test]
fn units_are_parts_of_models() {
    let bench = Bench::new(unit(2, "follow"), EXCHANGE, Some(WHOLE), fine());
    assert_eq!(bench.units.members().map(|(_, path)| path).collect::<Vec<_>>(), ["a", "b"]);
    let mut run = bench.run();
    // The second needs the output of the first at the start.
    run.set_input("w", 3.0).unwrap();
    run.advance(0.5).unwrap();
    near(&run, "a.x", 3.0, 1e-9);
    near(&run, "b.x", 6.0, 1e-9);
    run.set_input("w", 4.0).unwrap();
    run.advance(1.0).unwrap();
    // From then on, a.x = 4 - exp(-4 t). With b.u = a.x + 4 and b.x' = 2 (b.u -
    // b.x), b.x = 8 + exp(-4 t) - 3 exp(-2 t).
    let (slow, fast) = ((-1.0_f64).exp(), (-2.0_f64).exp());
    near(&run, "a.x", 4.0 - fast, 1e-7);
    near(&run, "b.x", 8.0 + fast - 3.0 * slow, 1e-7);
}

#[test]
fn a_unit_for_one_instance_says_so() {
    let own = unit::Kind { once: true, ..unit(3, "follow") };
    let text = WHOLE.replace("a.y", "w");
    let mut run = Bench::new(own, EXCHANGE, Some(&text), fine()).run();
    fails(run.advance(1.0), "unit-failed", "only one instance");
    // One run after the other works, also if the unit begins again because of
    // its inputs.
    let bench = Bench::simple(own, EXCHANGE);
    for _ in 0..2 {
        let mut run = bench.run();
        run.set_input("u", 3.0).unwrap();
        run.advance(1.0).unwrap();
        near(&run, "x", 3.0, 1e-9);
    }
}

#[test]
fn units_can_be_linearised() {
    let bench = Bench::simple(unit(3, "follow"), EXCHANGE);
    let mut run = bench.run();
    run.advance(0.1).unwrap();
    // x' = (u - x)/p and y = x + u.
    let linear = linearise(&run, &["u"], &["y"]).unwrap().state_space().unwrap();
    let x = linear.states.iter().position(|own| own.name == "x").unwrap();
    for (matrix, row, column, expected) in [
        (&linear.a, x, x, -2.0),
        (&linear.b, x, 0, 2.0),
        (&linear.c, 0, x, 1.0),
        (&linear.d, 0, 0, 1.0),
    ] {
        let found = matrix[(row, column)];
        assert!((found - expected).abs() < 1e-6, "{found} instead of {expected}");
    }
    assert!(bench.units.takes("p") && !bench.units.takes("u"));
    // x' = p, from pairs of runs.
    let bench = Bench::simple(unit(3, "meter"), EXCHANGE);
    let found = sensitivities(&bench.experiment, &["x"], &["p"], &[1.0]).unwrap();
    let slope = found.slopes[0][(0, 0)];
    assert!((slope - 1.0).abs() < 1e-6, "{slope}");
}

#[test]
fn errors_of_a_unit_name_it() {
    for version in [2, 3] {
        for kind in [EXCHANGE, SIMULATION] {
            let mut run = Bench::simple(unit(version, "fail"), kind).run();
            run.advance(0.4).unwrap();
            fails(run.advance(1.0), "unit-failed", "the value %d is wrong");
            let mut run = Bench::simple(unit(version, "refuse"), kind).run();
            fails(run.advance(1.0), "unit-failed", "made no instance");
        }
    }
}

#[test]
fn damaged_units_are_refused() {
    let good = description(unit(3, "follow"));
    let open = |text: &str, options: UnitOptions| {
        let file = file(text);
        let result = Imported::open(&file.0, None, options);
        assert!(result.is_err(), "accepted: {text}");
        let error = result.unwrap_err();
        assert!(error.to_string().contains(".fmu"), "it does not name the file: {error}");
        format!("{} {error}", error.code.as_deref().unwrap())
    };
    let refused = |from: &str, to: &str, expected: &str| {
        assert!(good.contains(from), "{from}");
        let error = open(&good.replacen(from, to, 1), UnitOptions::default());
        assert!(error.contains(expected), "{error}");
    };
    refused("fmiVersion=\"3.0\"", "fmiVersion=\"1.0\"", "unsupported-fmu");
    refused("</fmiModelDescription>", "", "invalid-fmu");
    refused("modelIdentifier=\"unit\"", "modelIdentifier=\"../unit\"", "modelIdentifier");
    refused("<Float64 name=\"u\"", "<Float64 nam=\"u\"", ":7:");
    refused("name=\"p\"", "name=\"u\"", "`u`");
    refused("derivative=\"2\"", "derivative=\"77\"", "names no variable");
    refused("start=\"9.81\"", "start=\"nine\"", "nine");
    refused("<Output valueReference=\"7\"", "<Output valueReference=\"77\"", "names no variable");
    refused("<fmiModelDescription", "<!DOCTYPE x [<!ENTITY a \"b\">]><fmiModelDescription", "DTD");
    let file = file(&good);
    let wrong = |options: UnitOptions, expected: &str| {
        let error = Imported::open(&file.0, Some("part"), options).unwrap_err();
        assert!(error.message.contains(expected), "{error}");
    };
    let more =
        |name: &str| UnitOptions { outputs: vec![name.to_owned()], ..UnitOptions::default() };
    wrong(more("absent"), "no variable `absent`");
    wrong(UnitOptions { step: Some(0.0), ..options(SIMULATION) }, "must be positive");
    wrong(UnitOptions { step: Some(1e-17), ..options(SIMULATION) }, "at least 1e-12 s");
    wrong(UnitOptions { tolerance: Some(-1.0), ..UnitOptions::default() }, "must be positive");
    assert!(Imported::open(&file.0, Some("a b"), UnitOptions::default()).is_err());
    let part = Imported::open(&file.0, None, more("der(x)")).unwrap();
    assert!(part.outputs().iter().any(|own| own.name == "der_x" && own.original == "der(x)"));
}

/// A few bytes of a description can stand for very many numbers.
#[test]
fn small_descriptions_of_huge_units_are_refused() {
    let state = "<Float64 name=\"x\" valueReference=\"2\" causality=\"local\" \
                 variability=\"continuous\" initial=\"calculated\"";
    let slope = "<Float64 name=\"der(x)\" valueReference=\"4\" causality=\"local\" \
                 variability=\"continuous\" derivative=\"2\"";
    let mut text = description(unit(3, "follow"));
    for (tag, name) in [(state, "x"), (slope, "der(x)")] {
        assert!(text.contains(&format!("{tag}/>")), "{name}: {text}");
        let array = format!("{tag}><Dimension start=\"15000\"/></Float64>");
        text = text.replace(&format!("{tag}/>"), &array);
    }
    let file = file(&text);
    let error = Imported::open(&file.0, None, options(EXCHANGE)).unwrap_err();
    assert_eq!(error.code.as_deref(), Some("unsupported-fmu"), "{error}");
    assert!(error.message.contains("more than 500000 states"), "{error}");
}

#[test]
fn a_library_for_another_system_is_an_error() {
    // The description of a good unit in an archive without its library.
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("without_library.fmu");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    writer.start_file("modelDescription.xml", options).unwrap();
    std::io::Write::write_all(&mut writer, description(unit(3, "follow")).as_bytes()).unwrap();
    writer.start_file("binaries/pdp11-unix/unit.so", options).unwrap();
    writer.finish().unwrap();
    let file = File(path);
    let part = Arc::new(Imported::open(&file.0, Some("part"), UnitOptions::default()).unwrap());
    let project =
        Project::new().external("part", "part.fmu", part.source(), part.functions().to_vec());
    let mut model = project.model("part", &[]).unwrap();
    let units = Units::find(&mut model, &[part]);
    let compiled = Arc::new(compile(&model, &Options::default()).unwrap());
    let mut run = Simulator::new(compiled, Settings::default()).unwrap();
    units.attach(&mut run, None);
    fails(run.advance(1.0), "unit-failed", "only for pdp11-unix");
}
