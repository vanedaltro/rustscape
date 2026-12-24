//! Amplifiers, diodes and switches: parts with corners and their smooth forms.

use crate::bench::{Bench, balanced, close};

const INVERTER: &str = "components
       s = ac_voltage(amp = {0.1, 'V'}, frequency = {50, 'Hz'}, shift = {90, 'deg'});
       a = resistor(R = {1, 'kOhm'});
       b = resistor(R = {20, 'kOhm'});
       load = resistor(R = {1, 'kOhm'});
       amp = op_amp;
     end
     connections
       connect(s.p, a.p);
       connect(a.n, b.p, amp.n);
       connect(b.n, load.p, amp.out);
       connect(s.n, load.n, amp.p, *);
     end";

#[test]
fn an_ideal_amplifier_inverts() {
    let bench = Bench::new(INVERTER);
    let time: f64 = 0.013;
    let wanted = -2.0 * f64::cos(100.0 * std::f64::consts::PI * time);
    close(bench.at(time, ["load.v"])[0], wanted, 2.0);
    // The amplifier brings in what the loads take.
    let report = balanced(&bench.audit().source("s").source("amp"), 0.02);
    assert!(report.account("amp").unwrap().supplied > 0.0);
}

/// An amplifier whose output leads back to its inverting input.
fn follower(kind: &str) -> Bench {
    Bench::new(&format!(
        "components
           s = dc_voltage(v0 = {{1, 'V'}});
           amp = {kind}(gain = 1000, R_in = {{10, 'kOhm'}}, R_out = {{1, 'kOhm'}});
         end
         connections
           connect(s.p, amp.p);
           connect(amp.out, amp.n);
           connect(s.n, *);
         end"
    ))
}

#[test]
fn an_amplifier_with_a_pole_follows_with_a_lag() {
    for kind in ["band_limited_op_amp", "smooth_band_limited_op_amp"] {
        let bench = follower(kind);
        // The input resistance and that of the output share the difference.
        let loop_gain = 1000.0 / 1.1;
        let rate = (loop_gain + 1.0) * 20.0 * std::f64::consts::PI;
        let time = 2e-5;
        let wanted = loop_gain / (loop_gain + 1.0) * (1.0 - f64::exp(-rate * time));
        close(bench.at(time, ["amp.x"])[0], wanted, 1.0);
        balanced(&bench.audit().source("s").source("amp").stores("amp", &[], |_| 0.0), 1e-3);
    }
}

/// An amplifier without feedback at an input of 1 mV that rises or falls.
fn open_loop(kind: &str, source: &str) -> Bench {
    Bench::new(&format!(
        "components
           s = {source};
           amp = {kind}(v_min = {{-10, 'V'}}, v_max = {{15, 'V'}}, bandwidth = {{100, 'Hz'}});
           load = resistor(R = {{100, 'Ohm'}});
         end
         connections
           connect(s.p, amp.p);
           connect(amp.out, load.p);
           connect(s.n, amp.n, load.n, *);
         end"
    ))
}

/// Zero volts can be outside the limits, as with a single supply.
#[test]
fn an_amplifier_starts_within_its_limits() {
    let bench = |low: &str, high: &str| {
        Bench::new(&format!(
            "components
               s = dc_voltage(v0 = {{1, 'V'}});
               amp = band_limited_op_amp(v_min = {{{low}, 'V'}}, v_max = {{{high}, 'V'}});
             end
             connections
               connect(s.p, amp.{input});
               connect(s.n, amp.{other}, *);
             end",
            input = if low == "2" { "n" } else { "p" },
            other = if low == "2" { "p" } else { "n" },
        ))
    };
    close(bench("2", "5").at(0.1, ["amp.x"])[0], 2.0, 1.0);
    close(bench("-5", "-2").at(0.1, ["amp.x"])[0], -2.0, 1.0);
}

#[test]
fn an_amplifier_stops_at_its_limits_and_leaves_them() {
    let steady = open_loop("band_limited_op_amp", "dc_voltage(v0 = {1, 'mV'})");
    // Towards 100 V, the limit of 15 V is reached after this time.
    let lag = 1.0 / (200.0 * std::f64::consts::PI);
    let hit = -lag * f64::ln(1.0 - 0.15);
    let before = 100.0 * (1.0 - f64::exp(-0.9 * hit / lag));
    let [x, out] = steady.at(0.9 * hit, ["amp.x", "load.v"]);
    close(x, before, 15.0);
    close(out, before / 2.0, 15.0);
    let [x, mode] = steady.at(1.1 * hit, ["amp.x", "amp.output"]);
    close(x, 15.0, 15.0);
    close(mode, 1.0, 1.0);

    let source = "ac_voltage(amp = {1, 'mV'}, frequency = {10, 'Hz'})";
    for (kind, slack) in [("band_limited_op_amp", 1e-5), ("smooth_band_limited_op_amp", 0.1)] {
        let bench = open_loop(kind, source);
        assert!((bench.at(0.025, ["amp.x"])[0] - 15.0).abs() < slack);
        // 5 ms after the input has changed its sign, the output is at the other
        // limit: it did not have to come back from 100 V.
        assert!((bench.at(0.06, ["amp.x"])[0] + 10.0).abs() < slack);
        balanced(&bench.audit().source("s").source("amp").stores("amp", &[], |_| 0.0), 0.1);
    }
}

fn rectifier(kind: &str, voltage: f64) -> Bench {
    Bench::new(&format!(
        "components
           s = dc_voltage(v0 = {{{voltage}, 'V'}});
           d = {kind};
           r = resistor(R = {{10, 'Ohm'}});
         end
         connections
           connect(s.p, d.p);
           connect(d.n, r.p);
           connect(s.n, r.n, *);
         end"
    ))
}

