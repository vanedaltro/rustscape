//! Passive elements with constant values, and what joins two circuits.

use crate::bench::{Bench, balanced, close, text};

#[test]
fn a_resistor_follows_ohm() {
    let bench = Bench::new(
        "components
           s = dc_voltage(v0 = {5, 'V'});
           r = resistor(R = {2, 'Ohm'});
         end
         connections
           connect(s.p, r.p);
           connect(s.n, r.n, *);
         end",
    );
    let [i, supplied] = bench.at(1.0, ["r.i", "s.i"]);
    close(i, 2.5, 1.0);
    close(supplied, -2.5, 1.0);
    let audit = bench.audit().source("s").dissipates("r", &["r.i"], |x| 2.0 * x[0] * x[0]);
    close(balanced(&audit, 1.0).account("r").unwrap().dissipated, 12.5, 12.5);
}

#[test]
fn a_reversed_sign_is_found() {
    let circuit = "components
           s = ac_voltage;
           r = wrong;
         end
         connections
           connect(s.p, r.p);
           connect(s.n, r.n, *);
         end";
    let wrong = |sections: &str| {
        let part = format!(
            "component wrong < foundation.electrical.branch
             {sections}
             end"
        );
        let bench = Bench::with(circuit, &[("wrong", &part)]).unwrap();
        text(&bench.audit().source("s").run(0.005).err().unwrap_or_default())
    };
    let resistor = "equations\n v == {1, 'Ohm'}*i;\nend";
    assert_eq!(wrong(resistor), "");
    let message = wrong(&resistor.replace("== {1", "== -{1"));
    assert!(message.contains("`r` created") && message.contains("check the signs"), "{message}");
    let capacitor = "equations\n i == {1, 'mF'}*der(v);\nend";
    assert_eq!(wrong(capacitor), "");
    let message = wrong(&capacitor.replace("== {1", "== -{1"));
    assert!(message.contains("`r` gave away 5.0000e-2 J"), "{message}");
}

#[test]
fn a_capacitor_charges_through_its_own_resistance() {
    let bench = Bench::new(
        "components
           s = dc_voltage(v0 = {5, 'V'});
           c = capacitor(c = {1, 'mF'}, r = {10, 'Ohm'}, g = {0.02, '1/Ohm'});
         end
         connections
           connect(s.p, c.p);
           connect(s.n, c.n, *);
         end",
    );
    let (goal, lag) = (5.0 / 1.2, 1e-3 * 10.0 / 1.2);
    let wanted = goal * (1.0 - f64::exp(-0.01 / lag));
    let [vc, i] = bench.at(0.01, ["c.vc", "c.i"]);
    close(vc, wanted, 5.0);
    close(i, (5.0 - wanted) / 10.0, 0.5);
    // With both losses, what is stored must be declared: seen from outside, a
    // part of the loss changes its sign with the direction of time.
    let loss = |x: &[f64]| 10.0 * x[0] * x[0] + 0.02 * x[1] * x[1];
    let audit = bench.audit().source("s").stores("c", &["c.vc"], |x| 0.5e-3 * x[0] * x[0]);
    let audit = audit.dissipates("c", &["c.i", "c.vc"], loss);
    let report = balanced(&audit, 0.01);
    close(report.account("c").unwrap().stored, 0.5e-3 * wanted * wanted, 0.01);
}

#[test]
fn an_inductor_takes_time_to_carry_current() {
    let bench = Bench::new(
        "components
           s = dc_voltage(v0 = {5, 'V'});
           l = inductor(l = {10, 'mH'}, r = {2, 'Ohm'}, g = {0.01, '1/Ohm'});
         end
         connections
           connect(s.p, l.p);
           connect(s.n, l.n, *);
         end",
    );
    let wanted = 2.5 * (1.0 - f64::exp(-0.004 / 0.005));
    let [winding, i] = bench.at(0.004, ["l.i_L", "l.i"]);
    close(winding, wanted, 2.5);
    close(i, wanted + 0.05, 2.5);
    let loss = |x: &[f64]| 2.0 * x[0] * x[0] + 0.01 * x[1] * x[1];
    let audit = bench.audit().source("s").stores("l", &["l.i_L"], |x| 5e-3 * x[0] * x[0]);
    let audit = audit.dissipates("l", &["l.i_L", "l.v"], loss);
    let report = balanced(&audit, 0.004);
    close(report.account("l").unwrap().stored, 5e-3 * wanted * wanted, 0.03);
}

#[test]
fn the_energy_of_an_rlc_circuit_is_accounted_for() {
    let bench = Bench::new(
        "components
           s = dc_voltage(v0 = {10, 'V'});
           r = resistor(R = {20, 'Ohm'});
           l = inductor(l = {10, 'mH'});
           c = capacitor(c = {1, 'uF'});
         end
         connections
           connect(s.p, r.p);
           connect(r.n, l.p);
           connect(l.n, c.p);
           connect(s.n, c.n, *);
         end",
    );
    let (decay, time) = (1000.0, 5e-4);
    let omega = f64::sqrt(1e8 - decay * decay);
    let (sin, cos) = f64::sin_cos(omega * time);
    let vc = 10.0 * (1.0 - f64::exp(-decay * time) * (cos + decay / omega * sin));
    close(bench.at(time, ["c.vc"])[0], vc, 10.0);
    let report = balanced(&bench.audit().source("s").lossless("l").lossless("c"), time);
    let part = |name| report.account(name).unwrap();
    let rest = part("s").supplied - part("l").stored - part("c").stored - part("r").dissipated;
    assert!(rest.abs() < 1e-6 * part("s").supplied, "{report}");
    close(part("c").stored, 0.5e-6 * vc * vc, 1e-4);
}

