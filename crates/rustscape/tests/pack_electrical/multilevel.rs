//! Modular multilevel converters: levels, ripple, circulating currents and the
//! balance of the cells, against formulas derived here.

// Numbers of cells and of points are small.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::f64::consts::{PI, TAU};

use rustscape::solver::Settings;

use crate::bench::{Bench, Run, balanced, close, stated, text};
use crate::phasor::Complex;

/// Angular frequency of 50 Hz.
const OMEGA: f64 = 100.0 * PI;

fn quick() -> Settings {
    Settings { relative_tolerance: 1e-6, absolute_tolerance: 1e-8, ..Settings::default() }
}

/// An arm of `n` cells of 10 kV in total whose current and share are given:
/// i = `direct` + 150 A cos(w t - 0.6) and d = (1 - 0.8 cos(w t))/2.
fn driven(kind: &str, n: usize, direct: f64, values: &str) -> Bench {
    Bench::new(&format!(
        "components
           i = foundation.signal.sources.sine(amp = {{150, 'A'}}, offset = {{{direct}, 'A'}}, frequency = {{50, 'Hz'}}, shift = pi/2 - 0.6);
           d = foundation.signal.sources.sine(amp = 0.4, offset = 0.5, frequency = {{50, 'Hz'}}, shift = -pi/2);
           s = controlled_current;
           a = {kind}_cell_arm(N = {n}, V_start = {{{}, 'V'}}, {values});
           h = constant_temperature(T0 = {{25, 'degC'}});
         end
         connections
           connect(i.y, s.iT); connect(d.y, a.d);
           connect(s.n, a.p); connect(s.p, a.n, *); connect(a.H, h.B); connect(h.A, *);
         end",
        10e3 / n as f64
    ))
}

/// The direct current with which the arm takes no power in the mean: the mean
/// of (1 - 0.8 cos x)(I + 150 cos(x - 0.6)) is I - 0.8*150 cos(0.6)/2.
fn neutral() -> f64 {
    60.0 * 0.6_f64.cos()
}

/// Integral of the current of that arm times its share since the start.
fn charge(time: f64) -> f64 {
    let x = OMEGA * time;
    let primitive =
        |x: f64| 150.0 * (x - 0.6).sin() - 0.8 * neutral() * x.sin() - 30.0 * (2.0 * x - 0.6).sin();
    (primitive(x) - primitive(0.0)) / (2.0 * OMEGA)
}

#[test]
fn an_arm_with_a_given_current_follows_its_integral() {
    let settings =
        Settings { relative_tolerance: 1e-9, absolute_tolerance: 1e-11, ..Settings::default() };
    for (kind, n, tolerance) in
        [("averaged", 20, 1e-7), ("switching", 4, 3e-4), ("switching", 20, 3e-4)]
    {
        // All cells in series have the capacitance C/N. The side bands of this
        // carrier are far from 50 Hz, also those of 20 cells.
        let bench = driven(kind, n, neutral(), "C = {3, 'mF'}, f_sw = {10, 'kHz'}");
        let mut run = bench.start(if kind == "averaged" { settings.clone() } else { quick() });
        for k in 1..=23 {
            let time = f64::from(k) * 1.7e-3;
            let wanted = 10e3 + n as f64 / 3e-3 * charge(time);
            close(run.to(time).value("a.v_sum"), wanted, tolerance);
        }
    }
}

/// The voltages of all cells.
fn cells(run: &Run, arm: &str, n: usize) -> Vec<f64> {
    (1..=n).map(|k| run.value(&format!("{arm}.v_cell({k})"))).collect()
}

fn spread(voltages: &[f64]) -> f64 {
    let least = voltages.iter().copied().fold(f64::INFINITY, f64::min);
    voltages.iter().copied().fold(f64::NEG_INFINITY, f64::max) - least
}

