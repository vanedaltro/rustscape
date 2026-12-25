//! The house with solar modules, a battery and the grid.

use crate::{amplitudes, bench, near};

#[test]
fn the_control_serves_the_house_first() {
    // Load, solar power, level and what the inverter should give, with 5 kW as its limit
    for (load, solar, level, expected) in [
        (1000.0, 3000.0, 0.5, 1000.0),
        (1000.0, 200.0, 0.5, 1000.0),
        (1000.0, 200.0, 0.05, 200.0),
        (1000.0, 200.0, 0.11, 600.0),
        (1000.0, 3000.0, 0.99, 3000.0),
        (1000.0, 3000.0, 0.96, 2000.0),
        (9000.0, 200.0, 0.5, 5000.0),
        (1000.0, -5.0, 0.05, 0.0),
    ] {
        let mut run = bench(&format!(
            "components
               x = energy.systems.house_control;
               load = SS.constant(c = {{{load}, 'W'}});
               solar = SS.constant(c = {{{solar}, 'W'}});
               level = SS.constant(c = {level});
             end
             connections
               connect(load.y, x.P_load); connect(solar.y, x.P_solar); connect(level.y, x.level);
             end"
        ));
        run.to(1e-3).is("x.P_wanted", expected, 1e-6);
    }
}

#[test]
fn a_house_lives_through_a_day() {
    let mut run = amplitudes(
        "components
           home = energy.systems.house;
           grid = electrical.networks.grid(S_k = {500, 'kVA'});
         end
         connections
           connect(home.a, grid.p); connect(grid.n, *);
         end",
        &[],
        1e-4,
    );
    let read = |run: &rustscape::solver::Simulator, name: &str| {
        run.value(name).unwrap_or_else(|| panic!("no `{name}`"))
    };
    let start = 0.4;
    // Heat of the inverter and the battery, by the rule of the trapezium over five minutes
    let (mut heat, mut stored) = ([0.0; 2], 0.0);
    let state = |run: &rustscape::solver::Simulator| {
        let current = read(run, "home.converter.P_out")
            - read(run, "home.inverter.P_out")
            - read(run, "home.inverter.heat");
        [read(run, "home.inverter.heat"), read(run, "home.store.heat"), current]
    };
    let mut before = state(&run);
    for step in 1..=288 {
        run.advance(300.0 * f64::from(step))
            .unwrap_or_else(|e| panic!("{}", crate::bench::text(&e)));
        let now = state(&run);
        for k in 0..2 {
            heat[k] += 150.0 * (before[k] + now[k]);
        }
        stored += 150.0 * (before[2] + now[2]);
        before = now;
    }
    let hours = |joules: f64| joules / 3.6e6;
    let solar = hours(read(&run, "home.solar_energy"));
    let load = hours(read(&run, "home.load_energy"));
    let grid = hours(read(&run, "home.grid_energy"));
    // pvlib 0.15.2 finds the light on the roof and the largest power of the modules minute by minute, and
    // 22.417 kWh are left of it behind the converter. The search may lose half a per cent.
    assert!(solar > 0.995 * 22.417 && solar < 1.0005 * 22.417, "{solar} kWh");
    // The table of the load, added up by hand with straight lines between its hours
    near(load, 11.1, 1e-3);
    // What comes in leaves, stays in the battery or becomes heat.
    near(solar, load + grid + hours(heat[0]) + hours(stored), 2e-3);
    // The battery has 16 cells of about 3.3 V, 200 A*h.
    let kept = 16.0 * 3.33 * 200.0 / 1000.0 * (read(&run, "home.level") - start);
    assert!((hours(stored) - hours(heat[1]) - kept).abs() < 0.1, "{} {kept}", hours(stored));
    assert!(grid > 5.0 && read(&run, "home.level") > start, "{grid} kWh");
}
