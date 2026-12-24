//! Linear models against closed forms and finite differences.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use common::{close, compiled, experiment, near, q, single, text, tight};
use rustscape_analysis::{Complex, Experiment, Matrix, linearise, operating_point};
use rustscape_compile::{InputDerivative, Options, compile};
use rustscape_ir::{BinaryOp, ChartBuilder, Expr, Model, Operator, Priority, UnaryOp};
use rustscape_solve::Start;

fn seconds(value: f64) -> Expr {
    q(value, "s")
}

/// Entries by the names of the row and the column.
fn entry(matrix: &Matrix, rows: &[&str], columns: &[&str], row: &str, column: &str) -> f64 {
    let at = |names: &[&str], name: &str| names.iter().position(|own| *own == name).unwrap();
    matrix[(at(rows, row), at(columns, column))]
}

#[test]
fn a_motor_matches_its_closed_form() {
    let point = operating_point(&experiment(&common::motor(), &["load"]).with("u", 6.0)).unwrap();
    let linear = linearise(&point.run, &["u", "load"], &["w", "i", "torque"]).unwrap();
    assert!(linear.warnings.is_empty(), "{}", text(&linear.warnings));
    let space = linear.state_space().unwrap();
    let states: Vec<&str> = space.states.iter().map(|state| state.name.as_str()).collect();
    assert_eq!(states.len(), 2);
    let (r, l, k, j, b) = (1.2, 3e-3, 0.05, 2e-4, 1e-4);
    let a = |row, column| entry(&space.a, &states, &states, row, column);
    near(a("i", "i"), -r / l, 1e-9);
    near(a("i", "w"), -k / l, 1e-9);
    near(a("w", "i"), k / j, 1e-9);
    near(a("w", "w"), -b / j, 1e-9);
    let inputs = ["u", "load"];
    near(entry(&space.b, &states, &inputs, "i", "u"), 1.0 / l, 1e-9);
    near(entry(&space.b, &states, &inputs, "w", "load"), -1.0 / j, 1e-9);
    assert_eq!(entry(&space.b, &states, &inputs, "w", "u"), 0.0);
    let outputs = ["w", "i", "torque"];
    near(entry(&space.c, &outputs, &states, "torque", "i"), k, 1e-9);
    assert_eq!(entry(&space.c, &outputs, &states, "w", "w"), 1.0);
    assert_eq!(space.d, Matrix::zeros(3, 2));

    // Names and units, all in SI.
    let unit = |k: usize| space.outputs[k].unit.to_string();
    assert_eq!((unit(1), space.inputs[0].name.as_str()), ("A".to_owned(), "u"));
    near(space.outputs[2].unit.scale(), 1.0, 0.0);

    // Its poles are the roots of a quadratic.
    let (sum, product) = (-(r / l + b / j), (r * b + k * k) / (l * j));
    let root = (sum * sum / 4.0 - product).sqrt();
    let poles = linear.poles().unwrap();
    near(poles[0].re, sum / 2.0 + root, 1e-12);
    near(poles[1].re, sum / 2.0 - root, 1e-12);
    assert_eq!(linear.zeros(0, 0).unwrap(), []);
    // From the voltage to the current there is one, where the inertia rests.
    near(linear.zeros(1, 0).unwrap()[0].re, -b / j, 1e-12);
    // The descriptor form keeps every variable.
    assert!(linear.variables.len() >= 4);
    assert_eq!(linear.e.to_dense().rows(), linear.variables.len());
}

/// A pendulum with friction that a torque turns through a gear, with an
/// algebraic loop.
fn arm() -> Model {
    single(|c| {
        let u = c.input("u", "N*m", q(0.0, "N*m"))?;
        let p = c.parameter("p", 0.7, "1")?;
        let (angle, speed) = (c.variable("angle", "rad")?, c.variable("speed", "rad/s")?);
        let y = c.variable("y", "1")?;
        c.initial(&angle, q(0.3, "rad"), Priority::High)?;
        c.initial(&speed, q(0.2, "rad/s"), Priority::High)?;
        let rad = q(1.0, "rad");
        c.equation(angle.der(), &speed)?;
        c.equation(
            &y + 0.1 * y.pow(3.0),
            p * angle.apply(UnaryOp::Sin) + &speed * seconds(0.2) / &rad,
        )?;
        let turn = u / q(1.0, "N*m") - 9.0 * &y;
        c.equation(
            speed.der() * seconds(1.0) * seconds(1.0) / &rad,
            turn - 0.4 * speed * seconds(1.0) / rad,
        )
    })
}

