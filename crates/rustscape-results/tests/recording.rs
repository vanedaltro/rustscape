//! What is recorded, how it is found and how it is converted.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use common::{Kit, close, domain, q, switched, text};
use rustscape_ir::{ComponentId, Expr, Priority, UnaryOp};
use rustscape_results::{Recording, Results, Selection, summary};
use rustscape_solve::{Progress, Sampling, Settings, Simulator};
use rustscape_units::{Registry, Temperature};

/// Records a run of the circuit with the switch until 2 ms.
fn switched_run(recording: &Recording) -> (Simulator, Results) {
    let mut kit = Kit::new();
    let circuit = switched(&mut kit);
    let mut run = kit.simulator(circuit, 1e-6);
    let mut results = recording.attach(&mut run).unwrap();
    assert_eq!(results.advance(&mut run, 2e-3).unwrap(), Progress::Reached);
    (run, results)
}

/// A line of resistors and capacitors.
fn ladder(kit: &mut Kit, cells: usize) -> ComponentId {
    let (r, c) = (kit.resistor(10.0), kit.capacitor(1e-3, 1.0));
    let ground = kit.ground(kit.electrical);
    let mut parts = vec![("ground".to_owned(), ground)];
    let mut points = Vec::new();
    let mut low = "ground.p".to_owned();
    for k in 0..cells {
        parts.push((format!("r{k}"), r));
        parts.push((format!("c{k}"), c));
        let next = if k + 1 < cells { format!(" r{}.p", k + 1) } else { String::new() };
        points.push(format!("r{k}.n c{k}.p{next}"));
        low = format!("{low} c{k}.n");
    }
    points.push(format!("{low} r0.p"));
    let parts: Vec<(&str, ComponentId)> = parts.iter().map(|(n, id)| (n.as_str(), *id)).collect();
    let points: Vec<&str> = points.iter().map(String::as_str).collect();
    kit.assemble("Ladder", &parts, &points)
}

#[test]
fn only_chosen_variables_of_a_large_model_are_stored() {
    let mut kit = Kit::new();
    let model = ladder(&mut kit, 250);
    let settings = Settings { fixed_step: Some(1e-4), ..Settings::default() };
    let mut run = kit.simulator_with(model, settings);
    assert!(run.model().symbol_count() > 1000);
    let limit = 4096;
    let recording = Recording::new(Selection::new(&["c17.*", "c200.v"])).memory_limit(limit);
    let mut results = recording.attach(&mut run).unwrap();
    let names: Vec<&str> = results.columns().iter().map(|column| column.name.as_str()).collect();
    assert_eq!(names, ["c17.flow", "c17.v", "c200.v"]);
    for k in 1..=5 {
        results.advance(&mut run, f64::from(k) * 0.02).unwrap();
        assert!(results.memory() <= limit, "{} bytes", results.memory());
        // The simulator keeps nothing either.
        assert_eq!(run.trace().times.len(), 0);
    }
    assert!(results.rows() > 1000);
    let file = results.spill_file().unwrap().to_owned();
    let stored = std::fs::metadata(&file).unwrap().len();
    let rows = results.rows() as u64;
    assert!(stored > (rows - 128) * 32 && stored <= rows * 32);

    // The same values as the simulator records by itself.
    let mut plain = kit.simulator_with(model, run_settings());
    plain.record(&["c17.v"], Sampling::Steps).unwrap();
    plain.advance(0.02).unwrap();
    let expected = plain.trace().get("c17.v").unwrap();
    assert_eq!(&results.series("c17.v").unwrap().si()[..expected.len()], expected);

    drop(results);
    assert!(!file.exists());
}

fn run_settings() -> Settings {
    Settings { fixed_step: Some(1e-4), ..Settings::default() }
}

#[test]
fn patterns_choose_and_exclude() {
    let choose = |selection: Selection| {
        let (_, results) = switched_run(&Recording::new(selection));
        let names: Vec<String> = results.columns().iter().map(|c| c.name.clone()).collect();
        names.join(" ")
    };
    assert_eq!(choose(Selection::new(&["load.**"])), "load.a.flow load.b.flow load.a.n.v");
    assert_eq!(
        choose(Selection::new(&["load.*.flow", "battery.*"]).without(&["**.b.*"])),
        "battery.flow load.a.flow"
    );
}

#[test]
fn a_nested_variable_has_its_full_name_and_unit() {
    let (_, results) = switched_run(&Recording::default());
    let current = results.series("load.b.flow").unwrap();
    assert_eq!((current.name(), current.unit().to_string().as_str()), ("load.b.flow", "A"));
    close(current.values()[0], 2.0, 1e-12);
    close(results.values("load.b.flow", "mA").unwrap()[0], 2000.0, 1e-9);
    assert_eq!(results.find(&Selection::new(&["load.**.flow"])).len(), 2);
}

