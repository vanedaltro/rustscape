//! Relay, fuse, varistor and suppressor.

use crate::bench::text;
use crate::{bench, near, quick, supply};

/// A relay that is turned on after 1 ms and off after 50 ms, with a lamp at each contact.
const RELAY: &str = "components
       u = foundation.electrical.sources.controlled_voltage;
       way = foundation.signal.sources.pulse_train(high = {5, 'V'}, t_delay = {1, 'ms'}, t_width = {49, 'ms'}, t_period = {1, 's'});
       k = electronics.protection.relay;
       s = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
       a = foundation.electrical.elements.resistor(R = {10, 'Ohm'});
       b = foundation.electrical.elements.resistor(R = {20, 'Ohm'});
     end
     connections
       connect(way.y, u.vT); connect(u.p, k.p);
       connect(s.p, k.c); connect(k.no, a.p); connect(k.nc, b.p);
       connect(u.n, k.n, s.n, a.n, b.n, *);
     end";

#[test]
fn a_relay_closes_bounces_and_opens() {
    let mut bench = bench(RELAY);
    let on = 12.0 / 10.02;
    let rest = 12.0 / 20.02;
    bench.to(0.9e-3).is("b.i", rest, 1e-6).is("a.i", 0.0, 1e-6);
    // The current reaches 50 of 71.4 mA after L/R log(1/(1 - 0.7)).
    let pulled = 1e-3 + 0.1 / 70.0 * f64::ln(1.0 / 0.3);
    bench.to(pulled - 1e-6).is("b.i", rest, 1e-6);
    bench.to(pulled + 1e-6).is("b.i", 0.0, 1e-6).is("a.i", 0.0, 1e-6);
    let touch = pulled + 5e-3;
    bench.to(touch - 1e-6).is("a.i", 0.0, 1e-6);
    // Three times closed and open within a millisecond, and then closed.
    for part in 0..6_u32 {
        let wanted = if part % 2 == 0 { on } else { 0.0 };
        bench.to(touch + (f64::from(part) + 0.5) / 6.0 * 1e-3).is("a.i", wanted, 1e-6);
    }
    bench.to(touch + 1.001e-3).is("a.i", on, 1e-6);
    bench.to(49e-3).is("k.i", 5.0 / 70.0, 1e-7);
    // The source of the coil goes to 0 V and lets its current go on.
    let dropped = 50e-3 + 0.1 / 70.0 * f64::ln(5.0 / 70.0 / 0.01);
    bench.to(dropped - 1e-6).is("a.i", on, 1e-6);
    bench.to(dropped + 1e-6).is("a.i", 0.0, 1e-6).is("b.i", 0.0, 1e-6);
    bench.to(dropped + 3e-3 - 1e-6).is("b.i", 0.0, 1e-6);
    bench.to(dropped + 3.01e-3).is("b.i", rest, 1e-6);
    bench.to(0.1).is("b.i", rest, 1e-6);
    let report = bench.audit(&["u", "s"]);
    assert!(report.account("k").unwrap().dissipated > 0.0, "{report}");
}

#[test]
fn a_relay_starts_where_the_current_of_its_coil_holds_it() {
    // The start of `pulled` counts only between 10 and 50 mA.
    for (milliamperes, pulled, wanted) in [
        (70.0, 0, 1.0),
        (70.0, 1, 1.0),
        (30.0, 0, 0.0),
        (30.0, 1, 1.0),
        (0.0, 0, 0.0),
        (0.0, 1, 0.0),
    ] {
        let mut bench = bench(&format!(
            "components
               u = foundation.electrical.sources.dc_voltage(v0 = {{{}, 'mV'}});
               k = electronics.protection.relay(i.value = {{{milliamperes}, 'mA'}}, pulled.value = {pulled});
               s = foundation.electrical.sources.dc_voltage(v0 = {{12, 'V'}});
               a = foundation.electrical.elements.resistor(R = {{10, 'Ohm'}});
               b = foundation.electrical.elements.resistor(R = {{20, 'Ohm'}});
             end
             connections
               connect(u.p, k.p); connect(s.p, k.c); connect(k.no, a.p); connect(k.nc, b.p);
               connect(u.n, k.n, s.n, a.n, b.n, *);
             end",
            70.0 * milliamperes
        ));
        for time in [1e-6, 0.05] {
            bench.to(time).is("k.pulled", wanted, 0.0);
            bench.is("a.i", wanted * 12.0 / 10.02, 1e-6);
            bench.is("b.i", (1.0 - wanted) * 12.0 / 20.02, 1e-6);
        }
    }
}

