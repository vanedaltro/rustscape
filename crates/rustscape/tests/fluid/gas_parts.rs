//! The parts for gases. Numbers named after `CoolProp` come from version 8.1.0.
//! It gives air a molar mass of 28.96546 g/mol, the paper with the equation of
//! state 28.9586 g/mol; they are converted to the latter.

use std::f64::consts::PI;

use rustscape::results::{FluidAccount, FluidMeter};
use rustscape::solver::Simulator;

use crate::bench::{advance, close, closes, run, text, try_run};

const R: f64 = 287.117;
const CP: f64 = 1004.7;
const KAPPA: f64 = CP / (CP - R);

/// Values after a run up to a time.
fn after(time: f64, sections: &str, names: &[&str]) -> Vec<f64> {
    let mut run = run(&[], sections);
    advance(&mut run, time);
    names.iter().map(|name| run.value(name).unwrap()).collect()
}

fn metered(run: &mut Simulator, volumes: &[&str]) -> FluidMeter {
    let mut meter = FluidMeter::new(run.model());
    for volume in volumes {
        for (quantity, content) in [("mdot", "mass"), ("energy", "energy")] {
            let variable = format!("{volume}.{content}");
            meter.stores(volume, quantity, &[&variable], |v| v[0]).unwrap();
        }
    }
    meter.attach(run).unwrap();
    meter
}

/// Two reservoirs with a nozzle between them, in a kind of gas.
fn nozzle(kind: &str, a: (f64, f64), b: (f64, f64)) -> f64 {
    let sections = format!(
        "  components
    a = foundation.gas.elements.reservoir(p0 = {{{}, 'Pa'}}, T0 = {{{}, 'K'}});
    b = foundation.gas.elements.reservoir(p0 = {{{}, 'Pa'}}, T0 = {{{}, 'K'}});
    o = foundation.gas.elements.local_restriction(area = {{1, 'mm^2'}}, Cd = 1);
    air = foundation.gas.utilities.properties(p_max = {{10, 'MPa'}}, ...
        gas_spec = foundation.enum.gas_spec.{kind});
  end
  connections
    connect(a.A, o.A, air.A);
    connect(b.A, o.B);
  end",
        a.0, a.1, b.0, b.1
    );
    after(0.0, &sections, &["o.mdot"])[0]
}

/// The formula of Saint-Venant and Wantzel for a perfect gas from rest.
#[test]
fn an_orifice_follows_the_theory_of_nozzles_until_it_chokes() {
    let (p, t) = (4e5, 350.0);
    let theory = |ratio: f64| {
        let critical = (2.0 / (KAPPA + 1.0)).powf(KAPPA / (KAPPA - 1.0));
        if ratio <= critical {
            let power = (KAPPA + 1.0) / (2.0 * (KAPPA - 1.0));
            return 1e-6 * p * (KAPPA / (R * t)).sqrt() * (2.0 / (KAPPA + 1.0)).powf(power);
        }
        // From the speed at the outlet and the density there
        let speed = (2.0 * CP * t * (1.0 - ratio.powf(R / CP))).sqrt();
        1e-6 * speed * p / (R * t) * ratio.powf(1.0 / KAPPA)
    };
    for ratio in [0.95, 0.8, 0.6, 0.53, 0.52, 0.3, 0.05] {
        let found = nozzle("perfect_gas", (p, t), (ratio * p, 300.0));
        close(found, theory(ratio), 2e-4);
        let back = nozzle("perfect_gas", (ratio * p, 300.0), (p, t));
        close(back, -found, 1e-9);
    }
    // Below the critical ratio nothing changes any more.
    let flow = |ratio: f64| nozzle("perfect_gas", (p, t), (ratio * p, 300.0));
    close(flow(0.05), flow(0.5), 1e-11);
}

