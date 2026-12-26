//! Events, control of a run and messages about failures.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{close, compiled, simulator, single, text, tight};
use rustscape_compile::{InputDerivative, NominalSource, Options, compile};
use rustscape_ir::{
    BinaryOp, ComponentBuilder, Expr, HostError, Library, Model, Operator, Priority, UnaryOp,
};
use rustscape_solve::{
    Progress, Sampling, Settings, Simulator, Start, interruptible, is_interruptible,
};
use rustscape_units::Unit;

const G: f64 = 9.81;

fn second() -> Expr {
    Expr::quantity(1.0, "s")
}

fn below(a: impl Into<Expr>, b: impl Into<Expr>) -> Expr {
    a.into().combine(BinaryOp::Less, b)
}

/// A ball dropped from 1 m that keeps 80 % of its speed at each impact.
fn ball() -> Model {
    single(|c| {
        let x = c.variable("x", "m")?;
        let kick = c.discrete("kick", "m/s", Expr::quantity(0.0, "m/s"))?;
        c.initial(&x, Expr::quantity(1.0, "m"), Priority::High)?;
        let hit = below(&x, Expr::quantity(0.0, "m"));
        let v = c.operator(
            "v",
            &Operator::Integral {
                input: Expr::quantity(-G, "m/s^2"),
                initial: kick.clone(),
                reset: Some(hit.clone()),
            },
        )?;
        c.equation(x.der(), &v)?;
        c.when(hit, &[(&kick, -0.8 * v)])
    })
}

#[test]
fn a_ball_bounces_at_the_right_times() {
    let mut run = simulator(&ball(), tight(1e-10));
    run.advance(2.0).unwrap();
    let trace = run.trace();
    let kicks = trace.get("kick").unwrap();
    let mut impacts = Vec::new();
    for k in 1..kicks.len() {
        if kicks[k].to_bits() != kicks[k - 1].to_bits() {
            impacts.push(trace.times[k]);
        }
    }
    let first = (2.0 / G).sqrt();
    let mut expected = first;
    let mut flight = 2.0 * first;
    assert!(impacts.len() >= 3, "{impacts:?}");
    for time in impacts {
        println!("{time} off by {:e}", time - expected);
        close(time, expected, 1e-9);
        flight *= 0.8;
        expected += flight;
    }
}

fn clipped(quiet: bool) -> Model {
    single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let late = Expr::quantity(0.7, "s").combine(BinaryOp::Less, Expr::time());
        let late = if quiet { late.quiet() } else { late };
        c.equation(x.der() * second(), late.select(0.0, 1.0))
    })
}

#[test]
fn a_kink_is_found_unless_it_is_quiet() {
    let doubled = |quiet: bool| {
        let mut run = simulator(&clipped(quiet), Settings::default());
        run.advance(2.0).unwrap();
        let times = run.trace().times.clone();
        let twice = times.windows(2).filter(|pair| pair[0].to_bits() == pair[1].to_bits()).count();
        (twice, run.value("x").unwrap(), times)
    };
    let (events, x, times) = doubled(false);
    assert_eq!(events, 1);
    assert!(times.iter().any(|t| (t - 0.7).abs() < 1e-9));
    close(x, 0.7, 1e-8);
    let (events, x, _) = doubled(true);
    assert_eq!(events, 0);
    close(x, 0.7, 1e-3);
}

/// A rectifier with an ideal diode, which changes the structure.
#[test]
fn an_ideal_rectifier_changes_its_structure() {
    let model = single(|c| {
        let (v, i, u) = (c.variable("v", "V")?, c.variable("i", "A")?, c.variable("u", "V")?);
        c.initial(&v, Expr::quantity(0.0, "V"), Priority::High)?;
        let wave = (2.0 * std::f64::consts::PI * Expr::time() / second()).apply(UnaryOp::Sin);
        // Voltage across the diode and current through it with 1 Ohm in series.
        c.equation(Expr::quantity(1.0, "V") * wave, &u + Expr::quantity(1.0, "Ohm") * &i + &v)?;
        let (volt, amp) = (Expr::quantity(1.0, "V"), Expr::quantity(1.0, "A"));
        let s = c.variable("s", "1")?;
        let on = Expr::from(0.0).combine(BinaryOp::Less, &s);
        c.equation(&u / volt, on.select(0.0, &s))?;
        c.equation(&i / amp, on.select(&s, 0.0))?;
        c.equation(i, Expr::quantity(0.1, "F") * v.der() + v / Expr::quantity(20.0, "Ohm"))
    });
    let mut run = simulator(&model, tight(1e-8));
    run.record(&["v", "i", "u"], Sampling::Every(0.001)).unwrap();
    run.advance(3.0).unwrap();
    let trace = run.trace();
    let (i, u) = (trace.get("i").unwrap(), trace.get("u").unwrap());
    assert!(i.iter().all(|i| *i > -1e-6) && u.iter().all(|u| *u < 1e-6));
    assert!(i.iter().zip(u).all(|(i, u)| (i * u).abs() < 1e-9));
    assert!(run.value("v").unwrap() > 0.3);
    assert_eq!(run.model().modes_analysed(), 2);
}

