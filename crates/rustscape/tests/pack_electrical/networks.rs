//! Networks against phasors that are calculated here.

use std::f64::consts::PI;

use rustscape::solver::Settings;

use crate::bench::{Bench, Run, balanced, close, stated};
use crate::phasor::Complex;

const W: f64 = 100.0 * PI;

fn quick() -> Settings {
    Settings { relative_tolerance: 1e-7, absolute_tolerance: 1e-8, ..Settings::default() }
}

/// A supply for voltages between phases of `volts`, at 50 Hz.
fn mains(volts: f64) -> String {
    let peak = volts * f64::sqrt(2.0 / 3.0);
    format!(
        "s = foundation.electrical.sources.three_phase_voltage(amp = {{{peak}, 'V'}}, \
         frequency = {{50, 'Hz'}});"
    )
}

/// Compares three phases at one moment with peak values, each a third of a
/// period behind the one before.
#[track_caller]
fn waves(run: &Run, name: &str, time: f64, wanted: Complex, share: f64) {
    for (found, shift) in run.three(name).into_iter().zip([0.0, 1.0, 2.0]) {
        let value = wanted.at(W * time - shift * 2.0 * PI / 3.0);
        let error = (found - value).abs();
        assert!(error <= share * wanted.size(), "{name}: {found} instead of {value}");
    }
}

fn real(value: f64) -> Complex {
    Complex(value, 0.0)
}

const HV: f64 = 110e3;

#[test]
fn a_line_is_a_circuit_with_capacitors_at_its_ends() {
    const NAMES: [&str; 9] = [
        "l.I(1)", "l.I(2)", "l.I(3)", "l.V_p(1)", "l.V_p(2)", "l.V_p(3)", "l.V_n(1)", "l.V_n(2)",
        "l.V_n(3)",
    ];

    let bench = Bench::new(&format!(
        "components
           {}
           m = power_meter;
           l = electrical.networks.line;
           r = three_phase_star_load(R = {{200, 'Ohm'}}, L = {{0.1, 'H'}});
         end
         connections
           connect(s.p, m.p); connect(m.n, l.p); connect(l.n, r.p); connect(s.n, r.n, *);
         end",
        mains(HV)
    ));
    let mut run = bench.start(quick());
    run.to(0.4);
    let peak = real(HV * f64::sqrt(2.0 / 3.0));
    let end = Complex(200.0, 0.1 * W).beside(real(1.0) / Complex(0.0, 2.9e-6 * 25.0));
    let current = peak / (Complex(6.0, 19.5) + end);
    waves(&run, "l.I", 0.4, current, 1e-4);
    waves(&run, "r.V", 0.4, current * end, 1e-4);
    let power = peak * (current + peak * Complex(0.0, 2.9e-6 * 25.0)).conjugate() * real(1.5);
    close(run.value("m.P"), power.0, 1e-4);
    close(run.value("m.Q"), power.1, 1e-4);
    close(run.value("m.V"), HV, 1e-6);
    // Fields of the line for 50 km, from the reactances and susceptances.
    let form = |x: &[f64], one: f64, zero: f64| {
        let sum: f64 = x.iter().sum();
        one * x.iter().map(|x| x * x).sum::<f64>() + (zero - one) / 3.0 * sum * sum
    };
    let audit = || bench.audit().source("s").lossless("m");
    stated(
        audit,
        "l",
        |audit| {
            audit
                .stores("l", &NAMES, move |x| {
                    let ends = form(&x[3..6], 72.5e-6, 42.5e-6) + form(&x[6..], 72.5e-6, 42.5e-6);
                    (form(&x[..3], 19.5, 60.0) + ends) / W / 2.0
                })
                .dissipates("l", &NAMES, move |x| form(&x[..3], 6.0, 15.5))
        },
        0.02,
    );
}

