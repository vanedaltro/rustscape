//! Devices with losses, and what carries their heat away.

use rustscape::solver::Settings;

use crate::bench::{Bench, along, balanced, close, narrow};

/// The tables of the package at 25 degC, written down once more.
const V_DIODE: [(f64, f64); 6] =
    [(0.0, 0.0), (10.0, 0.85), (50.0, 1.2), (100.0, 1.45), (200.0, 1.8), (400.0, 2.35)];
const V_IGBT: [(f64, f64); 6] =
    [(0.0, 0.0), (10.0, 0.85), (50.0, 1.15), (100.0, 1.35), (200.0, 1.7), (400.0, 2.3)];

/// Something at rest with the temperature of `h`.
const COOL: &str = "h = constant_temperature(T0 = {25, 'degC'});";

#[test]
fn a_diode_has_the_voltage_of_its_datasheet() {
    for (current, wanted) in [(30.0, 1.025), (75.0, 1.325), (150.0, 1.625), (500.0, 2.625)] {
        assert!((along(&V_DIODE, current) - wanted).abs() < 1e-12);
        let bench = Bench::new(&format!(
            "components
               s = dc_current(i0 = {{{current}, 'A'}});
               d = electrical.semiconductors.diode;
               {COOL}
             end
             connections
               connect(s.n, d.p); connect(s.p, d.n, *); connect(h.A, *);
               connect(d.H, h.B);
             end"
        ));
        let mut run = bench.start(narrow());
        run.to(1e-3);
        close(run.value("d.v"), wanted, 1e-9);
        close(-run.value("d.Q"), wanted * current, 1e-9);
        balanced(&bench.audit().source("s"), 1e-3);
    }
}

#[test]
fn between_two_temperatures_a_diode_has_a_voltage_between() {
    // 100 A: 1.45 V at 25 degC and 1.35 V at 150 degC.
    let bench = Bench::new(
        "components
           s = dc_current(i0 = {100, 'A'});
           d = electrical.semiconductors.diode;
           h = constant_temperature(T0 = {75, 'degC'});
           b = electrical.semiconductors.diode;
           back = dc_voltage(v0 = {-500, 'V'});
         end
         connections
           connect(s.n, d.p); connect(s.p, d.n, back.n, b.n, *); connect(h.A, *);
           connect(back.p, b.p); connect(d.H, b.H, h.B);
         end",
    );
    let mut run = bench.start(narrow());
    run.to(1e-3);
    close(run.value("d.v"), 1.41, 1e-9);
    // It blocks with 1 uA for each volt, with a millivolt of hysteresis.
    close(run.value("b.i"), -499.999e-6, 1e-9);
}

/// A device that is pulsed 10,000 times a second and shares the current of
/// `size` amperes with a diode.
fn chopper(device: &str, size: f64) -> String {
    format!(
        "components
           s = dc_voltage(v0 = {{450, 'V'}});
           t = {device};
           d = electrical.semiconductors.diode;
           load = dc_current(i0 = {{{size}, 'A'}});
           pulses = foundation.signal.sources.pulse_train(t_delay = {{10, 'us'}}, t_width = {{40, 'us'}}, t_period = {{100, 'us'}});
           {COOL}
         end
         connections
           connect(s.p, t.p); connect(t.n, d.n, load.p); connect(load.n, d.p, s.n, *); connect(h.A, *);
           connect(pulses.y, t.g); connect(t.H, d.H, h.B);
         end"
    )
}

#[test]
fn switching_costs_the_energies_of_the_datasheet() {
    // At 150 A and 25 degC the tables have 9.5 mJ, 12 mJ and 8.25 mJ for 600 V.
    let bench = Bench::new(&chopper("igbt", 150.0));
    let audit = bench.audit().source("s").source("load");
    let (first, last) = (balanced(&audit, 0.5e-3), balanced(&audit, 1.5e-3));
    let heat = |part: &str| {
        // All of it leaves through the thermal port.
        let loss = |report: &rustscape::results::EnergyReport| report.account(part).unwrap().heat;
        (loss(&last) - loss(&first)) / 10.0
    };
    let voltage = |tail: f64| 450.0 + along(&V_DIODE, 150.0 - tail);
    // The switch conducts for 40 us and, while the diode recovers, carries the
    // recovery current as well. While it blocks, the tail current flows.
    let recovery = 8.25e-3 / (600.0 * 0.5e-6);
    let tail = 21.5e-3 / (600.0 * 0.5e-6);
    let on = 39.5e-6 * 150.0 * along(&V_IGBT, 150.0)
        + 0.5e-6 * (150.0 + recovery) * along(&V_IGBT, 150.0 + recovery);
    let off = 21.5e-3 * voltage(tail) / 600.0 + 1e-6 * 451.6_f64.powi(2) * 60e-6;
    close(heat("t"), on + off, 1e-3);
    let on = 59.5e-6 * 150.0 * along(&V_DIODE, 150.0)
        + 0.5e-6 * (150.0 - tail) * along(&V_DIODE, 150.0 - tail);
    let off = 8.25e-3 * (450.0 - along(&V_IGBT, 150.0 + recovery)) / 600.0
        + 1e-6 * 448.5_f64.powi(2) * 40e-6;
    close(heat("d"), on + off, 1e-3);
}

