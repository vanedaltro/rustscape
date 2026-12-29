//! What all languages share of networks and lines.

use super::*;
use rustscape::session::{LineLosses, RadioFile, RadioLine, RadioNetwork};

const PORTS: &str = "a = rf.port(port_number = 1);b = rf.port(port_number = 2);";

#[test]
fn mistakes_in_a_circuit_have_codes() {
    let fails = |components: &str, connections: &str, options: &RadioOptions, code: &str| {
        let run = at_rest(&project(components, connections));
        let error = run.radio_network(&[1e9], options).unwrap_err();
        assert_eq!(error.code(), code, "{error}");
    };
    let usual = RadioOptions::default();
    let r = "r = EE.resistor(R = {1, 'Ohm'});";
    fails(r, "connect(r.p, r.n, *);", &usual, "invalid-port");
    let third = format!("{r}a = rf.port(port_number = 3);");
    fails(&third, "connect(a.p, r.p);connect(a.n, r.n, *);", &usual, "invalid-port");
    let two = format!("{PORTS}x = rf.two_port;");
    let wires = "connect(a.p, x.p1);connect(b.p, x.p2);connect(a.n, b.n, x.n, *);";
    fails(&two, wires, &usual, "unfit-part");
    let own = RadioLine::new(&[50.0], &[1.0], &LineLosses::default()).unwrap();
    let file = own.network(0.1, &[1e9], &[50.0.into()]).unwrap();
    let mut options = RadioOptions {
        files: vec![RadioFile::new("x", file.touchstone().clone())],
        noise: true,
        ..RadioOptions::default()
    };
    options.temperatures.insert("nothing".into(), 77.0);
    fails(&two, wires, &options, "unknown-name");
}

#[test]
fn a_line_with_resistance_and_conductance_loses_at_rest_too() {
    // Without inductance and capacitance, a wave falls with the root of R G.
    let losses = LineLosses { resistance: 4.0, conductance: 0.01, ..LineLosses::default() };
    let line = RadioLine::new(&[50.0], &[2.0], &losses).unwrap();
    let wave = line.waves(0.0).unwrap()[0];
    assert!((wave.conductor + wave.dielectric - 0.2).abs() < 1e-15, "{wave:?}");
    let slow = line.waves(1e-3).unwrap()[0];
    assert!((slow.conductor + slow.dielectric - 0.2).abs() < 1e-6, "{slow:?}");
    // The impedance at rest is the root of R/G, so a piece between such ends only loses.
    let network = line.network(3.0, &[0.0], &[20.0.into()]).unwrap();
    let through = network.element("S", 2, 1).unwrap()[0];
    assert!((through.abs() - Complex::from(-0.6).exp().re).abs() < 1e-12, "{through:?}");
}

#[test]
fn a_network_keeps_its_noise_for_other_references() {
    let parts = format!("{PORTS}x = EE.resistor(R = {{50, 'Ohm'}});");
    let run =
        at_rest(&project(&parts, "connect(a.p, x.p);connect(x.n, b.p);connect(a.n, b.n, *);"));
    let options = RadioOptions { noise: true, ..RadioOptions::default() };
    let own: RadioNetwork = run.radio_network(&[1e9], &options).unwrap();
    let other = own.renormalised(&[100.0.into()]).unwrap();
    // 1 + R/Rs for a source with 50 and with 100 ohms.
    for (network, factor) in [(&own, 2.0_f64), (&other, 1.5)] {
        let found = network.noise(2, 1).unwrap()[0].parameters.figure();
        assert!((found - 10.0 * factor.log10()).abs() < 1e-9, "{found}");
    }
}