#[test]
fn matrices_match_finite_differences_of_the_model() {
    let base = experiment(&arm(), &["p"]).with_settings(tight(1e-12));
    let mut run = base.simulator().unwrap();
    run.set_input("u", 1.5).unwrap();
    run.advance(0.4).unwrap();
    let linear = linearise(&run, &["u", "p"], &["y"]).unwrap();
    let space = linear.state_space().unwrap();
    let states: Vec<&str> = space.states.iter().map(|state| state.name.as_str()).collect();
    assert_eq!(states, ["angle", "speed"]);
    let own = [run.value("angle").unwrap(), run.value("speed").unwrap()];
    // The rates of a run that begins with slightly different states or inputs.
    let rates = |change: [f64; 4]| {
        let mut point = rustscape_solve::OperatingPoint::new();
        point.insert("angle".to_owned(), vec![own[0] + change[0]]);
        point.insert("speed".to_owned(), vec![own[1] + change[1]]);
        let moved = base.clone().with("u", 1.5 + change[2]).with("p", 0.7 + change[3]);
        let mut run = moved.simulator().unwrap();
        run.start(&Start::From(point)).unwrap();
        // The speed is the derivative of the angle.
        [run.value("speed").unwrap(), run.value("der(speed)").unwrap(), run.value("y").unwrap()]
    };
    let step = 1e-5;
    for column in 0..4 {
        let mut change = [0.0; 4];
        change[column] = step;
        let above = rates(change);
        change[column] = -step;
        let below = rates(change);
        for row in 0..3 {
            let wanted = (above[row] - below[row]) / (2.0 * step);
            let matrix = match (row < 2, column < 2) {
                (true, true) => &space.a,
                (true, false) => &space.b,
                (false, true) => &space.c,
                (false, false) => &space.d,
            };
            close(matrix[(row % 2, column % 2)], wanted, 1e-7);
        }
    }
}

#[test]
fn small_steps_of_a_simulation_follow_the_linear_model() {
    let base = experiment(&arm(), &[]).with_settings(tight(1e-11)).with("u", 2.0);
    let point = operating_point(&base).unwrap();
    let space = linearise(&point.run, &["u"], &["angle"]).unwrap().state_space().unwrap();
    let rest = Start::From(point.run.operating_point());
    let step = 1e-4;
    let after = |change: f64| {
        let mut run = base.clone().with("u", 2.0 + change).simulator().unwrap();
        run.start(&rest).unwrap();
        run.advance(1.5).unwrap();
        run.value("angle").unwrap()
    };
    let observed = (after(step) - after(-step)) / (2.0 * step);
    // Integrate dx/dt = A x + B with many small steps of fourth order.
    let rate = |x: [f64; 2]| {
        let row = |k: usize| space.a[(k, 0)] * x[0] + space.a[(k, 1)] * x[1] + space.b[(k, 0)];
        [row(0), row(1)]
    };
    let (mut x, h) = ([0.0; 2], 1.5 / 2000.0);
    let along = |x: [f64; 2], k: [f64; 2], h: f64| [x[0] + h * k[0], x[1] + h * k[1]];
    for _ in 0..2000 {
        let k1 = rate(x);
        let k2 = rate(along(x, k1, h / 2.0));
        let k3 = rate(along(x, k2, h / 2.0));
        let k4 = rate(along(x, k3, h));
        for k in 0..2 {
            x[k] += h / 6.0 * (k1[k] + 2.0 * k2[k] + 2.0 * k3[k] + k4[k]);
        }
    }
    near(observed, x[0], 1e-6);
}