/// Between two moments of sorting, a cell changes by at most the charge of the
/// largest current over that time. Sorting before each such change never lets
/// the spread grow beyond this.
#[test]
fn cells_that_start_unequal_come_together_and_stay() {
    for (n, pulses) in [(5, "carrier"), (12, "carrier"), (20, "carrier"), (12, "nearest")] {
        let mean = 10e3 / n as f64;
        let start: Vec<f64> =
            (0..n).map(|k| mean - 150.0 + 300.0 * k as f64 / (n - 1) as f64).collect();
        let list = start.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
        let values = |balance: &str| {
            format!(
                "C = {{3, 'mF'}}, pulses = cell_pulses.{pulses}, balance = cell_balance.{balance}, \
                 v_cell.value = {{[{list}], 'V'}}"
            )
        };
        let largest = 150.0 + neutral();
        let band = largest / (2e3 * 3e-3);
        let mut run = driven("switching", n, neutral(), &values("sorted")).start(quick());
        run.to(1e-6);
        close(spread(&cells(&run, "a", n)), 300.0, 1e-3);
        for k in 200..800 {
            let found = spread(&cells(run.to(f64::from(k) * 0.1e-3), "a", n));
            assert!(found <= 1.001 * band, "{n} cells: {found} V at {k}, not {band} V");
        }
        // The same cells without sorting drift apart.
        let mut run = driven("switching", n, neutral(), &values("fixed")).start(quick());
        let found = spread(&cells(run.to(80e-3), "a", n));
        assert!(found > 10.0 * band, "{n} cells: only {found} V");
    }
}

/// One leg with cells that hardly change their voltage, between 5 kV and -5 kV.
fn stiff_leg(n: usize, signal: &str, values: &str) -> Bench {
    Bench::new(&format!(
        "components
           top = dc_voltage(v0 = {{5, 'kV'}});
           low = dc_voltage(v0 = {{5, 'kV'}});
           u = foundation.signal.sources.{signal};
           b = multilevel_leg(N = {n}, C = {{1000, 'F'}}, V_start = {{{}, 'V'}}, f_sw = {{1, 'kHz'}}, {values});
           r = resistor(R = {{1, 'MOhm'}});
           h = constant_temperature(T0 = {{25, 'degC'}});
         end
         connections
           connect(u.y, b.u); connect(top.p, b.p); connect(low.n, b.n); connect(top.n, low.p, r.n, *);
           connect(b.a, r.p); connect(b.H, h.B); connect(h.A, *);
         end",
        10e3 / n as f64
    ))
}

/// Without a current in the phase, its voltage is half of what the lower arm has
/// more than the upper one. Each arm is compared with its own N carriers here.
#[test]
fn the_phase_has_as_many_levels_as_it_should() {
    for (n, pulses, doubled) in [
        (4, "carrier", false),
        (4, "carrier", true),
        (5, "carrier", true),
        (4, "nearest", false),
        (20, "nearest", false),
    ] {
        let signal = "sine(amp = 0.97, frequency = {50, 'Hz'})";
        let values = format!("pulses = cell_pulses.{pulses}, doubled = {doubled}");
        let mut run = stiff_leg(n, signal, &values).start(quick());
        let triangle = |time: f64, shift: f64| {
            let phase = (1e3 * time + shift).fract();
            if phase < 0.5 { 2.0 * phase } else { 2.0 - 2.0 * phase }
        };
        let inserted = |share: f64, carrier: f64| {
            if pulses == "nearest" {
                return (n as f64 * share).round();
            }
            (0..n).filter(|j| n as f64 * share > *j as f64 + carrier).count() as f64
        };
        // A level of the phase is half a cell.
        let step = 10e3 / n as f64 / 2.0;
        let mut levels = Vec::new();
        for k in 0..1000 {
            let time = (f64::from(k) + 0.37) * 20e-3 / 1000.0;
            let u = 0.97 * (OMEGA * time).sin();
            let upper = inserted((1.0 - u) / 2.0, triangle(time, 0.0));
            let lower =
                inserted(f64::midpoint(1.0, u), triangle(time, if doubled { 0.0 } else { 0.5 }));
            let found = run.to(time).value("r.v");
            let wanted = (lower - upper) * step;
            assert!((found - wanted).abs() < 2e-3 * step, "{found} V, not {wanted} V at {time} s");
            levels.push((found / step).round() as i64);
        }
        levels.sort_unstable();
        levels.dedup();
        assert_eq!(levels.len(), if doubled { 2 * n + 1 } else { n + 1 }, "{levels:?}");
    }
}

