//! Bridges of thyristors against closed forms and the harmonics of their currents.

use std::f64::consts::{PI, SQRT_2};

use rustscape::solver::Settings;

use crate::bench::{Bench, Run, close, stated};

/// Thyristors that lose nearly nothing, also while they block.
const IDEAL: &str = "V_T0 = {0, 'V'}, r_T = {1e-3, 'mOhm'}, G_off = {1e-6, '1/Ohm'}";

/// Effective voltage between two phases, direct current and the inductance of
/// the mains in each phase.
const VOLTS: f64 = 400.0;
const AMPERES: f64 = 100.0;
const COIL: f64 = 0.5e-3;
const W: f64 = 100.0 * PI;
const PERIOD: f64 = 0.02;

const ORDERS: [f64; 9] = [1.0, 5.0, 7.0, 11.0, 13.0, 17.0, 19.0, 23.0, 25.0];

fn quick() -> Settings {
    Settings { relative_tolerance: 1e-6, absolute_tolerance: 1e-8, ..Settings::default() }
}

/// Mean voltage without losses, from the area under the voltage between two
/// phases, which is largest in the middle between two commutations, less the
/// area that the change of the current in a coil takes six times in a period.
fn mean_voltage(volts: f64, reactance: f64, amperes: f64, alpha: f64) -> f64 {
    let (from, to) = (-PI / 6.0 + alpha, PI / 6.0 + alpha);
    let area = SQRT_2 * volts * (to.sin() - from.sin()) - reactance * amperes;
    area / (PI / 3.0)
}

/// Overlap: the voltage between two phases, which began at zero, drives the
/// current from one of their coils into the other.
fn overlap(volts: f64, reactance: f64, amperes: f64, alpha: f64) -> f64 {
    (alpha.cos() - 2.0 * reactance * amperes / (SQRT_2 * volts)).acos() - alpha
}

/// Amplitudes of harmonics of the current of a phase. It rises during the
/// overlap as the commutation prescribes, is constant until the next phase takes
/// over, and falls as that one rises. The other half period is its mirror.
fn harmonics(volts: f64, reactance: f64, amperes: f64, alpha: f64) -> Vec<f64> {
    let mu = overlap(volts, reactance, amperes, alpha);
    let rise = |t: f64| {
        let share =
            (alpha.cos() - (alpha + t.clamp(0.0, mu)).cos()) / (alpha.cos() - (alpha + mu).cos());
        if t <= 0.0 { 0.0 } else { amperes * share }
    };
    let steps = 60_000;
    let width = PI / f64::from(steps);
    let amplitude = |order: f64| {
        let (mut real, mut imaginary) = (0.0, 0.0);
        for k in 0..steps {
            let t = (f64::from(k) + 0.5) * width;
            let current = rise(t) - rise(t - 2.0 * PI / 3.0);
            real += current * (order * t).cos() * width;
            imaginary += current * (order * t).sin() * width;
        }
        f64::hypot(real, imaginary) * 2.0 / PI
    };
    ORDERS.map(amplitude).to_vec()
}

