//! Accuracy of integration against closed forms and published solutions.
//!
//! The stiff problems and their reference solutions are from the Test Set for
//! Initial Value Problem Solvers, University of Bari,
//! <https://archimede.uniba.it/~testset/>.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use common::{close, parts::electrical, simulator, single, tight};
use rustscape_ir::{ComponentBuilder, Diagnostic, Expr, Model, Priority, UnaryOp};
use rustscape_solve::{Method, Sampling, Settings, Simulator};

fn second() -> Expr {
    Expr::quantity(1.0, "s")
}

/// Plain numbers `y1`, `y2`, ... with starting values.
fn unknowns(c: &mut ComponentBuilder, start: &[f64]) -> Result<Vec<Expr>, Diagnostic> {
    let mut list = Vec::new();
    for (k, value) in start.iter().enumerate() {
        let y = c.variable(&format!("y{}", k + 1), "1")?;
        c.initial(&y, *value, Priority::High)?;
        list.push(y);
    }
    Ok(list)
}

/// A system `y' = f(y)` with time in seconds.
fn ode(start: &[f64], rates: impl FnOnce(&[Expr]) -> Vec<Expr>) -> Model {
    single(|c| {
        let y = unknowns(c, start)?;
        for (y, rate) in y.iter().zip(rates(&y)) {
            c.equation(y.der() * second(), rate)?;
        }
        Ok(())
    })
}

/// Largest error at the end relative to the reference.
fn compare(model: &Model, tolerance: f64, end: f64, reference: &[f64], floor: f64) -> f64 {
    let settings = Settings { absolute_tolerance: tolerance * floor, ..tight(tolerance) };
    let mut run = simulator(model, settings);
    run.record(&["y1"], Sampling::Steps).unwrap();
    run.advance(end).unwrap();
    let errors = reference.iter().enumerate().map(|(k, expected)| {
        let actual = run.value(&format!("y{}", k + 1)).unwrap();
        (actual - expected).abs() / (expected.abs() + floor)
    });
    let error = errors.fold(0.0, f64::max);
    println!("tolerance {tolerance:e}: error {error:e}, {} steps", run.trace().times.len());
    error
}

#[test]
fn robertson() {
    let model = ode(&[1.0, 0.0, 0.0], |y| {
        let slow = 0.04 * &y[0];
        let back = 1e4 * &y[1] * &y[2];
        let fast = 3e7 * &y[1] * &y[1];
        vec![&back - &slow, slow - back - &fast, fast]
    });
    let reference =
        [0.208_334_014_970_125_5e-7, 0.833_336_077_033_471_3e-13, 0.999_999_979_166_505];
    let error = compare(&model, 1e-8, 1e11, &reference, 1e-10);
    assert!(error < 1e-3, "{error}");
}

#[test]
fn hires() {
    let start = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0057];
    let model = ode(&start, |y| {
        let pair = 280.0 * &y[5] * &y[7];
        let last = &pair - 1.81 * &y[6];
        vec![
            -1.71 * &y[0] + 0.43 * &y[1] + 8.32 * &y[2] + 0.0007,
            1.71 * &y[0] - 8.75 * &y[1],
            -10.03 * &y[2] + 0.43 * &y[3] + 0.035 * &y[4],
            8.32 * &y[1] + 1.71 * &y[2] - 1.12 * &y[3],
            -1.745 * &y[4] + 0.43 * (&y[5] + &y[6]),
            -pair + 0.69 * &y[3] + 1.71 * &y[4] - 0.43 * &y[5] + 0.69 * &y[6],
            last.clone(),
            -last,
        ]
    });
    let reference = [
        0.737_131_257_332_566_8e-3,
        0.144_248_572_631_618_5e-3,
        0.588_872_974_096_757_5e-4,
        0.117_565_134_328_314_9e-2,
        0.238_635_619_883_133_1e-2,
        0.623_896_825_274_279_6e-2,
        0.284_999_839_518_576_9e-2,
        0.285_000_160_481_423_1e-2,
    ];
    let error = compare(&model, 1e-8, 321.8122, &reference, 1e-4);
    assert!(error < 1e-5, "{error}");
}

