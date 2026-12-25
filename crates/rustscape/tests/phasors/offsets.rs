//! Offsets that decay, whose square must count in full.

use std::f64::consts::PI;

use rustscape::session::{CompileOptions, Options, Simulation};

use crate::bench::{build, close, compiled, narrow, phasor, run};

const W: f64 = 100.0 * PI;

/// A resistor that adds up its heat, and has a temperature.
const HEATER: &str = "component heater < foundation.electrical.branch
    parameters
      R = {2, 'Ohm'};
    end
    variables
      P = {0, 'W'};
      E = {value = {0, 'J'}, priority = priority.high};
    end
    equations
      v == R*i;
      P == v*i;
      der(E) == P;
    end
  end";

/// A source of 100 V that is connected to 2 ohm and 10 mH at the start.
fn coil(shift: f64) -> String {
    format!(
        "components
           s = ac_voltage(amp = {{100, 'V'}}, frequency = {{50, 'Hz'}}, shift = {{{shift}, 'rad'}});
           r = heater;
           l = inductor(l = {{10, 'mH'}}, r = {{0, 'Ohm'}}, g = {{0, '1/Ohm'}});
         end
         connections
           connect(s.p, r.p);
           connect(r.n, l.p);
           connect(l.n, s.n, *);
         end"
    )
}

/// `2 i + 0.01 di/dt = 100 sin(w t + shift)` from rest.
fn current(shift: f64, time: f64) -> f64 {
    let (r, x) = (2.0, W * 0.01);
    let wave = |time: f64| 100.0 / f64::hypot(r, x) * (W * time + shift - x.atan2(r)).sin();
    wave(time) - wave(0.0) * f64::exp(-200.0 * time)
}

/// The integral of a function from zero, by Simpson's rule.
fn integral(end: f64, function: impl Fn(f64) -> f64) -> f64 {
    let count = 20_000_u32;
    let step = end / f64::from(count);
    let sum: f64 = (0..=count)
        .map(|k| {
            let weight = match k {
                0 => 1.0,
                k if k == count => 1.0,
                k if k % 2 == 1 => 4.0,
                _ => 2.0,
            };
            weight * function(f64::from(k) * step)
        })
        .sum();
    sum * step / 3.0
}

/// A run with amplitudes from text.
fn slow(text: &str, more: &[(&str, &str)], options: &Options) -> Simulation {
    run(&compiled(&build(text, more), &phasor(50.0, &[])), options)
}

#[test]
fn heat_after_switching_on_has_all_of_the_offset() {
    let lag = f64::atan2(W * 0.01, 2.0);
    // The offset is as large as the wave, half of that, and nothing.
    for shift in [lag - PI / 2.0, lag + PI / 6.0, lag] {
        let run = slow(&coil(shift), &[("heater", HEATER)], &narrow(0.1));
        let wanted = integral(0.1, |time| 2.0 * current(shift, time).powi(2));
        let found = run.value("r.E", Some("J")).unwrap();
        // What pulsates leaves at most a quarter of the power divided by w.
        let power = 2.0 * 1e4 / (4.0 + (W * 0.01).powi(2));
        close(found, wanted, power / (4.0 * W));
    }
}

/// Coils and resistors behind a source that a signal shorts.
const FAULT: &str = "components
    s = ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'}, shift = {SHIFT, 'rad'});
    r = resistor(R = {0.5, 'Ohm'});
    l = inductor(l = {10, 'mH'}, r = {0, 'Ohm'}, g = {0, '1/Ohm'});
    z = resistor(R = {20, 'Ohm'});
    k = step(at = {50, 'ms'});
    x = fault;
    PARTS
  end
  connections
    connect(s.p, r.p);
    connect(r.n, l.p);
    connect(l.n, z.p, x.p);
    connect(z.n, x.n, s.n, *);
    connect(k.y, x.u);
    LINKS
  end";

const SWITCH: &str = "component fault < foundation.electrical.branch
    inputs
      u = {0, 'V'};
    end
    equations
      if u > {0.5, 'V'}
        v == {10, 'mOhm'}*i;
      else
        i == {1e-6, '1/Ohm'}*v;
      end
    end
  end";