#[test]
fn both_sides_of_an_event_are_recorded() {
    let recordings = [
        Recording::default(),
        Recording::default().keep_every(1000),
        Recording::default().sampling(Sampling::EveryAndEvents(0.3e-3)),
        // An event exactly at a sample.
        Recording::default().sampling(Sampling::EveryAndEvents(0.5e-3)),
    ];
    for recording in recordings {
        let (_, results) = switched_run(&recording);
        let events = results.events();
        assert_eq!(events.len(), 1, "{recording:?}");
        let (before, after) = events[0];
        assert_eq!(after, before + 1);
        let times = results.times().unwrap();
        assert_eq!(times[before].to_bits(), times[after].to_bits());
        close(times[before], 1e-3, 1e-9);
        let current = results.series("load.a.flow").unwrap();
        close(current.si()[before], 2.0, 1e-12);
        close(current.si()[after], 0.0, 1e-12);
        assert_eq!(results.modes("switch.state").unwrap()[before..=after], ["closed", "open"]);
    }
}

#[test]
fn an_interval_and_decimation_reduce_the_rows() {
    let every = Recording::default().sampling(Sampling::Every(0.1e-3));
    let (_, results) = switched_run(&every);
    assert_eq!(results.rows(), 21);
    assert_eq!(results.events().len(), 0);
    let (_, results) = switched_run(&every.keep_every(5));
    let times = results.times().unwrap();
    assert_eq!(times.len(), 5);
    close(times[1], 0.5e-3, 1e-12);
    let every = Recording::default().sampling(Sampling::EveryAndEvents(0.1e-3)).keep_every(5);
    let (_, results) = switched_run(&every);
    assert!(results.rows() <= 8, "{} rows", results.rows());
}

#[test]
fn a_change_from_outside_keeps_the_row_before_it() {
    let mut kit = Kit::new();
    let id = kit.add("Follower", |c| {
        let u = c.input("u", "1", 1.0)?;
        let y = c.variable("y", "1")?;
        c.equation(y, u * 2.0)
    });
    let mut run = kit.simulator(id, 1e-6);
    let mut results = Recording::default().keep_every(1_000_000).attach(&mut run).unwrap();
    results.advance(&mut run, 1.0).unwrap();
    run.set_input("u", 3.0).unwrap();
    results.advance(&mut run, 2.0).unwrap();
    let (before, after) = results.events()[0];
    let y = results.series("y").unwrap();
    assert_eq!((y.si()[before], y.si()[after]), (2.0, 6.0));
    assert_eq!(results.times().unwrap()[before], 1.0);
}

#[test]
fn modes_have_names() {
    let (_, results) = switched_run(&Recording::default());
    assert_eq!(results.mode_at("switch.state", 0.0).unwrap(), Some("closed"));
    assert_eq!(results.mode_at("switch.state", 1.5e-3).unwrap(), Some("open"));
    assert_eq!(results.mode_at("switch.state", -1.0).unwrap(), None);
    let changes = results.mode_changes();
    assert_eq!(changes.len(), 2);
    assert_eq!((changes[1].from.as_deref(), changes[1].to.as_str()), (Some("closed"), "open"));
    let error = results.modes("load.a.flow").unwrap_err();
    assert!(error.to_string().contains("not a mode chart"));
    // Changes of charts that were not chosen are not kept.
    let (_, results) = switched_run(&Recording::new(Selection::new(&["battery.*"])));
    assert_eq!(results.mode_changes().len(), 0);
}

#[test]
fn values_convert_to_commensurate_units() {
    let mut kit = Kit::new();
    let id = kit.add("Mixed", |c| {
        let w = c.variable("speed", "rad/s")?;
        c.equation(&w, q(1500.0, "rpm"))?;
        let t = c.variable("room", "degC")?;
        c.equation(&t, q(25.0, "degC"))?;
        let rise = c.variable("rise", "deltaK")?;
        c.equation(&rise, q(18.0, "deltadegF"))
    });
    let mut run = kit.simulator(id, 1e-6);
    let mut results = Recording::default().attach(&mut run).unwrap();
    results.advance(&mut run, 1.0).unwrap();
    let first = |name: &str, unit: &str| results.values(name, unit).unwrap()[0];
    close(first("speed", "rpm"), 1500.0, 1e-9);
    close(first("speed", "deg/s"), 9000.0, 1e-9);
    close(first("room", "K"), 298.15, 1e-10);
    close(first("room", "degF"), 77.0, 1e-10);
    close(results.series("room").unwrap().values()[0], 25.0, 1e-10);
    close(first("rise", "K"), 10.0, 1e-10);
    close(first("rise", "degC"), 10.0, 1e-10);
    close(first("room", "deltadegC"), 298.15, 1e-10);
    let kelvin = Registry::standard().parse("degC").unwrap();
    let rise = results.series("rise").unwrap();
    close(rise.convert_as(&kelvin, Temperature::Absolute).unwrap()[0], -263.15, 1e-10);

    let error = results.values("speed", "V").unwrap_err().to_string();
    assert!(error.contains("`speed` is in `rad/s` and cannot be converted to `V`"), "{error}");
    let error = results.values("speed", "rmp").unwrap_err().to_string();
    assert!(error.contains("unknown unit `rmp`"), "{error}");
    let error = results.values("sped", "rpm").unwrap_err().to_string();
    assert!(error.contains("did you mean `speed`?"), "{error}");
}

