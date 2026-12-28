//! Radiators, boilers, heated floors, collectors, rooms and the heating curve.

use crate::{Bench, WATER, bench, closes, near, quick, root, warnings};

/// A part with water of a given temperature that flows through it at `flow` in kg/s.
fn heated(part: &str, more: &str, nets: &str, [flow, hot]: [f64; 2], time: f64) -> Bench {
    let mut run = quick(
        &format!(
            "{WATER} x = {part}; q = TLS.constant_mass_flow(mdot0 = {{{flow}, 'kg/s'}}); r1 = TL.reservoir(T0 = {{{hot}, 'K'}}, p0 = {{2e5, 'Pa'}}); r2 = TL.reservoir(p0 = {{2e5, 'Pa'}}); {more}"
        ),
        &format!("w.A r1.A q.A; q.B x.A; x.B r2.A; {nets}"),
    );
    run.to(time);
    run
}

const ROOM: &str = "air = TS.constant_temperature(T0 = {293.15, 'K'}); z = TE.reference;";

/// Temperature behind each of `cells` mixed cells in a row, of which each gives off `heat(T)`.
fn cells(count: usize, flow: f64, hot: f64, heat: impl Fn(f64) -> f64) -> Vec<f64> {
    let mut before = hot;
    (0..count)
        .map(|_| {
            before = root(260.0, 420.0, |t| flow * 4200.0 * (before - t) - heat(t));
            before
        })
        .collect()
}

#[test]
fn a_radiator_gives_what_its_exponent_says() {
    let flow = 0.036;
    let mut run =
        heated("piping.heating.radiator", ROOM, "air.B x.H; air.A z.H", [flow, 348.15], 1e5);
    let heat = |t: f64| 300.0 * ((t - 293.15).max(0.0) / 50.0).powf(1.3);
    let row = cells(5, flow, 348.15, heat);
    near(run.value("x.water(5).T"), row[4], 1e-5);
    near(run.value("x.P"), row.iter().map(|t| heat(*t)).sum(), 1e-4);
    // Less water: closed form of the equation along the radiator
    let mut slow = heated(
        "piping.heating.radiator(segments = 40)",
        ROOM,
        "air.B x.H; air.A z.H",
        [0.01, 348.15],
        1e5,
    );
    let end = (55.0_f64.powf(-0.3) + 0.3 * 1500.0 / (0.01 * 4200.0 * 50.0_f64.powf(1.3)))
        .powf(-1.0 / 0.3);
    near(slow.value("x.P"), 42.0 * (55.0 - end), 1e-2);
    // EN 442 takes the mean of the temperatures at both ends: 1500 W from 75 to 65 degC in a
    // room of 20 degC.
    let rated = heated(
        "piping.heating.radiator(segments = 40)",
        ROOM,
        "air.B x.H; air.A z.H",
        [1500.0 / 42_000.0, 348.15],
        1e5,
    );
    near(rated.value("x.P"), 1500.0, 1e-2);
    closes(&mut run, &["q", "air", "z"]);
    closes(&mut slow, &["q", "air", "z"]);
}

#[test]
fn a_radiator_as_cold_as_the_room_and_a_colder_one_work() {
    let run = heated("piping.heating.radiator", ROOM, "air.B x.H; air.A z.H", [0.03, 293.15], 1e4);
    assert!(run.value("x.P").abs() < 1e-2, "{}", run.value("x.P"));
    let run = heated("piping.heating.radiator", ROOM, "air.B x.H; air.A z.H", [0.03, 283.15], 1e5);
    let row = cells(5, 0.03, 283.15, |t| -300.0 * ((293.15 - t).max(0.0) / 50.0).powf(1.3));
    near(run.value("x.P"), 0.03 * 4200.0 * (283.15 - row[4]), 1e-3);
}

