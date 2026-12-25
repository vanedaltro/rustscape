//! One cell: charge, voltage, heat and wear.

use rustscape::solver::Settings;

use crate::bench::{Bench, account, text};

/// A cell whose tables are straight lines, so that closed forms exist.
pub const PLAIN: &str = "capacity = {2, 'A*hr'}, soc_points = [0, 1], ocv = {[3, 4], 'V'},
    entropy = {[0, 0], 'mV/K'}, T_points = {[273.15, 373.15], 'K'},
    R0 = {[20, 20; 20, 20], 'mOhm'}, R1 = {[10, 10; 10, 10], 'mOhm'},
    R2 = {[5, 5; 5, 5], 'mOhm'}, C1 = {2000, 'F'}, C2 = {60000, 'F'}";

/// A cell with a constant current, which discharges it if positive.
fn loaded(parameters: &str, current: f64) -> String {
    format!(
        "components
            cell = battery.cells.cell({parameters});
            load = foundation.electrical.sources.dc_current(i0 = {{{current}, 'A'}});
            ground = foundation.electrical.elements.reference;
          end
          connections
            connect(cell.p, load.p);
            connect(cell.n, load.n, ground.V);
          end"
    )
}

#[test]
fn removed_charge_is_current_times_time() {
    // With the usual tolerances of a run, and with the default cell and its tables.
    for (current, time) in [(5.0, 3000.0), (0.25, 60_000.0), (10.0, 1200.0)] {
        let sections = loaded("", current);
        let mut bench = Bench::with("battery", &sections, Settings::default(), &[]);
        bench.to(time);
        let removed = 5.0 * 3600.0 - bench.value("cell.charge");
        let wanted = current * time;
        assert!((removed / wanted - 1.0).abs() < 1e-6, "{removed} C instead of {wanted} C");
        bench.is("cell.soc", 1.0 - wanted / 18_000.0, 1e-6);
    }
}

#[test]
fn the_voltage_follows_the_circuit() {
    for (start, current) in [(0.9, 2.0), (0.1, -2.0)] {
        let sections = loaded(&format!("{PLAIN}, soc.value = {start}"), current);
        let mut bench = Bench::new("battery", &sections);
        for time in [0.0, 5.0, 60.0, 900.0, 2400.0] {
            let fast = 0.010 * (1.0 - f64::exp(-time / 20.0));
            let slow = 0.005 * (1.0 - f64::exp(-time / 300.0));
            let soc = start - current * time / 7200.0;
            let voltage = 3.0 + soc - current * (0.020 + fast + slow);
            bench.to(time).is("cell.v", voltage, 1e-7).is("cell.level", soc, 1e-8);
        }
        let report = bench.audit(&["load", "cell.store"]);
        account(&report, "cell.ohmic", 0.0, 0.020 * 4.0 * 2400.0);
        // Over a long time, the pairs make R i^2 t less what the build-up spares:
        // the integral of (1 - e^(-t/T))^2 is t - 3T/2 except for tiny terms.
        let pair = |r: f64, tau: f64, t: f64| {
            let e = f64::exp(-t / tau);
            r * 4.0 * (t - 2.0 * tau * (1.0 - e) + tau / 2.0 * (1.0 - e * e))
        };
        account(&report, "cell.fast", 1000.0 * 4e-4, pair(0.010, 20.0, 2400.0));
        let u = 0.01 * (1.0 - f64::exp(-8.0));
        account(&report, "cell.slow", 30_000.0 * u * u, pair(0.005, 300.0, 2400.0));
        // 3 V + 1 V * soc over the charge.
        let inner = |soc: f64| 7200.0 * (3.0 * soc + soc * soc / 2.0);
        let end = start - current * 2400.0 / 7200.0;
        account(&report, "cell.store", inner(end) - inner(start), 0.0);
    }
}

