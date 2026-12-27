//! Models in pieces, compared with the same models in one piece.

use rustscape::session::{CompileOptions, Model, Options, Project, Results, SplitReport};

/// A component `net` with these parts and connections.
fn net(parts: &str, connections: &str) -> Model {
    let text =
        format!("component net\ncomponents\n{parts}\nend\nconnections\n{connections}\nend\nend\n");
    Project::from_text("net.scape", &text).model(None, &[]).unwrap()
}

fn options(stop: f64, interval: f64) -> Options {
    Options { stop, interval: Some(interval), ..Options::default() }
}

fn whole(model: &Model, options: &Options) -> Results {
    let mut run = model.compile(&CompileOptions::default()).unwrap().simulate(options).unwrap();
    run.run().unwrap();
    run.results()
}

fn split(model: &Model, options: &Options) -> (Results, SplitReport) {
    let split = model.split(&CompileOptions::default()).unwrap();
    let mut run = split.simulate(options).unwrap();
    run.run().unwrap();
    (run.results().unwrap(), run.report())
}

fn difference(a: &Results, b: &Results, names: &[&str]) -> f64 {
    let each = names.iter().map(|name| {
        let (a, b) = (a.column(name).unwrap(), b.column(name).unwrap());
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).fold(0.0_f64, |most, (a, b)| most.max((a - b).abs()))
    });
    each.fold(0.0, f64::max)
}

fn failure<T>(result: Result<T, rustscape::session::Error>) -> String {
    match result {
        Ok(_) => panic!("this should fail"),
        Err(error) => error.to_string(),
    }
}

const SOURCE: &str = "
    source = foundation.electrical.sources.ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
    r = foundation.electrical.elements.resistor(R = {1, 'Ohm'});
    c_1 = foundation.electrical.elements.capacitor(c = {20, 'uF'}, r = {0.1, 'Ohm'});
    c_2 = foundation.electrical.elements.capacitor(c = {20, 'uF'}, r = {0.1, 'Ohm'});
    load = foundation.electrical.elements.resistor(R = {20, 'Ohm'});
    ground = foundation.electrical.elements.reference;";
const WIRES: &str = "
    connect(source.p, r.p);
    connect(r.n, c_1.p, line.p);
    connect(line.n, c_2.p, load.p);
    connect(source.n, c_1.n, c_2.n, load.n, ground.V);";

/// Two networks with one ground and a line between them.
fn line(coupler: &str) -> Model {
    net(&format!("{SOURCE}\nline = {coupler};"), WIRES)
}

fn split_line(delay: f64) -> Model {
    line(&format!(
        "foundation.electrical.couplers.split_inductor(l = {{10, 'mH'}}, delay_time = {{{delay}, 's'}})"
    ))
}

#[test]
fn inductor_differs_by_no_more_than_it_says() {
    let options = options(0.04, 1e-4);
    let ideal = whole(&line("foundation.electrical.elements.inductor(l = {10, 'mH'})"), &options);
    let mut before = f64::INFINITY;
    for delay in [4e-5, 2e-5, 1e-5] {
        let (own, report) = split(&split_line(delay), &options);
        assert_eq!(report.steps.len(), 2);
        assert!((report.window - delay).abs() < 1e-12);
        let error = report.couplers[0].error;
        assert_eq!(report.couplers[0].coupler, "line");
        assert!(error < 0.03 * report.couplers[0].largest, "{report}");
        let far = difference(&ideal, &own, &["source.i", "load.i", "c_2.i"]);
        assert!(far <= error && error < before, "{far} of {error}");
        before = error;
    }
}

#[test]
fn errors_between_the_exchanges_are_seen() {
    // Half a period passes between two exchanges, so that each finds the same phase.
    let text = SOURCE.replace("{50, 'Hz'}", "{1000, 'Hz'}");
    let model = net(
        &format!(
            "{text}\nline = foundation.electrical.couplers.split_inductor(l = {{10, 'mH'}},
                 delay_time = {{0.5, 'ms'}});"
        ),
        WIRES,
    );
    let (own, report) = split(&model, &options(0.05, 1e-5));
    let most = |name: &str| {
        own.column(name).unwrap().iter().fold(0.0_f64, |most, value| most.max(value.abs()))
    };
    let gap = most("line.gap_p").max(most("line.gap_n"));
    let error = report.couplers[0].error;
    assert!((error - gap).abs() < 0.02 * gap, "{gap}, but {error}");
}

