//! Fans, ducts, dampers and safety valves for air.

use std::f64::consts::PI;

use crate::{bench, closes, disc, near, quick, warnings};

/// Density of the dry air of the library at 1 atm and 20 degC.
const RHO: f64 = 101_325.0 / (287.117 * 293.15);

#[test]
fn a_fan_and_a_fitting_meet_where_their_curves_cross() {
    let run = |u: f64| {
        let mut run = bench(
            &format!(
                "x = piping.air.fan(rho_nominal = {{{RHO}, 'kg/m^3'}}); u = SS.constant(c = {u}); f = piping.air.fitting(K = 4); r1 = GE.reservoir; r2 = GE.reservoir;"
            ),
            "r1.A x.A; x.B f.A; f.B r2.A; u.y x.u",
        );
        run.to(2000.0);
        closes(&mut run, &["x"]);
        [run.value("x.V") * 3600.0, -run.value("x.dp"), run.value("x.P")]
    };
    // The parabola through 250, 200 and 60 Pa at 0, 200 and 400 m^3/h
    let bend = 90.0 / 80_000.0;
    let slope = (200.0 - 250.0 + bend * 40_000.0) / 200.0;
    let pipe = 4.0 * RHO / 2.0 / (3600.0 * disc(0.16)).powi(2);
    let flow = root_of(bend + pipe, -slope, -250.0);
    let [v, p, power] = run(1.0);
    near(v, flow, 1e-2);
    near(p, pipe * flow * flow, 2e-2);
    near(power, (12.0 + 0.04 * flow) / 0.7, 5e-3);
    // Half the speed: half the flow, a quarter of the pressure and an eighth of the power
    let [slow, less, little] = run(0.5);
    near(slow, v / 2.0, 1e-2);
    near(less, p / 4.0, 1e-2);
    near(little, power / 8.0, 1e-2);
}

/// Positive root of a x^2 + b x + c.
fn root_of(a: f64, b: f64, c: f64) -> f64 {
    (-b + (b * b - 4.0 * a * c).sqrt()) / (2.0 * a)
}

#[test]
fn a_fan_at_rest_starts_and_lets_air_through_backwards() {
    let mut run = quick(
        "x = piping.air.fan; u = SS.step(t_step = {5, 's'}, before = 0, after = 1); f = piping.air.fitting; r1 = GE.reservoir; r2 = GE.reservoir(p0 = {101355, 'Pa'});",
        "r1.A x.A; x.B f.A; f.B r2.A; u.y x.u",
    );
    run.to(4.0);
    assert!(run.value("x.V") < -0.01, "{}", run.value("x.V"));
    run.to(10.0);
    assert!(run.value("x.V") > 0.05, "{}", run.value("x.V"));
    closes(&mut run, &["x"]);
}