/// Mains with coils, a bridge with `values`, the angle `alpha` in degrees and the
/// `load` between the points `b.p` and `b.n`. Charges and areas are added up.
fn six(source: &str, values: &str, alpha: &str, load: &str) -> Bench {
    let orders = ORDERS.map(|order| order.to_string()).join(", ");
    Bench::new(&format!(
        "parameters
           order = [{orders}];
           w = {{100*pi, 'rad/s'}};
         end
         components
           s = foundation.electrical.sources.three_phase_voltage({source});
           x = line(len = {{1, 'km'}}, R = {{0, 'Ohm/km'}}, R_0 = {{0, 'Ohm/km'}},
                    X = {{{}, 'Ohm/km'}}, B = {{0, '1/(Ohm*km)'}});
           b = thyristor_bridge({values});
           angle = foundation.signal.sources.{alpha};
           h = constant_temperature;
         end
         variables
           area = {{value = {{0, 'V*s'}}, priority = priority.high}};
           both = {{value = {{0, 's'}}, priority = priority.high}};
           heat = {{value = {{0, 'J'}}, priority = priority.high}};
           cosine = {{value = zeros(1, 9)*{{1, 'C'}}, priority = priority.high}};
           sine = {{value = zeros(1, 9)*{{1, 'C'}}, priority = priority.high}};
         end
         connections
           connect(s.p, x.p); connect(x.n, b.a); connect(s.n, *);
           connect(angle.y, b.alpha); connect(h.A, *); connect(h.B, b.H);
         end
         {load}
         equations
           der(area) == b.p.v - b.n.v;
           der(both) == (if all(abs(x.I) > {{0.05, 'A'}}), 1 else 0 end);
           der(heat) == -h.Q;
           der(cosine) == x.I(1)*cos(order*w*time);
           der(sine) == x.I(1)*sin(order*w*time);
         end",
        W * COIL,
    ))
}

fn mains() -> String {
    format!("amp = {{{}, 'V'}}, shift = {{25, 'deg'}}", VOLTS * (2.0_f64 / 3.0).sqrt())
}

fn constant(degrees: f64) -> String {
    format!("constant(c = {{{degrees}, 'deg'}})")
}

/// A current that rises during half a period and then stays.
fn steady_current() -> String {
    format!(
        "components
           load = controlled_current;
           set = foundation.signal.sources.ramp(slope = {{{}, 'A/s'}}, t_stop = {{10, 'ms'}});
         end
         connections
           connect(set.y, load.iT); connect(b.p, load.p); connect(load.n, b.n);
         end",
        AMPERES / 10e-3
    )
}

fn known() -> String {
    format!("{IDEAL}, L_mains = {{{COIL}, 'H'}}")
}

/// Means over one period from `start` on.
fn means<const N: usize>(run: &mut Run, start: f64, names: [&str; N]) -> [f64; N] {
    let before = names.map(|name| run.to(start).value(name));
    let after = names.map(|name| run.to(start + PERIOD).value(name));
    std::array::from_fn(|k| (after[k] - before[k]) / PERIOD)
}

/// Amplitudes of all `ORDERS` over one period from `start` on.
fn measured(run: &mut Run, start: f64) -> Vec<f64> {
    let read = |run: &Run| {
        let part = |name: &str| -> Vec<f64> {
            (1..=ORDERS.len()).map(|k| run.value(&format!("{name}({k})"))).collect()
        };
        (part("cosine"), part("sine"))
    };
    let before = read(run.to(start));
    let after = read(run.to(start + PERIOD));
    (0..ORDERS.len())
        .map(|k| (after.0[k] - before.0[k]).hypot(after.1[k] - before.1[k]) * 2.0 / PERIOD)
        .collect()
}

/// Angle of phase 1 of the mains that the part `name` has found, less the true
/// one, in degrees from -180 to 180.
fn miss(run: &Run, name: &str, hertz: f64, shift: f64) -> f64 {
    let wanted = 360.0 * hertz * run.simulator.time() + shift;
    let found = run.value(&format!("{name}.mains.theta")).to_degrees();
    (found - wanted + 180.0).rem_euclid(360.0) - 180.0
}

#[test]
fn the_mean_voltage_follows_the_angle() {
    // The specification allows 1 percent.
    for alpha in [0.0_f64, 30.0, 60.0, 90.0, 120.0, 150.0] {
        let bench = six(&mains(), &known(), &constant(alpha), &steady_current());
        let mut run = bench.start(quick());
        let [voltage] = means(&mut run, 0.02, ["area"]);
        close(voltage, mean_voltage(VOLTS, W * COIL, AMPERES, alpha.to_radians()), 5e-4);
    }
}

