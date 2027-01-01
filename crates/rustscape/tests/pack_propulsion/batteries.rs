//! Tests of `propulsion.batteries`.

use crate::PACKS;
use crate::bench::{Bench, account, refuses, text};

/// Tables that are straight lines and resistances that stay, so that closed forms exist.
const PLAIN: &str = "capacity = {4, 'A*hr'}, soc_points = [0, 1], ocv = {[3, 4], 'V'},
    entropy = {[0, 0], 'mV/K'}, resistance_factors = [1, 1], resistance = {5, 'mOhm'},
    fast_time = {2, 's'}, slow_time = {50, 's'}";

/// So much heat for each kelvin that the temperature stays.
const CONSTANT: &str = "specific_heat = {1e12, 'J/(kg*K)'}";

/// A battery with a constant current, which discharges it if positive, in air of 298.15 K.
fn loaded(part: &str, parameters: &str, current: f64) -> String {
    format!(
        "components
            x = propulsion.batteries.{part}({parameters});
            load = foundation.electrical.sources.dc_current(i0 = {{{current}, 'A'}});
            ground = foundation.electrical.elements.reference;
            air = foundation.thermal.sources.constant_temperature(T0 = {{298.15, 'K'}});
            zero = foundation.thermal.elements.reference;
          end
          connections
            connect(x.p, load.p);
            connect(x.n, load.n, ground.V);
            connect(x.H, air.B);
            connect(air.A, zero.H);
          end"
    )
}

fn bench(part: &str, parameters: &str, current: f64) -> Bench {
    Bench::new(PACKS, &loaded(part, parameters, current))
}

/// The law of the resistance over the temperature, with the defaults of the cell.
fn law(kelvin: f64) -> f64 {
    0.3 + 0.7 * f64::exp(3000.0 * (1.0 / kelvin - 1.0 / 298.15))
}

/// The same with straight lines between points each 5 K, as the cell computes it.
fn between_points(kelvin: f64) -> f64 {
    let below = 248.15 + 5.0 * f64::floor((kelvin - 248.15) / 5.0 + 1e-9);
    law(below) + (law(below + 5.0) - law(below)) * (kelvin - below) / 5.0
}

#[test]
fn the_voltage_under_load_follows_the_circuit() {
    // Four cells in series, two rows: each cell gives half of the current.
    for (kelvin, current) in [(298.15, 120.0), (318.15, 120.0), (270.15, 40.0), (298.15, -8.0)] {
        let parameters = format!(
            "{PLAIN}, {CONSTANT}, series = 4, parallel = 2, soc_start = 0.9,
             lead_resistance = {{2, 'mOhm'}}, T_start = {{{kelvin}, 'K'}}"
        );
        let mut bench = bench("polymer_cell", &parameters, current);
        let warm = between_points(kelvin);
        let each = current / 2.0;
        for time in [0.0, 1.0, 10.0, 60.0, 180.0] {
            // The capacitors stay, so a smaller resistance also settles sooner.
            let fast = 0.2 * (1.0 - f64::exp(-time / (2.0 * warm)));
            let slow = 0.2 * (1.0 - f64::exp(-time / (50.0 * warm)));
            let soc = 0.9 - each * time / 14_400.0;
            let cell = 3.0 + soc - each * 0.005 * warm * (0.6 + fast + slow);
            bench.to(time).is("x.cell_v", cell, 1e-7).is("x.soc", soc, 1e-8);
            bench.is("x.v", 4.0 * cell - 0.002 * current, 1e-6).is("x.current", current, 1e-9);
        }
    }
}

#[test]
fn the_resistance_falls_when_the_cell_is_warm() {
    // At the start only the part that acts at once is there: 0.6 of 0.4 V at 150 A.
    for kelvin in [248.15, 263.15, 283.15, 298.15, 313.0, 318.15, 343.15] {
        let parameters = format!("{CONSTANT}, soc_start = 0.6, T_start = {{{kelvin}, 'K'}}");
        let mut bench = bench("polymer_cell", &parameters, 100.0);
        let drop = 100.0 * 0.6 * 0.4 / 150.0;
        bench.to(0.0).is("x.v", 3.91 - drop * between_points(kelvin), 1e-9);
        // The points are close enough for the law.
        let error = between_points(kelvin) / law(kelvin) - 1.0;
        assert!((-1e-12..0.01).contains(&error), "{error} at {kelvin} K");
    }
    assert!(law(273.15) > 2.0 && law(318.15) < 0.7);
}