#[test]
fn a_short_pulse_still_costs_its_switching() {
    // 0.8 us is shorter than the time after which the current is read, 1 us.
    let text = chopper("igbt", 150.0).replace("{40, 'us'}", "{0.8, 'us'}");
    let bench = Bench::new(&text);
    let mut run = bench.start(narrow());
    run.to(205e-6);
    // The diode lets through 0.45 mA on top of the 150 A.
    close(run.value("t.I_tail"), 21.5e-3 / 3e-4, 1e-5);
}

#[test]
fn a_mosfet_conducts_in_both_directions() {
    // 16 mOhm at 25 degC. Backwards, the diode is beside it, whose table begins
    // with 2 V at 0.1 A, or 20 Ohm.
    let backwards = -50.0 / (1.0 / 0.016 + 1.0 / 20.0);
    // A blocked one conducts backwards through its diode,
    // which has 3.7 V at 50 A in its table: 3.9 V.
    for (gate, current, wanted) in [(1.0, 50.0, 0.8), (1.0, -50.0, backwards), (0.0, -50.0, -3.9)] {
        let bench = Bench::new(&format!(
            "components
               s = dc_current(i0 = {{{current}, 'A'}});
               t = mosfet;
               g = foundation.signal.sources.constant(c = {gate});
               {COOL}
             end
             connections
               connect(s.n, t.p); connect(s.p, t.n, *); connect(h.A, *);
               connect(g.y, t.g); connect(t.H, h.B);
             end"
        ));
        let mut run = bench.start(narrow());
        run.to(1e-3);
        close(run.value("t.v"), wanted, 1e-5);
        balanced(&bench.audit().source("s"), 1e-3);
    }
    // 1.1 mJ for 800 V, as a current for 0.1 us, and 0.45 mA through the diode.
    // The recovery of the diode has to be over when the current is read.
    let text = chopper("mosfet", 50.0).replace(".diode;", ".diode(t_rec = {0.1, 'us'});");
    let bench = Bench::new(&text);
    let mut run = bench.start(narrow());
    run.to(305e-6);
    close(run.value("t.I_tail"), 1.1e-3 / (800.0 * 0.1e-6), 2e-5);
    balanced(&bench.audit().source("s").source("load"), 0.5e-3);
}

fn heated(network: &str, flow: f64) -> Bench {
    Bench::new(&format!(
        "components
           q = foundation.thermal.sources.constant_heat_flow(Q0 = {{{flow}, 'W'}});
           z = {network};
           housing = constant_temperature(T0 = {{25, 'degC'}});
         end
         connections
           connect(q.A, housing.A, *); connect(q.B, z.A); connect(z.B, housing.B);
         end"
    ))
}

#[test]
fn a_thermal_impedance_follows_its_exponentials() {
    let bench = heated("foster_network", 1000.0);
    let mut run = bench.start(narrow());
    for time in [1e-3, 0.02, 0.3, 2.0] {
        run.to(time);
        let terms = [(0.01, 0.5e-3), (0.03, 10e-3), (0.05, 50e-3), (0.03, 200e-3)];
        let rise: f64 = terms.iter().map(|(r, tau)| r * (1.0 - f64::exp(-time / tau))).sum();
        close(run.value("z.T"), 1000.0 * rise, 1e-6);
    }
}

#[test]
fn layers_pass_heat_on() {
    // One layer is an exponential function.
    let bench = heated("cauer_network(R = {0.1, 'K/W'}, C = {2, 'J/K'})", 500.0);
    let mut run = bench.start(narrow());
    run.to(0.3);
    let share = 1.0 - f64::exp(-0.3 / 0.2);
    close(run.value("z.T") - 298.15, 50.0 * share, 1e-6);
    close(-run.value("z.Q_B"), 500.0 * share, 1e-6);

    // Four layers against a calculation with many small steps.
    let bench = heated("cauer_network", 500.0);
    let mut run = bench.start(narrow());
    run.to(0.1);
    let (r, c) = ([0.01, 0.03, 0.05, 0.03], [0.05, 0.3, 1.0, 6.0]);
    let slope = |t: [f64; 4]| {
        let flow = |k: usize| (t[k] - if k < 3 { t[k + 1] } else { 0.0 }) / r[k];
        let into = |k: usize| if k == 0 { 500.0 } else { flow(k - 1) };
        [0, 1, 2, 3].map(|k| (into(k) - flow(k)) / c[k])
    };
    let (mut t, step) = ([0.0; 4], 1e-5);
    for _ in 0..10_000 {
        let half = slope(t);
        let half = slope([0, 1, 2, 3].map(|k| t[k] + step / 2.0 * half[k]));
        t = [0, 1, 2, 3].map(|k| t[k] + step * half[k]);
    }
    for (k, wanted) in (1..).zip(t) {
        close(run.value(&format!("z.T({k})")) - 298.15, wanted, 1e-5);
    }
    // In the end the resistances alone count: 0.12 K/W.
    run.to(20.0);
    close(run.value("z.T(1)") - 298.15, 60.0, 1e-6);
}