#[test]
fn equal_currents_meet_the_other_impedance_of_a_line() {
    let bench = Bench::new(
        "components
           s = ac_voltage(amp = {10, 'kV'}, frequency = {50, 'Hz'});
           split = phase_splitter;
           l = electrical.networks.line(B = {0, '1/(Ohm*km)'});
           ground = three_phase_reference;
         end
         connections
           connect(s.p, split.a, split.b, split.c); connect(split.p, l.p);
           connect(l.n, ground.V); connect(s.n, *);
         end",
    );
    let mut run = bench.start(quick());
    run.to(0.3);
    let current = real(10e3) / Complex(15.5, 60.0);
    for value in run.three("l.I") {
        assert!((value - current.at(W * 0.3)).abs() < 1e-4 * current.size());
    }
    balanced(&bench.audit().source("s"), 0.02);
}

/// A transformer from 20 kV to 400 V with a load, or none. Its neutral points
/// are at ground.
fn transformer(values: &str, stars: [bool; 2], volts: f64, load: &str) -> Bench {
    let kind = |star: bool| if star { "winding.star" } else { "winding.delta" };
    let ground = |star: bool, name: &str| {
        if star { format!("connect(t.{name}, *);") } else { String::new() }
    };
    let wire = if load.is_empty() { "" } else { "connect(t.s, load.p);" };
    let star = if load.contains("star_load") { "connect(load.n, *);" } else { "" };
    Bench::new(&format!(
        "components
           {}
           m = power_meter;
           t = transformer(connection_1 = {}, connection_2 = {}{values});
           {load}
         end
         connections
           connect(s.p, m.p); connect(m.n, t.p); connect(s.n, *);
           {} {} {wire} {star}
         end",
        mains(volts),
        kind(stars[0]),
        kind(stars[1]),
        ground(stars[0], "n1"),
        ground(stars[1], "n2"),
    ))
}

#[test]
fn a_transformer_passes_its_two_tests() {
    // Without load: 600 W and 2 kV A at nominal voltage.
    let bench = transformer("", [false, true], 20e3, "");
    let mut run = bench.start(quick());
    run.to(1.0);
    close(run.value("m.P"), 600.0, 1e-3);
    close(3.0_f64.sqrt() * run.value("m.V") * run.value("m.A"), 2000.0, 1e-3);
    waves(&run, "t.U_2", 1.0, Complex::polar(400.0 * f64::sqrt(2.0 / 3.0), PI / 6.0), 1e-6);
    balanced(&bench.audit().source("s").lossless("m"), 0.02);

    // Short circuit: with sqrt(0.01^2 + 0.04^2) of the voltage the nominal
    // current flows and 4 kW are lost.
    let part = 0.01_f64.hypot(0.04);
    let bench = transformer(
        ", i_0 = 0, p_0 = 0",
        [false, true],
        20e3 * part,
        "load = foundation.electrical.elements.three_phase_star_load(R = {1e-9, 'Ohm'});",
    );
    let mut run = bench.start(quick());
    run.to(0.3);
    close(run.value("m.P"), 4000.0, 1e-4);
    close(run.value("m.A"), 400e3 / 20e3 / 3.0_f64.sqrt(), 1e-4);
}

#[test]
fn connections_turn_the_voltage() {
    let (star, delta) = (true, false);
    let load = 0.5;
    for (stars, degrees) in [
        ([star, star], 0.0_f64),
        ([delta, delta], 0.0),
        ([delta, star], 30.0),
        ([star, delta], -30.0),
    ] {
        let bench = transformer(
            ", tap = 1.05",
            stars,
            20e3,
            "load = three_phase_star_load(R = {0.5, 'Ohm'});",
        );
        let mut run = bench.start(quick());
        run.to(0.3);
        // Seen as a star, the impedance is the same for both connections.
        let source = Complex::polar(400.0 / 1.05 * f64::sqrt(2.0 / 3.0), degrees.to_radians());
        let base = 400.0 * 400.0 / 400e3;
        let z = Complex(0.01 * base, 0.04 * base);
        waves(&run, "load.V", 0.3, source * real(load) / (real(load) + z), 1e-4);
        balanced(&bench.audit().source("s").lossless("m"), 0.02);
    }
}