/// Against the exact expansion at constant entropy with the properties of
/// `CoolProp`. The parts keep the isentropic exponent of the gas in front.
#[test]
fn nozzles_for_other_kinds_of_gas_are_close_to_exact_expansions() {
    let hot = [(0.9, 82.928_176), (0.7, 124.637_37), (0.1, 133.053_71)];
    for (ratio, exact) in hot {
        let found = nozzle("semiperfect_gas", (1e5, 900.0), (ratio * 1e5, 900.0));
        close(found, 1e-6 * exact, 5e-3);
    }
    // The comment of `local_restriction` allows 0.5 % up to 2 MPa and 1.5 % up to 8 MPa.
    for (ratio, exact) in [(0.9, 2_890.295_2), (0.7, 4_375.453_6), (0.1, 4_702.630_8)] {
        let found = nozzle("real_gas", (2e6, 300.0), (ratio * 2e6, 300.0));
        close(found, 1e-6 * exact, 5e-3);
    }
    for (ratio, exact) in [(0.9, 13_053.444), (0.7, 19_972.15), (0.1, 21_664.257)] {
        let found = nozzle("real_gas", (8e6, 250.0), (ratio * 8e6, 250.0));
        close(found, 1e-6 * exact, 1.5e-2);
        // A perfect gas would be wrong by more than that.
        let perfect = nozzle("perfect_gas", (8e6, 250.0), (ratio * 8e6, 250.0));
        assert!((perfect / (1e-6 * exact) - 1.0).abs() > 2e-2, "{perfect}");
    }
}

fn sensed(kind: &str, p: f64, t: f64) -> Vec<f64> {
    let sections = format!(
        "  components
    a = foundation.gas.elements.reservoir(p0 = {{{p}, 'Pa'}}, T0 = {{{t}, 'K'}});
    s = foundation.gas.sensors.properties;
    air = foundation.gas.utilities.properties(p_max = {{10, 'MPa'}}, ...
        gas_spec = foundation.enum.gas_spec.{kind});
  end
  connections
    connect(a.A, s.A, air.A);
  end"
    );
    after(0.0, &sections, &["s.RHO", "s.CP", "s.C", "s.H", "s.S"])
}

#[test]
fn tables_of_air_agree_with_another_program_between_their_points() {
    let start = sensed("real_gas", 1e5, 300.0);
    let cases = [
        (3.7e6, 335.0, [38.454_310, 1_051.790_9, 373.697_42, 29_146.289, -943.574_09]),
        (7.3e6, 287.0, [90.157_894, 1_136.419_6, 352.885_52, -29_794.36, -1_327.785_1]),
        (1.5e6, 620.0, [8.379_665_1, 1_060.122, 497.977_81, 328_187.15, -36.590_915]),
    ];
    for (p, t, expected) in cases {
        let found = sensed("real_gas", p, t);
        for k in 0..3 {
            close(found[k], expected[k], 1e-3);
        }
        assert!((found[3] - start[3] - expected[3]).abs() < 100.0, "{found:?}");
        assert!((found[4] - start[4] - expected[4]).abs() < 0.5, "{found:?}");
    }
    let cold = sensed("semiperfect_gas", 1e5, 300.0);
    let warm = sensed("semiperfect_gas", 1e5, 730.0);
    close(warm[1], 1_082.231_84, 1e-3);
    close(warm[3] - cold[3], 445_631.39, 2e-4);
    close(warm[0], 1e5 / (R * 730.0), 1e-9);
}

/// A perfect gas keeps its temperature in a pipe without heat exchange, so the mean density makes the loss
/// p1^2 - p2^2 = 2*R*T*(friction).
#[test]
fn a_pipe_loses_what_darcy_and_weisbach_say() {
    let flow = |p1: f64, p2: f64, d: f64| {
        let sections = format!(
            "  components
    a = foundation.gas.elements.reservoir(p0 = {{{p1}, 'Pa'}});
    b = foundation.gas.elements.reservoir(p0 = {{{p2}, 'Pa'}});
    o = foundation.gas.elements.pipe(length = {{20, 'm'}}, diameter = {{{d}, 'm'}}, segments = 4, ...
        roughness = {{0, 'm'}}, p_start = {{{}, 'Pa'}});
  end
  connections
    connect(a.A, o.A);
    connect(b.A, o.B);
  end",
            f64::midpoint(p1, p2)
        );
        after(200.0, &sections, &["o.rub(3).mdot"])[0]
    };
    let mu = 18.24e-6;
    // Hagen and Poiseuille
    let (p1, p2, d) = (1.4e5, 1.2e5, 1e-3_f64);
    let laminar = PI * d.powi(4) / (256.0 * mu * 20.0) * (p1 * p1 - p2 * p2) / (R * 293.15);
    assert!(4.0 * laminar / (PI * d * mu) < 1_000.0);
    close(flow(p1, p2, d), laminar, 2e-3);
    // Haaland for a smooth wall, by repeated insertion
    let (p1, p2, d) = (3.05e5, 3e5, 0.03_f64);
    let area = PI * d * d / 4.0;
    let mut turbulent = 0.01;
    for _ in 0..50 {
        let re = turbulent * d / (area * mu);
        let f = (-1.8 * (6.9 / re).log10()).powi(-2);
        turbulent = area * ((p1 * p1 - p2 * p2) / (R * 293.15) * d / (f * 20.0)).sqrt();
    }
    assert!(turbulent * d / (area * mu) > 4_000.0);
    close(flow(p1, p2, d), turbulent, 2e-3);
}