#[test]
fn a_duct_has_the_laminar_friction_of_its_shape() {
    // R. K. Shah and A. L. London: friction factor times Reynolds number of 56.91 for a square
    // and 62.19 for sides of 2:1
    for (width, height, shape) in [(0.1_f64, 0.1_f64, 56.91), (0.1, 0.05, 62.19)] {
        let flow = 1e-3;
        let mut run = bench(
            &format!("x = piping.air.duct(width = {{{width}, 'm'}}, height = {{{height}, 'm'}}, length = {{20, 'm'}}); q = GS.constant_mass_flow(mdot0 = {{{flow}, 'kg/s'}});
                r1 = GE.reservoir; r2 = GE.reservoir; air = TS.constant_temperature(T0 = {{293.15, 'K'}}); z = TE.reference;"),
            "r1.A q.A; q.B x.A; x.B r2.A; air.B x.H; air.A z.H",
        );
        run.to(2000.0);
        let hydraulic = 2.0 * width * height / (width + height);
        let speed = flow / RHO / (width * height);
        let fall = shape / 2.0 * 18.24e-6 * speed * 20.0 / hydraulic.powi(2);
        near(run.value("q.B.p") - 101_325.0, fall, 2e-3);
    }
}

#[test]
fn a_duct_loses_heat_through_its_walls() {
    let flow = 0.1;
    let mut run = quick(
        &format!("x = piping.air.duct(segments = 20, length = {{30, 'm'}}); q = GS.constant_mass_flow(mdot0 = {{{flow}, 'kg/s'}}); r1 = GE.reservoir(T0 = {{323.15, 'K'}}); r2 = GE.reservoir;
            air = TS.constant_temperature(T0 = {{273.15, 'K'}}); z = TE.reference;"),
        "r1.A q.A; q.B x.A; x.B r2.A; air.B x.H; air.A z.H",
    );
    run.to(3000.0);
    // Heat transfer inside by Dittus and Boelter for air, about 20 W/(m^2 K)
    let reynolds = flow * 0.2 / (18.24e-6 * 0.045);
    let inside = 0.023 * f64::powf(reynolds, 0.8) * 0.7125_f64.powf(0.3) * 25.72e-3 / 0.2;
    let whole = 1.0 / (1.0 / 1.5 + 1.0 / inside);
    let end = 50.0 * (-whole * 0.9 * 30.0 / (flow * 1004.7)).exp();
    near(323.15 - run.value("x.piece(20).cell.T"), 50.0 - end, 2e-2);
    closes(&mut run, &["q", "air", "z"]);
}

#[test]
fn a_damper_closes_like_the_disc_of_weisbach() {
    let mut run = quick(
        "x = piping.air.damper; s = SS.constant(c = 0.5); q = GS.constant_mass_flow(mdot0 = {0.03, 'kg/s'}); r1 = GE.reservoir; r2 = GE.reservoir;",
        "r1.A q.A; q.B x.A; x.B r2.A; s.y x.s",
    );
    run.to(1.0);
    // At 45 degrees the disc adds 18.7; the leak of 0.5 % takes a little of the pressure.
    let speed = 0.03 / RHO / disc(0.16);
    let share: f64 = 0.005 + 0.995 * (0.2_f64 / 18.9).sqrt();
    near(run.value("x.dp"), 0.2 / share.powi(2) * RHO / 2.0 * speed * speed, 1e-3);
    near(run.value("x.dp"), 18.9 * RHO / 2.0 * speed * speed, 0.1);
}

#[test]
fn a_safety_valve_for_air_chokes_at_the_speed_of_sound() {
    let mut run = quick(
        "x = piping.air.safety_valve(p_set = {8, 'bar'}); r1 = GE.reservoir(p0 = {10, 'bar'}); r2 = GE.reservoir;",
        "r1.A x.A; x.B r2.A",
    );
    run.to(1.0).is("x.lift", 1.0, 1e-9);
    // Saint-Venant and Wantzel
    let kappa: f64 = 1004.7 / (1004.7 - 287.117);
    let throat = (2.0 / (kappa + 1.0)).powf((kappa + 1.0) / (2.0 * (kappa - 1.0)));
    let most = 0.7 * PI * 0.01 * 0.01 / 4.0 * 1e6 * (kappa / (287.117 * 293.15)).sqrt() * throat;
    near(run.value("x.seat.mdot"), most, 1e-3);
    closes(&mut run, &[]);
}

#[test]
fn a_vessel_for_air_is_kept_below_its_limit() {
    let mut run = quick(
        "x = piping.air.safety_valve; v = GE.constant_volume_chamber(volume = {0.5, 'm^3'}, p.value = {8, 'bar'}); q = GS.constant_mass_flow(mdot0 = {0.02, 'kg/s'}); r1 = GE.reservoir; r2 = GE.reservoir;
            air = TS.constant_temperature(T0 = {293.15, 'K'}); z = TE.reference;",
        "r1.A q.A; q.B v.A x.A; x.B r2.A; air.B v.H; air.A z.H",
    );
    let (mut highest, mut lowest): (f64, f64) = (0.0, f64::MAX);
    for step in 1..=1200 {
        run.to(f64::from(step));
        let over = run.value("v.p") - 101_325.0;
        highest = highest.max(over);
        if run.value("x.count") > 0.0 {
            lowest = lowest.min(over);
        }
    }
    near(highest, 10e5, 1e-2);
    near(lowest, 9e5, 1e-2);
    // 1 bar in 0.5 m^3 at one temperature is what the source brings between two openings.
    let first = (10e5 + 101_325.0 - 8e5) * 0.5 / (287.117 * 293.15) / 0.02;
    // While it is open, more flows out than in.
    let gas = 1e5 * 0.5 / (287.117 * 293.15);
    let kappa: f64 = 1004.7 / (1004.7 - 287.117);
    let throat = (2.0 / (kappa + 1.0)).powf((kappa + 1.0) / (2.0 * (kappa - 1.0)));
    let out = 0.7 * disc(0.01) * 10.5e5 * (kappa / (287.117 * 293.15)).sqrt() * throat;
    let cycle = gas / 0.02 + gas / (out - 0.02);
    let expected = 1.0 + (1200.0 - first) / cycle;
    assert!((run.value("x.count") - expected).abs() < 2.0, "{} {expected}", run.value("x.count"));
    assert!(warnings(&run).is_empty(), "{}", warnings(&run));
}
