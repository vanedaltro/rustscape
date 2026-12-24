//! Every operator with a memory, against its closed form.

use std::f64::consts::PI;
use std::sync::Arc;

use rustscape_compile::{Options, compile};
use rustscape_solve::{Settings, Simulator, Start};

use super::{close, errors, started};

/// A module whose output `y` is an expression.
fn output(expression: &str) -> String {
    format!(
        "module top; electrical s, gnd; ground gnd; (* desc = \"output\" *) real y, t;
           analog begin t = $abstime; V(s, gnd) <+ sin(2 * `M_PI * 1000 * t); y = {expression}; end
         endmodule"
    )
}

#[track_caller]
fn check(expression: &str, times: &[f64], within: f64, expected: impl Fn(f64) -> f64) {
    let mut run = started(&output(expression));
    for time in times {
        run.advance(*time).unwrap();
        let (value, wanted) = (run.value("y").unwrap(), expected(*time));
        let error = (value - wanted).abs();
        assert!(error <= within, "{expression} at {time}: {value}, not {wanted}, off by {error:e}");
    }
}

const TIMES: [f64; 5] = [0.1e-3, 0.33e-3, 0.5e-3, 0.9e-3, 1.7e-3];
const W: f64 = 2.0 * PI * 1000.0;

#[test]
fn derivative_in_time() {
    check("ddt(V(s))", &TIMES, 0.05, |t| W * (W * t).cos());
    check("ddt(3 * V(s) - 2)", &TIMES, 0.15, |t| 3.0 * W * (W * t).cos());
    check("ddt(V(s) * V(s), 1e-9)", &TIMES, 0.2, |t| W * (2.0 * W * t).sin());
    check("ddt(4)", &TIMES, 0.0, |_| 0.0);
}

#[test]
fn integral_in_time() {
    check("idt(V(s), 0.25)", &TIMES, 1e-8, |t| 0.25 + (1.0 - (W * t).cos()) / W);
    // Held at its start until 0.3 ms.
    check("idt(1000, 0.5, t < 0.3m)", &TIMES, 1e-6, |t| 0.5 + 1000.0 * (t - 0.3e-3).max(0.0));
}

#[test]
fn circular_integral() {
    let phase = |t: f64| 0.25 + 3000.0 * t;
    check("idtmod(3000, 0.25, 1)", &TIMES, 1e-6, |t| phase(t).rem_euclid(1.0));
    check("idtmod(3000, 0.25, 1, -0.5)", &TIMES, 1e-6, |t| (phase(t) + 0.5).rem_euclid(1.0) - 0.5);
    check("idtmod(3000, 0.25)", &TIMES, 1e-6, phase);
}

#[test]
fn delay() {
    check("absdelay(V(s), 0.2m)", &TIMES, 1e-5, |t| (W * (t - 0.2e-3).max(0.0)).sin());
    check("absdelay(V(s), 0.1m + 0.1 * t, 1m)", &TIMES, 1e-5, |t| {
        (W * (0.9 * t - 0.1e-3).max(0.0)).sin()
    });
    check("absdelay(V(s), 0.1m + 0.1 * $abstime, 1m)", &TIMES, 1e-5, |t| {
        (W * (0.9 * t - 0.1e-3).max(0.0)).sin()
    });
    check("absdelay(V(s), 0)", &TIMES, 1e-7, |t| (W * t).sin());
}

#[test]
fn a_transition_is_a_ramp() {
    // 1 V in 0.2 ms, 0.05 ms after a jump at 0.4 ms.
    let ramp = |t: f64| ((t - 0.45e-3) / 0.2e-3).clamp(0.0, 1.0);
    let times = [0.3e-3, 0.41e-3, 0.5e-3, 0.6e-3, 0.7e-3, 1e-3];
    check("transition(t > 0.4m ? 1 : 0, 0.05m, 0.2m)", &times, 1e-6, ramp);
    // Falling takes another time.
    let falling = |t: f64| 1.0 - ((t - 0.4e-3) / 0.1e-3).clamp(0.0, 1.0);
    check("transition(t > 0.4m ? 0 : 1, 0, 0.2m, 0.1m)", &times, 1e-6, falling);
}

#[test]
fn short_transitions_have_no_jump() {
    // The scenario of the specification: ramps of 1 ns on a clock.
    let mut run = started(
        "module top; electrical out, gnd; ground gnd; integer on;
           analog begin
             @(timer(0, 10n)) on = !on;
             V(out, gnd) <+ transition(on, 0, 1n);
           end
         endmodule",
    );
    let (mut time, mut before) = (0.0, run.value("out.V").unwrap());
    let mut edges = 0;
    while time < 95e-9 {
        let next = run.step(95e-9).unwrap();
        let value = run.value("out.V").unwrap();
        let slope = (value - before).abs() / (next - time);
        assert!(slope <= 1.0 / 1e-9 * (1.0 + 1e-6), "slope {slope:e} at {next}");
        edges += usize::from((value - before).abs() > 1e-9 && slope > 0.9e9);
        (time, before) = (next, value);
    }
    // The start and nine clock ticks, some in several steps.
    assert!(edges >= 9, "{edges}");
    // On at 0, off at 10 ns and so on: at 95 ns nine toggles have followed.
    close(&run, "out.V", 0.0, 1e-9);
}

#[test]
fn slew() {
    // The sine rises at up to 6283 / s, the output at 1000 / s only.
    let input = "t > 0.1m ? (t > 1.3m ? 0 : 1) : 0";
    check(&format!("slew({input}, 1000, -4000)"), &TIMES, 1e-6, |t| {
        let up = (1000.0 * (t - 0.1e-3)).clamp(0.0, 1.0);
        if t > 1.3e-3 { (1.0 - 4000.0 * (t - 1.3e-3)).max(0.0) } else { up }
    });
    check("slew(V(s))", &TIMES, 1e-7, |t| (W * t).sin());
}

#[test]
fn last_crossing() {
    check("last_crossing(V(s) - 0.5, 1)", &[1.5e-3, 2.5e-3], 1e-9, |t| {
        t.floor() * 0.0 + (1.0 / 12.0 + (t * 1e3).floor()) * 1e-3
    });
    check("last_crossing(V(s) - 0.5, -1)", &[1.5e-3], 1e-9, |_| (5.0 / 12.0 + 1.0) * 1e-3);
}

#[test]
fn laplace_filters() {
    // A first-order low-pass at 1000 rad/s after a step at 0.1 ms.
    let low = |t: f64| if t > 0.1e-3 { 1.0 - (-1000.0 * (t - 0.1e-3)).exp() } else { 0.0 };
    for filter in [
        "laplace_nd(t > 0.1m ? 1 : 0, '{1}, '{1, 1m})",
        "laplace_np(t > 0.1m ? 1 : 0, '{1}, '{-1000, 0})",
        "laplace_zp(t > 0.1m ? 1 : 0, , '{-1000, 0})",
        "laplace_zd(t > 0.1m ? 1 : 0, , '{1, 1m})",
    ] {
        check(filter, &TIMES, 1e-6, low);
    }
}

#[test]
fn sampled_filters() {
    // The mean of the last two samples, taken each 0.1 ms.
    let sample = |k: f64| if k < 0.0 { 0.0 } else { k };
    let mean = |t: f64| {
        let k = (t / 0.1e-3 + 1e-6).floor();
        (sample(k) + sample(k - 1.0)) * 0.05e-3
    };
    for filter in ["zi_nd(t, '{0.5, 0.5}, '{1}, 0.1m)", "zi_zd(0.5 * t, '{-1, 0}, '{1}, 0.1m)"] {
        check(filter, &[0.05e-3, 0.15e-3, 0.58e-3, 1.33e-3], 1e-9, mean);
    }
    // y[k] = x[k] + y[k-1] / 2 of the constant 1, which begins after the first
    // sample, approaches 2.
    let grows = |t: f64| 2.0 - 0.5_f64.powf((t / 0.1e-3).floor() - 1.0);
    for filter in [
        "zi_np(t > 0.05m ? 1 : 0, '{1}, '{0.5, 0}, 0.1m)",
        "zi_zp(t > 0.05m ? 1 : 0, , '{0.5, 0}, 0.1m)",
    ] {
        check(filter, &[0.05e-3, 0.15e-3, 0.45e-3], 1e-9, grows);
    }
}

#[test]
fn symbolic_derivatives() {
    let run = started(
        "module top; electrical a, b, gnd; ground gnd; branch (a, gnd) s;
           (* desc = \"\" *) real x, y, z;
           analog begin
             V(a, gnd) <+ 3; V(b, gnd) <+ 0.5;
             x = ddx(V(a) * V(a) * V(b), V(a));
             y = ddx(V(a) > 1 ? exp(V(b)) : 0, V(b));
             z = ddx(V(a, b) * V(a, b), V(b));
           end
         endmodule",
    );
    close(&run, "x", 3.0, 1e-9);
    close(&run, "y", 0.5_f64.exp(), 1e-9);
    close(&run, "z", -5.0, 1e-9);
}

#[test]
fn operators_in_wrong_places_are_errors_with_a_line() {
    let list = errors(
        "module top; electrical a, gnd; ground gnd; integer i;
           analog begin
             if (V(a) > 0)
               V(a, gnd) <+ ddt(V(a));
           end
         endmodule",
    );
    let text = list[0].to_string();
    assert!(text.contains("misplaced-operator") || text.contains("test.va:6"), "{text}");
    assert_eq!(list[0].code.as_deref(), Some("misplaced-operator"), "{text}");
    assert!(text.contains("test.va:6"), "{text}");
}

#[test]
fn wrong_arguments_that_depend_on_parameters_are_errors() {
    for (expression, words) in [
        ("absdelay(V(s), -p)", "cannot be negative"),
        ("transition(1, 0, -p)", "cannot be negative"),
        ("slew(V(s), -p)", "must be positive"),
        ("slew(V(s), p, p)", "must be negative"),
        ("idtmod(V(s), 0, -p)", "must be positive"),
        ("zi_nd(V(s), '{1}, '{1}, -p)", "must be positive"),
    ] {
        let text = output(expression).replace("electrical s", "parameter real p = 2; electrical s");
        let list = errors(&text);
        assert_eq!(list.len(), 1, "{expression}: {list:?}");
        assert!(list[0].message.contains(words), "{expression}: {}", list[0]);
        assert!(list[0].to_string().contains("test.va:4"), "{}", list[0]);
    }
    let varying = errors(&output("laplace_nd(V(s), '{1}, '{1, t})"));
    assert_eq!(varying[0].code.as_deref(), Some("not-constant"));
}

/// An oscillator, whose phase returns to zero after each period. The state is
/// almost zero then, which must not ask for steps below the rounding of the time.
/// The second tolerance is that of a charge, far too strict for a phase.
#[test]
fn an_oscillator_goes_on_for_many_periods() {
    for (last, tolerances) in [("", [1e-4, 1e-6, 1e-8]), (", 0, 1e-14", [1e-4, 3e-7, 1e-7])] {
        let model = super::model(
            &format!(
                "module top; electrical out, gnd; ground gnd; (* desc = \"wave\" *) real wave;
                   real phase;
                   analog begin
                     phase = 6.283185307179586 * idtmod(1k, 0, 1{last});
                     wave = sin(phase);
                     V(out, gnd) <+ transition(wave > 0 ? 1 : 0, 0, 10u);
                   end endmodule"
            ),
            &[],
        );
        for tolerance in tolerances {
            let compiled = Arc::new(compile(&model, &Options::default()).unwrap());
            let settings = Settings { relative_tolerance: tolerance, ..Settings::default() };
            let mut run = Simulator::new(compiled, settings).unwrap();
            run.start(&Start::Steady).unwrap();
            // A quarter of the last period is over, or three.
            for (time, wave, level) in [(19.25e-3, 1.0, 1.0), (19.75e-3, -1.0, 0.0)] {
                let end = run.advance(time);
                assert!(end.is_ok(), "{tolerance:e}{last}: {}", super::show(&end.unwrap_err()));
                close(&run, "wave", wave, 1e-3);
                close(&run, "out.V", level, 1e-3);
            }
        }
    }
}
