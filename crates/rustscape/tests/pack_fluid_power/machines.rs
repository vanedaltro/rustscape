//! Pumps and motors: efficiencies at the nominal point, leak and friction away from
//! it, and the pressure that a compensator holds.

use std::f64::consts::PI;

use crate::oil::{density, work};
use crate::{ATM, BAR, bench, near, root};

const D: f64 = 45e-6 / (2.0 * PI);
const W: f64 = 1500.0 * PI / 30.0;
const NU: f64 = 46e-6;

/// A machine between two pressures, in bar above the air, with a shaft that turns.
fn turned(part: &str, suction: f64, outlet: f64, rpm: f64, u: f64) -> String {
    // The efficiencies hold at the density of the mean pressure.
    let rho = density(ATM + f64::midpoint(suction, outlet) * BAR);
    format!(
        "components
           oil = F.liquids.oil;
           low = I.reservoir(p0 = {{{}, 'Pa'}});
           high = I.reservoir(p0 = {{{}, 'Pa'}});
           command = SS.constant(c = {u});
           shaft = MS.constant_angular_velocity(w0 = {{{rpm}, 'rpm'}});
           x = F.machines.{part}(rho_nominal = {{{rho}, 'kg/m^3'}});
         end
         connections
           connect(oil.A, low.A, x.A); connect(high.A, x.B);
           connect(shaft.R, x.R); connect(shaft.C, x.C, *);
           connect(command.y, x.u);
         end",
        ATM + suction * BAR,
        ATM + outlet * BAR
    )
}

#[test]
fn a_pump_has_the_efficiencies_of_its_data_sheet() {
    let mut run = bench(&turned("variable_pump", 0.0, 200.0, 1500.0, 1.0));
    run.to(1e-3);
    let (dp, rho) = (200.0 * BAR, density(ATM + 100.0 * BAR));
    let (q, t) = (run.value("x.mdot") / rho, run.value("x.t"));
    near(q, 0.95 * D * W, 1e-9);
    // The friction uses sqrt(dp^2 + (1 bar)^2), which is 1.25e-5 more.
    near(q * dp / (t * W), 0.88, 2e-6);
    let hydraulic = run.value("x.mdot") * work(ATM, ATM + dp);
    near(run.value("x.heat"), t * W - hydraulic, 1e-7);

    // Half the displacement, half the speed and 100 bar: the leak halves, and of the
    // friction the viscous part halves with the speed and the other with the pressure.
    let mut run = bench(&turned("variable_pump", 0.0, 100.0, 750.0, 0.5));
    run.to(1e-3);
    let leak = 0.05 * D * W * 0.5;
    near(run.value("x.mdot") / density(ATM + 50.0 * BAR), 0.25 * D * W - leak, 1e-6);
    let loss = (0.95 / 0.88 - 1.0) * D * dp;
    near(run.value("x.t"), 0.5 * D * dp / 2.0 + 0.5 * loss, 1e-5);

    // Turned round, it pumps from B to A against the same pressure at A.
    let mut run = bench(&turned("variable_pump", 200.0, 0.0, 1500.0, -1.0));
    run.to(1e-3);
    near(run.value("x.mdot") / rho, -0.95 * D * W, 1e-9);
    near(run.value("x.t") * W, 0.95 * D * W * dp / 0.88, 2e-6);
}

#[test]
fn a_motor_has_the_efficiencies_of_its_data_sheet() {
    let mut run = bench(&turned("variable_motor", 200.0, 0.0, 1500.0, 1.0));
    run.to(1e-3);
    let (dp, rho) = (200.0 * BAR, density(ATM + 100.0 * BAR));
    let (q, t) = (run.value("x.mdot") / rho, -run.value("x.t"));
    near(q, D * W / 0.95, 1e-9);
    near(t * W / (q * dp), 0.88, 2e-6);
    let hydraulic = run.value("x.mdot") * work(ATM, ATM + dp);
    near(run.value("x.heat"), hydraulic - t * W, 1e-7);
}

/// The compensated pump feeds a chamber that empties through a throttle.
fn compensated(area: &str) -> String {
    format!(
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           shaft = MS.constant_angular_velocity(w0 = {{1500, 'rpm'}});
           x = F.machines.compensated_pump;
           line = I.constant_volume_chamber(volume = {{1, 'l'}}, p.value = {{150, 'bar'}});
           relief = F.valves.relief_valve(p_set = {{230, 'bar'}});
           load = F.valves.throttle(area = {area});
         end
         connections
           connect(oil.A, tank.A, x.A, load.B, relief.B);
           connect(x.B, line.A, load.A, relief.A);
           connect(shaft.R, x.R); connect(shaft.C, x.C, *);
         end"
    )
}

#[test]
fn a_compensated_pump_holds_its_pressure() {
    let mut run = bench(&compensated("{5, 'mm^2'}"));
    run.to(2.0);
    // Leak coefficient from the volumetric efficiency at 870 kg/m^3
    let leakage = 0.05 * NU * 870.0 * W / (200.0 * BAR);
    let p = root(ATM + 185.0 * BAR, ATM + 200.0 * BAR, |p| {
        let (dp, rho) = (p - ATM, density(f64::midpoint(p, ATM)));
        let share = ((200.0 * BAR - dp) / (10.0 * BAR)).clamp(0.0, 1.0);
        let pumped = rho * (share * D * W - leakage * D * dp / (rho * NU));
        pumped - crate::oil::opening(5e-6, p, ATM)
    });
    near(run.value("line.p"), p, 1e-6);
    let share = (200.0 * BAR - (p - ATM)) / (10.0 * BAR);
    assert!(share > 0.1 && share < 0.9, "{share}");
    run.is("x.y", share, 1e-5);
    // Its compensator is a state, and still the pump keeps none of the work of the shaft.
    let report = run.audit(&["shaft"]);
    let account = report.account("x").unwrap();
    let work = report.account("shaft").unwrap().supplied;
    assert!(work > 1e4 && account.stored.abs() < 1e-9 * work, "{report}");
    // It gives the rest to the oil, which loses it in the valves but for what the line holds.
    let part = |name: &str| report.account(name).unwrap();
    let line = part("line").stored;
    let given = part("load").dissipated + part("relief").dissipated + line;
    assert!(given > 0.5 * work && line > 0.0, "{report}");
    near(account.dissipated, work - given, 1e-6);
}

#[test]
fn a_pump_drives_a_motor() {
    // A transmission: the motor turns a load with friction. All power becomes heat.
    let mut run = bench(
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           shaft = MS.constant_angular_velocity(w0 = {1500, 'rpm'});
           pump = F.machines.variable_pump;
           motor = F.machines.variable_motor;
           line = I.constant_volume_chamber(volume = {0.5, 'l'});
           rotor = foundation.mechanical.rotational.inertia(inertia = {0.05, 'kg*m^2'});
           load = foundation.mechanical.rotational.damper(D = {0.5, 'N*m*s/rad'});
         end
         connections
           connect(oil.A, tank.A, pump.A, motor.B);
           connect(pump.B, line.A, motor.A);
           connect(shaft.R, pump.R); connect(shaft.C, pump.C, motor.C, load.C, *);
           connect(motor.R, rotor.I, load.R);
         end",
    );
    run.to(3.0);
    let input = run.value("pump.t") * run.value("pump.w");
    let speed = run.value("motor.w");
    let lost = run.value("pump.heat") + run.value("motor.heat");
    near(input, lost + 0.5 * speed * speed, 1e-6);
    assert!(speed > 0.5 * W && speed < 0.95 * W, "{speed}");
}