#[test]
fn threads_and_grounds_change_nothing() {
    let model = split_line(2e-5);
    let mut last: Option<Results> = None;
    for threads in [1, 2, 4, 8, 16, 0] {
        let (own, _) = split(&model, &Options { threads, ..options(0.02, 1e-4) });
        let columns = own.columns();
        let names: std::collections::BTreeSet<&str> =
            columns.iter().map(|own| own.name.as_str()).collect();
        assert_eq!(names.len(), columns.len(), "each variable once");
        assert!(!names.iter().any(|name| name.contains('#')));
        assert!(names.contains("source.n.v"), "{names:?}");
        if let Some(last) = &last {
            assert_eq!(own.columns().len(), last.columns().len());
            for k in 0..own.columns().len() {
                let bits = |own: &Results| -> Vec<u64> {
                    own.column_at(k).unwrap().iter().map(|value| value.to_bits()).collect()
                };
                assert_eq!(bits(&own), bits(last), "{threads} threads");
            }
        }
        last = Some(own);
    }
    // The same equations in one piece.
    let one = whole(&model, &options(0.02, 1e-4));
    let last = last.unwrap();
    let names = |own: &Results| -> Vec<String> {
        own.columns().iter().map(|own| own.name.clone()).collect()
    };
    assert_eq!(names(&one), names(&last));
    let far = difference(&one, &last, &["load.v", "source.i", "line.gap_p"]);
    assert!(far < 5e-3, "{far}");
}

#[test]
fn a_jump_arrives_after_the_time_of_the_line() {
    let model = net(
        "source = foundation.electrical.sources.dc_voltage(v0 = {10, 'V'});
         signal = foundation.signal.sources.step(t_step = {1.05, 'ms'});
         breaker = foundation.electrical.elements.controlled_switch(R_closed = {50, 'Ohm'});
         line = foundation.electrical.couplers.wave_line(l = {50, 'uH'}, c = {0.02, 'uF'});
         load = foundation.electrical.elements.resistor(R = {50, 'Ohm'});
         ground = foundation.electrical.elements.reference;",
        "connect(source.p, breaker.p); connect(breaker.n, line.p); connect(line.n, load.p);
         connect(source.n, load.n, ground.V); connect(signal.y, breaker.vT);",
    );
    // The line has an impedance of 50 Ohm and a delay of 1 us, and nothing returns.
    let options = Options { stop: 2e-3, interval: Some(1e-7), ..Options::default() };
    let (own, report) = split(&model, &options);
    let (times, near, far) =
        (own.times().unwrap(), own.column("breaker.n.v").unwrap(), own.column("load.v").unwrap());
    for ((time, near), far) in times.iter().zip(near).zip(far) {
        let level = |start: f64| if *time > start { 5.0 } else { 0.0 };
        if (time - 1.05e-3).abs() > 1e-8 {
            assert!((near - level(1.05e-3)).abs() < 1e-4, "{near} at {time}");
        }
        if (time - 1.051e-3).abs() > 1e-8 {
            assert!((far - level(1.051e-3)).abs() < 1e-4, "{far} at {time}");
        }
    }
    assert!(report.couplers[0].error.abs() < 1e-12, "{report}");
}

#[test]
fn events_in_one_piece_do_not_stop_the_other() {
    let model = net(
        "source = foundation.electrical.sources.pulse_voltage(v_high = {100, 'V'},
             t_delay = {0, 's'}, t_rise = {0.1, 'us'}, t_fall = {0.1, 'us'},
             t_width = {20, 'us'}, t_period = {50, 'us'});
         choke = foundation.electrical.elements.inductor(l = {10, 'mH'});
         link = foundation.electrical.couplers.split_capacitor(c = {100, 'uF'},
             delay_time = {20, 'us'});
         coil = foundation.electrical.elements.inductor(l = {1, 'mH'});
         load = foundation.electrical.elements.resistor(R = {20, 'Ohm'});
         ground = foundation.electrical.elements.reference;",
        "connect(source.p, choke.p); connect(choke.n, link.p);
         connect(link.n, coil.p); connect(coil.n, load.p);
         connect(source.n, load.n, ground.V);",
    );
    let (_, report) = split(&model, &options(0.01, 1e-4));
    let (most, least) = (report.steps.iter().max().unwrap(), report.steps.iter().min().unwrap());
    assert!(4 * most > 5 * least, "{report}");
    assert!(report.couplers[0].error < 0.02 * report.couplers[0].largest, "{report}");
}

