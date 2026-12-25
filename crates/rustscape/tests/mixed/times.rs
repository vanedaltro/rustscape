//! Times of events against integration with a step of one picosecond.

use rustscape::digital::{Bit, Bits, Value};
use rustscape::session::{MixedSimulation, Options};
use rustscape::solver::Progress;

use crate::common::{build, close, fails, numbers, run, start};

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

#[test]
fn digital_events_go_on_when_a_time_stands_for_several_ticks() {
    // From about 9 s on, neighbouring numbers for the time in seconds are more
    // than one femtosecond apart.
    let mut run = run(
        "`timescale 1s/1ms
        module top;
            electrical a, gnd; ground gnd;
            integer n;
            analog V(a, gnd) <+ sin($abstime);
            initial n = 0;
            always #0.7 begin
                n = n + 1;
                if (n == 100) $display(\"%.9f\", V(a));
            end
        endmodule",
        100.0,
    );
    let [value] = numbers(&mut run)[..] else { panic!("the event must come once") };
    close(value, 70.0_f64.sin(), 1e-6);
    assert_eq!(real_or_whole(&run, "top.n"), 142.0);
}

/// An integer as a number.
fn real_or_whole(run: &MixedSimulation, path: &str) -> f64 {
    let engine = run.digital().unwrap();
    match engine.value(engine.find(path).unwrap()) {
        Some(Value::Bits(bits)) => f64::from(u32::try_from(bits.to_u64().unwrap()).unwrap()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_step_that_fails_after_a_digital_event_is_made_again_up_to_it() {
    // The equation of `b` has no solution if `on` is one at 1.0015 ms. The
    // digital part turns it off half a microsecond before.
    let text = "`timescale 1ms/1fs
        module top;
            electrical a, b, gnd; ground gnd;
            reg on; real bad;
            analog begin
                @(initial_step) bad = 0;
                I(a, gnd) <+ 1m * ddt(V(a)) - on;
                @(timer(1.0015m)) bad = on;
                I(b, gnd) <+ exp(V(b)) - (1.5 - 2 * bad);
            end
            initial begin on = 0; #0.001 on = 1; #OFF on = 0; end
        endmodule";
    let done = run(&text.replace("OFF", "1"), 2e-3);
    close(done.analog().value("a.V", None).unwrap(), 1.0, 1e-6);
    close(done.analog().value("b.V", None).unwrap(), 1.5_f64.ln(), 1e-6);
    // Without that, the failure is reported.
    assert_eq!(fails(&text.replace("OFF", "1.5"), 2e-3).0, "no-solution");
}

#[test]
fn a_value_from_outside_comes_at_the_present_time() {
    let mut run = start(
        "module top;
            electrical a, gnd; ground gnd;
            reg d;
            analog V(a, gnd) <+ $abstime;
            initial d = 0;
            always @(posedge d) begin
                $display(\"%.6f\", $realtime);
                #10 $display(\"%.6f\", $realtime);
            end
        endmodule",
        1e-6,
    );
    run.advance_to(1e-7).unwrap();
    run.set_digital("top.d", &Value::Bits(Bits::single(Bit::One))).unwrap();
    run.run().unwrap();
    assert_eq!(numbers(&mut run), [100.0, 110.0]);
}

#[test]
fn a_run_that_has_finished_stays_so_in_a_snapshot() {
    for end in ["analog @(timer(50n)) $finish;", "initial #50 $finish;"] {
        let text = format!(
            "module top; electrical a, gnd; ground gnd; analog V(a, gnd) <+ 1; {end} endmodule"
        );
        let mut run = start(&text, 1e-6);
        assert_eq!(run.run().unwrap(), Progress::Finished);
        close(run.time(), 5e-8, 1e-18);
        let state = run.snapshot();
        run.restore(&state).unwrap();
        assert_eq!(run.run().unwrap(), Progress::Finished, "{end}");
        close(run.time(), 5e-8, 1e-18);
    }
}

#[test]
fn many_events_close_to_each_other_keep_their_times() {
    // Sixty crossings, each 200 ps after the last one, after a second.
    let crossing = |k: usize| {
        format!(
            "@(cross($abstime - 1 - {k} * 200p, +1, 1f)) begin
                x = x + 1; $display(\"%.3f\", ($abstime - 1 - {k} * 200p) * 1e12);
            end\n"
        )
    };
    let crossings: String = (0..60).map(crossing).collect();
    let mut run = run(
        &format!(
            "module top; electrical a; real x;
                analog begin @(initial_step) x = 0; {crossings} V(a) <+ x; end
            endmodule"
        ),
        2.0,
    );
    let late = numbers(&mut run);
    assert_eq!(late.len(), 60);
    // Neighbouring numbers near a second are 2e-4 ps apart.
    assert!(late.iter().all(|late| late.abs() < 0.01), "{late:?}");
}

#[test]
fn a_run_that_is_too_long_says_what_helps() {
    let text = |scale: &str| {
        format!("`timescale {scale}\nmodule top; electrical a; analog V(a) <+ 1; endmodule")
    };
    // No `timescale` makes the ticks of such a program coarser.
    for scale in ["1s/1ms", "1fs/1fs"] {
        let (code, message) = fails(&text(scale), 3e4);
        assert_eq!(code, "too-large");
        assert!(message.contains("femtoseconds"), "{message}");
        assert!(!message.contains("coarser"), "{message}");
    }
}

/// Late in a run, one number for the time in seconds stands for several ticks,
/// and its neighbour is some ticks later. A source that changes between two such
/// times charges a capacitor all the same, by a closed form.
#[test]
fn digital_events_that_are_one_digit_of_the_time_apart_all_happen() {
    let ways = [
        "level = d ? 5 : 0;",
        "level = transition(d ? 5 : 0, 0, 1f);",
        "level = d ? 5 : 0; @(cross(V(b) - 2.5, 0)) n = n + 1;",
    ];
    for way in ways {
        for (gap, late) in [(1_u32, 3_u32), (1, 10), (2, 10), (15, 100), (40, 100), (300, 100)] {
            let mut run = run(
                &format!(
                    "`timescale 1fs/1fs
                    module top;
                        electrical a, b, gnd; ground gnd;
                        reg d; real level; integer n, k;
                        analog begin
                            {way}
                            I(a, gnd) <+ (V(a, gnd) - level) / 1k + 1m * ddt(V(a, gnd));
                            V(b, gnd) <+ level;
                        end
                        always @(d) k = k + 1;
                        initial begin
                            k = 0; d = 0;
                            #({late}000000000000001) d = 1;
                            #{gap} d = 0; #{gap} d = 1; #{gap} d = 0; #{gap} d = 1;
                            #500000000000000 $display(\"%.9f\", V(a));
                        end
                    endmodule"
                ),
                f64::from(late) + 0.6,
            );
            let [value] = numbers(&mut run)[..] else { panic!("the event must come once") };
            close(value, 5.0 * (1.0 - (-0.5_f64).exp()), 1e-5);
            assert_eq!(real_or_whole(&run, "top.k"), 6.0);
            let steps = run.analog().inner().statistics().steps;
            assert!(steps < 500, "{steps}");
        }
    }
}