#[test]
fn every_layer_needs_both_values() {
    let network = |values: &str| {
        let sections =
            format!("components\nz = {values};\nend\nconnections\nconnect(z.B, *);\nend");
        let compiled = match Bench::attempt(&sections) {
            Err(errors) => return errors,
            Ok(bench) => {
                rustscape::compiler::compile(&bench.model, &rustscape::compiler::Options::default())
            }
        };
        compiled.map_or_else(|errors| crate::bench::text(&errors), |_| String::new())
    };
    let found = network("cauer_network(R = {[0.1, 0.2], 'K/W'}, C = {2, 'J/K'})");
    assert!(found.contains("R and C must have the same number of values"), "{found}");
    let found = network("foster_network(R = {[0.1, 0.2], 'K/W'}, tau = {2, 's'})");
    assert!(found.contains("R and tau must have the same number of values"), "{found}");
}

/// A buck converter from 600 V with a heat sink that starts at 25 degC.
pub fn buck(kind: &str) -> Bench {
    Bench::new(&format!(
        "components
           s = dc_voltage(v0 = {{600, 'V'}});
           d = foundation.signal.sources.constant(c = 0.5);
           b = {kind}_half_bridge;
           l = inductor(l = {{0.5, 'mH'}}, i_L = {{value = {{100, 'A'}}, priority = priority.high}});
           c = capacitor(c = {{200, 'uF'}}, vc = {{value = {{297, 'V'}}, priority = priority.high}});
           r = resistor(R = {{3, 'Ohm'}});
           sink = foundation.thermal.elements.mass(mass = {{0.5, 'kg'}}, sp_heat = {{900, 'J/(kg*K)'}}, T = {{value = {{75, 'degC'}}, priority = priority.high}});
         end
         variables
           e_in = {{value = {{0, 'J'}}, priority = priority.high}};
           e_out = {{value = {{0, 'J'}}, priority = priority.high}};
           heat = {{value = {{0, 'J'}}, priority = priority.high}};
         end
         connections
           connect(d.y, b.d); connect(b.H, sink.M);
           connect(s.p, b.p); connect(b.a, l.p); connect(l.n, c.p, r.p);
           connect(s.n, b.n, c.n, r.n, *);
         end
         equations
           der(e_in) == -s.v*s.i;
           der(e_out) == r.v*r.i;
           der(heat) == sink.Q;
         end"
    ))
}

/// What the energies of a buck converter gained between two moments: input,
/// output, heat in the sink, and what coil and capacitor stored.
fn gained(kind: &str) -> [f64; 4] {
    let settings =
        Settings { relative_tolerance: 1e-7, absolute_tolerance: 1e-9, ..Settings::default() };
    let mut run = buck(kind).start_metered(settings);
    let state = |run: &crate::bench::Run| {
        let (i, v) = (run.value("l.i_L"), run.value("c.vc"));
        let stored = 0.5e-3 * i * i / 2.0 + 200e-6 * v * v / 2.0;
        [run.value("e_in"), run.value("e_out"), run.value("heat"), stored]
    };
    let before = state(run.to(10e-3));
    let after = state(run.to(20e-3));
    run.energy();
    [0, 1, 2, 3].map(|k| after[k] - before[k])
}

#[test]
fn heat_of_a_buck_converter_is_what_the_output_lacks() {
    // By hand, at 99 A and 75 degC: the switch and the diode conduct for half of
    // the time each, and every period costs one of each energy.
    let share = (75.0 - 25.0) / 125.0;
    let at = |cold: f64, hot: f64| cold + share * (hot - cold);
    let conduction = 99.0 * (at(1.346, 1.444) + at(1.445, 1.344)) / 2.0;
    let energies = at(5.94e-3, 8.91e-3) + at(7.92e-3, 11.88e-3) + at(6.45e-3, 12.9e-3);
    let by_hand = (conduction + 10e3 * energies) * 10e-3;
    for kind in ["averaged", "switching", "detailed"] {
        let [input, output, heat, stored] = gained(kind);
        let missing = input - output - stored - heat;
        assert!(missing.abs() < 1e-3 * heat, "{kind}: {missing} of {heat}");
        assert!((input - output - heat).abs() < 0.01 * heat, "{kind}: {input} {output} {heat}");
        close(heat, by_hand, 0.05);
        let efficiency = output / input;
        assert!((0.98..0.995).contains(&efficiency), "{kind}: {efficiency}");
    }
}