#[test]
fn the_overlap_follows_the_angle() {
    for alpha in [20.0_f64, 60.0, 120.0, 150.0] {
        let bench = six(&mains(), &known(), &constant(alpha), &steady_current());
        let mut run = bench.start(quick());
        // Six times in a period all three phases carry current.
        let [share] = means(&mut run, 0.02, ["both"]);
        let found = share * 2.0 * PI / 6.0;
        close(found, overlap(VOLTS, W * COIL, AMPERES, alpha.to_radians()), 5e-3);
    }
}

#[test]
fn the_currents_of_the_mains_have_the_harmonics_of_six_pulses() {
    for alpha in [0.0_f64, 40.0] {
        let bench = six(&mains(), &known(), &constant(alpha), &steady_current());
        let found = measured(&mut bench.start(quick()), 0.02);
        let wanted = harmonics(VOLTS, W * COIL, AMPERES, alpha.to_radians());
        for (found, wanted) in found.iter().zip(&wanted) {
            close(*found, *wanted, 5e-3);
        }
        // Without overlap, the order n has the share 1/n of sqrt(6)/pi I. The
        // overlap makes all of them smaller.
        for (found, order) in found.iter().zip(ORDERS) {
            let block = 6.0_f64.sqrt() * SQRT_2 / PI * AMPERES / order;
            assert!(*found < block, "{order}: {found} A and {block} A");
        }
    }
}

/// With a resistance alone, the current follows the voltage and has gaps if the
/// angle is above 60 degrees.
#[test]
fn a_resistance_gets_a_current_with_gaps() {
    let peak = SQRT_2 * VOLTS;
    for (alpha, mean, gaps) in [
        (30.0_f64, 3.0 * peak / PI * 30.0_f64.to_radians().cos(), 0.0),
        (75.0, 3.0 * peak / PI * (1.0 + 135.0_f64.to_radians().cos()), 15.0),
        (100.0, 3.0 * peak / PI * (1.0 + 160.0_f64.to_radians().cos()), 40.0),
    ] {
        let bench = Bench::new(&format!(
            "components
               s = foundation.electrical.sources.three_phase_voltage({});
               b = thyristor_bridge({IDEAL});
               angle = foundation.signal.sources.{};
               r = resistor(R = {{10, 'Ohm'}});
               h = constant_temperature;
             end
             variables
               area = {{value = {{0, 'V*s'}}, priority = priority.high}};
               pause = {{value = {{0, 's'}}, priority = priority.high}};
             end
             connections
               connect(s.p, b.a); connect(s.n, *); connect(angle.y, b.alpha);
               connect(h.A, *); connect(h.B, b.H); connect(b.p, r.p); connect(b.n, r.n);
             end
             equations
               der(area) == r.v;
               der(pause) == (if r.i < {{0.05, 'A'}}, 1 else 0 end);
             end",
            mains(),
            constant(alpha)
        ));
        let mut run = bench.start(quick());
        // From the first moment on, because nothing has a memory.
        let [voltage, pause] = means(&mut run, PERIOD, ["area", "pause"]);
        close(voltage, mean, 1e-4);
        assert!((pause * 60.0 - gaps).abs() < 0.1, "{alpha}: {} degrees", pause * 60.0);
    }
}