/// Each segment brings the gas closer to the wall by 1/(1 + NTU/n), in laminar
/// flow with a known Nusselt number.
#[test]
fn a_pipe_exchanges_heat_with_its_wall() {
    for n in [1_u8, 5] {
        let sections = format!(
            "  components
    a = foundation.gas.elements.reservoir;
    q = foundation.gas.sources.constant_mass_flow(mdot0 = {{2e-5, 'kg/s'}}, ...
        work_model = foundation.enum.source_work.none);
    o = foundation.gas.elements.pipe(segments = {n}, length = {{0.2, 'm'}});
    b = foundation.gas.elements.reservoir;
    h = foundation.thermal.sources.constant_temperature(T0 = {{400, 'K'}});
    z = foundation.thermal.elements.reference;
  end
  connections
    connect(a.A, q.A);
    connect(q.B, o.A);
    connect(b.A, o.B);
    connect(h.A, z.H);
    connect(h.B, o.H);
  end"
        );
        let last = if n == 1 { "o.cell.T".to_owned() } else { format!("o.cell({n}).T") };
        let found = after(200.0, &sections, &[&last, "h.Q", "b.Phi", "a.Phi"]);
        let units = 3.66 * 25.72e-3 * PI * 0.2 / (2e-5 * CP);
        let left = (1.0 + units / f64::from(n)).powi(-i32::from(n));
        let expected = 400.0 - (400.0 - 293.15) * left;
        // Conduction along the short pipe is small beside the flow.
        close(found[0] - 293.15, expected - 293.15, 2e-3);
        close(found[1], found[2] + found[3], 1e-6);
    }
}

/// A sealed cylinder that is squeezed: T*V^(kappa-1) stays the same, and the
/// work of the piston and the environment is found in the gas.
#[test]
fn a_piston_compresses_gas_without_loss() {
    let mut run = run(
        &[],
        "  components
    c = foundation.gas.elements.translational_mechanical_converter(x.value = {0.1, 'm'});
    s = foundation.mechanical.sources.constant_velocity(v0 = {-0.01, 'm/s'});
    w = foundation.mechanical.translational.reference;
  end
  connections
    connect(s.R, c.R);
    connect(s.C, c.C, w.V);
  end",
    );
    let mut meter = FluidMeter::new(run.model());
    meter.stores("c", "mdot", &["c.mass"], |v| v[0]).unwrap();
    // The environment pushes with its pressure on the piston.
    let content = |v: &[f64]| v[0] + 101_325.0 * 1e-3 * v[1];
    meter.stores("c", "energy", &["c.energy", "c.x"], content).unwrap();
    meter.attach(&mut run).unwrap();
    advance(&mut run, 5.0);
    let shrink: f64 = (1e-5 + 1e-3 * 0.1) / (1e-5 + 1e-3 * 0.05);
    close(run.value("c.T").unwrap(), 293.15 * shrink.powf(KAPPA - 1.0), 1e-7);
    let pressure = 101_325.0 * shrink.powf(KAPPA);
    close(run.value("c.p").unwrap(), pressure, 1e-7);
    close(run.value("c.f").unwrap(), -(pressure - 101_325.0) * 1e-3, 1e-6);
    let report = meter.report(&run).unwrap();
    let account = report.account("c", "energy").unwrap();
    assert!(account.exchanged > 1.0, "{report}");
    assert!(account.created().abs() < 1e-7 * account.exchanged, "{report}");
}

