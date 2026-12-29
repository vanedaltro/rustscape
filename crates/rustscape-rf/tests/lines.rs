//! Lines over frequency against closed forms, and their models over time.
#![allow(clippy::unwrap_used, clippy::cast_precision_loss, clippy::similar_names)]

use std::f64::consts::{PI, TAU};

use rustscape_rf::{Complex, Line, LineOptions, Matrix, Network};

const LIGHT: f64 = 299_792_458.0;

fn c(re: f64, im: f64) -> Complex {
    Complex::new(re, im)
}

fn real(own: f64) -> Complex {
    c(own, 0.0)
}

#[track_caller]
fn close(a: Complex, b: Complex, within: f64) {
    assert!((a - b).abs() <= within, "{a} is not {b}, but {:e} away", (a - b).abs());
}

/// The largest difference between two networks.
fn between(a: &Network, b: &Network) -> f64 {
    let one = |(a, b): (&Matrix, &Matrix)| {
        a.minus(b).values().iter().map(|own| own.abs()).fold(0.0, f64::max)
    };
    a.matrices().iter().zip(b.matrices()).map(one).fold(0.0, f64::max)
}

/// The length for a delay in seconds in vacuum.
fn metres(delay: f64) -> f64 {
    delay * LIGHT
}

#[test]
fn a_quarter_of_a_wave_turns_an_impedance_around() {
    // 50 ohms, with 100 ohms at the end: 50^2 / 100 = 25 ohms.
    let line = Line::single(50.0, 2.25).unwrap();
    let length = LIGHT / 1.5 / 1e9 / 4.0;
    let own = line.network(length, &[1e9], &[real(50.0), real(100.0)]).unwrap();
    let back = own.s(1, 1)[0];
    close((real(1.0) + back) / (real(1.0) - back) * 50.0, real(25.0), 1e-9);
    // Half a wave shows the load itself.
    let own = line.network(2.0 * length, &[1e9], &[real(50.0), real(100.0)]).unwrap();
    let back = own.s(1, 1)[0];
    close((real(1.0) + back) / (real(1.0) - back) * 50.0, real(100.0), 1e-9);
}

#[test]
fn a_line_at_rest_is_a_wire_or_a_resistance() {
    let line = Line::single(50.0, 1.0).unwrap();
    let own = line.network(3.0, &[0.0], &[real(50.0); 2]).unwrap();
    close(own.s(2, 1)[0], real(1.0), 1e-15);
    let line = line.with_resistance(&[10.0]).unwrap();
    let own = line.network(3.0, &[0.0], &[real(50.0); 2]).unwrap();
    close(own.s(1, 1)[0], real(30.0 / 130.0), 1e-15);
    close(own.s(2, 1)[0], real(100.0 / 130.0), 1e-15);
}

#[test]
fn attenuation_and_delay() {
    // R/L = G/C keeps the impedance real, and the attenuation is R/Z at every frequency.
    let (z, r) = (75.0, 5.0);
    let line = Line::single(z, 4.0).unwrap();
    let line = line.with_resistance(&[r]).unwrap().with_conductance(&[r / z / z]).unwrap();
    let (length, frequencies) = (2.0, [1e5, 1e8, 3e9]);
    let own = line.network(length, &frequencies, &[real(z); 2]).unwrap();
    for (k, f) in frequencies.iter().enumerate() {
        let wanted = c(-r / z * length, -TAU * f * 2.0 / LIGHT * length).exp();
        close(own.s(2, 1)[k], wanted, 1e-11);
        close(own.s(1, 1)[k], c(0.0, 0.0), 1e-11);
        let (wave, gamma) = line.wave(*f).unwrap();
        close(wave, real(z), 1e-10);
        assert!((gamma.re * z / r - 1.0).abs() < 1e-10);
    }
}

#[test]
fn losses_that_grow_with_the_frequency() {
    // For small losses, the attenuation is K sqrt(f) / (2 Z) and pi f tan(d) sqrt(e) / c.
    let skin = Line::single(50.0, 1.0).unwrap().with_skin(&[1e-5]).unwrap();
    let board = Line::single(50.0, 4.0).unwrap().with_loss_tangent(1e-3, 1e9).unwrap();
    for f in [1e8_f64, 1e9, 1e10] {
        let (_, gamma) = skin.wave(f).unwrap();
        assert!((gamma.re / (1e-5 * f.sqrt() / 100.0) - 1.0).abs() < 2e-3, "{gamma}");
        let (_, gamma) = board.wave(f).unwrap();
        let wanted = PI * f * 1e-3 * 2.0 / LIGHT;
        assert!((gamma.re / wanted - 1.0).abs() < 2e-3, "{gamma} {wanted}");
    }
    // The capacitance is that given at 1 GHz, and smaller above.
    let slow = |f: f64| board.wave(f).unwrap().1.im / (TAU * f) * LIGHT;
    assert!((slow(1e9) - 2.0).abs() < 1e-6);
    let fall = slow(1e10) / slow(1e9) - 1.0;
    // By 2/pi tan(d) ln(10) for the permittivity, so half of it for the speed.
    assert!((fall / (-1e-3 / PI * 10.0_f64.ln()) - 1.0).abs() < 1e-2, "{fall}");
}