#[test]
fn the_drawn_charge_is_current_times_time() {
    // The default pack of 5 Ah, with every rate down to a tenth of its charge.
    for rate in [1.0, 5.0, 15.0, 30.0] {
        let current = 5.0 * rate;
        let time = 0.9 * 3600.0 / rate;
        let mut bench = bench("polymer_pack", "", current);
        bench.to(time).is("x.soc", 0.1, 1e-8);
        bench.is("x.cells.charge", 0.1 * 18_000.0, 1e-3);
    }
}

#[test]
fn the_usable_charge_ends_at_the_lowest_voltage() {
    // With one resistance for all charges: 25 A lower the voltage by 25 * 0.4/150 V, and
    // the table rises by 0.5 V over the first twentieth of the charge.
    let level = (3.3 + 25.0 * 0.4 / 150.0 - 3.0) / 0.5 * 0.05;
    let parameters =
        format!("{CONSTANT}, resistance_factors = ones(1, 12), entropy = zeros(1, 12)");
    let parameters =
        parameters.replace("entropy = zeros(1, 12)", "entropy = {zeros(1, 12), 'mV/K'}");
    let mut steady = bench("polymer_cell", &parameters, 25.0);
    steady.to(0.0).is("x.usable", 18_000.0 * (1.0 - level), 1e-6);
    steady.to(300.0);
    let end = 300.0 + steady.value("x.usable") / 25.0;
    assert!((end - 720.0 * (1.0 - level)).abs() < 1e-5, "{end}");
    steady.to(end).is("x.cell_v", 3.3, 1e-6).is("x.usable", 0.0, 1e-3);

    // With the default table the slow parts lag behind the resistance, which grows at
    // the end. The voltage then reaches its limit a little later.
    let mut usual = bench("polymer_cell", CONSTANT, 25.0);
    usual.to(0.0);
    // The voltage is a line between the points: 3 V - 2.2 d and 3.5 V - 1.6 d for d = 1/15 V.
    let drop = 25.0 * 0.4 / 150.0;
    let (low, high) = (3.0 - 2.2 * drop, 3.5 - 1.6 * drop);
    let level = (3.3 - low) / (high - low) * 0.05;
    usual.is("x.usable", 18_000.0 * (1.0 - level), 1e-6);
    let end = 720.0 * (1.0 - level);
    let late = usual.to(end).value("x.cell_v") - 3.3;
    assert!((0.0..0.02).contains(&late), "{late} V above the limit");

    // A larger current leaves less.
    let mut hard = bench("polymer_cell", CONSTANT, 150.0);
    hard.to(0.0);
    assert!(hard.value("x.usable") < usual_start(25.0), "{}", hard.value("x.usable"));
}

/// The usable charge in C of a full default cell at a current.
fn usual_start(current: f64) -> f64 {
    let mut bench = bench("polymer_cell", CONSTANT, current);
    bench.to(0.0).value("x.usable")
}

/// The heat in J of a pair with the resistance r and the time constant tau in a time t,
/// for a constant current: r i^2 times the integral of (1 - e^(-t/tau))^2.
fn pair_heat(r: f64, tau: f64, current: f64, t: f64) -> f64 {
    let e = f64::exp(-t / tau);
    r * current * current * (t - 2.0 * tau * (1.0 - e) + tau / 2.0 * (1.0 - e * e))
}