#[test]
fn mistakes_in_a_recording_are_explained() {
    let mut kit = Kit::new();
    let circuit = switched(&mut kit);
    let mut run = kit.simulator(circuit, 1e-6);
    let mut fail = |recording: Recording| text(&recording.attach(&mut run).unwrap_err());
    let message = fail(Recording::new(Selection::new(&["battery.flwo"])));
    assert!(message.contains("no variable matches `battery.flwo`"), "{message}");
    assert!(message.contains("did you mean `battery.flow`?"), "{message}");
    let message = fail(Recording::new(Selection::all().without(&["**"])));
    assert!(message.contains("nothing to record"), "{message}");
    let message = fail(Recording::default().sampling(Sampling::EveryAndEvents(0.0)));
    assert!(message.contains("must be positive"), "{message}");

    let mut results = Recording::default().attach(&mut run).unwrap();
    let snapshot = run.snapshot();
    results.advance(&mut run, 1e-3).unwrap();
    run.restore(&snapshot).unwrap();
    let message = text(&results.advance(&mut run, 1e-3).unwrap_err());
    assert!(message.contains("went back in time"), "{message}");
    run.record(&["battery.flow"], Sampling::Steps).unwrap();
    let message = text(&results.advance(&mut run, 2e-3).unwrap_err());
    assert!(message.contains("does not record what these results expect"), "{message}");

    let nowhere = std::env::temp_dir().join("rustscape-no-such-directory");
    let recording = Recording::default().memory_limit(0).spill_into(nowhere);
    let settings = Settings { fixed_step: Some(1e-5), ..Settings::default() };
    let mut run = kit.simulator_with(circuit, settings);
    let mut results = recording.attach(&mut run).unwrap();
    let message = text(&results.advance(&mut run, 1e-3).unwrap_err());
    assert!(message.contains("temporary file"), "{message}");
}

#[test]
fn the_summary_names_the_busiest_conditions() {
    let mut kit = Kit::new();
    let wave = |frequency: f64| {
        (Expr::time() * q(std::f64::consts::TAU * frequency, "1/s")).apply(UnaryOp::Sin)
    };
    let counter = |kit: &mut Kit, frequency: f64| {
        kit.add("Counter", |c| {
            let count = c.discrete("count", "1", 0.0)?;
            let rising = wave(frequency).combine(rustscape_ir::BinaryOp::Greater, 0.5);
            c.when(rising, &[(&count, count.previous() + 1.0)])
        })
    };
    let (slow, fast) = (counter(&mut kit, 3.0), counter(&mut kit, 20.0));
    let rectifier = kit.add("Rectifier", |c| {
        let (u, y) = (c.variable("u", "1")?, c.variable("y", "1")?);
        c.equation(&u, wave(5.0))?;
        let positive = u.combine(rustscape_ir::BinaryOp::Greater, 0.0);
        c.equation(&y, positive.select(u, 0.0))?;
        let z = c.variable("z", "s")?;
        c.initial(&z, q(0.0, "s"), Priority::High)?;
        c.equation(z.der(), y)
    });
    let parts = [("slow", slow), ("fast", fast), ("inner", rectifier)];
    let id = kit.assemble("Busy", &parts, &[]);
    let mut run = kit.simulator(id, 1e-6);
    let mut results = Recording::new(Selection::new(&["**.count"])).attach(&mut run).unwrap();
    results.advance(&mut run, 0.99).unwrap();
    let summary = summary(&run);
    let counts: Vec<(&str, u64)> =
        summary.sources.iter().map(|s| (s.component.as_str(), s.count)).collect();
    assert_eq!(counts, [("fast", 20), ("inner", 10), ("slow", 3)], "{summary}");
    assert!(summary.work.events >= 32 && summary.work.steps > 32, "{summary}");
    assert!(summary.work.newton_iterations >= summary.work.steps);
    assert!(summary.work.factorisations > 0 && !summary.work.elapsed.is_zero());
    let text = summary.to_string();
    assert!(text.contains("20 x the event on `") && text.contains("recording.rs:"), "{text}");
    assert!(text.contains("10 x the condition `inner.u > 0") && text.contains("in `inner`"));
}