#[test]
fn couplers_never_add_energy() {
    // A charged capacitor and a coupler make an oscillator without losses.
    for delay in [1e-4, 2e-3, 1e-2] {
        let model = net(
            &format!(
                "a = foundation.electrical.elements.capacitor(c = {{1, 'mF'}}, vc.value = {{10, 'V'}});
                 b = foundation.electrical.elements.capacitor(c = {{1, 'mF'}});
                 line = foundation.electrical.couplers.split_inductor(l = {{10, 'mH'}},
                     delay_time = {{{delay}, 's'}});
                 ground = foundation.electrical.elements.reference;"
            ),
            "connect(a.p, line.p); connect(line.n, b.p); connect(a.n, b.n, ground.V);",
        );
        let (own, _) = split(&model, &options(1.0, 1e-3));
        let (a, b) = (own.column("a.v").unwrap(), own.column("b.v").unwrap());
        for (a, b) in a.iter().zip(b) {
            assert!(a * a + b * b < 100.0 * 1.0001, "{a} and {b}");
        }
    }
}

#[test]
fn volumes_split_hydraulic_networks() {
    let compare = |parts: &str, plain: [&str; 2], own: [&str; 2], stop: f64, names: &[&str]| {
        let options = options(stop, stop / 100.0);
        let ideal = whole(&net(&format!("{parts}\n{}", plain[0]), plain[1]), &options);
        let (result, report) = split(&net(&format!("{parts}\n{}", own[0]), own[1]), &options);
        assert_eq!(report.steps.len(), 2, "{report}");
        let error = report.couplers[0].error;
        assert!(error > 0.0 && error < 0.05 * report.couplers[0].largest, "{report}");
        let far = difference(&ideal, &result, names);
        assert!(far <= error, "{far} of {error}\n{report}");
    };
    compare(
        "pump = foundation.isothermal_liquid.sources.constant_mass_flow(mdot0 = {0.1, 'kg/s'});
         inlet = foundation.isothermal_liquid.elements.constant_volume_chamber(volume = {1, 'l'});
         way = foundation.isothermal_liquid.elements.flow_resistance;
         outlet = foundation.isothermal_liquid.elements.flow_resistance;
         tank = foundation.isothermal_liquid.elements.reservoir;",
        [
            "vessel = foundation.isothermal_liquid.elements.constant_volume_chamber(volume = {5, 'l'});",
            "connect(tank.A, pump.A, outlet.B); connect(pump.B, inlet.A, way.A);
             connect(way.B, vessel.A, outlet.A);",
        ],
        [
            "vessel = foundation.isothermal_liquid.elements.split_volume(volume = {5, 'l'},
                 delay_time = {20, 'us'});
             drain = foundation.isothermal_liquid.elements.reservoir;",
            "connect(tank.A, pump.A); connect(pump.B, inlet.A, way.A); connect(way.B, vessel.A);
             connect(vessel.B, outlet.A); connect(outlet.B, drain.A);",
        ],
        0.05,
        &["way.B.p", "inlet.p"],
    );
}

#[test]
fn messages_name_the_coupler() {
    let limited = line(
        "foundation.electrical.couplers.split_inductor(l = {10, 'mH'}, delay_time = {0.2, 'ms'},
             limit = {10, 'mA'})",
    );
    let mut run =
        limited.split(&CompileOptions::default()).unwrap().simulate(&options(0.04, 1e-4)).unwrap();
    let error = failure(run.run());
    assert!(error.contains("line") && error.contains("exceeds its limit"), "{error}");

    let plain = line("foundation.electrical.elements.inductor");
    let error = failure(plain.split(&CompileOptions::default()));
    assert!(error.contains("no coupler"), "{error}");

    let bridged = net(
        &format!(
            "{SOURCE}\nline = foundation.electrical.couplers.split_inductor;
             bridge = foundation.electrical.elements.resistor;"
        ),
        &format!("{WIRES}\nconnect(bridge.p, line.p); connect(bridge.n, line.n);"),
    );
    let error = failure(bridged.split(&CompileOptions::default()));
    assert!(error.contains("`line`") && error.contains("another way"), "{error}");

    let error = failure(split_line(2e-5).split(&CompileOptions::phasor(50.0)));
    assert!(error.contains("phasors"), "{error}");
    let text = format!(
        "component net\ncomponents\n{SOURCE}
         line = foundation.electrical.couplers.split_inductor;\nend\nconnections\n{WIRES}\nend\nend\n"
    );
    let project = Project::from_text("net.scape", &text);
    let faulty = project.model_with_faults(None, &[], &["open(load.p, from = 1 ms)"]).unwrap();
    let error = failure(faulty.split(&CompileOptions::default()));
    assert!(error.contains("faults"), "{error}");
    let nothing = Options { stop: 0.0, ..Options::default() };
    let error = failure(plain.places_to_split(&CompileOptions::default(), &nothing));
    assert!(error.contains("longer than 0 s"), "{error}");

    let split = split_line(2e-5).split(&CompileOptions::default()).unwrap();
    let error = failure(split.simulate(&Options::default()));
    assert!(error.contains("interval"), "{error}");
}

