//! Runs, results and snapshots.

use rustscape::results::ExportUnits;
use rustscape::session::{
    CompileOptions, CompiledModel, Error, Format, Options, Project, Results, Simulation, Snapshot,
};
use rustscape::solver::{Progress, Simulator, Start};

use crate::{Directory, RELAX, bits, close, fails, precise, relax};

#[test]
fn models_are_shared_and_simulations_move() {
    fn shared<T: Send + Sync + 'static>() {}
    fn moves<T: Send + 'static>() {}
    shared::<CompiledModel>();
    shared::<Results>();
    shared::<Snapshot>();
    shared::<Error>();
    shared::<Project>();
    moves::<Simulation>();

    let compiled = relax();
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let mut run = compiled.simulate(&Options::until(3.0)).unwrap();
            std::thread::spawn(move || {
                run.run().unwrap();
                bits(run.results().column("x").unwrap())
            })
        })
        .collect();
    let mut found = threads.into_iter().map(|thread| thread.join().unwrap());
    let first = found.next().unwrap();
    assert!(first.len() > 10 && found.all(|other| other == first));
}

/// The interface adds nothing to what the solver computes.
#[test]
fn numbers_are_those_of_the_solver() {
    let compiled = relax();
    let options = Options::until(4.0);
    let mut run = compiled.simulate(&options).unwrap();
    run.run().unwrap();
    let settings = rustscape::solver::Settings { max_step: Some(0.08), ..Default::default() };
    let mut own = Simulator::new(compiled.inner().clone(), settings).unwrap();
    own.start(&Start::Targets).unwrap();
    own.advance(4.0).unwrap();
    assert_eq!(run.value("x", None).unwrap().to_bits(), own.value("x").unwrap().to_bits());
}

#[test]
fn values_have_units_and_wrong_requests_say_why() {
    let mut run = relax().simulate(&precise(10.0)).unwrap();
    fails(run.value("x", None), "not-started", "before the run");
    close(run.value("u", Some("mV")).unwrap(), 4000.0, 1e-9);
    run.set("u", 5000.0, Some("mV")).unwrap();
    run.set("tau", 0.5, Some("min")).unwrap();
    assert_eq!(run.value("tau", None).unwrap().to_bits(), 30.0_f64.to_bits());
    run.advance_by(15.0).unwrap();
    run.advance_by(15.0).unwrap();
    assert_eq!(run.time().to_bits(), 30.0_f64.to_bits());
    let expected = 5.0 * (1.0 - (-1.0_f64).exp());
    close(run.value("x", Some("mV")).unwrap(), 1e3 * expected, 1e-4);
    close(run.value("der(x)", None).unwrap(), (5.0 - expected) / 30.0, 1e-7);

    fails(run.set("u", 1.0, Some("A")), "unit-mismatch", "`u` is in `V`");
    fails(run.set("u", 1.0, Some("volt per")), "invalid-unit", "volt per");
    let error = fails(run.set("w", 1.0, None), "unknown-name", "`w` is neither");
    assert!(error.help().unwrap().contains("`u`"));
    fails(run.set("x", 1.0, None), "unknown-name", "`x` is neither");
    fails(run.value("w", None), "unknown-name", "`w`");
    assert!(run.set("u", f64::NAN, None).is_err());
    assert!(run.advance_to(1.0).is_err());
    assert!(run.advance_to(f64::NAN).is_err());
    // None of this has disturbed the run.
    run.advance_to(31.0).unwrap();

    let fixed = Project::from_text("relax.scape", RELAX).model(None, &[]).unwrap();
    let fixed = fixed.compile(&CompileOptions::default()).unwrap();
    let mut run = fixed.simulate(&Options::default()).unwrap();
    let error = fails(run.set("tau", 1.0, None), "unknown-name", "`tau`");
    assert!(error.help().unwrap().contains("adjustable"));
}

#[test]
fn wrong_options_are_refused() {
    let compiled = relax();
    let wrong = |options: Options, part: &str| {
        fails(compiled.simulate(&options), "invalid-setting", part);
    };
    wrong(Options::until(-1.0), "-1");
    wrong(Options::until(f64::NAN), "NaN");
    wrong(Options { rtol: 0.0, ..Options::default() }, "tolerance");
    wrong(Options { events: true, ..Options::default() }, "interval");
    let nothing = Options { record: vec!["y*".into()], ..Options::default() };
    assert!(compiled.simulate(&nothing).unwrap_err().message().contains("y*"));
}

