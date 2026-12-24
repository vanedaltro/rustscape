//! Blocks whose output depends only on the present input.

use std::f64::consts::PI;

use crate::bench::{build, course, diagram, follows, refusal, unit};

/// The output of a block for one constant value at each input.
#[track_caller]
fn output(block: &str, inputs: &[(&str, &str)]) -> (f64, String) {
    let sources: Vec<String> =
        inputs.iter().map(|(name, value)| format!("{name}_ = constant(c = {value})")).collect();
    let wires: Vec<String> =
        inputs.iter().map(|(name, _)| format!("{name}_.y, b.{name}")).collect();
    let block = format!("b = {block}");
    let mut parts: Vec<&str> = sources.iter().map(String::as_str).collect();
    parts.push(&block);
    let mut run = build(&parts, &wires.iter().map(String::as_str).collect::<Vec<_>>());
    run.advance(1e-3).unwrap_or_else(|errors| panic!("{block}: {}", errors[0]));
    let name =
        if run.value("b.y").is_some() && !block.contains("angle_of") { "b.y" } else { "b.a" };
    (run.value(name).unwrap(), unit(&run, name))
}

#[track_caller]
fn gives(block: &str, inputs: &[(&str, &str)], wanted: f64) {
    let (found, _) = output(block, inputs);
    let near = (found - wanted).abs() <= 1e-9 * wanted.abs().max(1e-3);
    assert!(near, "{block} of {inputs:?}: {found} instead of {wanted}");
}

#[test]
fn arithmetic_works_on_values_and_units() {
    let pair = [("u1", "{6, 'V'}"), ("u2", "{1500, 'mV'}")];
    gives("add", &pair, 7.5);
    gives("subtract", &pair, 4.5);
    gives("multiply", &pair, 9.0);
    gives("divide", &pair, 4.0);
    for (block, second, wanted) in [("multiply", "A", "W"), ("divide", "A", "Ohm")] {
        // The result is a power or a resistance: it can be connected to one.
        let source = format!("b = constant(c = {{2, '{second}'}})");
        let sections = format!(
            "outputs\n y = {{0, '{wanted}'}};\n end\n{}",
            diagram(
                &["a = constant(c = {6, 'V'})", &source, &format!("p = {block}")],
                &["a.y, p.u1", "b.y, p.u2", "p.y, y"]
            )
        );
        crate::bench::attempt(&sections).unwrap();
        let wrong = sections.replace(&format!("'{wanted}'"), "'kg'");
        assert!(refusal(&wrong, 0.0).contains("cannot connect a signal"), "{block}");
    }
}

#[test]
fn a_gain_turns_a_voltage_into_a_current() {
    let sections = "inputs
                      u = {1, 'V'};
                    end
                    outputs
                      y = {0, 'A'};
                    end
                    components
                      g = gain(K = {2, 'A/V'});
                    end
                    connections
                      connect(u, g.u); connect(g.y, y);
                    end";
    let mut run = crate::bench::attempt(sections).unwrap();
    run.advance(1.0).unwrap();
    assert_eq!(run.value("y"), Some(2.0));
    assert_eq!(unit(&run, "g.y"), "A");
    let message = refusal(&sections.replace("{0, 'A'}", "{0, 'V'}"), 0.0);
    assert!(message.contains("in `A` to one in `V`"), "{message}");
}

#[test]
fn signals_that_do_not_fit_are_refused() {
    let parts = ["a = constant(c = {6, 'V'})", "b = constant(c = {2, 'A'})", "s = add"];
    let message = refusal(&diagram(&parts, &["a.y, s.u1", "b.y, s.u2"]), 0.0);
    assert!(message.contains("cannot add `V` and `A`"), "{message}");
    let message = refusal(&diagram(&parts, &["a.y, s.u1", "b.y, s.u1", "a.y, s.u2"]), 0.0);
    assert!(message.contains("`s.u1` has two sources: `a.y` and `b.y`"), "{message}");
}