fn loaded(load: &str, volts: f64, ground: bool) -> Bench {
    let ground = if ground { "connect(load.n, *);" } else { "" };
    Bench::new(&format!(
        "components
           {}
           m = power_meter;
           load = {load};
         end
         connections
           connect(s.p, m.p); connect(m.n, load.p); connect(s.n, *); {ground}
         end",
        mains(volts)
    ))
}

#[test]
fn loads_take_the_powers_of_their_plate() {
    for (p, q) in [(100.0, 0.0), (80.0, 60.0), (50.0, -40.0), (0.0, 30.0), (0.0, -30.0)] {
        let text = format!("impedance_load(P = {{{p}, 'kW'}}, Q = {{{q}, 'kV*A'}})");
        // At 90 % of the voltage an impedance takes 81 % of the power.
        for (volts, share) in [(400.0, 1.0), (360.0, 0.81)] {
            // A pure inductance never forgets its start, which therefore has to
            // be that of the steady state, a quarter of a period behind.
            let text = if p == 0.0 && q > 0.0 {
                let peak = q * 1e3 * volts / 400.0 / 400.0 * f64::sqrt(2.0 / 3.0);
                let start =
                    format!("I_L.value = {{[{}, {}, {}], 'A'}})", -peak, peak / 2.0, peak / 2.0);
                text.replace("'kV*A'})", &format!("'kV*A'}}, {start}"))
            } else {
                text.clone()
            };
            let bench = loaded(&text, volts, true);
            let mut run = bench.start(quick());
            run.to(0.3);
            let (found_p, found_q) = (run.value("m.P"), run.value("m.Q"));
            assert!((found_p - share * p * 1e3).abs() < 1.0, "{found_p}");
            assert!((found_q - share * q * 1e3).abs() < 1.0, "{found_q}");
            if volts > 399.0 && q >= 0.0 {
                balanced(&bench.audit().source("s").lossless("m"), 0.02);
            }
        }
    }
}

#[test]
fn a_load_of_constant_power_holds_it() {
    let text = "power_load(P = {80, 'kW'}, Q = {60, 'kV*A'})";
    // Below 280 V it is an impedance.
    for (volts, share) in [(400.0, 1.0), (320.0, 1.0), (440.0, 1.0), (140.0, 0.25)] {
        let bench = loaded(text, volts, false);
        let mut run = bench.start(quick());
        run.to(0.3);
        close(run.value("m.P"), share * 80e3, 1e-5);
        close(run.value("m.Q"), share * 60e3, 1e-5);
        balanced(&bench.audit().source("s").lossless("m"), 0.05);
    }
}

#[test]
fn a_grid_has_its_short_circuit_power() {
    let bench = Bench::new(
        "components
           g = grid;
           m = power_meter;
           ground = three_phase_reference;
         end
         connections
           connect(g.p, m.p); connect(m.n, ground.V); connect(g.n, *);
         end",
    );
    let mut run = bench.start(quick());
    run.to(0.6);
    close(3.0_f64.sqrt() * 400.0 * run.value("m.A"), 10e6, 1e-5);
    let z = Complex::polar(400.0 * 400.0 / 10e6, 10.0_f64.atan());
    waves(&run, "m.I", 0.6, real(400.0 * f64::sqrt(2.0 / 3.0)) / z, 1e-5);
    let bench = Bench::new(
        "components
           g = grid;
           load = impedance_load(P = {100, 'kW'});
         end
         connections
           connect(g.p, load.p); connect(g.n, load.n, *);
         end",
    );
    balanced(&bench.audit().source("g"), 0.02);
}