/// A fuse with a constant current.
fn heated(amperes: f64) -> String {
    format!(
        "components
           s = foundation.electrical.sources.dc_current(i0 = {{{amperes}, 'A'}});
           r = foundation.electrical.elements.resistor(R = {{100, 'Ohm'}});
           f = electronics.protection.fuse;
         end
         connections
           connect(s.n, f.p, r.p); connect(f.n, s.p, r.n, *);
         end"
    )
}

/// The current that flows through the fuse beside 100 Ohm.
fn through(amperes: f64) -> f64 {
    amperes * 100.0 / 100.05
}

#[test]
fn a_fuse_melts_on_its_curve() {
    for amperes in [2.8, 5.0, -10.0, 100.0] {
        let ratio = (2.6 / through(amperes)).powi(2);
        let time = -4.0 / (2.6 * 2.6) * f64::ln(1.0 - ratio);
        let mut bench = bench(&heated(amperes));
        bench.to(time * (1.0 - 1e-4)).is("f.blown", 0.0, 0.0);
        bench.to(time * (1.0 + 1e-4)).is("f.blown", 1.0, 0.0);
        bench.audit(&["s"]);
        if amperes > 99.0 {
            // Close to the melting integral for a large current.
            near(time * amperes * amperes, 4.0, 2e-3);
        }
    }
    let mut bench = bench(&heated(2.55));
    bench.to(100.0).is("f.blown", 0.0, 0.0);
    bench.is("f.m", (through(2.55) / 2.6).powi(2), 1e-6);
}

/// Time at which pulses with the width `on` and the period `period` melt the
/// default fuse, from the exponentials of heating and cooling.
fn melted_by_pulses(amperes: f64, on: f64, period: f64) -> Option<f64> {
    let tau = 4.0 / (2.6 * 2.6);
    let end = (amperes / 2.6).powi(2);
    let mut heat = 0.0;
    for k in 0..1000_u32 {
        let next = end + (heat - end) * f64::exp(-on / tau);
        if next >= 1.0 {
            return Some(f64::from(k) * period + tau * f64::ln((end - heat) / (end - 1.0)));
        }
        heat = next * f64::exp(-(period - on) / tau);
    }
    None
}

#[test]
fn pulses_of_current_add_up_in_a_fuse() {
    for (amperes, on, period) in
        [(10.0, 0.01, 0.1), (30.0, 0.001, 0.05), (20.0, 0.02, 1.0), (7.0, 0.01, 0.1)]
    {
        let mut bench = bench(&format!(
            "components
               s = foundation.electrical.sources.controlled_current;
               way = foundation.signal.sources.pulse_train(high = {{{amperes}, 'A'}}, t_width = {{{on}, 's'}}, t_period = {{{period}, 's'}});
               r = foundation.electrical.elements.resistor(R = {{1, 'MOhm'}});
               f = electronics.protection.fuse;
             end
             connections
               connect(way.y, s.iT); connect(s.n, f.p, r.p); connect(f.n, s.p, r.n, *);
             end"
        ));
        match melted_by_pulses(amperes, on, period) {
            Some(time) => {
                bench.to(time * (1.0 - 1e-5)).is("f.blown", 0.0, 0.0);
                bench.to(time * (1.0 + 1e-5)).is("f.blown", 1.0, 0.0);
            }
            None => {
                bench.to(5.0).is("f.blown", 0.0, 0.0);
            }
        }
    }
    assert!(melted_by_pulses(10.0, 0.01, 0.1).is_some_and(|time| time > 0.5));
    assert!(melted_by_pulses(7.0, 0.01, 0.1).is_none());
}

