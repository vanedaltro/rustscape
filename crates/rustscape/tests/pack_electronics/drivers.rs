//! Bridges with loads of resistance and inductance.

use crate::{bench, near, quick, supply};

/// A load of 4 Ohm and 1 mH at the bridge `d`, which gets the share `u`.
fn loaded(u: f64, driver: &str, more: &str) -> String {
    format!(
        "components
           {}
           share = foundation.signal.sources.constant(c = {u});
           on = foundation.signal.sources.step(before = 1, after = 0, t_step = {{5, 'ms'}});
           d = electronics.drivers.motor_bridge({driver});
           r = foundation.electrical.elements.resistor(R = {{4, 'Ohm'}});
           l = foundation.electrical.elements.inductor(l = {{1, 'mH'}});
         end
         connections
           connect(s.p, d.p); connect(s.n, d.n, *); connect(share.y, d.u);
           connect(d.a, r.p); connect(r.n, l.p); connect(l.n, d.b);
           {more}
         end",
        supply(12.0)
    )
}

#[test]
fn a_bridge_gives_its_share_in_both_directions() {
    for u in [-1.0, -0.3, 0.0, 0.5, 1.0, 1.7] {
        let mut bench = bench(&loaded(u, "", ""));
        let share = f64::clamp(u, -1.0, 1.0);
        let end = share * 12.0 / 4.2;
        bench.to(1e-4).is("r.i", end * (1.0 - f64::exp(-0.42)), 1e-7);
        bench.to(4e-3).is("r.i", end * (1.0 - f64::exp(-16.8)), 1e-7);
        bench.is("d.heat", 0.2 * end * end, 1e-6);
        if u != 0.0 {
            bench.audit(&["s"]);
        }
    }
}

#[test]
fn the_current_ends_through_the_diodes_when_the_bridge_is_switched_off() {
    let mut bench = bench(&loaded(0.5, "", "connect(on.y, d.enable);"));
    let before = bench.to(5e-3).value("r.i");
    near(before, 6.0 / 4.2, 1e-6);
    // Two diodes lead it back into the supply against 12 V + 2*0.7 V and 4.1 Ohm.
    let end = -13.4 / 4.1;
    let zero = 1e-3 / 4.1 * f64::ln((before - end) / -end);
    let half = end + (before - end) * f64::exp(-4.1 * zero / 2.0 / 1e-3);
    bench.to(5e-3 + zero / 2.0).is("r.i", half, 1e-5);
    bench.to(5e-3 + 1.02 * zero).is("r.i", 0.0, 1e-4);
    bench.to(7e-3).is("r.i", 0.0, 1e-9);
    bench.audit(&["s"]);
}

#[test]
fn pulses_have_the_right_mean_and_ripple() {
    let driver = "model = electronics.drivers.detail.pulses, f_pwm = {20, 'kHz'}";
    let mut bench = quick(&loaded(0.25, driver, ""));
    // The carrier is 0 at whole periods and the pulse lies around them, so the current
    // is lowest at 1 - 0.125 and highest at 0.125 of a period. Both follow from the
    // steady state of two exponentials.
    let decay = |share: f64| f64::exp(-share * 4200.0 / 20e3);
    let end = 12.0 / 4.2;
    let high = end * (1.0 - decay(0.25)) / (1.0 - decay(1.0));
    bench.to((100.0 + 0.125) / 20e3).is("r.i", high, 1e-5);
    bench.to((101.0 - 0.125) / 20e3).is("r.i", high * decay(0.75), 1e-5);
    bench.audit(&["s"]);
}

#[test]
fn six_steps_follow_from_the_sensors() {
    // Which windings are at the upper and lower side for the angles 60, 120, ... degrees.
    let table = [
        ([1.0, 0.0, 1.0], [1.0, -1.0, 0.0]),
        ([1.0, 0.0, 0.0], [1.0, 0.0, -1.0]),
        ([1.0, 1.0, 0.0], [0.0, 1.0, -1.0]),
        ([0.0, 1.0, 0.0], [-1.0, 1.0, 0.0]),
        ([0.0, 1.0, 1.0], [-1.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [0.0, -1.0, 1.0]),
        ([1.0, 1.0, 1.0], [0.0, 0.0, 0.0]),
        ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
    ];
    for (h, sides) in table {
        for u in [0.5, -0.5] {
            let mut bench = bench(&format!(
                "components
                   {}
                   share = foundation.signal.sources.constant(c = {u});
                   hall = foundation.signal.sources.constant(c = {h:?});
                   d = electronics.drivers.six_step_bridge;
                   r = foundation.electrical.elements.three_phase_star_load(R = {{5, 'Ohm'}});
                   far = foundation.electrical.elements.resistor(R = {{1, 'MOhm'}});
                 end
                 connections
                   connect(s.p, d.p); connect(s.n, d.n, *); connect(share.y, d.u); connect(hall.y, d.h);
                   connect(d.a, r.p); connect(r.n, far.p); connect(far.n, s.n);
                 end",
                supply(12.0)
            ));
            bench.to(1e-3);
            for (k, side) in sides.iter().enumerate() {
                // 6 V at 5 + 5 + 0.1 + 0.1 Ohm.
                bench.is(&format!("r.I({})", k + 1), side * f64::signum(u) * 6.0 / 10.2, 2e-5);
            }
        }
    }
}
