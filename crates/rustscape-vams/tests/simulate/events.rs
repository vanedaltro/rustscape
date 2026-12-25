//! Events, and variables that keep their values.

use super::{close, errors, started};

#[test]
fn a_rising_crossing_happens_once_in_each_period() {
    // The scenario of the specification: a sine of 1 kHz.
    let mut run = started(
        "module top; electrical s, gnd; ground gnd;
           (* desc = \"\" *) integer count; (* desc = \"\" *) real last;
           analog begin
             V(s, gnd) <+ sin(2 * `M_PI * 1000 * $abstime - 0.5);
             @(cross(V(s), +1, 1n)) begin count = count + 1; last = $abstime; end
           end
         endmodule",
    );
    let offset = 0.5 / (2.0 * std::f64::consts::PI * 1000.0);
    for period in 0..8 {
        let period = f64::from(period);
        run.advance(period * 1e-3 + 0.9e-3).unwrap();
        close(&run, "count", period + 1.0, 0.0);
        close(&run, "last", period * 1e-3 + offset, 1e-9);
    }
}

#[test]
fn timers_and_directions() {
    let mut run = started(
        "module top; (* desc = \"\" *) integer a, b, c, d; real x;
           analog begin
             @(timer(1m)) a = a + 1;
             @(timer(0.5m, 1m)) b = b + 1;
             x = $abstime < 1m ? $abstime : 2m - $abstime;
             @(cross(x - 0.7m, -1)) c = c + 1;
             @(cross(x - 0.7m)) d = d + 1;
           end
         endmodule",
    );
    run.advance(3e-3).unwrap();
    for (name, count) in [("a", 1.0), ("b", 3.0), ("c", 1.0), ("d", 2.0)] {
        close(&run, name, count, 0.0);
    }
}

#[test]
fn a_comparator_with_a_memory() {
    // Switches on above 0.6 and off below 0.4.
    let mut run = started(
        "module top; electrical s, gnd; ground gnd; (* desc = \"\" *) integer on;
           analog begin
             V(s, gnd) <+ $abstime < 1m ? 1000 * $abstime : 2 - 1000 * $abstime;
             @(above(V(s) - 0.6)) on = 1;
             @(above(0.4 - V(s))) on = 0;
           end
         endmodule",
    );
    for (time, on) in [(0.5e-3, 0.0), (0.7e-3, 1.0), (1.5e-3, 1.0), (1.7e-3, 0.0)] {
        run.advance(time).unwrap();
        close(&run, "on", on, 0.0);
    }
}

#[test]
fn a_variable_keeps_its_value_without_an_event() {
    // The latch is written only while the input is high.
    let mut run = started(
        "module top; electrical s, gnd; ground gnd; (* desc = \"\" *) real peak;
           analog begin
             V(s, gnd) <+ sin(2 * `M_PI * 1000 * $abstime);
             $bound_step(1u);
             if (V(s) > peak) peak = V(s);
           end
         endmodule",
    );
    run.advance(0.1e-3).unwrap();
    close(&run, "peak", (0.2 * std::f64::consts::PI).sin(), 1e-6);
    run.advance(0.9e-3).unwrap();
    close(&run, "peak", 1.0, 1e-4);
}

#[test]
fn the_start_and_named_events() {
    let mut run = started(
        "module top; parameter real p = 3; event tick; real base, later;
           (* desc = \"\" *) integer n, m; (* desc = \"\" *) real x;
           analog initial later = 2 * p;
           analog begin
             @(initial_step) base = p + 1;
             x = base + later;
             @(timer(1m, 1m)) begin n = n + 1; if (n % 2 == 0) -> tick; end
             @(tick) m = m + 10;
           end
         endmodule",
    );
    close(&run, "x", 10.0, 0.0);
    run.advance(5.5e-3).unwrap();
    close(&run, "n", 5.0, 0.0);
    close(&run, "m", 20.0, 0.0);
}

#[test]
fn an_event_reads_what_the_program_has_calculated_before_it() {
    let mut run = started(
        "module top; real x; (* desc = \"\" *) real held[0:1]; (* desc = \"\" *) real after;
           analog begin
             x = 3 * $abstime;
             @(timer(1m, 1m)) begin held[1] = held[0]; held[0] = x; end
             after = held[0] + held[1];
           end
         endmodule",
    );
    run.advance(2.5e-3).unwrap();
    close(&run, "held[0]", 6e-3, 1e-12);
    close(&run, "held[1]", 3e-3, 1e-12);
    close(&run, "after", 9e-3, 1e-12);
}

#[test]
fn bound_step_limits_steps() {
    let mut run = started(
        "module top; electrical s, gnd; ground gnd;
           analog begin
             V(s, gnd) <+ 1;
             if ($abstime < 1m) $bound_step(0.1m);
             @(timer(2m)) $bound_step(0.01m);
           end
         endmodule",
    );
    let (mut time, mut steps) = (0.0, Vec::new());
    while time < 3e-3 {
        let next = run.step(30e-3).unwrap();
        steps.push((time, next - time));
        time = next;
    }
    assert!(steps.iter().all(|(t, step)| *t >= 1e-3 || *step <= 0.1e-3 * (1.0 + 1e-9)));
    assert!(steps.iter().any(|(t, step)| *t >= 1e-3 && *step > 0.2e-3), "{steps:?}");
    let first = steps.iter().find(|(t, _)| *t >= 2e-3 - 1e-12).unwrap();
    assert!(first.1 <= 0.01e-3 * (1.0 + 1e-9), "{first:?}");
}

#[test]
fn a_bound_of_zero_that_stays_ends_the_run() {
    let mut run = started(
        "module top; electrical s, gnd; ground gnd; real left;
           analog begin
             I(s, gnd) <+ (V(s, gnd) - 1) / 1k + 1n * ddt(V(s, gnd));
             left = max(V(s, gnd) - 10, 0);
             $bound_step(left);
           end
         endmodule",
    );
    let errors = run.advance(1e-3).unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some("too-many-steps"));
    assert!(
        crate::show(&errors).contains("allows no step above 0.0 s here"),
        "{}",
        crate::show(&errors)
    );
}

#[test]
fn either_of_two_events() {
    let mut run = started(
        "module top; (* desc = \"\" *) integer n; real x;
           analog begin
             x = sin(6.283185307179586 * 1k * $abstime);
             @(cross(x - 0.5, +1) or timer(0.5m, 1m)) n = n + 1;
           end endmodule",
    );
    run.advance(3e-3).unwrap();
    close(&run, "n", 6.0, 0.0);
}

#[test]
fn a_value_of_the_start_does_not_reach_what_ran_before_it() {
    let mut run = started(
        "module top; (* desc = \"\" *) real y; real x;
           analog begin y = x; @(initial_step) x = 5; end
         endmodule",
    );
    run.advance(1e-3).unwrap();
    close(&run, "y", 5.0, 0.0);
}

#[test]
fn a_disabled_crossing_does_nothing() {
    // The sine rises through zero at 1, 2 and 3 ms and falls at 0.5, 1.5, 2.5 ms.
    let mut run = started(
        "module top; (* desc = \"\" *) integer up, down, never, high; real x;
           analog begin
             x = sin(2 * `M_PI * 1000 * $abstime);
             @(cross(x, +1, 1n, 1u, $abstime > 1.5m)) up = up + 1;
             @(cross(x, -1, 1n, 1u, $abstime < 1.2m)) down = down + 1;
             @(cross(x, +1, 1n, 1u, 0)) never = never + 1;
             @(above(x - 0.5, 1n, 1u, $abstime > 1.5m)) high = high + 1;
           end
         endmodule",
    );
    run.advance(3.3e-3).unwrap();
    for (name, count) in [("up", 2.0), ("down", 1.0), ("never", 0.0), ("high", 2.0)] {
        close(&run, name, count, 0.0);
    }
}

#[test]
fn an_event_cannot_leave_a_block_around_it() {
    let found = errors(
        "module top; (* desc = \"\" *) real x;
           analog begin : all
             @(timer(1m)) disable all;
             x = 1;
           end
         endmodule",
    );
    assert_eq!(found[0].code.as_deref(), Some("misplaced"), "{found:?}");
    // One within the event is no problem.
    let mut run = started(
        "module top; (* desc = \"\" *) real x;
           analog @(timer(1m)) begin : all x = 1; disable all; x = 2; end
         endmodule",
    );
    run.advance(2e-3).unwrap();
    close(&run, "x", 1.0, 0.0);
}

/// What the summary of a run lists shows the program, not the source of the
/// simulator.
#[test]
fn causes_of_events_show_their_line() {
    let mut run = started(
        "module top; electrical a, b, gnd; ground gnd; (* desc = \"\" *) integer n;
           analog begin
             V(a, gnd) <+ sin(2 * `M_PI * 1000 * $abstime - 0.5);
             @(cross(V(a) - 0.1, +1)) n = n + 1;
             @(above(V(a) - 0.2)) n = n + 1;
             @(timer(0.1m)) n = n + 1;
             @(cross(V(a) - 0.3) or timer(0.2m, 1m)) n = n + 1;
             I(b, gnd) <+ V(b, gnd) - 1;
             if (V(a) > 0.4) V(b, gnd) <+ 0;
           end endmodule",
    );
    run.advance(2e-3).unwrap();
    let sources = run.event_sources();
    assert!(sources.len() >= 4, "{sources:?}");
    for source in sources {
        let rustscape_ir::Origin::Source { file, .. } = &source.origin else { continue };
        assert_eq!(&**file, "test.va", "{}", source.description);
    }
}