#[test]
fn heat_is_resistance_times_the_square_of_the_current() {
    // Three cells with 5 mOhm each, and leads with 3 mOhm.
    let parameters = format!(
        "{PLAIN}, {CONSTANT}, series = 3, soc_start = 0.95, lead_resistance = {{3, 'mOhm'}}"
    );
    let (current, time) = (40.0, 300.0);
    let square = current * current;
    let mut bench = bench("polymer_cell", &parameters, current);
    bench.to(0.0).is("x.heat", square * (3.0 * 0.6 * 0.005 + 0.003), 1e-7);
    // The slow pair is settled except for 2 e^-6 of its fifth.
    let slow = 0.001 * (1.0 - f64::exp(-time / 50.0)).powi(2);
    bench.to(time).is("x.heat", square * (3.0 * (0.004 + slow) + 0.003), 1e-5);

    let report = bench.audit(&["load", "x.cells.store", "zero"]);
    account(&report, "x.cells.ohmic", 0.0, 3.0 * 0.003 * square * time);
    account(&report, "x.leads", 0.0, 0.003 * square * time);
    let (fast_u, slow_u) = (0.001 * current, 0.001 * current * (1.0 - f64::exp(-6.0)));
    account(
        &report,
        "x.cells.fast",
        3.0 * 2000.0 * fast_u * fast_u / 2.0,
        3.0 * pair_heat(0.001, 2.0, current, time),
    );
    account(
        &report,
        "x.cells.slow",
        3.0 * 50_000.0 * slow_u * slow_u / 2.0,
        3.0 * pair_heat(0.001, 50.0, current, time),
    );
    // 3 V + 1 V * soc over the charge.
    let inner = |soc: f64| 3.0 * 14_400.0 * (3.0 * soc + soc * soc / 2.0);
    account(&report, "x.cells.store", inner(0.95 - 40.0 * 300.0 / 14_400.0) - inner(0.95), 0.0);
}

#[test]
fn the_temperature_follows_the_closed_form() {
    // Two cells of 0.1 kg: 200 J/K, and 3 K/W to the air. No influence of the temperature
    // on the resistance, so that the heat is known.
    let parameters = format!(
        "{PLAIN}, series = 2, steady_share = 1, mass = {{0.1, 'kg'}},
         cooling_resistance = {{3, 'K/W'}}, T_start = {{308.15, 'K'}}"
    );
    let (current, t): (f64, f64) = (50.0, 250.0);
    let mut bench = bench("polymer_cell", &parameters, current);
    // 200 T' = p(t) - (T - 298.15)/3 with the time constant 600 s.
    let response =
        |rate: f64| (f64::exp(-rate * t) - f64::exp(-t / 600.0)) / 200.0 / (1.0 / 600.0 - rate);
    let pair =
        |r: f64, tau: f64| r * (response(0.0) - 2.0 * response(1.0 / tau) + response(2.0 / tau));
    let heat = 2.0 * current * current;
    let warm = heat * (0.003 * response(0.0) + pair(0.001, 2.0) + pair(0.001, 50.0));
    let expected = 298.15 + 10.0 * f64::exp(-t / 600.0) + warm;
    bench.to(t).is("x.T", expected, 1e-5);
    bench.audit(&["load", "x.cells.store", "zero"]);

    // After a long time the heat of both cells passes 3 K/W. A large cell lasts so long.
    let parameters = parameters.replace("{4, 'A*hr'}", "{400, 'A*hr'}");
    let mut long = self::bench("polymer_cell", &parameters, current);
    long.to(12_000.0).is("x.T", 298.15 + 3.0 * heat * 0.005, 1e-5);
}

