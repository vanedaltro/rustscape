//! Noise, stimuli and operators with memory for small signals, against theory.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use std::f64::consts::{LN_10, TAU};

use common::{close, experiment, near, q, single, text};
use rustscape_analysis::{
    Analysis, Complex, linearise, logarithmic, noise, noise_total, operating_point,
    small_signal_point, stimulated,
};
use rustscape_ir::{
    ComponentBuilder, Diagnostic, Expr, Library, Model, NoiseKind, Polynomial, UnaryOp,
};
use rustscape_solve::Simulator;

/// Exact constants of the SI.
const BOLTZMANN: f64 = 1.380_649e-23;
const CHARGE: f64 = 1.602_176_634e-19;

fn start(model: &Model) -> Simulator {
    let point = small_signal_point(&experiment(model, &[]), Analysis::Noise);
    point.unwrap_or_else(|errors| panic!("{}", text(&errors))).run
}

/// The current of a resistor at 300 K with its noise.
fn resistor(c: &mut ComponentBuilder, name: &str, v: &Expr, ohms: f64) -> Result<Expr, Diagnostic> {
    let power = q(4.0 * BOLTZMANN * 300.0 / ohms, "A^2/Hz");
    let noise = c.noise(&format!("{name}_noise"), "A", name, &NoiseKind::White(power))?;
    Ok(v / q(ohms, "Ohm") + noise)
}

#[test]
fn a_resistor_has_thermal_noise() {
    let model = single(|c| {
        let v = c.variable("v", "V")?;
        let i = resistor(c, "r", &v, 1e3)?;
        c.equation(i, q(0.0, "A"))
    });
    let run = start(&model);
    let spectrum = noise(&run, "v", None, &[1.0, 1e9]).unwrap();
    for amplitude in spectrum.amplitude() {
        near(amplitude, 4.07e-9, 5e-3);
        near(amplitude, (4.0 * BOLTZMANN * 300.0 * 1e3).sqrt(), 1e-12);
    }
    assert_eq!(spectrum.sources[0].label, "r");
    assert_eq!(spectrum.output.unit.to_string(), "V");
    assert_eq!(spectrum.input_density(), None);
}

/// A diode with the current I has the resistance Vt / I and the current noise
/// 2 q I, which gives a voltage noise of 2 q Vt^2 / I.
#[test]
fn a_diode_has_shot_noise() {
    let (saturation, thermal, current) = (1e-14, 0.025, 1e-3);
    let model = single(|c| {
        let (v, i) = (c.variable("v", "V")?, c.variable("i", "A")?);
        let growth = (&v / q(thermal, "V")).apply(UnaryOp::Exp);
        c.equation(&i, q(saturation, "A") * (growth - 1.0))?;
        let shot = q(2.0 * CHARGE, "A*s") * &i;
        let flicker = NoiseKind::Flicker(q(1e-3, "A/Hz") * &i, 1.0.into());
        let shot = c.noise("shot", "A", "shot", &NoiseKind::White(shot))?;
        let flicker = c.noise("flicker", "A", "flicker", &flicker)?;
        c.equation(i + shot + flicker, q(current, "A"))
    });
    let run = start(&model);
    let spectrum = noise(&run, "v", None, &[1e3, 1e18]).unwrap();
    // Exactly, the slope belongs to I + Is.
    let resistance = thermal / (current + saturation);
    let shot = 2.0 * CHARGE * current * resistance * resistance;
    let flicker = 1e-3 * current / 1e3 * resistance * resistance;
    near(spectrum.contribution(0)[0], shot, 1e-6);
    near(spectrum.contribution(1)[0], flicker, 1e-6);
    near(spectrum.density()[0], shot + flicker, 1e-6);
    // Flicker noise dominates below its corner and shot noise above.
    let first = |k: usize| spectrum.ranked(k)[0].0.label.clone();
    assert_eq!([first(0), first(1)], ["flicker", "shot"]);
}

/// A resistor and a capacitor: k T / C in total, whatever the resistance.
#[test]
fn a_filter_limits_the_total() {
    for ohms in [10.0, 1e6] {
        let farads = 1e-12;
        let model = single(|c| {
            let v = c.variable("v", "V")?;
            let i = resistor(c, "r", &v, ohms)?;
            c.equation(i + q(farads, "F") * v.der(), q(0.0, "A"))
        });
        let run = start(&model);
        let corner = 1.0 / (TAU * ohms * farads);
        let whole = BOLTZMANN * 300.0 / farads;
        let total = noise_total(&run, "v", (0.0, 1e4 * corner)).unwrap();
        near(total.rms(), whole.sqrt(), 1e-2);
        // Up to a frequency f, the part 2 / pi atan(f / corner) is there.
        near(total.power(), whole * 1e4_f64.atan() * 4.0 / TAU, 1e-6);
        let part = noise_total(&run, "v", (corner, 3.0 * corner)).unwrap();
        near(part.power(), whole * (3.0_f64.atan() - 1.0_f64.atan()) * 4.0 / TAU, 1e-6);
    }
}

