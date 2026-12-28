//! Pumps on their curves, in series and parallel, at other speeds, backwards and at rest, the
//! casing, circulators, and the jet pump against its own three equations.

use crate::{FIXED, G, bench, closes, disc, near, quick, root, warnings};

/// Head in m of the default pumps at a flow in m^3/h: the parabola through 6, 5 and 2 m.
fn head(flow: f64) -> f64 {
    6.0 - flow * flow / 4.0
}

/// Head in m that a fitting with the loss coefficient `k` in a pipe of 25 mm takes, for 1 m^3/h.
fn loss(k: f64) -> f64 {
    let speed = 1.0 / 3600.0 / disc(0.025);
    k * speed * speed / (2.0 * G)
}

const SHAFT: &str = "s = MS.constant_angular_velocity(w0 = {2900, 'rpm'}); still = MR.reference;";

#[test]
fn a_pump_and_a_pipe_meet_where_their_curves_cross() {
    let mut run = bench(
        &format!(
            "{FIXED} {SHAFT} x = piping.pumps.centrifugal_pump(rho_nominal = {{1000, 'kg/m^3'}}); f = piping.fittings.fitting(K = 20); r1 = TL.reservoir; r2 = TL.reservoir;"
        ),
        "w.A r1.A x.A; x.B f.A; f.B r2.A; s.R x.R; s.C x.C still.W",
    );
    run.to(2000.0);
    let flow = (6.0 / (0.25 + loss(20.0))).sqrt();
    near(run.value("x.V") * 3600.0, flow, 1e-5);
    near(run.value("x.H"), head(flow), 1e-5);
    // The straight line through 35, 50 and 65 W, for each radian of the shaft
    let power = 35.0 + 7.5 * flow;
    near(run.value("x.t"), power / (2900.0 * std::f64::consts::PI / 30.0), 1e-5);
    // All of it warms the water, once the casing is as warm as it gets.
    let lost = power - 1000.0 * G * head(flow) * flow / 3600.0;
    near(run.value("f.Phi") + run.value("r1.Phi"), power, 1e-4);
    // The heat goes from the casing through 100 W/K to the water that leaves.
    near(run.value("x.T_casing") - 293.15, lost / (4200.0 * flow / 3.6) + lost / 100.0, 1e-3);
    closes(&mut run, &["s"]);
}

#[test]
fn pumps_in_series_add_heads_and_in_parallel_flows() {
    let common = format!(
        "{FIXED} {SHAFT} r1 = TL.reservoir; r2 = TL.reservoir; f = piping.fittings.fitting(K = 20);
        a = piping.pumps.centrifugal_pump; b = piping.pumps.centrifugal_pump;"
    );
    let shafts = "s.R a.R b.R; s.C a.C b.C still.W";
    let mut row = bench(&common, &format!("w.A r1.A a.A; a.B b.A; b.B f.A; f.B r2.A; {shafts}"));
    row.to(1.0);
    let flow = (12.0 / (0.5 + loss(20.0))).sqrt();
    near(row.value("a.V") * 3600.0, flow, 1e-5);
    near(row.value("a.H") + row.value("b.H"), 2.0 * head(flow), 1e-5);
    let mut side = bench(&common, &format!("w.A r1.A a.A b.A; a.B b.B f.A; f.B r2.A; {shafts}"));
    side.to(1.0);
    let each = (6.0 / (0.25 + 4.0 * loss(20.0))).sqrt();
    near(side.value("a.V") * 3600.0, each, 1e-5);
    near(side.value("f.mdot"), 2.0 * each / 3.6, 1e-5);
    closes(&mut side, &["s"]);
}