/// The transistor amplifier. Its capacitors make it a system with algebraic
/// equations.
fn amplifier() -> Model {
    single(|c| {
        let y = unknowns(c, &[0.0, 3.0, 3.0, 6.0, 3.0, 3.0, 6.0, 0.0])?;
        let supply = 6.0;
        let diode = |a: &Expr, b: &Expr| 1e-6 * (((a - b) / 0.026).apply(UnaryOp::Exp) - 1.0);
        let phase = 200.0 * std::f64::consts::PI * Expr::time() / second();
        let signal = 0.1 * phase.apply(UnaryOp::Sin);
        let (first, second_) = (diode(&y[1], &y[2]), diode(&y[4], &y[5]));
        let flow = |farads: f64, voltage: Expr| farads * voltage.der() * second();
        let r = 9000.0;
        c.equation(flow(1e-6, &y[1] - &y[0]), (&y[0] - signal) / 1000.0)?;
        c.equation(flow(1e-6, &y[0] - &y[1]), &y[1] / r + (&y[1] - supply) / r + 0.01 * &first)?;
        c.equation(flow(-2e-6, y[2].clone()), &y[2] / r - &first)?;
        c.equation(flow(3e-6, &y[4] - &y[3]), (&y[3] - supply) / r + 0.99 * &first)?;
        c.equation(flow(3e-6, &y[3] - &y[4]), &y[4] / r + (&y[4] - supply) / r + 0.01 * &second_)?;
        c.equation(flow(-4e-6, y[5].clone()), &y[5] / r - &second_)?;
        c.equation(flow(5e-6, &y[7] - &y[6]), (&y[6] - supply) / r + 0.99 * &second_)?;
        c.equation(flow(5e-6, &y[6] - &y[7]), &y[7] / r)
    })
}

#[test]
fn transistor_amplifier() {
    let reference = [
        -0.556_214_501_226_270_9e-2,
        0.300_652_247_190_304_2e1,
        0.284_995_878_860_812_8e1,
        0.292_642_253_620_624_1e1,
        0.270_461_786_501_055_4e1,
        0.276_183_777_839_314_5e1,
        0.477_092_763_161_677_2e1,
        0.123_699_586_809_154_8e1,
    ];
    let error = compare(&amplifier(), 1e-7, 0.2, &reference, 1.0);
    assert!(error < 1e-4, "{error}");
}

#[test]
fn ring_modulator() {
    let model = ode(&[0.0; 15], |y| {
        let (c, cs, cp) = (1.6e-8, 2e-12, 1e-8);
        let wave =
            |rate: f64| (rate * std::f64::consts::PI * Expr::time() / second()).apply(UnaryOp::Sin);
        let (one, two) = (0.5 * wave(2e3), 2.0 * wave(2e4));
        let diode = |u: Expr| 40.672_864_02e-9 * ((17.749_333_2 * u).apply(UnaryOp::Exp) - 1.0);
        let q1 = diode(&y[2] - &y[4] - &y[6] - &two);
        let q2 = diode(-&y[3] + &y[5] - &y[6] - &two);
        let q3 = diode(&y[3] + &y[4] + &y[6] + &two);
        let q4 = diode(-&y[2] - &y[5] + &y[6] + &two);
        vec![
            (&y[7] - 0.5 * &y[9] + 0.5 * &y[10] + &y[13] - &y[0] / 25e3) / c,
            (&y[8] - 0.5 * &y[11] + 0.5 * &y[12] + &y[14] - &y[1] / 25e3) / c,
            (&y[9] - &q1 + &q4) / cs,
            (-&y[10] + &q2 - &q3) / cs,
            (&y[11] + &q1 - &q3) / cs,
            (-&y[12] - &q2 + &q4) / cs,
            (-&y[6] / 50.0 + q1 + q2 - q3 - q4) / cp,
            -&y[0] / 4.45,
            -&y[1] / 4.45,
            (0.5 * &y[0] - &y[2] - 17.3 * &y[9]) / 5e-4,
            (-0.5 * &y[0] + &y[3] - 17.3 * &y[10]) / 5e-4,
            (0.5 * &y[1] - &y[4] - 17.3 * &y[11]) / 5e-4,
            (-0.5 * &y[1] + &y[5] - 17.3 * &y[12]) / 5e-4,
            (-&y[0] + one - (50.0 + 36.3) * &y[13]) / 2e-3,
            (-&y[1] - (600.0 + 36.3) * &y[14]) / 2e-3,
        ]
    });
    let reference = [
        -0.233_905_735_848_674_5e-1,
        -0.736_748_548_554_082_5e-2,
        0.258_295_670_929_116_9,
        -0.406_446_572_128_345,
        -0.403_945_566_514_979_4,
        0.260_796_676_542_294_3,
        0.110_676_186_126_997_5,
        0.293_990_434_243_559_6e-6,
        -0.284_002_993_364_232_9e-7,
        0.726_719_826_726_455_3e-3,
        0.792_948_719_696_084e-3,
        -0.725_528_349_569_896_5e-3,
        -0.794_140_196_852_652_1e-3,
        0.708_849_541_697_611_4e-4,
        0.239_005_907_523_657e-4,
    ];
    let error = compare(&model, 1e-7, 1e-3, &reference, 1e-2);
    assert!(error < 1e-3, "{error}");
}