#[test]
fn a_pair_couples_towards_the_near_end() {
    // Between references with R^2 = Ze Zo, both modes at one speed: with
    // k = (Ze - Zo) / (Ze + Zo), S31 = j k sin / (sqrt(1 - k^2) cos + j sin), the way
    // through is sqrt(1 - k^2) over the same, and nothing arrives at the other far end.
    let (even, odd) = (80.0, 40.0);
    let k: f64 = (even - odd) / (even + odd);
    let r = real((even * odd).sqrt());
    let line = Line::pair((even, 2.0), (odd, 2.0)).unwrap();
    let length = 0.03;
    for f in [3e8, 1e9, 1.767e9, 4e9] {
        let angle = TAU * f * 2.0_f64.sqrt() / LIGHT * length;
        let own = line.network(length, &[f], &[r; 4]).unwrap();
        let rest = (1.0 - k * k).sqrt();
        let below = c(rest * angle.cos(), angle.sin());
        close(own.s(3, 1)[0], c(0.0, k * angle.sin()) / below, 1e-13);
        close(own.s(2, 1)[0], real(rest) / below, 1e-13);
        close(own.s(1, 1)[0], real(0.0), 1e-13);
        close(own.s(4, 1)[0], real(0.0), 1e-13);
    }
}

#[test]
fn many_conductors_by_their_matrices() {
    // In one medium C = m e / L, so I = -j Yc (cot(t) V_near - V_far / sin(t)).
    let l = [4e-7, 1e-7, 0.5e-7, 1e-7, 3.5e-7, 0.8e-7, 0.5e-7, 0.8e-7, 4.2e-7];
    let matrix = Matrix::from_rows(3, 3, l.iter().map(|own| real(*own)).collect()).unwrap();
    let unit = Matrix::diagonal(&[real(1.0); 3]);
    let slow = 3.0 / LIGHT / LIGHT;
    let turned = matrix.solve(&unit).unwrap();
    let capacitance: Vec<f64> = turned.values().iter().map(|own| own.re * slow).collect();
    // The inverse is symmetric but for rounding.
    let even = |i: usize, j: usize| f64::midpoint(capacitance[3 * i + j], capacitance[3 * j + i]);
    let capacitance: Vec<f64> = (0..9).map(|k| even(k / 3, k % 3)).collect();
    let line = Line::new(&l, &capacitance).unwrap();
    assert_eq!(line.conductors(), 3);
    let (length, f) = (0.2, 6e8);
    let own = line.network(length, &[f], &[real(50.0); 6]).unwrap();
    let y = &own.admittances().unwrap()[0];
    let angle = TAU * f * slow.sqrt() * length;
    for i in 0..3 {
        for j in 0..3 {
            // Yc = sqrt(m e) / L
            let wave = turned[(i, j)] * slow.sqrt();
            let (same, other) = (y[(2 * i, 2 * j)], y[(2 * i + 1, 2 * j)]);
            close(same, wave * c(0.0, -1.0 / angle.tan()), 1e-12);
            close(other, wave * c(0.0, 1.0 / angle.sin()), 1e-12);
        }
    }
    let s = &own.matrices()[0];
    let left = s.adjoint().times(s).minus(&Matrix::diagonal(&[real(1.0); 6]));
    assert!(left.largest_gain() < 1e-12, "a line without losses keeps the power");
}

/// The frequencies between which a model and its line are compared here, others than
/// those of its own check.
fn sweep(highest: f64) -> Vec<f64> {
    let mut list = vec![0.0];
    list.extend((0..90).map(|k| highest * 10.0_f64.powf(-6.0 + 5.0 * f64::from(k) / 90.0)));
    list.extend((1..=1777).map(|k| highest * (0.1 + 0.9 * f64::from(k) / 1777.0)));
    list
}

