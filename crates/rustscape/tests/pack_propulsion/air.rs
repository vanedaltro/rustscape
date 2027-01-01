//! Tests of `propulsion.air`: the atmosphere against the published table, and
//! propellers against closed forms, momentum theory and accounts of their energy.

use std::f64::consts::PI;

use crate::PACKS;
use crate::bench::{Bench, refuses, text};

/// Compares with a tolerance relative to what is expected.
#[track_caller]
fn near(actual: f64, expected: f64, share: f64) {
    let error = (actual - expected).abs();
    assert!(error <= share * expected.abs(), "{actual} instead of {expected}");
}

const DIAMETER: f64 = 0.254;
const SEA: f64 = 1.225;

/// The default curves over the advance ratios 0, 0.1 ... 0.9.
const C_T: [f64; 10] = [0.110, 0.104, 0.095, 0.082, 0.066, 0.047, 0.025, 0.0, -0.027, -0.055];
const C_P: [f64; 10] = [0.045, 0.046, 0.046, 0.044, 0.040, 0.033, 0.023, 0.010, -0.005, -0.022];

/// Table I and III of the U.S. Standard Atmosphere, 1976, NOAA-S/T 76-1562, a work of the
/// government of the United States, by geometric altitude: height in m, temperature in K, pressure in
/// mbar, density in kg/m^3, speed of sound in m/s, viscosity in 1e-5 N s/m^2, each as printed.
const TABLE: [[&str; 6]; 13] = [
    ["-1000", "294.651", "1139.3", "1.3470", "344.11", "1.8206"],
    ["0", "288.150", "1013.25", "1.2250", "340.29", "1.7894"],
    ["1000", "281.651", "898.76", "1.1117", "336.43", "1.7579"],
    ["2000", "275.154", "795.01", "1.0066", "332.53", "1.7260"],
    ["3000", "268.659", "701.21", "0.90925", "328.58", "1.6938"],
    ["5000", "255.676", "540.48", "0.73643", "320.55", "1.6282"],
    ["8000", "236.215", "356.51", "0.52579", "308.11", "1.5271"],
    ["10000", "223.252", "264.99", "0.41351", "299.53", "1.4577"],
    ["11000", "216.774", "226.99", "0.36480", "295.15", "1.4223"],
    ["12000", "216.650", "193.99", "0.31194", "295.07", "1.4216"],
    ["15000", "216.650", "121.11", "0.19476", "295.07", "1.4216"],
    ["18000", "216.650", "75.652", "0.12165", "295.07", "1.4216"],
    ["20000", "216.650", "55.293", "0.088910", "295.07", "1.4216"],
];

/// The air at a height in metres, warmer than the standard by some kelvins.
fn air(height: f64, offset: f64) -> Bench {
    let mut bench = Bench::new(
        PACKS,
        &format!(
            "components
                height = foundation.signal.sources.constant(c = {{{height}, 'm'}});
                air = propulsion.air.atmosphere(offset = {{{offset}, 'K'}});
              end
              connections
                connect(height.y, air.height);
              end"
        ),
    );
    bench.to(1.0);
    bench
}

/// The air is within one unit of the last printed digit, which is the most that the table can show.
/// Rounded, 60 of the 65 numbers have the printed digits. In the other five the table cut the digits that
/// follow instead of rounding: it has 264.99 mbar at 10 km, for 264.999.
#[test]
fn the_air_has_the_digits_of_the_published_table() {
    let mut different = Vec::new();
    for row in TABLE {
        let bench = air(row[0].parse().unwrap(), 0.0);
        let columns = [
            ("air.T", 1.0),
            ("air.p", 0.01),
            ("air.density", 1.0),
            ("air.sound", 1.0),
            ("air.viscosity", 1e5),
        ];
        for ((name, scale), printed) in columns.into_iter().zip(&row[1..]) {
            let digits = printed.split_once('.').unwrap().1.len();
            let actual = bench.value(name) * scale;
            let unit = 0.1_f64.powi(i32::try_from(digits).unwrap());
            let error = (actual - printed.parse::<f64>().unwrap()).abs();
            assert!(error < unit, "`{name}` at {} m is {actual} instead of {printed}", row[0]);
            if format!("{actual:.digits$}") != *printed {
                different.push((name, row[0]));
            }
        }
        assert!(bench.run.warnings().is_empty(), "{}", text(bench.run.warnings()));
    }
    let cut = [("air.p", "8000"), ("air.p", "10000"), ("air.p", "11000"), ("air.p", "15000")];
    assert_eq!(different, [&cut[..], &[("air.density", "15000")]].concat());
}

