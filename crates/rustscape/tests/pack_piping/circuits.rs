//! Whole circuits: the heating of a flat over a day, and parts beside each other with wide and
//! narrow tolerances.

use rustscape::solver::Settings;

use crate::bench::Bench;
use crate::{circuit, near, quick, usual, warnings};

const FLAT: &str = "components\nx = piping.systems.heating_circuit;\nend";

/// Parts of the flat that hold water, as the places of their mass.
const WATER: [&str; 21] = [
    "boiler.water",
    "vessel.bag",
    "supply.core.cell(1)",
    "supply.core.cell(2)",
    "back.core.cell(1)",
    "back.core.cell(2)",
    "radiator_1.water(1)",
    "radiator_1.water(2)",
    "radiator_1.water(3)",
    "radiator_1.water(4)",
    "radiator_1.water(5)",
    "radiator_2.water(1)",
    "radiator_2.water(2)",
    "radiator_2.water(3)",
    "radiator_2.water(4)",
    "radiator_2.water(5)",
    "floor.loop.cell(1)",
    "floor.loop.cell(2)",
    "floor.loop.cell(3)",
    "floor.loop.cell(4)",
    "floor.loop.cell(5)",
];

fn water(run: &Bench) -> f64 {
    WATER.iter().map(|place| run.value(&format!("x.{place}.mass"))).sum()
}

#[test]
fn a_flat_is_heated_for_a_day_and_its_water_and_energy_add_up() {
    let mut run = Bench::with("piping", FLAT, usual(), &[]);
    let before = water(run.to(1.0));
    // Heat that the outside and the cellar take, as sums over quarter hours
    let (mut coldest, mut warmest) = (f64::MAX, 0.0_f64);
    for quarter in 1..=96 {
        run.to(f64::from(quarter) * 900.0);
        for room in 1..=3 {
            let t = run.value(&format!("x.T_room_{room}")) - 273.15;
            coldest = coldest.min(t);
            warmest = warmest.max(t);
        }
    }
    assert!(coldest > 18.5 && warmest < 22.0, "between {coldest} and {warmest} degC");
    // The safety valve stays closed, so the water stays: some 47 l.
    assert_eq!(run.value("x.safety.count"), 0.0);
    assert!(before > 40.0 && before < 60.0, "{before} kg");
    near(water(&run), before, 1e-5);
    // The vessel took up what became too much in the rest.
    assert!(run.value("x.vessel.bag.p") > 2.5e5);
    let report = run.audit(&[
        "x.boiler.burner",
        // The gas gives back its work as the water cools down.
        "x.vessel.bag",
        "x.pump",
        "x.floor_pump",
        "x.outside",
        "x.cellar",
        "x.zero",
        "x.drain",
        "x.room_1",
        "x.room_2",
        "x.room_3",
    ]);
    // The heat of the burner is that of the fuel times an efficiency near 1.
    let burner = report.account("x.boiler.burner").unwrap();
    let share = burner.heat / run.value("x.fuel");
    assert!(share > 0.95 && share < 1.06, "{share}");
    assert!(warnings(&run).is_empty(), "{}", warnings(&run));
}

#[test]
fn the_flat_starts_in_any_weather_and_with_other_numbers() {
    // All water rests at the start, so nothing may depend on the sign of a flow of zero.
    for (options, relative) in [
        ("Q_boiler = {6, 'kW'}", 1e-6),
        ("T_floor = {30, 'degC'}", 1e-7),
        ("T_mean = {-10, 'degC'}", 1e-7),
        (
            "T_mean = {-0.21, 'degC'}, T_floor = {28.35, 'degC'}, Q_boiler = {5.43, 'kW'}, p_fill = {2.674, 'bar'}, T_swing = {7.87, 'K'}",
            1e-8,
        ),
        (
            "T_mean = {0.79, 'degC'}, T_floor = {38.32, 'degC'}, Q_boiler = {7.32, 'kW'}, p_fill = {2.465, 'bar'}, T_swing = {7.62, 'K'}",
            1e-8,
        ),
    ] {
        let settings = Settings {
            relative_tolerance: relative,
            absolute_tolerance: relative / 100.0,
            ..Settings::default()
        };
        let flat = FLAT.replace("heating_circuit", &format!("heating_circuit({options})"));
        let mut run = Bench::with("piping", &flat, settings, &[]);
        run.to(30.0);
        assert!(run.value("x.pump.V") > 0.0, "{options}");
    }
}

