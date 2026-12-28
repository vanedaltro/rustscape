//! Springs: forces from their size, energy, ends that lift off, and preload.

use std::f64::consts::PI;

use crate::bench::{Bench, account};
use crate::{circuit, integral, near, with_impacts};

/// A spring that is pressed with 10 mm/s.
fn pressed(part: &str) -> Bench {
    circuit(
        &format!("press = constant_velocity(v0 = {{10, 'mm/s'}}); spring = M.springs.{part};"),
        "press.R spring.R; press.C spring.C *",
    )
}

/// A mass that is pushed against a spring.
fn loaded(part: &str, mass: f64, force: f64) -> Bench {
    circuit(
        &format!(
            "push = constant_force(f0 = {{{force}, 'N'}}); load = T.mass(mass = {{{mass}, 'kg'}}); \
             spring = M.springs.{part};"
        ),
        "push.R load.M spring.R; push.C spring.C *",
    )
}

#[test]
fn a_coil_spring_has_the_rate_of_a_published_example() {
    // Shigley's Mechanical Engineering Design, example 10-1: music wire of 0.037 in, a mean
    // diameter of 0.400 in, 10.5 active turns and 11.85 Mpsi give 4.13 lbf/in.
    let inch = 25.4;
    let mut bench = pressed(&format!(
        "coil_spring(wire = {{{}, 'mm'}}, diameter = {{{}, 'mm'}}, turns = 10.5, len = {{60, 'mm'}}, \
         shear_modulus = {{{}, 'Pa'}}, strength = {{5, 'GPa'}})",
        0.037 * inch,
        0.4 * inch,
        11.85e6 * 6_894.757,
    ));
    bench.to(1.0);
    near(bench.value("spring.f") / 0.01, 4.13 * 4.448_222 / 0.0254, 1e-3);
    account(&bench.audit(&["press"]), "spring", bench.value("spring.f") * 0.01 / 2.0, 0.0);
}

#[test]
fn turns_that_touch_make_a_coil_spring_solid() {
    // 80 mm less 10 turns of 3 mm leave 50 mm.
    let rate = 80e9 * 3e-3_f64.powi(4) / (8.0 * 25e-3_f64.powi(3) * 8.0);
    let mut bench = pressed("coil_spring(block_damping = {0, 'N*s/m'}, strength = {2, 'GPa'})");
    bench.to(4.99).is("spring.f", rate * 0.0499, 1e-6);
    bench.to(5.01).is("spring.f", rate * 0.0501 + 1e7 * 1e-4, 1e-4);
    // The stress is that of a twisted wire, 8 D F/(pi d^3), times (c + 0.5)/(c - 0.75).
    let c = 25.0 / 3.0;
    let twist = 8.0 * 0.025 * rate * 0.0501 / (PI * 0.003_f64.powi(3));
    near(bench.value("spring.stress"), twist * (c + 0.5) / (c - 0.75), 1e-9);
    bench.audit(&["press"]);
}

#[test]
fn a_mass_leaves_a_loose_spring_and_swings_on_a_fixed_one() {
    let rate = 6480.0_f64;
    let w = (rate / 2.0).sqrt();
    // The spring pushes 2 kg over 10 mm, and then lets them go.
    let throw = "x.value = {10, 'mm'}";
    let mut bench = loaded(&format!("coil_spring({throw})"), 2.0, 0.0);
    bench.to(1.0).is("spring.f", 0.0, 0.0).is("load.v", -0.01 * w, 1e-8);
    bench.is("spring.x", -0.01 * w * (1.0 - PI / 2.0 / w), 1e-8);
    account(&bench.audit(&[]), "spring", -rate * 1e-4 / 2.0, 0.0);
    // One whose ends are fixed also pulls.
    let mut bench = loaded(&format!("coil_spring({throw}, loose = false)"), 2.0, 0.0);
    bench.to(1.0).is("spring.x", 0.01 * w.cos(), 1e-7);
    bench.audit(&[]);
}

