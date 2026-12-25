//! Magnetic circuits. Their energy is checked in two ways: a winding shows how
//! much of it comes in, and the field how much is there.

use crate::bench::{Bench, close, text};

const MU0: f64 = 4e-7 * std::f64::consts::PI;

/// A winding with 200 turns around one element, at a voltage or a current.
fn wound(source: &str, element: &str) -> Bench {
    Bench::new(&format!(
        "components
           s = {source};
           r = resistor(R = {{2, 'Ohm'}});
           w = foundation.magnetic.elements.electromagnetic_converter(n_turns = 200);
           e = foundation.magnetic.elements.{element};
           g = foundation.magnetic.elements.reference;
         end
         connections
           connect(s.p, r.p);
           connect(r.n, w.p);
           connect(s.n, w.n, *);
           connect(w.N, e.N);
           connect(w.S, e.S, g.N);
         end"
    ))
}

#[test]
fn a_winding_around_a_reluctance_is_an_inductor() {
    let gap = 1e-3 / (MU0 * 500.0 * 2e-4);
    let cases = [
        ("fundamental_reluctance(R = {4e5, 'A/Wb'})", 4e5),
        ("reluctance(len = {1, 'mm'}, area = {2, 'cm^2'}, mu_r = 500)", gap),
        ("variable_reluctance(area = {2, 'cm^2'}, mu_r = 500)", gap),
        ("variable_reluctance(len_min = {1, 'mm'}, area = {2, 'cm^2'}, mu_r = 500)", gap),
    ];
    for (element, reluctance) in cases {
        let bench = wound("dc_voltage(v0 = {6, 'V'})", element);
        let inductance = 200.0 * 200.0 / reluctance;
        let time = inductance / 2.0;
        let wanted = 3.0 * (1.0 - f64::exp(-1.0));
        let [i, phi] = bench.at(time, ["r.i", "e.phi"]);
        close(i, wanted, 3.0);
        close(phi, 200.0 * wanted / reluctance, 600.0 / reluctance);
        let report =
            bench.check_field(time, &["w", "e"], &["e.phi"], |x| reluctance / 2.0 * x[0] * x[0]);
        close(
            report.account("e").unwrap().absorbed,
            inductance / 2.0 * wanted * wanted,
            inductance,
        );
    }
}

#[test]
fn the_flux_of_a_saturating_core_follows_its_table() {
    let core = "saturating_reluctance(len = {200, 'mm'}, area = {2, 'cm^2'},
        H_table = {[0, 100, 1000], 'A/m'}, B_table = {[0, 1, 1.45], 'T'})";
    // The current rises until the core carries 1.2 T, far beyond the knee.
    let bench = wound("ac_voltage(amp = {5, 'V'}, frequency = {5, 'Hz'})", core);
    let flux_density = |h: f64| {
        let size = if h.abs() < 100.0 { h.abs() / 100.0 } else { 1.0 + (h.abs() - 100.0) / 2000.0 };
        size.copysign(h)
    };
    // The integral of H dB.
    let density = |b: f64| {
        let b = b.abs();
        if b < 1.0 { 50.0 * b * b } else { 50.0 + (b - 1.0) * (100.0 + 1000.0 * (b - 1.0)) }
    };
    let mut most = 0.0_f64;
    for time in [0.01, 0.05, 0.09, 0.15] {
        let [i, phi] = bench.at(time, ["r.i", "e.phi"]);
        let h = 200.0 * i / 0.2;
        close(phi, flux_density(h) * 2e-4, 2e-4);
        most = most.max(h.abs());
    }
    assert!(most > 200.0, "the core never saturates: {most} A/m");
    bench.check_field(0.13, &["w", "e"], &["e.B"], |x| density(x[0]) * 0.2 * 2e-4);
}