#[test]
fn a_signal_that_only_touches_its_carrier_inserts_nothing() {
    for (signal, wanted) in [(-1.0, -5e3), (1.0, 5e3), (0.0, 0.0), (1.4, 5e3), (-1.4, -5e3)] {
        for doubled in [false, true] {
            let signal = format!("constant(c = {signal})");
            let values = format!("doubled = {doubled}, balance = cell_balance.fixed");
            let mut run = stiff_leg(4, &signal, &values).start(quick());
            for time in [0.23e-3, 1.71e-3, 3.1e-3] {
                let found = run.to(time).value("r.v");
                assert!((found - wanted).abs() < 1.0, "{signal}: {found} V, not {wanted} V");
            }
        }
    }
}

/// Without a carrier, both arms of a leg can ask for a whole number and a half at
/// once, as five cells do without a signal. One of them has to round up, or the
/// direct voltage and the cells differ by a whole cell and only the coils limit
/// the current. Rounding of the shares must not decide either.
#[test]
fn a_leg_without_a_carrier_always_inserts_as_many_cells_as_an_arm_has() {
    for (n, signals) in [(1, &[0.0][..]), (5, &[0.0, 0.4, -0.8]), (10, &[0.1, 0.3, -0.5, 0.9])] {
        for u in signals {
            let values = "pulses = cell_pulses.nearest";
            let mut run = stiff_leg(n, &format!("constant(c = {u})"), values).start(quick());
            run.to(2.3e-3);
            let [upper, lower] = ["upper", "lower"].map(|arm| run.value(&format!("b.{arm}.count")));
            close(upper + lower, n as f64, 1e-12);
            let current = run.value("b.i_c");
            assert!(current.abs() < 0.1, "{n} cells at {u}: {current} A circulate");
            // The phase is as close to its signal as the cells allow.
            let miss = run.value("r.v") - 5e3 * u;
            assert!(miss.abs() < 1.001 * 10e3 / n as f64 / 2.0, "{n} cells at {u}: {miss} V");
        }
    }
}

/// A converter between 5 kV and -5 kV with a load in star connection, and what it
/// is made of.
#[derive(Clone, Copy)]
struct Plant {
    n: f64,
    /// Capacitance of a cell
    c: f64,
    /// Inductance and resistance of the coil of an arm
    coil: f64,
    wire: f64,
    /// Amplitude of the signals
    m: f64,
    /// Resistance and inductance of a phase of the load
    r: f64,
    l: f64,
}

/// At 50 Hz, its circulating current is not far from resonance.
const USUAL: Plant = Plant { n: 10.0, c: 3e-3, coil: 8e-3, wire: 0.5, m: 0.9, r: 14.0, l: 12e-3 };

impl Plant {
    fn bench(&self, model: &str, values: &str) -> Bench {
        Bench::new(&format!(
            "components
               top = dc_voltage(v0 = {{5, 'kV'}});
               low = dc_voltage(v0 = {{5, 'kV'}});
               u = three_phase_sine(amp = {}, shift = {{90, 'deg'}});
               b = modular_multilevel(model = fidelity.{model}, N = {}, V_start = {{{}, 'V'}}, C = {{{}, 'F'}}, L_arm = {{{}, 'H'}}, R_arm = {{{}, 'Ohm'}}{values});
               load = three_phase_star_load(R = {{{}, 'Ohm'}}, L = {{{}, 'H'}});
               h = constant_temperature(T0 = {{25, 'degC'}});
             end
             variables
               e_in = {{value = {{0, 'J'}}, priority = priority.high}};
               e_out = {{value = {{0, 'J'}}, priority = priority.high}};
               heat = {{value = {{0, 'J'}}, priority = priority.high}};
             end
             connections
               connect(u.y, b.u); connect(top.p, b.p); connect(low.n, b.n); connect(top.n, low.p, *);
               connect(b.a, load.p); connect(b.H, h.B); connect(h.A, *);
             end
             equations
               der(e_in) == -top.v*top.i - low.v*low.i;
               der(e_out) == sum(load.V .* load.I);
               der(heat) == -h.Q;
             end",
            self.m,
            self.n,
            10e3 / self.n,
            self.c,
            self.coil,
            self.wire,
            self.r,
            self.l
        ))
    }