/// Two inertias on one shaft, driven by a torque, with friction.
fn shaft() -> Model {
    single(|c| {
        let u = c.input("u", "N*m", q(0.0, "N*m"))?;
        let (a, b) = (c.variable("a", "rad/s")?, c.variable("b", "rad/s")?);
        let t = c.variable("t", "N*m")?;
        let rad = q(1.0, "rad");
        c.equation(q(2.0, "kg*m^2") * a.der() / &rad, u - &t)?;
        c.equation(q(3.0, "kg*m^2") * b.der() / &rad, &t - q(0.5, "N*m*s") * &b / &rad)?;
        c.equation(a, b)
    })
}

#[test]
fn coupled_inertias_have_one_state() {
    let point = operating_point(&experiment(&shaft(), &[])).unwrap();
    let linear = linearise(&point.run, &["u"], &["b", "t", "a"]).unwrap();
    let space = linear.state_space().unwrap();
    assert_eq!(space.states.len(), 1);
    near(space.a[(0, 0)], -0.1, 1e-12);
    near(space.b[(0, 0)], 0.2, 1e-12);
    assert_eq!((space.c[(0, 0)], space.c[(2, 0)]), (1.0, 1.0));
    // t = 3 db/dt + b / 2 = 0.6 u + 0.2 b
    near(space.c[(1, 0)], 0.2, 1e-12);
    near(space.d[(1, 0)], 0.6, 1e-12);
    assert_eq!(linear.poles().unwrap(), [Complex::from(-0.1)]);
}

#[test]
fn a_point_on_a_threshold_is_reported() {
    let model = single(|c| {
        let u = c.input("u", "V", q(0.6, "V"))?;
        let level = c.parameter("level", 0.6, "V")?;
        let i = c.variable("i", "A")?;
        let on = u.clone().combine(BinaryOp::Greater, &level);
        c.equation(i, on.select((u - level) / q(10.0, "Ohm"), q(0.0, "A")))
    });
    let base = experiment(&model, &["level"]);
    let on_edge = operating_point(&base).unwrap();
    let linear = linearise(&on_edge.run, &["u"], &["i"]).unwrap();
    let message = text(&linear.warnings);
    assert!(message.contains("switching threshold: `u > level`"), "{message}");
    assert_eq!(linear.state_space().unwrap().d[(0, 0)], 0.0);
    let beside = operating_point(&base.with("u", 0.7)).unwrap();
    let linear = linearise(&beside.run, &["u"], &["i"]).unwrap();
    assert!(linear.warnings.is_empty(), "{}", text(&linear.warnings));
    near(linear.state_space().unwrap().d[(0, 0)], 0.1, 1e-12);
}

/// A condition that promises not to change the value of an equation matters only
/// where it changes the slope.
#[test]
fn a_smooth_change_of_the_equation_is_not_reported() {
    for (steep, warnings) in [(1.0, 0), (1.5, 1)] {
        let model = single(|c| {
            let u = c.input("u", "1", 1.0)?;
            let y = c.variable("y", "1")?;
            let below = u.clone().combine(BinaryOp::LessEqual, 1.0).quiet();
            // The parabola and its tangent meet at 1.
            c.equation(y, below.select(&u * &u, 1.0 + 2.0 * steep * (&u - 1.0)))
        });
        let point = operating_point(&experiment(&model, &[])).unwrap();
        let linear = linearise(&point.run, &["u"], &["y"]).unwrap();
        assert_eq!(linear.warnings.len(), warnings, "{}", text(&linear.warnings));
        near(linear.state_space().unwrap().d[(0, 0)], 2.0, 1e-12);
    }
}