#[test]
fn a_boiler_warms_the_water_and_burns_fuel_for_it() {
    let on = |u: f64| {
        heated(
            "piping.heating.boiler",
            &format!("u = SS.constant(c = {u});"),
            "u.y x.u",
            [0.3, 328.15],
            1e4,
        )
    };
    let mut run = on(0.6);
    near(run.value("x.T") - 328.15, 0.6 * 20e3 / (0.3 * 4200.0), 1e-4);
    // At 55 degC, half way between 0.98 and 0.96
    near(run.value("x.P_fuel"), 12e3 / 0.97, 1e-5);
    closes(&mut run, &["q", "x.burner"]);
    // Below the smallest flame it burns with that, or not at all.
    let rests = on(0.1);
    // The friction at both ends gives the water a thousandth of a kelvin.
    near(rests.value("x.T"), 328.15, 1e-5);
    assert!(rests.value("x.on") == 0.0 && rests.value("x.P_fuel") == 0.0);
    let mut run = quick(
        "x = piping.heating.boiler; u = SS.ramp(slope = {-1e-3, '1/s'}, start = 0.3, t_stop = {150, 's'}); q = TLS.constant_mass_flow(mdot0 = {0.3, 'kg/s'}); r1 = TL.reservoir; r2 = TL.reservoir;",
        "r1.A q.A; q.B x.A; x.B r2.A; u.y x.u",
    );
    run.to(149.0).is("x.burner.Q", 4000.0, 1e-6);
    // At t = 150 s, u = 0.15 stays above half of the smallest share.
    run.to(200.0).is("x.on", 1.0, 0.0);
}

#[test]
fn a_boiler_without_flow_stops_at_its_limit() {
    let mut run = quick(
        "x = piping.heating.boiler; u = SS.constant(c = 1); a = TL.cap; r1 = TL.reservoir(p0 = {3, 'bar'});",
        "a.A x.A; x.B r1.A; u.y x.u",
    );
    let mut hottest: f64 = 0.0;
    for step in 1..=400 {
        run.to(f64::from(step));
        hottest = hottest.max(run.value("x.T"));
    }
    // The metal takes up some heat after the burner has gone off, so nothing overshoots.
    near(hottest - 273.15, 90.0, 1e-2);
    assert_eq!(run.value("x.on"), 0.0);
    assert!(warnings(&run).contains("T_limit"), "{}", warnings(&run));
}

#[test]
fn a_boiler_at_a_closed_pipe_starts_and_warms_what_it_holds() {
    // Nothing says how warm the end of the closed pipe is, wherever the boiler starts from.
    for start in [293.15, 320.0] {
        let mut run = quick(
            &format!(
                "{WATER} x = piping.heating.boiler(p_start = {{3, 'bar'}}, T_start = {{{start}, 'K'}}); u = SS.constant(c = 1); a = TL.cap; r1 = TL.reservoir(p0 = {{3, 'bar'}});"
            ),
            "w.A r1.A x.B; a.A x.A; u.y x.u",
        );
        run.to(50.0);
        // 20 kW for 50 s into 8 l of water and 8 kJ/K of metal, which follows 5 s behind
        let (water, metal, rate) = (8.0 * 4200.0, 8000.0, 20e3 / (8.0 * 4200.0 + 8000.0));
        let behind = 5.0 * rate * metal / (water + metal);
        near(run.value("x.T") - start, 50.0 * rate + behind, 5e-3);
        closes(&mut run, &["x.burner"]);
    }
}