    /// The steady state of the averages by harmonic balance. With x = w t, the
    /// signal M cos(x), and V for the voltages of all cells of an arm together:
    /// both arms of a leg have the same V half a period apart, so their sum
    /// contains only even harmonics and their difference only odd ones. The upper
    /// arm carries I0 + Re(I2 e^2jx) + Re(Ia e^jx)/2. Harmonics of V above the
    /// third and of the current above the second are left out.
    fn steady(&self) -> Steady {
        let Self { n, c, coil, m, .. } = *self;
        let wire = self.wire + n * 4e-3;
        let real = |x: f64| Complex(x, 0.0);
        let half = real(0.5);
        // What one ampere that enters all capacitors does to V at harmonic h
        let lift = |h: f64| real(n / c) / Complex(0.0, h * OMEGA);
        let phase = Complex(self.r + wire / 2.0, OMEGA * (self.l + coil / 2.0));
        let mut ia = real(0.0);
        let mut i2 = real(0.0);
        let mut v = [10e3, 0.0, 0.0, 0.0].map(real);
        let mut i0 = 0.0;
        for _ in 0..200 {
            // No power enters in the mean.
            i0 = m / 4.0 * ia.0;
            // Harmonics of (1 - M cos x)/2 times the current
            v[1] = lift(1.0) * half * (half * ia - real(m * i0) - real(m / 2.0) * i2);
            v[2] = lift(2.0) * half * (i2 - real(m / 4.0) * ia);
            v[3] = lift(3.0) * half * (-(real(m / 2.0) * i2));
            // Both arms and both coils together have the direct voltage.
            v[0] = real(10e3 - 2.0 * wire * i0 + m / 2.0 * v[1].0);
            // The parts of the second harmonic that do not contain i2 drive it. What
            // does contain it acts as an impedance, and the sum converges quickly.
            let own =
                lift(1.0) * real(m * m / 8.0) + lift(2.0) * half + lift(3.0) * real(m * m / 8.0);
            let sum = v[2] - real(m / 2.0) * (v[1] + v[3]);
            let path = Complex(2.0 * wire, 4.0 * OMEGA * coil);
            i2 = (own * i2 - sum) / (path + own);
            // Half of what the lower arm has more than the upper one
            let output = half * (real(m) * (v[0] + half * v[2]) - v[1]);
            ia = output / phase;
        }
        Steady { ia, i0, i2, v }
    }
}

struct Steady {
    /// Current of the phase
    ia: Complex,
    /// Direct current of a leg
    i0: f64,
    /// Current that circulates with twice the frequency
    i2: Complex,
    /// Harmonics of the voltages of all cells of the upper arm
    v: [Complex; 4],
}

impl Steady {
    /// The same voltages at an angle
    fn arm(&self, x: f64) -> f64 {
        (0..4)
            .map(|h| {
                let Complex(re, im) = self.v[h];
                let x = h as f64 * x;
                re * x.cos() - im * x.sin()
            })
            .sum()
    }
}

impl Plant {
    /// Begins a run close to the steady state, which only saves time.
    fn start(&self, model: &str, values: &str, metered: bool) -> Run {
        let bench = self.bench(model, values);
        let mut run = if metered { bench.start_metered(quick()) } else { bench.start(quick()) };
        let steady = self.steady();
        for (k, leg) in ["a", "b", "c"].into_iter().enumerate() {
            let x = -TAU / 3.0 * k as f64;
            let at = |size: Complex, h: f64| (size * Complex::polar(1.0, h * x)).0;
            let (phase, leg_current) = (at(steady.ia, 1.0), steady.i0 + at(steady.i2, 2.0));
            let mut set = |name: &str, value: f64| {
                run.simulator.set_initial(name, value).unwrap();
            };
            set(&format!("load.I_L({})", k + 1), phase);
            set(&format!("b.leg_{leg}.coil_u.i"), leg_current + phase / 2.0);
            set(&format!("b.leg_{leg}.coil_l.i"), leg_current - phase / 2.0);
            for (arm, x) in [("upper", x), ("lower", x + PI)] {
                if model == "averaged" {
                    set(&format!("b.leg_{leg}.{arm}.v_all"), steady.arm(x));
                    continue;
                }
                for cell in 1..=self.n as usize {
                    set(&format!("b.leg_{leg}.{arm}.v_cell({cell})"), steady.arm(x) / self.n);
                }
            }
        }
        run
    }
}

