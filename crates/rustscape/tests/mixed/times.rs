//! Times of events against integration with a step of one picosecond.

use rustscape::session::Options;

use crate::common::{build, close, numbers};

/// A digital inverter with a delay drives two stages with a resistor and a
/// capacitor each. Two comparators with hysteresis look at the second one.
const OSCILLATOR: &str = "
module top;
    electrical a, b, gnd; ground gnd;
    reg d;
    real level;
    analog begin
        level = d ? 5 : 0;
        I(a, gnd) <+ (V(a, gnd) - level) / 1k + 100p * ddt(V(a, gnd));
        I(a, b) <+ V(a, b) / 2k;
        // The load of the second stage grows with the square of its voltage.
        I(b, gnd) <+ 50p * ddt(V(b, gnd)) + 1e-4 * V(b, gnd) * V(b, gnd);
    end
    initial begin d = 1; #20 d = 0; end
    always @(cross(V(b) - 1.8, +1, 1e-15)) begin $display(\"%.6f\", $realtime); d <= #3.25 0; end
    always @(cross(V(b) - 0.6, -1, 1e-15)) begin $display(\"%.6f\", $realtime); d <= #7.5 1; end
endmodule";

/// The same in Rust, with one picosecond for each step of fourth order.
/// Within a step, changes of the level and crossings have their exact places.
fn reference(stop: f64) -> Vec<f64> {
    let slope = |v: [f64; 2], level: f64| {
        let between = (v[0] - v[1]) / 2e3;
        [(-(v[0] - level) / 1e3 - between) / 100e-12, (between - 1e-4 * v[1] * v[1]) / 50e-12]
    };
    let moved = |v: [f64; 2], level: f64, h: f64| {
        let add = |s: [f64; 2], h: f64| [v[0] + h * s[0], v[1] + h * s[1]];
        let one = slope(v, level);
        let two = slope(add(one, h / 2.0), level);
        let three = slope(add(two, h / 2.0), level);
        let four = slope(add(three, h), level);
        let all = |i: usize| v[i] + h / 6.0 * (one[i] + 2.0 * (two[i] + three[i]) + four[i]);
        [all(0), all(1)]
    };
    let (h, mut level) = (1e-12, 5.0);
    let mut v = rest(level);
    // The level falls after 20 ns.
    let mut change = Some((20e-9, 0.0));
    let mut times = Vec::new();
    for k in 0_u32.. {
        let begin = f64::from(k) * h;
        if begin >= stop {
            break;
        }
        let last = v[1];
        if let Some((when, next)) = change.filter(|(when, _)| *when < begin + h) {
            v = moved(v, level, when - begin);
            level = next;
            v = moved(v, level, begin + h - when);
            change = None;
        } else {
            v = moved(v, level, h);
        }
        for (limit, up, delay, next) in [(1.8, true, 3.25e-9, 0.0), (0.6, false, 7.5e-9, 5.0)] {
            let crossed =
                if up { last <= limit && v[1] > limit } else { last >= limit && v[1] < limit };
            if crossed {
                let time = begin + h * (limit - last) / (v[1] - last);
                times.push(time);
                change = Some((time + delay, next));
            }
        }
    }
    times
}

/// Where the capacitors are at rest.
fn rest(level: f64) -> [f64; 2] {
    // The same current flows through both resistors: (5 - b)/3k = 1e-4 b^2.
    let b = (-1.0 + (1.0 + 4.0 * 0.3 * level).sqrt()) / 0.6;
    [b + 2e3 * 1e-4 * b * b, b]
}

#[test]
fn events_have_the_times_of_integration_in_picoseconds() {
    let mut options = Options::until(5e-6);
    options.rtol = 1e-9;
    options.atol = 1e-9;
    let mut run = build(OSCILLATOR).simulate(&options).unwrap();
    run.run().unwrap();
    let found = numbers(&mut run);
    let expected = reference(5e-6);
    assert!(expected.len() > 20, "{}", expected.len());
    assert_eq!(found.len(), expected.len());
    for (found, expected) in found.iter().zip(&expected) {
        close(found * 1e-9, *expected, 1e-12);
    }
}

#[test]
fn a_run_is_the_same_however_it_is_divided() {
    let model = build(OSCILLATOR);
    let mut whole = model.simulate(&Options::until(2e-6)).unwrap();
    whole.run().unwrap();
    let mut parts = model.simulate(&Options::until(2e-6)).unwrap();
    parts.advance_to(5.55e-7).unwrap();
    let state = parts.snapshot();
    parts.advance_to(1.1e-6).unwrap();
    let (first, voltage) = (numbers(&mut parts), parts.analog().value("b.V", None).unwrap());
    // Back, and the same again.
    parts.restore(&state).unwrap();
    parts.advance_to(1.1e-6).unwrap();
    let again = numbers(&mut parts);
    assert!(!again.is_empty() && first.ends_with(&again));
    close(parts.analog().value("b.V", None).unwrap(), voltage, 0.0);
    parts.run().unwrap();
    let all: Vec<f64> = first.into_iter().chain(numbers(&mut parts)).collect();
    let whole = numbers(&mut whole);
    assert_eq!(all.len(), whole.len());
    for (one, other) in all.iter().zip(&whole) {
        close(*one, *other, 0.5);
    }
}