#[test]
fn the_store_knows_its_tables_and_beyond() {
    // From above a soc of 1 to below 0, over a point in between, 30 K above T_ref.
    let (current, time, warm) = (1.0, 8640.0, 328.15);
    let sections = format!(
        "components
            store = battery.cells.charge_store(capacity = {{2, 'A*hr'}}, points = [0, 0.4, 1],
              ocv = {{[3, 3.6, 4], 'V'}}, entropy = {{[-0.3, 0.1, 0.2], 'mV/K'}}, 
              soc = {{value = 1.1, priority = priority.high}});
            load = foundation.electrical.sources.dc_current(i0 = {{{current}, 'A'}});
            ground = foundation.electrical.elements.reference;
            warm = foundation.signal.sources.constant(c = {{{warm}, 'K'}});
            new = foundation.signal.sources.constant(c = 1);
          end
          connections
            connect(store.p, load.p);
            connect(store.n, load.n, ground.V);
            connect(warm.y, store.T);
            connect(new.y, store.health);
          end"
    );
    let mut bench = Bench::new("battery", &sections);
    bench.to(time).is("store.soc", -0.1, 1e-8);
    // Areas of the trapezia from 1.1 to -0.1. The voltage goes on in a straight line, and the
    // entropy keeps its last value.
    let volts = 0.1 * (4.0 + 0.1 / 0.6 * 0.4 / 2.0) + 0.6 * 3.8 + 0.4 * 3.3 + 0.1 * 2.925;
    let entropy = (0.1 * 0.2 + 0.6 * 0.15 + 0.4 * -0.1 + 0.1 * -0.3) * 1e-3;
    let report = bench.audit(&["load", "store"]);
    let stored = -7200.0 * (volts - 298.15 * entropy);
    account(&report, "store", stored, -7200.0 * warm * entropy);
}

#[test]
fn the_store_accounts_for_lost_capacity() {
    // Without a current, health falls from 1 to 0.8 and takes a fifth of the energy.
    let sections = "components
            store = battery.cells.charge_store(capacity = {2, 'A*hr'}, ocv = {[3, 4], 'V'},
              soc = {value = 0.5, priority = priority.high});
            load = foundation.electrical.sources.dc_current(i0 = {0.5, 'A'});
            ground = foundation.electrical.elements.reference;
            warm = foundation.signal.sources.constant(c = {298.15, 'K'});
            wear = foundation.signal.sources.ramp(slope = {-1e-4, '1/s'}, start = 1);
          end
          connections
            connect(store.p, load.p);
            connect(store.n, load.n, ground.V);
            connect(warm.y, store.T);
            connect(wear.y, store.health);
          end";
    let mut bench = Bench::new("battery", sections);
    bench.to(2000.0);
    // d soc/dt = -i/(health capacity), so soc falls with the logarithm of health.
    let soc = 0.5 + 0.5 / 7200.0 / 1e-4 * f64::ln(0.8);
    bench.is("store.soc", soc, 1e-8);
    let report = bench.audit(&["load", "store"]);
    let area = |soc: f64| 3.0 * soc + soc * soc / 2.0;
    let stored = 7200.0 * (0.8 * area(soc) - area(0.5));
    let store = report.account("store").unwrap();
    account(&report, "store", stored, store.absorbed - stored);
}

#[test]
fn tables_give_the_resistance_for_charge_and_temperature() {
    // Points of the default tables: soc, temperature, voltage and resistance at once.
    for (soc, kelvin, volts, milliohms) in [
        (0.5, 298.15, 3.71, 22.0),
        (0.0, 263.15, 2.80, 75.0),
        (0.2, 318.15, 3.50, 17.0),
        (1.0, 283.15, 4.19, 33.0),
        // Half way between four points, and beyond the temperatures.
        (0.15, 290.65, 3.43, (35.0 + 24.0 + 33.0 + 23.0) / 4.0),
        (0.5, 200.0, 3.71, 58.0),
    ] {
        let entropy = match soc {
            s if s < 0.1 => -0.30,
            s if s < 0.18 => -0.15,
            s if s < 0.3 => -0.10,
            s if s < 0.6 => 0.05,
            _ => -0.05,
        } * 1e-3;
        let parameters = format!("soc.value = {soc}, T_fixed = {{{kelvin}, 'K'}}");
        let mut bench = Bench::new("battery", &loaded(&parameters, 3.0));
        let open = volts + entropy * (kelvin - 298.15);
        bench.to(0.0).is("cell.v", open - 3.0 * milliohms * 1e-3, 1e-9);
        // Heat at the start: that of the resistance and that of the entropy.
        let heat = 9.0 * milliohms * 1e-3 - 3.0 * entropy * kelvin;
        bench.is("cell.heat", heat, 1e-9);
    }
}