/// `x' = -x + cos t` with `x(0) = 1.5`.
fn smooth() -> Model {
    single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 1.5, Priority::High)?;
        let wave = (Expr::time() / second()).apply(UnaryOp::Cos);
        c.equation(x.der() * second(), wave - &x)
    })
}

fn exact(t: f64) -> f64 {
    f64::midpoint(t.cos(), t.sin()) + (-t).exp()
}

/// Largest error of a run, after the first tenth of it.
fn error(settings: Settings, sampling: Sampling) -> f64 {
    let mut run = simulator(&smooth(), settings);
    run.record(&["x"], sampling).unwrap();
    run.advance(4.0).unwrap();
    let trace = run.trace();
    let rows = trace.times.iter().zip(trace.get("x").unwrap());
    rows.filter(|(t, _)| **t > 0.4).map(|(t, x)| (x - exact(*t)).abs()).fold(0.0, f64::max)
}

#[test]
fn one_step_methods_have_their_order() {
    for (method, order) in [
        (Method::BackwardEuler, 1.0),
        (Method::Trapezoidal, 2.0),
        (Method::Bdf { max_order: 1 }, 1.0),
        (Method::Bdf { max_order: 2 }, 2.0),
    ] {
        let run = |step: f64| {
            let settings = Settings { method, fixed_step: Some(step), ..tight(1e-10) };
            error(settings, Sampling::Steps)
        };
        let observed = (run(0.02) / run(0.01)).log2();
        assert!((observed - order).abs() < 0.2, "{method:?}: {observed}");
    }
}

#[test]
fn every_order_is_used_and_tolerances_are_kept() {
    for max_order in 1..=5 {
        let tolerance = if max_order == 1 { 1e-5 } else { 1e-7 };
        let settings = Settings { method: Method::Bdf { max_order }, ..tight(tolerance) };
        let error = error(settings, Sampling::Steps);
        println!("order {max_order}: {error:e}");
        // Many short steps of the first order add up to more.
        let factor = if max_order == 1 { 300.0 } else { 100.0 };
        assert!(error < factor * tolerance, "order {max_order}: {error:e}");
    }
}

#[test]
fn interpolated_values_are_as_good_as_the_steps() {
    for method in [Method::Bdf { max_order: 5 }, Method::Trapezoidal] {
        let settings = || Settings { method, ..tight(1e-6) };
        let steps = error(settings(), Sampling::Steps);
        let between = error(settings(), Sampling::Every(0.001));
        println!("{method:?}: {steps:e} at steps, {between:e} between");
        assert!(between - steps < 10.0 * 1e-6, "{method:?}: {between:e} after {steps:e}");
    }
}

#[test]
fn a_charging_capacitor_matches_the_closed_form() {
    let mut e = electrical().unwrap();
    let mut c = ComponentBuilder::new(&e.library, "Circuit");
    let r = c.child("r", e.resistor).unwrap();
    let cap = c.child("c", e.capacitor).unwrap();
    let v = c.child("v", e.source).unwrap();
    let g = c.child("g", e.ground).unwrap();
    c.set(r, "R", Expr::quantity(1.0, "MOhm")).unwrap();
    let wires = [((v, "p"), (r, "p")), ((r, "n"), (cap, "p")), ((cap, "n"), (g, "p"))];
    for ((a, m), (b, n)) in wires.into_iter().chain([((v, "n"), (g, "p"))]) {
        c.connect(c.port(a, m).unwrap(), c.port(b, n).unwrap()).unwrap();
    }
    let circuit = c.finish().unwrap();
    let id = e.library.add(circuit);
    let model = e.library.flatten(id).unwrap();
    let mut run = simulator(&model, Settings::default());
    run.record(&["c.v", "r.i"], Sampling::Every(0.05)).unwrap();
    run.advance(5.0).unwrap();
    let trace = run.trace();
    assert_eq!(trace.times.len(), 101);
    for (t, v) in trace.times.iter().zip(trace.get("c.v").unwrap()) {
        let expected = 5.0 * (1.0 - (-t).exp());
        close(*v, expected, 1e-5 * expected);
    }
}

#[test]
fn an_undamped_circuit_keeps_its_amplitude() {
    // One henry and one farad: the period is 2 pi seconds.
    let model = single(|c| {
        let (v, i) = (c.variable("v", "V")?, c.variable("i", "A")?);
        c.initial(&v, Expr::quantity(1.0, "V"), Priority::High)?;
        c.initial(&i, Expr::quantity(0.0, "A"), Priority::High)?;
        c.equation(Expr::quantity(1.0, "F") * v.der(), -&i)?;
        c.equation(Expr::quantity(1.0, "H") * i.der(), v)
    });
    let period = 2.0 * std::f64::consts::PI;
    let settings = Settings {
        method: Method::Trapezoidal,
        fixed_step: Some(period / 1000.0),
        ..Settings::default()
    };
    let mut run = simulator(&model, settings);
    run.record(&["v"], Sampling::Steps).unwrap();
    run.advance(100.0 * period).unwrap();
    let energy = run.value("v").unwrap().hypot(run.value("i").unwrap());
    close(energy, 1.0, 1e-3);
    let steps = run.trace().times.len();
    assert!((100_000..100_010).contains(&steps), "{steps}");
}

