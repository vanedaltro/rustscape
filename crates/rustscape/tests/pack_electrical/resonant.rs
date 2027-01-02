//! Resonant converters against closed forms and the approximation by the fundamental.

use std::f64::consts::PI;

use rustscape::solver::Settings;

use crate::bench::{Bench, Run, close};
use crate::isolated::{audited, refused};

fn quick() -> Settings {
    Settings {
        relative_tolerance: 1e-7,
        absolute_tolerance: 1e-9,
        event_tolerance: 1e-12,
        ..Settings::default()
    }
}

/// The values of the part, without losses, and a smaller capacitor at the output.
const INPUT: f64 = 400.0;
const TURNS: f64 = 0.12;
const SERIES: f64 = 80e-6;
const CAPACITOR: f64 = 32e-9;
const MAGNETISING: f64 = 400e-6;
const STORE: f64 = 20e-6;
const LOSSLESS: &str = ", R_1 = {0, 'Ohm'}, R_2 = {0, 'Ohm'}, V_d = {0, 'V'}";

fn resonance() -> f64 {
    1.0 / (2.0 * PI * (SERIES * CAPACITOR).sqrt())
}

/// A converter with its sums. The output starts with `volts`.
fn converter(values: &str, signal: &str, load: &str, volts: f64) -> Bench {
    Bench::new(&format!(
        "components
           s = dc_voltage(v0 = {{{INPUT}, 'V'}});
           x = foundation.signal.sources.{signal};
           b = llc_converter(v_o.value = {{{volts}, 'V'}}{values});
           load = {load};
           h = constant_temperature(T0 = {{25, 'degC'}});
         end
         variables
           area = {{value = {{0, 'V*s'}}, priority = priority.high}};
           charge = {{value = {{0, 'C'}}, priority = priority.high}};
           square = {{value = {{0, 'A^2*s'}}, priority = priority.high}};
           e_1 = {{value = {{0, 'J'}}, priority = priority.high}};
           e_2 = {{value = {{0, 'J'}}, priority = priority.high}};
           heat = {{value = {{0, 'J'}}, priority = priority.high}};
         end
         connections
           connect(x.y, b.f); connect(h.B, b.H); connect(h.A, *);
           connect(s.p, b.p); connect(s.n, b.n, *);
           connect(b.o, load.p); connect(b.m, load.n, *);
         end
         equations
           der(area) == load.v;
           der(charge) == b.i_2;
           der(square) == b.i_r^2;
           der(e_1) == s.v*b.i_1;
           der(e_2) == load.v*b.i_2;
           der(heat) == -h.Q;
         end"
    ))
}

fn constant(hertz: f64) -> String {
    format!("constant(c = {{{hertz}, 'Hz'}})")
}

const SUMS: [&str; 6] = ["area", "charge", "square", "e_1", "e_2", "heat"];

/// Means over `periods` after the time `start`.
#[track_caller]
fn means(run: &mut Run, start: f64, hertz: f64, periods: f64) -> [f64; 6] {
    let before = SUMS.map(|name| run.to(start).value(name));
    let after = SUMS.map(|name| run.to(start + periods / hertz).value(name));
    std::array::from_fn(|k| (after[k] - before[k]) * hertz / periods)
}

/// The ratio of the voltages by the fundamental: a divider of the impedances, with
/// the rectifier as a resistance of 8/pi^2 R/N^2.
fn fundamental(hertz: f64, ohms: f64) -> f64 {
    let w = 2.0 * PI * hertz;
    let load = 8.0 / (PI * PI) * ohms / (TURNS * TURNS);
    let series = w * SERIES - 1.0 / (w * CAPACITOR);
    let magnetising = w * MAGNETISING;
    // 1/|1 + j X_s (1/(j X_m) + 1/R_e)|
    1.0 / f64::hypot(1.0 + series / magnetising, series / load)
}

/// The load for which `Q = sqrt(L_r/C_r)/R_e` is 1.
fn load_of_one() -> f64 {
    (SERIES / CAPACITOR).sqrt() * TURNS * TURNS * PI * PI / 8.0
}

/// The voltage of a load in the steady state relative to N times the input.
fn ratio(values: &str, hertz: f64, ohms: f64, store: f64) -> f64 {
    let start = 0.97 * INPUT * TURNS * if values.contains("half") { 0.5 } else { 1.0 };
    let values = format!("{LOSSLESS}, C_o = {{{store}, 'F'}}{values}");
    let bench =
        converter(&values, &constant(hertz), &format!("resistor(R = {{{ohms}, 'Ohm'}})"), start);
    let mut run = bench.start_metered(quick());
    let settled = (16.0 * ohms * store * hertz).ceil() / hertz;
    let [volts, ..] = means(&mut run, settled, hertz, 2.0);
    audited(&run);
    volts / INPUT / TURNS
}

/// The coil and the capacitor in resonance take no voltage of the frequency of the
/// bridge, so the load has no say.
#[test]
fn no_load_changes_the_voltage_at_the_resonance() {
    for (values, wanted) in [("", 1.0), (", half_bridge = true", 0.5)] {
        for ohms in [4.6, 2.3, 1.15] {
            let value = ratio(values, resonance(), ohms, 20e-6);
            close(value, wanted, 3e-3);
        }
    }
}