/// The total stays k T / C for a resonance that is a ten thousandth of its
/// frequency wide.
#[test]
fn a_narrow_resonance_is_not_missed() {
    let (l, farads, ohms) = (1e-3, 1e-9, 0.1);
    let model = single(|c| {
        let (v, i) = (c.variable("v", "V")?, c.variable("i", "A")?);
        c.equation(&i, q(farads, "F") * v.der())?;
        let power = NoiseKind::White(q(4.0 * BOLTZMANN * 300.0 * ohms, "V^2/Hz"));
        let u = c.noise("n", "V", "r", &power)?;
        c.equation(u, q(ohms, "Ohm") * &i + q(l, "H") * i.der() + v)
    });
    let total = noise_total(&start(&model), "v", (0.0, 1e9)).unwrap();
    near(total.power(), BOLTZMANN * 300.0 / farads, 1e-5);
}

#[test]
fn colours_have_their_totals() {
    let output = |kind: NoiseKind<Expr>| {
        start(&single(move |c| {
            let v = c.variable("v", "V")?;
            let n = c.noise("n", "V", "", &kind)?;
            c.equation(v, n * 3.0)
        }))
    };
    // 9 p ln(100) for p / f.
    let power = q(1e-12, "V^2/Hz");
    let run = output(NoiseKind::Flicker(power.clone(), 1.0.into()));
    let total = noise_total(&run, "v", (10.0, 1e3)).unwrap();
    near(total.power(), 9e-12 * 2.0 * LN_10, 1e-6);
    assert_eq!(total.sources[0].label, "n");
    let message = text(&noise(&run, "v", None, &[0.0]).unwrap_err());
    assert!(message.contains("`n#noise` has no finite density at 0 Hz"), "{message}");
    let message = text(&noise_total(&run, "v", (0.0, 1e3)).unwrap_err());
    assert!(message.contains("`n#noise` has no limit in a band from 0 Hz"), "{message}");
    // With a smaller exponent, the total is finite: 9 p 2 sqrt(f).
    let run = output(NoiseKind::Flicker(power, 0.5.into()));
    near(noise_total(&run, "v", (0.0, 100.0)).unwrap().power(), 9e-12 * 20.0, 1e-6);
    // A triangle between 100 and 300 Hz on a floor.
    let points = vec![(300.0, 1.0), (100.0, 1.0), (200.0, 5.0)];
    let run = output(NoiseKind::Table(points));
    let spectrum = noise(&run, "v", None, &[0.0, 150.0, 1e4]).unwrap();
    for (found, expected) in spectrum.density().into_iter().zip([9.0, 27.0, 9.0]) {
        near(found, expected, 1e-12);
    }
    near(noise_total(&run, "v", (0.0, 1e3)).unwrap().power(), 9.0 * (1000.0 + 400.0), 1e-6);
    // Straight in both logarithms: f^-2 between 1 and 100 Hz.
    let points = NoiseKind::<Expr>::read_points("# f S\n1 1e-6\n100 1e-10\n").unwrap();
    let spectrum = noise(&output(NoiseKind::LogTable(points)), "v", None, &[0.1, 10.0, 1e3]);
    for (found, expected) in spectrum.unwrap().density().into_iter().zip([9e-6, 9e-8, 9e-10]) {
        near(found, expected, 1e-12);
    }
}

/// One source in two places cancels or doubles; two sources add their powers.
#[test]
fn a_common_source_is_correlated() {
    let model = single(|c| {
        let white = |x: f64| NoiseKind::White(q(x, "V^2/Hz"));
        let [a, b] = ["a", "b"].map(|name| c.noise(name, "V", "pair", &white(1.0)));
        let (a, b) = (a?, b?);
        for (name, sum) in
            [("same", &a + &a), ("none", &a * 1.0 - &a), ("own", &a + &b), ("less", &a - &b * 2.0)]
        {
            let v = c.variable(name, "V")?;
            c.equation(v, sum)?;
        }
        Ok(())
    });
    let run = start(&model);
    for (name, expected) in [("same", 4.0), ("none", 0.0), ("own", 2.0), ("less", 5.0)] {
        let spectrum = noise(&run, name, None, &[50.0]).unwrap();
        close(spectrum.density()[0], expected, 1e-12);
        // Both have the same label.
        assert_eq!(spectrum.sources.len(), 1);
    }
}

