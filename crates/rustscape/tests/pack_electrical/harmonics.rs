//! Harmonics of the pulses of converters without losses.

use std::f64::consts::PI;

use rustscape::solver::Settings;

use crate::bench::Bench;
use crate::converters::PERFECT;
use crate::phasor::Complex;

/// Bessel function of the first kind, from its integral. The rule of
/// rectangles is exact here up to rounding.
fn bessel(order: i32, x: f64) -> f64 {
    let angles = (0..64).map(|k| 2.0 * PI * f64::from(k) / 64.0);
    angles.map(|t| (f64::from(order) * t - x * t.sin()).cos()).sum::<f64>() / 64.0
}

const RATIO: i32 = 21;
const DEPTH: f64 = 0.8;
const ORDERS: [i32; 8] = [1, 19, 21, 23, 25, 41, 43, 45];

/// Amplitudes at multiples of 50 Hz in the voltage of phase 1 to the middle of
/// 600 V, and in the voltage between the phases 1 and 2.
fn measured(part: &str) -> Vec<(f64, f64)> {
    let middle = if part == "three_level" { "connect(b.o, top.n);" } else { "" };
    let orders: Vec<String> = ORDERS.iter().map(ToString::to_string).collect();
    let bench = Bench::new(&format!(
        "parameters
           order = [{}];
           w = {{100*pi, 'rad/s'}};
         end
         components
           top = dc_voltage(v0 = {{300, 'V'}});
           low = dc_voltage(v0 = {{300, 'V'}});
           b = {part}(f_sw = {{{}, 'Hz'}}, {PERFECT});
           u = three_phase_sine(amp = {DEPTH});
           split = phase_splitter;
           r1 = resistor(R = {{10, 'Ohm'}});
           r2 = resistor(R = {{10, 'Ohm'}});
           r3 = resistor(R = {{10, 'Ohm'}});
           h = constant_temperature;
         end
         variables
           c1 = {{value = zeros(1, 8)*{{1, 'V*s'}}, priority = priority.high}};
           s1 = {{value = zeros(1, 8)*{{1, 'V*s'}}, priority = priority.high}};
           c2 = {{value = zeros(1, 8)*{{1, 'V*s'}}, priority = priority.high}};
           s2 = {{value = zeros(1, 8)*{{1, 'V*s'}}, priority = priority.high}};
         end
         connections
           connect(u.y, b.u); connect(b.a, split.p); connect(h.B, b.H);
           connect(split.a, r1.p); connect(split.b, r2.p); connect(split.c, r3.p);
           connect(top.p, b.p); connect(low.n, b.n);
           connect(top.n, low.p, r1.n, r2.n, r3.n, *); connect(h.A, *);
           {middle}
         end
         equations
           der(c1) == r1.v*cos(order*w*time);
           der(s1) == r1.v*sin(order*w*time);
           der(c2) == (r1.v - r2.v)*cos(order*w*time);
           der(s2) == (r1.v - r2.v)*sin(order*w*time);
         end",
        orders.join(", "),
        50 * RATIO,
    ));
    let settings =
        Settings { relative_tolerance: 1e-8, absolute_tolerance: 1e-9, ..Settings::default() };
    let mut run = bench.start(settings);
    run.to(0.02);
    let size = |name: &str, k: usize| {
        run.value(&format!("c{name}({k})")).hypot(run.value(&format!("s{name}({k})"))) * 100.0
    };
    (1..=ORDERS.len()).map(|k| (size("1", k), size("2", k))).collect()
}

