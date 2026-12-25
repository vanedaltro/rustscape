//! Parts with the thermal liquid domain.

use std::f64::consts::PI;

use crate::{ATM, BAR, Flows, bench, held, near, quick};

/// Density and viscosity of the default oil, written out again.
fn density(p: f64, t: f64) -> f64 {
    860.0 * (1.0 + (p - ATM) / 1.5e9 - 7e-4 * (t - 313.15))
}

fn viscosity(t: f64) -> f64 {
    let height = |nu: f64| (nu + 0.7_f64).log10().log10();
    let slope = (height(46.0) - height(6.8)) / (373.15_f64 / 313.15).log10();
    let turned = height(46.0) - slope * (t / 313.15).log10();
    (10_f64.powf(10_f64.powf(turned)) - 0.7) * 1e-6
}

const D: f64 = 45e-6 / (2.0 * PI);
const W: f64 = 1500.0 * PI / 30.0;

fn machine(part: &str, suction: f64, outlet: f64, kelvin: f64) -> String {
    format!(
        "components
           oil = F.thermal.oil;
           low = TL.reservoir(p0 = {{{}, 'Pa'}}, T0 = {{{kelvin}, 'K'}});
           high = TL.reservoir(p0 = {{{}, 'Pa'}}, T0 = {{{kelvin}, 'K'}});
           shaft = MS.constant_angular_velocity(w0 = {{1500, 'rpm'}});
           command = SS.constant;
           x = F.thermal.{part};
         end
         connections
           connect(oil.A, low.A, x.A); connect(high.A, x.B); connect(command.y, x.u);
           connect(shaft.R, x.R); connect(shaft.C, x.C, *);
         end",
        ATM + suction * BAR,
        ATM + outlet * BAR
    )
}

#[test]
fn hot_oil_leaks_more_and_rubs_less() {
    // The efficiencies hold for 46 mm^2/s, which this oil has at 40 degC.
    let dp = 200.0 * BAR;
    let (leak, loss) = (0.05 * D * W, 0.95 / 0.88 - 1.0);
    for kelvin in [293.15, 313.15, 343.15] {
        let rho = density(ATM + dp / 2.0, kelvin);
        // Dynamic viscosity relative to the nominal one
        let ratio = viscosity(kelvin) * rho / (46e-6 * 870.0);
        let mut run = bench(&machine("variable_pump", 0.0, 200.0, kelvin));
        run.to(1e-3);
        let (mdot, t) = (run.value("x.mdot"), run.value("x.t"));
        // The table holds the viscosity at every 10 degC.
        let near_table = 3e-3;
        near(mdot / rho, D * W - leak / ratio, near_table);
        near(t, D * dp * (1.0 + 0.7 * loss + 0.3 * loss * ratio), near_table);
        // The shaft's work arrives in the oil.
        near(run.value("x.work"), t * W, 1e-9);

        let loss = 1.0 - 0.88 / 0.95;
        let mut run = bench(&machine("variable_motor", 200.0, 0.0, kelvin));
        run.to(1e-3);
        near(run.value("x.mdot") / rho, D * W * (1.0 + (1.0 / 0.95 - 1.0) / ratio), near_table);
        near(-run.value("x.t"), D * dp * (1.0 - 0.7 * loss - 0.3 * loss * ratio), near_table);
    }
}

fn opening(area: f64, from: f64, to: f64) -> f64 {
    let rho = density(f64::midpoint(from, to), 293.15);
    let speed = 1.0 - (area / 1e-3).powi(2);
    let bore = (4.0 * area / PI).sqrt();
    let turning = rho / 2.0 * speed * (150.0 * viscosity(293.15) / (0.64 * bore)).powi(2);
    let dp = from - to;
    0.64 * area * (2.0 * rho / speed).sqrt() * dp / (dp * dp + turning * turning).powf(0.25)
}

#[test]
fn thermal_valves_throttle_like_the_others() {
    let mut run = held("thermal", "thermal.throttle", "A=100 B=20 s:0.5");
    run.to(1e-3);
    near(run.value("x.mdot"), 0.5 * opening(30e-6, ATM + 100.0 * BAR, ATM + 20.0 * BAR), 1e-5);
    let mut run = held("thermal", "thermal.valve_4_3", "P=100 A=60 B=40 T=0 s:1");
    run.to(1e-3);
    let flow = |from: f64, to: f64| opening(30e-6, ATM + from * BAR, ATM + to * BAR);
    near(run.value("x.pa.mdot"), flow(100.0, 60.0), 1e-5);
    near(run.value("x.bt.mdot"), flow(40.0, 0.0), 1e-5);
    near(run.value("x.pb.mdot"), 1e-4 * flow(100.0, 40.0), 1e-4);
}

#[test]
fn throttled_oil_becomes_warmer() {
    // With h = cp (T - T_ref) + (1 - alpha T_ref)(p - p_ref)/rho_40, 200 bar warm the oil by
    // (1 - alpha T_ref) dp/(rho_40 cp).
    let mut run = Flows::new(
        "components
           oil = F.thermal.oil;
           high = TL.reservoir(p0 = {20101325, 'Pa'});
           low = TL.reservoir;
           x = F.thermal.throttle(area = {5, 'mm^2'});
           middle = TL.constant_volume_chamber(volume = {0.1, 'l'});
           out = F.thermal.throttle(area = {900, 'mm^2'});
           nothing = foundation.thermal.elements.perfect_insulator;
         end
         connections
           connect(oil.A, high.A, x.A); connect(x.B, middle.A, out.A); connect(out.B, low.A);
           connect(middle.H, nothing.H);
         end",
        &["middle"],
    );
    run.to(5.0);
    let rise = (1.0 - 7e-4 * 313.15) * 200.0 * BAR / (860.0 * 1950.0);
    near(run.value("middle.T") - 293.15, rise, 1e-3);
    run.closes(&["high", "low"], 1e-6);
}

#[test]
fn a_power_unit_warms_up_to_what_its_tank_gives_off() {
    let mut run = quick(
        "components
           unit = F.systems.power_unit;
           work = foundation.signal.continuous.integrator;
         end
         connections
           connect(unit.work_in, work.u);
         end",
    );
    // All work of the first ten minutes is in the oil or went through the walls.
    run.to(1e-6);
    let start = run.value("unit.tank.energy") + run.value("unit.line.energy");
    let mut given = 0.0;
    let mut last = run.value("unit.tank.Q");
    let steps = 300;
    for k in 1..=steps {
        run.to(f64::from(k) * 600.0 / f64::from(steps));
        let now = run.value("unit.tank.Q");
        given += f64::midpoint(last, now) * 600.0 / f64::from(steps);
        last = now;
    }
    let stored = run.value("unit.tank.energy") + run.value("unit.line.energy") - start;
    // The tank also lifts its own surface against the air as it expands.
    let level = run.value("unit.tank.h") - 0.33;
    let air = ATM * 0.12 * level;
    let mass = run.value("unit.tank.mass");
    let weight = mass * 9.81 * level / 2.0;
    near(stored + air + weight - given, run.value("work.y"), 1e-4);

    run.to(36_000.0);
    let rise = run.value("unit.T") - 293.15;
    near(rise, run.value("unit.work_in") / 20.0, 1e-4);
    assert!(rise > 20.0 && rise < 70.0, "{rise}");
}
