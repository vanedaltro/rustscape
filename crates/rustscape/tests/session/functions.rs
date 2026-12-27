//! Functions of the program that a run calls.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use rustscape::analysis::Design;
use rustscape::compiler::InputDerivative;
use rustscape::session::{
    CompileOptions, CompiledModel, HostFunction, InputFunction, Model, Options, Project,
    SweepOptions,
};
use rustscape::{ComponentBuilder, Expr, HostError, Library, Priority};

use crate::{close, fails, precise, relax};

/// An error type as a program would have it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Disconnected {
    port: u16,
}

impl std::fmt::Display for Disconnected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "port {} is silent", self.port)
    }
}

impl std::error::Error for Disconnected {}

#[test]
fn the_original_error_comes_back_and_the_run_can_go_on() {
    let broken = Arc::new(AtomicBool::new(true));
    let state = Arc::clone(&broken);
    let sensor = move |time: f64| {
        if time > 1.45 && state.load(Ordering::Relaxed) {
            return Err(Disconnected { port: 7 });
        }
        Ok(4.0)
    };
    let mut run = relax().simulate(&precise(4.0)).unwrap();
    run.set_input_function("u", InputFunction::new(sensor).every(0.5)).unwrap();
    let error = run.run().unwrap_err();
    assert_eq!(error.code(), "host-function-failed");
    assert_eq!(*error.original::<Disconnected>().unwrap(), Disconnected { port: 7 });
    assert_eq!(error.time(), Some(1.5));
    assert!(error.message().contains("port 7 is silent"), "{error}");
    // What was computed is still there.
    let results = run.results();
    let last = *results.times().unwrap().last().unwrap();
    assert!(last > 1.0 && last <= 1.5, "{last}");

    broken.store(false, Ordering::Relaxed);
    run.run().unwrap();
    close(run.value("x", None).unwrap(), 4.0 * (1.0 - (-2.0_f64).exp()), 1e-7);
}

/// The answer to an input `a + b t` from zero is
/// `a + b (t - tau) + (b tau - a) exp(-t / tau)`.
#[test]
fn inputs_are_sampled_unless_declared_continuous() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&calls);
    let line = move |time: f64| {
        count.fetch_add(1, Ordering::Relaxed);
        Ok::<_, HostError>(1000.0 + 500.0 * time)
    };
    let line = InputFunction::new(line).in_unit("mV");

    let mut run = relax().simulate(&precise(4.0)).unwrap();
    run.set_input_function("u", line.clone().continuous()).unwrap();
    run.run().unwrap();
    let ramp = |t: f64| 1.0 + 0.5 * (t - 2.0) + (1.0 - 1.0) * (-t / 2.0).exp();
    close(run.value("x", None).unwrap(), ramp(4.0), 1e-6);

    // Steps of one second, each held: 1, 1.5, 2 and 2.5 V.
    calls.store(0, Ordering::Relaxed);
    let mut run = relax().simulate(&precise(4.0)).unwrap();
    run.set_input_function("u", line.clone().every(1.0)).unwrap();
    run.advance_to(3.9).unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 4);
    run.run().unwrap();
    let decay = (-0.5_f64).exp();
    let held = [1.0, 1.5, 2.0, 2.5].iter().fold(0.0, |x, u| u + (x - u) * decay);
    close(run.value("x", None).unwrap(), held, 1e-7);

    // Without an interval, there are a hundred samples in a run.
    calls.store(0, Ordering::Relaxed);
    let mut run = relax().simulate(&Options::until(4.0)).unwrap();
    run.set_input_function("u", line.clone()).unwrap();
    run.advance_to(3.99).unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 100);

    // A value ends the function.
    run.set("u", 3.0, None).unwrap();
    assert_eq!(run.value("u", None).unwrap().to_bits(), 3.0_f64.to_bits());

    let wrong = run.set_input_function("u", line.clone().in_unit("A"));
    fails(wrong, "unit-mismatch", "`u`");
    fails(run.set_input_function("w", line.clone()), "unknown-name", "`w`");
    assert!(run.set_input_function("u", line.every(-1.0)).is_err());
}

