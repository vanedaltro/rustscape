//! Sources and sensors in loops.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use rustscape::compiler::{Options, compile};
use rustscape::solver::{Method, Settings, Simulator};

use crate::bench::{Bench, balanced, close, settings};

#[test]
fn a_current_source_drives_current_out_of_n() {
    let bench = Bench::new(
        "components
           s = dc_current(i0 = {2, 'A'});
           r = resistor(R = {3, 'Ohm'});
         end
         connections
           connect(s.n, r.p);
           connect(s.p, r.n, *);
         end",
    );
    let [i, v] = bench.at(1.0, ["r.i", "r.v"]);
    close(i, 2.0, 1.0);
    close(v, 6.0, 1.0);
    close(balanced(&bench.audit().source("s"), 1.0).account("s").unwrap().supplied, 12.0, 12.0);
}

#[test]
fn sinusoidal_sources_start_at_their_phase() {
    let time = 0.0123;
    let wave = |amp: f64| amp * f64::sin(2.0 * std::f64::consts::PI * 60.0 * time + 0.5);
    for (source, ends, amp) in [
        ("ac_voltage(amp = {8, 'V'}", ("s.p", "s.n"), 8.0),
        ("ac_current(amp = {2, 'A'}", ("s.n", "s.p"), 8.0),
    ] {
        let bench = Bench::new(&format!(
            "components
               s = {source}, frequency = {{60, 'Hz'}}, shift = {{0.5, 'rad'}});
               r = resistor(R = {{4, 'Ohm'}});
             end
             connections
               connect({}, r.p);
               connect({}, r.n, *);
             end",
            ends.0, ends.1
        ));
        close(bench.at(time, ["r.v"])[0], wave(amp), amp);
        // The mean power of a whole period.
        let report = balanced(&bench.audit().source("s"), 1.0 / 60.0);
        close(report.account("r").unwrap().dissipated, amp * amp / 8.0 / 60.0, 1.0);
    }
}

fn pulses(source: &str, ends: (&str, &str)) -> Bench {
    Bench::new(&format!(
        "components
           s = {source}, t_delay = {{2, 'ms'}}, t_rise = {{1, 'ms'}},
             t_width = {{3, 'ms'}}, t_fall = {{2, 'ms'}}, t_period = {{10, 'ms'}});
           r = resistor(R = {{1, 'Ohm'}});
         end
         variables
           area = {{value = {{0, 'A*s'}}, priority = priority.high}};
         end
         connections
           connect({}, r.p);
           connect({}, r.n, *);
         end
         equations
           der(area) == r.i;
         end",
        ends.0, ends.1
    ))
}

#[test]
fn pulses_have_straight_edges_and_none_is_missed() {
    let voltage = ("pulse_voltage(v_low = {-1, 'V'}, v_high = {3, 'V'}", ("s.p", "s.n"));
    let current = ("pulse_current(i_low = {-1, 'A'}, i_high = {3, 'A'}", ("s.n", "s.p"));
    for (source, ends) in [voltage, current] {
        let bench = pulses(source, ends);
        for (time, level) in [
            (0.001, 0.0),
            (0.0025, 0.5),
            (0.004, 1.0),
            (0.0075, 0.25),
            (0.011, 0.0),
            (0.01225, 0.25),
            (0.0955, 1.0),
        ] {
            close(bench.at(time, ["r.v"])[0], -1.0 + 4.0 * level, 4.0);
        }
        // Each pulse has the area of 4.5 ms at full height. The run is long
        // enough that the solver would like to step over whole pulses.
        close(bench.at(2.0, ["area"])[0], -2.0 + 200.0 * 4.0 * 4.5e-3, 2.0);
        balanced(&bench.audit().source("s"), 0.05);
    }
}

#[test]
fn a_run_sees_short_pulses_after_a_long_delay() {
    let bench = Bench::new(
        "components
           s = pulse_current(t_delay = {0.9, 's'}, t_rise = {1, 'us'}, t_width = {9, 'us'},
             t_fall = {1, 'us'}, t_period = {1, 's'});
           c = capacitor(c = {1, 'uF'});
         end
         connections
           connect(s.n, c.p);
           connect(s.p, c.n, *);
         end",
    );
    close(bench.at(2.5, ["c.vc"])[0], 20.0, 20.0);
}

