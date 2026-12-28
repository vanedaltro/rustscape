//! Tanks, expansion vessels and buffer tanks against closed forms.

use crate::{G, WATER, bench, closes, disc, near, quick, warnings};

#[test]
fn an_open_tank_drains_by_torricelli() {
    let mut run = bench(
        &format!(
            "{WATER} x = piping.storage.open_tank(K_port = 1.5); r1 = TL.reservoir; r2 = TL.reservoir;"
        ),
        "w.A r1.A x.A; r2.A x.T",
    );
    let slope = disc(0.025) / 0.2 * (2.0 * G / 1.5_f64).sqrt() / 2.0;
    for time in [50.0, 120.0] {
        run.to(time);
        near(run.value("x.level"), (0.5_f64.sqrt() - slope * time).powi(2), 1e-3);
    }
    // The air pushes the water out, and gives p dV to the tank.
    let report = closes(&mut run, &["x.pool"]);
    let pool = report.account("x.pool").unwrap();
    near(pool.gained, 101_325.0 * 0.2 * (0.5 - run.value("x.level")), 1e-3);
}

#[test]
fn an_empty_tank_gives_nothing_and_keeps_its_level_above_zero() {
    let mut run = quick(
        "x = piping.storage.open_tank; r1 = TL.reservoir(p0 = {0.8, 'bar'}); r2 = TL.reservoir;",
        "r1.A x.A; r2.A x.T",
    );
    for hour in 1..=10 {
        run.to(f64::from(hour) * 3600.0);
        let level = run.value("x.level");
        assert!(level > 0.0 && level < 0.02, "{level}");
    }
    assert!(run.value("r1.mdot") < 1e-4, "{}", run.value("r1.mdot"));
    assert!(warnings(&run).contains("runs empty"));
    // It fills again.
    let mut run = quick(
        "x = piping.storage.open_tank(level_start = {1, 'mm'}); r1 = TL.reservoir(p0 = {1.05, 'bar'}); r2 = TL.reservoir;",
        "r1.A x.A; r2.A x.T",
    );
    run.to(3600.0);
    near(run.value("x.level"), (1.05e5 - 101_325.0) / (998.2 * G), 1e-3);
}

#[test]
fn a_full_tank_runs_over_like_a_weir() {
    let mut run = bench(
        &format!(
            "{WATER} x = piping.storage.open_tank(level_start = {{0.95, 'm'}}); shut = TL.cap; q = TLS.constant_mass_flow(mdot0 = {{2, 'kg/s'}}); r1 = TL.reservoir;"
        ),
        "w.A r1.A q.A; q.B x.T; x.A shut.A",
    );
    run.to(3.0);
    near(run.value("x.level"), 0.95 + 3.0 * 2.0 / 1000.0 / 0.2, 1e-6);
    run.to(300.0);
    near(run.value("x.spill"), 2.0, 1e-6);
    // Poleni's formula with 0.62 around a round tank of 0.2 m^2
    let rim = (4.0 * std::f64::consts::PI * 0.2_f64).sqrt();
    let above = (2.0 / 1000.0 / (0.62 * 2.0 / 3.0 * rim * (2.0 * G).sqrt())).powf(2.0 / 3.0);
    near(run.value("x.level") - 1.0, above, 1e-3);
    assert!(warnings(&run).contains("runs over"));
    // The heat of 200 kg of water counts from 0 K, and its digits end at some millijoules.
    let held = 200.0 * 4200.0 * 293.15;
    run.audit_beside(&["q", "r1", "x.rim", "x.inlet"], held);
}

#[test]
fn gas_in_a_closed_tank_is_a_spring() {
    let mut run = bench(
        &format!(
            "{WATER} x = piping.storage.closed_tank; q = TLS.constant_mass_flow(mdot0 = {{0.5, 'kg/s'}}); r1 = TL.reservoir;"
        ),
        "w.A r1.A q.A; q.B x.A",
    );
    run.to(200.0);
    let level: f64 = 0.5 + 200.0 * 0.5 / 1000.0 / 0.2;
    near(run.value("x.level"), level, 1e-3);
    near(run.value("x.P"), 3e5 * ((1.5 - 0.5) / (1.5 - level)).powf(1.2), 1e-3);
    near(run.value("x.pool.p"), run.value("x.P") + 1000.0 * G * level, 1e-3);
    closes(&mut run, &["q"]);
}

