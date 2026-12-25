//! Networks at their nominal frequency against ordinary simulation.

use std::f64::consts::{PI, TAU};

use rustscape::session::{CompileOptions, Options};

use crate::bench::{Both, build, close, compiled, fourier, phasor, run};

const LOAD_STEP: &str = "components
    s = three_phase_voltage(amp = {325, 'V'}, frequency = {50, 'Hz'});
    line = line3(R = {0.1, 'Ohm'}, L = {1, 'mH'}, M = {0.2, 'mH'});
    base = three_phase_star_load(R = {10, 'Ohm'}, L = {20, 'mH'});
    more = three_phase_star_load(R = {5, 'Ohm'}, L = {0, 'H'});
    breaker = breaker3;
    signal = step(at = {0.1, 's'});
  end
  connections
    connect(s.n, *);
    connect(s.p, line.a);
    connect(line.b, base.p, breaker.a);
    connect(breaker.b, more.p);
    connect(signal.y, breaker.u);
  end";

/// Impedances as (resistance, reactance).
fn parallel(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let inverse = |(r, x): (f64, f64)| (r / (r * r + x * x), -x / (r * r + x * x));
    let (a, b) = (inverse(a), inverse(b));
    inverse((a.0 + b.0, a.1 + b.1))
}

#[test]
fn a_balanced_load_step_has_the_same_amplitudes_in_fewer_steps() {
    let model = build(LOAD_STEP, &[]);
    let options = Options { max_step: Some(0.3), ..Options::until(0.3) };
    let full = run(&compiled(&model, &CompileOptions::default()), &options);
    let slow = run(&compiled(&model, &phasor(50.0, &[])), &options);

    // The line and the loads by complex impedances. In balanced phases the
    // coupling makes the inductance smaller by M.
    let w = 100.0 * PI;
    let line = (0.1, w * 0.8e-3);
    let base = (10.0, w * 20e-3);
    let after = parallel(base, (5.0 + 1e-3, 0.0));
    let results = slow.results();
    let times = results.times().unwrap();
    for (end, load) in [(0.099, base), (0.3, after)] {
        let row = times.partition_point(|time| *time <= end) - 1;
        let size = |(r, x): (f64, f64)| f64::hypot(r, x);
        let total = (line.0 + load.0, line.1 + load.1);
        for (k, turn) in [(1, 0.0), (2, -TAU / 3.0), (3, TAU / 3.0)] {
            let name = format!("line.I({k})");
            let wanted = 325.0 / size(total);
            let found = results.amplitude(&name, Some("A")).unwrap()[row];
            close(found, wanted, 1e-4 * wanted);
            let lag = turn - f64::atan2(total.1, total.0);
            let phase = results.phase(&name).unwrap()[row];
            close((phase - lag).sin(), 0.0, 1e-4);
            close((phase - lag).cos(), 1.0, 1e-4);
            let (whole, _) = fourier(&full.results(), &name, 50.0, end);
            close(found, whole, 0.01 * whole);
        }
    }
    let (many, few) = (full.summary().work.steps, slow.summary().work.steps);
    assert!(few * 2 < many, "{few} steps instead of {many}");
    // Once the change has died down, a step is longer than a period.
    let longest = times.windows(2).map(|pair| pair[1] - pair[0]).fold(0.0, f64::max);
    assert!(longest > 0.02, "{longest} s");
}

#[test]
fn a_change_of_load_gives_the_same_waveforms() {
    let model = build(LOAD_STEP, &[]);
    let both = Both::new(&model, 50.0, &[], 0.15);
    // Also the offsets of the currents just after each change.
    both.same_waves(&["line.I(1)", "line.I(2)", "base.I(3)", "more.I(1)"], 0.0, 1e-4);
    both.same_waves(&["base.V(1)", "more.V(3)"], 0.0, 1e-4);
}

/// A source behind a line and a load, with a fault between them.
fn faulted(resistance: &str) -> String {
    format!(
        "components
           s = three_phase_voltage(amp = {{1000, 'V'}}, frequency = {{50, 'Hz'}});
           near = line3(R = {{0.5, 'Ohm'}}, L = {{5, 'mH'}}, M = {{1, 'mH'}});
           far = line3(R = {{0.5, 'Ohm'}}, L = {{5, 'mH'}});
           cable = shunt3(C = {{4, 'uF'}});
           load = three_phase_star_load(R = {{30, 'Ohm'}}, L = {{40, 'mH'}});
           fault = fault3(R = {{{resistance}, 'Ohm'}});
           signal = step(at = {{50, 'ms'}});
         end
         connections
           connect(s.n, load.n, *);
           connect(s.p, near.a);
           connect(near.b, far.a, cable.a, fault.a);
           connect(far.b, load.p);
           connect(signal.y, fault.u);
         end"
    )
}