const SLOPE: &str = "component slope
  inputs
    u = {0, 'V'};
  end
  outputs
    y = {0, 'V/s'};
  end
  equations
    y == der(u);
  end
end
";

#[test]
fn rates_of_inputs_can_be_supplied() {
    let model = Project::from_text("slope.scape", SLOPE).model(None, &[]).unwrap();
    let options = CompileOptions {
        input_derivatives: vec![("u".into(), InputDerivative::Supplied)],
        ..CompileOptions::default()
    };
    let compiled = model.compile(&options).unwrap();
    let mut run = compiled.simulate(&precise(1.0)).unwrap();
    run.set_ramp("u", 1.0, 2000.0, Some("mV")).unwrap();
    run.advance_to(0.5).unwrap();
    close(run.value("y", None).unwrap(), 2.0, 1e-9);
    let square = InputFunction::new(|time: f64| Ok::<_, HostError>(time * time)).continuous();
    run.set_input_function("u", square.with_rate(|time| Ok::<_, HostError>(2.0 * time))).unwrap();
    run.run().unwrap();
    close(run.value("y", None).unwrap(), 2.0, 1e-9);
}

/// `x' = y` and `y = f(t)` with a function of the program.
fn growing() -> CompiledModel {
    let mut library = Library::new();
    let f = library.add_host_function("law", &["s", "1"], "1", &[None, None]).unwrap();
    let mut c = ComponentBuilder::new(&library, "Growing");
    let x = c.variable("x", "1").unwrap();
    let y = c.variable("y", "1").unwrap();
    c.initial(&x, 0.0, Priority::High).unwrap();
    let law = Expr::call(f, vec![Expr::time(), Expr::from(3.0)]);
    c.equation(&y, law).unwrap();
    c.equation(x.der() * Expr::quantity(1.0, "s"), y).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = Model::from(library.flatten(id).unwrap());
    model.compile(&CompileOptions::default()).unwrap()
}

#[test]
fn equations_can_call_the_program() {
    let compiled = growing();
    let functions = compiled.functions();
    assert_eq!((functions[0].name.as_str(), functions[0].result.as_str()), ("law", "1"));
    assert_eq!(functions[0].arguments, ["s", "1"]);
    let mut run = compiled.simulate(&precise(2.0)).unwrap();
    fails(run.run(), "missing-host-function", "`law`");
    let law = |arguments: &[f64]| {
        if arguments[0] > 1.0 {
            Err(Disconnected { port: 9 })
        } else {
            Ok(arguments[0] * arguments[1])
        }
    };
    run.set_function("law", HostFunction::new(law)).unwrap();
    run.advance_to(1.0).unwrap();
    close(run.value("x", None).unwrap(), 1.5, 1e-7);
    let error = run.run().unwrap_err();
    assert_eq!(error.original::<Disconnected>().unwrap().port, 9);
    let time = error.time().unwrap();
    assert!(time > 1.0 && time < 1.1, "{time}");
    fails(run.set_function("lore", HostFunction::new(law)), "unknown-name", "`lore`");
}

#[test]
fn a_function_that_was_replaced_is_not_asked_again() {
    let broken = Arc::new(AtomicBool::new(false));
    let state = Arc::clone(&broken);
    let sensor = move |_: f64| {
        if state.load(Ordering::Relaxed) { Err(Disconnected { port: 7 }) } else { Ok(4.0) }
    };
    let mut run = relax().simulate(&precise(4.0)).unwrap();
    run.set_input_function("u", InputFunction::new(sensor).continuous()).unwrap();
    run.advance_to(1.0).unwrap();
    broken.store(true, Ordering::Relaxed);
    run.set("u", 3.0, None).unwrap();
    close(run.value("x", None).unwrap(), 4.0 * (1.0 - (-0.5_f64).exp()), 1e-7);
}

