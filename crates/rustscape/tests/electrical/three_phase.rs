//! Three phases in one connection.

use std::f64::consts::PI;

use crate::bench::{Bench, balanced, close};

fn phase(k: u8, time: f64) -> f64 {
    100.0 * PI * time - f64::from(k) * 2.0 * PI / 3.0
}

const SENSED: &str = "components
       s = three_phase_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
       m = foundation.electrical.sensors.three_phase;
       load = LOAD;
     end
     connections
       connect(s.p, m.p);
       connect(m.n, load.p);
       connect(s.n, *);
       MORE
     end";

fn loaded(load: &str, more: &str) -> Bench {
    Bench::new(&SENSED.replace("LOAD", load).replace("MORE", more))
}

#[test]
fn a_star_load_takes_constant_power() {
    let time = 0.0041;
    for more in ["connect(load.n, *);", ""] {
        let bench = loaded("three_phase_star_load(R = {20, 'Ohm'})", more);
        let found = bench.at(time, ["load.I(1)", "load.I(2)", "m.I(3)", "load.i_n", "m.P"]);
        for (k, i) in (0..).zip(&found[..3]) {
            close(*i, 5.0 * phase(k, time).sin(), 5.0);
        }
        close(found[3], 0.0, 5.0);
        close(found[4], 750.0, 750.0);
        let audit = bench.audit().source("s").lossless("m");
        close(balanced(&audit, 0.02).account("load").unwrap().dissipated, 15.0, 15.0);
    }
}

#[test]
fn a_star_load_with_inductance_lags() {
    let bench = loaded("three_phase_star_load(R = {3, 'Ohm'}, L = {10, 'mH'})", "");
    let reactance = PI;
    let lag = f64::atan2(reactance, 3.0);
    let time = 0.0072;
    let found = bench.at(time, ["load.I(1)", "load.I(2)", "load.I(3)"]);
    for (k, i) in (0..).zip(found) {
        let steady = |time| 100.0 / f64::hypot(3.0, reactance) * (phase(k, time) - lag).sin();
        close(i, steady(time) - steady(0.0) * f64::exp(-3.0 * time / 0.01), 20.0);
    }
    balanced(&bench.audit().source("s").lossless("m"), 0.02);
}

#[test]
fn a_delta_load_takes_three_times_the_power_of_a_star() {
    let bench = loaded("three_phase_delta_load(R = {60, 'Ohm'})", "");
    let time = 0.0041;
    let [a, b, inner, p] = bench.at(time, ["load.I(1)", "load.I(2)", "load.I_b(1)", "m.P"]);
    close(a, 5.0 * phase(0, time).sin(), 5.0);
    close(b, 5.0 * phase(1, time).sin(), 5.0);
    close(inner, 3.0_f64.sqrt() * 100.0 / 60.0 * (phase(0, time) + PI / 6.0).sin(), 5.0);
    close(p, 750.0, 750.0);
    balanced(&bench.audit().source("s").lossless("m"), 0.02);

    // With inductance, the delta equals a star of a third.
    let delta = loaded("three_phase_delta_load(R = {9, 'Ohm'}, L = {30, 'mH'})", "");
    let star = loaded("three_phase_star_load(R = {3, 'Ohm'}, L = {10, 'mH'})", "");
    let names = ["load.I(1)", "load.I(2)", "load.I(3)"];
    for (a, b) in delta.at(time, names).into_iter().zip(star.at(time, names)) {
        close(a, b, 20.0);
    }
    balanced(&delta.audit().source("s").lossless("m"), 0.02);
}

#[test]
fn a_splitter_leads_each_phase_to_its_terminal() {
    let bench = Bench::new(
        "components
           s = three_phase_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
           x = phase_splitter;
           a = resistor(R = {10, 'Ohm'});
           b = resistor(R = {20, 'Ohm'});
           c = resistor(R = {50, 'Ohm'});
         end
         connections
           connect(s.p, x.p);
           connect(x.a, a.p);
           connect(x.b, b.p);
           connect(x.c, c.p);
           connect(s.n, a.n, b.n, c.n, *);
         end",
    );
    let time = 0.0033;
    let [a, b, c, n] = bench.at(time, ["a.i", "b.i", "c.i", "s.i_n"]);
    let wanted: Vec<f64> =
        (0..).zip([10.0, 5.0, 2.0]).map(|(k, amp)| amp * phase(k, time).sin()).collect();
    close(a, wanted[0], 10.0);
    close(b, wanted[1], 10.0);
    close(c, wanted[2], 10.0);
    close(n, wanted.iter().sum(), 10.0);
    balanced(&bench.audit().source("s").lossless("x"), 0.02);
}

#[test]
fn a_reference_shorts_all_phases() {
    // Each phase of the source has a resistance of its own.
    let bench = Bench::new(
        "components
           s = three_phase_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
           out = phase_splitter;
           back = phase_splitter;
           a = resistor(R = {2, 'Ohm'});
           b = resistor(R = {2, 'Ohm'});
           c = resistor(R = {2, 'Ohm'});
           g = three_phase_reference;
         end
         connections
           connect(s.p, out.p);
           connect(out.a, a.p);
           connect(out.b, b.p);
           connect(out.c, c.p);
           connect(a.n, back.a);
           connect(b.n, back.b);
           connect(c.n, back.c);
           connect(back.p, g.V);
           connect(s.n, *);
         end",
    );
    let time = 0.0033;
    close(bench.at(time, ["c.i"])[0], 50.0 * phase(2, time).sin(), 50.0);
    balanced(&bench.audit().source("s"), 0.02);
}
