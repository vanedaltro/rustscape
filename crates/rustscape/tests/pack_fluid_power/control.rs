//! Spools and solenoids.

use std::f64::consts::PI;

use crate::bench::{Bench, account};
use crate::{bench, near, step};

fn spool(source: &str, parameters: &str) -> Bench {
    bench(&format!(
        "components
           u = SS.{source};
           x = F.control.spool({parameters});
         end
         connections
           connect(u.y, x.u);
         end"
    ))
}

#[test]
fn a_spool_answers_a_small_step_as_a_system_of_second_order() {
    let mut run = spool("constant(c = 0.3)", "f_n = {40, 'Hz'}, damping = 0.8");
    let (w, z) = (2.0 * PI * 40.0, 0.8_f64);
    let wd = w * (1.0 - z * z).sqrt();
    for k in 1..=20 {
        let t = f64::from(k) * 1e-3;
        let turned = (wd * t).cos() + z * w / wd * (wd * t).sin();
        run.to(t).is("x.s", 0.3 * (1.0 - (-z * w * t).exp() * turned), 1e-7);
    }
}

#[test]
fn a_spool_needs_its_stroke_time() {
    // Fast, but not faster than 20 ms for the stroke. It reaches this speed with the time
    // constant 1/(2 damping w_n).
    let mut run = spool("constant(c = 1)", "f_n = {200, 'Hz'}, damping = 1, t_stroke = {20, 'ms'}");
    let lag = 1.0 / (2.0 * 2.0 * PI * 200.0);
    for t in [2e-3, 8e-3, 16e-3] {
        let x = (t - lag * (1.0 - (-t / lag).exp())) / 20e-3;
        run.to(t).is("x.s", x, 1e-7);
    }
    run.to(0.06).is("x.s", 1.0, 1e-9);
}

#[test]
fn a_spool_has_the_frequency_response_of_its_data_sheet() {
    // 0.707 at 35 Hz and 90 degrees at 40 Hz
    let numbers = "[f, d] = F.data_sheets.spool_dynamics({35, 'Hz'}, {40, 'Hz'});";
    let swing = |hertz: f64| {
        let mut run = bench(&format!(
            "parameters
               {numbers}
             end
             components
               u = SS.sine(amp = 0.1, frequency = {{{hertz}, 'Hz'}});
               x = F.control.spool(f_n = f, damping = d);
             end
             connections
               connect(u.y, x.u);
             end"
        ));
        run.to(10.0 / hertz);
        let (x, v) = (run.value("x.s"), run.value("x.v") / (2.0 * PI * hertz));
        (x.hypot(v) / 0.1, (-x).atan2(v).to_degrees())
    };
    let (amplitude, _) = swing(35.0);
    near(amplitude, 0.5_f64.sqrt(), 1e-5);
    let (_, lag) = swing(40.0);
    near(lag, 90.0, 1e-5);
}

const SOLENOID: &str = "components
       u = SS.time_table(t_table = {[0, 0.3, 0.3001, 1], 's'}, y_table = {[24, 24, 0, 0], 'V'});
       source = foundation.electrical.sources.controlled_voltage;
       x = F.control.solenoid;
     end
     connections
       connect(u.y, source.vT);
       connect(source.p, x.p); connect(source.n, x.n, *);
     end";

/// Position, speed and current of the default solenoid at 24 V, between its stops. At the
/// start the spring holds the spool against a stop.
fn plunger(&[x, v, i]: &[f64; 3]) -> [f64; 3] {
    let gap = 6e-3 - x;
    let (l, slope) = (0.4 * 3e-3 / gap, 0.4 * 3e-3 / (gap * gap));
    let force = slope * i * i / 2.0 - 12.0 - 4000.0 * x - 15.0 * v;
    let force = if x <= 0.0 { force.max(0.0) } else { force };
    [v, force / 0.06, (24.0 - 19.2 * i - slope * v * i) / l]
}

#[test]
fn a_solenoid_pulls_in_and_falls_off() {
    let mut run = bench(SOLENOID);
    let mut state = [0.0; 3];
    let (h, mut k) = (1e-6, 0_u32);
    let mut compared = 0;
    for n in 1..=60 {
        while f64::from(k) * h < f64::from(n) * 1e-3 - h / 2.0 {
            step(&mut state, h, plunger);
            k += 1;
        }
        if state[0] > 2.99e-3 {
            break;
        }
        run.to(f64::from(n) * 1e-3);
        // The lower stop gives way by about a micrometre at the start.
        assert!(
            (run.value("x.s") * 3e-3 - state[0]).abs() < 5e-6,
            "{} {state:?}",
            run.value("x.s")
        );
        assert!((run.value("x.coil.current") - state[2]).abs() < 2e-3, "{state:?}");
        compared += usize::from(state[0] > 1e-4);
    }
    assert!(compared > 2, "{compared}");
    // Held with the rated current, which it reaches with L/R = 21 ms. The coil pulls 80 N more
    // than the spring, by which the stop gives way 8 um or 0.0027 of the stroke.
    run.to(0.299).is("x.s", 1.0, 3e-3).is("x.coil.current", 1.25, 1e-4);
    let (i, x) = (run.value("x.coil.current"), run.value("x.s") * 3e-3);
    let force = i * i / 2.0 * 0.4 * 3e-3 / (6e-3 - x).powi(2);
    near(-run.value("x.coil.f"), force, 1e-6);
    run.to(0.6).is("x.s", 0.0, 3e-3);
    let report = run.audit(&["source"]);
    assert!(report.account("x.coil").unwrap().dissipated > 0.0);
    // Everything is as at the start, except the current that is left.
    account(&report, "x.spool", 0.0, 0.0);
}

#[test]
fn two_solenoids_move_a_spool_both_ways() {
    let mut run = bench(
        "components
           a = SS.time_table(t_table = {[0, 0.08, 0.0801, 1], 's'}, y_table = {[24, 24, 0, 0], 'V'});
           b = SS.time_table(t_table = {[0, 0.2, 0.2001, 0.3, 0.3001, 1], 's'}, y_table = {[0, 0, 24, 24, 0, 0], 'V'});
           source_a = foundation.electrical.sources.controlled_voltage;
           source_b = foundation.electrical.sources.controlled_voltage;
           x = F.control.double_solenoid;
         end
         connections
           connect(a.y, source_a.vT); connect(b.y, source_b.vT);
           connect(source_a.p, x.pa); connect(source_b.p, x.pb);
           connect(source_a.n, source_b.n, x.na, x.nb, *);
         end",
    );
    // The same 80 N on the stops as in the test above
    run.to(0.079).is("x.s", 1.0, 3e-3);
    run.to(0.199).is("x.s", 0.0, 2e-2);
    run.to(0.299).is("x.s", -1.0, 3e-3);
    run.to(0.5).is("x.s", 0.0, 2e-3);
    run.audit(&["source_a", "source_b"]);
}