fn fault(shift: f64, parts: &str, links: &str) -> String {
    FAULT.replace("SHIFT", &shift.to_string()).replace("PARTS", parts).replace("LINKS", links)
}

/// The same with and without amplitudes.
fn both(text: &str, more: &[(&str, &str)], options: &Options) -> [Simulation; 2] {
    let model = build(text, more);
    let full = run(&compiled(&model, &CompileOptions::default()), options);
    [full, run(&compiled(&model, &phasor(50.0, &[])), options)]
}

/// The most that a pulsation can leave of an energy, with this mean power.
fn ripple(power: f64) -> f64 {
    power / (2.0 * W)
}

#[test]
fn energy_accounts_have_all_of_the_offset() {
    // Two moments of the fault, with the largest offset and with a small one.
    // The offset has 4.7 J in `r` and 0.09 J in the fault, of which half was
    // missing.
    let options = Options { energy: true, ..narrow(0.15) };
    for shift in [0.0, 1.5] {
        let runs = both(&fault(shift, "", ""), &[("fault", SWITCH)], &options);
        let [full, slow] = runs.each_ref().map(|run| run.energy().unwrap());
        // The largest amplitude is that of the current in the fault.
        let square = 1e4 / (0.51_f64.powi(2) + (W * 0.01).powi(2));
        for (name, power) in [("r", 0.25 * square), ("z", 250.0), ("x", 0.005 * square)] {
            let (a, b) = (full.account(name).unwrap(), slow.account(name).unwrap());
            close(b.absorbed, a.absorbed, ripple(power));
            close(b.dissipated, b.absorbed, 1e-9);
        }
        // A coil keeps what it took. L i^2/2 oscillates around L I^2/4.
        let coil = slow.account("l").unwrap();
        close(coil.absorbed, 0.0025 * square, 0.02 * 0.0025 * square);
        close(coil.stored, coil.absorbed, 1e-6);
        assert!(slow.imbalance().abs() < 1e-9, "{slow}");
    }
}

#[test]
fn a_capacitor_gives_back_all_that_it_held() {
    // Beside a source that alternates, it discharges from 50 V into 100 ohm.
    let text = "components
           s = ac_voltage(amp = {1e-3, 'V'}, frequency = {50, 'Hz'});
           r = resistor(R = {100, 'Ohm'});
           c = own;
         end
         connections
           connect(s.p, r.p);
           connect(r.n, c.p);
           connect(c.n, s.n, *);
         end";
    let own = "component own < foundation.electrical.branch
           variables
             u = {value = {50, 'V'}, priority = priority.high};
           end
           equations
             v == u;
             i == {CAPACITY, 'uF'}*der(u);
           end
         end";
    // Slower and faster than a period.
    for capacity in [500.0, 5.0] {
        let own = own.replace("CAPACITY", &capacity.to_string());
        let options = Options { energy: true, ..narrow(0.5) };
        let run = slow(text, &[("own", &own)], &options);
        let report = run.energy().unwrap();
        let held = capacity * 1e-6 * 50.0 * 50.0 / 2.0;
        close(report.account("r").unwrap().dissipated, held, 2e-4 * held);
        close(report.account("c").unwrap().stored, -held, 2e-4 * held);
    }
}