#[test]
fn droop_shares_power() {
    // Alone with 80 kW the source is 30 kW above its plan. It then runs slower
    // by 2 % of 30 %.
    let load = "load = impedance_load(P = {80, 'kW'});";
    let bench = Bench::new(&format!(
        "components
           d = droop_source;
           {load}
         end
         connections
           connect(d.p, load.p); connect(d.n, load.n, *);
         end"
    ));
    let mut run = bench.start(quick());
    let before = run.to(0.4).value("d.delta");
    close(run.to(0.5).value("d.delta") - before, -W * 0.02 * 0.3 * 0.1, 1e-5);
    // The filter of the measured power holds no energy.
    balanced(&bench.audit().source("d"), 0.05);

    // Two of them share 120 kW evenly beyond their plans of 50 and 20 kW.
    let bench = Bench::new(
        "components
           a = droop_source;
           b = droop_source(P = {20, 'kW'});
           l = electrical.networks.line(len = {0.2, 'km'}, B = {0, '1/(Ohm*km)'});
           load = impedance_load(P = {120, 'kW'});
         end
         connections
           connect(a.p, load.p, l.p); connect(l.n, b.p); connect(a.n, b.n, load.n, *);
         end",
    );
    let mut run = bench.start(quick());
    run.to(2.0);
    let (a, b) = (run.value("a.P_out"), run.value("b.P_out"));
    close(a - 50e3, b - 20e3, 1e-3);
    // With a grid that has the nominal frequency, it gives what was planned.
    let bench = Bench::new(
        "components
           d = droop_source;
           l = electrical.networks.line(len = {0.2, 'km'}, B = {0, '1/(Ohm*km)'});
           s = foundation.electrical.sources.three_phase_voltage(amp = {326.6, 'V'});
         end
         connections
           connect(d.p, l.p); connect(l.n, s.p); connect(d.n, s.n, *);
         end",
    );
    let mut run = bench.start(quick());
    run.to(2.0);
    close(run.value("d.P_out"), 50e3, 1e-4);
}

fn switched(values: &str, times: &str) -> Bench {
    Bench::new(&format!(
        "components
           {}
           k = foundation.signal.sources.pulse_train({times}, t_period = {{10, 's'}});
           b = breaker({values});
           load = three_phase_star_load(R = {{2, 'Ohm'}}, L = {{10, 'mH'}});
         end
         connections
           connect(s.p, b.p); connect(b.n, load.p); connect(k.y, b.closed);
           connect(s.n, load.n, *);
         end",
        mains(400.0)
    ))
}

#[test]
fn a_breaker_waits_for_the_current_to_pass_zero() {
    let pulse = "t_delay = {0, 's'}, t_width = {52, 'ms'}";
    let bench = switched("", pulse);
    let mut run = bench.start(quick());
    let peak = 400.0 * f64::sqrt(2.0 / 3.0);
    let current = real(peak) / Complex(2.001, 0.01 * W);
    // 50 ms are ten time constants of the load.
    waves(run.to(0.051), "b.I", 0.051, current, 1e-3);
    // Each phase ends at the first zero after 52 ms.
    let mut ends = [0.0, 1.0, 2.0].map(|k| {
        let zero = (k * 2.0 * PI / 3.0 - current.angle()) / PI;
        let half_periods = (0.052 * 100.0 - zero).ceil();
        (half_periods + zero) / 100.0
    });
    for (k, end) in (1..).zip(ends) {
        assert!(end > 0.052 && end < 0.062);
        let bench = switched("", pulse);
        let mut run = bench.start(quick());
        let name = format!("b.I({k})");
        assert!(run.to(end - 0.1e-3).value(&name).abs() > 0.02 * current.size());
        assert!(run.to(end + 0.1e-3).value(&name).abs() < 1e-3);
    }
    ends.sort_by(f64::total_cmp);
    assert!(ends[2] - ends[0] > 5e-3);
    balanced(&bench.audit().source("s"), 0.08);
}

