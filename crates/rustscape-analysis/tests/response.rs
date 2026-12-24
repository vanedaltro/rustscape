//! Frequency responses, poles and zeros against closed forms.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use std::f64::consts::TAU;
use std::time::Instant;

use common::{close, experiment, near, q, single, text};
use rustscape_analysis::{Complex, Linear, linearise, logarithmic, operating_point};
use rustscape_ir::{Expr, Model};

fn linear(model: &Model, inputs: &[&str], outputs: &[&str]) -> Linear {
    let point = operating_point(&experiment(model, &[]));
    let point = point.unwrap_or_else(|errors| panic!("{}", text(&errors)));
    linearise(&point.run, inputs, outputs).unwrap()
}

/// A resistor in series with a capacitor.
fn filter(r: f64, c: f64) -> Model {
    single(move |b| {
        let u = b.input("u", "V", q(0.0, "V"))?;
        let v = b.variable("v", "V")?;
        b.equation(q(r, "Ohm") * q(c, "F") * v.der(), u - &v)
    })
}

#[test]
fn a_filter_loses_three_decibels_at_its_corner() {
    let (r, c) = (2200.0, 1e-7);
    let corner = 1.0 / (TAU * r * c);
    let response = linear(&filter(r, c), &["u"], &["v"]);
    let response = response.frequency_response(&[0.0, corner, 1e3 * corner]).unwrap();
    let gain = response.gain_db(0, 0);
    close(gain[0], 0.0, 1e-12);
    close(gain[1], -3.0103, 1e-4);
    close(gain[2], -60.0, 1e-5);
    close(response.phase(0, 0)[1], -45.0, 1e-9);
    assert_eq!(response.gain(1, 0), []);
}

#[test]
fn a_resonant_circuit_matches_its_closed_form() {
    let (r, l, c) = (10.0, 1e-3, 1e-6);
    let model = single(|b| {
        let u = b.input("u", "V", q(0.0, "V"))?;
        let (i, v) = (b.variable("i", "A")?, b.variable("v", "V")?);
        b.equation(u, q(r, "Ohm") * &i + q(l, "H") * i.der() + &v)?;
        b.equation(i, q(c, "F") * v.der())
    });
    let linear = linear(&model, &["u"], &["v", "i"]);
    let frequencies = logarithmic(10.0, 1e6, 50);
    assert_eq!((frequencies[0], *frequencies.last().unwrap()), (10.0, 1e6));
    let response = linear.frequency_response(&frequencies).unwrap();
    let (gain, phase) = (response.gain(0, 0), response.phase(0, 0));
    let mut last = 0.0;
    for (k, frequency) in frequencies.iter().enumerate() {
        let w = TAU * frequency;
        let (re, im) = (1.0 - w * w * l * c, w * r * c);
        near(gain[k], re.hypot(im).recip(), 1e-11);
        close(phase[k], -im.atan2(re).to_degrees(), 1e-8);
        assert!(phase[k] < last && phase[k] > -180.0);
        last = phase[k];
    }
    let (middle, width) = (-r / (2.0 * l), (1.0 / (l * c) - (r / (2.0 * l)).powi(2)).sqrt());
    let poles = linear.poles().unwrap();
    near(poles[0].re, middle, 1e-12);
    near(poles[0].im, -width, 1e-12);
    assert_eq!(poles[1], poles[0].conj());
    // The current has a zero at rest, the voltage has none.
    let zeros = linear.zeros(1, 0).unwrap();
    assert_eq!(zeros.len(), 1);
    close(zeros[0].abs(), 0.0, 1e-9);
    assert_eq!(linear.zeros(0, 0).unwrap(), []);
}

/// A chain of filters that do not load each other, with these time constants.
fn chain(times: &[f64]) -> Model {
    single(|b| {
        let mut before = b.input("u", "V", q(0.0, "V"))?;
        for (k, time) in times.iter().enumerate() {
            let v = b.variable(&format!("v{}", k + 1), "V")?;
            b.equation(q(*time, "s") * v.der(), before - &v)?;
            before = v;
        }
        Ok(())
    })
}

#[test]
fn phase_is_followed_over_several_turns() {
    let linear = linear(&chain(&[1.0; 9]), &["u"], &["v9"]);
    let phase = linear.frequency_response(&logarithmic(1e-3, 1e3, 20)).unwrap().phase(0, 0);
    close(*phase.last().unwrap(), -9.0 * (TAU * 1e3).atan().to_degrees(), 1e-6);
    let poles = linear.poles().unwrap();
    assert!(poles.iter().all(|pole| *pole == Complex::from(-1.0)), "{poles:?}");
}