#[test]
fn several_signals_are_added_or_chosen() {
    let parts = |block: &str| {
        [
            "a = constant(c = {1, 'm'})".to_owned(),
            "b = constant(c = {20, 'cm'})".to_owned(),
            "c = constant(c = {3, 'm'})".to_owned(),
            "k = step(before = 2, after = 3)".to_owned(),
            format!("b1 = {block}"),
        ]
    };
    let run = |block: &str, wires: &[&str]| {
        let parts = parts(block);
        course(&parts.each_ref().map(|part| &**part), wires, "b1.y", &[0.5, 1.5])
    };
    let near = |found: Vec<f64>, wanted: [f64; 2]| {
        assert!(found.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-12), "{found:?}");
    };
    near(run("weighted_sum(w = [1, 1, -2])", &["[a.y, b.y, c.y], b1.u"]), [-4.8, -4.8]);
    near(run("weighted_sum", &["[a.y; b.y; c.y], b1.u"]), [4.2, 4.2]);
    near(run("select_by_number", &["[a.y, b.y, c.y], b1.u", "k.y, b1.k"]), [0.2, 3.0]);
    let choice = "select_by_condition(threshold = 2.5)";
    near(run(choice, &["a.y, b1.u1", "b.y, b1.u2", "k.y, b1.c"]), [0.2, 1.0]);
}

#[test]
fn a_number_between_two_signals_selects_one_of_them() {
    let parts = |k: &str| {
        let k = format!("k = constant(c = {k})");
        let parts = ["a = constant(c = 10)", "b = constant(c = 20)", &k, "s = select_by_number"];
        course(&parts, &["[a.y, b.y], s.u", "k.y, s.k"], "s.y", &[0.1])[0]
    };
    let found = ["0.5", "1", "1.49", "1.5", "2", "2.49"].map(parts);
    assert_eq!(found, [10.0, 10.0, 10.0, 20.0, 20.0, 20.0]);
}

#[test]
fn functions_give_their_values() {
    gives("absolute", &[("u", "{-3, 'V'}")], 3.0);
    for (value, sign) in [("{-3, 'V'}", -1.0), ("{0, 'V'}", 0.0), ("{2, 'V'}", 1.0)] {
        gives("sign_of", &[("u", value)], sign);
    }
    gives("square_root", &[("u", "{9, 'V^2'}")], 3.0);
    assert!(
        refusal(&diagram(&["a = constant(c = -1)", "b = square_root"], &["a.y, b.u"]), 1.0)
            .contains("must not be negative")
    );
    gives("power_of(exponent = 3)", &[("u", "{-2, 'm'}")], -8.0);
    gives("exponential", &[("u", "2")], 2.0_f64.exp());
    gives("natural_logarithm", &[("u", "2")], 2.0_f64.ln());
    gives("sine_of", &[("u", "{30, 'deg'}")], 0.5);
    gives("cosine_of", &[("u", "{60, 'deg'}")], 0.5);
    gives("polynomial(p = [2; -1; 5])", &[("u", "3")], 20.0);
    gives("angle_of", &[("y", "{1, 'V'}"), ("x", "{-1000, 'mV'}")], 0.75 * PI);
    let pair = [("u1", "{2, 'm'}"), ("u2", "{30, 'cm'}")];
    gives("smaller", &pair, 0.3);
    gives("larger", &pair, 2.0);
    assert_eq!(output("square_root", &[("u", "{9, 'm^2'}")]).1, "m");
    let volts = diagram(&["a = constant(c = {1, 'V'})", "b = exponential"], &["a.y, b.u"]);
    assert!(refusal(&volts, 0.0).contains("must be dimensionless"));
}

#[test]
fn values_are_limited_and_rounded() {
    let limits = "lower = {-1, 'V'}, upper = {2, 'V'}";
    let wave = |t: f64| 3.0 * (2.0 * PI * t).sin();
    let source = "s = sine(amp = {3, 'V'})";
    let times = [0.05, 0.25, 0.4, 0.55, 0.75, 1.1];
    let check = |block: String, wanted: &dyn Fn(f64) -> f64| {
        follows(&[source, &format!("b = {block}")], &["s.y, b.u"], "b.y", &times, wanted);
    };
    check(format!("saturation({limits})"), &|t| wave(t).clamp(-1.0, 2.0));
    check("saturation".to_owned(), &wave);
    check("saturation(upper = {500, 'mV'})".to_owned(), &|t| wave(t).min(0.5));
    check(format!("dead_zone({limits})"), &|t| wave(t) - wave(t).clamp(-1.0, 2.0));
    check("quantizer(interval = {0.4, 'V'})".to_owned(), &|t| (wave(t) / 0.4).round() * 0.4);
}