#[test]
fn the_flat_shows_the_same_with_wide_tolerances() {
    let at = |relative: f64| {
        let settings = Settings {
            relative_tolerance: relative,
            absolute_tolerance: relative / 100.0,
            ..Settings::default()
        };
        let mut run = Bench::with("piping", FLAT, settings, &[]);
        run.to(43_200.0);
        ["x.T_room_1", "x.T_room_3", "x.boiler.T"].map(|name| run.value(name))
    };
    for (wide, narrow) in at(1e-3).into_iter().zip(at(1e-7)) {
        assert!((wide - narrow).abs() < 0.1, "{wide} and {narrow}");
    }
}

#[test]
fn a_solar_store_is_charged_and_emptied() {
    // Collector, pump, store and a tap beside each other, with a cloud and a stop of the pump
    let mut run = quick(
        "c = piping.heating.solar_collector(p_start = {2.5, 'bar'}); sun = SS.pulse_train(low = {200, 'W/m^2'}, high = {800, 'W/m^2'}, t_delay = {600, 's'}, t_width = {1800, 's'}, t_period = {3600, 's'}); air = SS.constant(c = {293.15, 'K'});
         p = piping.pumps.circulator; u = SS.step(t_step = {3, 'hr'}, before = 0.5, after = 0); s = piping.storage.buffer_tank(p_start = {2.5, 'bar'});
         v = piping.storage.expansion_vessel(p_start = {2.5, 'bar'}); b = piping.fittings.bend; room = TS.constant_temperature(T0 = {293.15, 'K'}); z = TE.reference;",
        "c.B b.A; b.B s.A; s.B p.A v.A; p.B c.A; sun.y c.G; air.y c.T_air; u.y p.u; room.B s.H v.H; room.A z.H",
    );
    run.to(10_800.0);
    let top = run.value("s.S_top");
    assert!(top > 300.0, "{top}");
    run.to(12_000.0);
    run.audit(&["c.plate(1)", "c.plate(2)", "c.plate(3)", "c.plate(4)", "p", "room", "z"]);
}

#[test]
fn a_pump_fills_a_tank_above_through_a_long_pipe() {
    // Two tanks, a pump that stops, waves in the pipe and a valve that closes
    let parts = "low = piping.storage.open_tank(area = {2, 'm^2'}, diameter = {80, 'mm'}); high = piping.storage.open_tank(area = {1, 'm^2'}, level_start = {0.2, 'm'}, diameter = {80, 'mm'});
        x = piping.pumps.circulator(flows = {[0, 10, 20], 'm^3/hr'}, heads = {[30, 27, 18], 'm'}, powers = {[1100, 1600, 2100], 'W'}, NPSH = {0.5, 'm'}); u = SS.step(t_step = {60, 's'}, before = 1, after = 0);
        up = piping.fittings.elevation(rise = {8, 'm'}); y = piping.pipes.wave_pipe(length = {200, 'm'}, diameter = {80, 'mm'}, p_start = {1.9, 'bar'}); check = piping.valves.shut_off_valve(diameter = {80, 'mm'});
        s = SS.ramp(slope = {-0.05, '1/s'}, start = 1, t_start = {55, 's'}, t_stop = {75, 's'}); r1 = TL.reservoir; r2 = TL.reservoir;";
    let nets = "low.A x.A; x.B y.A; y.B check.A; check.B up.A; up.B high.A; u.y x.u; s.y check.s; low.T r1.A; high.T r2.A";
    let mut run = Bench::with("piping", &circuit(parts, nets), Settings::default(), &[]);
    run.to(54.0);
    assert!(run.value("high.level") > 0.5, "{}", run.value("high.level"));
    // The pump stops, water falls back, and the closed valve ends that.
    run.to(120.0);
    let gained = (run.value("high.level") - 0.2) * 1.0;
    let left = (0.5 - run.value("low.level")) * 2.0;
    assert!(gained > 0.2, "{gained}");
    near(gained, left, 2e-3);
    let still = run.value("high.level");
    run.to(200.0);
    near(run.value("high.level"), still, 1e-2);
}
