//! The wind rotor and the control of its pitch.

use std::f64::consts::PI;

use crate::bench::text;
use crate::{bench, near, root};

/// The curve of Slootweg et al. for a tip speed ratio and a pitch in degrees.
fn curve(ratio: f64, pitch: f64) -> f64 {
    let x = 1.0 / (ratio - 0.02 * pitch) - 0.003 / (pitch.powi(3) + 1.0);
    0.73 * (151.0 * x - 0.58 * pitch - 0.002 * pitch.powf(2.14) - 13.2) * (-18.4 * x).exp()
}

/// Its largest value without pitch, and where that is, from a search.
fn best() -> (f64, f64) {
    let slope = |l: f64| curve(l + 1e-4, 0.0) - curve(l - 1e-4, 0.0);
    let ratio = root(4.0, 10.0, slope);
    (curve(ratio, 0.0), ratio)
}

/// Power of a rotor of 2 m at a tip speed ratio, pitch and wind.
fn power(part: &str, ratio: f64, degrees: f64, wind: f64) -> f64 {
    let mut run = bench(&format!(
        "components
           x = energy.wind.turbine(radius = {{2, 'm'}}{part});
           s = MS.constant_angular_velocity(w0 = {{{}, 'rad/s'}});
           wind = SS.constant(c = {{{wind}, 'm/s'}});
           pitch = SS.constant(c = {{{degrees}, 'deg'}});
         end
         connections
           connect(x.R, s.R); connect(x.C, s.C, *); connect(wind.y, x.wind); connect(pitch.y, x.pitch);
         end",
        ratio * wind / 2.0
    ));
    run.to(1.0);
    if run.value("x.power").abs() > 0.0 {
        run.audit(&["x", "s"]);
    }
    let watts = run.value("x.power");
    let coefficient = watts / (1.225 / 2.0 * PI * 4.0 * wind.powi(3));
    near(run.value("x.C_p"), coefficient, 1e-9);
    watts
}

#[test]
fn the_best_ratio_gives_the_largest_coefficient() {
    let air = |wind: f64| 1.225 / 2.0 * PI * 4.0 * wind.powi(3);
    near(power("", 7.0, 0.0, 8.0), 0.42 * air(8.0), 1e-9);
    near(power(", C_p_max = 0.5, lambda_opt = 9", 9.0, 0.0, 12.0), 0.5 * air(12.0), 1e-9);
    assert!(power("", 6.8, 0.0, 8.0) < 0.42 * air(8.0));
    assert!(power("", 7.2, 0.0, 8.0) < 0.42 * air(8.0));
}

#[test]
fn the_curve_is_that_of_the_paper() {
    let (most, ratio) = best();
    near(most, 0.4412, 2e-4);
    near(ratio, 6.908, 2e-4);
    let part = format!(", C_p_max = {most}, lambda_opt = {ratio}");
    let air = 1.225 / 2.0 * PI * 4.0 * 1000.0;
    for (ratio, pitch) in [(5.0, 0.0), (9.0, 0.0), (7.0, 5.0), (6.0, 15.0), (4.0, 20.0)] {
        near(power(&part, ratio, pitch, 10.0), curve(ratio, pitch) * air, 1e-6);
    }
}

#[test]
fn the_pitch_holds_the_speed_in_strong_wind() {
    // At 9 m/s the load holds the rotor below 28 rad/s; at 15 m/s the blades have to turn.
    let mut run = bench(
        "components
           x = energy.wind.turbine;
           control = energy.wind.pitch_control;
           shaft = foundation.mechanical.rotational.inertia(inertia = {20, 'kg*m^2'}, w.value = {20, 'rad/s'});
           load = foundation.mechanical.rotational.damper(D = {7, 'N*m*s/rad'});
           motion = foundation.mechanical.sensors.rotational_motion;
           wind = SS.step(before = {9, 'm/s'}, after = {15, 'm/s'}, t_step = {60, 's'});
         end
         connections
           connect(wind.y, x.wind); connect(control.pitch, x.pitch); connect(motion.W, control.w);
           connect(x.R, shaft.I, load.R, motion.R); connect(x.C, load.C, motion.C, *);
         end",
    );
    run.to(59.0);
    assert!(run.value("shaft.w") < 27.0);
    run.is("control.pitch", 0.0, 1e-9);
    let mut fastest: f64 = 0.0;
    for step in 0..240 {
        run.to(60.0 + f64::from(step));
        fastest = fastest.max(run.value("shaft.w"));
    }
    run.is("shaft.w", 28.0, 1e-3);
    assert!(fastest > 28.1 && fastest < 1.2 * 28.0, "{fastest}");
    // The pitch that the curve of the paper demands for the power that the load takes
    let (most, ratio) = best();
    let air = 1.225 / 2.0 * PI * 2.7 * 2.7 * 15.0_f64.powi(3);
    let l = 28.0 * 2.7 / 15.0 * ratio / 7.0;
    let pitch = root(5.0, 40.0, |b| 0.42 / most * curve(l, b) - 7.0 * 28.0 * 28.0 / air);
    near(run.value("control.pitch").to_degrees(), pitch, 1e-3);
    run.audit(&["x"]);
}

#[test]
fn a_rotor_without_wind_shows_no_coefficient() {
    // Wind, speed, and whether the curve is out of its range
    for (wind, speed, guessed) in [(0.0, 20.0, false), (10.0, 70.0, false), (10.0, 200.0, true)] {
        let mut run = bench(&format!(
            "components
               x = energy.wind.turbine;
               s = MS.constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
               wind = SS.constant(c = {{{wind}, 'm/s'}});
             end
             connections
               connect(x.R, s.R); connect(x.C, s.C, *); connect(wind.y, x.wind);
             end"
        ));
        run.to(1.0);
        if wind == 0.0 {
            run.is("x.C_p", 0.0, 0.0).is("x.power", 0.0, 1e-3);
        }
        let warnings = text(run.run.warnings());
        assert_eq!(warnings.contains("curve is only a guess"), guessed, "{speed}: {warnings}");
    }
}