#[test]
fn a_vane_compresses_gas_without_loss() {
    let found = after(
        5.0,
        "  components
    c = foundation.gas.elements.rotational_mechanical_converter(angle.value = {1, 'rad'});
    s = foundation.mechanical.sources.constant_angular_velocity(w0 = {-0.1, 'rad/s'});
    w = foundation.mechanical.rotational.reference;
  end
  connections
    connect(s.R, c.R);
    connect(s.C, c.C, w.W);
  end",
        &["c.T", "c.t"],
    );
    let shrink: f64 = 11e-5 / 6e-5;
    close(found[0], 293.15 * shrink.powf(KAPPA - 1.0), 1e-7);
    close(found[1], -101_325.0 * (shrink.powf(KAPPA) - 1.0) * 1e-4, 1e-6);
}

fn compressor(kind: &str, work: &str, p: f64, rise: f64, flow: f64) -> Vec<f64> {
    let sections = format!(
        "  components
    a = foundation.gas.elements.reservoir(p0 = {{{p}, 'Pa'}}, T0 = {{300, 'K'}});
    b = foundation.gas.elements.reservoir(p0 = {{{}, 'Pa'}}, T0 = {{300, 'K'}});
    q = foundation.gas.sources.constant_mass_flow(mdot0 = {{{flow}, 'kg/s'}}, ...
        work_model = foundation.enum.source_work.{work});
    air = foundation.gas.utilities.properties(p_max = {{10, 'MPa'}}, ...
        gas_spec = foundation.enum.gas_spec.{kind});
  end
  connections
    connect(a.A, q.A, air.A);
    connect(b.A, q.B);
  end",
        p + rise
    );
    after(0.0, &sections, &["q.work", "a.Phi", "b.Phi", "q.T_AB"])
}

#[test]
fn sources_do_the_work_of_an_ideal_compressor() {
    let ideal = CP * 300.0 * (5.0_f64.powf(R / CP) - 1.0);
    let found = compressor("perfect_gas", "isentropic", 1e5, 4e5, 0.01);
    close(found[0], 0.01 * ideal, 1e-6);
    close(found[1] + found[2], found[0], 1e-9);
    // Backwards it is a turbine, whose gas enters at the high pressure.
    let turbine = CP * 300.0 * (0.2_f64.powf(R / CP) - 1.0);
    let found = compressor("perfect_gas", "isentropic", 1e5, 4e5, -0.01);
    close(found[0], 0.01 * turbine, 1e-6);
    close(found[1] + found[2], found[0], 1e-9);
    // `CoolProp`: from 1 to 5 MPa, and an ideal gas from 10 to 100 Pa
    let found = compressor("real_gas", "isentropic", 1e6, 4e6, 0.01);
    close(found[0], 1_771.278_5, 1e-3);
    close(found[3], 475.424_64, 5e-4);
    let found = compressor("semiperfect_gas", "isentropic", 1e5, 9e5, 0.01);
    close(found[3], 574.052_67, 5e-4);
}

#[test]
fn a_source_without_work_keeps_the_enthalpy() {
    let sections = "  components
    a = foundation.gas.elements.reservoir;
    v = foundation.gas.elements.constant_volume_chamber;
    q = foundation.gas.sources.constant_mass_flow(work_model = foundation.enum.source_work.none);
    o = foundation.gas.elements.local_restriction;
  end
  connections
    connect(a.A, q.A, o.B);
    connect(q.B, v.A, o.A);
  end";
    let found = after(100.0, sections, &["v.T", "q.work", "o.mdot"]);
    close(found[0], 293.15, 1e-7);
    assert!(found[1].abs() < 1e-12);
    close(found[2], 1e-3, 1e-6);
}

#[test]
fn volume_flows_are_measured_at_the_inlet() {
    let flow = |part: &str, flow: f64| {
        let sections = format!(
            "  components
    a = foundation.gas.elements.reservoir(p0 = {{2e5, 'Pa'}});
    b = foundation.gas.elements.reservoir(p0 = {{5e5, 'Pa'}}, T0 = {{400, 'K'}});
    {part}
  end
  connections
    connect(a.A, q.A);
    connect(q.B, m.A);
    connect(m.B, b.A);
  end"
        );
        after(0.0, &sections.replace("FLOW", &flow.to_string()), &["m.M", "m.V"])
    };
    let part = "q = foundation.gas.sources.constant_volume_flow(q0 = {FLOW, 'm^3/s'});
    m = foundation.gas.sensors.flow;";
    let found = flow(part, 1e-3);
    close(found[0], 1e-3 * 2e5 / (R * 293.15), 1e-9);
    let found = flow(part, -1e-3);
    close(found[0], -1e-3 * 5e5 / (R * 400.0), 1e-6);
    close(found[1], -1e-3, 1e-6);
}

