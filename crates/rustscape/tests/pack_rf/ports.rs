//! S-parameters of circuits without noise.

use std::fmt::Write as _;

use super::*;

#[test]
fn an_attenuator_of_three_resistors() {
    // The scenario of the specification.
    let f = [1e6, 1e8, 1e10];
    let own = scatter(&format!("{PORTS}{PAD}"), &format!("{GROUND}{PAD_WIRES}"), &f);
    assert_eq!(own.ports, ["a", "b"]);
    for k in 0..3 {
        assert!((own.network.decibels(2, 1)[k] + 10.0).abs() < 0.001);
        assert!((own.network.decibels(1, 2)[k] + 10.0).abs() < 0.001);
        assert!(own.network.decibels(1, 1)[k] < -80.0, "{:?}", own.network.decibels(1, 1));
        assert!(own.network.decibels(2, 2)[k] < -80.0);
    }
    assert!(own.network.asymmetry() < 1e-15);
}

#[test]
fn the_attenuator_of_the_package() {
    let k = 10_f64.powf(-6.0 / 20.0);
    let own = scatter(
        &format!("{PORTS}x = rf.attenuator(loss = 6);"),
        &format!("{GROUND}connect(a.p, x.p1);\nconnect(x.p2, b.p);\nconnect(x.n1, x.n2, a.n);"),
        &[0.0, 1e9],
    );
    for at in 0..2 {
        same(&own, at, [[c(0.0, 0.0), c(k, 0.0)], [c(k, 0.0), c(0.0, 0.0)]], 1e-15);
    }
}

#[test]
fn a_matching_network_reflects_nothing_at_its_frequency() {
    // From 50 to 200 ohms with Q = sqrt(3): l = 50 Q / w and c = Q / (200 w).
    let (f, q) = (1e8, 3_f64.sqrt());
    let (l, k) = (50.0 * q / (TAU * f), q / (200.0 * TAU * f));
    let parts = format!(
        "a = rf.port(port_number = 1);\nb = rf.port(port_number = 2, R = {{200, 'Ohm'}});
        l = EE.inductor(l = {{{l:e}, 'H'}});\nk = EE.capacitor(c = {{{k:e}, 'F'}});"
    );
    let wires = "connect(a.p, l.p);\nconnect(l.n, k.p, b.p);\nconnect(k.n, a.n);";
    let list = [0.0, 5e7, f, 3e8];
    let own = scatter(&parts, &format!("{GROUND}{wires}"), &list);
    let s = &own.network.matrices()[2];
    assert!(s[(0, 0)].abs() < 1e-12 && s[(1, 1)].abs() < 1e-12, "{s:?}");
    // All power arrives, a sixth of a turn later.
    close(s[(1, 0)], c(0.5, -q / 2.0), 1e-12);
    for (f, s) in list.iter().zip(own.network.matrices()) {
        assert!(losses(s) < 1e-13, "{f}");
        // S11 of the input impedance, also at rest, where the coil is a wire.
        let load = c(1.0, 0.0) / c(1.0 / 200.0, TAU * f * k);
        let z = load + c(0.0, TAU * f * l);
        close(s[(0, 0)], (z - c(50.0, 0.0)) / (z + c(50.0, 0.0)), 1e-13);
    }
}

#[test]
fn a_line_that_does_not_match() {
    // 75 ohms and 1 ns between 50 and 100 ohms, with half its 6 ohms at each end.
    let (z, t, r) = (75.0, 1e-9, 3.0);
    let parts = format!(
        "a = rf.port(port_number = 1);\nb = rf.port(port_number = 2, R = {{100, 'Ohm'}});
        x = EC.wave_line(l = {{{:e}, 'H'}}, c = {{{:e}, 'F'}}, r = {{{}, 'Ohm'}});",
        z * t,
        t / z,
        2.0 * r
    );
    let f = [0.0, 1.3e8, 2.5e8, 7.7e8, 3.21e9];
    let own = scatter(&parts, &format!("{GROUND}connect(a.p, x.p);\nconnect(x.n, b.p);"), &f);
    for (k, f) in f.iter().enumerate() {
        let (cos, sin) = ((TAU * f * t).cos(), (TAU * f * t).sin());
        // [A B; C D] of the line between two resistances.
        let (a, b) = (c(cos, r / z * sin), c(2.0 * r * cos, z * sin + r * r / z * sin));
        let (g, d) = (c(0.0, sin / z), c(cos, r / z * sin));
        let (r1, r2) = (50.0, 100.0);
        let below = a * r2 + b + g * (r1 * r2) + d * r1;
        let s11 = (a * r2 + b - g * (r1 * r2) - d * r1) / below;
        let s22 = (-(a * r2) + b - g * (r1 * r2) + d * r1) / below;
        let s21 = c(2.0 * (r1 * r2).sqrt(), 0.0) / below;
        same(&own, k, [[s11, s21], [s21, s22]], 1e-12);
    }
}