/// A model over time against its line, and its passivity far beyond.
#[track_caller]
fn follows(line: &Line, length: f64, options: &LineOptions, states: usize) {
    let model = line.over_time(length, options).unwrap_or_else(|error| panic!("{error}"));
    let references = vec![real(50.0); 2 * line.conductors()];
    let list = sweep(options.highest);
    let exact = line.network(length, &list, &references).unwrap();
    let own = model.network(&list, &references).unwrap();
    let error = between(&own, &exact);
    // Other references than those of the promise can double it.
    assert!(error <= 3.0 * options.error, "{error:e}");
    assert!(model.error <= options.error, "{}", model.error);
    assert!(model.states() <= states, "{} states", model.states());
    let mut beyond = list;
    beyond.extend((1..3000).map(|k| options.highest * 1.013_f64.powi(k)));
    let gains = model.network(&beyond, &references).unwrap().largest_gains();
    let most = gains.iter().copied().fold(0.0, f64::max);
    assert!(most <= 1.0 + 1e-12, "a gain of {most}");
}

#[test]
fn models_over_time_follow_their_lines() {
    let line = Line::single(50.0, 2.25).unwrap();
    let nanoseconds = |own: f64| metres(own * 1e-9) / 1.5;
    let up_to = LineOptions::up_to;
    // No losses need no state and are exact.
    let model = line.over_time(nanoseconds(5.0), &up_to(1e9)).unwrap();
    assert_eq!(model.states(), 0);
    assert!(model.error < 1e-10, "{}", model.error);
    assert!((model.delays[0] / 5e-9 - 1.0).abs() < 1e-12);
    // A constant resistance: small, equal to the impedance, and ten times as large.
    for total in [5.0, 50.0, 500.0] {
        let length = nanoseconds(5.0);
        let line = line.clone().with_resistance(&[total / length]).unwrap();
        follows(&line, length, &up_to(2e9), 60);
    }
    // Skin effect: 1 dB and 6 dB at 5 GHz.
    for loss in [1.0, 6.0] {
        let length = nanoseconds(5.0);
        let skin = loss / 8.686 * 100.0 / 5e9_f64.sqrt() / length;
        let line =
            line.clone().with_skin(&[skin]).unwrap().with_resistance(&[0.5 / length]).unwrap();
        follows(&line, length, &up_to(5e9), 60);
    }
    // The dielectric of a usual board up to 20 GHz, with skin effect.
    let length = nanoseconds(1.0);
    let line = line.with_loss_tangent(0.02, 1e9).unwrap();
    follows(&line, length, &up_to(20e9), 60);
    follows(&line.with_skin(&[2e-4]).unwrap(), length, &up_to(20e9), 60);
}

#[test]
fn short_lines_have_models_too() {
    // A few hundredths of a wave, with small losses of each kind: a wider band shows the
    // delay to the search. Each of these was refused without it.
    let (z, length) = (50.0, 0.1);
    let delay = length * 2.0 / LIGHT;
    for (turns, r, k, g, tangent) in [
        (0.08, 0.0716, 0.0, 0.0, 8.3e-3),
        (0.07, 0.0, 6.67e-3, 0.0, 0.0),
        (0.16, 0.0, 0.0, 0.0436, 0.0),
        (0.12, 5.48, 0.0, 0.0, 0.0),
    ] {
        let highest = turns / delay;
        let line = Line::single(z, 4.0)
            .and_then(|own| own.with_resistance(&[r * z / length]))
            .and_then(|own| own.with_skin(&[k * z / length / highest.sqrt()]))
            .and_then(|own| own.with_conductance(&[g / z / length]))
            .and_then(|own| own.with_loss_tangent(tangent, 1e9))
            .unwrap();
        follows(&line, length, &LineOptions::up_to(highest), 20);
    }
}

#[test]
fn one_conductor_has_no_modes_to_couple() {
    // So large a skin effect needs more poles, and the message must not blame modes.
    let (z, length) = (50.0, 0.1);
    for (turns, loss) in [(22.91, 1.67), (0.12, 0.631), (0.18, 0.38)] {
        let highest = turns * LIGHT / 2.0 / length;
        let line = Line::single(z, 4.0).unwrap();
        let line = line.with_skin(&[loss * z / length / highest.sqrt()]).unwrap();
        match line.over_time(length, &LineOptions::up_to(highest)) {
            Ok(own) => assert!(own.error <= 1e-3, "{}", own.error),
            Err(error) => {
                let text = error.to_string();
                assert!(text.contains("no model with 30 poles or less"), "{text}");
            }
        }
    }
}