#[test]
fn signals_control_sources_and_sensors_report_them() {
    let bench = Bench::new(
        "components
           w = wave_V(mean = 1, amp = 2);
           s = controlled_voltage;
           amps = current;
           volts = voltage;
           r = resistor(R = {4, 'Ohm'});
         end
         outputs
           shown = {0, 'V'};
           counted = {0, 'mA'};
         end
         connections
           connect(w.y, s.vT);
           connect(s.p, amps.p);
           connect(amps.n, r.p, volts.p);
           connect(s.n, r.n, volts.n, *);
           connect(volts.V, shown);
           connect(amps.I, counted);
         end",
    );
    let wanted = 1.0 + 2.0 * f64::sin(2.0);
    let [v, i] = bench.at(2.0, ["shown", "amps.I"]);
    close(v, wanted, 1.0);
    close(i, wanted / 4.0, 1.0);
    balanced(&bench.audit().source("s").lossless("amps").lossless("volts"), 2.0);

    let bench = Bench::new(
        "components
           w = wave_A(mean = 1, amp = 2);
           s = controlled_current;
           r = resistor(R = {4, 'Ohm'});
         end
         connections
           connect(w.y, s.iT);
           connect(s.n, r.p);
           connect(s.p, r.n, *);
         end",
    );
    close(bench.at(2.0, ["r.v"])[0], 4.0 * wanted, 4.0);
    balanced(&bench.audit().source("s"), 2.0);
}

/// Every linear controlled source: 2 V at 1 Ohm control 3 times as much.
#[test]
fn controlled_sources_follow_the_other_side() {
    let cases = [
        ("voltage_controlled_voltage(K = 3)", "p2", 6.0, 0.0),
        ("voltage_controlled_current(K = {3, 'A/V'})", "n2", 6.0, 0.0),
        ("current_controlled_voltage(K = {3, 'V/A'})", "p2", 6.0, 2.0),
        ("current_controlled_current(K = 3)", "n2", 6.0, 2.0),
    ];
    for (source, out, wanted, control) in cases {
        let other = if out == "p2" { "n2" } else { "p2" };
        let bench = Bench::new(&format!(
            "components
               s = dc_voltage(v0 = {{2, 'V'}});
               a = resistor(R = {{1, 'Ohm'}});
               b = {source};
               r = resistor(R = {{1, 'Ohm'}});
             end
             connections
               connect(s.p, a.p);
               connect(a.n, b.p1);
               connect(b.{out}, r.p);
               connect(s.n, b.n1, b.{other}, r.n, *);
             end"
        ));
        let [v, i1] = bench.at(1.0, ["r.v", "b.i1"]);
        close(v, wanted, 1.0);
        close(i1, control, 1.0);
        balanced(&bench.audit().source("s").source("b"), 1.0);
    }
}

/// The filter of the library with steps of a fixed length, some of them longer
/// than a pulse and its period. The differences are those of the methods.
#[test]
fn a_filter_of_pulses_is_right_with_steps_of_any_length() {
    let bench = Bench::new(
        "components
           supply = pulse_voltage(v_high = {12, 'V'}, t_width = {24, 'us'}, t_period = {100, 'us'});
           coil = inductor(l = {1, 'mH'}, r = {0, 'Ohm'});
           store = capacitor(c = {100, 'uF'}, r = {0, 'Ohm'});
           load = resistor(R = {5, 'Ohm'});
         end
         connections
           connect(supply.p, coil.p);
           connect(coil.n, store.p, load.p);
           connect(supply.n, store.n, load.n, *);
         end",
    );
    let model = Arc::new(compile(&bench.model, &Options::default()).unwrap());
    let run = |settings: Settings| {
        let mut run = Simulator::new(Arc::clone(&model), settings).unwrap();
        let mut voltages = Vec::new();
        for k in 1..=40 {
            run.advance(1e-3 * f64::from(k)).unwrap();
            voltages.push(run.value("store.v").unwrap());
        }
        voltages
    };
    let exact = run(settings());
    for method in [Method::BackwardEuler, Method::Trapezoidal, Method::Bdf { max_order: 5 }] {
        for (step, allowed) in [(200e-6, 0.35), (50e-6, 0.25), (5e-6, 0.035)] {
            let found = run(Settings { method, fixed_step: Some(step), ..Settings::default() });
            let errors = exact.iter().zip(&found).map(|(a, b)| (a - b).abs());
            let worst = errors.fold(0.0, f64::max);
            assert!(worst < allowed, "{method:?} {step}: {worst}");
            assert!((found[39] - exact[39]).abs() < 0.02, "{method:?} {step}: {}", found[39]);
        }
    }
}