/// A winding of 200 turns around 4e6 A/Wb is a coil of 10 mH. Its poles carry a flux and a
/// force that alternate, so the rate of the flux is mostly that of its amplitude turning.
#[test]
fn a_field_holds_the_mean_energy_of_its_inductance() {
    let text = "components
           s = ac_voltage(amp = {10, 'V'}, frequency = {50, 'Hz'});
           r = resistor(R = {1, 'Ohm'});
           w = foundation.magnetic.elements.electromagnetic_converter(n_turns = 200);
           e = foundation.magnetic.elements.fundamental_reluctance(R = {4e6, 'A/Wb'});
           g = foundation.magnetic.elements.reference;
         end
         connections
           connect(s.p, r.p);
           connect(r.n, w.p);
           connect(s.n, w.n, *);
           connect(w.N, e.N);
           connect(w.S, e.S, g.N);
         end";
    let options = Options { energy: true, ..narrow(0.15) };
    let square = 100.0 / (1.0 + (W * 0.01).powi(2));
    let held = 0.01 * square / 4.0;
    let runs = both(text, &[], &options);
    let [full, slow] = runs.each_ref().map(|run| run.energy().unwrap());
    let field = slow.account("e").unwrap();
    close(field.absorbed, held, 0.01 * held);
    close(field.stored, field.absorbed, 1e-6);
    // The winding hands on all of it.
    close(slow.account("w").unwrap().absorbed, 0.0, 1e-6);
    assert!(slow.left_out.is_empty() && slow.imbalance().abs() < 1e-9, "{slow}");
    let lost = [slow, full].map(|report| report.account("r").unwrap().dissipated);
    close(lost[0], lost[1], ripple(square / 2.0));
}

#[test]
fn heat_passes_through_the_parts_of_the_library() {
    // The resistance grows with the temperature, and the heat goes on.
    let part = "component warm < foundation.electrical.branch
           nodes
             h = foundation.thermal.thermal;
           end
           variables
             Q = {0, 'W'};
           end
           branches
             Q : h.Q -> *;
           end
           equations
             v == i*{0.5, 'Ohm'}*(1 + (h.T - {300, 'K'})*{0.004, '1/K'});
             v*i + Q == {0, 'W'};
           end
         end";
    let text = fault(
        0.0,
        "w = warm;
         m = foundation.thermal.elements.mass(mass = {1, 'g'}, sp_heat = {400, 'J/(kg*K)'});
         a = foundation.thermal.elements.convection(area = {0.01, 'm^2'});
         o = foundation.thermal.elements.mass(mass = {1, 'kg'});",
        "connect(w.h, m.M, a.A); connect(a.B, o.M);",
    );
    let text = text.replace("connect(l.n, z.p", "connect(l.n, w.p); connect(w.n, z.p");
    let runs = both(&text, &[("fault", SWITCH), ("warm", part)], &narrow(0.15));
    let [full, slow] = runs.map(|run| run.value("m.T", Some("K")).unwrap() - 300.0);
    // The offset heats by some 3.6 K, of which half was missing.
    assert!(full > 40.0, "{full} K");
    close(slow, full, ripple(250.0) / 0.4 + 0.01 * full / 40.0);
}

/// Effective values and powers after a fault.
const METER: &str = "component meter < foundation.electrical.branch
    outputs
      y = {0, 'A'};
    end
    variables
      P = {0, 'W'};
      M = {0, 'W'};
      E = {value = {0, 'J'}, priority = priority.high};
    end
    equations
      v == {1, 'mOhm'}*i;
      y == i;
      P == {1, 'Ohm'}*i^2;
      der(E) == P - E*{10, '1/s'};
      M == BODY;
    end
  end";

/// The fault with a meter in the place of the first resistor.
fn metered(shift: f64, body: &str) -> (String, String) {
    let text = fault(shift, "e = foundation.signal.periodic_operators.RMS;", "connect(m.y, e.I);");
    let text = text
        .replace("k = step", "m = meter;\n k = step")
        .replace("connect(l.n, z.p, x.p);", "connect(l.n, m.p); connect(m.n, z.p, x.p);");
    (text, METER.replace("BODY", body))
}

#[test]
fn an_effective_value_has_all_of_the_offset() {
    let options = Options { interval: Some(1e-3), ..narrow(0.15) };
    let (text, meter) = metered(0.0, "P");
    let parts = [("fault", SWITCH), ("meter", &*meter)];
    let [full, slow] = both(&text, &parts, &options).map(|run| run.results());
    let (a, b) = (full.column("e.O").unwrap(), slow.column("e.O").unwrap());
    let peak = |list: &[f64]| list.iter().fold(0.0, |most: f64, own| most.max(*own));
    // The wave alone has 22.2 A, and with half of the offset it would be 26.5 A.
    assert!(peak(a) > 29.0 && peak(b) > 29.0, "{} A and {} A", peak(a), peak(b));
    // While an amplitude changes within the window, something of the pulsation
    // is left in the ordinary run. It has no mean, but the sum begins and ends
    // within an oscillation. Half of the offset would be 6 % of the sum.
    let squares = |list: &[f64]| list[70..].iter().map(|own| own * own).sum::<f64>();
    close(squares(b), squares(a), 0.015 * squares(a));
}