#[test]
fn a_pressure_domain_can_be_recorded_too() {
    // Names of domains and variables do not matter for recording.
    let mut kit = Kit::new();
    let gas = domain(&mut kit.library, "gas", ["p", "bar"], ["mdot", "kg/s"]);
    let tank = kit.add("Tank", |c| {
        let port = c.node("port", gas)?;
        c.branch("mdot", "mdot", port, None)?;
        c.equation(c.across(port, "p")?, q(3.0, "bar"))
    });
    let id = kit.assemble("Plant", &[("tank", tank)], &[]);
    let mut run = kit.simulator(id, 1e-6);
    let mut results = Recording::default().attach(&mut run).unwrap();
    results.advance(&mut run, 1.0).unwrap();
    close(results.values("tank.port.p", "Pa").unwrap()[0], 3e5, 1e-6);
    close(results.series("tank.port.p").unwrap().values()[0], 3.0, 1e-12);
}

#[test]
fn a_run_goes_on_when_the_file_can_be_written_again() {
    let mut kit = Kit::new();
    let circuit = switched(&mut kit);
    let settings = Settings { fixed_step: Some(1e-5), ..Settings::default() };
    let directory = std::env::temp_dir().join(format!("rustscape-late-{}", std::process::id()));
    // With decimation, a row that was left out can come back at the event.
    for (keep_every, until) in [(1, 0.5e-3), (1000, 1.5e-3)] {
        let recording = Recording::default().keep_every(keep_every).memory_limit(0);
        let mut run = kit.simulator_with(circuit, settings.clone());
        let mut expected = recording.attach(&mut run).unwrap();
        expected.advance(&mut run, until).unwrap();

        let mut run = kit.simulator_with(circuit, settings.clone());
        let mut results = recording.spill_into(&directory).attach(&mut run).unwrap();
        let failed = results.advance(&mut run, until).is_err();
        assert_eq!(failed, keep_every == 1);
        std::fs::create_dir(&directory).unwrap();
        results.advance(&mut run, until).unwrap();
        assert_eq!(results.times().unwrap(), expected.times().unwrap());
        assert_eq!(results.events(), expected.events());
        assert_eq!(results.series("load.a.flow"), expected.series("load.a.flow"));
        drop(results);
        std::fs::remove_dir(&directory).unwrap();
    }
}

#[test]
fn rows_of_an_abandoned_branch_do_not_mix_with_new_ones() {
    let mut kit = Kit::new();
    let circuit = switched(&mut kit);
    let mut run = kit.simulator(circuit, 1e-6);
    let recording = Recording::default().sampling(Sampling::Every(0.4e-3));
    let mut results = recording.attach(&mut run).unwrap();
    results.advance(&mut run, 0.5e-3).unwrap();
    let snapshot = run.snapshot();
    results.advance(&mut run, 0.7e-3).unwrap();
    // The next sample would come after the last recorded one.
    run.restore(&snapshot).unwrap();
    let message = text(&results.advance(&mut run, 1e-3).unwrap_err());
    assert!(message.contains("went back in time to 0.0005 s"), "{message}");
}

/// A branch can be taken back with a mark instead.
#[test]
fn results_return_to_a_mark() {
    let mut kit = Kit::new();
    let circuit = switched(&mut kit);
    let mut run = kit.simulator(circuit, 1e-6);
    let mut results = Recording::default().attach(&mut run).unwrap();
    results.advance(&mut run, 0.5e-3).unwrap();
    let (snapshot, mark) = (run.snapshot(), results.mark());
    let early = results.duplicate().unwrap();
    results.advance(&mut run, 2e-3).unwrap();
    assert!(mark.is_within(&results.mark()) && !results.mark().is_within(&mark));
    let expected = results.duplicate().unwrap();

    run.restore(&snapshot).unwrap();
    results.rewind(&mark).unwrap();
    assert_eq!(results.times().unwrap(), early.times().unwrap());
    assert_eq!(results.events(), early.events());
    results.advance(&mut run, 2e-3).unwrap();
    assert!(results.events().len() > early.events().len());
    assert_eq!(results.events(), expected.events());
    let column = results.index("load.a.flow").unwrap();
    assert_eq!(results.in_memory(column).unwrap(), expected.in_memory(column).unwrap());
    assert_eq!(results.times_in_memory().unwrap(), expected.times().unwrap());
}