#[test]
fn truth_values_are_combined() {
    for (a, b) in [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)] {
        let (x, y) = (a > 0.5, b > 0.5);
        let inputs = [("u1", &*format!("{a}")), ("u2", &*format!("{b}"))];
        gives("and_gate", &inputs, f64::from(x && y));
        gives("or_gate", &inputs, f64::from(x || y));
        gives("xor_gate", &inputs, f64::from(x != y));
        gives("not_gate", &[("u", inputs[0].1)], f64::from(!x));
        gives("is_greater", &inputs, f64::from(a > b));
        gives("is_less", &inputs, f64::from(a < b));
    }
    let range = "is_between(lower = {1, 'V'}, upper = {2, 'V'})";
    for (value, inside) in [("0.9", 0.0), ("1.5", 1.0), ("2.1", 0.0)] {
        gives(range, &[("u", &format!("{{{value}, 'V'}}"))], inside);
    }
    gives("is_between", &[("u", "{5, 'V'}")], 1.0);
}

#[test]
fn a_relay_remembers() {
    let relay = "b = relay(on_level = {2, 'V'}, off_level = {-1, 'V'}, on_value = {7, 'A'})";
    let parts = ["s = sine(amp = {3, 'V'})", relay];
    let up = (2.0_f64 / 3.0).asin() / (2.0 * PI);
    let down = 0.5 + (1.0_f64 / 3.0).asin() / (2.0 * PI);
    let times = [0.0, up - 1e-6, up + 1e-6, 0.5, down - 1e-6, down + 1e-6, 1.0, 1.2];
    let on = |t: f64| if (up..down).contains(&(t % 1.0)) { 7.0 } else { 0.0 };
    follows(&parts, &["s.y, b.u"], "b.y", &times, on);
    // It starts according to the signal.
    follows(&["s = constant(c = {3, 'V'})", relay], &["s.y, b.u"], "b.y", &[0.0, 1.0], |_| 7.0);
}

#[test]
fn a_latch_stores_a_value() {
    let parts = [
        "s = pulse_train(t_delay = {1, 's'}, t_period = {4, 's'})",
        "r = pulse_train(t_delay = {3, 's'}, t_period = {2, 's'})",
        "b = latch",
        "c = latch(starts_on = true)",
    ];
    let wires = ["s.y, b.s", "r.y, b.r, c.r"];
    // At 5 s both come at once, and the reset wins.
    let on = |t: f64| f64::from((1.0..3.0).contains(&t));
    follows(&parts, &wires, "b.y", &[0.5, 1.1, 2.9, 3.1, 4.9, 5.1, 6.0], on);
    follows(&parts, &wires, "c.y", &[0.5, 2.9, 3.1], |t| f64::from(t < 3.0));
}

#[test]
fn tables_interpolate() {
    let one = "table_1d(u_table = {[1, 2, 4], 'A'}, y_table = {[10, 30, 10], 'mV'})";
    for (at, wanted) in [("1.5", 20e-3), ("3", 20e-3), ("9", 10e-3)] {
        gives(one, &[("u", &format!("{{{at}, 'A'}}"))], wanted);
    }
    let extended =
        one.replace("'mV'}", "'mV'}, extrapolation = simscape.enum.extrapolation.linear");
    gives(&extended, &[("u", "{5, 'A'}")], 0.0);
    // Two points of the plane 2 a + 3 b, which a linear table gives exactly.
    let two = "table_2d(u1_table = {[0, 1, 3], 'm'}, u2_table = {[0, 2], 's'}, \
               y_table = {[0, 6; 2, 8; 6, 12], 'N'})";
    gives(two, &[("u1", "{2, 'm'}"), ("u2", "{500, 'ms'}")], 5.5);
    gives("table_3d", &[("u1", "0.5"), ("u2", "0.25"), ("u3", "0.75")], 1.5);
    let cloud = "scattered_table(u1_table = [0, 4, 0, 5], u2_table = [0, 0, 4, 5], \
                 y_table = {[1, 9, 13, 26], 'K'})";
    gives(cloud, &[("u1", "1"), ("u2", "2")], 9.0);
}