#[test]
fn an_input_has_the_value_of_its_new_function() {
    let constant = |value: f64| InputFunction::new(move |_| Ok::<_, HostError>(value));
    let mut run = relax().simulate(&precise(4.0)).unwrap();
    run.set_input_function("u", constant(7.0)).unwrap();
    close(run.value("u", None).unwrap(), 7.0, 0.0);
    run.advance_to(1.0).unwrap();
    run.set_input_function("u", constant(8.0)).unwrap();
    close(run.value("u", None).unwrap(), 8.0, 0.0);
}

/// `y = law(t)` jumps, which the results must show as an event.
#[test]
fn another_function_in_the_equations_is_an_event() {
    let law = |value: f64| HostFunction::new(move |_: &[f64]| Ok::<_, HostError>(value));
    let mut run = growing().simulate(&precise(2.0)).unwrap();
    run.set_function("law", law(1.0)).unwrap();
    run.advance_to(1.0).unwrap();
    let snapshot = run.snapshot();
    run.set_function("law", law(5.0)).unwrap();
    // The second time, the snapshot has values of the old function.
    for _ in 0..2 {
        run.run().unwrap();
        close(run.value("x", None).unwrap(), 6.0, 1e-7);
        let results = run.results();
        let (before, after) = results.events()[0];
        let times = results.times().unwrap();
        assert_eq!([times[before], times[after]], [1.0, 1.0]);
        let y = results.column("y").unwrap();
        close(y[before], 1.0, 1e-9);
        close(y[after], 5.0, 1e-9);
        run.restore(&snapshot).unwrap();
    }
}

/// A language whose lock cannot be released needs this.
#[test]
fn one_thread_calls_functions_only_from_its_caller() {
    let own = std::thread::current().id();
    let elsewhere = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&elsewhere);
    let function = move |_: f64| {
        count.fetch_add(usize::from(std::thread::current().id() != own), Ordering::Relaxed);
        Ok::<_, HostError>(4.0)
    };
    let mut run = relax().simulate(&Options::until(1.0)).unwrap();
    run.set_input_function("u", InputFunction::new(function)).unwrap();
    let design = Design::grid(&[("tau", &[1.0, 2.0, 3.0])]);
    for (threads, is_elsewhere) in [(1, false), (3, true)] {
        // Samples wait for each other, so that three threads take part.
        let barrier = std::sync::Barrier::new(threads);
        let options = SweepOptions { threads, ..SweepOptions::default() };
        let samples = run.sweep_with(&design, &options, |run| {
            barrier.wait();
            run.run()
        });
        assert!(samples.unwrap().iter().all(|sample| sample.done().is_some()));
        assert_eq!(elsewhere.load(Ordering::Relaxed) > 0, is_elsewhere, "{threads}");
    }
}

/// `v` follows the program: `tau*der(v) = wind(t, v) - v`, in other units.
const SAIL: &str = "component sail
  inputs
    gust = {2, 'm/s'};
  end
  parameters
    tau = {500, 'ms'};
  end
  variables
    v = {value = {0, 'm/s'}, priority = priority.high};
  end
  equations
    tau*der(v) == wind(time, gust) - v;
  end
end
";