/// A new structure begins with a choice of states of its own, which need not suit
/// the place where the model is. A point on a circle that moves along is where
/// one of its coordinates tells nothing about the other, while a switch
/// elsewhere closes.
#[test]
fn states_suit_the_place_where_the_structure_changes() {
    for (place, speed) in
        [((1.0, 1e-110), 0.0), ((1e-110, 1.0), 0.0), ((1.0, 0.0), 0.5), ((0.0, 1.0), 0.5)]
    {
        let model = single(|c| {
            let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
            let (vx, vy) = (c.variable("vx", "1/s")?, c.variable("vy", "1/s")?);
            let pull = c.variable("pull", "1/s^2")?;
            c.initial(&x, Expr::from(0.3 + place.0), Priority::High)?;
            c.initial(&y, Expr::from(0.7 + place.1), Priority::High)?;
            let (along, rate) = if place.0 < 0.5 { (&vx, 1.1) } else { (&vy, 0.9) };
            c.initial(along, Expr::quantity(rate + speed, "1/s"), Priority::High)?;
            let (across, up) = (c.variable("a", "1")?, c.variable("b", "1")?);
            c.initial(&across, Expr::from(0.3), Priority::High)?;
            c.initial(&up, Expr::from(0.7), Priority::High)?;
            c.equation(across.der(), Expr::quantity(1.1, "1/s"))?;
            c.equation(up.der(), Expr::quantity(0.9, "1/s"))?;
            c.equation(x.der(), &vx)?;
            c.equation(y.der(), &vy)?;
            c.equation(vx.der(), -&pull * (&x - &across))?;
            c.equation(vy.der(), -pull * (&y - &up))?;
            c.equation((&x - across).pow(2.0) + (&y - up).pow(2.0), Expr::from(1.0))?;
            // Either the current or the voltage of the switch is zero.
            let (flow, drop) = (c.variable("i", "1")?, c.variable("u", "1")?);
            c.equation(&flow + &drop, Expr::from(2.0))?;
            let since = c.variable("s", "1")?;
            c.equation(&since, Expr::time() / second() - 1e-9)?;
            let on = Expr::from(0.0).combine(BinaryOp::Less, &since);
            c.equation(Expr::from(0.0), on.select(drop, flow))
        });
        let mut run = simulator(&model, tight(1e-8));
        run.advance(1.0).unwrap_or_else(|error| panic!("{place:?} {speed}: {error:?}"));
        assert_eq!(run.model().modes_analysed(), 2);
        close(run.value("i").unwrap(), 2.0, 1e-12);
        let (along, centre) = if place.0 < 0.5 { ("x", 1.4) } else { ("y", 1.6) };
        close(run.value(along).unwrap(), centre + speed.sin(), 1e-6);
    }
}