#[test]
fn warm_air_is_thinner_at_the_same_pressure() {
    for height in [2000.0, 15_000.0] {
        let (cool, warm) = (air(height, 0.0), air(height, 20.0));
        near(warm.value("air.T"), cool.value("air.T") + 20.0, 1e-14);
        near(warm.value("air.p"), cool.value("air.p"), 1e-14);
        let ratio = cool.value("air.T") / warm.value("air.T");
        near(warm.value("air.density"), cool.value("air.density") * ratio, 1e-13);
        near(warm.value("air.sound"), cool.value("air.sound") / ratio.sqrt(), 1e-13);
    }
}

#[test]
fn a_height_outside_the_atmosphere_warns() {
    for height in [-5001.0, 20_001.0] {
        let bench = air(height, 0.0);
        assert!(text(bench.run.warnings()).contains("outside -5 km to 20 km"));
    }
}

/// A propeller at a speed of its shaft in turns for each second, and one of what it pulls.
fn flying(more: &str, turns: f64, speed: f64, wind: f64) -> Bench {
    let mut bench =
        Bench::new(PACKS, &flight("propulsion.air.propeller", more, turns, speed, wind));
    bench.to(1.0);
    bench
}

fn flight(part: &str, more: &str, turns: f64, speed: f64, wind: f64) -> String {
    format!(
        "components
            air = foundation.signal.sources.constant(c = {{{wind}, 'm/s'}});
            shaft = constant_angular_velocity(w0 = {{{}, 'rad/s'}});
            blade = {part}({more});
            body = constant_velocity(v0 = {{{speed}, 'm/s'}});
          end
          connections
            connect(air.y, blade.wind); connect(shaft.R, blade.A); connect(blade.P, body.R);
            connect(shaft.C, *); connect(body.C, *);
          end",
        2.0 * PI * turns
    )
}

/// A propeller at a height in metres, which a signal gives.
fn high(height: f64, turns: f64, speed: f64) -> Bench {
    let sections = flight("propulsion.air.propeller", "", turns, speed, 0.0)
        .replacen(
            "components",
            &format!(
                "components\nheight = foundation.signal.sources.constant(c = {{{height}, 'm'}});"
            ),
            1,
        )
        .replacen("connections", "connections\nconnect(height.y, blade.height);", 1);
    let mut bench = Bench::new(PACKS, &sections);
    bench.to(1.0);
    bench
}

/// The value between the points of a curve over the advance ratios 0, 0.1 ... 0.9.
fn between(curve: &[f64], ratio: f64) -> f64 {
    let mut rest = ratio * 10.0;
    for points in curve.windows(2) {
        if rest <= 1.0 {
            return points[0] * (1.0 - rest) + points[1] * rest;
        }
        rest -= 1.0;
    }
    panic!("{ratio} is outside the curve");
}

#[test]
fn thrust_and_power_follow_the_closed_form() {
    for (turns, ratio) in [(50.0, 0.0), (90.0, 0.35), (120.0, 0.62), (70.0, 0.85)] {
        let speed = ratio * turns * DIAMETER;
        let mut bench = flying("", turns, speed, 0.0);
        let thrust = between(&C_T, ratio) * SEA * turns * turns * DIAMETER.powi(4);
        let power = between(&C_P, ratio) * SEA * turns.powi(3) * DIAMETER.powi(5);
        // The density at sea level is 1.2250 only to five digits.
        let exact = 101_325.0 / (287.052_87 * 288.15) / SEA;
        near(bench.value("blade.thrust"), thrust * exact, 1e-10);
        near(bench.value("blade.power"), power * exact, 1e-10);
        near(bench.value("blade.torque"), power * exact / (2.0 * PI * turns), 1e-10);
        let share = if thrust > 0.0 && ratio > 0.0 { thrust * speed / power } else { 0.0 };
        bench.is("blade.efficiency", share, 1e-10);
        let tips = (PI * turns * DIAMETER).hypot(speed);
        near(bench.value("blade.tip_mach"), tips / 340.294, 1e-5);
        assert!(bench.run.warnings().is_empty(), "{}", text(bench.run.warnings()));
    }
}

