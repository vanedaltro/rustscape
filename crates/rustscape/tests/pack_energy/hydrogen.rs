//! Fuel cells and electrolysers.

use crate::bench::{Bench, fails_to_start, text};
use crate::{PACKS, bench, full, near};

const FARADAY: f64 = 96_485.332_12;
const GAS: f64 = 8.314_462_618;
/// Heat of joining hydrogen and oxygen to liquid water at 25 degrees, in joules for each mole.
const JOINING: f64 = 285.83e3;

/// Losses of a cell in volts and SI units: activation, resistance and concentration.
struct Losses {
    alpha: f64,
    j_0: f64,
    r: f64,
    j_lim: f64,
}

impl Losses {
    /// `through` is the current for each area that the electrodes carry, and `out` that of the terminals.
    fn at(&self, kelvins: f64, through: f64, out: f64) -> f64 {
        GAS * kelvins / (self.alpha * FARADAY) * (through / (2.0 * self.j_0)).asinh() + self.r * out
            - 0.04 * (1.0 - through / self.j_lim).ln()
    }
}

/// The reversible voltage for pressures in bar.
fn reversible(kelvins: f64, hydrogen: f64, oxygen: f64) -> f64 {
    1.229 - 0.846e-3 * (kelvins - 298.15)
        + GAS * kelvins / (2.0 * FARADAY) * (hydrogen * oxygen.sqrt()).ln()
}

const FUEL: Losses = Losses { alpha: 1.0, j_0: 1e-3, r: 0.15e-4, j_lim: 1.5e4 };
const SPLIT: Losses = Losses { alpha: 1.0, j_0: 1e-3, r: 0.18e-4, j_lim: 4e4 };

/// A part at a source that draws a current out of p.
#[track_caller]
fn drawing(part: &str, amperes: f64) -> Bench {
    let mut run = bench(&format!(
        "components
           x = energy.hydrogen.{part};
           s = ES.dc_current(i0 = {{{amperes}, 'A'}});
         end
         connections
           connect(x.p, s.p); connect(x.n, s.n, *);
         end"
    ));
    run.to(1e-3);
    run
}

#[test]
fn a_fuel_cell_has_three_losses() {
    for (amperes, part, kelvins, hydrogen, oxygen) in [
        (0.0, "fuel_cell", 333.15, 1.0, 0.21),
        (5.0, "fuel_cell", 333.15, 1.0, 0.21),
        (70.0, "fuel_cell", 333.15, 1.0, 0.21),
        (145.0, "fuel_cell", 333.15, 1.0, 0.21),
        (
            40.0,
            "fuel_cell(T_fixed = {350, 'K'}, p_hydrogen = {2, 'bar'}, p_oxygen = {3, 'bar'}, x_O2 = 1)",
            350.0,
            2.0,
            3.0,
        ),
    ] {
        let c = amperes / 0.01;
        let volts = reversible(kelvins, hydrogen, oxygen) - FUEL.at(kelvins, c + 20.0, c);
        let mut run = drawing(part, amperes);
        run.is("x.v", 50.0 * volts, 1e-7);
        run.is("x.power", 50.0 * volts * amperes, 1e-5);
        // Faraday: every mole of hydrogen gives two moles of electrons in each cell.
        let moles = 50.0 * (amperes + 0.2) / (2.0 * FARADAY);
        near(run.value("x.hydrogen"), moles * 2.015_88e-3, 1e-9);
        near(run.value("x.oxygen"), moles / 2.0 * 31.9988e-3, 1e-9);
        near(run.value("x.water"), run.value("x.hydrogen") + run.value("x.oxygen"), 1e-6);
        // The water leaves with 75.3 J/K for each mole.
        let heat = moles * JOINING - 50.0 * volts * amperes - moles * 75.3 * (kelvins - 298.15);
        near(run.value("x.heat"), heat, 1e-6);
        if amperes > 0.0 {
            run.audit(&["x", "s"]);
        }
    }
}