#[test]
fn a_breaker_can_open_at_once_and_leave_phases_out() {
    let values = "at_zero = false, phases = [1, 0, 1]";
    let bench = Bench::new(&format!(
        "components
           {}
           k = foundation.signal.sources.pulse_train(t_delay = {{0, 's'}}, t_width = {{12, 'ms'}}, t_period = {{10, 's'}});
           b = breaker({values});
           load = three_phase_star_load(R = {{2, 'Ohm'}});
         end
         connections
           connect(s.p, b.p); connect(b.n, load.p); connect(k.y, b.closed);
           connect(s.n, load.n, *);
         end",
        mains(400.0)
    ));
    let mut run = bench.start(quick());
    let peak = 400.0 * f64::sqrt(2.0 / 3.0);
    let [one, two, three] = run.to(0.0119).three("b.I");
    close(one, peak * (W * 0.0119).sin() / 2.001, 1e-6);
    close(three, peak * (W * 0.0119 - 4.0 * PI / 3.0).sin() / 2.001, 1e-6);
    assert!(two.abs() < 1e-3);
    let after = run.to(0.0121).three("b.I");
    assert!(after.iter().all(|i| i.abs() < 1e-3), "{after:?}");
    balanced(&bench.audit().source("s"), 0.02);
}

#[test]
fn a_fault_draws_the_current_of_the_circuit() {
    let bench = Bench::new(&format!(
        "components
           {}
           l = electrical.networks.line(len = {{1, 'km'}}, B = {{0, '1/(Ohm*km)'}});
           f = fault(t_start = {{20, 'ms'}}, duration = {{200, 'ms'}}, R_fault = {{0.1, 'Ohm'}});
         end
         connections
           connect(s.p, l.p); connect(l.n, f.p); connect(s.n, *);
         end",
        mains(400.0)
    ));
    let mut run = bench.start_metered(quick());
    assert!(run.to(0.019).three("l.I").iter().all(|i| i.abs() < 1e-3));
    let peak = real(400.0 * f64::sqrt(2.0 / 3.0));
    run.to(0.2);
    waves(&run, "l.I", 0.2, peak / Complex(0.22, 0.39), 1e-4);
    assert!(run.to(0.24).three("l.I").iter().all(|i| i.abs() < 1e-3));
    run.energy();
}

#[test]
fn wrong_networks_are_refused() {
    let error = |text: &str| {
        let bench = Bench::attempt(&format!(
            "components
               x = {text};
             end"
        ));
        match bench {
            Err(message) => message,
            Ok(bench) => {
                let options = rustscape::compiler::Options::default();
                match rustscape::compiler::compile(&bench.model, &options) {
                    Err(errors) => crate::bench::text(&errors),
                    Ok(_) => panic!("`{text}` was accepted"),
                }
            }
        }
    };
    for (text, message) in [
        ("electrical.networks.line(len = {0, 'km'})", "len must be greater than 0 km"),
        ("transformer(i_0 = 0)", "p_0 must be 0 or more and i_0 greater than p_0"),
        ("impedance_load(P = {0, 'W'})", "P and Q must not both be 0"),
        ("power_load(T = {0, 's'})", "T must be greater than 0 s"),
        ("power_load(P = {-1, 'kW'})", "P must be 0 W or more; use droop_source"),
        ("fault(duration = {0, 's'})", "duration must be greater than 0 s"),
        ("fault(t_start = {-1, 's'})", "t_start must be 0 s or more"),
        ("breaker(phases = [1, 0.5, 0])", "phases must have 1 or 0 for each phase"),
        ("grid(x_r = 0)", "x_r must be greater than 0"),
        ("droop_source(droop = 0)", "droop must be greater than 0"),
        ("breaker(R_closed = {0, 'Ohm'})", "R_closed must be greater than 0 Ohm"),
    ] {
        let found = error(text);
        assert!(found.contains(message), "{text}: {found}");
    }
}
