//! Pipes that lose heat, and pipes with pressure waves.

use std::f64::consts::PI;

use crate::{Bench, WATER, bench, closes, disc, near, quick};

/// Temperature at the end of a pipe with 40 segments, and what the closed form gives with a
/// resistance outside of the liquid for a length of one.
fn cools(part: &str, resistance: f64, outside: f64) {
    let (length, flow, hot) = (200.0, 0.1, 350.0);
    let mut run = quick(
        &format!("{WATER} x = {part}(length = {{{length}, 'm'}}, segments = 40, T_start = {{{hot}, 'K'}}, roughness = {{0, 'm'}}); q = TLS.constant_mass_flow(mdot0 = {{{flow}, 'kg/s'}});
            r1 = TL.reservoir(T0 = {{{hot}, 'K'}}); r2 = TL.reservoir; t = foundation.thermal_liquid.sensors.temperature;
            air = TS.constant_temperature(T0 = {{{outside}, 'K'}}); z = TE.reference;"),
        "w.A r1.A q.A; q.B x.A; x.B r2.A t.A; air.B x.H; air.A z.H",
    );
    run.to(2e5);
    // Heat transfer to the wall in turbulent flow by Dittus and Boelter, which matters little here
    let reynolds = flow / 1000.0 / disc(0.025) * 0.025 / 1e-6;
    let nusselt = 0.023 * reynolds.powf(0.8) * 7.0_f64.powf(0.3);
    let whole = resistance + 1.0 / (PI * 0.6 * nusselt);
    // Friction gives the water some hundredths of a kelvin.
    let end = outside + (hot - outside) * (-length / whole / (flow * 4200.0)).exp();
    assert!(hot - end > 5.0, "too little happens");
    let actual = run.value("x.core.cell(40).T");
    near(hot - actual, hot - end, 1e-2);
    closes(&mut run, &["q", "air", "z"]);
}

/// Resistance of the default layers for a length of one.
fn layers() -> f64 {
    (29.0_f64 / 25.0).ln() / (2.0 * PI * 50.0) + (69.0_f64 / 29.0).ln() / (2.0 * PI * 0.035)
}

#[test]
fn an_insulated_pipe_cools_like_the_closed_form() {
    cools("piping.pipes.insulated_pipe", layers() + 1.0 / (PI * 0.069 * 10.0), 280.0);
}

#[test]
fn a_buried_pipe_cools_like_the_closed_form() {
    // A line source and its image above the surface: their circles of equal temperature
    // include the pipe, if the source lies sqrt(depth^2 - radius^2) deep.
    let (depth, radius): (f64, f64) = (0.8, 0.0345);
    let source = (depth * depth - radius * radius).sqrt();
    let ground = ((depth + source) / radius).ln() / (2.0 * PI * 1.5);
    cools("piping.pipes.buried_pipe", layers() + ground, 280.0);
    // Without insulation the ground counts most.
    let bare = "piping.pipes.buried_pipe";
    let ground = |depth: f64| {
        let radius: f64 = 0.0145;
        ((depth + (depth * depth - radius * radius).sqrt()) / radius).ln() / (2.0 * PI * 1.5)
    };
    let mut run = quick(
        &format!("{WATER} x = {bare}(insulation = {{0, 'm'}}, depth = {{0.1, 'm'}}, length = {{10, 'm'}}, segments = 1); q = TLS.constant_mass_flow(mdot0 = {{2, 'kg/s'}});
            r1 = TL.reservoir(T0 = {{350, 'K'}}); r2 = TL.reservoir; air = TS.constant_temperature(T0 = {{280, 'K'}}); z = TE.reference;"),
        "w.A r1.A q.A; q.B x.A; x.B r2.A; air.B x.H; air.A z.H",
    );
    run.to(1e5);
    let wall = (29.0_f64 / 25.0).ln() / (2.0 * PI * 50.0);
    let heat = (run.value("x.steel.T") - 280.0) * 10.0 / (wall + ground(0.1));
    near(run.value("air.Q").abs(), heat, 1e-4);
}

/// A main of 1 km from a reservoir, whose flow of 30 kg/s at the end stops within `closing` seconds from 1 s on.
fn main_pipe(pipes: &str, nets: &str, closing: f64) -> Bench {
    bench(
        &format!("w = foundation.thermal_liquid.utilities.constant_properties(rho_ref = {{1000, 'kg/m^3'}}, beta_ref = {{1e15, 'Pa'}}, alpha_ref = {{1e-12, '1/K'}}, nu_ref = {{1e-9, 'm^2/s'}});
            {pipes} q = TLS.mass_flow; s = SS.ramp(slope = {{{}, 'kg/s^2'}}, start = {{30, 'kg/s'}}, t_start = {{1, 's'}}, t_stop = {{{}, 's'}});
            r1 = TL.reservoir(p0 = {{3e6, 'Pa'}}); r2 = TL.reservoir;", -30.0 / closing, 1.0 + closing),
        &format!("w.A r1.A x.A; {nets} q.B r2.A; s.y q.S"),
    )
}

const ONE: &str = "x = piping.pipes.wave_pipe(roughness = {0, 'm'}, p_start = {3e6, 'Pa'}, mdot_start = {30, 'kg/s'});";

#[test]
fn a_flow_that_stops_raises_the_pressure_by_joukowsky() {
    let mut run = main_pipe(ONE, "x.B q.A;", 0.01);
    let speed = 30.0 / 1000.0 / disc(0.2);
    let rise = 1000.0 * 1200.0 * speed;
    let way = 1000.0 / 1200.0;
    // The friction takes about 1 % of the wave on each way.
    run.to(0.9);
    let before = run.value("x.B.p");
    near(before, 3e6, 1e-2);
    // High until the wave comes back from the reservoir, then low, and high again after 4 L/c
    for (time, sign) in [(1.0, 1.0), (3.0, -1.0), (5.0, 1.0), (7.0, -1.0)] {
        run.to(1.01 + time * way);
        near(run.value("x.B.p") - 3e6, sign * rise, 5e-2);
    }
    // The change between high and low comes at multiples of 2 L/c.
    let mut run = main_pipe(ONE, "x.B q.A;", 0.01);
    run.to(1.0 + 2.0 * way - 0.01);
    assert!(run.value("x.B.p") > 4e6);
    run.to(1.0 + 2.0 * way + 0.03);
    assert!(run.value("x.B.p") < 2e6);
}

#[test]
fn a_flow_that_stops_slowly_raises_the_pressure_less() {
    // While the valve closes over more than 2 L/c, the pressure stays at 2 L dm/dt/area (Michaud).
    let way = 1000.0 / 1200.0;
    let closing = 4.0;
    let mut run = main_pipe(ONE, "x.B q.A;", closing);
    run.to(1.0 + 2.0 * way);
    near(run.value("x.B.p") - 3e6, 2.0 * 1000.0 * 30.0 / closing / disc(0.2), 3e-2);
}

#[test]
fn two_pipes_in_series_are_one_long_pipe() {
    let two = "x = piping.pipes.wave_pipe(length = {500, 'm'}, roughness = {0, 'm'}, p_start = {3e6, 'Pa'}, mdot_start = {30, 'kg/s'});
        y = piping.pipes.wave_pipe(length = {500, 'm'}, roughness = {0, 'm'}, p_start = {3e6, 'Pa'}, mdot_start = {30, 'kg/s'});";
    let mut one = main_pipe(ONE, "x.B q.A;", 0.1);
    let mut both = main_pipe(two, "x.B y.A; y.B q.A;", 0.1);
    for time in [1.5, 2.2, 3.5, 4.2, 6.0] {
        one.to(time);
        both.to(time);
        let (p, twice) = (one.value("x.B.p"), both.value("y.B.p"));
        assert!((p - twice).abs() < 1e4, "{p} and {twice} at {time} s");
    }
}

#[test]
fn a_pipe_with_waves_loses_the_friction_of_a_pipe() {
    // A steady flow costs as much as in the pipe of the library, and mass and energy close.
    let mut run = bench(
        &format!("{WATER} x = piping.pipes.wave_pipe(mdot_start = {{20, 'kg/s'}}); y = TL.pipe(length = {{1000, 'm'}}, diameter = {{0.2, 'm'}}, roughness = {{5e-5, 'm'}}, segments = 1);
            q = TLS.constant_mass_flow(mdot0 = {{20, 'kg/s'}}); q2 = TLS.constant_mass_flow(mdot0 = {{20, 'kg/s'}}); r1 = TL.reservoir(p0 = {{5e5, 'Pa'}}); r2 = TL.reservoir;"),
        "w.A r1.A x.A y.A; x.B q.A; q.B r2.A; y.B q2.A; q2.B r2.A",
    );
    run.to(400.0);
    near(5e5 - run.value("x.B.p"), 5e5 - run.value("y.B.p"), 1e-3);
    near(run.value("x.m_A"), 20.0, 1e-4);
    // The pipe of the library holds 31 t of water, whose heat counts from 0 K. The digits of the
    // solver end at a joule there.
    let held = 1000.0 * disc(0.2) * 1000.0 * 4200.0 * 293.15;
    run.audit_beside(&["q", "q2", "r1", "r2", "y.cell"], held);
}