/// Noise passes every operator like any small signal: the density is
/// multiplied by the square of the gain.
#[test]
fn noise_passes_operators() {
    let model = single(|c| {
        let u = c.noise("n", "V", "", &NoiseKind::White(q(2.0, "V^2/Hz")))?;
        let period = q(1e-3, "s");
        c.laplace("low", &u, &plain(&[3.0]), &plain(&[1.0, 1e-3]))?;
        let one = plain(&[1.0]);
        c.sampled_filter("comb", &u, &plain(&[1.0, 1.0]), &one, &period, None, None)?;
        c.absolute_delay("late", &u, &period, None)?;
        c.proportional_transition("ramp", &(&u * 2.0), None, Some(&period), None)?;
        c.limited_slope("slope", &(&u * 2.0), &q(1.0, "V/s"), None)?;
        Ok(())
    });
    let run = start(&model);
    let angle = TAU * 100.0 * 1e-3;
    let low = 18.0 / (1.0 + angle * angle);
    let comb = 2.0 * (2.0 + 2.0 * angle.cos());
    for (name, expected) in
        [("low", low), ("comb", comb), ("late", 2.0), ("ramp", 8.0), ("slope", 8.0)]
    {
        near(noise(&run, name, None, &[100.0]).unwrap().density()[0], expected, 1e-12);
    }
}

/// Two instances of a resistor as a divider, followed by a gain of ten.
#[test]
fn instances_are_told_apart_and_referred_to_the_input() {
    let mut library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Resistor");
    let (v, i) = (c.variable("v", "V").unwrap(), c.variable("i", "A").unwrap());
    let r = c.parameter("r", 1e3, "Ohm").unwrap();
    let power = q(4.0 * BOLTZMANN * 300.0, "J") / &r;
    let n = c.noise("n", "A", "thermal", &NoiseKind::White(power)).unwrap();
    c.equation(&i, &v / r + n).unwrap();
    let names = [v, i];
    let part = library.add(c.finish().unwrap());
    let mut c = ComponentBuilder::new(&library, "Divider");
    let u = c.input("u", "V", q(1.0, "V")).unwrap();
    let out = c.variable("out", "V").unwrap();
    let a = c.child("a", part).unwrap();
    let b = c.child("b", part).unwrap();
    c.set(b, "r", q(3e3, "Ohm")).unwrap();
    let [a, b] = [a, b].map(|child| Expr::within(&names, child));
    c.equation(u, &a[0] + &b[0]).unwrap();
    c.equation(&a[1], &b[1]).unwrap();
    c.equation(&out, &b[0] * 10.0).unwrap();
    let whole = library.add(c.finish().unwrap());
    let run = start(&library.flatten(whole).unwrap());
    let spectrum = noise(&run, "out", Some("u"), &[1e3]).unwrap();
    // The currents meet 1 kOhm and 3 kOhm in parallel, 750 Ohm.
    let part = |ohms: f64| 4.0 * BOLTZMANN * 300.0 / ohms * 7500.0 * 7500.0;
    let ranked = spectrum.ranked(0);
    let names: Vec<&str> = ranked.iter().map(|(source, _)| &source.component[..]).collect();
    assert_eq!(names, ["a", "b"]);
    near(ranked[0].1, part(1e3), 1e-10);
    near(ranked[1].1, part(3e3), 1e-10);
    // The gain from the input is 7.5.
    near(spectrum.input_density().unwrap()[0], (part(1e3) + part(3e3)) / 56.25, 1e-10);
    assert_eq!(spectrum.input.as_ref().unwrap().name, "u");
}

