//! Faults of valves, pumps, seals, filters and tanks against healthy parts and closed forms.

use crate::faulty::{Case, case, check_package, study};

const IMPORTS: &str = "import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.mechanical.rotational.inertia;
import foundation.mechanical.sources.constant_angular_velocity;
import foundation.signal.sources.*;";

/// A part between two reservoirs, beside a healthy one.
fn between(
    fault: &str,
    medium: &str,
    [x, twin]: [&str; 2],
    extra: [&str; 2],
    choice: &str,
) -> Case {
    let (high, low) = if medium == "gas" {
        ("{6, 'bar'}", "{2, 'bar'}")
    } else {
        ("{100, 'bar'}", "{10, 'bar'}")
    };
    case(
        &format!("fluid_power.{fault}"),
        &format!(
            "high = foundation.{medium}.elements.reservoir(p0 = {high}); low = foundation.{medium}.elements.reservoir(p0 = {low});
             x = fluid_power.{x}; twin = fluid_power.{twin}; {}",
            extra[0]
        ),
        &format!("high.A x.A twin.A; x.B twin.B low.A; {}", extra[1]),
        choice,
        2.0,
    )
}

fn valves() -> Vec<Case> {
    let mut cases = Vec::new();
    for (stated, valve, medium) in [
        ("valves.restriction", "valves.throttle", "isothermal_liquid"),
        ("pneumatics.restriction", "pneumatics.throttle", "gas"),
        ("thermal.path", "thermal.throttle", "thermal_liquid"),
    ] {
        let closing = ["hand = ramp(slope = {-0.1, '1/s'}, start = 0.9);", "hand.y x.s twin.s"];
        let shut =
            ["hand = constant(c = 0); little = constant(c = 0.05);", "hand.y x.s; little.y twin.s"];
        let made = |fault: &str, extra, choice: &str| {
            between(&format!("{stated}.{fault}"), medium, [valve; 2], extra, choice)
        };
        // At 2 s the healthy one is open by 0.7, and the stuck one as after 1 s by 0.8.
        cases.push(made("stuck", closing, "x.stuck(from = 1 s)").healthy(
            "x.mdot",
            [1.0, 1.0, 0.0],
            1e-8,
        ));
        cases.push(
            made("clogged", closing, "x.clogged(from = 1 s, left = 0.4, growth = 2 s)").healthy(
                "x.mdot",
                [2.0, 0.7, 0.0],
                1e-8,
            ),
        );
        let same = made("leaking", shut, "x.leaking(from = 1 s, gap = 0.05)");
        cases.push(same.same("x.mdot", "twin.mdot", 1e-9));
    }
    cases.push(
        between(
            "valves.relief_valve.weak_spring",
            "isothermal_liquid",
            [
                "valves.relief_valve(p_set = {100, 'bar'})",
                "valves.relief_valve(p_set = {80, 'bar'})",
            ],
            ["", ""],
            "x.weak_spring(from = 1 s)",
        )
        .same("x.mdot", "twin.mdot", 1e-9),
    );
    cases
}

/// A spool, or the edges of one, that a signal moves; the circuit gives the audit something.
fn moved(fault: &str, part: &str, hand: &str, choice: &str, stop: f64) -> Case {
    case(
        &format!("fluid_power.{fault}"),
        &format!(
            "hand = {hand}; x = fluid_power.{part}; s = dc_voltage; r1 = resistor; g = reference;"
        ),
        &format!(
            "hand.y x.{}; s.p r1.p; s.n r1.n g.V",
            if part.starts_with("control") { "u" } else { "s" }
        ),
        choice,
        stop,
    )
}

/// A pump that lifts oil from 10 to 100 bar. Its data sheet gives a leak of 5 % and
/// an efficiency of 88 %, and that of its twin three times the leak and twice the
/// friction.
fn pump(stated: &str, medium: &str) -> Case {
    let friction = 2.0 * (0.95 / 0.88 - 1.0);
    let total = 0.85 / (1.0 + friction);
    case(
        &format!("fluid_power.{stated}.machine.worn"),
        &format!(
            "low = foundation.{medium}.elements.reservoir(p0 = {{10, 'bar'}}); high = foundation.{medium}.elements.reservoir(p0 = {{100, 'bar'}});
             a = constant_angular_velocity(w0 = {{150, 'rad/s'}}); still = foundation.mechanical.rotational.reference; full = constant(c = 1);
             x = fluid_power.{stated}.variable_pump;
             twin = fluid_power.{stated}.variable_pump(efficiency_volumetric = 0.85, efficiency_total = {total});"
        ),
        "low.A x.A twin.A; high.A x.B twin.B; a.R x.R twin.R; a.C x.C twin.C still.W; full.y x.u twin.u",
        "x.worn(from = 1 s, leaks = 3, rubs = 2)",
        2.0,
    )
    .same("x.mdot", "twin.mdot", 1e-9)
    .same("x.t", "twin.t", 1e-8)
}