/// Force of one disc after J. O. Almen and A. Laszlo, for lengths in mm.
fn disc([outer, inner, t, cone]: [f64; 4], way: f64) -> f64 {
    let q = outer / inner;
    let k = ((q - 1.0) / q).powi(2) / ((q + 1.0) / (q - 1.0) - 2.0 / q.ln()) / PI;
    4.0 * 206e3 / (1.0 - 0.09) * t / (k * outer * outer)
        * way
        * ((cone - way) * (cone - way / 2.0) + t * t)
}

#[test]
fn disc_springs_have_the_forces_of_the_standard() {
    // Forces at three quarters of the way from the tables of DIN 2093.
    for (thickness, cone, force) in [(2.0, 1.4, 4762.0), (3.0, 1.1, 11976.0)] {
        let mut bench = pressed(&format!(
            "disc_spring(thickness = {{{thickness}, 'mm'}}, cone = {{{cone}, 'mm'}})"
        ));
        bench.to(0.075 * cone);
        near(bench.value("spring.f"), force, 2e-3);
        near(bench.value("spring.f"), disc([50.0, 25.4, thickness, cone], 0.75 * cone), 1e-9);
        let work = integral(0.0, 0.75 * cone, |s| disc([50.0, 25.4, thickness, cone], s)) / 1e3;
        account(&bench.audit(&["press"]), "spring", work, 0.0);
    }
}

#[test]
fn stacked_discs_add_forces_and_ways_and_rub() {
    let shape = [50.0, 25.4, 2.0, 1.4];
    let mut bench = circuit(
        "wave = foundation.signal.sources.sine(amp = {2, 'mm/s'}, frequency = {0.05, 'Hz'}); \
         press = velocity; spring = M.springs.disc_spring(parallel = 3, series = 10, friction = 0.02, \
         slow = {1, 'um/s'});",
        "wave.y press.S; press.R spring.R; press.C spring.C *",
    );
    // The way is 2 A/w sin^2(w t/2), and the largest one 2 A/w.
    let most = 2.0 * 2.0 / (0.1 * PI);
    bench.to(5.0);
    near(bench.value("spring.f"), 3.0 * 1.04 * disc(shape, most / 2.0 / 10.0), 1e-6);
    bench.to(15.0);
    near(bench.value("spring.f"), 3.0 * 0.96 * disc(shape, most / 2.0 / 10.0), 1e-6);
    bench.to(20.0);
    // Both ways lose 2 * 0.02 of the work.
    let work = 30.0 * integral(0.0, most / 10.0, |s| disc(shape, s)) / 1e3;
    let report = bench.audit(&["press"]);
    near(report.account("spring").unwrap().dissipated, 2.0 * 0.04 * work, 1e-3);
}

#[test]
fn a_leaf_spring_bends_like_the_beams_that_it_is_made_of() {
    // Half of the pack is a clamped beam with 0.5 m. A leaf with full length has the same width
    // everywhere; the shorter ones together are a triangle that ends at the tip.
    let (l, b, t, e) = (0.5_f64, 0.05, 0.006_f64, 206e9);
    let stiffness = e * b * t.powi(3) / 12.0;
    let bend = |width: &dyn Fn(f64) -> f64| {
        integral(1e-9, l, |s| s * s / (stiffness * width(s))) // way of the tip for 1 N
    };
    let rate = 2.0 * (1.0 / bend(&|_| 2.0) + 1.0 / bend(&|s| 4.0 * s / l));
    let mut bench = pressed("leaf_spring(friction = 0.1, slow = {1, 'um/s'})");
    bench.to(5.0);
    near(bench.value("spring.f"), 1.1 * rate * 0.05, 1e-6);
    // Stress of a full leaf at the clamp: its share of the load on half of the pack.
    let moment = 0.05 / bend(&|_| 1.0) * l;
    near(bench.value("spring.stress"), moment / (b * t * t / 6.0), 1e-6);
    let work = rate * 0.05 * 0.05 / 2.0;
    account(&bench.audit(&["press"]), "spring", work, 0.1 * work);
}