#[test]
fn chosen_values_are_recorded_at_chosen_times() {
    let options = Options {
        interval: Some(0.5),
        record: vec!["x".into(), "high".into()],
        without: vec!["high".into()],
        ..precise(1.0)
    };
    let mut run = relax().simulate(&options).unwrap();
    run.run().unwrap();
    let results = run.results();
    assert_eq!(results.columns().len(), 1);
    assert_eq!(results.times().unwrap(), [0.0, 0.5, 1.0]);
    for (time, x) in [0.0, 0.5, 1.0_f64].into_iter().zip(results.column("x").unwrap()) {
        close(*x, 4.0 * (1.0 - (-time / 2.0).exp()), 1e-7);
    }
    let millivolts = results.values("x", Some("mV")).unwrap();
    close(millivolts[2], 4e3 * (1.0 - (-0.5_f64).exp()), 1e-4);
    fails(results.column("high").map(<[f64]>::to_vec), "unknown-name", "`high`");
    assert!(results.column_at(1).is_err());
    assert!(results.values("x", Some("s")).is_err());
}

#[test]
fn results_are_borrowed_and_stay_as_they_were() {
    let mut run = relax().simulate(&Options::until(4.0)).unwrap();
    run.advance_to(1.0).unwrap();
    let early = run.results();
    let copy = early.clone();
    // The same memory, not copies.
    assert!(std::ptr::eq(early.column("x").unwrap(), copy.column("x").unwrap()));
    assert!(std::ptr::eq(early.column("x").unwrap(), run.results().column("x").unwrap()));
    let before = bits(early.column("x").unwrap());
    run.run().unwrap();
    assert_eq!(bits(early.column("x").unwrap()), before);
    let whole = run.results();
    assert!(whole.len() > early.len());
    assert_eq!(bits(&whole.column("x").unwrap()[..early.len()]), before);
}

#[test]
fn values_beyond_the_memory_limit_are_copied() {
    let options = Options { memory_limit: Some(0), ..Options::until(1.0) };
    let mut run = relax().simulate(&options).unwrap();
    run.run().unwrap();
    let results = run.results();
    fails(results.column("x").map(<[f64]>::to_vec), "not-in-memory", "file");
    assert_eq!(results.values("x", None).unwrap().len(), results.len());
    let times = results.values("time", Some("ms")).unwrap();
    assert_eq!((times.len(), times[0], times.last()), (results.len(), 0.0, Some(&1000.0)));
    fails(results.values("time", Some("V")), "unit-mismatch", "`time`");
}

#[test]
fn snapshots_bring_back_values_results_and_inputs() {
    let mut run = relax().simulate(&Options::until(4.0)).unwrap();
    run.advance_to(1.0).unwrap();
    let one = run.snapshot();
    let rows = run.results().len();
    run.set("u", 10.0, None).unwrap();
    run.advance_to(2.0).unwrap();
    let two = run.snapshot();
    run.advance_to(3.0).unwrap();
    let first = bits(run.results().column("x").unwrap());

    // Back to a moment after the change, and once more the same way.
    run.restore(&two).unwrap();
    assert_eq!(run.time().to_bits(), 2.0_f64.to_bits());
    run.advance_to(3.0).unwrap();
    assert_eq!(bits(run.results().column("x").unwrap()), first);

    // Further back: the results of the first second are kept, and the input is
    // the old one.
    run.restore(&one).unwrap();
    assert_eq!(run.results().len(), rows);
    assert_eq!(run.value("u", None).unwrap().to_bits(), 4.0_f64.to_bits());
    run.advance_to(2.0).unwrap();
    let results = run.results();
    assert_eq!(bits(&results.column("x").unwrap()[..rows]), first[..rows]);
    assert!(results.times().unwrap().is_sorted());

    // `two` does not lead here any more, so that results begin with it.
    run.restore(&two).unwrap();
    run.advance_to(3.0).unwrap();
    let results = run.results();
    assert!(results.times().unwrap()[0] >= 2.0, "{:?}", results.times());
    let x = results.column("x").unwrap();
    assert_eq!(x.last().unwrap().to_bits(), *first.last().unwrap());

    // Another run of the same model can go on from it.
    let mut other = run.model().simulate(&Options::until(4.0)).unwrap();
    other.restore(&two).unwrap();
    other.advance_to(3.0).unwrap();
    assert_eq!(other.value("x", None).unwrap().to_bits(), *first.last().unwrap());
    let mut foreign = relax().simulate(&Options::until(4.0)).unwrap();
    fails(foreign.restore(&two), "wrong-snapshot", "another");
}

