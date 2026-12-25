//! Inverter and machine in the frame of the rotor, and the three degrees of detail.

use crate::bench::{Bench, text, tight};
use crate::{PACKS, by_hand, car, simulator};

/// An inverter with fixed voltages at a machine with a fixed speed.
fn at_speed(u: [f64; 2], w: f64) -> Bench {
    let sections = format!(
        "components
            source = foundation.electrical.sources.dc_voltage(v0 = {{360, 'V'}});
            share = foundation.signal.sources.constant(c = [{}, {}]);
            inverter = vehicle.drives.averaged_inverter;
            machine = vehicle.drives.magnet_machine(w_rotor.value = {{{w}, 'rad/s'}});
            drive = constant_angular_velocity(w0 = {{{w}, 'rad/s'}});
            housing = foundation.thermal.sources.constant_temperature(T0 = {{373.15, 'K'}});
          end
          connections
            connect(share.y, inverter.u);
            connect(source.p, inverter.p);
            connect(source.n, inverter.n, *);
            connect(inverter.s, machine.s);
            connect(machine.R, drive.R);
            connect(machine.C, drive.C, *);
            connect(inverter.H, housing.B);
            connect(housing.A, *);
          end",
        u[0], u[1]
    );
    Bench::new(PACKS, &sections)
}

/// Motor, generator, and nearly without a current. The losses are compared with
/// a sum over the three phases and a whole turn.
#[test]
fn losses_of_the_averaged_inverter_are_those_of_three_phases() {
    for (u, w) in [([-0.35, 0.75], 400.0), ([-0.2, 0.4], 280.0), ([0.0, 0.1], 48.0)] {
        let mut bench = at_speed(u, w);
        bench.to(1.0);
        let i = ["machine.i(1)", "machine.i(2)"].map(|name| bench.value(name));
        let v = ["inverter.s.v(1)", "inverter.s.v(2)"].map(|name| bench.value(name));
        let loss = by_hand::inverter_loss(v, i, 360.0, 100.0);
        assert!(loss > 1.0, "{i:?} A lose only {loss} W");
        bench.is("inverter.loss", loss, 0.005 * loss);
        let power = v[0] * i[0] + v[1] * i[1];
        let from_source = bench.value("inverter.i_p") * 360.0;
        assert!(
            (from_source - power - bench.value("inverter.loss")).abs() < 1e-6 * from_source.abs()
        );
    }
}

/// The steady currents solve two linear equations.
#[test]
fn the_machine_has_the_torque_of_its_equations() {
    let w = 400.0;
    let mut bench = at_speed([-0.35, 0.75], w);
    bench.to(1.0);
    let v = ["inverter.s.v(1)", "inverter.s.v(2)"].map(|name| bench.value(name));
    let (r, x_d, x_q) = (0.01, 4.0 * w * 0.15e-3, 4.0 * w * 0.35e-3);
    let psi = f64::sqrt(1.5) * 0.075;
    let behind = v[1] - 4.0 * w * psi;
    let whole = r * r + x_d * x_q;
    let (i_d, i_q) = ((r * v[0] + x_q * behind) / whole, (r * behind - x_d * v[0]) / whole);
    bench.is("machine.i(1)", i_d, 1e-5 * i_d.abs()).is("machine.i(2)", i_q, 1e-5 * i_q.abs());
    let torque = 4.0 * (psi - 0.2e-3 * i_d) * i_q;
    bench.is("machine.t_e", torque, 1e-5 * torque.abs());
}

/// A step of the current without losses in the inverter: a first-order lag.
#[test]
fn currents_follow_with_the_wanted_time_constant() {
    let none = "V_switch = {zeros(6, 2), 'V'}, V_diode = {zeros(6, 2), 'V'}";
    let sections = format!(
        "components
            source = foundation.electrical.sources.dc_voltage(v0 = {{360, 'V'}});
            wanted = foundation.signal.sources.constant(c = {{[-20, 50], 'A'}});
            volts = foundation.signal.sources.constant(c = {{360, 'V'}});
            turning = foundation.signal.sources.constant(c = {{300, 'rad/s'}});
            controller = vehicle.control.current_controller(t_c = {{3, 'ms'}});
            inverter = vehicle.drives.averaged_inverter({none});
            machine = vehicle.drives.magnet_machine(w_rotor.value = {{300, 'rad/s'}});
            drive = constant_angular_velocity(w0 = {{300, 'rad/s'}});
            housing = foundation.thermal.sources.constant_temperature(T0 = {{298.15, 'K'}});
          end
          connections
            connect(wanted.y, controller.i_ref);
            connect(volts.y, controller.v_dc);
            connect(turning.y, controller.w);
            connect(inverter.i_dq, controller.i);
            connect(controller.u, inverter.u);
            connect(source.p, inverter.p);
            connect(source.n, inverter.n, *);
            connect(inverter.s, machine.s);
            connect(machine.R, drive.R);
            connect(machine.C, drive.C, *);
            connect(inverter.H, housing.B);
            connect(housing.A, *);
          end"
    );
    let mut bench = Bench::new(PACKS, &sections);
    for time in [1e-3, 3e-3, 9e-3] {
        let reached = 1.0 - f64::exp(-time / 3e-3);
        bench.to(time);
        bench.is("machine.i(1)", -20.0 * reached, 1e-4).is("machine.i(2)", 50.0 * reached, 1e-4);
    }
}