#[test]
fn small_and_large_signals_are_both_accurate() {
    let model = single(|c| {
        let (small, large) = (c.variable("small", "V")?, c.variable("large", "W")?);
        c.nominal(&small, 1e-6)?;
        c.nominal(&large, 1e6)?;
        c.initial(&small, Expr::quantity(1e-6, "V"), Priority::High)?;
        c.initial(&large, Expr::quantity(1e6, "W"), Priority::High)?;
        c.equation(small.der() * second(), -&small)?;
        c.equation(large.der() * Expr::quantity(2.0, "s"), -&large)
    });
    let mut run = simulator(&model, Settings::default());
    run.advance(3.0).unwrap();
    let small = 1e-6 * (-3.0_f64).exp();
    let large = 1e6 * (-1.5_f64).exp();
    close(run.value("small").unwrap(), small, 1e-5 * small);
    close(run.value("large").unwrap(), large, 1e-5 * large);
}

#[test]
fn a_derivative_used_only_in_a_result_is_computed() {
    // Nothing but the result `rate` needs the derivative of `x`.
    let model = single(|c| {
        let (x, rate) = (c.variable("x", "1")?, c.variable("rate", "1")?);
        c.initial(&x, 1.0, Priority::Low)?;
        c.equation(x.pow(3.0), 1.0 + Expr::time() / second())?;
        c.equation(rate, 2.0 * x.der() * second())
    });
    let mut run = simulator(&model, tight(1e-8));
    run.advance(7.0).unwrap();
    close(run.value("x").unwrap(), 2.0, 1e-9);
    close(run.value("rate").unwrap(), 2.0 / 12.0, 1e-9);
}

#[test]
fn a_run_that_is_too_short_for_a_step_ends() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 1.0, Priority::High)?;
        c.equation(x.der() * second(), -&x)
    });
    for end in [f64::from_bits(1), 1e-310, 1e-305] {
        let mut run = simulator(&model, Settings::default());
        let errors = run.advance(end).unwrap_err();
        assert_eq!(errors[0].code.as_deref(), Some("step-too-small"), "{end:e}");
        // It can go on with a sensible time.
        run.advance(1.0).unwrap();
        close(run.value("x").unwrap(), (-1.0_f64).exp(), 1e-5);
    }
}

#[test]
fn eight_threads_match_one() {
    let model = single(|c| {
        let (x, v) = (c.variable("x", "1")?, c.variable("v", "1")?);
        let damping = c.parameter("damping", 1.0, "1")?;
        c.initial(&x, 2.0, Priority::High)?;
        c.initial(&v, 0.0, Priority::High)?;
        c.equation(x.der() * second(), &v)?;
        c.equation(v.der() * second(), damping * (1.0 - &x * &x) * &v - x)
    });
    let options = rustscape_compile::Options {
        adjustable: vec!["damping".into()],
        ..rustscape_compile::Options::default()
    };
    let shared = std::sync::Arc::new(rustscape_compile::compile(&model, &options).unwrap());
    let run = |k: u32| {
        let mut run = Simulator::new(shared.clone(), Settings::default()).unwrap();
        run.set_parameter("damping", f64::from(k)).unwrap();
        run.advance(20.0).unwrap();
        run.trace().clone()
    };
    let alone: Vec<_> = (1..=8).map(run).collect();
    let together: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (1..=8).map(|k| scope.spawn(move || run(k))).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    assert_eq!(alone, together);
}

/// A charge that is gone after 1e-12 of the run is still there at its start.
#[test]
fn a_run_begins_with_a_charge_that_is_gone_at_once() {
    let model = single(|c| {
        let v = c.variable("v", "V")?;
        let i = c.variable("i", "A")?;
        c.initial(&v, Expr::quantity(5.0, "V"), Priority::High)?;
        c.equation(&i, Expr::quantity(1e-12, "F") * v.der())?;
        let source = Expr::quantity(1.0, "V") * (Expr::time() / second()).apply(UnaryOp::Sin);
        c.equation(Expr::quantity(1.0, "Ohm") * i, source - v)
    });
    let mut run = simulator(&model, Settings::default());
    run.advance(1e-12).unwrap();
    close(run.value("i").unwrap(), -5.0 * (-1.0_f64).exp(), 1e-4);
    run.advance(1.0).unwrap();
    close(run.value("v").unwrap(), 1.0_f64.sin(), 1e-6);
}