#[test]
fn a_pendulum_passes_every_position() {
    // Swings through more than a full right angle, so no coordinate can be the
    // state all the time.
    let model = single(|c| {
        let (x, y) = (c.variable("x", "m")?, c.variable("y", "m")?);
        let (vx, vy) = (c.variable("vx", "m/s")?, c.variable("vy", "m/s")?);
        let pull = c.variable("pull", "1/s^2")?;
        c.initial(&x, Expr::quantity(1.0, "m"), Priority::High)?;
        c.initial(&vy, Expr::quantity(0.0, "m/s"), Priority::High)?;
        c.initial(&y, Expr::quantity(0.0, "m"), Priority::Low)?;
        c.equation(x.der(), &vx)?;
        c.equation(y.der(), &vy)?;
        c.equation(vx.der(), -&pull * &x)?;
        c.equation(vy.der(), -pull * &y - Expr::quantity(G, "m/s^2"))?;
        c.equation(x.pow(2.0) + y.pow(2.0), Expr::quantity(1.0, "m^2"))
    });
    let mut run = simulator(&model, tight(1e-8));
    run.advance(5.0).unwrap();
    let trace = run.trace();
    let get = |name| trace.get(name).unwrap();
    for k in 0..trace.times.len() {
        let (x, y, vx, vy) = (get("x")[k], get("y")[k], get("vx")[k], get("vy")[k]);
        close(x.hypot(y), 1.0, 1e-6);
        close(f64::midpoint(vx * vx, vy * vy) + G * y, 0.0, 1e-4);
    }
    // Period of a swing from the horizontal: 4 K(1/2) sqrt(l / g).
    let period = 4.0 * 1.854_074_677_301_372 / G.sqrt();
    let xs = get("x");
    let back = (1..xs.len()).find(|k| trace.times[*k] > 0.7 * period && xs[*k] > 0.0).unwrap();
    let part = xs[back - 1] / (xs[back - 1] - xs[back]);
    let time = trace.times[back - 1] + part * (trace.times[back] - trace.times[back - 1]);
    close(time, 0.75 * period, 1e-4);
}

fn driven() -> Model {
    single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let u = c.input("u", "1", 1.0)?;
        c.equation(x.der() * second(), u - x)
    })
}

#[test]
fn inputs_change_between_advances() {
    let mut run = simulator(&driven(), Settings::default());
    assert_eq!(run.advance(1.0).unwrap(), Progress::Reached);
    close(run.time(), 1.0, 0.0);
    let first = 1.0 - (-1.0_f64).exp();
    close(run.value("x").unwrap(), first, 1e-5);
    run.set_input("u", -2.0).unwrap();
    run.advance(3.0).unwrap();
    close(run.value("x").unwrap(), -2.0 + (first + 2.0) * (-2.0_f64).exp(), 1e-5);
    assert!(run.set_input("nothing", 1.0).is_err());
    assert!(run.set_input("u", f64::NAN).is_err());
    assert!(run.advance(1.0).is_err());
}

#[test]
fn a_snapshot_resumes_the_run() {
    for model in [driven(), ball()] {
        let shared = compiled(&model);
        let settings = tight(1e-8);
        let mut whole = Simulator::new(shared.clone(), settings.clone()).unwrap();
        whole.record(&["x"], Sampling::Every(0.01)).unwrap();
        whole.advance(0.8).unwrap();
        let saved = whole.snapshot();
        whole.advance(1.6).unwrap();
        let expected = whole.trace().clone();

        let mut other = Simulator::new(shared, settings).unwrap();
        other.restore(&saved).unwrap();
        other.advance(1.6).unwrap();
        close(other.value("x").unwrap(), whole.value("x").unwrap(), 1e-7);

        whole.restore(&saved).unwrap();
        whole.advance(1.6).unwrap();
        assert_eq!(whole.trace().times, expected.times);
        for (a, b) in whole.trace().values[0].iter().zip(&expected.values[0]) {
            close(*a, *b, 1e-7);
        }
        let mut stranger = simulator(&model, Settings::default());
        assert!(stranger.restore(&saved).is_err());
    }
}

#[test]
fn a_cancelled_run_can_be_continued() {
    let mut run = simulator(&driven(), Settings { fixed_step: Some(1e-5), ..Settings::default() });
    run.advance(0.001).unwrap();
    let cancel = run.canceller();
    let thread = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(30));
        cancel.cancel();
    });
    assert_eq!(run.advance(1e6).unwrap(), Progress::Cancelled);
    thread.join().unwrap();
    let time = run.time();
    assert!(time > 0.0 && time < 1e6);
    assert_eq!(run.trace().times.last(), Some(&time));
    close(run.value("x").unwrap(), 1.0 - (-time).exp(), 1e-4);
    assert_eq!(run.advance(time + 0.1).unwrap(), Progress::Reached);
}

#[test]
fn a_run_can_be_interrupted_from_its_own_thread() {
    let steps = Settings { fixed_step: Some(1e-2), ..Settings::default() };
    let mut run = simulator(&driven(), steps);
    let calls = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&calls);
    let check = move || match count.fetch_add(1, Ordering::Relaxed) {
        20 => Err(HostError::new("enough", 7_u8)),
        _ => Ok(()),
    };
    let error = interruptible(check, || {
        let error = run.advance(1e6).unwrap_err().remove(0);
        // It is not asked again.
        assert!(run.advance(1e6).is_err());
        error
    });
    assert_eq!((calls.load(Ordering::Relaxed), error.code.as_deref()), (21, Some("interrupted")));
    assert_eq!(error.cause.unwrap().error.value::<u8>(), Some(&7));
    // The first question is that of the start.
    let time = run.time();
    close(time, 0.19, 1e-12);
    assert_eq!(run.trace().times.last(), Some(&time));
    assert!(!is_interruptible());
    assert_eq!(run.advance(1.0).unwrap(), Progress::Reached);
    close(run.value("x").unwrap(), 1.0 - (-1.0_f64).exp(), 1e-4);
}

