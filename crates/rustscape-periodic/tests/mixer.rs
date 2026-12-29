//! A diode mixer in three ways: two tones, one tone at the common divisor of both, and a
//! run over time.

mod common;

use common::{close, found, near, scape, settled};
use rustscape_periodic::{Drive, Request};

const DIODE: &str = "component junction < foundation.electrical.branch
    % Diode with a series resistance and the charge of its depletion layer
    parameters
        is = {1e-12, 'A'};
        ideality = 1.1;
        rs = {5, 'Ohm'};
        cj = {1, 'pF'};
        vt = {0.0258649, 'V'};
    end
    variables
        vd = {0, 'V'};
        q = {0, 'C'};
    end
    equations
        let
            x = vd/{1, 'V'};
        in
            q == cj*{1, 'V'}*(2*(1 - sqrt(1 - min(x, 0.5))) + sqrt(2)*max(x - 0.5, 0) + max(x - 0.5, 0)^2/sqrt(2));
        end
        i == is*(exp(vd/(ideality*vt)) - 1) + CHARGE;
        v == vd + rs*i;
    end
end";

/// The local wave at 100 MHz with a bias, and a weak signal at 90 MHz.
const MIXER: &str = "component mixer
    components
        bias = foundation.electrical.sources.dc_voltage(v0 = {0.3, 'V'});
        one = foundation.electrical.sources.ac_voltage(amp = {0.8, 'V'}, frequency = {100, 'MHz'});
        two = foundation.electrical.sources.ac_voltage(amp = {0.02, 'V'}, frequency = {90, 'MHz'});
        rs = foundation.electrical.elements.resistor(R = {50, 'Ohm'});
        d = junction;
        rl = foundation.electrical.elements.resistor(R = {300, 'Ohm'});
        cl = foundation.electrical.elements.capacitor(c = {20, 'pF'});
        g = foundation.electrical.elements.reference;
    end
    connections
        connect(bias.p, one.n);
        connect(one.p, two.n);
        connect(two.p, rs.p);
        connect(rs.n, d.p);
        connect(d.n, rl.p, cl.p);
        connect(bias.n, rl.n, cl.n, g.V);
    end
end";

#[test]
fn a_mixer_agrees_with_a_run_over_time_and_with_itself() {
    let charges = [
        "der(q)",
        "cj*(if vd < {0.5, 'V'}, 1/sqrt(1 - min(vd/{1, 'V'}, 0.5)) else (0.25 + 0.5*vd/{1, 'V'})/0.5^1.5 end)*der(vd)",
    ];
    let mut outputs = Vec::new();
    for charge in charges {
        let model = scape(&[&DIODE.replace("CHARGE", charge), MIXER]);
        let mut request = Request::two_tones(100e6, 90e6);
        request.tones[0].harmonics = 24;
        request.tones[1].harmonics = 4;
        request.order = 28;
        // 9 f1 and 10 f2 are the same, but only 4 f2 are kept.
        let two = found(&model, &request);
        let run = settled(&model, &["rl.v"], 10e6, 10.0, &[1, 9, 10]);
        for (product, own) in [[1, -1], [0, 1], [1, 0]].into_iter().zip(&run[0]) {
            let state = two.amplitude("rl.v", product).unwrap();
            close((state - *own).abs(), 0.0, 2e-5 * own.abs());
        }
        outputs.push(two.amplitude("rl.v", [1, -1]).unwrap().abs());
        if outputs.len() == 1 {
            // With 24 harmonics of the local wave, both are 3e-6 apart; it falls with more.
            request.tones[0].harmonics = 32;
            request.order = 36;
            let more = found(&model, &request);
            let one = found(&model, &Request::one_tone(10e6).with_harmonics(330));
            let conversion = more.gain(("rl.v", [1, -1]), ("two.v", [0, 1])).unwrap();
            let same = one.gain(("rl.v", [1, 0]), ("two.v", [9, 0])).unwrap();
            near(conversion.abs(), same.abs(), 1e-6);
        }
    }
    // The charge and its slope are the same law.
    near(outputs[0], outputs[1], 1e-5);
}

#[test]
fn power_at_a_port_adds_up() {
    let model = scape(&[&DIODE.replace("CHARGE", "der(q)"), MIXER]);
    let mut request = Request::two_tones(100e6, 90e6);
    request.tones[0].harmonics = 24;
    request.tones[1].harmonics = 4;
    request.order = 28;
    let state = found(&model, &request);
    // What the sources give is what the resistors and the diode take.
    let sum = |part: &str| -> f64 {
        let list = state.power(&format!("{part}.v"), &format!("{part}.i")).unwrap();
        list.iter().map(|line| line.power).sum()
    };
    let total: f64 =
        ["bias", "one", "two", "rs", "d", "rl", "cl"].iter().map(|part| sum(part)).sum();
    close(total, 0.0, 1e-9 * sum("rl"));
    assert!(sum("rl") > 0.0 && sum("one") < 0.0 && sum("cl").abs() < 1e-9 * sum("rl"));
    assert_eq!(state.unit("rl.v").unwrap().to_string(), "V");

    // The wave can also come from the request.
    let driven = MIXER
        .replace(
            "    components\n",
            "    inputs\n        lo = {0, 'V'};\n    end\n    components\n",
        )
        .replace("ac_voltage(amp = {0.8, 'V'}, frequency = {100, 'MHz'})", "controlled_voltage")
        .replace("    connections\n", "    connections\n        connect(lo, one.vT);\n");
    let driven = scape(&[&DIODE.replace("CHARGE", "der(q)"), &driven]);
    let wave = Drive {
        input: "lo".into(),
        mean: 0.0,
        amplitude: 0.8,
        frequency: 100e6,
        phase: -std::f64::consts::FRAC_PI_2,
    };
    let other = found(&driven, &request.with_drive(wave));
    let part =
        |state: &rustscape_periodic::PeriodicState| state.amplitude("rl.v", [1, -1]).unwrap();
    close((part(&state) - part(&other)).abs(), 0.0, 1e-7 * part(&state).abs());
}