#[test]
fn a_pack_agrees_with_its_cells() {
    let size = "series = 3, parallel = 2, lead_resistance = {2, 'mOhm'}, T_start = {290, 'K'}";
    let current = 200.0;
    let mut whole = bench("polymer_pack", size, current);
    let mut parts = bench("separate_cells", size, current);
    // One cell with half of the current and its sixth of the cooling.
    let cooling = 1.0 / (30.0 * 0.042 * (6.0_f64 * 18.5 / 150.0).powf(2.0 / 3.0));
    let alone =
        format!("T_start = {{290, 'K'}}, cooling_resistance = {{{}, 'K/W'}}", 6.0 * cooling);
    let mut one = bench("polymer_cell", &alone, current / 2.0);
    for time in [0.0, 5.0, 60.0, 150.0] {
        whole.to(time);
        parts.to(time);
        one.to(time);
        let leads = 0.002 * current;
        whole.is("x.v", 3.0 * one.value("x.v") - leads, 1e-6);
        whole.is("x.T", one.value("x.T"), 1e-6).is("x.soc", one.value("x.soc"), 1e-9);
        whole.is("x.heat", 6.0 * one.value("x.heat") + leads * current, 1e-5);
        whole.is("x.usable", 2.0 * one.value("x.usable"), 1e-2);
        for name in ["x.v", "x.cell_v", "x.current", "x.soc", "x.T"] {
            parts.is(name, whole.value(name), 1e-6);
        }
        parts.is("x.heat", whole.value("x.heat"), 1e-4);
    }
    whole.audit(&["load", "x.cells.store", "zero"]);
    let stores: Vec<String> = (1..=6).map(|k| format!("x.cell({k}).cells.store")).collect();
    let mut sources = vec!["load", "zero"];
    sources.extend(stores.iter().map(String::as_str));
    parts.audit(&sources);
}

#[test]
fn a_weak_cell_is_the_first_to_be_empty() {
    // The second of three cells has 80 % of the capacity and twice the resistance.
    let parameters = format!(
        "{PLAIN}, {CONSTANT}, series = 3, lead_resistance = {{0, 'Ohm'}},
         capacity_factors = [1, 0.8, 1], cell_factors = [1, 2, 1]"
    );
    let mut bench = bench("separate_cells", &parameters, 40.0);
    let t = 250.0;
    let soc = |capacity: f64| 1.0 - 40.0 * t / capacity;
    let cell = |capacity: f64, factor: f64| {
        let settled = |tau: f64| 1.0 - f64::exp(-t / tau);
        3.0 + soc(capacity)
            - 40.0 * 0.005 * factor * (0.6 + 0.2 * settled(2.0) + 0.2 * settled(50.0))
    };
    let (good, weak) = (cell(14_400.0, 1.0), cell(11_520.0, 2.0));
    bench.to(t).is("x.soc", soc(11_520.0), 1e-8).is("x.cell_v", weak, 1e-7);
    bench.is("x.v", 2.0 * good + weak, 1e-6);
}

/// The usable charge of cells that differ is that of the group which is empty first. With straight lines, a cell of the capacity Q
/// reaches 3.3 V at soc = 0.3 + R i, at which its settled voltage 3 V + soc 1 V - R i is 3.3 V.
#[test]
fn the_usable_charge_is_that_of_the_weakest_cell() {
    let parameters = format!(
        "{PLAIN}, {CONSTANT}, series = 3, capacity_factors = [1, 0.8, 1], cell_factors = [1, 2, 1], soc_start = [1, 0.9, 1]"
    );
    let mut weak = bench("separate_cells", &parameters, 40.0);
    weak.to(0.0).is("x.usable", 11_520.0 * (0.9 - 0.3 - 0.01 * 40.0), 1e-6);
    weak.to(20.0).is("x.usable", 11_520.0 * 0.2 - 40.0 * 20.0, 1e-3);
    // Two cells side by side give their charge together.
    let pairs = "series = 2, parallel = 2, soc_start";
    let mut parts = bench("separate_cells", &format!("{pairs} = 0.8 * ones(1, 4)"), 100.0);
    let mut whole = bench("polymer_pack", &format!("{pairs} = 0.8"), 100.0);
    for time in [0.0, 50.0] {
        parts.to(time);
        whole.to(time);
        parts.is("x.usable", whole.value("x.usable"), 1e-2);
    }
}

