//! Parameters outside their range.

use std::sync::Arc;

use rustscape::solver::{Settings, Simulator, Start, StartProblem};

use crate::PACKS;
use crate::bench::{refuses, text, try_compile};

#[test]
fn bad_parameters_are_refused_with_a_reason() {
    for (part, nodes, message) in [
        ("control.driver(gain = {0, 'N*s/m'})", "", "gain must be"),
        ("control.driver(t_i = {0, 's'})", "", "t_i must be"),
        ("control.driver(most_braking = {0, 'N'})", "", "most_driving and most_braking must be"),
        ("control.driver(hold = {-1, 'N'})", "", "hold must be"),
        ("control.driver(slow = {0, 'm/s'})", "", "slow must be"),
        ("control.brake_blending(ratio = 0)", "", "ratio must be"),
        ("control.brake_blending(radius = {0, 'm'})", "", "radius must be"),
        ("control.brake_blending(share = 1.1)", "", "share must be"),
        ("control.brake_blending(brake_gain = {0, 'N*m/Pa'})", "", "brake_gain must be"),
        ("control.brake_blending(P_charge = {-1, 'W'})", "", "P_charge must be"),
        ("control.brake_blending(w_full = {20, 'rad/s'})", "", "w_none must be"),
        ("control.brake_blending(t_c = {0, 's'})", "", "t_c must be"),
        ("control.current_reference(L_q = {0.1, 'mH'})", "", "L_d must be"),
        ("control.current_reference(psi_m = {0, 'Wb'})", "", "psi_m must be"),
        ("control.current_reference(headroom = 0)", "", "headroom must be"),
        ("control.current_reference(P_most = {0, 'W'})", "", "t_most and P_most must be"),
        ("control.current_reference(pole_pairs = 0)", "", "pole_pairs must be"),
        ("control.current_controller(t_c = {0, 's'})", "", "t_c must be"),
        ("control.current_controller(R_s = {0, 'Ohm'})", "", "R_s must be"),
        ("control.current_controller(L_d = {0, 'H'})", "", "L_d and L_q must be"),
        ("cycles.urban(t_from = {-1, 's'})", "", "t_from must be"),
        ("drives.averaged_inverter(f_sw = {0, 'Hz'})", "p n H", "f_sw must be"),
        ("drives.averaged_inverter(V_data = {0, 'V'})", "p n H", "V_data must be"),
        ("drives.magnet_machine(pole_pairs = 1.5)", "R C", "pole_pairs must be"),
        ("drives.magnet_machine(L_q = {0, 'H'})", "R C", "L_d and L_q must be"),
        ("drives.magnet_machine(R_s = {0, 'Ohm'})", "R C", "R_s must be"),
        ("drives.magnet_machine(psi_m = {-1, 'Wb'})", "R C", "psi_m must be"),
        ("storage.power_load(power = {-1, 'W'})", "n", "power must be"),
        ("storage.power_load(v_least = {0, 'V'})", "n", "v_least must be"),
        ("storage.battery_pack(series = 0)", "n H", "series and parallel must be"),
        ("cars.electric_car(mass = {0, 'kg'})", "H", "mass must be"),
        ("cars.electric_car(gear_efficiency = 1.2)", "H", "efficiency must be"),
        ("cars.electric_car(regeneration = -1)", "H", "share must be"),
    ] {
        refuses(PACKS, &format!("vehicle.{part}"), nodes, message);
    }
}

/// The control of the currents gives voltages as shares of the direct one.
#[test]
fn a_drive_without_a_direct_voltage_says_so() {
    for model in ["turns", "phases", "pulses"] {
        let sections = format!(
            "components
               source = foundation.electrical.sources.dc_voltage(v0 = {{0, 'V'}});
               drive = vehicle.drives.traction_drive(model = vehicle.drives.detail.{model});
               road = foundation.mechanical.sources.constant_angular_velocity(w0 = {{100, 'rad/s'}});
               wanted = foundation.signal.sources.constant(c = {{50, 'N*m'}});
               air = foundation.thermal.sources.constant_temperature;
             end
             connections
               connect(wanted.y, drive.torque);
               connect(source.p, drive.p);
               connect(source.n, drive.n, *);
               connect(drive.R, road.R);
               connect(drive.C, road.C, *);
               connect(drive.H, air.B);
               connect(air.A, *);
             end"
        );
        let compiled = try_compile(PACKS, &sections).unwrap_or_else(|errors| panic!("{errors}"));
        let mut run = Simulator::new(Arc::new(compiled), Settings::default()).unwrap();
        let errors = text(&run.start(&Start::Targets).unwrap_err());
        for part in ["divides by zero", "`drive.controller.v_dc` is 0 V", "`source`: source.v = "] {
            assert!(errors.contains(part), "no {part} in {errors}");
        }
        let causes = run.explain_start(&Start::Targets);
        assert_eq!(causes.len(), 1);
        assert_eq!(causes[0].problem, StartProblem::Undefined, "{}", causes[0].message);
    }
}