#[test]
fn a_function_that_is_not_linear_keeps_the_mean_and_warns() {
    let meter = metered(0.0, "sqrt(P*{1, 'W'} + {1e-6, 'W^2'})");
    let run = slow(&meter.0, &[("fault", SWITCH), ("meter", &meter.1)], &narrow(0.15));
    let warned =
        |run: &Simulation, what: &str| run.warnings().iter().any(|own| own.message.contains(what));
    assert!(warned(&run, "an offset that decays") && warned(&run, "pulsates"));
    assert!(format!("{:?}", run.warnings()).contains("in `m`"));
    let results = run.results();
    let size = results.amplitude("m.i", None).unwrap();
    for (power, size) in results.column("m.P").unwrap().iter().zip(size) {
        close(*power, size * size / 2.0, 1e-6 * size * size + 1e-9);
    }
    // At rest there is no offset to warn about, only the pulsation.
    let text = meter.0.replace("at = {50, 'ms'}", "at = {9, 's'}");
    let model = build(&text, &[("fault", SWITCH), ("meter", &meter.1)]);
    let run = compiled(&model, &phasor(50.0, &[])).simulate(&Options::until(1.0)).unwrap();
    let mut run = run.operating_point().unwrap().simulation;
    run.run().unwrap();
    assert!(!warned(&run, "an offset that decays") && warned(&run, "pulsates"));
}

#[test]
fn a_network_at_rest_gives_no_warning_and_long_steps() {
    let options = Options::until(100.0);
    let model = compiled(&build(&coil(0.3), &[("heater", HEATER)]), &phasor(50.0, &[]));
    let mut run = model.simulate(&options).unwrap();
    run.run().unwrap();
    assert!(run.warnings().is_empty(), "{:?}", run.warnings());
    let steps = run.summary().work.steps;
    assert!(steps < 1500, "{steps} steps for 5000 periods");
}

#[test]
fn a_chart_counts_the_offset_in_its_mode() {
    // The heat of the contact is an equation of the mode.
    let part = "component fault < foundation.electrical.branch
           inputs
             u = {0, 'V'};
           end
           variables
             P = {0, 'W'};
             E = {value = {0, 'J'}, priority = priority.high};
           end
           equations
             der(E) == P;
           end
           modecharts
             main = modechart
               modes
                 mode open
                   equations
                     i == {1e-6, '1/Ohm'}*v;
                     P == {0, 'W'};
                   end
                 end
                 mode closed
                   equations
                     v == {0.01, 'Ohm'}*i;
                     P == {0.01, 'Ohm'}*i^2;
                   end
                 end
               end
               transitions
                 open -> closed : u > {0.5, 'V'};
               end
             end
           end
         end";
    let runs = both(&fault(0.0, "", ""), &[("fault", part)], &narrow(0.15));
    let [full, slow] = runs.map(|run| run.value("x.E", Some("J")).unwrap());
    // The mean power is 4.9 W and the offset has 0.09 J.
    assert!(full > 0.5, "{full} J");
    close(slow, full, ripple(4.94));
}

#[test]
fn a_linear_model_has_the_slope_of_the_mean_power() {
    // The amplitude of the source is an input.
    let text = "inputs
           u = {100, 'V'};
         end
         outputs
           P = {0, 'W'};
         end
         variables
           i = {value = {0, 'A'}, priority = priority.high};
         end
         equations
           u*sin({100*pi, 'rad/s'}*time) == {10, 'mH'}*der(i) + {2, 'Ohm'}*i;
           P == {2, 'Ohm'}*i^2;
         end";
    let mut run = slow(text, &[], &Options::until(1.0));
    // At another moment the pulsation has another phase, but there is none.
    for time in [0.0, 0.003, 0.0081] {
        run.advance_by(time).unwrap();
        let point = run.operating_point().unwrap().simulation;
        let linear = point.linearise(&["u"], &["P"]).unwrap();
        // The mean of R i^2 is R u^2/(2 |Z|^2).
        let slope = 2.0 * 100.0 / (4.0 + (W * 0.01).powi(2));
        let found = linear.frequency_response("P", "u", &[0.01]).unwrap();
        close(found.real[0], slope, 1e-3 * slope);
        close(found.imaginary[0], 0.0, 1e-3 * slope);
        assert!(linear.poles().unwrap().iter().all(|pole| pole.0 < 0.0));
    }
}