/// With a given density it is the propeller of the package `driveline`.
#[test]
fn it_agrees_with_the_propeller_of_the_driveline() {
    let curves = format!("advance = [0:0.1:0.9], C_T = {C_T:?}, C_P = {C_P:?}");
    for (turns, speed, wind) in [(80.0, 6.0, 2.0), (-50.0, -5.0, 0.0), (100.0, 0.0, 0.0)] {
        let ours = flying("air = propulsion.air.air_source.given", turns, speed, wind);
        let mut theirs =
            Bench::new(PACKS, &flight("driveline.loads.propeller", &curves, turns, speed, wind));
        theirs.to(1.0);
        near(ours.value("blade.thrust"), theirs.value("blade.F"), 1e-13);
        near(ours.value("blade.torque"), theirs.value("blade.t"), 1e-13);
        near(ours.value("blade.wake"), theirs.value("blade.wake"), 1e-12);
    }
}

/// The ratio of the thrusts is that of the densities in the published table, 0.74225 at 3000 m.
#[test]
fn thin_air_gives_less_thrust() {
    for (height, density) in [(3000.0, 0.90925), (10_000.0, 0.41351), (20_000.0, 0.088_910)] {
        let (low, top) = (high(0.0, 90.0, 8.0), high(height, 90.0, 8.0));
        let ratio = top.value("blade.thrust") / low.value("blade.thrust");
        near(ratio, density / SEA, 1e-4);
        near(top.value("blade.power") / low.value("blade.power"), ratio, 1e-12);
        near(top.value("blade.efficiency"), low.value("blade.efficiency"), 1e-12);
    }
}

/// The power that an ideal disk of the same size needs for the thrust, by the theory of
/// W. J. M. Rankine and R. E. Froude: thrust times the speed of the air in the disk.
fn ideal_power(thrust: f64, speed: f64, density: f64) -> f64 {
    let area = PI * DIAMETER * DIAMETER / 4.0;
    thrust * (speed / 2.0 + (speed * speed / 4.0 + thrust / (2.0 * density * area)).sqrt())
}

const MACH: &str = "axes = propulsion.air.curve_axes.mach";
const SPEED: &str = "axes = propulsion.air.curve_axes.speed";

#[test]
fn no_propeller_is_better_than_an_ideal_disk() {
    let density = 101_325.0 / (287.052_87 * 288.15);
    for axes in ["", MACH, SPEED] {
        for turns in [60.0, 200.0, 300.0, 380.0] {
            for ratio in [0.0, 0.05, 0.15, 0.25, 0.35, 0.45, 0.55, 0.65] {
                let speed = ratio * turns * DIAMETER;
                let bench = flying(axes, turns, speed, 0.0);
                let (thrust, power) = (bench.value("blade.thrust"), bench.value("blade.power"));
                let ideal = ideal_power(thrust, speed, density);
                assert!(thrust > 0.0 && ideal < power, "{axes} {turns} {ratio}: {ideal} {power}");
                let bound = thrust * speed / ideal;
                assert!(bench.value("blade.efficiency") <= bound, "{axes} {turns} {ratio}");
            }
        }
    }
}