#[test]
fn a_heated_floor_follows_its_resistances_and_the_standard() {
    let nets = "air.B x.H x.L; air.A z.H";
    let mut run = heated("piping.heating.floor_heating", ROOM, nets, [0.05, 308.15], 3e6);
    let mut whole = 0.0;
    for k in 1..=5 {
        let t = run.value(&format!("x.floor({k}).T")) - 293.15;
        let up = root(0.0, 500.0, |q| t - 0.02 * q - (q / 8.92).powf(1.0 / 1.1));
        near(run.value(&format!("x.floor({k}).Q_pipe")), 4.0 * (up + t / 1.25), 1e-4);
        near(run.value(&format!("x.floor({k}).Q_room")), 4.0 * up, 1e-4);
        whole += 4.0 * up;
    }
    near(run.value("x.P"), whole, 1e-4);
    // What the water loses arrives above and below.
    let below: f64 = (1..=5).map(|k| run.value(&format!("x.floor({k}).Q_below"))).sum();
    near(0.05 * 4200.0 * (308.15 - run.value("x.loop.cell(5).T")), whole + below, 1e-2);
    closes(&mut run, &["q", "air", "z"]);
    // EN 1264: a surface of 29 degC gives 100 W/m^2 to a room of 20 degC.
    let limit = 8.92 * 9.0_f64.powf(1.1);
    near(limit, 100.0, 1e-3);
    // Hotter water makes the floor too warm.
    let run = heated("piping.heating.floor_heating", ROOM, nets, [0.05, 328.15], 3e5);
    assert!(warnings(&run).contains("warmer than T_max"));
}

#[test]
fn a_collector_follows_its_efficiency() {
    let light = "g = SS.constant(c = {800, 'W/m^2'}); t = SS.constant(c = {293.15, 'K'});";
    let nets = "g.y x.G; t.y x.T_air";
    let mut run = heated("piping.heating.solar_collector", light, nets, [0.05, 323.15], 1e5);
    let wins = |t: f64| 1.25 * (0.78 * 800.0 - 3.5 * (t - 293.15) - 0.015 * (t - 293.15).powi(2));
    let row = cells(4, 0.05, 323.15, |t| -wins(t));
    near(run.value("x.water(4).T"), row[3], 1e-6);
    near(run.value("x.P"), row.iter().map(|t| wins(*t)).sum(), 1e-5);
    let sources = ["q", "x.plate(1)", "x.plate(2)", "x.plate(3)", "x.plate(4)"];
    closes(&mut run, &sources);
    // At night it cools the water.
    let dark = light.replace("800", "0");
    let run = heated("piping.heating.solar_collector", &dark, nets, [0.05, 323.15], 1e5);
    assert!(run.value("x.P") < -500.0, "{}", run.value("x.P"));
}

#[test]
fn a_room_settles_where_gains_and_losses_agree() {
    let mut run = bench(
        "x = piping.heating.room; s = SS.constant(c = {1200, 'W'}); air = TS.constant_temperature(T0 = {273.15, 'K'}); z = TE.reference; h = TS.constant_heat_flow(Q0 = {0, 'W'});",
        "s.y x.gain; air.B x.O; air.A h.A z.H; h.B x.H",
    );
    run.to(3e6);
    near(run.value("x.T") - 273.15, 1200.0 / (20.0 + 1.0 / (1.0 / 250.0 + 1.0 / 25.0)), 1e-6);
    closes(&mut run, &["x", "air", "z", "h"]);
}

#[test]
fn the_heating_curve_keeps_the_room_at_its_temperature() {
    // A house that loses in proportion, and a radiator with the flow for which the curve is made:
    // at -12 degC outside the water comes in at 62.5 and leaves at 47.5 degC.
    let loss = 1500.0 * (35.0_f64 / 50.0).powf(1.3) / 32.0;
    let flow = loss * 32.0 / (4200.0 * 15.0);
    for outside in [-12.0, 0.0, 10.0] {
        let mut run = bench(
            &format!(
                "x = piping.heating.heating_curve; s = SS.constant(c = {{{outside}, 'degC'}});"
            ),
            "s.y x.T_out",
        );
        run.to(1.0);
        let hot = run.value("x.T_flow") - 293.15;
        let cold = hot - loss * (20.0 - outside) / (flow * 4200.0);
        // Heat flow of the radiator at the mean temperature of the water
        let given = 1500.0 * (f64::midpoint(hot, cold) / 50.0).powf(1.3);
        near(given, loss * (20.0 - outside), 1e-2);
    }
    let mut run = bench(
        "x = piping.heating.heating_curve; s = SS.constant(c = {25, 'degC'});",
        "s.y x.T_out",
    );
    run.to(1.0);
    near(run.value("x.T_flow"), 293.15, 1e-5);
}