#[test]
fn energy_accounts_go_on_after_a_step_back() {
    let options = Options { energy: true, ..narrow(0.1) };
    let model = compiled(&build(&coil(0.3), &[("heater", HEATER)]), &phasor(50.0, &[]));
    let mut run = model.simulate(&options).unwrap();
    run.advance_to(0.0043).unwrap();
    let back = run.snapshot();
    run.run().unwrap();
    let first = run.energy().unwrap().total().supplied;
    run.restore(&back).unwrap();
    run.run().unwrap();
    let again = run.energy().unwrap().total().supplied;
    close(again, first, 1e-12 * first.abs());
}

/// A coil at a source with a direct part, for its average and effective value.
fn direct(volts: f64) -> String {
    format!(
        "components
           s = ac_voltage(amp = {{100, 'V'}}, frequency = {{50, 'Hz'}}, shift = {{-0.5, 'rad'}});
           d = dc_voltage(v0 = {{{volts}, 'V'}});
           r = resistor(R = {{0.5, 'Ohm'}});
           l = inductor(l = {{10, 'mH'}}, r = {{0, 'Ohm'}}, g = {{0, '1/Ohm'}});
           m = foundation.electrical.sensors.current;
           a = foundation.signal.periodic_operators.average(f0 = {{50, 'Hz'}});
           e = foundation.signal.periodic_operators.RMS(f0 = {{50, 'Hz'}});
         end
         variables
           A = {{value = {{0, 'A*s'}}, priority = priority.high}};
           B = {{value = {{0, 'A^2*s'}}, priority = priority.high}};
         end
         equations
           der(A) == a.O;
           der(B) == e.O^2;
         end
         connections
           connect(s.p, r.p);
           connect(r.n, l.p);
           connect(l.n, m.p);
           connect(m.n, d.p);
           connect(d.n, s.n, *);
           connect(m.I, a.I, e.I);
         end"
    )
}

#[test]
fn an_offset_beside_a_direct_part_counts_in_full() {
    const END: f64 = 0.4;
    // `0.5 i + 0.01 di/dt = 100 sin(w t - 0.5) + volts` from rest.
    let (peak, lag) = (100.0 / f64::hypot(0.5, W * 0.01), (W * 0.01).atan2(0.5) + 0.5);
    // Of an average over a period, the last one counts only in part.
    let kept = |time: f64| ((END - time) / 0.02).min(1.0);
    for volts in [0.0, 30.0, -30.0] {
        let flow = 2.0 * volts;
        let current = |time: f64| {
            let wave = |time: f64| peak * (W * time - lag).sin();
            flow + wave(time) - (flow + wave(0.0)) * f64::exp(-50.0 * time)
        };
        let run = slow(&direct(-volts), &[], &Options { energy: true, ..narrow(END) });
        assert!(run.warnings().is_empty(), "{:?}", run.warnings());
        let average = integral(END, |time| kept(time) * current(time));
        close(run.value("A", None).unwrap(), average, 1e-5);
        let square = integral(END, |time| kept(time) * current(time).powi(2));
        close(run.value("B", None).unwrap(), square, 1e-5 * square);
        // The account leaves out what oscillates around zero at the end.
        let (sine, cosine) = (W * END - lag).sin_cos();
        let swing = -2.0 * flow * peak * cosine / W - peak * peak * sine * cosine / (2.0 * W);
        let heat = 0.5 * (integral(END, |time| current(time).powi(2)) - swing);
        let report = run.energy().unwrap();
        close(report.account("r").unwrap().dissipated, heat, 1e-5 * heat);
        assert!(report.imbalance().abs() < 1e-6 * heat, "{report}");
    }
}