#[test]
fn an_angle_of_zero_makes_a_bridge_of_diodes() {
    let store = "components
           coil = inductor(l = {2, 'mH'});
           c = capacitor(c = {1, 'mF'}, vc = {value = {300, 'V'}, priority = priority.high});
           r = resistor(R = {10, 'Ohm'});
         end
         connections
           connect(b.p, coil.p); connect(coil.n, c.p, r.p); connect(b.n, c.n, r.n);
         end";
    let end = |mut run: Run| {
        run.to(0.0371);
        ["c.vc", "coil.i", "x.I(1)", "x.I(2)"].map(|name| run.value(name))
    };
    let fired = end(six(&mains(), "V_T0 = {0.8, 'V'}", &constant(0.0), store).start(quick()));
    let diodes = Bench::new(&format!(
        "components
           s = foundation.electrical.sources.three_phase_voltage({});
           x = line(len = {{1, 'km'}}, R = {{0, 'Ohm/km'}}, R_0 = {{0, 'Ohm/km'}},
                    X = {{{}, 'Ohm/km'}}, B = {{0, '1/(Ohm*km)'}});
           y = phase_splitter;
           u1 = foundation.electrical.elements.diode(Vf = {{0.8, 'V'}}, R_on = {{1, 'mOhm'}}, G_off = {{3e-5, '1/Ohm'}});
           u2 = foundation.electrical.elements.diode(Vf = {{0.8, 'V'}}, R_on = {{1, 'mOhm'}}, G_off = {{3e-5, '1/Ohm'}});
           u3 = foundation.electrical.elements.diode(Vf = {{0.8, 'V'}}, R_on = {{1, 'mOhm'}}, G_off = {{3e-5, '1/Ohm'}});
           l1 = foundation.electrical.elements.diode(Vf = {{0.8, 'V'}}, R_on = {{1, 'mOhm'}}, G_off = {{3e-5, '1/Ohm'}});
           l2 = foundation.electrical.elements.diode(Vf = {{0.8, 'V'}}, R_on = {{1, 'mOhm'}}, G_off = {{3e-5, '1/Ohm'}});
           l3 = foundation.electrical.elements.diode(Vf = {{0.8, 'V'}}, R_on = {{1, 'mOhm'}}, G_off = {{3e-5, '1/Ohm'}});
           coil = inductor(l = {{2, 'mH'}});
           c = capacitor(c = {{1, 'mF'}}, vc = {{value = {{300, 'V'}}, priority = priority.high}});
           r = resistor(R = {{10, 'Ohm'}});
         end
         connections
           connect(s.p, x.p); connect(x.n, y.p); connect(s.n, *);
           connect(y.a, u1.p, l1.n); connect(y.b, u2.p, l2.n); connect(y.c, u3.p, l3.n);
           connect(u1.n, u2.n, u3.n, coil.p); connect(coil.n, c.p, r.p);
           connect(l1.p, l2.p, l3.p, c.n, r.n);
         end",
        mains(),
        W * COIL
    ));
    let wanted = end(diodes.start(quick()));
    for (found, wanted) in fired.into_iter().zip(wanted) {
        assert!((found - wanted).abs() < 0.02, "{found} instead of {wanted}");
    }
    // A small angle differs little from zero, so the signals come in time.
    let values = format!("V_T0 = {{0.8, 'V'}}, L_mains = {{{COIL}, 'H'}}");
    let nearly = end(six(&mains(), &values, &constant(0.01), store).start(quick()));
    close(nearly[0], wanted[0], 2e-3);
}

/// The thyristor that ends needs 150 us, or 2.7 degrees, before the voltage
/// between both phases changes its sign at 180 degrees.
#[test]
fn an_inverter_fails_beyond_its_largest_angle() {
    let recovery = (150e-6 * W).cos();
    let largest = (2.0 * W * COIL * AMPERES / (SQRT_2 * VOLTS) - recovery).acos().to_degrees();
    assert!(largest > 160.0 && largest < 161.0, "{largest}");
    let mean = |alpha: f64| {
        let bench = six(&mains(), &known(), &constant(alpha), &steady_current());
        means(&mut bench.start(quick()), 0.04, ["area"])[0]
    };
    let alpha = largest - 0.3;
    close(mean(alpha), mean_voltage(VOLTS, W * COIL, AMPERES, alpha.to_radians()), 5e-4);
    // Two thyristors of one phase go on conducting and short the direct current.
    let failed = mean(largest + 0.3);
    assert!(failed > -0.5 * mean_voltage(VOLTS, 0.0, 0.0, 0.0), "{failed} V");
}

