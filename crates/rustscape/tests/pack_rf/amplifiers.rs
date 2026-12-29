//! Small signals of transistors, and noise of amplifiers.

use super::*;
use rustscape::rf::{T0, cascade_noise};

const BOLTZMANN: f64 = 1.380_649e-23;

/// A folder for a file, which is gone at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let own = std::env::temp_dir().join(format!("rustscape-rf-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&own).unwrap();
        Self(own)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_transistor_from_its_small_signal_elements() {
    let (gm, r_pi, c_pi, c_mu, r_o) = (0.04, 2500.0, 2e-12, 0.1e-12, 20e3);
    let parts = format!(
        "{PORTS}g = ES.voltage_controlled_current(K = {{{gm}, 'A/V'}});
        rp = EE.resistor(R = {{{r_pi}, 'Ohm'}});\ncp = EE.capacitor(c = {{{c_pi:e}, 'F'}});
        cm = EE.capacitor(c = {{{c_mu:e}, 'F'}});\nro = EE.resistor(R = {{{r_o}, 'Ohm'}});"
    );
    let wires = "connect(a.p, g.p1, rp.p, cp.p, cm.p);\nconnect(b.p, g.p2, ro.p, cm.n);
        connect(a.n, g.n1, g.n2, rp.n, cp.n, ro.n);";
    let f = [1e6, 1e8, 1e9, 5e9];
    let own = scatter(&parts, &format!("{GROUND}{wires}"), &f);
    for (k, f) in f.iter().enumerate() {
        let w = TAU * f;
        let y = [
            [c(1.0 / r_pi, w * (c_pi + c_mu)), c(0.0, -w * c_mu)],
            [c(gm, -w * c_mu), c(1.0 / r_o, w * c_mu)],
        ];
        same(&own, k, from_admittances(y, 50.0), 1e-12);
        let found = &own.network.admittances().unwrap()[k];
        close(found[(1, 0)], y[1][0], 1e-13);
        // Rollett's K from the admittances: it does not depend on the references.
        let product = y[0][1] * y[1][0];
        let wanted = (2.0 * y[0][0].re * y[1][1].re - product.re) / product.abs();
        let stability = own.network.stability().unwrap()[k];
        assert!((stability.k / wanted - 1.0).abs() < 1e-9, "{} {wanted}", stability.k);
        let stable = y[1][0].abs() / y[0][1].abs();
        assert!((stability.stable_gain / stable - 1.0).abs() < 1e-10);
    }
}

/// An amplifier in Verilog-A without thermal noise of its resistances.
fn amplifier(sources: &str) -> String {
    format!(
        "`include \"disciplines.vams\"
module amplifier(a, b, g);
  inout a, b, g; electrical a, b, g;
  parameter real gm = 0.1; parameter real gi = 1m; parameter real go = 2m;
  parameter real ci = 1p;
  real n;
  analog begin
    I(a, g) <+ gi * V(a, g) + ci * ddt(V(a, g));
    I(b, g) <+ gm * V(a, g) + go * V(b, g);
    {sources}
  end
endmodule
"
    )
}

const AMPLIFIER: &str =
    "connect(a.p, x.a);\nconnect(x.b, b.p);\nconnect(x.g, a.n);\nconnect(a.n, b.n, *);";

fn with_amplifier(name: &str, sources: &str, parts: &str, wires: &str) -> (Folder, Project) {
    let folder = Folder::new(name);
    let path = folder.0.join("amplifier.va");
    std::fs::write(&path, amplifier(sources)).unwrap();
    let mut own = project(parts, wires);
    own.add_verilog(path).unwrap();
    (folder, own)
}