const LOOP: &str = "  components
    v = foundation.gas.elements.constant_volume_chamber(T.value = {350, 'K'});
    q = foundation.gas.sources.mass_flow;
    s = foundation.signal.sources.sine(amp = {2e-4, 'kg/s'}, frequency = {0.5, 'Hz'});
    o = foundation.gas.elements.local_restriction;
    i = foundation.gas.elements.pipe(segments = 2);
    u = foundation.gas.elements.constant_volume_chamber;
    air = foundation.gas.utilities.properties(gas_spec = foundation.enum.gas_spec.KIND);
  end
  connections
    connect(s.y, q.S);
    connect(v.A, q.A, air.A);
    connect(q.B, i.A);
    connect(i.B, u.A, o.A);
    connect(o.B, v.A);
  end";

/// A pump that turns round every second, in a sealed loop. The end of the
/// zero flow makes no events.
#[test]
fn accounts_close_in_a_loop_whose_flow_reverses() {
    for kind in ["perfect_gas", "semiperfect_gas", "real_gas"] {
        let mut run = run(&[], &LOOP.replace("KIND", kind));
        let volumes = ["v", "u", "i.cell(1)", "i.cell(2)"];
        let meter = metered(&mut run, &volumes);
        advance(&mut run, 0.5);
        assert!(run.value("o.mdot").unwrap() > 1e-5);
        advance(&mut run, 1.5);
        assert!(run.value("o.mdot").unwrap() < -1e-5);
        advance(&mut run, 10.0);
        let report = closes(&meter, &run, &["q"], 1e-6);
        // What the source created is the work that it did.
        let created: f64 = report
            .accounts
            .iter()
            .filter(|a| a.quantity == "energy")
            .map(FluidAccount::created)
            .sum();
        let work = report.account("q", "energy").unwrap().created();
        assert!(work > 0.0 && (created / work - 1.0).abs() < 1e-3, "{report}");
        let events = run.statistics().events;
        assert!(events <= 2, "{events} events in {kind}");
    }
}

#[test]
fn a_sealed_loop_keeps_its_mass_for_an_hour() {
    let sections = LOOP.replace("KIND", "perfect_gas").replace(
        "s = foundation.signal.sources.sine(amp = {2e-4, 'kg/s'}, frequency = {0.5, 'Hz'});",
        "s = foundation.signal.sources.constant(c = {1e-6, 'kg/s'});",
    );
    let mut run = run(&[], &sections);
    let mass = |run: &Simulator| -> f64 {
        let parts = ["v.mass", "u.mass", "i.cell(1).mass", "i.cell(2).mass"];
        parts.iter().map(|name| run.value(name).unwrap()).sum()
    };
    advance(&mut run, 0.0);
    let before = mass(&run);
    advance(&mut run, 3_600.0);
    close(mass(&run), before, 1e-6);
}

/// Rounding must not make an opening look for the direction of its flow.
#[test]
fn a_restriction_at_rest_causes_no_events() {
    let mut run = run(
        &[],
        "  components
    a = foundation.gas.elements.reservoir;
    v = foundation.gas.elements.constant_volume_chamber;
    o = foundation.gas.elements.local_restriction;
  end
  connections
    connect(a.A, o.A);
    connect(o.B, v.A);
  end",
    );
    advance(&mut run, 100.0);
    assert_eq!(run.statistics().events, 0);
    close(run.value("v.p").unwrap(), 101_325.0, 1e-9);
}