#[test]
fn another_thread_can_stop_a_run() {
    let options = Options { max_step: Some(1e-5), ..Options::until(1e6) };
    let mut run = relax().simulate(&options).unwrap();
    let cancel = run.canceller();
    let thread = std::thread::spawn(move || run.run().map(|ended| (ended, run.time())));
    std::thread::sleep(std::time::Duration::from_millis(50));
    cancel.cancel();
    let (ended, time) = thread.join().unwrap().unwrap();
    assert_eq!(ended, Progress::Cancelled);
    assert!(time < 1e6, "{time}");
}

const CIRCUIT: &str = "
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;

component circuit
  components
    source = dc_voltage(v0 = {5, 'V'});
    load = resistor(R = {100, 'Ohm'});
    ground = reference;
  end
  connections
    connect(source.p, load.p);
    connect(source.n, load.n, ground.V);
  end
end
";

#[test]
fn energy_accounts_and_files() {
    let model = Project::from_text("circuit.scape", CIRCUIT).model(None, &[]).unwrap();
    let compiled = model.compile(&CompileOptions::default()).unwrap();
    let mut run = compiled.simulate(&Options { energy: true, ..Options::until(2.0) }).unwrap();
    run.run().unwrap();
    // 5 V on 100 Ohm for two seconds.
    let report = run.energy().unwrap();
    let load = report.accounts.iter().find(|own| own.component == "load").unwrap();
    close(load.lost, 0.5, 1e-9);
    let quiet = compiled.simulate(&Options::until(2.0)).unwrap();
    fails(quiet.energy(), "invalid-request", "no energy accounts");
    assert!(run.summary().to_string().contains("steps"));

    let here = Directory::new("files");
    let results = run.results();
    results.save(here.0.join("run.csv"), ExportUnits::Si).unwrap();
    let text = std::fs::read_to_string(here.0.join("run.csv")).unwrap();
    assert_eq!(text.lines().count(), results.len() + 1, "{text}");
    let mut bytes = Vec::new();
    let arrow = results.write(&mut bytes, Format::Arrow, ExportUnits::Si);
    if cfg!(feature = "arrow") {
        arrow.unwrap();
        assert!(bytes.starts_with(b"ARROW1"));
        results.save(here.0.join("run.parquet"), ExportUnits::Declared).unwrap();
        assert!(std::fs::read(here.0.join("run.parquet")).unwrap().starts_with(b"PAR1"));
    } else {
        fails(arrow, "not-supported", "without");
    }
    fails(results.save("run.txt", ExportUnits::Si), "invalid-request", "run.txt");
    let missing = here.0.join("missing/run.csv");
    fails(results.save(missing, ExportUnits::Si), "unwritable", "cannot write");
}

/// The sample at the time of the snapshot is there already.
#[test]
fn samples_are_not_repeated_after_going_back() {
    let options = Options { interval: Some(0.5), ..Options::until(2.0) };
    let mut run = relax().simulate(&options).unwrap();
    for time in [0.0, 0.7, 1.0] {
        run.advance_to(time).unwrap();
        let snapshot = run.snapshot();
        for _ in 0..2 {
            run.run().unwrap();
            run.restore(&snapshot).unwrap();
        }
        run.run().unwrap();
        let results = run.results();
        assert_eq!(results.times().unwrap(), [0.0, 0.5, 1.0, 1.5, 2.0], "{time}");
        assert_eq!(results.events(), []);
        run = relax().simulate(&options).unwrap();
    }
}

/// More samples would lie before the snapshot than a `u32` can count.
#[test]
fn short_intervals_can_begin_at_a_late_snapshot() {
    let compiled = relax();
    let mut run = compiled.simulate(&Options::until(10.0)).unwrap();
    run.run().unwrap();
    let options = Options { interval: Some(1e-9), ..Options::until(10.0) };
    let mut other = compiled.simulate(&options).unwrap();
    other.restore(&run.snapshot()).unwrap();
    other.advance_to(10.000_000_01).unwrap();
    let count = other.results().len();
    assert!((10..=11).contains(&count), "{count}");
}

/// After a resistance becomes tiny, the current through it is known only as well
/// as the difference of two equal voltages. A run must not make its steps ever
/// shorter because of that.
#[test]
fn rounding_does_not_shorten_steps() {
    let text = "component rc
  parameters
    R = {1, 'kOhm'};
  end
  variables
    v = {value = {0, 'V'}, priority = priority.high};
    i = {0, 'A'};
  end
  equations
    R*i == {5, 'V'} - v;
    {1, 'uF'}*der(v) == i;
  end
end
";
    let model = Project::from_text("rc.scape", text).model(None, &[]).unwrap();
    let adjustable = CompileOptions { adjustable: vec!["R".into()], ..Default::default() };
    let mut options = Options::until(1.0);
    options.max_step = Some(0.02);
    let mut run = model.compile(&adjustable).unwrap().simulate(&options).unwrap();
    run.advance_to(4.2e-3).unwrap();
    run.set("R", 1e-6, None).unwrap();
    run.advance_to(87.37e-3).unwrap();
    close(run.value("v", None).unwrap(), 5.0, 1e-6);
    let steps = run.results().len();
    assert!(steps < 5_000, "{steps} steps");
}