#[test]
fn an_amplifier_with_known_sources() {
    // With the source admittance Ys and Y = Ys + gi + jw ci, noise currents ig out of
    // the input and id out of the output are like ig - id Y / gm at the source, so
    // F = 1 + <|ig - id Y / gm|^2> / (4 k T0 Gs).
    let (si, so) = (3e-22, 2.5e-21);
    let independent =
        "I(a, g) <+ white_noise(3e-22, \"in\"); I(b, g) <+ white_noise(2.5e-21, \"out\");";
    // One source in both places, in the opposite direction in the second.
    let common = "n = white_noise(1e-22, \"both\"); I(a, g) <+ 2.0 * n; I(b, g) <+ -5.0 * n;";
    let f = 2e9;
    let parts = format!("{PORTS}x = amplifier;");
    for (name, sources) in [("independent", independent), ("common", common)] {
        let (_folder, own) = with_amplifier(name, sources, &parts, AMPLIFIER);
        let options = RadioOptions { noise: true, ..RadioOptions::default() };
        let own = solve(&own, &[f], &options).noise().unwrap()[0];
        let wanted = |ys: Complex| {
            let y = (ys + c(1e-3, TAU * f * 1e-12)) * (1.0 / 0.1);
            let power = if name == "common" {
                1e-22 * (c(2.0, 0.0) + y * 5.0).abs().powi(2)
            } else {
                si + so * y.abs().powi(2)
            };
            1.0 + power / (4.0 * BOLTZMANN * T0 * ys.re)
        };
        let mut least = f64::INFINITY;
        for (size, degrees) in [(0.0, 0.0), (0.3, 70.0), (0.7, -160.0), (0.9, 10.0)] {
            let angle = f64::to_radians(degrees);
            let gamma = c(size * angle.cos(), size * angle.sin());
            let ys = (c(1.0, 0.0) - gamma) / (c(1.0, 0.0) + gamma) * (1.0 / 50.0);
            let found = own.factor(gamma);
            assert!((found / wanted(ys) - 1.0).abs() < 1e-10, "{name}: {found} {}", wanted(ys));
            least = least.min(found);
        }
        assert!(own.is_possible() && own.minimum <= least);
        let best = wanted(own.best_admittance());
        assert!((own.minimum / best - 1.0).abs() < 1e-6, "{name}: {own:?} {best}");
        // Rn is that of the voltage at the input alone.
        let u = if name == "common" { 25e-22 } else { so } / (0.1 * 0.1);
        let wanted = u / (4.0 * BOLTZMANN * T0);
        assert!((own.resistance() / wanted - 1.0).abs() < 1e-10);
    }
}

#[test]
fn a_cascade_follows_the_formula_of_friis() {
    // A warm attenuator, the amplifier, and another attenuator. Each stage counts
    // with its noise and its available gain for the source that it sees.
    let sources = "I(a, g) <+ white_noise(3e-22); I(b, g) <+ white_noise(2.5e-21);";
    let f = [1e8, 2e9];
    let options = RadioOptions { noise: true, ..RadioOptions::default() };
    let first = "p = rf.attenuator(loss = 2, noise_temperature = {350, 'K'});";
    let last = "q = rf.attenuator(loss = 7, noise_temperature = {290, 'K'});";
    let stage = |name: &str, part: &str, wires: &str| {
        let parts = format!("{PORTS}{part}");
        let (_folder, own) = with_amplifier(name, sources, &parts, wires);
        solve(&own, &f, &options)
    };
    let all = stage(
        "all",
        &format!("{first}\nx = amplifier;\n{last}"),
        "connect(a.p, p.p1);\nconnect(p.p2, x.a);\nconnect(x.b, q.p1);\nconnect(q.p2, b.p);
        connect(a.n, p.n1, p.n2, x.g, q.n1, q.n2, b.n, *);",
    );
    let pad = |name: &str| {
        format!(
            "{GROUND}connect(a.p, {name}.p1);\nconnect({name}.p2, b.p);
            connect(a.n, {name}.n1, {name}.n2);"
        )
    };
    let stages = [
        stage("first", first, &pad("p")),
        stage("middle", "x = amplifier;", AMPLIFIER),
        stage("last", last, &pad("q")),
    ];
    for k in 0..f.len() {
        let mut source = c(0.0, 0.0);
        let mut list = Vec::new();
        for own in &stages {
            let s = &own.network.matrices()[k];
            let one = c(1.0, 0.0);
            let around = one - s[(0, 0)] * source;
            let out = s[(1, 1)] + s[(0, 1)] * s[(1, 0)] * source / around;
            let gain = (1.0 - source.abs().powi(2)) * s[(1, 0)].abs().powi(2)
                / (around.abs().powi(2) * (1.0 - out.abs().powi(2)));
            list.push((own.noise().unwrap()[k].factor(source), gain));
            source = out;
        }
        let whole = all.noise().unwrap()[k].factor(c(0.0, 0.0));
        let wanted = cascade_noise(&list);
        assert!((whole / wanted - 1.0).abs() < 1e-11, "{whole} {wanted} {list:?}");
        assert!(whole > 1.5);
    }
}