#[test]
fn a_pump_follows_the_similarity_laws() {
    let at = |speed: f64| {
        let mut run = bench(
            &format!("{FIXED} s = MS.constant_angular_velocity(w0 = {{{speed}, 'rpm'}}); still = MR.reference; x = piping.pumps.centrifugal_pump;
                f = piping.fittings.fitting(K = 20); r1 = TL.reservoir; r2 = TL.reservoir;"),
            "w.A r1.A x.A; x.B f.A; f.B r2.A; s.R x.R; s.C x.C still.W",
        );
        run.to(1.0);
        [run.value("x.V"), run.value("x.H"), run.value("x.t") * speed]
    };
    let (whole, half) = (at(2900.0), at(1450.0));
    near(half[0], whole[0] / 2.0, 1e-5);
    near(half[1], whole[1] / 4.0, 1e-5);
    near(half[2], whole[2] / 8.0, 1e-5);
}

#[test]
fn a_resting_pump_is_a_resistance_and_backwards_flow_finds_more_head() {
    // 1 bar pushes water through the resting pump: only the bend of its curve is left.
    let pushed = |speed: f64, p: f64| {
        let mut run = bench(
            &format!("{FIXED} s = MS.constant_angular_velocity(w0 = {{{speed}, 'rpm'}}); still = MR.reference; x = piping.pumps.centrifugal_pump;
                r1 = TL.reservoir(p0 = {{3e5, 'Pa'}}); r2 = TL.reservoir(p0 = {{{}, 'Pa'}});", 3e5 + p),
            "w.A r1.A x.A; x.B r2.A; s.R x.R; s.C x.C still.W",
        );
        run.to(10.0);
        run.value("x.V") * 3600.0
    };
    let bar = 1e5 / (1000.0 * G);
    near(pushed(0.0, -1e5), (4.0 * bar).sqrt(), 1e-5);
    near(pushed(0.0, 1e5), -(4.0 * bar).sqrt(), 1e-5);
    near(pushed(2900.0, 1e5), -(4.0 * (bar - 6.0)).sqrt(), 1e-5);
}

#[test]
fn a_pump_against_a_closed_pipe_warms_up() {
    // No water flows. The casing takes 35 W and gives half of its conductance to each port; at
    // B only the little that the resting water conducts leads away.
    let mut run = bench(
        &format!(
            "{FIXED} {SHAFT} x = piping.pumps.centrifugal_pump(rho_nominal = {{1000, 'kg/m^3'}}); shut = TL.cap; r1 = TL.reservoir;"
        ),
        "w.A r1.A x.A; x.B shut.A; s.R x.R; s.C x.C still.W",
    );
    run.to(60.0);
    near(run.value("x.H"), 6.0, 1e-6);
    let conductance = 50.0 + 1.0 / (1.0 / 50.0 + 1.0 / 0.6);
    let warmer = 35.0 / conductance * (1.0 - (-60.0 * conductance / 4000.0_f64).exp());
    near(run.value("x.T_casing") - 293.15, warmer, 1e-4);
    closes(&mut run, &["s"]);
}

#[test]
fn a_pump_loses_three_percent_of_its_head_at_its_npsh() {
    // This water has no vapour pressure, so the head at A is that of the reservoir.
    let with = |npsh: f64| {
        let p = 1000.0 * G * npsh;
        let mut run = bench(
            &format!("{FIXED} {SHAFT} x = piping.pumps.centrifugal_pump(NPSH = {{2, 'm'}}); q = TLS.constant_mass_flow(mdot0 = {{{}, 'kg/s'}});
                r1 = TL.reservoir(p0 = {{{p}, 'Pa'}}); r2 = TL.reservoir;", 2.0 / 3.6),
            "w.A r1.A x.A; x.B q.A; q.B r2.A; s.R x.R; s.C x.C still.W",
        );
        run.to(1.0);
        (run.value("x.H"), warnings(&run))
    };
    let (full, quiet) = with(20.0);
    near(full, 5.0, 1e-6);
    assert!(quiet.is_empty(), "{quiet}");
    let (less, _) = with(2.0);
    near(less, 5.0 - 0.03 * 6.0, 1e-3);
    let (little, warned) = with(1.1);
    assert!(little < 0.95 * full, "{little}");
    assert!(warned.contains("cavitates"), "{warned}");
}

/// Head, speed and electric power of a circulator with a given flow in m^3/h.
fn circulator(mode: &str, u: f64, flow: f64) -> [f64; 3] {
    let mut run = bench(
        &format!("{FIXED} x = piping.pumps.circulator(mode = piping.pumps.circulator_mode.{mode}, rho_nominal = {{1000, 'kg/m^3'}}); u = SS.constant(c = {u});
            q = TLS.constant_mass_flow(mdot0 = {{{}, 'kg/s'}}); r1 = TL.reservoir(p0 = {{3, 'bar'}}); r2 = TL.reservoir;", flow / 3.6),
        "w.A r1.A x.A; x.B q.A; q.B r2.A; u.y x.u",
    );
    run.to(1000.0);
    closes(&mut run, &["x", "q"]);
    [run.value("x.H"), run.value("x.speed"), run.value("x.P")]
}

#[test]
fn circulators_keep_the_head_that_they_are_told_to() {
    let power = |n: f64, flow: f64| (35.0 * n.powi(3) + 7.5 * n * n * flow) / 0.7 + 2.0;
    let speed = |aim: f64, flow: f64| ((aim + flow * flow / 4.0) / 6.0).sqrt();
    let mut cases = vec![("speed", 0.5, 1.0, 6.0 * 0.25 - 0.25, 0.5)];
    cases.push(("constant", 0.5, 1.0, 3.0, speed(3.0, 1.0)));
    cases.push(("proportional", 0.5, 1.0, 1.875, speed(1.875, 1.0)));
    // More than the pump has: it runs along its curve.
    cases.push(("constant", 1.0, 3.5, head(3.5), 1.0));
    for (mode, u, flow, expected, n) in cases {
        let [h, turn, p] = circulator(mode, u, flow);
        near(h, expected, 2e-5);
        near(turn, n, 1e-5);
        near(p, power(n, flow), 1e-4);
    }
}

#[test]
fn a_circulator_that_is_off_starts_and_runs_up() {
    for mode in ["speed", "constant", "proportional"] {
        let mut run = quick(
            &format!("x = piping.pumps.circulator(mode = piping.pumps.circulator_mode.{mode}); u = SS.step(t_step = {{5, 's'}}, before = 0, after = 1);
                f = piping.fittings.fitting(K = 20); r1 = TL.reservoir(p0 = {{3, 'bar'}}); r2 = TL.reservoir(p0 = {{3, 'bar'}});"),
            "r1.A x.A; x.B f.A; f.B r2.A; u.y x.u",
        );
        run.to(4.9);
        assert!(run.value("f.mdot") < 0.01, "{mode}");
        run.to(20.0);
        assert!(run.value("f.mdot") > 0.7, "{mode}: {}", run.value("f.mdot"));
        closes(&mut run, &["x"]);
    }
    // The speed follows with a time constant of 1 s.
    let mut run = quick(
        "x = piping.pumps.circulator; u = SS.constant(c = 1); r1 = TL.reservoir(p0 = {3, 'bar'}); r2 = TL.reservoir(p0 = {3, 'bar'}); f = piping.fittings.fitting;",
        "r1.A x.A; x.B f.A; f.B r2.A; u.y x.u",
    );
    run.to(1.0).is("x.speed", 1.0 - (-1.0_f64).exp(), 1e-6);
}

/// Flows at P and S and the pressure at the entry of the throat, from the balance of momentum.
/// What leaves the throat at its entry gives it no momentum.
fn jet([p, s, d]: [f64; 3]) -> [f64; 3] {
    let (a, whole) = (disc(0.005), disc(0.010));
    let ring = whole - a;
    let speed = |fall: f64, k: f64| fall.signum() * (2000.0 * fall.abs() / k).sqrt();
    let flows = |p_o: f64| (a * speed(p - p_o, 1.05), ring * speed(s - p_o, 1.1));
    let p_o = root(-3e5, p.max(s).max(d), |p_o| {
        let (m_p, m_s) = flows(p_o);
        let v = (m_p + m_s) / (1000.0 * whole);
        // Pressure behind the throat from forces on the liquid in it, then friction and diffuser
        let thrust = (m_p.max(0.0).powi(2) / a + m_s.max(0.0).powi(2) / ring) / 1000.0;
        let p_mixed = p_o + thrust / whole - 1000.0 * v * v.abs();
        p_mixed + (1.0 - 0.25) * 500.0 * v * v.abs() - d
    });
    let (m_p, m_s) = flows(p_o);
    [m_p, m_s, p_o]
}

fn jet_circuit([p, s, d]: [f64; 3]) -> crate::Bench {
    let mut run = bench(
        &format!(
            "{FIXED} x = piping.pumps.jet_pump; r1 = TL.reservoir(p0 = {{{p}, 'Pa'}}); r2 = TL.reservoir(p0 = {{{s}, 'Pa'}}); r3 = TL.reservoir(p0 = {{{d}, 'Pa'}});"
        ),
        "w.A r1.A x.P; r2.A x.S; x.D r3.A",
    );
    run.to(2.0);
    run
}

#[test]
fn a_jet_pump_follows_the_momentum_in_its_throat() {
    for pressures in [[4e5, 2.0e5, 2.2e5], [8e5, 4.0e5, 4.8e5], [5e5, 3.0e5, 3.0e5]] {
        let run = jet_circuit(pressures);
        let [m_p, m_s, p_o] = jet(pressures);
        assert!(p_o > 1e4, "boils");
        near(run.value("x.drive.mdot"), m_p, 1e-4);
        near(run.value("x.suction.mdot"), m_s, 1e-3);
        near(run.value("x.ratio"), m_s / m_p, 1e-3);
        near(run.value("x.p_o"), p_o, 1e-3);
    }
}

#[test]
fn a_jet_pump_with_too_much_pressure_behind_it_flows_backwards() {
    // No port takes water in from a lower pressure, whatever drives it.
    for pressures in [[4e5, 1.0e5, 3.5e5], [1e5, 1.0e5, 1.5e5], [4e5, 2.0e5, 3.0e5]] {
        let mut run = jet_circuit(pressures);
        let [m_p, m_s, p_o] = jet(pressures);
        assert!(m_s < 0.0);
        assert!((m_p > 0.0) == (pressures[0] > pressures[2]), "{m_p}");
        near(run.value("x.drive.mdot"), m_p, 1e-3);
        near(run.value("x.suction.mdot"), m_s, 1e-3);
        near(run.value("x.p_o"), p_o, 1e-3);
        closes(&mut run, &[]);
    }
}

#[test]
fn a_jet_pump_draws_no_more_than_boiling_lets_it() {
    // A strong jet would need a negative pressure in the throat.
    let mut run = jet_circuit([12e5, 1.0e5, 1.0e5]);
    let warned = warnings(&run);
    assert!(warned.contains("boils"), "{warned}");
    assert!(run.value("x.p_o") > -1.0, "{}", run.value("x.p_o"));
    let most = (disc(0.010) - disc(0.005)) * (2000.0 * 1.0e5 / 1.1_f64).sqrt();
    near(run.value("x.suction.mdot"), most, 1e-3);
    closes(&mut run, &[]);
}