/// Energy from the battery, and how much faster the machine became, shortly
/// after a driver put the foot down at 15 m/s. The mean torque decides about
/// the speed, whatever its ripple is.
fn detail(model: &str) -> [f64; 2] {
    let plan = "foundation.signal.sources.constant(c = {18, 'm/s'})";
    let options = format!("v_start = {{15, 'm/s'}}, model = vehicle.drives.detail.{model}");
    let mut run = simulator(&car(plan, &options));
    run.advance(0.01).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let value = |name: &str| run.value(name).unwrap();
    [value("car.used"), value("car.drive.machine.w") - 9.0 * 15.0 / 0.31]
}

/// 2 % is what the package electrical promises for averages and pulses.
#[test]
fn averages_waves_and_pulses_agree() {
    let turns = detail("turns");
    assert!(turns[0] > 20.0 && turns[1] > 0.3, "{turns:?}");
    for model in ["phases", "pulses"] {
        let other = detail(model);
        println!("turns {turns:?}, {model} {other:?}");
        for (one, other) in turns.iter().zip(&other) {
            assert!((other / one - 1.0).abs() < 0.02, "{model}: {other}, turns: {one}");
        }
    }
}

#[test]
fn the_audit_of_the_drive_is_closed() {
    use crate::bench::Store;
    let machine = Store {
        part: "machine".to_owned(),
        variables: ["machine.i(1)", "machine.i(2)"].map(str::to_owned).to_vec(),
        energy: std::sync::Arc::new(|i| 0.075e-3 * i[0] * i[0] + 0.175e-3 * i[1] * i[1]),
    };
    let sections = "components
            source = foundation.electrical.sources.dc_voltage(v0 = {360, 'V'});
            share = foundation.signal.sources.constant(c = [-0.2, 0.5]);
            inverter = vehicle.drives.averaged_inverter;
            machine = vehicle.drives.magnet_machine(w_rotor.value = {300, 'rad/s'});
            drive = constant_angular_velocity(w0 = {300, 'rad/s'});
            others = vehicle.storage.power_load;
            housing = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});
          end
          connections
            connect(share.y, inverter.u);
            connect(source.p, inverter.p, others.p);
            connect(source.n, inverter.n, others.n, *);
            connect(inverter.s, machine.s);
            connect(machine.R, drive.R);
            connect(machine.C, drive.C, *);
            connect(inverter.H, housing.B);
            connect(housing.A, *);
          end";
    let mut bench = Bench::with(PACKS, sections, tight(), &[machine]);
    let report = bench.to(0.1).audit(&["source", "drive"]);
    let load = report.account("others").unwrap();
    assert!((load.dissipated - 30.0).abs() < 1e-6, "{report}");
}

/// At a constant power P, a battery with E = 96 * 4.09 V and R = 22 mOhm * 96/36 + 10 mOhm
/// has two voltages, the roots of v^2 - E v + R P. The car has to start at the higher one.
/// At rest its drive needs less than 1 W, and the slow parts of the battery carry nothing yet.
#[test]
fn a_heavy_load_starts_at_the_higher_voltage() {
    let (open, r) = (96.0 * 4.09, 0.022 * 96.0 / 36.0 + 0.01);
    let plan = "foundation.signal.sources.constant(c = {0, 'm/s'})";
    for kilowatts in [0.3, 150.0, 200.0, 250.0] {
        let mut run = simulator(&car(plan, &format!("aux_power = {{{kilowatts}, 'kW'}}")));
        run.advance(1e-6).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        let v = run.value("car.others.v").unwrap();
        let higher = f64::midpoint(open, f64::sqrt(open * open - 4e3 * r * kilowatts));
        assert!((v - higher).abs() < 0.01, "{v} V at {kilowatts} kW, expected {higher} V");
    }
    // While it drives, too.
    let options = "v_start = {5, 'm/s'}, aux_power = {200, 'kW'}";
    let mut run = simulator(&car("foundation.signal.sources.constant(c = {5, 'm/s'})", options));
    run.advance(1.0).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    assert!(run.value("car.others.v").unwrap() > 300.0);
}