#[test]
fn an_expansion_vessel_follows_boyle() {
    let mut run = bench(
        &format!(
            "{WATER} x = piping.storage.expansion_vessel(p_start = {{2.5e5, 'Pa'}}); q = TLS.constant_mass_flow(mdot0 = {{0.01, 'kg/s'}}); r1 = TL.reservoir;"
        ),
        "w.A r1.A q.A; q.B x.A",
    );
    // Pressure times volume of the gas stays that of the empty vessel.
    let empty = 101_325.0 + 1e5;
    let gas = |p: f64| empty / p;
    near(run.to(1e-9).value("x.fill"), 0.01 + 1.0 - gas(2.5e5), 1e-9);
    run.to(300.0);
    let p = empty / (gas(2.5e5) - 3.0 / 25.0);
    near(run.value("x.bag.p"), p, 1e-3);
    closes(&mut run, &["q"]);
}

#[test]
fn an_empty_expansion_vessel_lets_the_pressure_fall() {
    // The vessel gives its water, and nothing after it.
    let mut run = quick(
        &format!(
            "{WATER} x = piping.storage.expansion_vessel(p_start = {{2.5e5, 'Pa'}}); f = piping.fittings.fitting(K = 100); r1 = TL.reservoir(p0 = {{1.2e5, 'Pa'}});"
        ),
        "w.A x.A f.A; f.B r1.A",
    );
    // The gas alone keeps up 2.01 bar until the water is out after some 7 s.
    run.to(5.0);
    assert!(run.value("x.bag.p") > 2.01e5);
    run.to(1000.0);
    near(run.value("x.bag.p"), 1.2e5, 1e-3);
    let fill = run.value("x.fill");
    assert!(fill > 0.0 && fill <= 0.01, "{fill}");
    // The gas gives back the work that was put into it.
    closes(&mut run, &["x.bag"]);
}

#[test]
fn a_buffer_tank_is_a_row_of_mixed_layers() {
    // Hot water enters at the top. Ten mixed layers in a row answer a step with the
    // distribution of Erlang.
    let mut run = bench(
        &format!("{WATER} x = piping.storage.buffer_tank(T_top = {{300, 'K'}}, K_wall = {{0, 'W/K'}}, k_water = {{0, 'W/(m*K)'}});
            q = TLS.constant_mass_flow(mdot0 = {{0.5, 'kg/s'}}); r1 = TL.reservoir(T0 = {{350, 'K'}}); r2 = TL.reservoir(T0 = {{300, 'K'}});"),
        "w.A r1.A q.A; q.B x.A; x.B r2.A",
    );
    run.to(800.0);
    let x: f64 = 10.0 * 0.5 * 800.0 / 500.0;
    let part = |layers: u32| {
        let mut term = 1.0;
        let mut sum = 0.0;
        for k in 0..layers {
            sum += term;
            term *= x / f64::from(k + 1);
        }
        1.0 - (-x).exp() * sum
    };
    for layer in [1, 5, 10] {
        let actual = run.value(&format!("x.layer({layer}).T"));
        near(actual - 300.0, 50.0 * part(layer), 1e-3);
    }
    near(run.value("x.S_bottom"), 300.0 + 50.0 * part(10), 1e-4);
    closes(&mut run, &["q"]);
}

#[test]
fn a_buffer_tank_keeps_its_layers_and_turns_over_if_cold_lies_on_top() {
    let still = "x = piping.storage.buffer_tank(T_top = {340, 'K'}, T_bottom = {300, 'K'}, K_wall = {0, 'W/K'}); a = TL.cap; r1 = TL.reservoir(T0 = {300, 'K'});";
    let mut run = quick(still, "x.A a.A; x.B r1.A");
    run.to(6.0 * 3600.0);
    assert!(run.value("x.S_top") > 339.0, "{}", run.value("x.S_top"));
    let turned = "x = piping.storage.buffer_tank(T_top = {300, 'K'}, T_bottom = {340, 'K'}, K_wall = {0, 'W/K'}); a = TL.cap; r1 = TL.reservoir(T0 = {320, 'K'});";
    let mut run = quick(turned, "x.A a.A; x.B r1.A");
    run.to(2.0 * 3600.0);
    let (top, bottom) = (run.value("x.S_top"), run.value("x.S_bottom"));
    assert!((top - 320.0).abs() < 1.0 && (top - bottom).abs() < 0.5, "{top} {bottom}");
}