/// A cell whose resistances have grown says so in its usable charge: at the time that this charge promises, it reaches the lowest
/// voltage.
#[test]
fn an_aged_cell_has_less_usable_charge() {
    for part in ["polymer_cell", "separate_cells"] {
        let series = if part == "polymer_cell" { "" } else { ", series = 3" };
        // Aged pairs settle more slowly, and the usable charge is that of settled ones.
        let parameters = format!("{PLAIN}, {CONSTANT}{series}").replace("{50, 's'}", "{5, 's'}");
        let aged = if part == "polymer_cell" { "growth = 3" } else { "cell_factors = [1, 3, 1]" };
        let mut new = bench(part, &parameters, 20.0);
        let mut old = bench(part, &format!("{parameters}, {aged}"), 20.0);
        new.to(0.0).is("x.usable", 14_400.0 * (0.7 - 0.1), 1e-6);
        old.to(0.0).is("x.usable", 14_400.0 * (0.7 - 0.3), 1e-6);
        let end = old.value("x.usable") / 20.0;
        assert!((old.to(end).value("x.cell_v") - 3.3).abs() < 1e-3, "{}", old.value("x.cell_v"));
    }
}

/// Without a current, the voltage changes with the temperature by the table of entropy: -0.2 mV/K at a soc of 0.1.
#[test]
fn a_warm_cell_has_another_voltage_without_current() {
    for (kelvin, change) in [(318.15, -0.004), (278.15, 0.004)] {
        let parameters = format!("{CONSTANT}, soc_start = 0.1, T_start = {{{kelvin}, 'K'}}");
        let mut idle = bench("polymer_cell", &parameters, 0.0);
        idle.to(0.0).is("x.cell_v", 3.65 + change, 1e-9);
        // With v_min = 3.6 V, the soc at which the line of the table, moved by its entropy, crosses it.
        let volts = |at: f64, entropy: f64| at + entropy * (kelvin - 298.15);
        let (low, high) = (volts(3.5, -0.25e-3), volts(3.65, -0.2e-3));
        let level = 0.05 + 0.05 * (3.6 - low) / (high - low);
        let mut idle = bench("polymer_cell", &format!("{parameters}, v_min = {{3.6, 'V'}}"), 0.0);
        idle.to(0.0).is("x.usable", 18_000.0 * (0.1 - level), 1e-6);
    }
}

/// Three cells in a row, of which the middle one has more resistance. In steady state, the heat flows through a small network: from
/// the inside of each cell to its surface, to the neighbours, and to the air.
#[test]
fn heat_goes_to_the_neighbours() {
    let parameters = format!(
        "{}, series = 3, steady_share = 1, cell_factors = [1, 4, 1], cooling_resistance = {{1, 'K/W'}}, \
         inner_resistance = {{0.5, 'K/W'}}, neighbour_resistance = {{1.5, 'K/W'}}",
        PLAIN.replace("{4, 'A*hr'}", "{4000, 'A*hr'}")
    );
    let parameters = format!("{parameters}, discharge_rate = 30, mass = {{0.1, 'kg'}}");
    let current = 40.0;
    let mut bench = bench("separate_cells", &parameters, current);
    bench.to(5000.0);
    let (good, weak) = (0.005 * current * current, 0.02 * current * current);
    // Surfaces a and b above the air, with 3 * 1 - 0.5 = 2.5 K/W to it:
    // good = a/2.5 + (a - b)/1.5 and weak = b/2.5 + 2 (b - a)/1.5.
    let (air, side) = (1.0 / 2.5, 1.0 / 1.5);
    let whole = (air + side) * (air + 2.0 * side) - 2.0 * side * side;
    let a = (good * (air + 2.0 * side) + side * weak) / whole;
    let b = (weak * (air + side) + 2.0 * side * good) / whole;
    bench.is("x.T", 298.15 + b + 0.5 * weak, 1e-4);
    bench.is("x.cell(1).T", 298.15 + a + 0.5 * good, 1e-4);
}