/// Number of points in which a period is read.
const POINTS: u32 = 200;

/// Values over the period that starts at `from`.
fn period<const K: usize>(run: &mut Run, from: f64, names: [&str; K]) -> Vec<[f64; K]> {
    (0..POINTS)
        .map(|k| {
            run.to(from + 20e-3 * f64::from(k) / f64::from(POINTS));
            names.map(|name| run.value(name))
        })
        .collect()
}

/// The harmonic `h` of values over a period, as the size and angle of a cosine.
fn harmonic(values: impl Iterator<Item = f64>, h: f64) -> Complex {
    let scale = 2.0 / f64::from(POINTS);
    values.enumerate().fold(Complex(0.0, 0.0), |sum, (k, value)| {
        sum + Complex::polar(scale * value, -h * TAU * k as f64 / f64::from(POINTS))
    })
}

/// Difference between the largest and the smallest energy of an arm.
fn ripple(plant: &Plant, voltages: impl Iterator<Item = f64>) -> f64 {
    spread(&voltages.map(|v| plant.c * v * v / (2.0 * plant.n)).collect::<Vec<_>>())
}

const ARM: [&str; 3] = ["load.I(1)", "b.leg_a.i_c", "b.leg_a.upper.v_sum"];

/// The closed form for an arm without other circulating currents. At the voltage V, its power is
/// (V I/4)(1 - M cos x)(M cos(phi)/2 + cos(x - phi)), which changes its sign
/// twice in a period, where the second bracket is zero.
#[test]
fn the_energy_of_an_arm_swings_as_it_should() {
    for (l, m) in [(12e-3, 0.9), (40e-3, 0.7)] {
        // Large coils and capacitors leave little current to circulate.
        let plant = Plant { c: 12e-3, coil: 30e-3, l, m, ..USUAL };
        let phase = Complex(plant.r + 0.27, OMEGA * (l + 15e-3));
        let (peak, phi) = (m * 5e3 / phase.size(), phase.angle());
        let wanted = 10e3 * peak / (2.0 * OMEGA) * (1.0 - (m * phi.cos() / 2.0).powi(2)).powf(1.5);
        // The same from the sum over small parts of a period
        let power = |x: f64| {
            10e3 * peak / 4.0 * (1.0 - m * x.cos()) * (m * phi.cos() / 2.0 + (x - phi).cos())
        };
        let mut energy = 0.0;
        let parts = 20_000;
        let sums = (0..parts).map(|k| {
            energy +=
                power(TAU * (f64::from(k) + 0.5) / f64::from(parts)) * 20e-3 / f64::from(parts);
            energy
        });
        close(spread(&sums.collect::<Vec<_>>()), wanted, 1e-6);

        // The pulses take longer, so one load is enough for them.
        for model in if m > 0.8 { &["averaged", "switching"][..] } else { &["averaged"] } {
            let mut run = plant.start(model, "", false);
            let [early, found] = [0.06, 0.1]
                .map(|from| ripple(&plant, period(&mut run, from, ARM).iter().map(|x| x[2])));
            close(early, found, 3e-3);
            close(found, wanted, 0.03);
        }
    }
}

/// Near its resonance, the current with twice the frequency is as large as the
/// direct one, and changes the ripple.
#[test]
fn the_current_that_circulates_agrees_with_its_harmonics() {
    for plant in [USUAL, Plant { m: 0.6, l: 40e-3, ..USUAL }, Plant { c: 6e-3, n: 20.0, ..USUAL }] {
        let wanted = plant.steady();
        // From rest, as the formulas must not help here.
        let mut run = plant.bench("averaged", "").start(quick());
        let found = period(&mut run, 0.3, ARM);
        let ia = harmonic(found.iter().map(|x| x[0]), 1.0);
        let i0 = found.iter().map(|x| x[1]).sum::<f64>() / f64::from(POINTS);
        let i2 = harmonic(found.iter().map(|x| x[1]), 2.0);
        let i1 = harmonic(found.iter().map(|x| x[1]), 1.0);
        let swing = ripple(&plant, found.iter().map(|x| x[2]));
        let wanted_swing =
            ripple(&plant, (0..POINTS).map(|k| wanted.arm(TAU * f64::from(k) / f64::from(POINTS))));
        assert!((ia - wanted.ia).size() < 0.01 * wanted.ia.size());
        close(i0, wanted.i0, 0.01);
        assert!((i2 - wanted.i2).size() < 0.03 * wanted.i2.size());
        assert!(i1.size() < 1e-3 * i0, "both arms share the current of the phase");
        close(swing, wanted_swing, 0.03);
    }
}