#[test]
fn sources_and_sensors_work_in_a_magnetic_loop() {
    let bench = |source: &str| {
        Bench::new(
            &format!(
                "components
               w = WAVE(mean = 2, amp = 1);
               s = foundation.magnetic.sources.{source};
               r = foundation.magnetic.elements.fundamental_reluctance(R = {{1e6, 'A/Wb'}});
               a = foundation.magnetic.elements.fundamental_reluctance(R = {{3e6, 'A/Wb'}});
               flow = foundation.magnetic.sensors.flux;
               drop = foundation.magnetic.sensors.mmf;
               g = foundation.magnetic.elements.reference;
             end
             connections
               connect(s.N, flow.N);
               connect(flow.S, r.N);
               connect(r.S, a.N, drop.N);
               connect(s.S, a.S, drop.S, g.N);
               WIRE
             end"
            )
            .replace("WAVE", if source.contains("flux") { "wave_mWb" } else { "wave_A" })
            .replace(
                "WIRE",
                match source {
                    "controlled_mmf" => "connect(w.y, s.mmfT);",
                    "controlled_flux" => "connect(w.y, s.phiT);",
                    _ => "",
                },
            ),
        )
    };
    let signal = 2.0 + f64::sin(1.0);
    let cases = [
        ("mmf(mmf0 = {8, 'A'})", 2e-6),
        // The flux leaves a flux source at S.
        ("flux(phi0 = {0.005, 'mWb'})", -5e-6),
        ("controlled_mmf", signal / 4e6),
        ("controlled_flux", -signal * 1e-3),
    ];
    for (source, wanted) in cases {
        let [flux, mmf, inner] = bench(source).at(1.0, ["flow.PHI", "drop.MMF", "s.phi"]);
        close(flux, wanted, wanted.abs());
        close(mmf, 3e6 * wanted, 3e6 * wanted.abs());
        close(inner, -wanted, wanted.abs());
    }
}

/// A winding, an iron core and a plunger that a spring holds back.
const SOLENOID: &str = "components
       s = dc_voltage(v0 = {12, 'V'});
       r = resistor(R = {6, 'Ohm'});
       w = foundation.magnetic.elements.electromagnetic_converter(n_turns = 800);
       core = foundation.magnetic.elements.reluctance(len = {100, 'mm'}, area = {1, 'cm^2'}, mu_r = 2000);
       gap = foundation.magnetic.elements.reluctance_force_actuator(area = {1, 'cm^2'}, x.value = {3, 'mm'});
       g = foundation.magnetic.elements.reference;
       m = mass(m = {50, 'g'});
       k = spring(k = {STIFFNESS, 'N/mm'});
       d = damper(b = {15, 'N*s/m'});
     end
     connections
       connect(s.p, r.p);
       connect(r.n, w.p);
       connect(s.n, w.n, *);
       connect(w.N, core.N);
       connect(core.S, gap.N);
       connect(w.S, gap.S, g.N);
       connect(gap.R, m.M, k.R, d.R);
       connect(gap.C, k.C, d.C, *);
     end";

/// The energy of the field in the core and in the gap, by flux and length.
fn field(x: &[f64]) -> f64 {
    let length = 0.1 / 2000.0 + x[1].max(1e-6);
    length / (MU0 * 1e-4) / 2.0 * x[0] * x[0]
}

#[test]
fn the_energy_of_a_solenoid_balances() {
    // The field takes what the winding brings in, and the plunger takes a part
    // of it away as motion.
    let bench = Bench::new(&SOLENOID.replace("STIFFNESS", "40"));
    for time in [2e-3, 8e-3, 0.03, 0.3] {
        let report = bench.check_field(time, &["w", "core", "gap"], &["gap.phi", "gap.x"], field);
        let part = |name| report.account(name).unwrap();
        // All that the source supplied is found somewhere.
        let run = bench.run(time);
        let [phi, x, v, s] = ["gap.phi", "gap.x", "m.v", "k.s"].map(|name| run.value(name));
        let kept = field(&[phi, x]) + 0.025 * v * v + 20_000.0 * s * s;
        let lost = part("r").dissipated + part("d").dissipated;
        close(part("s").supplied, kept + lost, part("s").supplied);
        let work: f64 = ["m", "k", "d"].map(|name| part(name).absorbed).iter().sum();
        assert!(work > 0.0, "the plunger does no work\n{report}");
    }
    // At rest, the pull equals the force of the spring, and the current is that
    // of the resistor alone.
    let run = bench.run(0.3);
    close(run.value("r.i"), 2.0, 2.0);
    let (phi, x) = (run.value("gap.phi"), run.value("gap.x"));
    close(phi, 1600.0 * MU0 * 1e-4 / (5e-5 + x), 1e-3);
    close(40_000.0 * (0.003 - x), phi * phi / (2.0 * MU0 * 1e-4), 1.0);
    assert!(x < 0.0028 && x > 0.002, "{x}");
}

