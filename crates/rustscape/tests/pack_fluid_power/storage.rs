//! Accumulator, tank and filter.

use std::fmt::Write as _;

use crate::bench::text;
use crate::oil::{density, opening, slope, work};
use crate::{ATM, BAR, Flows, bench, held, near, quick, root, step};

/// Two litres go into the default accumulator within a time, and stay there.
fn filled(within: f64) -> String {
    let mut text = String::new();
    let _ = write!(
        text,
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           x = F.storage.accumulator;
           source = IS.volume_flow;
           flow = SS.step(before = {{{}, 'm^3/s'}}, after = {{0, 'm^3/s'}}, t_step = {{{within}, 's'}});
           gone = foundation.signal.continuous.integrator;
         end
         connections
           connect(oil.A, tank.A, source.A); connect(source.B, x.A);
           connect(flow.y, source.S); connect(x.heat, gone.u);
         end",
        2e-3 / within
    );
    text
}

/// Pressure, temperature and heat of the gas at the end, for a volume of liquid that grows at a
/// constant rate.
fn gas(volume: f64, within: f64, tau: f64) -> [f64; 3] {
    let (p0, v0, t0) = (90.0 * BAR, 4e-3, 293.15);
    let capacity = p0 * v0 / t0 / 0.4;
    let pressure = |time: f64, t: f64| p0 * v0 * t / t0 / (v0 - volume * time / within);
    // Time, temperature and heat
    let mut x = [0.0, t0, 0.0];
    for _ in 0..4000 {
        step(&mut x, within / 4000.0, |&[time, t, _]| {
            let heat = capacity * (t - t0) / tau;
            [1.0, (pressure(time, t) * volume / within - heat) / capacity, heat]
        });
    }
    [pressure(within, x[1]), x[1], x[2]]
}

/// The scenario of the specification: slow and quick charging agree with a constant
/// temperature and with no exchange of heat.
#[test]
fn an_accumulator_is_charged_slowly_and_quickly() {
    let (p0, v0) = (90.0 * BAR, 4e-3);
    for (within, exponent, share) in [(0.05, 1.4, 1e-3), (30_000.0, 1.0, 1e-3), (30.0, 0.0, 0.0)] {
        let mut run = quick(&filled(within));
        run.to(within);
        let liquid = run.value("x.V_liquid");
        near(liquid, 2e-3, 0.02);
        let p = run.value("x.p_inside");
        if exponent > 0.0 {
            near(p, p0 * (v0 / (v0 - liquid)).powf(exponent), share);
        }
        let [wanted, t, heat] = gas(liquid, within, 30.0);
        near(p, wanted, 2e-3);
        near(run.value("x.T"), t, 2e-3);
        if exponent != 1.4 {
            near(run.value("gone.y"), heat, 5e-3);
        }
        near(run.value("x.p"), p, 1e-6);
    }
}

#[test]
fn an_accumulator_gives_what_its_size_promises() {
    // Sized for 1 l between 180 and 120 bar, quickly; the liquid itself also expands.
    let mut run = bench(
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           x = F.storage.accumulator(p_gas = {100, 'bar'}, T_environment = {293.15, 'K'}, tau = {1e6, 's'}, ...
               V_gas = F.data_sheets.accumulator_size({1, 'l'}, {100, 'bar'}, {120, 'bar'}, {180, 'bar'}, 1.4));
           source = IS.volume_flow;
           flow = SS.time_table(t_table = {[0, 0.5, 0.501, 0.6, 0.601, 1.4], 's'}, ...
               y_table = {[5, 5, 0, 0, -1.25, -1.25], 'l/s'});
         end
         connections
           connect(oil.A, tank.A, source.A); connect(source.B, x.A); connect(flow.y, source.S);
         end",
    );
    let (mut high, mut low) = (0.0, 0.0);
    for k in 0..=1400 {
        run.to(f64::from(k) * 1e-3);
        let (p, v) = (run.value("x.p"), run.value("x.V_liquid"));
        if p >= 180.0 * BAR && high == 0.0 {
            high = v;
        }
        if p >= 120.0 * BAR && low == 0.0 {
            low = v;
        }
    }
    // Read at steps of 5 ml, the volumes are up to 5 ml too large.
    assert!((high - low - 1e-3).abs() < 6e-6, "{low} to {high}");
}