#[test]
fn a_diode_conducts_in_one_direction() {
    let kind = "diode(Vf = {0.6, 'V'}, R_on = {0.5, 'Ohm'}, G_off = {1e-3, '1/Ohm'})";
    // Beyond the forward voltage, the current starts at 0.6 mA.
    let forward = rectifier(kind, 5.0).at(1.0, ["r.i"])[0];
    close(forward, (5.0 - 0.6 + 0.5 * 0.6e-3) / 10.5, 1.0);
    let reverse = rectifier(kind, -5.0).at(1.0, ["r.i"])[0];
    close(reverse, -5.0 / 1010.0, 1.0);

    let bench = Bench::new(
        "components
           s = ac_voltage(amp = {5, 'V'}, frequency = {50, 'Hz'});
           d = diode;
           r = resistor(R = {10, 'Ohm'});
         end
         connections
           connect(s.p, d.p);
           connect(d.n, r.p);
           connect(s.n, r.n, *);
         end",
    );
    close(bench.at(0.005, ["r.i"])[0], (4.4 + 0.3 * 0.6e-8) / 10.3, 1.0);
    close(bench.at(0.015, ["r.i"])[0], -5.0 / (1e8 + 10.0), 1.0);
    // The mean of the current, from the angle at which the diode begins.
    let angle = f64::asin(0.6 / 5.0);
    let area = 2.0 * 5.0 * angle.cos() - 0.6 * (std::f64::consts::PI - 2.0 * angle);
    let report = balanced(&bench.audit().source("s"), 0.02);
    let loss = |a: f64| {
        // The integral of ((5 sin - 0.6)/10.3)^2 over the conducting angle.
        let width = std::f64::consts::PI - 2.0 * a;
        let squares = 12.5 * (width + (2.0 * a).sin());
        (squares - 6.0 * 2.0 * a.cos() + 0.36 * width) / (10.3 * 10.3)
    };
    let period = 0.02 / (2.0 * std::f64::consts::PI);
    close(report.account("r").unwrap().dissipated, 10.0 * loss(angle) * period, 0.01);
    let forward = 0.6 * area / 10.3 + 0.3 * loss(angle);
    close(report.account("d").unwrap().dissipated, forward * period, 0.01);
}

#[test]
fn an_exponential_diode_has_the_voltage_of_a_junction() {
    let bench = |current: &str| {
        Bench::new(&format!(
            "components
               s = dc_current(i0 = {{{current}, 'A'}});
               d = exponential_diode(I_s = {{1e-12, 'A'}}, n_e = 1.5, R_s = {{0.2, 'Ohm'}});
             end
             connections
               connect(s.n, d.p);
               connect(s.p, d.n, *);
             end"
        ))
    };
    let thermal = 1.380_649e-23 * 300.15 / 1.602_176_634e-19;
    for current in [1e-3, 0.1, 2.0] {
        let wanted = 1.5 * thermal * f64::ln(1.0 + current / 1e-12) + 0.2 * current;
        let case = bench(&current.to_string());
        close(case.at(1.0, ["d.v"])[0], wanted, 1.0);
        balanced(&case.audit().source("s"), 1.0);
    }
    // Far beyond any real current, the numbers stay finite.
    assert!(rectifier("exponential_diode(R_s = {0, 'Ohm'})", 1e6).at(1.0, ["r.i"])[0] > 9.9e4);
    // Blocking: the saturation current, and the conductance of the junction.
    let blocked = rectifier("exponential_diode(I_s = {1e-6, 'A'})", -5.0);
    close(blocked.at(1.0, ["r.i"])[0], -1e-6, 1e-4);
}

fn switched(kind: &str) -> Bench {
    Bench::new(&format!(
        "components
           s = dc_voltage(v0 = {{10, 'V'}});
           w = wave_V(w = {{2*pi, 'rad/s'}});
           k = {kind};
           r = resistor(R = {{0.99, 'Ohm'}});
         end
         variables
           charge = {{value = {{0, 'C'}}, priority = priority.high}};
         end
         connections
           connect(s.p, k.p);
           connect(k.n, r.p);
           connect(s.n, r.n, *);
           connect(w.y, k.vT);
         end
         equations
           der(charge) == r.i;
         end"
    ))
}

#[test]
fn a_switch_follows_its_signal() {
    let bench = switched("controlled_switch(R_closed = {0.01, 'Ohm'}, G_open = {1e-6, '1/Ohm'})");
    close(bench.at(0.25, ["r.i"])[0], 10.0, 10.0);
    let open = 10.0 / (1e6 + 0.99);
    close(bench.at(0.75, ["r.i"])[0], open, 1.0);
    // The sine is above one half for a third of the time.
    close(bench.at(1.0, ["charge"])[0], 10.0 / 3.0 + open * 2.0 / 3.0, 10.0);
    balanced(&bench.audit().source("s"), 1.0);
}

#[test]
fn a_smooth_switch_agrees_away_from_the_threshold() {
    let bench = switched(
        "smooth_controlled_switch(R_closed = {0.01, 'Ohm'}, G_open = {1e-4, '1/Ohm'}, width = {0.1, 'V'})",
    );
    close(bench.at(0.25, ["r.i"])[0], 10.0, 10.0);
    close(bench.at(0.75, ["r.i"])[0], 10.0 / (1e4 + 0.99), 1.0);
    // At the threshold the resistance is the geometric mean.
    close(bench.at(1.0 / 12.0, ["r.i"])[0], 10.0 / (10.0 + 0.99), 1.0);
    let charge = bench.at(1.0, ["charge"])[0];
    assert!((charge - 10.0 / 3.0).abs() < 0.1, "{charge}");
    balanced(&bench.audit().source("s"), 1.0);
}