#[test]
fn iron_phosphate_has_tables_of_its_own() {
    let sections = loaded("soc.value = 0.5", 10.0).replace("cells.cell(", "cells.lfp_cell(");
    let mut bench = Bench::new("battery", &sections);
    bench.to(0.0).is("cell.v", 3.29 - 10.0 * 0.014, 1e-9);
    bench.to(360.0).is("cell.soc", 0.1, 1e-8);
}

#[test]
fn a_cell_warms_up_and_cools_down() {
    let sections = format!(
        "components
            cell = battery.cells.cell({PLAIN}, thermal_port = true, heat_capacity = {{50, 'J/K'}},
              surface_resistance = {{4, 'K/W'}}, T.value = {{300, 'K'}});
            load = foundation.electrical.sources.dc_current(i0 = {{4, 'A'}});
            ground = foundation.electrical.elements.reference;
            path = foundation.thermal.elements.resistance(resistance = {{6, 'K/W'}});
            air = foundation.thermal.sources.constant_temperature(T0 = {{290, 'K'}});
            zero = foundation.thermal.elements.reference;
          end
          connections
            connect(cell.p, load.p);
            connect(cell.n, load.n, ground.V);
            connect(cell.H, path.A);
            connect(path.B, air.B);
            connect(air.A, zero.H);
          end"
    );
    let mut bench = Bench::new("battery", &sections);
    // 50 T' = p(t) - (T - 290)/10 with p = 16 (0.02 + 0.01 (1-e^(-t/20))^2 + 0.005 (1-e^(-t/300))^2).
    let t = 1000.0;
    let response = |rate: f64| {
        // The answer to e^(-rate t) in the heat, for the time constant 500 s.
        (f64::exp(-rate * t) - f64::exp(-t / 500.0)) / 50.0 / (1.0 / 500.0 - rate)
    };
    let pair =
        |r: f64, tau: f64| r * (response(0.0) - 2.0 * response(1.0 / tau) + response(2.0 / tau));
    let warm = 16.0 * (0.02 * response(0.0) + pair(0.01, 20.0) + pair(0.005, 300.0));
    let temperature = 290.0 + 10.0 * f64::exp(-t / 500.0) + warm;
    bench.to(t).is("cell.T", temperature, 1e-5);
    // The surface lies between: 6 of the 10 K/W are outside.
    bench.is("cell.H.T", 290.0 + 0.6 * (temperature - 290.0), 1e-5);
}

#[test]
fn a_cell_can_stand_for_many() {
    let one = loaded(&format!("{PLAIN}, soc.value = 0.8"), 1.5);
    let many = loaded(&format!("{PLAIN}, soc.value = 0.8, series = 96, parallel = 4"), 6.0);
    let (mut one, mut many) = (Bench::new("battery", &one), Bench::new("battery", &many));
    one.to(1234.0);
    many.to(1234.0).is("cell.v", 96.0 * one.value("cell.v"), 1e-5);
    many.is("cell.cell_v", one.value("cell.v"), 1e-7).is("cell.soc", one.value("cell.soc"), 1e-9);
    many.is("cell.heat", 384.0 * one.value("cell.heat"), 1e-5);
}

/// A resting cell at a temperature, with ageing.
fn resting(parameters: &str) -> Bench {
    Bench::new(
        "battery",
        &format!(
            "components
                cell = battery.cells.cell(ageing = true, {parameters});
                ground = foundation.electrical.elements.reference;
              end
              connections
                connect(cell.n, ground.V);
              end"
        ),
    )
}

