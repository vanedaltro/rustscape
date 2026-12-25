//! Friction of rolling bearings with load, speed and temperature.

use std::f64::consts::PI;

use crate::bench::{Bench, account};
use crate::near;

/// The torque after Palmgren, with the units of his formulas: N*mm, mm, rpm and
/// mm^2/s, and the load part from the load relative to the static rating.
fn palmgren(viscosity: f64, rpm: f64, load: f64) -> f64 {
    let d: f64 = 38.5;
    let product = viscosity * rpm;
    let oil = if product >= 2000.0 {
        2.0 * 1e-7 * product.powf(2.0 / 3.0) * d.powi(3)
    } else {
        // Usually written as 160e-7, which is this number rounded.
        2.0 * 1e-7 * 2000_f64.powf(2.0 / 3.0) * d.powi(3)
    };
    let rolling = 5e-4 * (load / 7800.0).powf(0.55) * load * d;
    (oil + rolling) / 1000.0
}

fn turning(rpm: f64, load: f64, kelvin: f64) -> Bench {
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                press = foundation.signal.sources.constant(c = {{{load}, 'N'}});
                drive = constant_angular_velocity(w0 = {{{rpm}, 'rpm'}});
                bearing = driveline.bearings.rolling_bearing(temperature = {{{kelvin}, 'K'}});
              end
              connections
                connect(press.y, bearing.load); connect(drive.R, bearing.R);
                connect(drive.C, bearing.C, *);
              end"
        ),
    );
    bench.to(1.0);
    bench
}

#[test]
fn a_bearing_follows_the_formulas_of_palmgren() {
    // The viscosities are those of the data sheet at 40 and 100 degC.
    for (rpm, load, kelvin, viscosity) in [
        (3000.0, 500.0, 313.15, 110.0),
        (3000.0, 500.0, 373.15, 11.0),
        (3000.0, 4000.0, 373.15, 11.0),
        (12_000.0, 500.0, 313.15, 110.0),
        (10.0, 500.0, 313.15, 110.0),
        (-3000.0, -500.0, 313.15, 110.0),
    ] {
        let mut bench = turning(rpm, load, kelvin);
        let torque = palmgren(viscosity, rpm.abs(), load.abs()) * rpm.signum();
        near(bench.value("bearing.t"), torque, 1e-9);
        account(&bench.audit(&["drive"]), "bearing", 0.0, torque * rpm * PI / 30.0);
    }
    // Without a load, only the oil is left.
    near(turning(3000.0, 0.0, 313.15).value("bearing.t"), palmgren(110.0, 3000.0, 0.0), 1e-9);
    // log10(log10(nu + 0.7)) is a straight line over log10(T): in the middle of the
    // logarithms of both temperatures it has the mean value.
    let inner = |nu: f64| (nu + 0.7).log10().log10();
    let middle = f64::sqrt(313.15 * 373.15);
    let nu = 10_f64.powf(10_f64.powf(f64::midpoint(inner(110.0), inner(11.0)))) - 0.7;
    near(turning(3000.0, 500.0, middle).value("bearing.t"), palmgren(nu, 3000.0, 500.0), 1e-9);
}

#[test]
fn a_bearing_holds_a_small_torque() {
    let slowest = palmgren(1.0, 0.0, 500.0);
    for (share, moves) in [(1.49, false), (1.51, true)] {
        let mut bench = Bench::new(
            "driveline",
            &format!(
                "components
                    press = foundation.signal.sources.constant(c = {{500, 'N'}});
                    push = constant_torque(t0 = {{{}, 'N*m'}});
                    wheel = inertia;
                    bearing = driveline.bearings.rolling_bearing;
                  end
                  connections
                    connect(press.y, bearing.load); connect(push.R, wheel.I, bearing.R);
                    connect(push.C, bearing.C, *);
                  end",
                share * slowest
            ),
        );
        bench.to(1.0);
        assert_eq!(bench.value("wheel.w") > 0.1, moves);
    }
}

/// A bearing warms up, its oil becomes thinner, and it settles where its heat
/// is what the housing gives away.
#[test]
fn a_warm_bearing_runs_more_easily() {
    let mut bench = Bench::new(
        "driveline",
        "components
            press = foundation.signal.sources.constant(c = {1000, 'N'});
            drive = constant_angular_velocity(w0 = {6000, 'rpm'});
            bearing = driveline.bearings.rolling_bearing(heat_port = true);
            housing = foundation.thermal.elements.mass(mass = {0.5, 'kg'}, T.value = {293.15, 'K'});
            wall = foundation.thermal.elements.resistance(resistance = {0.5, 'K/W'});
            room = foundation.thermal.sources.constant_temperature(T0 = {293.15, 'K'});
          end
          connections
            connect(press.y, bearing.load); connect(drive.R, bearing.R); connect(drive.C, bearing.C, *);
            connect(bearing.H, housing.M, wall.A); connect(wall.B, room.B); connect(room.A, *);
          end",
    );
    let cold = bench.to(1e-3).value("bearing.t");
    bench.to(5000.0);
    let warm = bench.value("bearing.t");
    assert!(warm < 0.7 * cold, "{cold} {warm}");
    let heat = warm * 6000.0 * PI / 30.0;
    near(bench.value("housing.T"), 293.15 + 0.5 * heat, 1e-6);
}
