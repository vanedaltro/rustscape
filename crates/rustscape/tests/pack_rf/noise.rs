//! Thermal noise of passive parts.

use super::*;
use rustscape::rf::{T0, thermal_waves};

#[test]
fn an_attenuator_has_the_noise_of_its_loss() {
    // The scenario of the specification: 10 dB at 290 K.
    let parts = format!("{PORTS}{PAD}");
    let wires = format!("{GROUND}{PAD_WIRES}");
    let own = noisy(&parts, &wires, &[1e6, 1e9]);
    assert!(own.warnings.is_empty(), "{:?}", own.warnings);
    for own in own.noise().unwrap() {
        assert!((own.figure() - 10.0).abs() < 0.01, "{own:?}");
        assert!((own.minimum_figure() - 10.0).abs() < 0.01);
    }
    // At other temperatures F = 1 + (L - 1) T / 290 K.
    for temperature in [0.0, 77.0, 600.0] {
        let options = RadioOptions { noise: true, temperature, ..RadioOptions::default() };
        let own = solve(&project(&parts, &wires), &[1e9], &options).noise().unwrap()[0];
        let wanted = 1.0 + 9.0 * temperature / T0;
        assert!((own.factor(c(0.0, 0.0)) / wanted - 1.0).abs() < 1e-5, "{own:?}");
        let part = format!(
            "{PORTS}x = rf.attenuator(loss = 10, noise_temperature = {{{temperature}, 'K'}});"
        );
        let connect = "connect(a.p, x.p1);\nconnect(x.p2, b.p);\nconnect(x.n1, x.n2, a.n);";
        let own = noisy(&part, &format!("{GROUND}{connect}"), &[1e9]).noise().unwrap()[0];
        assert!((own.factor(c(0.0, 0.0)) / wanted - 1.0).abs() < 1e-12, "{own:?}");
    }
}

#[test]
fn every_passive_circuit_obeys_the_theorem_of_bosma() {
    // At one temperature, the noise waves are k T (1 - S S*), for any references,
    // whatever the circuit is made of.
    let parts = "a = rf.port(port_number = 1, R = {30, 'Ohm'}, X = {-20, 'Ohm'});
        b = rf.port(port_number = 2, R = {60, 'Ohm'}, X = {45, 'Ohm'});
        d = rf.port(port_number = 3);
        r = EE.resistor(R = {40, 'Ohm'});
        l = EE.inductor(l = {10, 'nH'}, r = {3, 'Ohm'}, g = {1e-3, '1/Ohm'});
        k = EE.capacitor(c = {2, 'pF'}, r = {1, 'Ohm'}, g = {2e-4, '1/Ohm'});
        m = EE.mutual_inductor(l1 = {5, 'nH'}, l2 = {9, 'nH'}, k = 0.4);
        y = EC.wave_line(l = {60, 'nH'}, c = {20, 'pF'}, r = {8, 'Ohm'});
        w = EE.potentiometer(R = {300, 'Ohm'});
        z = foundation.signal.sources.constant(c = 0.3);
        v = EE.variable_resistor;
        h = foundation.signal.sources.constant(c = {120, 'Ohm'});
        t = EE.ideal_transformer(n = 2);";
    let wires = "connect(a.p, r.p, y.p);\nconnect(r.n, l.p, w.p);\nconnect(l.n, k.p, m.p1);
        connect(w.W, b.p);\nconnect(y.n, t.p1);\nconnect(t.p2, d.p, v.p);\nconnect(h.y, v.R);
connect(z.y, w.x);
        connect(m.p2, d.p);
        connect(a.n, b.n, d.n, w.n, k.n, m.n1, m.n2, t.n1, t.n2, v.n, *);";
    let options = RadioOptions { noise: true, temperature: 410.0, ..RadioOptions::default() };
    let own = solve(&project(parts, wires), &[1e6, 3.3e8, 2.1e9], &options);
    assert!(own.warnings.is_empty(), "{:?}", own.warnings);
    for (s, waves) in own.network.matrices().iter().zip(&own.noise_waves) {
        let wanted = thermal_waves(s, 410.0);
        let left = waves.minus(&wanted).largest_gain() / wanted.largest_gain();
        assert!(left < 1e-9, "{left}\n{waves:?}\n{wanted:?}");
    }
    assert!(own.network.asymmetry() < 1e-12);
}

#[test]
fn parts_can_have_their_own_temperatures() {
    // A resistance across the way: only its conductance and temperature count.
    let parts = format!("{PORTS}r = EE.resistor(R = {{25, 'Ohm'}});");
    let wires = format!("{GROUND}connect(a.p, r.p, b.p);\nconnect(r.n, a.n);");
    let mut options = RadioOptions { noise: true, ..RadioOptions::default() };
    options.temperatures.insert("r".into(), 145.0);
    let own = solve(&project(&parts, &wires), &[1e9], &options).noise().unwrap()[0];
    // F = 1 + (T / T0) G / Gs, and the best source has no resistance.
    for (gamma, conductance) in [(0.0, 0.02), (0.5, 0.02 / 3.0), (-0.5, 0.06)] {
        let wanted = 1.0 + 0.5 * 0.04 / conductance;
        assert!((own.factor(c(gamma, 0.0)) - wanted).abs() < 1e-7, "{own:?}");
    }
    assert!(own.resistance() < 1e-6 && own.is_possible());
    options.temperatures.insert("x".into(), 145.0);
    let error = at_rest(&project(&parts, &wires)).s_parameters(&[1e9], &options).unwrap_err();
    assert!(error.to_string().contains("no part `x`"), "{error}");
}

#[test]
fn zero_hertz_has_waves_but_not_always_noise() {
    let parts = format!("{PORTS}l = EE.inductor;");
    let wires = format!("{GROUND}connect(a.p, l.p);\nconnect(l.n, b.p);");
    let own = scatter(&parts, &wires, &[0.0]);
    same(&own, 0, [[c(0.0, 0.0), c(1.0, 0.0)], [c(1.0, 0.0), c(0.0, 0.0)]], 1e-15);
    let options = RadioOptions { noise: true, ..RadioOptions::default() };
    let error = at_rest(&project(&parts, &wires)).s_parameters(&[0.0], &options).unwrap_err();
    assert!(error.to_string().contains("not known at 0 Hz"), "{error}");
}
