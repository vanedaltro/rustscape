//! Shock absorbers, rubber mounts and tuned dampers.

use std::f64::consts::PI;

use crate::bench::account;
use crate::{circuit, harmonic, near};

#[test]
fn a_shock_absorber_resists_differently_both_ways() {
    // At a constant load the speed settles where the lines have the same force: 600 N lie halfway
    // between 300 N at 0.1 m/s and 900 N at 1 m/s, or on the first line up to 800 N.
    for (load, speed) in
        [(600.0, 0.55), (150.0, 0.05), (1500.0, 1.9), (-600.0, -0.075), (-1650.0, -0.55)]
    {
        let mut bench = circuit(
            &format!(
                "push = constant_force(f0 = {{{load}, 'N'}}); load = T.mass(mass = {{20, 'kg'}}); \
                 oil = M.dampers.shock_absorber;"
            ),
            "push.R load.M oil.R; push.C oil.C *",
        );
        bench.to(2.0).is("oil.v", speed, 1e-7);
        bench.is("oil.heat", load * speed, 1e-4);
        bench.audit(&["push"]);
    }
    // On the first line the speed falls by an exponential function.
    let mut bench = circuit(
        "load = T.mass(mass = {20, 'kg'}, v.value = {-0.1, 'm/s'}); oil = M.dampers.shock_absorber;",
        "load.M oil.R; oil.C *",
    );
    bench.to(0.005).is("load.v", -0.1 * f64::exp(-8000.0 / 20.0 * 0.005), 1e-9);
    let lost = 10.0 * 0.01 * (1.0 - f64::exp(-4.0));
    account(&bench.audit(&[]), "oil", 0.0, lost);
}

/// Force on the block for a small way that swings with 1 mm, and how far it is ahead.
fn shaken(part: &str, frequency: f64) -> (f64, f64) {
    let speed = 2.0 * PI * frequency * 1e-3;
    let mut bench = circuit(
        &format!(
            "wave = foundation.signal.sources.sine(amp = {{{speed}, 'm/s'}}, frequency = {{{frequency}, 'Hz'}}); \
             shaker = velocity; block = M.mounts.{part};"
        ),
        "wave.y shaker.S; shaker.R block.R; shaker.C block.C *",
    );
    let found = harmonic(&mut bench, "block.f", frequency, 0.3);
    bench.audit(&["shaker"]);
    found
}

#[test]
fn rubber_becomes_stiffer_with_the_frequency() {
    let (k, extra, relax) = (150e3, 60e3, 8e-3);
    for frequency in [5.0, 20.0, 80.0] {
        let (force, ahead) = shaken("rubber_mount", frequency);
        // The way lags behind the speed by a quarter of a turn.
        let q = 2.0 * PI * frequency * relax;
        let (real, imaginary) = (k + extra * q * q / (1.0 + q * q), extra * q / (1.0 + q * q));
        near(force, 1e-3 * f64::hypot(real, imaginary), 1e-5);
        near((ahead + PI / 2.0).tan(), imaginary / real, 1e-4);
    }
}

#[test]
fn rubber_has_the_numbers_of_its_data_sheet() {
    let sections = "parameters (Access = private)
            [extra, relax_time] = mechanics.data_sheets.rubber_mount({100, 'N/mm'}, {130, 'N/mm'}, 0.12, {15, 'Hz'});
          end
          components
            wave = foundation.signal.sources.sine(amp = {0.1, 'm/s'}, frequency = {15, 'Hz'});
            shaker = velocity;
            block = mechanics.mounts.rubber_mount(stiffness = {100, 'N/mm'}, extra = extra, relax_time = relax_time);
          end
          connections
            connect(wave.y, shaker.S); connect(shaker.R, block.R); connect(shaker.C, block.C, *);
          end";
    let mut bench = crate::bench::Bench::new(crate::PACKS, sections);
    let (force, ahead) = harmonic(&mut bench, "block.f", 15.0, 0.5);
    let way = 0.1 / (2.0 * PI * 15.0);
    let angle = ahead + PI / 2.0;
    near(force * angle.cos() / way, 130e3, 1e-5);
    near(angle.tan(), 0.12, 1e-4);
}

#[test]
fn rubber_that_is_stiffening_keeps_its_energy() {
    let mut bench = circuit(
        "push = constant_velocity(v0 = {1, 'mm/s'}); \
         block = M.mounts.rubber_mount(stiffening = {5, 'N/mm^3'}, extra = {0, 'N/mm'});",
        "push.R block.R; push.C block.C *",
    );
    bench.to(6.0).is("block.f", 900.0 + 5.0 * 216.0, 1e-6);
    account(&bench.audit(&["push"]), "block", (150.0 * 18.0 + 5.0 * 324.0) / 1e3, 0.0);
}

/// Largest way of a machine of 100 kg on a spring for 10 Hz, relative to that at rest, with a
/// damper of 5 kg from the data-sheet function. A force of 100 N swings with `frequency`.
fn shaking_machine(frequency: f64) -> f64 {
    let k = 100.0 * (20.0 * PI).powi(2);
    let sections = format!(
        "parameters (Access = private)
            [frequency, damping] = mechanics.data_sheets.tuned_damper({{100, 'kg'}}, {{10, 'Hz'}}, {{5, 'kg'}});
          end
          components
            wave = foundation.signal.sources.sine(amp = {{100, 'N'}}, frequency = {{{frequency}, 'Hz'}});
            shaker = force;
            machine = foundation.mechanical.translational.mass(mass = {{100, 'kg'}});
            feet = foundation.mechanical.translational.spring(spr_rate = {{{k}, 'N/m'}});
            small = mechanics.mounts.tuned_damper(mass = {{5, 'kg'}}, frequency = frequency, damping = damping);
          end
          connections
            connect(wave.y, shaker.S);
            connect(shaker.R, machine.M, feet.R, small.M); connect(shaker.C, feet.C, *);
          end"
    );
    let mut bench = crate::bench::Bench::new(crate::PACKS, &sections);
    let (way, _) = harmonic(&mut bench, "feet.x", frequency, 8.0);
    bench.audit(&["shaker"]);
    way * k / 100.0
}

/// The same after J. P. Den Hartog, with g as the frequency relative to 10 Hz.
fn den_hartog(g: f64) -> f64 {
    let r: f64 = 0.05;
    let tuned = 1.0 / (1.0 + r);
    // His damping is relative to 2 * mass * the frequency of the machine.
    let c = (3.0 * r / (8.0 * (1.0 + r).powi(3))).sqrt();
    let top = (2.0 * c * g).powi(2) + (g * g - tuned * tuned).powi(2);
    let bottom = (2.0 * c * g * (g * g - 1.0 + r * g * g)).powi(2)
        + (r * tuned * tuned * g * g - (g * g - 1.0) * (g * g - tuned * tuned)).powi(2);
    (top / bottom).sqrt()
}

#[test]
fn a_tuned_damper_calms_a_machine_as_den_hartog_found() {
    let largest = f64::sqrt(1.0 + 2.0 / 0.05);
    let mut most: f64 = 0.0;
    for g in [0.6, 0.85, 0.88, 0.95, 1.0, 1.05, 1.1, 1.4] {
        let found = shaking_machine(10.0 * g);
        near(found, den_hartog(g), 1e-3);
        most = most.max(found);
    }
    assert!(most < 1.01 * largest && most > 0.95 * largest, "{most} instead of {largest}");
}
