//! The house with solar modules, a battery and the grid.

use crate::bench::text;
use crate::{amplitudes, bench, near, root};

#[test]
fn the_control_serves_the_house_first() {
    // Load, solar power, level, loss of the inverter, what it should give, with 5 kW as its limit, and how much solar
    // power is let through, with 4 kW for the battery
    for (load, solar, level, loss, expected, most) in [
        (1000.0, 3000.0, 0.5, 0.0, 1000.0, 9000.0),
        (1000.0, 200.0, 0.5, 20.0, 1000.0, 9020.0),
        (1000.0, 200.0, 0.05, 0.0, 200.0, 9000.0),
        (1000.0, 200.0, 0.05, 20.0, 180.0, 9020.0),
        (1000.0, 200.0, 0.11, 0.0, 600.0, 9000.0),
        (1000.0, 3000.0, 0.99, 30.0, 2970.0, 5030.0),
        (1000.0, 3000.0, 0.96, 0.0, 2000.0, 9000.0),
        (1000.0, 3000.0, 0.98, 0.0, 3000.0, 7000.0),
        (9000.0, 200.0, 0.5, 0.0, 5000.0, 9000.0),
        // An empty battery gives nothing, so the grid supplies the converters.
        (1000.0, -5.0, 0.05, 15.0, -20.0, 9015.0),
    ] {
        let mut run = bench(&format!(
            "components
               x = energy.systems.house_control(P_charge = {{4, 'kW'}});
               load = SS.constant(c = {{{load}, 'W'}});
               solar = SS.constant(c = {{{solar}, 'W'}});
               level = SS.constant(c = {level});
               loss = SS.constant(c = {{{loss}, 'W'}});
             end
             connections
               connect(load.y, x.P_load); connect(solar.y, x.P_solar); connect(level.y, x.level); connect(loss.y, x.P_loss);
             end"
        ));
        run.to(1e-3).is("x.P_wanted", expected, 1e-6).is("x.P_solar_max", most, 1e-6);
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

/// A house in amplitudes, with some of its parameters.
fn house(parameters: &str) -> rustscape::solver::Simulator {
    amplitudes(
        &format!(
            "components
               home = energy.systems.house({parameters});
               grid = electrical.networks.grid(S_k = {{500, 'kVA'}});
             end
             connections
               connect(home.a, grid.p); connect(grid.n, *);
             end"
        ),
        &[],
        1e-5,
    )
}

/// The loss of a converter that gives `watts`, with the default shares of the parts of the house.
fn loss(watts: f64, nominal: f64, [k_0, k_1, k_2]: [f64; 3]) -> f64 {
    let x = watts / nominal;
    nominal * (k_0 + k_1 * x.abs() + k_2 * x * x)
}

const INVERTER: [f64; 3] = [0.003, 0.012, 0.016];

#[test]
fn a_full_battery_takes_no_more_solar_power() {
    // 36 modules at noon in June give over 7 kW, and the inverter takes only 1 kW. A battery of 0.5 kWh would be
    // full after some minutes.
    let mut run = house(
        "hour = 11, strings = 12, capacity = {10, 'A*hr'}, level_start = 0.8, P_inverter = {1, 'kW'}",
    );
    let mut fullest: f64 = 0.0;
    for step in 1..=60 {
        run.advance(60.0 * f64::from(step)).unwrap_or_else(|e| panic!("{}", text(&e)));
        fullest = fullest.max(run.value("home.level").unwrap());
    }
    // It ends at level_max + 2 band.
    assert!(fullest > 0.985 && fullest < 0.9905, "{fullest}");
    // What the modules give is what the inverter gives and loses.
    near(run.value("home.P_solar").unwrap(), 1000.0 + loss(1000.0, 1000.0, INVERTER), 1e-2);
    near(run.value("home.inverter.P_out").unwrap(), 1000.0, 1e-3);
}

#[test]
fn an_empty_battery_rests_at_night() {
    let mut run = house("month = 12, hour = 0, level_start = 0.02");
    run.advance(3.0 * 3600.0).unwrap_or_else(|e| panic!("{}", text(&e)));
    let level = run.value("home.level").unwrap();
    // The converters need 21 W, which would have taken 0.6 % of the battery.
    assert!((level - 0.02).abs() < 1e-5, "{level}");
    // The converter of the modules needs its loss without power, and more to bring it there.
    let roof = 1.1 * 12.0 * 31.0 * 8.4;
    let standby = root(0.0, 100.0, |w| w - loss(w, roof, [0.001, 0.012, 0.012]));
    // 3 h and 40 min of local solar time, between 170 W at 3 h and 180 W at 4 h
    let load = 170.0 + 10.0 * 2.0 / 3.0;
    let taken = root(0.0, 1000.0, |p| p - standby - loss(p, 5000.0, INVERTER));
    let grid = -run.value("home.P_grid").unwrap();
    assert!((grid - load - taken).abs() < 0.05, "{grid} W for {load} W and {taken} W");
}