#[test]
fn the_default_stacks_have_the_size_that_they_promise() {
    let watts = drawing("fuel_cell", 70.0).value("x.power");
    assert!((1900.0..2300.0).contains(&watts), "{watts}");
    let watts = -drawing("electrolyser", -100.0).value("x.v") * -100.0;
    assert!((3600.0..4400.0).contains(&watts), "{watts}");
    // One ampere-hour uses 37.6 mg of hydrogen in each cell, which is a known number of the trade.
    let run = drawing("fuel_cell(j_leak = {0, 'A/cm^2'})", 10.0);
    near(run.value("x.hydrogen") * 3600.0 / (50.0 * 10.0), 37.6e-6, 1e-3);
}

#[test]
fn an_electrolyser_has_the_same_losses_the_other_way() {
    for amperes in [1.0, 50.0, 200.0, 380.0] {
        let c = amperes / 0.01;
        let volts = reversible(333.15, 1.0, 1.0) + SPLIT.at(333.15, c, c);
        let mut run = drawing("electrolyser", -amperes);
        run.is("x.v", 20.0 * volts, 1e-7);
        let moles = 20.0 * (amperes - 0.5) / (2.0 * FARADAY);
        near(run.value("x.hydrogen"), moles * 2.015_88e-3, 1e-9);
        near(run.value("x.oxygen"), moles / 2.0 * 31.9988e-3, 1e-9);
        near(run.value("x.water"), run.value("x.hydrogen") + run.value("x.oxygen"), 1e-6);
        let heat = 20.0 * volts * amperes - moles * JOINING - moles * 43.5 * 35.0;
        near(run.value("x.heat"), heat, 1e-6);
        run.audit(&["s"]);
    }
}

#[test]
fn an_electrolyser_at_1_48_volts_neither_warms_nor_cools() {
    // Without leakage and at 25 degrees, the electric power is all in the gas at 285.83 kJ/(2 F).
    let mut run = bench(
        "components
           x = energy.hydrogen.electrolyser(cells = 1, T_fixed = {298.15, 'K'}, j_leak = {0, 'A/cm^2'});
           s = ES.dc_voltage(v0 = {285.83e3/(2*96485.33212), 'V'});
         end
         connections
           connect(s.p, x.p); connect(s.n, x.n, *);
         end",
    );
    run.to(1e-3);
    assert!(run.value("x.i") > 1e-3);
    let watts = run.value("x.v") * run.value("x.i");
    run.is("x.heat", 0.0, 1e-9 * watts);
}

#[test]
fn hydrogen_fills_a_tank() {
    // 100 A for ten minutes into 50 litres that stay at 300 K, and oxygen into the open
    let mut run = bench(
        "components
           x = energy.hydrogen.electrolyser(gas_ports = true);
           s = ES.dc_current(i0 = {-100, 'A'});
           tank = GE.constant_volume_chamber(volume = {0.05, 'm^3'}, p.value = {2, 'bar'}, T.value = {300, 'K'});
           wall = TS.constant_temperature(T0 = {300, 'K'});
           zero = TE.reference;
           fuel = energy.hydrogen.hydrogen_gas;
           other = energy.hydrogen.oxygen_gas;
           open = GE.reservoir;
         end
         connections
           connect(x.p, s.p); connect(x.n, s.n, *);
           connect(x.H2, tank.A, fuel.A); connect(x.O2, open.A, other.A);
           connect(tank.H, wall.B); connect(wall.A, zero.H);
         end",
    );
    run.to(600.0);
    let moles = 20.0 * (100.0 - 0.5) / (2.0 * FARADAY) * 600.0;
    // The gas constant of the network has five digits.
    near(run.value("tank.p"), 2e5 + moles * GAS * 300.0 / 0.05, 1e-5);
    near(run.value("tank.mass"), 2e5 * 0.05 / (4124.5 * 300.0) + moles * 2.015_88e-3, 1e-7);
    near(run.value("open.mdot"), moles / 600.0 / 2.0 * 31.9988e-3, 1e-9);
    // The voltage follows the pressure in the tank.
    let hydrogen = run.value("tank.p") / 1e5;
    let volts = reversible(333.15, hydrogen, 1.01325) + SPLIT.at(333.15, 1e4, 1e4);
    run.is("x.v", 20.0 * volts, 1e-6);
    // The gases leave with 333.15 K.
    let warm = 35.0 * moles / 600.0 * (2.015_88e-3 * 14_290.0 + 31.9988e-3 / 2.0 * 919.0);
    let heat = 20.0 * volts * 100.0 - moles / 600.0 * JOINING - warm;
    near(run.value("x.heat"), heat, 1e-6);
    // The gases leave through ports, so what they take is no loss.
    run.audit(&["s"]);
}