#[test]
fn missing_numbers_follow_from_capacity_and_rate() {
    // 2.2 Ah with 40 times as much: 88 A, and 0.4 V at this current.
    let mut small = bench(
        "polymer_cell",
        "capacity = {2.2, 'A*hr'}, discharge_rate = 40, soc_start = 0.5",
        88.0,
    );
    small.to(0.0).is("x.v", 3.85 - 0.6 * 0.4, 1e-9);
    // 2.2 * 3.7/150 kg, warmed by the heat of the start alone: compare the first 10 ms.
    let heat = small.value("x.heat");
    assert!((heat - 88.0 * 0.24).abs() < 1e-9, "{heat}");
    small.to(0.01);
    let mass = 2.2 * 3.7 / 150.0;
    let slope = (small.value("x.T") - 298.15) / 0.01;
    assert!((slope / (heat / (1000.0 * mass)) - 1.0).abs() < 1e-3, "{slope}");
    // The surface of the whole pack gives its heat to the air.
    let mut warm = bench("polymer_pack", "T_start = {308.15, 'K'}", 0.0);
    let mass = 6.0 * 18.5 / 150.0;
    let cooling = 1.0 / (30.0 * 0.042 * f64::powf(mass, 2.0 / 3.0));
    let time = 500.0;
    let left = 10.0 * f64::exp(-time / (1000.0 * mass * cooling));
    warm.to(time).is("x.T", 298.15 + left, 1e-6);
}

#[test]
fn a_battery_warns_outside_its_limits_and_goes_on() {
    let warnings = |part: &str, parameters: &str, current: f64, time: f64| {
        let mut bench = bench(part, parameters, current);
        bench.to(time);
        text(bench.run.warnings())
    };
    for part in ["polymer_pack", "separate_cells"] {
        // At the largest current itself and while charging there is nothing to say.
        let calm = warnings(part, "", 150.0, 5.0)
            + &warnings(
                part,
                if part == "polymer_pack" {
                    "soc_start = 0.5"
                } else {
                    "soc_start = 0.5 * ones(1, 6)"
                },
                -25.0,
                60.0,
            );
        assert!(calm.is_empty(), "{part}: {calm}");
        let strong = warnings(part, "", 152.0, 1.0);
        assert!(strong.contains("more than its largest current"), "{part}: {strong}");
        assert!(!strong.contains("lowest voltage") && !strong.contains("T_max"), "{strong}");
        let empty = warnings(part, "", 50.0, 355.0);
        assert!(empty.contains("below its lowest voltage"), "{part}: {empty}");
        assert!(!empty.contains("charge is below 0"), "{part}: {empty}");
        let beyond = warnings(part, "", 50.0, 365.0);
        assert!(beyond.contains("charge is below 0"), "{part}: {beyond}");
        let hot = warnings(part, "T_start = {332.5, 'K'}", 140.0, 20.0);
        assert!(hot.contains("hotter than T_max"), "{part}: {hot}");
        assert!(!hot.contains("largest current"), "{part}: {hot}");
    }
}

#[test]
fn bad_parameters_are_refused_with_a_reason() {
    for (parameters, message) in [
        ("capacity = {0, 'A*hr'}, resistance = {1, 'mOhm'}", "capacity must be"),
        ("discharge_rate = -1", "discharge_rate must be"),
        ("resistance = {0, 'Ohm'}", "resistance must be"),
        ("at_once = 0.8", "at_once and fast_share"),
        ("fast_time = {0, 's'}", "fast_time and slow_time"),
        ("mass = {-1, 'kg'}, cooling_resistance = {1, 'K/W'}", "mass and specific_heat"),
        ("steady_share = 2", "steady_share between"),
        ("series = 0, cooling_resistance = {1, 'K/W'}", "must be"),
        ("cooling_resistance = {0, 'K/W'}", "cooling_resistance"),
        ("v_min = {5, 'V'}", "v_max must be"),
    ] {
        for part in ["polymer_cell", "separate_cells"] {
            refuses(PACKS, &format!("propulsion.batteries.{part}({parameters})"), "n H", message);
        }
    }
    for (part, message) in [
        ("polymer_cell(ocv = {3 * ones(1, 12), 'V'})", "ocv must rise"),
        ("polymer_cell(resistance_factors = 1:12)", "must not rise"),
        ("separate_cells(cell_factors = [1, 1])", "cell_factors must have"),
        ("separate_cells(capacity_factors = [1, 1])", "capacity_factors must have"),
        ("separate_cells(soc_start = [1, 1])", "soc_start must have"),
        ("separate_cells(inner_resistance = {50, 'K/W'})", "inner_resistance must be"),
    ] {
        refuses(PACKS, &format!("propulsion.batteries.{part}"), "n H", message);
    }
}