#[test]
fn parameters_change_during_a_run() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        let goal = c.parameter("goal", 1.0, "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        c.equation(x.der() * second(), goal - x)
    });
    let options = Options { adjustable: vec!["goal".into()], ..Options::default() };
    let shared = Arc::new(compile(&model, &options).unwrap());
    let mut run = Simulator::new(shared, Settings::default()).unwrap();
    run.advance(1.0).unwrap();
    let first = run.value("x").unwrap();
    run.set_parameter("goal", 3.0).unwrap();
    run.advance(2.0).unwrap();
    close(run.value("x").unwrap(), 3.0 + (first - 3.0) * (-1.0_f64).exp(), 1e-5);
    assert!(run.set_parameter("x", 1.0).is_err());
}

#[test]
fn host_functions_take_part_in_the_equations() {
    let mut library = Library::new();
    let square = library.add_host_function("square", &["1"], "1", &[None]).unwrap();
    let mut c = ComponentBuilder::new(&library, "Test");
    // One use that depends on time alone, together with its derivative.
    let ramp = Expr::call(square, vec![Expr::time() / second()]);
    let known = c.variable("known", "1").unwrap();
    let rate = c.variable("rate", "1").unwrap();
    c.equation(&known, ramp).unwrap();
    c.equation(rate, known.der() * second()).unwrap();
    let x = c.variable("x", "1").unwrap();
    c.initial(&x, 1.0, Priority::High).unwrap();
    c.equation(x.der() * second(), -Expr::call(square, vec![x])).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = library.flatten(id).unwrap();
    let mut run = simulator(&model, Settings::default());
    let message = text(&run.advance(1.0).unwrap_err());
    assert!(message.contains("square"), "{message}");
    run.set_host_functions(Arc::new(|_, values: &[f64], _| Ok(values[0] * values[0])));
    run.advance(3.0).unwrap();
    close(run.value("x").unwrap(), 0.25, 1e-5);
    close(run.value("known").unwrap(), 9.0, 1e-9);
    close(run.value("rate").unwrap(), 6.0, 1e-5);
}

/// A capacitor directly at an input: its current is the input's derivative.
fn tied() -> Model {
    single(|c| {
        let (v, i) = (c.variable("v", "V")?, c.variable("i", "A")?);
        let u = c.input("u", "V", Expr::quantity(1.0, "V"))?;
        c.equation(&v, u)?;
        c.equation(i, Expr::quantity(2.0, "F") * v.der())
    })
}

#[test]
fn derivatives_of_inputs_need_an_option() {
    let system = |options: &Options| {
        compile(&tied(), options).and_then(|compiled| {
            let mode = compiled.mode(|_, _| true);
            compiled.system(&mode).map(|_| Arc::new(compiled))
        })
    };
    let message = text(&system(&Options::default()).unwrap_err());
    for part in ["`u`", "supply", "filter", "steps"] {
        assert!(message.contains(part), "{part} is missing in {message}");
    }
    let with = |option| {
        let input_derivatives = [("u".to_owned(), option)].into();
        let compiled = system(&Options { input_derivatives, ..Options::default() }).unwrap();
        let mut run = Simulator::new(compiled, tight(1e-8)).unwrap();
        run.start(&Start::Targets).unwrap();
        run
    };

    let mut run = with(InputDerivative::Zero);
    run.set_input("u", 3.0).unwrap();
    run.advance(1.0).unwrap();
    close(run.value("v").unwrap(), 3.0, 1e-9);
    close(run.value("i").unwrap(), 0.0, 1e-9);

    let mut run = with(InputDerivative::Supplied);
    run.set_input_ramp("u", 1.0, 0.5).unwrap();
    run.advance(2.0).unwrap();
    close(run.value("v").unwrap(), 2.0, 1e-9);
    close(run.value("i").unwrap(), 1.0, 1e-9);

    let mut run = with(InputDerivative::Filtered(0.1));
    close(run.value("v").unwrap(), 1.0, 1e-9);
    run.set_input("u", 2.0).unwrap();
    run.advance(0.1).unwrap();
    let left = (-1.0_f64).exp();
    close(run.value("v").unwrap(), 2.0 - left, 1e-6);
    close(run.value("i").unwrap(), 2.0 * left / 0.1, 1e-4);

    let input_derivatives = [("x".to_owned(), InputDerivative::Zero)].into();
    assert!(compile(&tied(), &Options { input_derivatives, ..Options::default() }).is_err());
}