#[test]
fn a_fuel_cell_empties_a_tank_and_takes_the_warmth_of_the_gas() {
    let mut run = bench(
        "components
           x = energy.hydrogen.fuel_cell(gas_ports = true, x_O2 = 1);
           s = ES.dc_current(i0 = {50, 'A'});
           tank = GE.reservoir(p0 = {1.5, 'bar'}, T0 = {320, 'K'});
           fuel = energy.hydrogen.hydrogen_gas;
           other = energy.hydrogen.oxygen_gas;
           store = GE.reservoir(p0 = {2, 'bar'}, T0 = {280, 'K'});
         end
         connections
           connect(x.p, s.p); connect(x.n, s.n, *);
           connect(x.H2, tank.A, fuel.A); connect(x.O2, store.A, other.A);
         end",
    );
    run.to(1e-3);
    let moles = 50.0 * 50.2 / (2.0 * FARADAY);
    near(run.value("tank.mdot"), -moles * 2.015_88e-3, 1e-9);
    near(run.value("store.mdot"), -moles / 2.0 * 31.9988e-3, 1e-9);
    let volts = 50.0 * (reversible(333.15, 1.5, 2.0) - FUEL.at(333.15, 5020.0, 5000.0));
    run.is("x.v", volts, 1e-6);
    let brought = moles * (2.015_88e-3 * 14_290.0 * 21.85 - 31.9988e-3 / 2.0 * 919.0 * 18.15);
    let heat = moles * JOINING - volts * 50.0 + brought - moles * 75.3 * 35.0;
    near(run.value("x.heat"), heat, 1e-6);
    run.audit(&["x", "tank", "store"]);
}

#[test]
fn the_heat_warms_what_is_at_the_thermal_port() {
    for (part, amperes) in [("fuel_cell", 60.0), ("electrolyser", -150.0)] {
        let mut run = bench(&format!(
            "components
               x = energy.hydrogen.{part}(thermal_port = true);
               s = ES.dc_current(i0 = {{{amperes}, 'A'}});
               body = TE.mass(mass = {{8, 'kg'}}, sp_heat = {{900, 'J/(kg*K)'}}, T = {{300, 'K'}});
               sum = foundation.signal.continuous.integrator;
             end
             connections
               connect(x.p, s.p); connect(x.n, s.n, *); connect(x.H, body.M); connect(x.heat, sum.u);
             end"
        ));
        run.to(100.0);
        let warmed = 7200.0 * (run.value("body.T") - 300.0);
        assert!(warmed > 5e4, "{part}: {warmed}");
        near(run.value("sum.y"), warmed, 1e-6);
        run.is("x.T", run.value("body.T"), 1e-9);
        run.audit(&["x", "s"]);
    }
}