#[test]
fn a_part_with_losses_but_no_noise_is_named() {
    let (_folder, own) = with_amplifier("silent", "", &format!("{PORTS}x = amplifier;"), AMPLIFIER);
    let options = RadioOptions { noise: true, ..RadioOptions::default() };
    // It amplifies, so no thermal noise could be its own. Without a word, a noise
    // figure of 0 dB would look like a result.
    let own = solve(&own, &[1e9], &options);
    assert!((own.noise().unwrap()[0].minimum - 1.0).abs() < 1e-12);
    assert!(own.warnings.iter().any(|own| own.message.contains("`x` amplifies")), "{own:?}");
    let parts = format!("{PORTS}x = EE.diode;\n");
    let own =
        noisy(&parts, &format!("{GROUND}connect(a.p, x.p, b.p);\nconnect(x.n, a.n);"), &[1e9]);
    assert!(own.warnings.iter().any(|own| own.message.contains("`x` takes up power")), "{own:?}");
    // A capacitor behind a resistance takes up nothing at 0 Hz, but later.
    let series = "component lossy < foundation.electrical.branch
        variables\n u = {0, 'V'};\n end
        equations\n v == {10, 'Ohm'}*i + u;\n i == {1, 'pF'}*der(u);\n end\nend";
    let mut own = project(
        &format!("{PORTS}x = lossy;\nr = EE.resistor;"),
        &format!("{GROUND}connect(a.p, x.p, r.p, b.p);\nconnect(x.n, r.n, a.n);"),
    );
    own.add_text("lossy.scape", series);
    let own = solve(&own, &[0.0, 1e9, 2e9], &options);
    let count = own.warnings.iter().filter(|own| own.message.contains("`x` takes up power"));
    assert_eq!(count.count(), 1, "{own:?}");
}

#[test]
fn ideal_parts_are_named_only_if_they_amplify() {
    // Sources of a voltage have no admittances, and still a gain needs a word.
    let parts = format!("{PORTS}x = ES.voltage_controlled_voltage(K = 3);\nr = EE.resistor;");
    let wires = "connect(a.p, x.p1, r.p);\nconnect(x.p2, b.p);\nconnect(x.n1, x.n2, r.n, a.n);";
    let own = noisy(&parts, &format!("{GROUND}{wires}"), &[1e9]);
    let named: Vec<&str> = own.warnings.iter().map(|own| own.message.as_str()).collect();
    assert_eq!(named, ["`x` amplifies, but its model has no noise"]);
    // Sources for the operating point and an ideal transformer add none in truth.
    let parts = format!(
        "{PORTS}d = ES.dc_voltage(v0 = {{5, 'V'}});\ni = ES.dc_current;\nr = EE.resistor;
        k = EE.capacitor;\nt = EE.ideal_transformer(n = 3);"
    );
    let wires = "connect(a.p, k.p);\nconnect(k.n, r.p, t.p1, i.p);\nconnect(t.p2, b.p);
        connect(r.n, d.p);\nconnect(d.n, i.n, t.n1, t.n2, a.n);";
    let own = noisy(&parts, &format!("{GROUND}{wires}"), &[1e6, 1e9]);
    assert!(own.warnings.is_empty(), "{:?}", own.warnings);
}