/// Near the resonance, the approximation by the fundamental gives too little below
/// and too much above it, by no more than the page of the part says. The output has
/// a fixed voltage, and its mean current says for which load this is the voltage.
#[test]
fn the_fundamental_is_as_close_as_documented() {
    for (x, ratios, most) in [
        (0.7, [1.32, 1.28], 0.10),
        (0.8, [1.155, 1.1435], 0.05),
        (0.9, [1.0608, 1.0595], 0.05),
        (1.1, [0.957, 0.947], 0.05),
        (1.2, [0.925, 0.895], 0.05),
        (1.5, [0.865, 0.775], 0.10),
    ] {
        // Below the resonance a small change of the voltage is a large one of the current.
        let wait = if x < 1.0 { 150.0 } else { 40.0 };
        for ratio in ratios {
            let hertz = x * resonance();
            let volts = ratio * INPUT * TURNS;
            let load = format!("dc_voltage(v0 = {{{volts}, 'V'}})");
            let bench = converter(LOSSLESS, &constant(hertz), &load, volts);
            let mut run = bench.start(quick());
            let [_, before, ..] = means(&mut run, wait / hertz, hertz, 2.0);
            let [_, amperes, ..] = means(&mut run, (wait + 30.0) / hertz, hertz, 2.0);
            let quality = load_of_one() * amperes / volts;
            let found = fundamental(hertz, volts / amperes) / ratio - 1.0;
            // A tenth of the current changes the approximation by less than 0.002.
            close(before, amperes, 0.1);
            assert!(quality > 0.1 && quality < 0.5, "{x} {ratio}: {quality}");
            assert!(found.abs() < most && (found > 0.0) == (x > 1.0), "{x} {ratio}: {found}");
        }
    }
}

/// At the resonance the current of the coil is a whole sine wave, because its
/// circuit sees no voltage. It begins each half period with minus the peak of the
/// magnetising current, a triangle, and its mean over half a period is N times that
/// of the load.
/// A little resistance lets the start fade, which nothing else does here.
#[test]
fn currents_at_the_resonance_are_a_sine_and_a_triangle() {
    let hertz = resonance();
    let values = ", R_1 = {0.5, 'Ohm'}, R_2 = {0, 'Ohm'}, V_d = {0, 'V'}";
    let load = "resistor(R = {2.4, 'Ohm'})";
    let mut run = converter(values, &constant(hertz), load, 48.0).start(quick());
    let [volts, amperes, square, ..] = means(&mut run, 250.0 / hertz, hertz, 2.0);
    let peak = volts / TURNS / (4.0 * MAGNETISING * hertz);
    let wanted = f64::hypot(peak, PI / 2.0 * TURNS * amperes);
    close((2.0 * square).sqrt(), wanted, 0.01);
    close(run.value("b.i_m"), -peak, 0.01);
}

/// The same circuit with steps of a two-thousandth of a period and straight
/// lines where the diodes change. Gives the output and the current of the coil at
/// the ends of `count` eighths of a period, from rest and with the losses of the
/// part.
#[allow(clippy::many_single_char_names)]
fn by_hand(hertz: f64, ohms: f64, count: u32) -> Vec<[f64; 2]> {
    const STEPS: u32 = 250;
    let (r_1, r_2, drop, store) = (0.2, 5e-3, 1.0, STORE);
    let step = 1.0 / hertz / 8.0 / f64::from(STEPS);
    // Current of the coil, magnetising current, voltages of both capacitors.
    let mut x = [0.0_f64; 4];
    let mut results = Vec::new();
    for k in 0..count * STEPS {
        let bridge = if k / (4 * STEPS) % 2 == 0 { INPUT } else { -INPUT };
        let choose = |x: [f64; 4]| {
            let open = (bridge - x[2] - r_1 * x[0]) * MAGNETISING / (MAGNETISING + SERIES);
            if (x[0] - x[1]).abs() > 1e-9 {
                (x[0] - x[1]).signum()
            } else if open.abs() > (x[3] + drop) / TURNS {
                open.signum()
            } else {
                0.0
            }
        };
        let slopes = |side: f64, x: [f64; 4]| {
            let free = bridge - x[2] - r_1 * x[0];
            let out = (x[0] - x[1]) / TURNS;
            let core = if side == 0.0 {
                free * MAGNETISING / (MAGNETISING + SERIES)
            } else {
                (side * (x[3] + drop) + r_2 * out) / TURNS
            };
            [
                (free - core) / SERIES,
                core / MAGNETISING,
                x[0] / CAPACITOR,
                (side * out - x[3] / ohms) / store,
            ]
        };
        let advance = |side: f64, x: [f64; 4], h: f64| -> [f64; 4] {
            let along = |k: [f64; 4], h: f64| std::array::from_fn(|n| x[n] + h * k[n]);
            let a = slopes(side, x);
            let b = slopes(side, along(a, h / 2.0));
            let c = slopes(side, along(b, h / 2.0));
            let d = slopes(side, along(c, h));
            std::array::from_fn(|n| x[n] + h / 6.0 * (a[n] + 2.0 * (b[n] + c[n]) + d[n]))
        };
        let side = choose(x);
        let new = advance(side, x, step);
        let (before, after) = ((x[0] - x[1]) * side, (new[0] - new[1]) * side);
        // The diodes do not let their current turn round.
        x = if after < 0.0 {
            let share = before / (before - after);
            let mut turn = advance(side, x, share * step);
            turn[1] = turn[0];
            advance(choose(turn), turn, (1.0 - share) * step)
        } else {
            new
        };
        if (k + 1) % STEPS == 0 {
            results.push([x[3], x[0]]);
        }
    }
    results
}