#[test]
fn coupled_models_over_time() {
    let line = Line::pair((60.0, 7.3), (37.0, 5.8)).unwrap();
    let model = line.over_time(0.05, &LineOptions::up_to(1e10)).unwrap();
    assert_eq!((model.states(), model.delays.len()), (0, 2));
    assert!(model.error < 1e-10, "{}", model.error);
    let line = line.with_skin(&[3e-4, 0.4e-4, 0.4e-4, 3e-4]).unwrap();
    let line = line.with_loss_tangent(2e-3, 1e10).unwrap();
    follows(&line, 0.05, &LineOptions::up_to(1e10), 120);
    // Three that do not share their modes with their losses.
    let line = Line::new(
        &[4e-7, 1e-7, 0.5e-7, 1e-7, 3.5e-7, 0.8e-7, 0.5e-7, 0.8e-7, 4.2e-7],
        &[1e-10, -2e-11, -5e-12, -2e-11, 1.2e-10, -2e-11, -5e-12, -2e-11, 0.9e-10],
    )
    .unwrap();
    let model = line.over_time(0.1, &LineOptions::up_to(3e9)).unwrap();
    assert!(model.error < 1e-10, "{}", model.error);
    let own = line.clone().with_skin(&[2e-4, 0.0, 0.0, 0.0, 2e-4, 0.0, 0.0, 0.0, 2e-4]).unwrap();
    let loose = LineOptions { error: 5e-3, ..LineOptions::up_to(3e9) };
    follows(&own, 0.1, &loose, 180);
    // Where one conductor alone is bad, the modes mix, and the model says so.
    let one = line.with_resistance(&[300.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
    let error = one.over_time(0.1, &LineOptions::up_to(3e9)).unwrap_err().to_string();
    assert!(error.contains("couple its modes"), "{error}");
}

#[test]
fn lines_that_cannot_be() {
    let fails = |own: Result<Line, rustscape_ir::Diagnostic>, wanted: &str| {
        let text = own.unwrap_err().to_string();
        assert!(text.contains(wanted), "{text}");
    };
    fails(Line::single(0.0, 1.0), "no line has 0 ohms");
    fails(Line::single(50.0, f64::NAN), "permittivity of NaN");
    fails(Line::new(&[], &[]), "not a square matrix");
    fails(Line::new(&[1.0, 2.0], &[1.0, 2.0]), "not a square matrix");
    fails(Line::new(&[1.0, 2.0, 2.0, 1.0], &[1.0, 0.0, 0.0, 1.0]), "no line has this inductance");
    fails(Line::new(&[1.0, 0.5, 0.4, 1.0], &[1.0, 0.0, 0.0, 1.0]), "symmetric");
    let line = Line::single(50.0, 1.0).unwrap();
    fails(line.clone().with_resistance(&[-1.0]), "would give out power");
    fails(line.clone().with_resistance(&[1.0, 0.0]), "has 2 numbers");
    fails(line.clone().with_loss_tangent(0.01, 1.0), "cannot be given at 1 Hz");
    fails(line.clone().with_loss_tangent(0.5, 1e9), "more loss than its capacitance");
    let ends = [real(50.0); 2];
    assert!(line.network(0.0, &[1e9], &ends).is_err());
    assert!(line.network(1.0, &[-1.0], &ends).is_err());
    assert!(line.network(1.0, &[1e9], &ends[..1]).is_err());
    assert!(line.wave(0.0).is_err());
    let bad = LineOptions { highest: 0.0, ..LineOptions::up_to(1e9) };
    assert!(line.over_time(1.0, &bad).is_err());
    // A kilometre of a board up to 20 GHz has nothing left to follow, or says so.
    let line = line.with_loss_tangent(0.02, 1e9).unwrap();
    let few = LineOptions { poles: 4, ..LineOptions::up_to(2e10) };
    let error = line.over_time(3.0, &few).unwrap_err().to_string();
    assert!(error.contains("no model with 4 poles or less"), "{error}");
}

#[test]
fn a_component_in_scape() {
    let line = Line::pair((60.0, 7.3), (37.0, 5.8)).unwrap();
    let model = line.over_time(0.05, &LineOptions::up_to(1e10)).unwrap();
    let text = model.text("two_strips", "a trial\nwith two rows").unwrap();
    assert!(text.starts_with("component two_strips\n"), "{text}");
    assert!(text.contains("the line has no losses, and is exact"), "{text}");
    assert!(!text.contains("noise_temperature"), "{text}");
    assert!(text.lines().all(|row| row.len() < 200), "{text}");
    assert!(model.text("two strips", "a trial").is_err());
}