#[test]
fn an_open_circuit_shows_the_voltage_without_current() {
    let bench = Bench::new(
        "components
           s = dc_voltage(v0 = {6, 'V'});
           a = resistor(R = {1, 'kOhm'});
           b = resistor(R = {2, 'kOhm'});
           gap = open_circuit;
         end
         connections
           connect(s.p, a.p);
           connect(a.n, b.p, gap.p);
           connect(s.n, b.n, gap.n, *);
         end",
    );
    let [v, i] = bench.at(1.0, ["gap.v", "gap.i"]);
    close(v, 4.0, 1.0);
    close(i, 0.0, 1e-6);
    balanced(&bench.audit().source("s").lossless("gap"), 1.0);
}

#[test]
fn a_potentiometer_divides_a_voltage() {
    let bench = |x: &str| {
        Bench::new(&format!(
            "components
               s = dc_voltage(v0 = {{10, 'V'}});
               d = potentiometer(R = {{1, 'kOhm'}}, R_min = {{1, 'Ohm'}});
               x = wave_one(mean = {x}, amp = 0);
               load = resistor(R = {{500, 'Ohm'}});
             end
             connections
               connect(s.p, d.p);
               connect(d.W, load.p);
               connect(x.y, d.x);
               connect(s.n, d.n, load.n, *);
             end"
        ))
    };
    // 250 Ohm and the load of 500 Ohm in parallel are below 750 Ohm.
    let lower = 1.0 / (1.0 / 250.0 + 1.0 / 500.0);
    close(bench("0.25").at(1.0, ["load.v"])[0], 10.0 * lower / (lower + 750.0), 10.0);
    let lower = 1.0 / (1.0 + 1.0 / 500.0);
    close(bench("-3").at(1.0, ["load.v"])[0], 10.0 * lower / (lower + 1000.0), 10.0);
    let loss = |x: &[f64]| 750.0 * x[0] * x[0] + 250.0 * x[1] * x[1];
    let quarter = bench("0.25");
    let audit = quarter.audit().source("s").dissipates("d", &["d.i_p", "d.i_n"], loss);
    balanced(&audit, 1.0);
}

#[test]
fn a_mutual_inductor_with_a_short_circuit_shows_its_leakage() {
    let bench = Bench::new(
        "components
           s = dc_voltage(v0 = {2, 'V'});
           m = mutual_inductor(l1 = {10, 'mH'}, l2 = {40, 'mH'}, k = 0.8);
         end
         connections
           connect(s.p, m.p1);
           connect(m.p2, m.n2);
           connect(s.n, m.n1, m.n2, *);
         end",
    );
    // The mutual inductance is 16 mH, and the short circuit keeps the flux of
    // the second winding at zero.
    let time = 0.01;
    let i1 = 2.0 * time / (10e-3 * (1.0 - 0.64));
    let [a, b] = bench.at(time, ["m.i1", "m.i2"]);
    close(a, i1, 5.0);
    close(b, -i1 * 16.0 / 40.0, 5.0);
    let report = balanced(&bench.audit().source("s").lossless("m"), time);
    let stored = 5e-3 * a * a + 20e-3 * b * b + 16e-3 * a * b;
    close(report.account("m").unwrap().stored, stored, 0.2);
}

#[test]
fn an_ideal_transformer_changes_voltage_and_current() {
    let bench = Bench::new(
        "components
           s = dc_voltage(v0 = {10, 'V'});
           t = ideal_transformer(n = 2);
           r = resistor(R = {5, 'Ohm'});
         end
         connections
           connect(s.p, t.p1);
           connect(t.p2, r.p);
           connect(s.n, t.n1, t.n2, r.n, *);
         end",
    );
    let [v, i1, i2] = bench.at(1.0, ["r.v", "t.i1", "t.i2"]);
    close(v, 5.0, 1.0);
    close(i1, 0.5, 1.0);
    close(i2, -1.0, 1.0);
    balanced(&bench.audit().source("s").lossless("t"), 1.0);
}

#[test]
fn a_gyrator_makes_an_inductor_of_a_capacitor() {
    let bench = Bench::new(
        "components
           s = dc_voltage(v0 = {3, 'V'});
           g = gyrator(g = {0.1, '1/Ohm'});
           c = capacitor(c = {1, 'mF'});
         end
         connections
           connect(s.p, g.p1);
           connect(g.p2, c.p);
           connect(s.n, g.n1, g.n2, c.n, *);
         end",
    );
    // It looks like 1 mF/(0.1 S)^2 = 0.1 H.
    close(bench.at(0.02, ["g.i1"])[0], 3.0 * 0.02 / 0.1, 1.0);
    balanced(&bench.audit().source("s").lossless("g").lossless("c"), 0.02);
}