#[test]
fn the_work_of_an_accumulator_is_accounted_for() {
    let mut run = quick(&filled(10.0));
    run.to(10.0);
    let liquid = run.value("x.V_liquid");
    let [_, t, heat] = gas(liquid, 10.0, 30.0);
    // What the liquid brought is the rise of the energy of the gas and the heat.
    let capacity = 90.0 * BAR * 4e-3 / 293.15 / 0.4;
    let mut x = [0.0, 293.15, 0.0, 0.0];
    for _ in 0..4000 {
        step(&mut x, 10.0 / 4000.0, |&[time, t, _, _]| {
            let p = 90.0 * BAR * 4e-3 * t / 293.15 / (4e-3 - liquid * time / 10.0);
            let q = capacity * (t - 293.15) / 30.0;
            [1.0, (p * liquid / 10.0 - q) / capacity, q, p * liquid / 10.0]
        });
    }
    near(x[3], capacity * (t - 293.15) + heat, 1e-9);
    near(capacity * (run.value("x.T") - 293.15) + run.value("gone.y"), x[3], 2e-3);
}

#[test]
fn an_empty_accumulator_rests_on_its_valve() {
    // At 50 bar the bladder with 90 bar holds the valve shut.
    let mut run = held("liquid", "storage.accumulator", "A=50");
    run.to(0.1);
    // (90 - 51.01) bar * 0.05 ml/bar, and half a millilitre of blending
    let gone = (90.0 - 50.0 - 1.01325) * 0.05 + 0.5;
    near(-run.value("x.V_liquid") * 1e6, gone, 1e-2);
}

/// One litre leaves through an opening of 10 mm^2 until the bladder rests on its valve.
#[test]
fn an_accumulator_runs_empty_without_a_jump() {
    let mut run = quick(
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           x = F.storage.accumulator(V_start = {1, 'l'});
           neck = F.valves.throttle(area = {10, 'mm^2'});
         end
         connections
           connect(oil.A, tank.A, neck.B); connect(x.A, neck.A);
         end",
    );
    let (v0, t0) = (4e-3, 293.15);
    let constant = 90.0 * BAR * v0 / t0;
    // Volume of liquid and temperature of the gas. The dead volume of 50 ml expands too.
    let rates = |&[v, t]: &[f64; 2]| {
        let p = constant * t / (v0 - v);
        let heat = constant / 0.4 * (t - t0) / 30.0;
        let warming = |growth: f64| (p * growth - heat) / (constant / 0.4);
        // mdot = space rho' dp/dt + rho growth is linear in the growth of the volume.
        let mdot = |growth: f64| {
            let rise = p * (warming(growth) / t + growth / (v0 - v));
            (50e-6 + v) * slope(p) * rise + density(p) * growth
        };
        let growth = (-opening(10e-6, p, ATM) - mdot(0.0)) / (mdot(1.0) - mdot(0.0));
        [growth, warming(growth)]
    };
    let mut state = [1e-3, t0];
    for _ in 0..10_000 {
        step(&mut state, 1e-4, rates);
    }
    run.to(1.0);
    assert!(state[0] > 2e-5 && state[0] < 1e-4, "{state:?}");
    assert!((run.value("x.V_liquid") - state[0]).abs() < 1e-9, "{state:?}");
    near(run.value("x.T"), state[1], 1e-6);
    // Then the pressure falls to that of the tank, and nothing jumps on the way.
    run.to(5.0);
    near(run.value("x.p"), ATM, 1e-4);
    assert!(run.value("x.mass") > 0.0);
    let warnings = run.run.warnings();
    assert!(warnings.is_empty(), "{}", text(warnings));
}

#[test]
fn a_tank_fills_and_keeps_the_mass() {
    let mut run = Flows::new(
        "components
           oil = F.liquids.oil;
           elsewhere = I.reservoir;
           x = F.storage.tank;
           source = IS.constant_mass_flow(mdot0 = {-0.5, 'kg/s'});
         end
         connections
           connect(oil.A, elsewhere.A, source.A); connect(source.B, x.A);
         end",
        &["x"],
    );
    run.to(10.0);
    let level = run.value("x.level");
    // Mass = density at the bottom times area times level
    let mass = |h: f64| {
        let mut p = ATM;
        for _ in 0..50 {
            p = ATM + density(p) * 9.81 * h;
        }
        density(p) * 0.12 * h
    };
    near(mass(0.33) - mass(level), 5.0, 1e-7);
    run.closes(&["elsewhere"], 1e-8);
}