#[test]
fn typical_sizes_come_from_three_places() {
    let model = single(|c| {
        let own = c.variable("own", "V")?;
        c.nominal(&own, 0.5)?;
        for (name, unit) in [("table", "mV"), ("unit", "kPa")] {
            let x = c.variable(name, unit)?;
            c.equation(x, Expr::quantity(1.0, unit))?;
        }
        c.equation(own, Expr::quantity(1.0, "V"))
    });
    let kilovolt: Unit = rustscape_units::Registry::default().parse("kV").unwrap();
    let options = Options { nominals: vec![(2.0, kilovolt)], ..Options::default() };
    let compiled = compile(&model, &options).unwrap();
    let scaling = |name| compiled.scaling(compiled.symbol(name, 0).unwrap());
    assert_eq!(scaling("own"), (0.5, NominalSource::Variable));
    assert_eq!(scaling("table"), (2000.0, NominalSource::Table));
    assert_eq!(scaling("unit"), (1000.0, NominalSource::Unit));
}

#[test]
fn failures_name_what_went_wrong() {
    let run = |model: &Model| {
        let mut run = simulator(model, Settings::default());
        let message = text(&run.advance(3.0).unwrap_err());
        // What was reached before stays available.
        assert_eq!(run.trace().times.last().copied().unwrap_or(0.0), run.time());
        (message, run.time())
    };
    let expect = |(message, _): &(String, f64), parts: &[&str]| {
        for part in parts {
            assert!(message.contains(part), "{part} is missing in {message}");
        }
    };

    // A solution that grows without limit at 1 s.
    let blow_up = run(&single(|c| {
        let (calm, wild) = (c.variable("calm", "1")?, c.variable("wild", "1")?);
        c.initial(&wild, 1.0, Priority::High)?;
        c.equation(calm.der() * second(), -calm)?;
        c.equation(wild.der() * second(), wild.pow(2.0))
    }));
    expect(&blow_up, &["too small", "`wild`"]);
    close(blow_up.1, 1.0, 1e-2);

    // An equation that has a solution only until 1 s.
    let gone = run(&single(|c| {
        let y = c.variable("lost", "1")?;
        c.initial(&y, 1.0, Priority::Low)?;
        c.equation(y.pow(2.0), 1.0 - Expr::time() / second())
    }));
    expect(&gone, &["`lost`", "events.rs"]);

    // Outside the domain of a function.
    let domain = run(&single(|c| {
        let y = c.variable("root", "1")?;
        c.initial(&y, 1.0, Priority::High)?;
        let inside = (1.0 - Expr::time() / second()).apply(UnaryOp::Sqrt);
        c.equation(y.der() * second(), inside - y)
    }));
    expect(&domain, &["too small", "events.rs"]);

    // A relay without hysteresis.
    let relay = run(&single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 1.0, Priority::High)?;
        let high = Expr::from(0.0).combine(BinaryOp::Less, &x);
        c.equation(x.der() * second(), high.select(-1.0, 1.0))
    }));
    expect(&relay, &["never settle", "hysteresis"]);
    close(relay.1, 1.0, 1e-6);

    // A condition that contradicts its own result.
    let paradox = run(&single(|c| {
        let y = c.variable("y", "1")?;
        let high = Expr::from(0.5).combine(BinaryOp::Less, &y);
        c.equation(y, high.select(0.0, 1.0))
    }));
    expect(&paradox, &["never settle", "events.rs"]);
}

#[test]
fn senseless_settings_are_refused() {
    for settings in [
        Settings { relative_tolerance: 0.0, ..Settings::default() },
        Settings { fixed_step: Some(-1.0), ..Settings::default() },
        Settings { max_step: Some(f64::NAN), ..Settings::default() },
        Settings { micro_step_limit: 0, ..Settings::default() },
    ] {
        assert!(Simulator::new(compiled(&driven()), settings).is_err());
    }
}