/// A source that steps to 12 at 1 ms, and what it feeds.
fn stepped(kind: &str, unit: &str, parts: [&str; 2], joints: &str) -> String {
    format!(
        "import foundation.electrical.elements.*;
         import foundation.electrical.sources.*;
         component filter
           components
             jump = foundation.signal.sources.step(after = {{12, '{unit}'}}, t_step = {{1, 'ms'}});
             s = {kind};
             coil = inductor(l = {{1, 'mH'}});
             store = capacitor(c = {{100, 'uF'}});
             a = {};
             b = {};
             ground = reference;
           end
           connections
             {joints}
           end
         end",
        parts[0], parts[1]
    )
}

#[test]
fn a_step_does_not_move_what_is_stored_behind_a_filter() {
    // A coil and then a capacitor with 5 Ohm beside it, and a capacitor and
    // then a coil with 2 Ohm in series. Both are the same equation, whose
    // solution is known: x'' + 2 d x' + p^2 x = p^2 x_end.
    let voltage = stepped(
        "controlled_voltage",
        "V",
        ["resistor(R = {5, 'Ohm'})", "resistor(R = {1, 'MOhm'})"],
        "connect(jump.y, s.vT); connect(s.p, coil.p, b.p); connect(coil.n, store.p, a.p);
         connect(s.n, store.n, a.n, b.n, ground.V);",
    );
    let current = stepped(
        "controlled_current",
        "A",
        ["resistor(R = {2, 'Ohm'})", "resistor(R = {1, 'mOhm'})"],
        "connect(jump.y, s.iT); connect(s.p, b.p); connect(b.n, ground.V);
         connect(s.n, store.p, coil.p); connect(coil.n, a.p); connect(a.n, store.n, ground.V);",
    );
    let square = 1.0 / (1e-3 * 100e-6_f64);
    let cases = [
        (voltage, ["store.vc", "coil.i_L"], 1.0 / (2.0 * 5.0 * 100e-6)),
        (current, ["coil.i_L", "store.vc"], 2.0 / (2.0 * 1e-3)),
    ];
    for (text, [slow, other], damping) in cases {
        let project = Project::from_text("filter.scape", &text);
        let model = project.model(Some("filter"), &[]).unwrap();
        let model = model.compile(&CompileOptions::default()).unwrap();
        for conserve_impulses in [false, true] {
            let mut run = model.simulate(&Options { conserve_impulses, ..precise(2e-3) }).unwrap();
            assert!(run.warnings().is_empty(), "{:?}", run.warnings());
            // Just after the step, nothing that is stored has changed.
            run.advance_to(1.0001e-3).unwrap();
            for name in [slow, other] {
                assert!(run.value(name, None).unwrap().abs() < 0.1, "{name} jumped");
            }
            run.run().unwrap();
            assert!(run.warnings().is_empty(), "{:?}", run.warnings());
            let pace = (square - damping * damping).sqrt();
            let (sine, cosine) = (pace * 1e-3).sin_cos();
            let left = (-damping * 1e-3).exp() * (cosine + damping / pace * sine);
            let found = run.value(slow, None).unwrap();
            close(found.abs(), 12.0 * (1.0 - left), 1e-4);
        }
    }
}

/// Generated equations can have hundreds of conditions.
#[test]
fn causes_of_events_stay_readable() {
    let conditions: String = (1..=20)
        .fold(String::new(), |all, k| all + " + if x > " + &k.to_string() + ", 1 else 0 end");
    let text = format!(
        "component steps
          variables
            x = 0;
            y = 0;
          end
          equations
            der(x) == {{1, '1/s'}};
            y == 0{conditions};
          end
        end"
    );
    let model = rustscape::session::Project::from_text("steps.scape", &text);
    let model = model.model(None, &[]).unwrap().compile(&CompileOptions::default()).unwrap();
    let mut run = model.simulate(&Options::until(3.5)).unwrap();
    run.run().unwrap();
    let shown = run.summary().to_string();
    assert!(shown.contains("or 16 more"), "{shown}");
    assert!(shown.lines().all(|line| line.len() < 1000), "{shown}");
}
