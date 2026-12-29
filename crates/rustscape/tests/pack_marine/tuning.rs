//! The functions of `marine.tuning`, `marine.waves` and `marine.bodies`.

use rustscape::session::Options;
use rustscape::waves::Spectrum;

use crate::by_hand::{force, impedance, radiation};
use crate::{W, near, run, value};

#[test]
fn closed_forms_follow_from_the_impedance() {
    let own = run(
        "variables
           a = {0, 'kg'}; r = {0, 'kg/s'}; x = {0, 'N/m'}; passive = {0, 'kg/s'}; active = {0, 'kg/s'};
           stiff = {0, 'N/m'}; most = {0, 'W'}; load = {0, 'Ohm'}; hold = {0, 's'};
         end
         parameters
           w = {2*pi/8, 'rad/s'}; M = {400, 't'}; k = {800, 'kN/m'};
           [more, sent] = M.bodies.radiation(w, {100, 'kN*s/m'}, {1.2, 'rad/s'}, {1.2, '1/s'});
           [d, s] = M.tuning.reactive(w, M + more, k, sent);
         end
         equations
           a == more; r == sent; x == M.waves.force(w, sent, {1025, 'kg/m^3'}, {9.80665, 'm/s^2'});
           passive == M.tuning.passive_damping(w, M + more, k, sent); active == d; stiff == s;
           most == M.tuning.most_power({1000, 'N'}, sent);
           load == M.tuning.load_resistance({100, 'kN*s/m'}, {1000, 'V*s/m'}, {1, 'Ohm'}, {50, 'Ohm'});
           hold == M.tuning.hold_time(w, M + more, k);
         end",
        &Options::until(0.1),
    );
    let (r, x) = impedance(W);
    near(value(&own, "r"), radiation(W).0, 1e-12);
    near(value(&own, "a"), radiation(W).1, 1e-12);
    near(value(&own, "x"), force(W), 1e-12);
    near(value(&own, "passive"), r.hypot(x), 1e-12);
    near(value(&own, "active"), r, 1e-12);
    near(value(&own, "stiff"), W * x, 1e-12);
    near(value(&own, "most"), 1e6 / (8.0 * r), 1e-12);
    // 1e6 (1/50 + 1/12.5) = 1e5
    near(value(&own, "load"), 11.5, 1e-12);
    let resonance = 2.0 * std::f64::consts::PI * ((400e3 + radiation(W).1) / 800e3).sqrt();
    near(value(&own, "hold"), (8.0 - resonance) / 2.0, 1e-12);
}

/// The sea has the wanted height, and its energy lies where the spectrum has it.
#[test]
fn the_sea_follows_the_spectrum() {
    let count = 40;
    let names: Vec<String> = (1..=count).map(|k| format!("w({k})")).collect();
    let own = run(
        "parameters
           [a, w0, p0] = M.waves.sea({2, 'm'}, {8, 's'}, 40);
         end
         variables
           w = {zeros(1, 40), 'rad/s'}; h = {zeros(1, 40), 'm'}; p = {zeros(1, 40), 'rad'};
         end
         equations
           w == w0; h == a; p == p0;
         end",
        &Options::until(0.1),
    );
    let sum: f64 = (1..=count).map(|k| value(&own, &format!("h({k})")).powi(2) / 2.0).sum();
    near(4.0 * sum.sqrt(), 2.0, 1e-12);
    // The energy below each wave, integrated in small steps.
    let spectrum = Spectrum::pierson_moskowitz(2.0, 8.0).unwrap();
    let (mut energy, mut w, h) = (0.0, 0.0, 1e-4);
    let mut found = names.iter().map(|name| value(&own, name)).collect::<Vec<_>>();
    found.sort_by(f64::total_cmp);
    for (k, wave) in found.iter().enumerate() {
        while w < *wave {
            energy += h * spectrum.density(w + h / 2.0);
            w += h;
        }
        let part = (f64::from(u32::try_from(k).unwrap()) + 0.5) / 40.0;
        assert!((energy / 0.25 - part).abs() < 2e-3, "{k}: {energy} {part}");
    }
    let phases: Vec<f64> = (1..=count).map(|k| value(&own, &format!("p({k})"))).collect();
    assert!(phases.iter().all(|own| (0.0..2.0 * std::f64::consts::PI).contains(own)));
    let resultant = phases.iter().fold((0.0, 0.0), |s, p| (s.0 + p.cos(), s.1 + p.sin()));
    assert!(resultant.0.hypot(resultant.1) < 12.0, "{resultant:?}");
}