/// Coefficients that are products of a line in the advance ratio and one in the
/// speed of the tips, which the table meets exactly halfway between its points.
#[test]
fn coefficients_follow_the_speed_of_the_tips() {
    let curves =
        "advance = [0, 1], C_T_tips = [0.1, 0.12; 0, 0], C_P_tips = [0.05, 0.09; 0.03, 0.07]";
    let density = 101_325.0 / (287.052_87 * 288.15);
    let sound = (1.4_f64 * 287.052_87 * 288.15).sqrt();
    let (turns, speed) = (200.0, 20.0);
    let ratio = speed / (turns * DIAMETER);
    let tips = (PI * turns * DIAMETER).hypot(speed) / sound;
    for (axis, share) in [
        (format!("{MACH}, tip_mach_points = [0.4, 0.8]"), (tips - 0.4) / 0.4),
        (
            format!("{SPEED}, speed_points = {{[9000, 15000], 'rpm'}}"),
            (turns * 60.0 - 9000.0) / 6000.0,
        ),
    ] {
        let mut bench = flying(&format!("{axis}, {curves}"), turns, speed, 0.0);
        let thrust = (0.1 + 0.02 * share) * (1.0 - ratio);
        let power = 0.05 + 0.04 * share - 0.02 * ratio;
        near(
            bench.value("blade.thrust"),
            thrust * density * turns.powi(2) * DIAMETER.powi(4),
            1e-10,
        );
        near(bench.value("blade.power"), power * density * turns.powi(3) * DIAMETER.powi(5), 1e-10);
        near(bench.value("blade.tip_mach"), tips, 1e-10);
        assert!(bench.run.warnings().is_empty(), "{}", text(bench.run.warnings()));
        bench.audit(&["shaft", "body"]);
    }
}

/// The same speed of the shaft is a higher Mach number where the air is cold.
#[test]
fn cold_air_is_slower_for_sound() {
    let (low, top) = (high(0.0, 200.0, 0.0), high(11_000.0, 200.0, 0.0));
    near(top.value("blade.tip_mach") / low.value("blade.tip_mach"), 340.29 / 295.15, 1e-4);
}

/// The tips meet the speed of the flight and the wind together.
#[test]
fn wind_makes_the_tips_faster() {
    for (speed, wind) in [(0.0, 25.0), (10.0, 15.0)] {
        let bench = flying("", 200.0, speed, wind);
        near(bench.value("blade.tip_mach"), (PI * 200.0 * DIAMETER).hypot(25.0) / 340.294, 1e-5);
    }
}

/// Beyond the last point with thrust, the power of the shaft grows at least as fast as that of the thrust.
#[test]
fn beyond_the_curves_the_thrust_needs_its_power() {
    let curves = "advance = [0, 0.5], C_T = [0.1, 0.06], C_P = [0.06, 0.05]";
    let (turns, ratio) = (100.0, 1.2);
    let bench = flying(curves, turns, ratio * turns * DIAMETER, 0.0);
    let density = 101_325.0 / (287.052_87 * 288.15);
    let power = ratio * 0.06 * density * turns.powi(3) * DIAMETER.powi(5);
    near(bench.value("blade.power"), power, 1e-10);
    assert!(text(bench.run.warnings()).contains("advance ratio is outside"));
}

#[test]
fn outside_the_curves_it_warns() {
    let warned =
        |more: &str, turns: f64, speed: f64| text(flying(more, turns, speed, 0.0).run.warnings());
    assert!(warned("", 50.0, 0.95 * 50.0 * DIAMETER).contains("advance ratio is outside"));
    // It sinks into its own wake.
    assert!(warned("", 50.0, -2.0).contains("advance ratio is outside"));
    assert!(warned(MACH, 400.0, 0.0).contains("last Mach number"));
    assert!(warned(SPEED, 400.0, 0.0).contains("last speed"));
    for more in ["", MACH, SPEED] {
        assert_eq!(warned(more, 370.0, 0.5 * 370.0 * DIAMETER), "");
        // Slow tips are below the first column, as in every start.
        assert_eq!(warned(more, 1.0, 0.0), "");
    }
}

/// A propeller that stands has neither thrust nor drag, and wind does not start it.
#[test]
fn it_stands_still_in_the_wind() {
    flying("", 0.0, 5.0, 3.0).is("blade.thrust", 0.0, 0.0).is("blade.torque", 0.0, 0.0);
    flying(MACH, 0.0, 0.0, 0.0).is("blade.thrust", 0.0, 0.0).is("blade.efficiency", 0.0, 0.0);
}