#[test]
fn noise_acts_only_in_its_analysis() {
    let model = single(|c| {
        let v = c.variable("v", "V")?;
        let n = c.noise("n", "V", "n", &NoiseKind::White(q(1.0, "V^2/Hz")))?;
        let s = c.stimulus("s", "V", "ac", &q(1.0, "V"), &0.0.into())?;
        c.equation(v, n + s + q(2.0, "V"))
    });
    let mut run = start(&model);
    close(run.value("v").unwrap(), 2.0, 0.0);
    run.advance(1.0).unwrap();
    close(run.value("v").unwrap(), 2.0, 0.0);
    // A negative density makes no sense.
    let bad = single(|c| {
        let v = c.variable("v", "V")?;
        let n = c.noise("n", "V", "n", &NoiseKind::White(q(1.0, "V/Hz") * &v))?;
        c.equation(v, n - q(2.0, "V"))
    });
    let message = text(&noise(&start(&bad), "v", None, &[1.0]).unwrap_err());
    assert!(message.contains("density of `n#noise` is not a positive number"), "{message}");
}

/// Two waves, one of them a quarter turn ahead, through a filter.
#[test]
fn stimuli_act_together() {
    let model = single(|c| {
        let v = c.variable("v", "V")?;
        let a = c.stimulus("a", "V", "ac", &q(3.0, "V"), &0.0.into())?;
        let b = c.stimulus("b", "V", "ac", &q(4.0, "V"), &(TAU / 4.0).into())?;
        let other = c.stimulus("other", "V", "xf", &q(9.0, "V"), &0.0.into())?;
        c.equation(q(1.0, "s") * v.der() + v, a + b + other)
    });
    let point = small_signal_point(&experiment(&model, &[]), Analysis::Frequency).unwrap();
    let corner = 1.0 / TAU;
    let waves = stimulated(&point.run, "ac", &["v"], &[0.0, corner]).unwrap();
    close(waves[0][0].re, 3.0, 1e-12);
    close(waves[0][0].im, 4.0, 1e-12);
    // (3 + 4i) / (1 + i) = 3.5 + 0.5i
    close(waves[0][1].re, 3.5, 1e-12);
    close(waves[0][1].im, 0.5, 1e-12);
}

fn plain(list: &[f64]) -> Polynomial {
    Polynomial::Coefficients(list.iter().map(|x| Expr::from(*x)).collect())
}

/// Every operator with memory has its own small-signal response.
#[test]
fn operators_respond_to_small_signals() {
    let model = single(|c| {
        let u = c.input("u", "1", 0.5)?;
        let period = q(1e-3, "s");
        c.laplace("low", &u, &plain(&[2.0]), &plain(&[1.0, 1e-3, 1e-6]))?;
        c.sampled_filter("z", &u, &plain(&[0.3, 0.1]), &plain(&[1.0, -0.6]), &period, None, None)?;
        let slow = q(1e-4, "s");
        let (n, d) = (plain(&[0.0, 2.0]), plain(&[2.0]));
        c.sampled_filter("ramp", &u, &n, &d, &period, Some(&slow), None)?;
        let square = &u * &u;
        c.proportional_transition("t", &square, None, Some(&slow), None)?;
        c.absolute_delay("late", &square, &period, None)?;
        let rate = (&u - 0.5) * q(1.0, "1/s");
        c.circular_integral("turn", &rate, Some(&0.25.into()), &1.0.into(), None)?;
        Ok(())
    });
    let point = operating_point(&experiment(&model, &[])).unwrap();
    // At rest, filters have their gain at zero.
    let rest =
        [("low", 1.0), ("z", 0.5), ("ramp", 0.5), ("t", 0.25), ("late", 0.25), ("turn", 0.25)];
    for (name, expected) in rest {
        close(point.value(name).unwrap(), expected, 1e-9);
    }
    let names = ["low", "z", "ramp", "t", "late", "turn"];
    let linear = linearise(&point.run, &["u"], &names).unwrap();
    let frequencies = logarithmic(1.0, 2e3, 5);
    let response = linear.frequency_response(&frequencies).unwrap();
    for (k, frequency) in frequencies.iter().enumerate() {
        let one = Complex::new(1.0, 0.0);
        let s = Complex::new(0.0, TAU * frequency);
        let late = (s * -1e-3).exp();
        let expected = [
            Complex::new(2.0, 0.0) / (one + s * 1e-3 + s * s * 1e-6),
            (Complex::new(0.3, 0.0) + late * 0.1) / (one - late * 0.6),
            late,
            one,
            late,
            one / s,
        ];
        for (output, expected) in expected.into_iter().enumerate() {
            let error = (response.values(output, 0)[k] - expected).abs();
            assert!(error < 1e-9 * expected.abs(), "{} at {frequency} Hz: {error}", names[output]);
        }
    }
    let message = text(&linear.state_space().unwrap_err());
    assert!(message.contains("infinitely many states") || message.contains("sampled"), "{message}");
}