#[test]
fn a_fault_of_all_phases_gives_the_same_currents() {
    let both = Both::new(&build(&faulted("[0.05, 0.05, 0.05]"), &[]), 50.0, &[], 0.12);
    both.same_waves(&["near.I(1)", "near.I(3)", "fault.I(2)", "load.I(1)"], 0.0, 1e-3);
    // Later the current is what the impedance allows.
    let size = both.phasor.results().amplitude("near.I(1)", None).unwrap();
    let (whole, _) = fourier(&both.full.results(), "near.I(1)", 50.0, 0.12);
    let wanted = 1000.0 / f64::hypot(0.5 + 0.05, 100.0 * PI * 4e-3);
    close(whole, wanted, 0.01 * wanted);
    close(*size.last().unwrap(), wanted, 0.01 * wanted);
}

#[test]
fn a_fault_of_one_phase_gives_the_same_currents_in_all() {
    let both = Both::new(&build(&faulted("[0.05, 1e6, 1e6]"), &[]), 50.0, &[], 0.12);
    both.same_waves(&["near.I(1)", "near.I(2)", "fault.I(1)", "load.i_n"], 0.0, 1e-3);
}

/// `R i + L di/dt = d + a sin(w t)` from rest.
fn offset_and_wave(time: f64) -> f64 {
    let (r, l, w): (f64, f64, f64) = (2.0, 0.01, 100.0 * PI);
    let lag = f64::atan2(w * l, r);
    let wave = |time: f64| 20.0 / f64::hypot(r, w * l) * (w * time - lag).sin();
    let decay = f64::exp(-r * time / l);
    5.0 * (1.0 - decay) + wave(time) - wave(0.0) * decay
}

#[test]
fn what_does_not_alternate_is_found_beside_the_amplitudes() {
    let model = build(
        "components
           a = dc_voltage(v0 = {10, 'V'});
           b = ac_voltage(amp = {20, 'V'}, frequency = {50, 'Hz'});
           r = resistor(R = {2, 'Ohm'});
           l = inductor(l = {10, 'mH'}, r = {0, 'Ohm'}, g = {0, '1/Ohm'});
         end
         connections
           connect(a.p, b.n);
           connect(b.p, r.p);
           connect(r.n, l.p);
           connect(l.n, a.n, *);
         end",
        &[],
    );
    let both = Both::new(&model, 50.0, &[], 0.05);
    let times = [0.001, 0.0123, 0.031, 0.0499];
    let found = both.phasor.results().waveform("r.i", &times, Some("mA")).unwrap();
    for (time, value) in times.into_iter().zip(found) {
        close(value, 1e3 * offset_and_wave(time), 1.0);
    }
    both.same_waves(&["l.v", "l.i"], 0.0, 1e-4);
    close(both.phasor.value("r.i.mean", None).unwrap(), 5.0, 1e-2);
}

#[test]
fn power_is_the_mean_of_the_product() {
    let model = build(
        "components
           s = ac_voltage(amp = {100, 'V'}, frequency = {60, 'Hz'}, shift = {30, 'deg'});
           m = wattmeter;
           r = resistor(R = {8, 'Ohm'});
           l = inductor(l = {15.9154943091895, 'mH'}, r = {0, 'Ohm'}, g = {0, '1/Ohm'});
         end
         connections
           connect(s.p, m.p);
           connect(m.n, r.p);
           connect(r.n, l.p);
           connect(l.n, s.n, m.c, *);
         end",
        &[],
    );
    let run = run(&compiled(&model, &phasor(60.0, &[])), &Options::until(0.2));
    // 8 ohm and 6 ohm make 10 ohm: 10 A, of which half the square is 50.
    close(run.value("m.p_mean", Some("W")).unwrap(), 400.0, 0.01);
    let results = run.results();
    let phase = *results.phase("m.i").unwrap().last().unwrap();
    close(phase, PI / 6.0 - f64::atan2(6.0, 8.0), 1e-4);
}