#[test]
fn averages_and_pulses_give_the_same_converter() {
    for (plant, values) in [
        (USUAL, ""),
        (USUAL, ", doubled = true"),
        (Plant { n: 20.0, c: 6e-3, ..USUAL }, ", pulses = cell_pulses.nearest"),
    ] {
        let [smooth, pulsed] = ["averaged", "switching"].map(|model| {
            let mut run = plant.start(model, values, false);
            period(&mut run, 0.04, ARM)
        });
        let size =
            |values: &[[f64; 3]], name: usize, h: f64| harmonic(values.iter().map(|x| x[name]), h);
        for (name, h) in [(0, 1.0), (1, 2.0), (2, 1.0), (2, 2.0)] {
            let (smooth, pulsed) = (size(&smooth, name, h), size(&pulsed, name, h));
            assert!((smooth - pulsed).size() < 0.02 * smooth.size(), "{smooth:?}, {pulsed:?}");
        }
        for (smooth, pulsed) in smooth.iter().zip(&pulsed) {
            close(pulsed[2], smooth[2], 0.01);
        }
    }
}

/// The energy of all capacitors and coils of a converter.
fn stored(run: &Run, plant: &Plant) -> f64 {
    let arms = ["a", "b", "c"].into_iter().flat_map(|leg| {
        [("upper", "coil_u"), ("lower", "coil_l")]
            .map(|(arm, coil)| (format!("b.leg_{leg}.{arm}"), format!("b.leg_{leg}.{coil}.i")))
    });
    arms.map(|(arm, coil)| {
        let squares: f64 = cells(run, &arm, plant.n as usize).iter().map(|v| v * v).sum();
        plant.c * squares / 2.0 + plant.coil * run.value(&coil).powi(2) / 2.0
    })
    .sum()
}

#[test]
fn what_enters_is_what_leaves_and_the_heat() {
    let plant = Plant { n: 6.0, c: 2e-3, ..USUAL };
    let mut run = plant.start("switching", "", true);
    let state = |run: &Run| {
        let load = run.three("load.I").map(|i| plant.l * i * i / 2.0).iter().sum::<f64>();
        (["e_in", "e_out", "heat"].map(|name| run.value(name)), stored(run, &plant), load)
    };
    let (before, stored_before, _) = state(run.to(40e-3));
    let (after, stored_after, _) = state(run.to(80e-3));
    run.energy();
    let [input, output, heat] = [0, 1, 2].map(|k| after[k] - before[k]);
    let missing = input - output - heat - (stored_after - stored_before);
    assert!(missing.abs() < 1e-6 * input, "{missing} J of {input} J");
    // By hand: each arm has the direct current, half of that of the phase and the
    // circulating one in 0.5 Ohm and six devices.
    let steady = plant.steady();
    let square =
        steady.i0.powi(2) + steady.ia.size().powi(2) / 8.0 + steady.i2.size().powi(2) / 2.0;
    close(heat, 6.0 * (0.5 + 6.0 * 4e-3) * square * 40e-3, 0.01);
    close(output, 1.5 * 14.0 * steady.ia.size().powi(2) * 40e-3, 0.01);
}

#[test]
fn arms_say_what_they_store_and_lose() {
    for (kind, names) in [
        ("averaged", vec!["a.v_all".to_owned()]),
        ("switching", (1..=4).map(|k| format!("a.v_cell({k})")).collect()),
    ] {
        let bench = driven(kind, 4, neutral(), "C = {3, 'mF'}, f_sw = {1, 'kHz'}");
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        // One capacitor for all has C/4.
        let c = if kind == "averaged" { 3e-3 / 4.0 } else { 3e-3 };
        stated(
            || bench.audit().source("s"),
            "a",
            |audit| {
                audit
                    .stores("a", &names, move |v| c * v.iter().map(|v| v * v).sum::<f64>() / 2.0)
                    .dissipates("a", &["a.i"], |i| 4.0 * 4e-3 * i[0] * i[0])
            },
            0.02,
        );
    }
    balanced(&USUAL.bench("averaged", "").audit().source("top").source("low"), 0.02);
}