#[test]
fn a_curve_goes_through_its_points_and_keeps_its_area() {
    let mut bench = pressed("curve_spring(x.value = {-5, 'mm'}, block_damping = {0, 'N*s/m'})");
    // On from the first line below zero, and to the middle of the second one.
    bench.to(1e-9).is("spring.f", -50.0, 1e-6);
    bench.to(2.0).is("spring.f", 175.0, 1e-6);
    account(&bench.audit(&["press"]), "spring", 0.5 + 137.5 * 0.005 - 0.125, 0.0);
    bench.to(4.0).is("spring.f", 625.0, 1e-6);
    bench.to(4.6).is("spring.f", 775.0 + 1e4, 1e-3);
    let area = 0.5 + 1.75 + 3.75 + 0.011 * (500.0 + 775.0) / 2.0 + 1e7 * 1e-6 / 2.0;
    let report = bench.audit(&["press"]);
    near(report.account("spring").unwrap().stored, area - 0.125, 1e-4);
}

#[test]
fn a_strip_pulls_with_the_energy_that_straightens_it() {
    let mut bench = pressed("constant_force_spring");
    // Energy in the bent strip for each metre: modulus * I/(1 - 0.3^2)/(2 radius^2).
    let inertia = 0.015 * 0.2e-3_f64.powi(3) / 12.0;
    let force = 206e9 * inertia / (1.0 - 0.09) / (2.0 * 10.5e-3_f64.powi(2));
    bench.to(4.0);
    near(bench.value("spring.f"), force / 2.0, 1e-9);
    bench.to(30.0);
    near(bench.value("spring.f"), force, 1e-9);
    account(&bench.audit(&["press"]), "spring", force * (0.3 - 0.04), 0.0);
}

#[test]
fn a_preloaded_spring_waits_for_its_preload() {
    for (force, x) in [(-500.0, 0.0), (0.0, 0.0), (199.0, 0.0), (300.0, 0.01), (900.0, 0.05)] {
        let mut bench = loaded("preloaded_spring(damping = {200, 'N*s/m'})", 1.0, force);
        bench.to(2.0).is("spring.x", x, 1e-9).is("spring.v", 0.0, 1e-7);
        if x == 0.0 {
            bench.is("spring.x", 0.0, 0.0).is("spring.f", force, 1e-9);
        } else {
            bench.audit(&["push"]);
        }
    }
    // Elastic stops give way by a hair.
    let elastic =
        "preloaded_spring(damping = {200, 'N*s/m'}, stops = simscape.enum.hardstop.smooth)";
    let mut bench = loaded(elastic, 1.0, 199.0);
    bench.to(2.0).is("spring.x", 0.0, 2e-5);
    bench.audit(&["push"]);
}

#[test]
fn a_preloaded_spring_comes_back_to_its_stop() {
    // 1 kg with 2 m/s enters 200 N + 10 N/mm: half of a swing around -20 mm.
    let mut bench = circuit(
        "load = T.mass(v.value = {2, 'm/s'}); spring = M.springs.preloaded_spring(damping = {0, 'N*s/m'});",
        "load.M spring.R; spring.C *",
    );
    let w = 100.0_f64;
    let most = (0.02_f64.powi(2) + (2.0 / w).powi(2)).sqrt() - 0.02;
    let start = f64::atan2(2.0 / w, 0.02);
    bench.to(start / w).is("spring.x", most, 1e-9).is("spring.v", 0.0, 1e-7);
    account(&bench.audit(&[]), "spring", 2.0, 0.0);
    bench.to(2.0 * start / w - 1e-6).is("load.v", -2.0, 1e-3);
    // It stops there, and the impact takes all of its energy.
    bench.to(1.0).is("load.v", 0.0, 0.0).is("spring.x", 0.0, 1e-9);
}

