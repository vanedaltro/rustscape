//! Fittings, bends, steps between pipes, and heights against their loss coefficients.

use std::f64::consts::PI;

use crate::{Bench, FIXED, G, bench, closes, disc, near, quick};

/// A part with a given mass flow through it, in water that does not change.
fn pushed(part: &str, flow: f64) -> Bench {
    let mut run = bench(
        &format!(
            "{FIXED} x = {part}; q = TLS.constant_mass_flow(mdot0 = {{{flow}, 'kg/s'}}); r1 = TL.reservoir(p0 = {{5e5, 'Pa'}}); r2 = TL.reservoir(p0 = {{5e5, 'Pa'}});"
        ),
        "w.A r1.A x.A; x.B q.A; q.B r2.A",
    );
    run.to(1.0);
    closes(&mut run, &["q", "x"]);
    run
}

/// Dynamic pressure of a flow in a round pipe.
fn dynamic(flow: f64, diameter: f64) -> f64 {
    (flow / disc(diameter)).powi(2) / 2000.0
}

#[test]
fn a_fitting_costs_its_share_of_the_dynamic_pressure() {
    for flow in [1.0, -2.0] {
        let run = pushed("piping.fittings.fitting(K = 3)", flow);
        near(run.value("x.dp"), flow.signum() * 3.0 * dynamic(flow, 0.025), 1e-5);
    }
}

#[test]
fn a_bend_costs_its_turn_and_its_friction() {
    let run = pushed("piping.fittings.bend(roughness = {0, 'm'})", 2.0);
    let dynamic = dynamic(2.0, 0.025);
    // The friction factor of a smooth pipe by Prandtl's implicit law
    let reynolds = 2.0 / 1000.0 / disc(0.025) * 0.025 / 1e-6_f64;
    let mut factor: f64 = 0.02;
    for _ in 0..50 {
        factor = (2.0 * (reynolds * factor.sqrt()).log10() - 0.8).powi(-2);
    }
    let friction = factor * (PI / 2.0 * 0.0375) / 0.025;
    near(run.value("x.dp") / dynamic, 0.21 / 1.5_f64.sqrt() + friction, 5e-3);
}

#[test]
fn a_step_between_pipes_loses_what_the_momentum_does_not_bring_back() {
    let (narrow, wide) = (disc(0.025), disc(0.05));
    // Borda and Carnot: behind the step the pressure of the narrow jet acts on the whole area.
    let widening = |flow: f64| {
        let [v_1, v_2] = [narrow, wide].map(|area| flow / 1000.0 / area);
        let gain = 1000.0 * v_2 * (v_1 - v_2);
        500.0 * (v_1 * v_1 - v_2 * v_2) - gain
    };
    let narrowing = |flow: f64| 0.5 * (1.0 - narrow / wide).powf(0.75) * dynamic(flow, 0.025);
    near(pushed("piping.fittings.sudden_change", 1.0).value("x.dp"), widening(1.0), 1e-5);
    near(pushed("piping.fittings.sudden_change", -1.0).value("x.dp"), -narrowing(1.0), 1e-5);
    let other = "piping.fittings.sudden_change(diameter_A = {50, 'mm'}, diameter_B = {25, 'mm'})";
    near(pushed(other, 1.0).value("x.dp"), narrowing(1.0), 1e-5);
    near(pushed(other, -1.0).value("x.dp"), -widening(1.0), 1e-5);
}

#[test]
fn a_height_takes_pressure_and_gives_it_back() {
    let up = pushed("piping.fittings.elevation(rise = {10, 'm'})", 1.0);
    near(up.value("x.dp"), 1000.0 * G * 10.0, 1e-9);
    // What the water loses is its weight times the height, so it does not become warmer.
    near(up.value("x.work"), -G * 10.0, 1e-6);
    // Up and down again costs nothing.
    let mut run = bench(
        &format!("{FIXED} x = piping.fittings.elevation(rise = {{10, 'm'}}); y = piping.fittings.elevation(rise = {{-10, 'm'}});
            f = piping.fittings.fitting(K = 2); r1 = TL.reservoir(p0 = {{4e5, 'Pa'}}); r2 = TL.reservoir(p0 = {{3e5, 'Pa'}});"),
        "w.A r1.A x.A; x.B y.A; y.B f.A; f.B r2.A",
    );
    run.to(1.0);
    near(run.value("f.dp"), 1e5, 1e-9);
    closes(&mut run, &["x", "y"]);
}

#[test]
fn warm_water_rises_and_goes_round_by_itself() {
    // Volumes at the four corners: the left side is kept at 350 K, the right one at 300 K.
    let corner = |name: &str, t: f64, p: f64| {
        format!(
            "{name} = TL.constant_volume_chamber(volume = {{5, 'l'}}, T.value = {{{t}, 'K'}}, p.value = {{{p}, 'Pa'}}); "
        )
    };
    let mut parts = corner("a1", 350.0, 2e5) + &corner("a2", 350.0, 1.71e5);
    parts += &(corner("b1", 300.0, 2e5) + &corner("b2", 300.0, 1.71e5));
    parts += "up = piping.fittings.elevation; down = piping.fittings.elevation(rise = {-3, 'm'}); f = piping.fittings.fitting(K = 10); g = piping.fittings.fitting(K = 10);
        warm = TS.constant_temperature(T0 = {350, 'K'}); cold = TS.constant_temperature(T0 = {300, 'K'}); z = TE.reference;
        v = piping.storage.expansion_vessel(p_start = {1.71e5, 'Pa'}, p_gas = {0.5, 'bar'}, V_nominal = {5, 'l'});";
    let mut run = quick(
        &parts,
        "a1.A up.A g.B; up.B a2.A f.A; f.B b2.A down.A v.A; down.B b1.A g.A; warm.B a1.H a2.H; cold.B b1.H b2.H; warm.A cold.A z.H",
    );
    run.to(3000.0);
    // Steam tables: 973.7 and 996.5 kg/m^3. Their difference over 3 m drives the flow through both fittings.
    let (light, dense) = (973.7, 996.5);
    let drive = (dense - light) * G * 3.0;
    let flow = disc(0.025) * (2.0 * drive / (10.0 / light + 10.0 / dense)).sqrt();
    near(run.value("f.mdot"), flow, 1e-2);
}