/// The same amplitudes for pulses from an own comparison with the carrier.
/// `level` gives the voltage for a signal and the carrier between 0 and 1.
fn calculated(level: impl Fn(f64, f64) -> f64) -> Vec<(f64, f64)> {
    let ratio = f64::from(RATIO);
    // Angles are those of the 50 Hz.
    let carrier = |angle: f64| {
        let phase = (ratio * angle / (2.0 * PI)).rem_euclid(1.0);
        1.0 - (1.0 - 2.0 * phase).abs()
    };
    let wave = |shift: f64| {
        let voltage = |angle: f64| level(DEPTH * (angle - shift).sin(), carrier(angle));
        let steps = 40_000;
        let grid = |k: i32| 2.0 * PI * (f64::from(k) + 0.123) / f64::from(steps);
        let mut sums = vec![Complex::default(); ORDERS.len()];
        let mut begin = grid(0);
        let mut add = |from: f64, to: f64, value: f64| {
            for (sum, order) in sums.iter_mut().zip(ORDERS) {
                let n = f64::from(order);
                let real = ((n * to).sin() - (n * from).sin()) / n;
                let imaginary = ((n * to).cos() - (n * from).cos()) / n;
                *sum = *sum + Complex(value * real / PI, value * imaginary / PI);
            }
        };
        for k in 0..steps {
            let (mut low, mut high) = (grid(k), grid(k + 1));
            let (before, after) = (voltage(low), voltage(high));
            if (before - after).abs() < 1e-9 {
                continue;
            }
            for _ in 0..50 {
                let middle = f64::midpoint(low, high);
                if (voltage(middle) - before).abs() < 1e-9 { low = middle } else { high = middle }
            }
            add(begin, low, before);
            begin = low;
        }
        add(begin, grid(steps), voltage(grid(steps)));
        sums
    };
    let (first, second) = (wave(0.0), wave(2.0 * PI / 3.0));
    first.iter().zip(second).map(|(a, b)| (a.size(), (*a - b).size())).collect()
}

fn compare(found: &[(f64, f64)], wanted: &[(f64, f64)]) {
    for ((order, found), wanted) in ORDERS.iter().zip(found).zip(wanted) {
        for (a, b) in [(found.0, wanted.0), (found.1, wanted.1)] {
            assert!((a - b).abs() < 0.03, "order {order}: {a} instead of {b}");
        }
    }
}

#[test]
fn two_levels_have_the_harmonics_of_theory() {
    let found = measured("two_level");
    compare(
        &found,
        &calculated(|u, carrier| if f64::midpoint(1.0, u) > carrier { 300.0 } else { -300.0 }),
    );
    // The double Fourier series of natural sampling, for the order m RATIO + n.
    let theory = |m: i32, n: i32| {
        let angle = f64::from(m + n) * PI / 2.0;
        let size = 4.0 * 300.0 / (f64::from(m) * PI);
        (size * bessel(n, f64::from(m) * PI / 2.0 * DEPTH) * angle.sin()).abs()
    };
    let wanted = [
        DEPTH * 300.0,
        theory(1, -2),
        theory(1, 0),
        theory(1, 2),
        theory(1, 4),
        theory(2, -1),
        theory(2, 1),
        theory(2, 3),
    ];
    for ((order, (found, _)), wanted) in ORDERS.iter().zip(&found).zip(wanted) {
        assert!((found - wanted).abs() < 0.03, "order {order}: {found} instead of {wanted}");
    }
    // Between phases, the carrier itself cancels and the wanted wave grows.
    assert!(found[2].1 < 0.03 && found[2].0 > 200.0, "{found:?}");
    assert!((found[0].1 - 3.0_f64.sqrt() * 240.0).abs() < 0.03);
}

#[test]
fn three_levels_have_smaller_harmonics() {
    let found = measured("three_level");
    let level = |u: f64, carrier: f64| {
        if u > carrier {
            300.0
        } else if u < carrier - 1.0 {
            -300.0
        } else {
            0.0
        }
    };
    compare(&found, &calculated(level));
    let two = measured("two_level");
    assert!((found[0].0 - 240.0).abs() < 0.03 && found[2].0 < 0.6 * two[2].0);
    assert!(found[2].1 < 0.03);
}