/// Turned by the air, it gives work to the shaft and brakes the body. It takes less than
/// 16/27 of the power of the wind through its disk, the limit of A. Betz.
#[test]
fn the_air_turns_it_at_a_high_advance_ratio() {
    let (turns, ratio) = (50.0, 0.85);
    let speed = ratio * turns * DIAMETER;
    for mut bench in [flying("", turns, speed, 0.0), flying("", turns, 0.0, speed)] {
        let given = -bench.value("blade.power");
        let wind = 0.5 * SEA * PI * DIAMETER * DIAMETER / 4.0 * speed.powi(3);
        assert!(bench.value("blade.thrust") < 0.0 && given > 0.0);
        assert!(given < 16.0 / 27.0 * wind, "{given} of {wind}");
        assert!(given < -bench.value("blade.thrust") * speed);
        bench.is("blade.efficiency", 0.0, 0.0);
    }
    let mut pulled = flying("", turns, speed, 0.0);
    assert!(pulled.value("blade.wake") > 0.0);
    pulled.audit(&["body"]);
}

#[test]
fn it_turns_and_flies_backward_like_ahead() {
    for more in ["", MACH, SPEED] {
        for speed in [0.0, 4.0, 10.0] {
            let (ahead, back) = (flying(more, 50.0, speed, 0.0), flying(more, -50.0, -speed, 0.0));
            near(back.value("blade.thrust"), -ahead.value("blade.thrust"), 1e-12);
            near(back.value("blade.torque"), -ahead.value("blade.torque"), 1e-12);
            near(back.value("blade.power"), ahead.value("blade.power"), 1e-12);
            near(back.value("blade.tip_mach"), ahead.value("blade.tip_mach"), 1e-12);
        }
    }
}

/// A flywheel gives its energy to the air and to a body that the thrust pushes.
#[test]
fn the_energy_of_a_start_closes() {
    for more in ["", MACH, SPEED] {
        let mut bench = Bench::new(
            PACKS,
            &format!(
                "components
                    climb = foundation.signal.sources.ramp(slope = {{300, 'm/s'}});
                    wheel = inertia(inertia = {{1e-3, 'kg*m^2'}}, w.value = {{1500, 'rad/s'}}, w.priority = priority.high);
                    blade = propulsion.air.propeller({more});
                    body = foundation.mechanical.translational.mass(mass = {{2, 'kg'}}, v.value = {{1, 'm/s'}}, v.priority = priority.high);
                  end
                  connections
                    connect(climb.y, blade.height); connect(wheel.J, blade.A); connect(blade.P, body.M);
                  end"
            ),
        );
        bench.to(5.0);
        let report = bench.audit(&[]);
        let kinetic = |w: f64, v: f64| 0.5e-3 * w * w + v * v;
        let lost = kinetic(1500.0, 1.0) - kinetic(bench.value("wheel.w"), bench.value("body.v"));
        let wake = report.account("blade").unwrap().dissipated;
        assert!(wake > 100.0 && bench.value("body.v") > 2.0, "{wake}");
        near(wake, lost, 1e-6);
    }
}

#[test]
fn it_refuses_what_makes_no_sense() {
    let refused = |more: &str, message: &str| {
        refuses(PACKS, &format!("propulsion.air.propeller({more})"), "A P", message);
    };
    refused("diameter = {0, 'mm'}", "diameter must be greater");
    refused(
        "advance = [0, 0.5], C_T = [0.1, 0.1], C_P = [0.04, 0.04]",
        "more power than the shaft",
    );
    // Only the second column is wrong.
    let wrong =
        "advance = [0, 0.5], C_T_tips = [0.1, 0.1; 0.05, 0.1], C_P_tips = [0.05, 0.05; 0.04, 0.04]";
    refused(&format!("{MACH}, tip_mach_points = [0.3, 0.6], {wrong}"), "more power than the shaft");
    refused("offset = {-200, 'K'}", "offset must be between");
}