#[test]
fn poles_far_apart_are_right() {
    // A ladder of resistors and capacitors whose parts load each other. The
    // product of all poles is known exactly, and the slowest one closely.
    let model = single(|b| {
        let mut before = b.input("u", "V", q(0.0, "V"))?;
        let mut flows = Vec::new();
        let sizes = [(1.0, 1.0), (1e3, 1e-9), (1e-3, 1e-12), (1e6, 1e-3)];
        let mut nodes = Vec::new();
        for (k, (r, _)) in sizes.iter().enumerate() {
            let v = b.variable(&format!("v{}", k + 1), "V")?;
            let i = b.variable(&format!("i{}", k + 1), "A")?;
            b.equation(q(*r, "Ohm") * &i, before - &v)?;
            before = v.clone();
            nodes.push(v);
            flows.push(i);
        }
        flows.push(q(0.0, "A"));
        for (k, (_, c)) in sizes.iter().enumerate() {
            b.equation(q(*c, "F") * nodes[k].der(), &flows[k] - &flows[k + 1])?;
        }
        Ok(())
    });
    let poles = linear(&model, &["u"], &["v4"]).poles().unwrap();
    assert!(poles.iter().all(|pole| pole.im == 0.0 && pole.re < 0.0), "{poles:?}");
    let product: f64 = poles.iter().map(|pole| pole.re).product();
    // The product of all time constants R C.
    let wanted: f64 = 1.0 / (1.0 * 1e-6 * 1e-15 * 1e3);
    near(product, wanted, 1e-12);
    assert!(poles[3].re / poles[0].re > 1e17);
    // Both slow parts load each other: 1000 s^2 + (1001.001 + 0.001) s + 1 with
    // the sums of resistances up to the last capacitor.
    let far: f64 = 1e6 + 1e3 + 1e-3;
    let (sum, product) = (1.0 + (far + 1.0) * 1e-3, far * 1e-3);
    let slow = -2.0 / (sum + (sum * sum - 4.0 * product).sqrt());
    near(poles[0].re, slow, 1e-6);
}

#[test]
fn zeros_are_found() {
    // y = 3 x1 + x2 of x'' + 2 x' + 5 x = u: a zero at -3. The other output
    // adds u itself: s^2 + 2 s + 5 + s + 3.
    let model = single(|b| {
        let u = b.input("u", "1", 0.0)?;
        let one = q(1.0, "s");
        let (x, v) = (b.variable("x", "1")?, b.variable("v", "1")?);
        let (y, z) = (b.variable("y", "1")?, b.variable("z", "1")?);
        b.equation(&one * x.der(), &v)?;
        b.equation(one * v.der(), &u - 2.0 * &v - 5.0 * &x)?;
        b.equation(&y, 3.0 * x + v)?;
        b.equation(z, y + u)
    });
    let linear = linear(&model, &["u"], &["y", "z"]);
    let zeros = linear.zeros(0, 0).unwrap();
    assert_eq!(zeros.len(), 1);
    near(zeros[0].re, -3.0, 1e-14);
    let zeros = linear.zeros(1, 0).unwrap();
    assert_eq!(zeros.len(), 2);
    near(zeros[0].re, -1.5, 1e-14);
    near(zeros[1].im, (8.0_f64 - 2.25).sqrt(), 1e-14);
}

#[test]
fn a_long_ladder_is_solved_quickly() {
    // 5,000 sections with a voltage and a current each.
    let count = 5000;
    let (r, c) = (1.0, 1e-9);
    let model = single(|b| {
        let mut before = b.input("u", "V", q(0.0, "V"))?;
        let mut last: Option<(Expr, Expr)> = None;
        for k in 0..count {
            let v = b.variable(&format!("v{k}"), "V")?;
            let i = b.variable(&format!("i{k}"), "A")?;
            b.equation(q(r, "Ohm") * &i, before - &v)?;
            if let Some((v, own)) = last {
                b.equation(q(c, "F") * v.der(), own - &i)?;
            }
            before = v.clone();
            last = Some((v, i));
        }
        let (v, i) = last.unwrap();
        b.equation(q(c, "F") * v.der(), i)
    });
    let last = format!("v{}", count - 1);
    let begin = Instant::now();
    let linear = linear(&model, &["u"], &[&last, "i0"]);
    assert_eq!(linear.variables.len(), 2 * count);
    let prepared = begin.elapsed();
    let frequencies = logarithmic(0.1, 1e5, 10);
    let begin = Instant::now();
    let response = linear.frequency_response(&frequencies).unwrap();
    let solved = begin.elapsed();
    println!("prepared in {prepared:?}, {} frequencies in {solved:?}", frequencies.len());
    assert!(solved.as_secs_f64() < 20.0, "{solved:?}");
    // From the open end back to the source, one part after another. Numbers
    // are kept within range by dividing them by their size.
    for (k, frequency) in frequencies.iter().enumerate() {
        let z = Complex::new(0.0, TAU * frequency * r * c);
        let (mut v, mut i) = (Complex::from(1.0), z);
        let mut scale = 0.0;
        for _ in 0..count {
            // Across one resistor, and into the next capacitor.
            v += i;
            let size = v.abs();
            scale += size.ln();
            (v, i) = (v / Complex::from(size), i / Complex::from(size));
            i += v * z;
        }
        near(response.gain(0, 0)[k], (-scale).exp(), 1e-7);
    }
}

