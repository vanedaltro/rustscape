//! The thermostat, which joins most parts for circuit boards.

use crate::board::{circuit, loose, run_with};
use crate::{bench, near};

/// 60 g of water in a room with 20 degC, supplied from two cells.
fn warm(more: &str) -> String {
    circuit(
        &[
            ("cells", "electronics.supplies.battery_holder"),
            ("x", &format!("electronics.devices.thermostat{more}")),
            (
                "water",
                "foundation.thermal.elements.mass(mass = {60, 'g'}, sp_heat = {4180, 'J/(kg*K)'}, T = {293.15, 'K'})",
            ),
            ("walls", "foundation.thermal.elements.resistance(resistance = {4, 'K/W'})"),
            ("fins", "foundation.thermal.elements.resistance(resistance = {1, 'K/W'})"),
            ("room", "T 293.15"),
        ],
        "cells.p x.p; cells.n x.n 0; x.H water.M walls.A; x.C fins.A; walls.B fins.B room.B; room.A 0",
    )
}

/// Temperature at which the bridge has `volts` between both halves.
fn switches_at(volts: f64) -> f64 {
    // 2.495 V and 0.2 Ohm with about 2.2 mA.
    let share = 0.5 + volts / 2.4954;
    let set = f64::exp(3950.0 * (1.0 / 310.15 - 1.0 / 298.15));
    1.0 / (1.0 / 298.15 + f64::ln(set * share / (1.0 - share)) / 3950.0)
}

#[test]
fn a_thermostat_keeps_water_warm() {
    let mut run = bench(&warm(""));
    // It warms without a pause at first.
    run.to(150.0);
    assert!(run.value("x.current") > 1.4);
    run.is("x.regulator.output.V", 5.0, 1e-6);
    // The lamp gets what 470 Ohm leave.
    let lamp = run.value("x.lamp.i");
    assert!(lamp > 7e-3 && lamp < 11e-3, "{lamp}");
    // Then it switches where the bridge with its hysteresis says.
    let (mut on, mut off) = (Vec::new(), Vec::new());
    let mut before = run.value("x.current") > 0.1;
    let (mut time, mut low, mut high) = (150.0, f64::INFINITY, 0.0_f64);
    while time < 900.0 {
        time += 0.05;
        let now = run.to(time).value("x.current") > 0.1;
        let warmth = run.value("x.T");
        if now != before {
            if now {
                on.push(warmth);
            } else {
                off.push(warmth);
            }
            before = now;
        }
        if time > 400.0 {
            low = low.min(warmth);
            high = high.max(warmth);
        }
    }
    assert!(on.len() > 5 && off.len() > 5, "{on:?} {off:?}");
    for (found, volts) in on.iter().map(|t| (t, 5e-3)).chain(off.iter().map(|t| (t, -5e-3))) {
        assert!((found - switches_at(volts)).abs() < 0.01, "{found} {}", switches_at(volts));
    }
    // The sensor needs 10 s to follow, so it goes a little farther.
    assert!(low > 309.5 && high < 311.2, "{low} {high}");
    // The bench holds the end of the room, from which the cold side takes heat.
    run.audit(&["bench", "cells.row.store", "room", "x.pump"]);
}

#[test]
fn a_thermostat_gives_the_same_with_a_loose_tolerance() {
    let end = |mut run: crate::bench::Bench| run.to(120.0).value("water.T");
    let settings = rustscape::solver::Settings {
        relative_tolerance: 1e-3,
        absolute_tolerance: 1e-6,
        ..loose()
    };
    near(end(run_with(settings, &warm(""))), end(bench(&warm(""))), 1e-5);
}

#[test]
fn a_thermostat_survives_cells_that_are_the_wrong_way_round() {
    let mut run = bench(&circuit(
        &[
            ("cells", "electronics.supplies.battery_holder"),
            ("x", "electronics.devices.thermostat"),
            ("a", "T 293.15"),
            ("b", "T 293.15"),
        ],
        "cells.n x.p; cells.p x.n 0; x.H a.B; x.C b.B; a.A b.A 0",
    ));
    run.to(10.0);
    assert!(run.value("x.current").abs() < 1e-6 && run.value("x.guard.i").abs() < 1e-6);
}