#[test]
fn two_masses_keep_their_momentum() {
    let parts = |stops: &str| {
        format!(
            "a = T.mass(mass = {{2, 'kg'}}, v.value = {{3, 'm/s'}}); b = T.mass; \
             spring = M.springs.preloaded_spring({stops});"
        )
    };
    let nets = "a.M spring.R; spring.C b.M";
    for stops in ["", "stops = simscape.enum.hardstop.smooth"] {
        let mut bench = with_impacts(&parts(stops), nets);
        bench.to(1.0).is("a.v", 2.0, 1e-6).is("b.v", 2.0, 1e-6);
    }
}

/// Force of the gas without friction.
fn gas(x: f64, exponent: f64, kelvin: f64) -> f64 {
    let air = 101_325.0 * PI * 0.008_f64.powi(2) / 4.0;
    (400.0 + air) * kelvin / 293.15 * (1.0 - x / 0.7).powf(-exponent) - air
}

#[test]
fn a_gas_spring_follows_its_gas() {
    for exponent in [1.0, 1.1, 1.4] {
        for kelvin in [293.15, 253.15] {
            let mut bench = pressed(&format!(
                "gas_spring(x.value = {{50, 'mm'}}, exponent = {exponent}, temperature = {{{kelvin}, 'K'}}, \
                 slow = {{1, 'um/s'}})"
            ));
            bench.to(10.0);
            let expected = gas(0.15, exponent, kelvin) + 15.0 + 50.0 * 0.01;
            near(bench.value("spring.f"), expected, 1e-9);
            let work = integral(0.05, 0.15, |x| gas(x, exponent, kelvin));
            account(&bench.audit(&["press"]), "spring", work, 0.1 * 15.5);
        }
    }
}

#[test]
fn a_gas_spring_stays_out_and_comes_out_slowly() {
    let held = |force: f64| {
        let mut bench = loaded("gas_spring", 5.0, force);
        bench.to(5.0);
        bench.value("spring.x")
    };
    // It moves only if the load is larger than force and friction.
    assert!(held(410.0) == 0.0, "it gave way");
    assert!(held(420.0) > 1e-3, "it stayed");
    near(held(700.0), 0.2, 1e-9);
    // On its way out the load falls behind by the damping: about (force - friction - load)/800.
    let mut bench = loaded("gas_spring(x.value = {200, 'mm'})", 5.0, 200.0);
    bench.to(0.2);
    let x = bench.value("spring.x");
    near(bench.value("spring.v"), -(gas(x, 1.1, 293.15) - 15.0 - 200.0) / 800.0, 2e-2);
    bench.to(5.0).is("spring.x", 0.0, 1e-9).is("load.v", 0.0, 0.0);
}

/// The damping of a spring that is solid must not hold back what leaves it.
#[test]
fn stops_do_not_hold_what_leaves_them() {
    for spring in [
        "coil_spring(x.value = {45, 'mm'}, strength = {2, 'GPa'}, block_damping = {2e4, 'N*s/m'})",
        "preloaded_spring(x.value = {45, 'mm'}, travel = {50, 'mm'}, stops = simscape.enum.hardstop.smooth, \
         stop_damping = {2e4, 'N*s/m'})",
    ] {
        // 1 kg arrives with 5 m/s, and the stop and the spring send it back.
        let mut bench = circuit(
            &format!("load = T.mass(v.value = {{5, 'm/s'}}); spring = M.springs.{spring};"),
            "load.M spring.R; spring.C *",
        );
        let (mut least, mut deepest) = (f64::INFINITY, 0.0_f64);
        for k in 1..=2000 {
            bench.to(f64::from(k) * 2e-6);
            deepest = deepest.max(bench.value("spring.x"));
            if bench.value("load.v") < 0.0 {
                least = least.min(bench.value("spring.f"));
            }
        }
        assert!(deepest > 0.05, "it did not reach the stop: {deepest}");
        assert!(least > 100.0, "the stop pulls: {least} N");
        bench.audit(&[]);
    }
}