#[test]
fn a_weak_spring_lets_the_plunger_close_the_gap() {
    let bench = Bench::new(&SOLENOID.replace("STIFFNESS", "8"));
    bench.check_field(0.03, &["w", "core", "gap"], &["gap.phi", "gap.x"], field);
    // It swings around the closed gap, where the field pulls no more.
    assert!(bench.at(0.03, ["gap.x"])[0] < 2e-6);
}

#[test]
fn a_smooth_actuator_agrees_away_from_the_closed_gap() {
    let kind = "smooth_reluctance_force_actuator(w = {20, 'um'}, x_min = {5, 'um'}, ";
    let bench = |stiffness: &str| {
        let circuit = SOLENOID.replace("reluctance_force_actuator(", kind);
        Bench::new(&circuit.replace("STIFFNESS", stiffness))
    };
    let sharp = Bench::new(&SOLENOID.replace("STIFFNESS", "40"));
    let names = ["gap.x", "gap.f", "r.i"];
    for (a, b) in bench("40").at(8e-3, names).into_iter().zip(sharp.at(8e-3, names)) {
        close(a, b, b.abs());
    }
    // With a closed gap, the energy still balances.
    let field = |x: &[f64]| {
        let gap = 5e-6 + 20e-6 * ((x[1] - 5e-6) / 20e-6).exp().ln_1p();
        (5e-5 + gap) / (MU0 * 1e-4) / 2.0 * x[0] * x[0]
    };
    let weak = bench("8");
    weak.check_field(0.03, &["w", "core", "gap"], &["gap.phi", "gap.x"], field);
    assert!(weak.at(0.03, ["gap.x"])[0] < 1e-4);
}

#[test]
fn a_wrong_force_breaks_the_balance_of_a_solenoid() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../rustscape-lang/library/foundation/magnetic/elements/reluctance_force_actuator.scape"
    );
    let good = std::fs::read_to_string(file).unwrap();
    assert!(good.contains("f == phi^2/"));
    let wrong = good
        .replace("component reluctance_force_actuator", "component wrong_actuator")
        .replace("f == phi^2/", "f == -phi^2/");
    let circuit = SOLENOID.replace("STIFFNESS", "40");
    let circuit =
        circuit.replace("foundation.magnetic.elements.reluctance_force_actuator", "wrong_actuator");
    let bench = Bench::with(&circuit, &[("wrong_actuator", &wrong)]).unwrap();
    let result = std::panic::catch_unwind(|| {
        bench.check_field(8e-3, &["w", "core", "gap"], &["gap.phi", "gap.x"], field)
    });
    let reason = result.unwrap_err();
    let reason = reason.downcast_ref::<String>().expect("a message");
    assert!(reason.contains("J of field"), "{reason}");
}

#[test]
fn a_closed_gap_keeps_a_smallest_reluctance_and_pulls_no_more() {
    let bench = Bench::new(
        "components
           s = foundation.magnetic.sources.mmf(mmf0 = {100, 'A'});
           gap = foundation.magnetic.elements.reluctance_force_actuator(
             area = {1, 'cm^2'}, x_min = {0.5, 'mm'}, x.value = {0.2, 'mm'});
           g = foundation.magnetic.elements.reference;
         end
         connections
           connect(s.N, gap.N);
           connect(s.S, gap.S, g.N);
           connect(gap.R, gap.C, *);
         end",
    );
    let [phi, f] = bench.at(1.0, ["gap.phi", "gap.f"]);
    close(phi, 100.0 * MU0 * 1e-4 / 0.5e-3, 1e-5);
    close(f, 0.0, 1e-3);
}

#[test]
fn a_magnetic_circuit_needs_a_reference() {
    let circuit = "components
           s = foundation.magnetic.sources.mmf;
           r = foundation.magnetic.elements.reluctance;
         end
         connections
           connect(s.N, r.N);
           connect(s.S, r.S);
         end";
    let message = text(&Bench::with(circuit, &[]).err().unwrap());
    assert!(message.contains("foundation.magnetic.elements.reference"), "{message}");
}