/// Active rectifier: the grid charges a capacitor that has no ground, as the
/// signals lag behind the grid.
#[test]
fn a_direct_voltage_needs_no_ground() {
    let end = |model: &str| {
        let bench = Bench::new(&format!(
            "components
               s = foundation.electrical.sources.three_phase_voltage(amp = {{4.5, 'kV'}});
               g = electrical.networks.line(len = {{1, 'km'}}, X = {{1, 'Ohm/km'}}, B = {{0, '1/(Ohm*km)'}});
               b = modular_multilevel(model = fidelity.{model}, N = 5, V_start = {{2, 'kV'}}, C = {{2, 'mF'}});
               u = three_phase_sine(amp = 0.9, shift = {{-10, 'deg'}});
               c = capacitor(c = {{1, 'mF'}}, vc = {{value = {{10, 'kV'}}, priority = priority.high}});
               r = resistor(R = {{100, 'Ohm'}});
               h = constant_temperature(T0 = {{25, 'degC'}});
             end
             connections
               connect(u.y, b.u); connect(s.p, g.p); connect(g.n, b.a); connect(s.n, *);
               connect(c.p, b.p, r.p); connect(c.n, b.n, r.n); connect(h.A, *); connect(h.B, b.H);
             end"
        ));
        let mut run = bench.start_metered(quick());
        run.to(20e-3).energy();
        ["c.vc", "b.leg_a.i_c", "g.I(1)", "b.leg_b.lower.v_sum"].map(|name| run.value(name))
    };
    let (smooth, pulsed) = (end("averaged"), end("switching"));
    assert!(smooth[0] > 10.05e3, "{smooth:?}");
    for (smooth, pulsed) in smooth.into_iter().zip(pulsed) {
        close(pulsed, smooth, 0.03);
    }
}

#[test]
fn wrong_values_are_refused() {
    let error = |values: &str| {
        let bench = Bench::attempt(&format!(
            "components
               s = dc_voltage(v0 = {{10, 'kV'}});
               b = multilevel_leg({values});
               r = resistor(R = {{100, 'Ohm'}});
               h = constant_temperature;
             end
             connections
               connect(h.B, b.H); connect(h.A, *);
               connect(s.p, b.p); connect(b.a, r.p); connect(s.n, b.n, r.n, *);
             end"
        ));
        bench.map_or_else(
            |message| message,
            |bench| {
                let options = rustscape::compiler::Options::default();
                let compiled = rustscape::compiler::compile(&bench.model, &options);
                compiled.map_or_else(|errors| text(&errors), |_| String::new())
            },
        )
    };
    assert_eq!(error(""), "");
    for (values, wanted) in [
        ("N = 0", "N must be a whole number of 1 or more"),
        ("N = 2.5", "N must be a whole number of 1 or more"),
        ("C = {0, 'F'}", "C must be greater than 0 F"),
        ("R_on = {-1, 'Ohm'}", "R_on must be 0 Ohm or more"),
        ("f_sw = {0, 'Hz'}", "f_sw must be greater than 0 Hz"),
        ("shift = 1", "shift must be 0 or more and less than 1"),
        ("L_arm = {0, 'H'}", "L must be greater than 0 H"),
        ("R_arm = {-1, 'Ohm'}", "R must be 0 Ohm or more"),
        ("model = fidelity.detailed", "model must be averaged or switching"),
    ] {
        let found = error(values);
        assert!(found.contains(wanted), "`{values}`: {found}");
    }
    let bench = driven("switching", 4, 0.0, "threshold = 1");
    let found =
        rustscape::compiler::compile(&bench.model, &rustscape::compiler::Options::default());
    let found = found.map_or_else(|errors| text(&errors), |_| String::new());
    assert!(found.contains("threshold must be greater than 0 and less than 1"), "{found}");
}