#[test]
fn warnings_and_idle_couplers_are_told() {
    let text = format!(
        "component net\ncomponents\n{SOURCE}
         line = foundation.electrical.couplers.split_inductor;
         idle = foundation.electrical.couplers.split_inductor;
         back = foundation.electrical.elements.resistor;\nend\nequations
         assert(load.v < {{10, 'V'}}, 'too much', Action = simscape.enum.assert.action.warn);\nend
         connections\n{WIRES}\nconnect(idle.p, back.p, load.p); connect(idle.n, back.n);\nend\nend\n"
    );
    let model = Project::from_text("net.scape", &text).model(None, &[]).unwrap();
    let split = model.split(&CompileOptions::default()).unwrap();
    let mut run = split.simulate(&options(0.005, 1e-4)).unwrap();
    run.run().unwrap();
    let warnings = run.warnings();
    assert!(warnings.iter().any(|own| own.message.contains("too much")), "{warnings:?}");
    let report = run.report();
    assert_eq!(report.idle, ["idle"]);
    assert!(report.to_string().contains("separate nothing: idle"), "{report}");
}

/// A chain of sections with an inductor `tie` after some of them.
fn chain(sections: usize, at: usize) -> Model {
    let mut parts = "source = foundation.electrical.sources.ac_voltage(amp = {100, 'V'});
        ground = foundation.electrical.elements.reference;
        tie = foundation.electrical.elements.inductor(l = {50, 'mH'});\n"
        .to_owned();
    let mut wires = "connect(source.p, w_1.p); connect(source.n, ground.V);\n".to_owned();
    for k in 1..=sections {
        parts.extend([format!(
            "w_{k} = foundation.electrical.elements.resistor(R = {{0.01, 'Ohm'}});
             c_{k} = foundation.electrical.elements.capacitor(c = {{1, 'uF'}}, r = {{1, 'Ohm'}});
             g_{k} = foundation.electrical.elements.resistor(R = {{1, 'kOhm'}});\n"
        )]);
        wires.extend([format!(
            "connect(w_{k}.n, c_{k}.p, g_{k}.p); connect(c_{k}.n, g_{k}.n, ground.V);\n"
        )]);
        if k == at {
            wires.extend([format!("connect(w_{k}.n, tie.p); connect(tie.n, w_{}.p);\n", k + 1)]);
        } else if k < sections {
            wires.extend([format!("connect(w_{k}.n, w_{}.p);\n", k + 1)]);
        }
    }
    net(&parts, &wires)
}

#[test]
fn places_are_proposed_where_the_parts_are_even() {
    let options = Options { stop: 0.02, threads: 2, ..Options::default() };
    let find = |model: &Model| model.places_to_split(&CompileOptions::default(), &options).unwrap();
    let even = find(&chain(20, 10));
    assert_eq!(even.places.len(), 1, "{even}");
    let place = &even.places[0];
    assert_eq!(place.component, "tie");
    assert!((place.shares[0] - 0.5).abs() < 0.05, "{even}");
    assert!((place.error - 0.01 * place.largest).abs() < 0.002 * place.largest, "{even}");
    let uneven = find(&chain(20, 2));
    assert!(uneven.places[0].gain < place.gain, "{uneven}");
    assert!(uneven.together.is_empty() && uneven.reason.is_some(), "{uneven}");

    // What was proposed keeps its promise.
    let (_, report) = split(
        &line(&format!(
            "{}(l = {{10, 'mH'}}, delay_time = {{{}, 's'}})",
            "foundation.electrical.couplers.split_inductor",
            find(&line("foundation.electrical.elements.inductor(l = {10, 'mH'})")).places[0]
                .delay_time
        )),
        &self::options(0.02, 1e-4),
    );
    assert!(report.couplers[0].error < 0.011 * report.couplers[0].largest, "{report}");
}

#[test]
fn nothing_to_gain_has_a_reason() {
    let options = Options { stop: 0.02, threads: 4, ..Options::default() };
    let find = |model: &Model| model.places_to_split(&CompileOptions::default(), &options).unwrap();
    let small = find(&line("foundation.electrical.elements.inductor(l = {10, 'mH'})"));
    assert!(small.together.is_empty() && small.gain <= 1.0, "{small}");
    assert!(small.to_string().contains("gains nothing: "), "{small}");
    let none = find(&line("foundation.electrical.elements.resistor"));
    assert!(none.reason.unwrap().contains("no inductor or spring"));
    let ring = net(
        &format!(
            "{SOURCE}\nline = foundation.electrical.elements.inductor;
             second = foundation.electrical.elements.inductor;"
        ),
        &format!("{WIRES}\nconnect(second.p, line.p); connect(second.n, line.n);"),
    );
    assert!(find(&ring).reason.unwrap().contains("none of its 2"));
}