#[test]
fn equations_in_files_can_call_the_program() {
    let mut project = Project::from_text("sail.scape", SAIL);
    let error = project.model(None, &[]).unwrap_err();
    assert_eq!((error.code(), error.line()), ("unknown-name", Some(12)));
    project.add_function("wind", &["s", "km/hr"], "km/hr").unwrap();
    project.add_function("rain", &[], "mm").unwrap();
    assert_eq!(project.check(), []);
    let compiled = project.model(None, &[]).unwrap().compile(&CompileOptions::default()).unwrap();
    // Only what is called is needed.
    assert_eq!(compiled.functions().len(), 1);
    let mut run = compiled.simulate(&precise(1.0)).unwrap();
    fails(run.start(), "missing-host-function", "`wind`");
    // The numbers are in SI units, whatever was declared.
    let wind = |own: &[f64]| {
        if own[0] > 0.75 { Err(Disconnected { port: 5 }) } else { Ok(3.0 * own[1]) }
    };
    run.set_function("wind", HostFunction::new(wind)).unwrap();
    run.advance_to(0.5).unwrap();
    close(run.value("v", None).unwrap(), 6.0 * (1.0 - (-1.0_f64).exp()), 1e-6);
    assert_eq!(run.run().unwrap_err().original::<Disconnected>().unwrap().port, 5);
    // A result that is no number has its own code, and the run can go on.
    let mut run = compiled.simulate(&precise(1.0)).unwrap();
    for bad in [f64::NAN, f64::INFINITY] {
        let wind = move |own: &[f64]| Ok::<_, HostError>(if own[0] > 0.5 { bad } else { 6.0 });
        run.set_function("wind", HostFunction::new(wind)).unwrap();
        let error = fails(run.run(), "invalid-value", "the function `wind` gave");
        assert_eq!(error.code(), "invalid-value");
    }
    run.set_function("wind", HostFunction::new(|_: &[f64]| Ok::<_, HostError>(6.0))).unwrap();
    run.run().unwrap();
    close(run.value("v", None).unwrap(), 6.0 * (1.0 - (-2.0_f64).exp()), 1e-6);
    fails(run.set_function("rain", HostFunction::new(wind)), "unknown-name", "`rain`");
}

#[test]
fn functions_of_the_program_are_checked() {
    let mut project = Project::from_text("sail.scape", SAIL);
    fails(project.add_function("wind blows", &[], "1"), "invalid-name", "`wind blows`");
    // Equations could never call these.
    for word in ["if", "end", "function", "while"] {
        fails(project.add_function(word, &["1"], "1"), "invalid-name", "word of the language");
    }
    fails(project.add_function("max", &["1"], "1"), "duplicate-name", "`max`");
    fails(project.add_function("der", &["1"], "1"), "duplicate-name", "`der`");
    fails(project.add_function("wind", &["1", "parsnip"], "1"), "invalid-unit", "parsnip");
    let places = [
        ("wind(time)", "argument-count", "takes 2 arguments, not 1"),
        ("wind(gust, gust)", "unit-mismatch", "unit s"),
        ("wind([time, time], gust)", "size-mismatch", "single"),
        ("wind(time, gust, x = 1)", "argument-count", "no names"),
    ];
    for (call, code, part) in places {
        let mut own = Project::from_text("sail.scape", &SAIL.replace("wind(time, gust)", call));
        own.add_function("wind", &["s", "m/s"], "m/s").unwrap();
        fails(own.model(None, &[]), code, part);
    }
    project.add_function("wind", &["s", "m/s"], "1").unwrap();
    fails(project.add_function("wind", &[], "1"), "duplicate-name", "twice");
    fails(project.model(None, &[]), "unit-mismatch", "");
    // Values that are needed before a run cannot come from it.
    let early = SAIL.replace("{500, 'ms'}", "wind({0, 's'}, {1, 'm/s'})");
    let mut project = Project::from_text("sail.scape", &early);
    project.add_function("wind", &["s", "m/s"], "s").unwrap();
    fails(project.model(None, &[]), "time-dependent", "`wind`");
}

#[test]
fn a_duplicate_has_everything_and_goes_its_own_way() {
    let mut run = relax().simulate(&precise(4.0)).unwrap();
    run.set_input_function("u", InputFunction::new(|time| Ok::<_, HostError>(time)).continuous())
        .unwrap();
    run.advance_to(2.0).unwrap();
    let (state, seen) = (run.value("x", None).unwrap(), run.results().len());
    let mut other = run.duplicate().unwrap();
    assert_eq!(other.time().to_bits(), 2.0_f64.to_bits());
    assert_eq!(other.value("x", None).unwrap().to_bits(), state.to_bits());
    assert_eq!(other.results().len(), seen);
    other.run().unwrap();
    assert!(other.results().len() > seen);
    // The first one has not moved, and comes to the same end.
    assert_eq!(run.results().len(), seen);
    run.run().unwrap();
    assert_eq!(run.value("x", None).unwrap().to_bits(), other.value("x", None).unwrap().to_bits());
    assert_eq!(run.results().len(), other.results().len());
}