#[test]
fn the_active_mode_is_linearised_and_its_transitions_are_watched() {
    // An amplifier with two gains.
    let model = single(|c| {
        let u = c.input("u", "1", 0.0)?;
        let y = c.variable("y", "1")?;
        let mut chart = ChartBuilder::new();
        let (low, high) = (chart.mode("low"), chart.mode("high"));
        chart.equation(low, &y, 2.0 * &u);
        chart.equation(high, &y, 10.0 * &u);
        chart.transition(low, high, u.clone().combine(BinaryOp::Greater, 1.0));
        chart.transition(high, low, u.combine(BinaryOp::Less, 0.5));
        c.chart("gain", &chart).map(|_| ())
    });
    let at = |u: f64| {
        let point = operating_point(&experiment(&model, &[]).with("u", u)).unwrap();
        assert!(point.report.is_satisfied(), "{}", point.report);
        let own = &point.report.equations[0].text;
        assert!(own.contains(if u > 1.0 { "10" } else { "2" }), "{own}");
        let linear = linearise(&point.run, &["u"], &["y"]).unwrap();
        (linear.state_space().unwrap().d[(0, 0)], text(&linear.warnings))
    };
    assert_eq!(at(0.7), (2.0, String::new()));
    assert_eq!(at(3.0), (10.0, String::new()));
    let (gain, message) = at(1.0);
    assert_eq!(gain, 2.0);
    assert!(message.contains("`u > 1`") && message.contains("`gain`"), "{message}");
}

#[test]
fn kinks_are_reported_only_where_they_matter() {
    let model = |factor: f64| {
        single(move |c| {
            let u = c.input("u", "1", 0.0)?;
            let y = c.variable("y", "1")?;
            c.equation(y, (factor + &u) * u.apply(UnaryOp::Abs))
        })
    };
    let warnings = |factor: f64| {
        let point = operating_point(&experiment(&model(factor), &[])).unwrap();
        text(&linearise(&point.run, &["u"], &["y"]).unwrap().warnings)
    };
    // u |u| is smooth at zero; (1 + u) |u| is not.
    assert_eq!(warnings(0.0), "");
    assert!(warnings(1.0).contains("`abs(u)`"), "{}", warnings(1.0));
}

#[test]
fn a_derivative_as_output_has_only_a_descriptor_form() {
    let model = single(|c| {
        let u = c.input("u", "V", q(0.0, "V"))?;
        let i = c.variable("i", "A")?;
        c.equation(i, q(2.0, "F") * u.der())
    });
    let supplied = [("u".to_owned(), InputDerivative::Supplied)].into();
    let options = Options { input_derivatives: supplied, ..Options::default() };
    let base = Experiment::new(compile(&model, &options).unwrap().into());
    let point = operating_point(&base).unwrap();
    let linear = linearise(&point.run, &["u"], &["i"]).unwrap();
    let message = text(&linear.state_space().unwrap_err());
    assert!(message.contains("`i` follows the time derivative of `u`"), "{message}");
    assert!(message.contains("descriptor form"), "{message}");
    let response = linear.transfer(Complex::new(0.0, 3.0)).unwrap();
    close(response[0].im, 6.0, 1e-12);
}

#[test]
fn derivatives_of_inputs_leave_the_state_space_form() {
    // The capacitor voltage is u minus that of the second one, both in series,
    // with a resistor across the second: C1 (u' - v') = C2 v' + v / R.
    let model = single(|c| {
        let u = c.input("u", "V", q(0.0, "V"))?;
        let v = c.variable("v", "V")?;
        let i = c.variable("i", "A")?;
        c.equation(&i, q(2.0, "F") * (u.der() - v.der()))?;
        c.equation(i, q(3.0, "F") * v.der() + v / q(0.5, "Ohm"))
    });
    let options = |kind: InputDerivative| Options {
        input_derivatives: [("u".to_owned(), kind)].into(),
        ..Options::default()
    };
    let linear = |kind: InputDerivative| {
        let base = Experiment::new(compile(&model, &options(kind)).unwrap().into());
        linearise(&operating_point(&base).unwrap().run, &["u"], &["v"]).unwrap()
    };
    // v = 0.4 s / (s + 0.4) u
    let own = linear(InputDerivative::Supplied);
    let space = own.state_space().unwrap();
    near(space.a[(0, 0)], -0.4, 1e-12);
    near(space.d[(0, 0)], 0.4, 1e-12);
    near(space.b[(0, 0)] * space.c[(0, 0)], -0.16, 1e-12);
    assert!(text(&space.notes).contains("`v`"));
    close(own.zeros(0, 0).unwrap()[0].abs(), 0.0, 1e-15);
    let s = Complex::new(0.0, 2.0);
    let exact = s * 0.4 / (s + Complex::from(0.4));
    close((own.transfer(s).unwrap()[0] - exact).abs(), 0.0, 1e-13);
    // An input that is declared to change only in steps has no derivative.
    let stepped = linear(InputDerivative::Zero);
    assert_eq!(stepped.transfer(s).unwrap(), [Complex::default()]);
}