#[test]
fn unbounded_and_impossible_frequencies_are_explained() {
    let model = single(|b| {
        let u = b.input("u", "1", 0.0)?;
        let x = b.variable("x", "1")?;
        b.equation(q(1.0, "s") * x.der(), u)
    });
    let linear = linear(&model, &["u"], &["x"]);
    let message = text(&linear.frequency_response(&[1.0, 0.0]).unwrap_err());
    assert!(message.contains("unbounded") && message.contains("`x`"), "{message}");
    assert!(linear.frequency_response(&[-1.0]).is_err());
    assert!(linear.frequency_response(&[f64::NAN]).is_err());
    assert_eq!(linear.poles().unwrap(), [Complex::from(0.0)]);
    assert_eq!(logarithmic(0.0, 1.0, 10), Vec::<f64>::new());
    assert_eq!(logarithmic(5.0, 1.0, 10), Vec::<f64>::new());
    // The ratio is infinite, or the list would fill the memory.
    assert_eq!(logarithmic(1e-300, 1e300, 10), Vec::<f64>::new());
    assert_eq!(logarithmic(1.0, 1e100, u32::MAX), Vec::<f64>::new());
}

#[test]
fn a_chain_has_no_zeros_however_weak_it_is() {
    // Time constants of very different size, in an order that mixes them.
    let times: Vec<f64> = (0..30).map(|k| 10.0_f64.powi(k % 5 - 2)).collect();
    assert_eq!(linear(&chain(&times), &["u"], &["v30"]).zeros(0, 0).unwrap(), []);
    // A weak influence is not rounding.
    let model = single(|b| {
        let u = b.input("u", "V", q(0.0, "V"))?;
        let (fast, slow) = (b.variable("fast", "V")?, b.variable("slow", "V")?);
        b.equation(q(1e-12, "s") * fast.der(), 1e-15 * &slow - &fast)?;
        b.equation(q(1.0, "s") * slow.der(), u - &slow)
    });
    assert_eq!(linear(&model, &["u"], &["fast"]).zeros(0, 0).unwrap(), []);
}

#[test]
fn poles_of_long_ladders_with_mixed_values_are_right() {
    for count in [90, 130] {
        let ohms = |k: i32| 10.0_f64.powi(k * 7 % 10 - 3);
        let farads = |k: i32| 10.0_f64.powi(-(k * 3 % 10) - 3);
        let model = single(|b| {
            let mut before = b.input("u", "V", q(0.0, "V"))?;
            let mut last: Option<(Expr, Expr, i32)> = None;
            for k in 0..count {
                let v = b.variable(&format!("v{k}"), "V")?;
                let i = b.variable(&format!("i{k}"), "A")?;
                b.equation(q(ohms(k), "Ohm") * &i, before - &v)?;
                if let Some((v, own, k)) = last {
                    b.equation(q(farads(k), "F") * v.der(), own - &i)?;
                }
                before = v.clone();
                last = Some((v, i, k));
            }
            let (v, i, k) = last.unwrap();
            b.equation(q(farads(k), "F") * v.der(), i)
        });
        let poles = linear(&model, &["u"], &["v0"]).poles().unwrap();
        assert_eq!(poles.len(), usize::try_from(count).unwrap());
        assert!(poles.iter().all(|pole| pole.im == 0.0 && pole.re < 0.0), "{poles:?}");
        // The time constants add up to those of each capacitor with all the
        // resistors before it, and their product is that of all R C.
        let (mut sum, mut before, mut logarithms) = (0.0, 0.0, 0.0);
        for k in 0..count {
            before += ohms(k);
            sum += before * farads(k);
            logarithms -= (ohms(k) * farads(k)).ln();
        }
        near(poles.iter().map(|pole| -1.0 / pole.re).sum(), sum, 1e-10);
        near(poles.iter().map(|pole| pole.abs().ln()).sum(), logarithms, 1e-12);
    }
}