#[test]
fn a_current_beyond_the_largest_one_is_named() {
    // The limits are (1.5 - 0.002) A/cm^2 and 4 A/cm^2 on 100 cm^2.
    for (part, slope, limit) in [("fuel_cell", 20.0, 149.8), ("electrolyser", -50.0, 400.0_f64)] {
        let mut run = bench(&format!(
            "components
               x = energy.hydrogen.{part};
               s = ES.controlled_current;
               ramp = SS.ramp(slope = {{{slope}, 'A/s'}});
             end
             connections
               connect(ramp.y, s.iT); connect(x.p, s.p); connect(x.n, s.n, *);
             end"
        ));
        let errors = text(&run.run.advance(20.0).unwrap_err());
        assert!(errors.contains("must stay below"), "{errors}");
        near(run.value("x.i").abs(), limit, 1e-4);
    }
}

#[test]
fn only_the_oxygen_of_air_counts() {
    let mut run = bench(
        "components
           x = energy.hydrogen.fuel_cell(gas_ports = true);
           s = ES.dc_current(i0 = {50, 'A'});
           tank = GE.reservoir(p0 = {1.5, 'bar'});
           fuel = energy.hydrogen.hydrogen_gas;
           air = GE.reservoir(p0 = {2, 'bar'});
         end
         connections
           connect(x.p, s.p); connect(x.n, s.n, *); connect(x.H2, tank.A, fuel.A); connect(x.O2, air.A);
         end",
    );
    run.to(1e-3);
    let volts = reversible(333.15, 1.5, 0.21 * 2.0) - FUEL.at(333.15, 5020.0, 5000.0);
    run.is("x.v", 50.0 * volts, 1e-6);
}

#[test]
fn hydrogen_warms_a_tank_that_lets_no_heat_out() {
    let mut run = bench(
        "components
           x = energy.hydrogen.electrolyser(gas_ports = true);
           s = ES.dc_current(i0 = {-100, 'A'});
           tank = GE.constant_volume_chamber(volume = {0.05, 'm^3'}, p.value = {2, 'bar'}, T.value = {300, 'K'});
           wall = TE.perfect_insulator;
           fuel = energy.hydrogen.hydrogen_gas;
           open = GE.reservoir;
         end
         connections
           connect(x.p, s.p); connect(x.n, s.n, *); connect(x.H2, tank.A, fuel.A); connect(x.O2, open.A);
           connect(tank.H, wall.H);
         end",
    );
    run.to(600.0);
    // The gas arrives with 333.15 K, and its enthalpy becomes internal energy: cv (m T - m_0 T_0) = cp m_in 333.15 K.
    let (gas, cp) = (4124.5, 14_290.0);
    let first = 2e5 * 0.05 / (gas * 300.0);
    let added = 20.0 * 99.5 / (2.0 * FARADAY) * 600.0 * 2.015_88e-3;
    let warm = first * 300.0 + cp / (cp - gas) * added * 333.15;
    near(run.value("tank.T"), warm / (first + added), 1e-6);
    near(run.value("tank.p"), gas * warm / 0.05, 1e-6);
}

/// No initial values help against a given current that the cells cannot carry.
/// The message names the rule and the current.
#[test]
fn a_current_beyond_the_limit_is_named_at_the_start() {
    for (part, current, rule) in [
        ("fuel_cell", 160.0, "the current out of the cells must stay below"),
        ("electrolyser", 450.0, "must stay below"),
    ] {
        let sign = if part == "fuel_cell" { 1.0 } else { -1.0 };
        let message = fails_to_start(
            PACKS,
            &full(&format!(
                "components
                   x = energy.hydrogen.{part};
                   s = ES.dc_current(i0 = {{{}, 'A'}});
                 end
                 connections
                   connect(x.p, s.p); connect(x.n, s.n, *);
                 end",
                sign * current
            )),
        );
        assert!(message.contains("no consistent values") && message.contains(rule), "{message}");
        assert!(message.contains(&format!("`x.i` is {} A", -sign * current)), "{message}");
        assert!(message.contains("no initial values help"), "{message}");
        assert!(!message.contains("close to the expected ones"), "{message}");
    }
}