#[test]
fn complex_references_and_group_delay() {
    // A resistance with a reactance across the way, with ports that match nothing.
    let parts = "a = rf.port(port_number = 1, R = {30, 'Ohm'}, X = {-20, 'Ohm'});
        b = rf.port(port_number = 2, R = {60, 'Ohm'}, X = {45, 'Ohm'});
        r = EE.resistor(R = {40, 'Ohm'});\nl = EE.inductor(l = {10, 'nH'});
        k = EE.capacitor(c = {2, 'pF'});";
    let wires =
        "connect(a.p, r.p);\nconnect(r.n, l.p);\nconnect(l.n, b.p, k.p);\nconnect(k.n, a.n);";
    let options = RadioOptions { group_delay: true, ..RadioOptions::default() };
    let f = 1.1e9;
    let own = solve(&project(parts, &format!("{GROUND}{wires}")), &[f], &options);
    let through = |f: f64| {
        let w = TAU * f;
        let (z1, z2) = (c(30.0, -20.0), c(60.0, 45.0));
        // Port 1 sees the way in series with port 2 beside the capacitor.
        let y = c(0.0, w * 2e-12) + c(1.0, 0.0) / z2;
        let input = c(40.0, w * 10e-9) + c(1.0, 0.0) / y;
        let s11 = (input - z1.conj()) / (input + z1);
        // The voltage at port 2 for 1 V behind port 1.
        let v = c(1.0, 0.0) / y / (input + z1);
        (s11, v / z2 * 2.0 * (30.0_f64 * 60.0).sqrt())
    };
    let (s11, s21) = through(f);
    close(own.network.s(1, 1)[0], s11, 1e-13);
    close(own.network.s(2, 1)[0], s21, 1e-13);
    assert_eq!(own.network.references(), [c(30.0, -20.0), c(60.0, 45.0)]);
    let step = 1e3;
    let turn = (through(f + step).1 / through(f - step).1).arg();
    let wanted = -turn / (TAU * 2.0 * step);
    assert!((own.group_delay(2, 1)[0] / wanted - 1.0).abs() < 1e-6, "{wanted}");
    // Changed references say the same as other ports.
    let real = own.network.renormalised(&[c(50.0, 0.0); 2]).unwrap();
    let parts = parts.replace("R = {30, 'Ohm'}, X = {-20, 'Ohm'}", "R = {50, 'Ohm'}");
    let parts = parts.replace("R = {60, 'Ohm'}, X = {45, 'Ohm'}", "R = {50, 'Ohm'}");
    let other = scatter(&parts, &format!("{GROUND}{wires}"), &[f]);
    assert!(real.matrices()[0].minus(&other.network.matrices()[0]).largest_gain() < 1e-13);
}

#[test]
fn many_ports_share_a_point() {
    // N ports on one node: S = 2/N - 1 on the diagonal, 2/N elsewhere.
    for count in [1_usize, 3, 6] {
        let mut parts = String::new();
        let (mut hot, mut cold) = (Vec::new(), Vec::new());
        for k in 1..=count {
            writeln!(parts, "x{k} = rf.port(port_number = {k});").unwrap();
            hot.push(format!("x{k}.p"));
            cold.push(format!("x{k}.n"));
        }
        parts += "r = EE.resistor(R = {1e9, 'Ohm'});\n";
        let wires =
            format!("connect({}, r.p);\nconnect({}, r.n, *);", hot.join(", "), cold.join(", "));
        let own = scatter(&parts, &wires, &[1e9]);
        let part = 2.0 / count as f64;
        for i in 1..=count {
            for j in 1..=count {
                let wanted = if i == j { part - 1.0 } else { part };
                close(own.network.s(i, j)[0], c(wanted, 0.0), 1e-6);
            }
        }
    }
}

#[test]
fn mistakes_are_explained() {
    let fails = |parts: &str, wires: &str, f: f64| {
        let run = at_rest(&project(parts, wires));
        run.s_parameters(&[f], &RadioOptions::default()).unwrap_err().to_string()
    };
    let one = "r = EE.resistor;\nb = rf.port(port_number = 2);";
    let text = fails(one, "connect(b.p, r.p);\nconnect(b.n, r.n, *);", 1e6);
    assert!(text.contains("the number 2"), "{text}");
    let none = "r = EE.resistor;\nb = ES.dc_voltage;";
    let text = fails(none, "connect(b.p, r.p);\nconnect(b.n, r.n, *);", 1e6);
    assert!(text.contains("no ports") && text.contains("rf.port"), "{text}");
    let text = fails(PORTS, "connect(a.p, b.p);\nconnect(a.n, b.n, *);", -1.0);
    assert!(text.contains("-1 Hz is not a frequency"), "{text}");
    let file = format!("{PORTS}x = rf.two_port;");
    let wires = format!("{GROUND}connect(a.p, x.p1);\nconnect(b.p, x.p2);\nconnect(x.n, a.n);");
    let text = fails(&file, &wires, 1e6);
    assert!(text.contains("`x` has no S-parameters"), "{text}");
}