#[test]
fn time_wears_a_cell_faster_if_it_is_warm() {
    let hour = 3600.0;
    // At the reference temperature 20 % are gone after the calendar life.
    let mut bench = resting("calendar_life = {5000, 'hr'}");
    bench.to(5000.0 * hour).is("cell.health", 0.8, 1e-9);
    // The square root law: a quarter of the time gives about half of the loss.
    let mut bench = resting("calendar_life = {5000, 'hr'}");
    let law = |x: f64| f64::sqrt((x + 1.0) / 5000.0) - f64::sqrt(1.0 / 5000.0);
    let quarter = 0.2 * law(1250.0) / law(5000.0);
    bench.to(1250.0 * hour).is("cell.health", 1.0 - quarter, 1e-9);
    assert!((quarter / 0.1 - 1.0).abs() < 0.02, "{quarter}");
    // Arrhenius: 6000 K make it exp(6000 (1/298.15 - 1/318.15)) = 3.54 times as fast.
    let factor = f64::exp(6000.0 * (1.0 / 298.15 - 1.0 / 318.15));
    let mut bench = resting("calendar_life = {5000, 'hr'}, T_fixed = {318.15, 'K'}");
    bench.to(5000.0 / factor * hour).is("cell.health", 0.8, 1e-9);
}

/// Wear takes the charge that was in the lost capacity. If the charge stayed, a full
/// cell on a shelf would rise above its highest voltage.
#[test]
fn a_full_cell_does_not_gain_voltage_by_wear() {
    let mut bench = resting("calendar_life = {5000, 'hr'}");
    bench.to(5000.0 * 3600.0).is("cell.health", 0.8, 1e-9);
    bench.is("cell.soc", 1.0, 1e-9).is("cell.v", 4.19, 1e-9);
    bench.is("cell.charge", 0.8 * 18_000.0, 1e-4);
    assert!(bench.run.warnings().is_empty(), "{}", text(bench.run.warnings()));
}

#[test]
fn use_wears_a_cell_and_raises_its_resistance() {
    // 1 A into and out of the cell of 2 A*hr: 100 full cycles need 400 hours.
    let sections = format!(
        "components
            cell = battery.cells.cell({PLAIN}, ageing = true, soc.value = 0.5, cycle_life = 100,
              calendar_life = {{1e12, 'hr'}}, resistance_rise = 3);
            wave = foundation.signal.sources.pulse_train(high = {{1, 'A'}}, low = {{-1, 'A'}},
              t_width = {{1, 'hr'}}, t_period = {{2, 'hr'}});
            load = foundation.electrical.sources.controlled_current;
            ground = foundation.electrical.elements.reference;
          end
          connections
            connect(wave.y, load.iT);
            connect(cell.p, load.p);
            connect(cell.n, load.n, ground.V);
          end"
    );
    let mut bench = Bench::new("battery", &sections);
    let mut last = 1.0;
    for hours in (10..=400_u32).step_by(10) {
        bench.to(3600.0 * f64::from(hours));
        let health = bench.value("cell.health");
        assert!(health < last, "{health} after {last}");
        last = health;
    }
    // In hour n the capacity shrinks from 2 h(n) to 2 h(n + 1), so 1 A changes the state
    // of charge by the integral of 1/(2 h), first down and then up.
    let health = |hour: u32| 1.0 - 0.0005 * f64::from(hour);
    let step = |hour: u32| f64::ln(health(hour) / health(hour + 1)) / (2.0 * 0.0005);
    let soc = (0..400).fold(0.5, |soc, k| if k % 2 == 0 { soc - step(k) } else { soc + step(k) });
    bench.is("cell.health", 0.8, 1e-5).is("cell.soc", soc, 1e-5);
    bench.is("cell.charge", 7200.0 * 0.8 * soc, 0.1);
    bench.is("cell.wear.growth", 1.6, 3e-5);
}