#[test]
fn a_derivative_that_the_reduction_leaves_out_is_noticed() {
    // A capacitor directly at the source, which is declared to change only in
    // steps.
    let model = single(|c| {
        let u = c.input("u", "V", q(0.0, "V"))?;
        let (v, i) = (c.variable("v", "V")?, c.variable("i", "A")?);
        c.equation(&v, u)?;
        c.equation(i, q(2.0, "F") * v.der())
    });
    let options = Options {
        input_derivatives: [("u".to_owned(), InputDerivative::Zero)].into(),
        ..Options::default()
    };
    let base = Experiment::new(compile(&model, &options).unwrap().into());
    let linear = linearise(&operating_point(&base).unwrap().run, &["u"], &["i"]).unwrap();
    let s = Complex::new(0.0, 2.0);
    close((linear.transfer(s).unwrap()[0] - s * 2.0).abs(), 0.0, 1e-13);
    let message = text(&linear.state_space().unwrap_err());
    assert!(message.contains("`i` follows the time derivative of `u`"), "{message}");
    assert!(message.contains("compile with a supplied derivative"), "{message}");
}

#[test]
fn delayed_signals_are_explained() {
    let model = single(|c| {
        let u = c.input("u", "1", 0.0)?;
        let x = c.variable("x", "1")?;
        let delay = Operator::Delay {
            input: x.clone(),
            delay: seconds(0.25),
            maximum: None,
            history: None,
        };
        let late = c.operator("late", &delay)?;
        c.equation(seconds(1.0) * x.der(), u - late)
    });
    let point = operating_point(&experiment(&model, &[])).unwrap();
    let linear = linearise(&point.run, &["u"], &["x", "late"]).unwrap();
    let message = text(&linear.state_space().unwrap_err());
    assert!(message.contains("`late` is a delayed signal"), "{message}");
    assert!(text(&linear.poles().unwrap_err()).contains("delayed"));
    // x = u / (s + e^(-s / 4))
    let s = Complex::new(0.0, 1.7);
    let lag = (s * -0.25).exp();
    let exact = Complex::from(1.0) / (s + lag);
    let response = linear.transfer(s).unwrap();
    close((response[0] - exact).abs(), 0.0, 1e-14);
    close((response[1] - exact * lag).abs(), 0.0, 1e-14);
}

#[test]
fn unknown_names_and_constant_outputs_are_reported() {
    let model = single(|c| {
        let u = c.input("u", "1", 0.0)?;
        let held = c.discrete("held", "1", 3.0)?;
        let y = c.variable("y", "1")?;
        c.equation(y, u * held)
    });
    let run = compiled(&model, &[]);
    let mut run = Experiment::new(run).simulator().unwrap();
    assert!(text(&linearise(&run, &["u"], &["y"]).unwrap_err()).contains("not started"));
    run.start(&Start::Targets).unwrap();
    let message = text(&linearise(&run, &["w"], &["y"]).unwrap_err());
    assert!(message.contains("`w` is neither"), "{message}");
    let message = text(&linearise(&run, &["u"], &["z"]).unwrap_err());
    assert!(message.contains("no variable `z`"), "{message}");
    let linear = linearise(&run, &["u"], &["y", "held", "u"]).unwrap();
    assert!(text(&linear.warnings).contains("`held` does not follow"));
    let space = linear.state_space().unwrap();
    assert_eq!((space.d[(0, 0)], space.d[(1, 0)], space.d[(2, 0)]), (3.0, 0.0, 1.0));
    let message = text(&linear.zeros(1, 0).unwrap_err());
    assert!(message.contains("`held` does not depend on `u`"), "{message}");
    assert!(linear.zeros(7, 0).is_err());
}