#[test]
fn the_angle_follows_the_mains() {
    // Another frequency than the nominal one, as far as the angle is concerned.
    let source = format!("{}, frequency = {{50.5, 'Hz'}}", mains());
    let bench = six(&source, &known(), &constant(45.0), &steady_current());
    let mut run = bench.start(quick());
    for time in [0.0471, 0.0523, 0.0599] {
        let miss = miss(run.to(time), "b", 50.5, 25.0);
        assert!(miss.abs() < 0.02, "{miss} degrees at {time} s");
    }
    // Without its inductance, the angle is that of the fundamental at the bridge,
    // which lags behind by the voltage that the coil takes.
    let bench = six(&mains(), IDEAL, &constant(45.0), &steady_current());
    let mut run = bench.start(quick());
    let found = miss(run.to(0.0591), "b", 50.0, 25.0).to_radians();
    // alpha then counts from that angle as well.
    let alpha = 45.0_f64.to_radians() - found;
    let [voltage] = means(&mut run, 0.06, ["area"]);
    close(voltage, mean_voltage(VOLTS, W * COIL, AMPERES, alpha), 5e-4);
    assert!(found < -0.01, "{found}");
}

/// A bridge without load sees voltages that no part of it disturbs.
#[test]
fn the_angle_is_right_again_soon_after_a_jump_and_with_unequal_phases() {
    let bench = Bench::new(
        "nodes
           m = foundation.electrical.three_phase;
         end
         components
           b = thyristor_bridge;
           r = resistor(R = {1, 'kOhm'});
           h = constant_temperature;
         end
         variables
           I = {[0, 0, 0], 'A'};
         end
         branches
           I : * -> m.I;
         end
         intermediates
           place = [0, 2*pi/3, 4*pi/3];
           phase = {100*pi, 'rad/s'}*time + (if time < {50.1, 'ms'}, 0 else 2*pi/9 end);
         end
         connections
           connect(m, b.a); connect(b.p, r.p); connect(b.n, r.n);
           connect(h.A, *); connect(h.B, b.H);
         end
         equations
           % With a negative sequence of a tenth.
           m.V == {300, 'V'}*sin(phase - place) + {30, 'V'}*sin(phase + 1.2 + place);
         end",
    );
    let mut run = bench.start(quick());
    let before = miss(run.to(0.05), "b", 50.0, 0.0);
    assert!(before.abs() < 0.01, "{before} degrees");
    let after = miss(run.to(0.0501 + 4.0 / 3.0 * PERIOD), "b", 50.0, 40.0);
    assert!(after.abs() < 0.01, "{after} degrees");
}

#[test]
fn losses_of_a_bridge_are_heat() {
    let values = format!("L_mains = {{{COIL}, 'H'}}");
    let bench = six(&mains(), &values, &constant(30.0), &steady_current());
    let mut run = bench.start_metered(quick());
    let [heat, voltage] = means(&mut run, 0.02, ["heat", "area"]);
    run.energy();
    // Two thyristors carry the current. The other two of each side see the voltages
    // between two phases. The overlap changes both by less than a watt.
    let carrying = 2.0 * (0.85 * AMPERES + 1e-3 * AMPERES * AMPERES);
    close(heat, carrying + 4.0 * 3e-5 * VOLTS * VOLTS, 5e-3);
    let ideal = mean_voltage(VOLTS, W * COIL, AMPERES, 30.0_f64.to_radians());
    close(voltage, ideal - carrying / AMPERES, 5e-4);
    // What each part says about its energy is right.
    let audit = || bench.audit().settings(quick()).source("s").source("load").source("h");
    stated(
        audit,
        "b.upper_1",
        |audit| audit.dissipates("b.upper_1", &["b.upper_1.v", "b.upper_1.i"], |x| x[0] * x[1]),
        0.03,
    );
}