#[test]
fn a_filter_loses_pressure_as_its_data_sheet_says() {
    let flow = |lpm: f64, clogging: f64| {
        let mut run = bench(&format!(
            "components
               oil = F.liquids.oil;
               tank = I.reservoir;
               dirt = SS.constant(c = {clogging});
               line = I.constant_volume_chamber;
               source = IS.constant_volume_flow(q0 = {{{lpm}, 'lpm'}});
               x = F.storage.filter;
             end
             connections
               connect(oil.A, tank.A, source.A, x.B);
               connect(source.B, line.A, x.A); connect(dirt.y, x.clogging);
             end"
        ));
        run.to(5.0);
        run
    };
    // The density behind the source differs a little from that in the filter.
    let clean = flow(100.0, 0.0);
    near(clean.value("x.dp"), 0.4 * BAR, 2e-3);
    assert_eq!(clean.value("x.alarm"), 0.0);
    let p = clean.value("line.p");
    near(clean.value("x.heat"), clean.value("x.mdot") * work(ATM, p), 1e-6);
    // The pores double their part of 0.28 bar at half the area.
    near(flow(100.0, 0.5).value("x.dp"), 0.68 * BAR, 2e-3);
    // At a tenth of the flow: 0.1 * 0.28 + 0.01 * 0.12 bar
    near(flow(10.0, 0.0).value("x.dp"), 0.0292 * BAR, 2e-3);
    let blocked = flow(100.0, 0.95);
    assert_eq!(blocked.value("x.alarm"), 1.0);
    // The pores take 0.4 bar (14 x + 0.3 x^2) for the share x of the flow, and the bypass of
    // 150 mm^2 the rest. It opens from 3 bar to 4.5 bar.
    let dp = blocked.value("x.dp");
    let x = root(0.0, 1.0, |x| 0.4 * BAR * (14.0 * x + 0.3 * x * x) - dp);
    let open = (dp / BAR - 3.0) / 1.5;
    let past = open * open * (3.0 - 2.0 * open) * opening(150e-6, ATM + dp, ATM);
    let rho = density(ATM + dp / 2.0);
    near(blocked.value("x.mdot"), x * rho / 600.0, 1e-4);
    near(blocked.value("x.bypass.mdot"), past, 1e-6);
    near(x + past / rho * 600.0, 1.0, 2e-3);
}

/// A bypass and a port larger than the usual line of 1000 mm^2 need a larger line.
#[test]
fn large_openings_fit_into_large_lines() {
    let area = 1500e-6;
    // The equation of the opening with a line of 4000 mm^2; the flow is turbulent.
    let flow = |from: f64, to: f64| {
        let rho = density(f64::midpoint(from, to));
        0.64 * area * (2.0 * rho * (from - to) / (1.0 - (area / 4e-3_f64).powi(2))).sqrt()
    };
    let mut run = held(
        "liquid",
        "storage.filter(area_bypass = {1500, 'mm^2'}, port_area = {4000, 'mm^2'})",
        "A=10 B=0 clogging:0",
    );
    run.to(1e-3);
    near(run.value("x.bypass.mdot"), flow(ATM + 10.0 * BAR, ATM), 1e-6);
    // The piston leaks so much that both ports lose pressure.
    let mut run = bench(
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           supply = I.reservoir(p0 = {21, 'bar'});
           x = F.cylinders.cylinder(bore = {250, 'mm'}, rod = {180, 'mm'}, x_start = {0.15, 'm'}, ...
               area_port = {1500, 'mm^2'}, line_area = {4000, 'mm^2'}, leak = {5, 'l/(s*bar)'});
         end
         connections
           connect(oil.A, tank.A, x.B); connect(supply.A, x.A);
           connect(x.R, x.C, *);
         end",
    );
    run.to(1.0);
    let (a, b) = (run.value("x.body.a.p"), run.value("x.body.b.p"));
    assert!(21.0 * BAR - a > BAR && b - ATM > BAR, "{a} {b}");
    near(run.value("x.port_A.mdot"), flow(21.0 * BAR, a), 1e-6);
    near(-run.value("x.port_B.mdot"), flow(b, ATM), 1e-6);
}