#[test]
fn a_start_from_rest_follows_steps_by_hand() {
    let ohms = 2.3;
    let mut peaks = Vec::new();
    for x in [1.0, 2.0] {
        let hertz = x * resonance();
        let values = format!(", C_o = {{{STORE}, 'F'}}");
        let load = format!("resistor(R = {{{ohms}, 'Ohm'}})");
        let mut run = converter(&values, &constant(hertz), &load, 0.0).start_metered(quick());
        let wanted = by_hand(hertz, ohms, 160);
        let size = wanted.iter().map(|point| point[1].abs()).fold(0.0, f64::max);
        for (k, [volts, amperes]) in (1..).zip(wanted) {
            run.to(f64::from(k) / 8.0 / hertz);
            let (v, i) = (run.value("b.v_o"), run.value("b.i_r"));
            assert!(
                (v - volts).abs() < 0.05 && (i - amperes).abs() < 2e-3 * size,
                "{x} {k}: {v} {volts} {i} {amperes}"
            );
        }
        audited(&run);
        peaks.push(size);
    }
    // The full current of the load of 1 kW makes 4 A.
    assert!(peaks[0] > 1.5 * peaks[1], "{peaks:?}");
}

/// A run that starts with the values of another one goes on like it, also if they are
/// those of a moment at which diodes conduct. Half a period later everything is the
/// same with the other sign, so this is done for both pairs of diodes.
#[test]
fn a_run_goes_on_from_the_values_of_another_one() {
    const STATES: [(&str, &str); 4] = [("i_r", "A"), ("i_m", "A"), ("v_c", "V"), ("v_o", "V")];
    let hertz = 1.5 * resonance();
    let load = "resistor(R = {2.3, 'Ohm'})";
    for (periods, sign) in [(20.0, 1.0), (19.5, -1.0)] {
        let signs = [sign, sign, sign, 1.0];
        let read = |run: &mut Run, periods: f64| {
            run.to(periods / hertz);
            STATES.map(|(name, _)| run.value(&format!("b.{name}")))
        };
        let mut long = converter("", &constant(hertz), load, 40.0).start(quick());
        let now = read(&mut long, periods);
        assert!((now[0] - now[1]).abs() > 1.0, "the diodes should conduct: {now:?}");
        let start: Vec<String> = (0..3)
            .map(|k| {
                let ((name, unit), value) = (STATES[k], signs[k] * now[k]);
                format!(", {name} = {{value = {{{value}, '{unit}'}}, priority = priority.high}}")
            })
            .collect();
        let bench = converter(&start.concat(), &constant(hertz), load, now[3]);
        let mut short = bench.start_metered(quick());
        for after in [0.1, 0.4, 1.3, 2.8] {
            let wanted = read(&mut long, periods + after);
            let found = read(&mut short, after);
            for (k, size) in [5.0, 5.0, 200.0, 50.0].into_iter().enumerate() {
                let (found, wanted) = (signs[k] * found[k], wanted[k]);
                assert!((found - wanted).abs() < 1e-4 * size, "{after} {k}: {found} {wanted}");
            }
        }
        audited(&short);
    }
}

#[test]
fn losses_leave_as_heat() {
    let hertz = resonance();
    let mut run =
        converter("", &constant(hertz), "resistor(R = {2.3, 'Ohm'})", 46.0).start_metered(quick());
    let [_, amperes, square, input, output, heat] = means(&mut run, 200.0 / hertz, hertz, 20.0);
    close(heat, input - output, 2e-3);
    // The current behind the transformer is half a sine wave in each half period.
    let behind = amperes * amperes * PI * PI / 8.0;
    close(heat, 0.2 * square + 5e-3 * behind + amperes, 0.01);
    audited(&run);
}

#[test]
fn impossible_values_are_refused() {
    for (values, message) in [
        (", L_m = {0, 'H'}", "L_r and L_m must be greater than 0"),
        (", C_r = {0, 'F'}", "C_r and C_o must be greater than 0 F"),
        (", V_d = {-1, 'V'}", "V_d must be 0 or more"),
    ] {
        let error = refused(&converter(values, &constant(1e5), "resistor(R = {2, 'Ohm'})", 0.0));
        assert!(error.contains(message), "{error}");
    }
}