/// With more current the overlap stays at 60 degrees and the commutation begins
/// later by itself, up to 30 degrees. Beyond that, four thyristors conduct at
/// times, and the voltage falls three times as fast until the mains are shorted.
#[test]
fn a_bridge_of_diodes_carries_more_than_its_overlap_of_60_degrees() {
    let peak = SQRT_2 * VOLTS;
    let reactance = W * COIL;
    let later = |amperes: f64| {
        // cos(x) - cos(x + 60 degrees) = sin(x + 30 degrees)
        let x = (2.0 * reactance * amperes / peak).asin() - PI / 6.0;
        assert!(x > 0.0 && x < PI / 6.0);
        3.0 * peak / PI * (x.cos() + (x + PI / 3.0).cos()) / 2.0
    };
    let shorted = |amperes: f64| {
        // Zero where the current is the peak of a phase across its coil.
        9.0 / PI * (peak / 3.0_f64.sqrt() - reactance * amperes)
    };
    for (amperes, wanted) in [(1500.0, later(1500.0)), (1900.0, shorted(1900.0))] {
        let load = format!(
            "components
               load = controlled_current;
               set = foundation.signal.sources.ramp(slope = {{{}, 'A/s'}}, t_stop = {{20, 'ms'}});
             end
             connections
               connect(set.y, load.iT); connect(b.p, load.p); connect(load.n, b.n);
             end",
            amperes / 20e-3
        );
        let bench = six(&mains(), &known(), &constant(0.0), &load);
        let [voltage] = means(&mut bench.start(quick()), 0.1, ["area"]);
        close(voltage, wanted, 5e-4);
    }
}

/// Two bridges behind transformers from 10 kV, and the same sums as above.
fn twelve(alpha: f64, values: &str, mains_coil: f64) -> Bench {
    let orders = ORDERS.map(|order| order.to_string()).join(", ");
    let coil = if mains_coil > 0.0 {
        format!(
            "components
               x = line(len = {{1, 'km'}}, R = {{0, 'Ohm/km'}}, R_0 = {{0, 'Ohm/km'}},
                        X = {{{}, 'Ohm/km'}}, B = {{0, '1/(Ohm*km)'}});
             end
             connections
               connect(s.p, x.p); connect(x.n, b.a);
             end",
            W * mains_coil
        )
    } else {
        "connections connect(s.p, b.a); end".into()
    };
    Bench::new(&format!(
        "parameters
           order = [{orders}];
           w = {{100*pi, 'rad/s'}};
         end
         components
           s = foundation.electrical.sources.three_phase_voltage(amp = {{{}, 'V'}}, shift = {{25, 'deg'}});
           b = twelve_pulse_bridge({values});
           angle = foundation.signal.sources.{};
           h = constant_temperature;
         end
         variables
           area = {{value = {{0, 'V*s'}}, priority = priority.high}};
           cosine = {{value = zeros(1, 9)*{{1, 'C'}}, priority = priority.high}};
           sine = {{value = zeros(1, 9)*{{1, 'C'}}, priority = priority.high}};
         end
         {coil}
         connections
           connect(s.n, b.n, *); connect(angle.y, b.alpha); connect(h.A, *); connect(h.B, b.H);
         end
         {}
         equations
           der(area) == b.p.v - b.n.v;
           der(cosine) == s.I(1)*cos(order*w*time);
           der(sine) == s.I(1)*sin(order*w*time);
         end",
        10e3 * (2.0_f64 / 3.0).sqrt(),
        constant(alpha),
        steady_current()
    ))
}

const NO_LOSSES: &str =
    "V_T0 = {0, 'V'}, r_T = {1e-3, 'mOhm'}, G_off = {1e-6, '1/Ohm'}, r_k = 0, p_0 = 0, i_0 = 0";