/// A vessel empties through a choked nozzle: with no heat exchange its
/// pressure is p0*(1 + (kappa-1)/2*t/tau)^(-2*kappa/(kappa-1)).
#[test]
fn a_vessel_empties_through_a_choked_nozzle() {
    let found = after(
        2.0,
        "  components
    v = foundation.gas.elements.constant_volume_chamber(p.value = {10, 'bar'});
    o = foundation.gas.elements.variable_local_restriction(Cd = 1);
    s = foundation.signal.sources.constant(c = {1, 'mm^2'});
    b = foundation.gas.elements.reservoir;
  end
  connections
    connect(s.y, o.S);
    connect(v.A, o.A);
    connect(o.B, b.A);
  end",
        &["v.p", "v.T"],
    );
    let sound = (KAPPA * R * 293.15).sqrt();
    let power = (KAPPA + 1.0) / (2.0 * (KAPPA - 1.0));
    let tau = 1e-3 / (1e-6 * sound) * (2.0 / (KAPPA + 1.0)).powf(-power);
    let shrink = 1.0 + (KAPPA - 1.0) / 2.0 * 2.0 / tau;
    let pressure = 1e6 * shrink.powf(-2.0 * KAPPA / (KAPPA - 1.0));
    assert!(pressure > 2.0 * 101_325.0);
    close(found[0], pressure, 1e-5);
    close(found[1], 293.15 / shrink.powi(2), 1e-5);
}

#[test]
fn wrong_tables_are_refused() {
    let refused = |arguments: &str| {
        let sections = format!(
            "  components
    v = foundation.gas.elements.constant_volume_chamber;
    g = foundation.gas.utilities.properties(gas_spec = foundation.enum.gas_spec.{arguments});
  end
  connections
    connect(v.A, g.A);
  end"
        );
        try_run(&[], &sections).err().unwrap_or_default()
    };
    let small = "real_gas, T_TLU = {[200, 1000], 'K'}, p_TLU = {[1e3; 2e6; 3e6], 'Pa'}, \
        rho_pT = {[0.02, 0.004; 30, 7; 29, 10], 'kg/m^3'}, h_pT = {[2e5, 1e6; 2e5, 1e6; 2e5, 1e6], 'J/kg'}, \
        s_pT = {zeros(3, 2), 'J/(kg*K)'}, cp_pT = {1e3*ones(3, 2), 'J/(kg*K)'}, a_pT = {900*ones(3, 2), 'm/s'}, \
        mu_pT = {1e-5*ones(3, 2), 'Pa*s'}, k_pT = {0.02*ones(3, 2), 'W/(m*K)'}, h_T = {[2e5, 1e6], 'J/kg'}, \
        cp_T = {[1e3, 1e3], 'J/(kg*K)'}, mu_T = {[1e-5, 1e-5], 'Pa*s'}, k_T = {[0.02, 0.02], 'W/(m*K)'}";
    let message = refused(small);
    assert!(message.contains("out of order at element 3"), "{message}");
    let falling = "semiperfect_gas, T_TLU = {[200, 600, 1000], 'K'}, h_T = {[2, 7, 6]*1e5, 'J/kg'}, \
        cp_T = {[1e3, 1e3, 1e3], 'J/(kg*K)'}, mu_T = {[1, 1, 1]*1e-5, 'Pa*s'}, k_T = {[1, 1, 1]*0.02, 'W/(m*K)'}";
    let message = refused(falling);
    assert!(message.contains("out of order at element 3"), "{message}");
    let message = refused("real_gas, p_max = {20, 'MPa'}");
    assert!(message.contains("p_TLU must cover p_min to p_max"), "{message}");
}

/// The range holds for every connection point, also where nothing is stored.
#[test]
fn a_reservoir_outside_the_range_is_refused() {
    let sections = "  components
    a = foundation.gas.elements.reservoir(T0 = {1200, 'K'});
    b = foundation.gas.elements.reservoir;
    o = foundation.gas.elements.local_restriction;
  end
  connections
    connect(a.A, o.A);
    connect(b.A, o.B);
  end";
    let message = match try_run(&[], sections) {
        Ok(mut run) => run.advance(1.0).err().map(|errors| text(&errors)).unwrap_or_default(),
        Err(message) => message,
    };
    assert!(message.contains("above the range of the gas"), "{message}");
    assert!(message.contains("`a.A`") || message.contains("a.A.T"), "{message}");
}