#[test]
fn a_coil_with_a_direct_current_stores_and_loses_apart() {
    // One part stores and dissipates, and a signal shorts the load beside it.
    let text = fault(0.4, "d = dc_voltage(v0 = {40, 'V'});", "connect(d.n, s.n);")
        .replace("r = {0, 'Ohm'}", "r = {0.3, 'Ohm'}")
        .replace("connect(z.n, x.n, s.n, *)", "connect(z.n, x.n, d.p); connect(d.n, *)");
    let options = Options { energy: true, ..narrow(0.35) };
    let runs = both(&text, &[("fault", SWITCH)], &options);
    let [full, slow] = runs.each_ref().map(|run| run.energy().unwrap());
    // At most 32 A and 50 A oscillate, and only with bounds.
    for (name, ohms) in [("r", 0.5), ("l", 0.3)] {
        let (a, b) = (full.account(name).unwrap(), slow.account(name).unwrap());
        assert!(a.resolved && b.resolved, "{name}");
        let bound = ohms * (2.0 * 50.0 * 32.0 / W + 32.0 * 32.0 / (4.0 * W));
        close(b.dissipated, a.dissipated, 1.1 * bound);
        assert!(b.gained < 0.1 * bound, "{} J of {bound} J", b.gained);
    }
    // L (I^2 + i^2/2)/2 with the mean values at rest.
    let (volts, ohms) = (40.0_f64, 0.81_f64);
    let square = 1e4 / (ohms.powi(2) + (W * 0.01).powi(2));
    let held = 0.005 * ((volts / ohms).powi(2) + square / 2.0);
    close(slow.account("l").unwrap().stored, held, 1e-3 * held);
}

#[test]
fn a_condition_on_an_average_keeps_the_plain_one_and_warns() {
    // The square root would fail below zero, where an offset can lead.
    let text = direct(0.0)
        .replace("variables", "variables\n Y = {0, 'A'};")
        .replace("der(A) ==", "Y == sqrt(a.O*{1, 'A'} + {1e-9, 'A^2'});\n der(A) ==");
    let run = slow(&text, &[], &narrow(0.1));
    assert!(format!("{:?}", run.warnings()).contains("an offset that decays"));
    close(run.value("A", None).unwrap(), 0.0, 1e-9);
}

/// A direct and an alternating voltage together heat a reference. The part of the heat that
/// alternates with the network must arrive there as it leaves the resistor.
#[test]
fn heat_that_alternates_reaches_the_reference() {
    let warm = "component warm < foundation.electrical.branch
           nodes
             H = foundation.thermal.thermal;
           end
           variables
             Q = {0, 'W'};
           end
           branches
             Q : H.Q -> *;
           end
           equations
             v == {2, 'Ohm'}*i;
             Q == -v*i;
           end
         end";
    let text = "components
           s = ac_voltage(amp = {10, 'V'}, frequency = {50, 'Hz'});
           d = dc_voltage(v0 = {3, 'V'});
           r = warm;
           l = inductor(l = {10, 'mH'}, r = {0, 'Ohm'}, g = {0, '1/Ohm'});
           zero = foundation.thermal.elements.reference;
         end
         connections
           connect(s.p, r.p);
           connect(r.n, l.p);
           connect(l.n, d.p);
           connect(d.n, s.n, *);
           connect(r.H, zero.H);
         end";
    // Not after a whole number of periods.
    let options = Options { energy: true, ..narrow(0.313) };
    let run = slow(text, &[("warm", warm)], &options);
    let report = run.energy().unwrap();
    let [given, taken] = ["r", "zero"].map(|name| report.account(name).unwrap());
    // The means are 1.5 A and half the square of the amplitude; both start from nothing.
    let power = 2.0 * (1.5_f64.powi(2) + 50.0 / (4.0 + (W * 0.01).powi(2)));
    assert!((given.heat / (power * 0.313) - 1.0).abs() < 0.2, "{report}");
    close(taken.dissipated, given.heat, 1e-9);
    close(report.total().heat, 0.0, 1e-9);
}