#[test]
fn twelve_pulses_have_no_harmonics_5_and_7() {
    // 6 percent of (400 V)^2/200 kVA.
    let reactance = 0.06 * 0.8;
    for alpha in [15.0_f64, 150.0] {
        let bench = twelve(alpha, NO_LOSSES, 0.0);
        let mut run = bench.start(quick());
        run.to(PERIOD);
        let before = run.value("area");
        let found = measured(&mut run, PERIOD);
        let voltage = (run.value("area") - before) / PERIOD;
        let radians = alpha.to_radians();
        close(voltage, 2.0 * mean_voltage(VOLTS, reactance, AMPERES, radians), 5e-4);
        // The currents of both bridges with the ratio of 400 V to 10 kV.
        let wanted = harmonics(VOLTS, reactance, AMPERES, radians);
        let first = 2.0 * wanted[0] * 0.04;
        for ((found, wanted), order) in found.iter().zip(&wanted).zip(ORDERS) {
            if [5.0, 7.0, 17.0, 19.0].contains(&order) {
                assert!(*found < 1e-4 * first, "{order}: {found} A of {first} A");
            } else {
                close(*found, 2.0 * 0.04 * wanted, 5e-3);
            }
        }
    }
}

#[test]
fn both_bridges_know_the_mains_behind_a_common_coil() {
    let values = format!("{NO_LOSSES}, L_mains = {{50, 'mH'}}");
    let bench = twelve(30.0, &values, 50e-3);
    let mut run = bench.start(quick());
    run.to(0.0593);
    // The star is 30 degrees ahead of the delta.
    for (name, ahead) in [("b.upper", 30.0), ("b.lower", 0.0)] {
        let miss = miss(&run, name, 50.0, 25.0 + ahead);
        assert!(miss.abs() < 0.02, "{name}: {miss} degrees");
    }
    let found = measured(&mut run, 0.06);
    assert!(found[1].max(found[2]) < 1e-4 * found[0], "{found:?}");
    assert!(found[3].min(found[4]) > 0.02 * found[0], "{found:?}");
}

#[test]
fn twelve_pulses_with_losses_keep_their_accounts() {
    let bench = twelve(30.0, "", 0.0);
    let mut run = bench.start_metered(quick());
    run.to(0.04);
    run.energy();
}

/// The leakage of the transformers must not hide a negative value.
#[test]
fn twelve_pulses_refuse_negative_mains() {
    for values in ["L_mains = {-1, 'mH'}", "R_mains = {-1, 'Ohm'}"] {
        let bench = twelve(30.0, values, 0.0);
        let error =
            rustscape::compiler::compile(&bench.model, &rustscape::compiler::Options::default())
                .err()
                .map(|errors| crate::bench::text(&errors))
                .unwrap_or_default();
        assert!(error.contains("L_mains and R_mains must be 0 or more"), "`{values}`: {error}");
    }
}

#[test]
fn wrong_values_are_refused() {
    let error = |values: &str| {
        let bench = Bench::attempt(&format!(
            "components
               s = foundation.electrical.sources.three_phase_voltage;
               b = thyristor_bridge({values});
               r = resistor; h = constant_temperature;
             end
             connections
               connect(s.p, b.a); connect(s.n, *); connect(b.p, r.p); connect(b.n, r.n);
               connect(h.A, *); connect(h.B, b.H);
             end"
        ));
        let compiled = bench.map(|bench| {
            rustscape::compiler::compile(&bench.model, &rustscape::compiler::Options::default())
                .map(|_| ())
                .map_err(|errors| crate::bench::text(&errors))
        });
        match compiled {
            Err(message) | Ok(Err(message)) => message,
            Ok(Ok(())) => String::new(),
        }
    };
    assert_eq!(error(""), "");
    for (values, message) in [
        ("frequency = {0, 'Hz'}", "frequency must be greater than 0 Hz"),
        (
            "L_mains = {-1, 'mH'}",
            "the inductance and the resistance of the mains must be 0 or more",
        ),
        ("V_T0 = {-1, 'V'}", "V_T0 must be 0 V or more"),
        ("r_T = {0, 'Ohm'}", "r_T must be greater than 0 Ohm"),
        ("t_q = {-1, 'us'}", "t_q must be 0 s or more"),
        ("G_off = {0, '1/Ohm'}", "G_off must be greater than 0 1/Ohm"),
    ] {
        let found = error(values);
        assert!(found.contains(message), "`{values}`: {found}");
    }
}