/// Only the tables of the chosen kind of gas count, so the others need not have
/// the same size. Values by hand from a constant specific heat of 1000 J/(kg*K).
#[test]
fn a_gas_can_be_given_by_the_tables_of_its_kind_alone() {
    let sensed = |arguments: &str| {
        let sections = format!(
            "  components
    a = foundation.gas.elements.reservoir(p0 = {{1e5, 'Pa'}}, T0 = {{400, 'K'}});
    s = foundation.gas.sensors.properties;
    g = foundation.gas.utilities.properties(R_gas = {{300, 'J/(kg*K)'}}, ...
        T_TLU = {{[200, 600, 1000], 'K'}}, gas_spec = foundation.enum.gas_spec.{arguments});
  end
  connections
    connect(a.A, g.A, s.A);
  end"
        );
        after(0.0, &sections, &["s.H", "s.RHO", "s.CP", "s.C"])
    };
    let check = |found: Vec<f64>| {
        close(found[0], 4e5, 1e-9);
        close(found[1], 1e5 / (300.0 * 400.0), 1e-9);
        close(found[2], 1e3, 1e-9);
        close(found[3], (1e3_f64 / 700.0 * 300.0 * 400.0).sqrt(), 1e-9);
    };
    check(sensed(
        "semiperfect_gas, h_T = {[2, 6, 10]*1e5, 'J/kg'}, cp_T = {[1, 1, 1]*1e3, 'J/(kg*K)'}, \
         mu_T = {[1, 1, 1]*1e-5, 'Pa*s'}, k_T = {[1, 1, 1]*0.02, 'W/(m*K)'}",
    ));
    // The same gas as a table over the pressure
    check(sensed(
        "real_gas, p_TLU = {[1e3; 1e6; 3e6], 'Pa'}, \
         rho_pT = {[1e3; 1e6; 3e6]*(1./[200, 600, 1000])/300, 'kg/m^3'}, \
         h_pT = {ones(3, 1)*[2, 6, 10]*1e5, 'J/kg'}, s_pT = {zeros(3, 3), 'J/(kg*K)'}, \
         cp_pT = {1e3*ones(3, 3), 'J/(kg*K)'}, \
         a_pT = {ones(3, 1)*sqrt(1e3/700*300*[200, 600, 1000]), 'm/s'}, \
         mu_pT = {1e-5*ones(3, 3), 'Pa*s'}, k_pT = {0.02*ones(3, 3), 'W/(m*K)'}",
    ));
}

/// Gnielinski's formula is negative below Re = 1000. A hot wall must warm the gas
/// also where the user lets turbulence begin early.
#[test]
fn a_hot_wall_warms_gas_at_every_reynolds_number() {
    let sections = "  components
    a = foundation.gas.elements.reservoir;
    q = foundation.gas.sources.constant_mass_flow(mdot0 = {9e-5, 'kg/s'}, ...
        work_model = foundation.enum.source_work.none);
    o = foundation.gas.elements.pipe(length = {0.2, 'm'}, Re_laminar = 300, Re_turbulent = 600);
    b = foundation.gas.elements.reservoir;
    h = foundation.thermal.sources.constant_temperature(T0 = {400, 'K'});
    z = foundation.thermal.elements.reference;
  end
  connections
    connect(a.A, q.A);
    connect(q.B, o.A);
    connect(b.A, o.B);
    connect(h.A, z.H);
    connect(h.B, o.H);
  end";
    let units = 3.66 * 25.72e-3 * PI * 0.2 / (9e-5 * CP);
    let expected = (400.0 - 293.15) * units / (1.0 + units);
    close(after(20.0, sections, &["o.cell.T"])[0] - 293.15, expected, 2e-3);
}

#[test]
fn a_range_is_explained_with_its_own_limit() {
    let sections = "  components
    a = foundation.gas.elements.reservoir;
    q = foundation.gas.sources.constant_mass_flow(mdot0 = {1e-4, 'kg/s'}, ...
        work_model = foundation.enum.source_work.none);
    v = foundation.gas.elements.constant_volume_chamber;
  end
  connections
    connect(v.A, q.A);
    connect(q.B, a.A);
  end";
    let message = text(&run(&[], sections).advance(20.0).unwrap_err());
    assert!(message.contains(".A.T` reached 200 K, and the limit is 200 K"), "{message}");
    assert!(!message.contains("limit is 0 K"), "{message}");
}