#[test]
fn paths_that_cancel_leave_nothing() {
    // Both sides of a balanced bridge, with and without capacitors.
    for (above, below) in [(3.3, 7.7), (1.1e3, 0.7e3), (0.1, 0.3)] {
        let model = single(|c| {
            let u = c.input("u", "V", q(0.0, "V"))?;
            let mut nodes = Vec::new();
            for (k, size) in [1.0, 3.0].into_iter().enumerate() {
                let plain = c.variable(&format!("plain{k}"), "V")?;
                let slow = c.variable(&format!("slow{k}"), "V")?;
                let part =
                    |v: &Expr| (&u - v) / q(size * above, "Ohm") - v / q(size * below, "Ohm");
                c.equation(part(&plain), q(0.0, "A"))?;
                c.equation(part(&slow), q(1e-6 / size, "F") * slow.der())?;
                nodes.push(plain + slow);
            }
            let across = c.variable("across", "V")?;
            c.equation(across, &nodes[0] - &nodes[1])
        });
        let point = operating_point(&experiment(&model, &[])).unwrap();
        let linear = linearise(&point.run, &["u"], &["across"]).unwrap();
        let space = linear.state_space().unwrap_or_else(|errors| panic!("{}", text(&errors)));
        assert_eq!((space.states.len(), space.d[(0, 0)]), (2, 0.0));
        let pole = -(1.0 / above + 1.0 / below) * 1e6;
        linear.poles().unwrap().iter().for_each(|own| near(own.re, pole, 1e-12));
        let message = text(&linear.zeros(0, 0).unwrap_err());
        assert!(message.contains("`across` does not depend on `u`"), "{message}");
    }
}

#[test]
fn a_kink_that_matters_in_one_equation_only_is_reported() {
    let model = single(|c| {
        let (u, w) = (c.input("u", "1", 0.0)?, c.input("w", "1", 0.0)?);
        let (first, second) = (c.variable("first", "1")?, c.variable("second", "1")?);
        let size = u.apply(UnaryOp::Abs);
        c.equation(first, w * &size)?;
        c.equation(second, size)
    });
    let point = operating_point(&experiment(&model, &[])).unwrap();
    let linear = linearise(&point.run, &["u"], &["second"]).unwrap();
    assert!(text(&linear.warnings).contains("`abs(u)`"), "{}", text(&linear.warnings));
}

#[test]
fn points_without_a_linear_model_are_refused() {
    let model = single(|c| {
        let u = c.input("u", "1", 0.0)?;
        let p = c.parameter("p", 1.0, "1")?;
        let y = c.variable("y", "1")?;
        c.equation(y, p * u.apply(UnaryOp::Sqrt))
    });
    let base = experiment(&model, &["p"]);
    let point = operating_point(&base).unwrap();
    let message = text(&linearise(&point.run, &["u"], &["y"]).unwrap_err());
    assert!(message.contains("no finite slope") && message.contains("sqrt(u)"), "{message}");
    // Another input is not concerned.
    let linear = linearise(&point.run, &["p"], &["y"]).unwrap();
    assert_eq!(linear.state_space().unwrap().d[(0, 0)], 0.0);
    // Values that do not belong to the parameters would be mixed up.
    let mut run = operating_point(&base.with("u", 4.0)).unwrap().run;
    run.set_parameter("p", 3.0).unwrap();
    let message = text(&linearise(&run, &["u"], &["y"]).unwrap_err());
    assert!(message.contains("has not gone on since"), "{message}");
    run.advance(1e-3).unwrap();
    near(linearise(&run, &["u"], &["y"]).unwrap().state_space().unwrap().d[(0, 0)], 0.75, 1e-12);
}