#[test]
fn a_fuse_ends_the_current_of_a_coil_and_stays_open() {
    let mut bench = bench(&format!(
        "components
           {}
           r = foundation.electrical.elements.resistor(R = {{1.15, 'Ohm'}});
           l = foundation.electrical.elements.inductor(l = {{1, 'mH'}}, i_L = {{value = {{20, 'A'}}, priority = priority.high}});
           f = electronics.protection.fuse;
         end
         connections
           connect(s.p, r.p); connect(r.n, l.p); connect(l.n, f.p); connect(f.n, s.n, *);
         end",
        supply(24.0)
    ));
    // 24 V drive 20 A through 1.2 Ohm. The arc of 60 V ends them in L/R log(1 + 20 A R/36 V).
    let ratio = (2.6_f64 / 20.0).powi(2);
    let melted = -4.0 / 6.76 * f64::ln(1.0 - ratio);
    let end = melted + 1e-3 / 1.15 * f64::ln(1.0 + 20.0 * 1.15 / 36.0);
    bench.to(melted - 1e-6).is("l.i", 20.0, 1e-5);
    bench.to(end - 1e-5);
    assert!(bench.value("l.i") > 0.3 && bench.value("f.wire") > 0.5);
    bench.to(end + 1e-5).is("l.i", 0.0, 1e-6);
    bench.to(5.0).is("l.i", 0.0, 1e-6).is("f.blown", 1.0, 0.0);
    bench.audit(&["s"]);
}

/// A part `d` and a current through it that rises to `peak` within 8 us and falls to
/// half within another 12 us, as a surge does.
fn surge(part: &str, peak: f64) -> String {
    format!(
        "components
           s = foundation.electrical.sources.controlled_current;
           way = foundation.signal.sources.time_table(t_table = {{[0, 8, 20, 60], 'us'}}, y_table = {{[0, {peak}, {}, 0], 'A'}});
           d = electronics.protection.{part};
         end
         connections
           connect(way.y, s.iT); connect(s.n, d.p); connect(s.p, d.n, *);
         end",
        peak / 2.0
    )
}

#[test]
fn a_varistor_holds_two_points_of_its_curve() {
    for (amperes, volts) in
        [(1e-3, 22.0 + 2e-5), (-1e-3, -22.0 - 2e-5), (10.0, 22.0 * 1e4_f64.powf(0.04) + 0.2)]
    {
        let mut bench = bench(&format!(
            "components
               s = foundation.electrical.sources.dc_current(i0 = {{{amperes}, 'A'}});
               d = electronics.protection.varistor(v_c.value = {{{volts}, 'V'}});
             end
             connections
               connect(s.n, d.p); connect(s.p, d.n, *);
             end"
        ));
        bench.to(1e-3).is("d.v", volts, 1e-7 * volts.abs());
        bench.audit(&["s"]);
    }
}

#[test]
fn a_varistor_counts_the_energy_of_a_surge() {
    let mut bench = quick(&surge("varistor", 200.0));
    // At the peak: v = V_1 (i/I_1)^(1/alpha) + R_s i.
    let wanted = 22.0 * 2e5_f64.powf(1.0 / 25.0) + 4.0;
    bench.to(8e-6);
    near(bench.value("d.v"), wanted, 1e-3);
    let report = bench.to(1e-4).audit(&["s"]);
    near(report.account("d").unwrap().dissipated, bench.value("d.W"), 1e-5);
    assert_eq!(text(bench.run.warnings()), "");
    let mut bench = quick(&surge("varistor(W_max = {10, 'mJ'})", 200.0));
    bench.to(1e-4);
    assert!(text(bench.run.warnings()).contains("more energy than W_max"));
}

#[test]
fn a_suppressor_clamps_as_its_data_sheet_says() {
    for (part, peak, volts) in [
        ("transient_suppressor", 30.0, 20.0),
        ("transient_suppressor", 15.0, 17.0),
        ("transient_suppressor", -10.0, -0.9),
        ("transient_suppressor(both_directions = true)", -30.0, -20.0),
    ] {
        let mut bench = quick(&surge(part, peak));
        // The capacitance takes a few milliamperes while the voltage changes.
        bench.to(8e-6);
        near(bench.value("d.v"), volts, 1e-3);
        let report = bench.to(1e-4).audit(&["s"]);
        near(report.account("d").unwrap().dissipated, bench.value("d.W"), 1e-5);
    }
    let mut bench = quick(&surge("transient_suppressor", 50.0));
    bench.to(1e-5);
    assert!(text(bench.run.warnings()).contains("more power than P_max"));
}