fn cases() -> Vec<Case> {
    let mut cases = valves();
    cases.push(pump("machines", "isothermal_liquid"));
    cases.push(pump("thermal", "thermal_liquid"));
    cases.push(
        moved(
            "valves.spool_edges.stuck",
            "valves.spool_edges",
            "ramp(slope = {-0.4, '1/s'}, start = 0.9)",
            "x.stuck(from = 1 s)",
            2.0,
        )
        .is("x.pa", 4.0 / 9.0, 1e-9)
        .is("x.bt", 4.0 / 9.0, 1e-9),
    );
    cases.push(
        moved(
            "control.spool.stuck",
            "control.spool",
            "constant(c = 1)",
            "x.stuck(from = 5 ms)",
            0.05,
        )
        .healthy("x.s", [5e-3, 1.0, 0.0], 1e-7),
    );
    cases.push(
        between(
            "cylinders.piston_leak.worn",
            "isothermal_liquid",
            [
                "cylinders.piston_leak(conductance = {0.5, 'ml/(s*bar)'})",
                "cylinders.piston_leak(conductance = {2.5, 'ml/(s*bar)'})",
            ],
            ["", ""],
            "x.worn(from = 1 s, added = 2 ml/(s*bar))",
        )
        .same("x.mdot", "twin.mdot", 1e-10),
    );
    cases.push(
        between(
            "storage.filter.clogged",
            "isothermal_liquid",
            ["storage.filter(dp_bypass = {200, 'bar'})"; 2],
            [
                "clean = constant(c = 0.2); dirty = constant(c = 0.6);",
                "clean.y x.clogging; dirty.y twin.clogging",
            ],
            "x.clogged(from = 1 s, share = 0.5)",
        )
        .same("x.mdot", "twin.mdot", 1e-8),
    );
    // 50 K above the oil at the start, which takes up the heat for hours.
    cases.push(
        case(
            "fluid_power.thermal.tank.fan_stopped",
            "x = fluid_power.thermal.tank; twin = fluid_power.thermal.tank(K = {4.5, 'W/K'}); zero = foundation.thermal.elements.reference;
             air = foundation.thermal.sources.constant_temperature(T0 = {343.15, 'K'});",
            "air.A zero.H; air.B x.H twin.H",
            "x.fan_stopped(from = 1 ms)",
            100.0,
        )
        .same("x.Q", "twin.Q", 1e-3),
    );
    cases
}

#[test]
fn faults_of_hydraulic_parts_do_what_they_say() {
    check_package("fluid_power", "", IMPORTS, &cases());
}

/// The study of the guide: in the end, the walls give off the power at the shaft.
#[test]
fn oil_whose_cooling_fails_is_as_warm_as_its_power_says() {
    let faults = [
        "unit.tank.fan_stopped(from = 10 hr, share = 0.6)",
        "unit.pump.worn(from = 10 hr, leaks = 5)",
        "unit.throttle.clogged(from = 10 hr, left = 0.7)",
        "unit.tank.fan_stopped(from = 10 hr)",
    ];
    let runs = study(
        "fluid_power",
        "cooling_fails",
        &faults,
        &["oil", "power", "unit.throttle.dp", "unit.throttle.mdot"],
        72_000.0,
    );
    let found: Vec<&Vec<f64>> = runs.iter().take(4).map(|run| run.as_ref().unwrap()).collect();
    for (run, k) in found.iter().zip([20.0, 12.0, 20.0, 20.0]) {
        let (warmer, expected) = (run[0] - 293.15, run[1] / k);
        assert!((warmer / expected - 1.0).abs() < 1e-3, "{warmer} {expected}");
    }
    // The flow through an opening goes with its size and the root of the pressure, apart
    // from the density of oil that is 28 K warmer, 7e-4 less in each.
    let part = |run: &[f64]| run[3] / run[2].sqrt();
    let density = f64::sqrt(1.0 - 7e-4 * (found[3][0] - found[0][0]));
    assert!((part(found[3]) / part(found[0]) / density / 0.7 - 1.0).abs() < 5e-3);
    // 6 W/K would need more than 110 degC for this power, so the data of the oil end.
    assert!(found[1][1] / 6.0 > 90.0);
    let error = runs[4].as_ref().unwrap_err();
    assert!(error.contains("above the range of the liquid"), "{error}");
}
