//! Functions that find parameters from data sheets.

use std::f64::consts::PI;
use std::fmt::Write as _;

use crate::bench::{Bench, refuses, try_compile};
use crate::{PACKS, near};

/// Results of a function as outputs with units. Their values are in SI units.
fn results(call: &str, outputs: &[(&str, &str)]) -> Bench {
    let names: Vec<&str> = outputs.iter().map(|(name, _)| *name).collect();
    let (mut shown, mut equal) = (String::new(), String::new());
    for (name, unit) in outputs {
        let _ = writeln!(shown, "o_{name} = {{0, '{unit}'}};");
        let _ = writeln!(equal, "o_{name} == {name};");
    }
    let mut bench = Bench::new(
        PACKS,
        &format!(
            "parameters (Access = private)\n[{}] = mechanics.data_sheets.{call};\nend\n\
             outputs\n{shown}end\nequations\n{equal}end\n\
             components\nidle = constant_torque; frame = reference;\nend\n\
             connections\nconnect(idle.R, idle.C, frame.W);\nend",
            names.join(", ")
        ),
    );
    bench.to(1e-9);
    bench
}

#[test]
fn coil_springs_have_rate_stress_and_length() {
    let mut bench = results(
        "coil_spring({3, 'mm'}, {25, 'mm'}, 8, 2, {80, 'GPa'}, {200, 'N'}, {900, 'MPa'})",
        &[("rate", "N/mm"), ("stress", "MPa"), ("block", "mm")],
    );
    let c = 25.0 / 3.0;
    let stress = 8.0 * 25.0 * 200.0 / (PI * 27.0) * (c + 0.5) / (c - 0.75);
    bench.is("o_rate", 6480.0, 1e-6).is("o_stress", stress * 1e6, 1.0).is("o_block", 0.03, 1e-12);
}

#[test]
fn a_torsion_spring_bends_its_wire() {
    // The wire is a beam: the angle for a torque is its length over modulus * pi d^4/64.
    let mut bench = results(
        "torsion_spring({2, 'mm'}, {20, 'mm'}, 6, {206, 'GPa'}, {0.8, 'N*m'}, {1200, 'MPa'})",
        &[("rate", "N*m/rad"), ("stress", "MPa")],
    );
    let length = PI * 0.02 * 6.0;
    let bending = 206e9 * PI * 0.002_f64.powi(4) / 64.0;
    bench.is("o_rate", bending / length, 1e-9);
    // For c = 10, the factor of Wahl is (400 - 11)/360.
    bench.is("o_stress", 389.0 / 360.0 * 32.0 * 0.8 / (PI * 8e-9), 1.0);
}

#[test]
fn a_gas_spring_has_the_forces_of_its_data_sheet() {
    // 430 N push it in at the beginning and 590 N at the end; 400 N hold it while it comes out.
    let sections = |motion: &str| {
        format!(
            "parameters (Access = private)
                [force, friction, gas_len] = mechanics.data_sheets.gas_spring( ...
                    {{430, 'N'}}, {{400, 'N'}}, {{590, 'N'}}, {{200, 'mm'}}, {{8, 'mm'}}, 1.05);
              end
              components
                hand = constant_velocity(v0 = {{{motion}, 'mm/s'}});
                spring = mechanics.springs.gas_spring(force = force, friction = friction, gas_len = gas_len, ...
                    exponent = 1.05, damping_in = {{0, 'N*s/m'}}, damping_out = {{0, 'N*s/m'}}, ...
                    x.value = {{100, 'mm'}}, slow = {{1, 'um/s'}});
              end
              connections
                connect(hand.R, spring.R); connect(hand.C, spring.C, *);
              end"
        )
    };
    let mut bench = Bench::new(PACKS, &sections("10"));
    near(bench.to(9.999_999).value("spring.f"), 590.0, 1e-6);
    let mut bench = Bench::new(PACKS, &sections("-10"));
    near(bench.to(9.999_999).value("spring.f"), 400.0, 1e-6);
}

#[test]
fn a_tuned_damper_has_the_values_of_den_hartog() {
    let mut bench = results(
        "tuned_damper({200, 'kg'}, {12, 'Hz'}, {20, 'kg'})",
        &[("frequency", "Hz"), ("damping", "1"), ("largest", "1")],
    );
    bench.is("o_frequency", 12.0 / 1.1, 1e-9).is("o_largest", f64::sqrt(21.0), 1e-9);
    bench.is("o_damping", f64::sqrt(0.3 / 8.8), 1e-9);
}

#[test]
fn numbers_that_contradict_each_other_are_refused() {
    for (call, message) in [
        (
            "coil_spring({3, 'mm'}, {25, 'mm'}, 8, 2, {80, 'GPa'}, {900, 'N'}, {900, 'MPa'})",
            "more stress in the wire",
        ),
        (
            "coil_spring({3, 'mm'}, {8, 'mm'}, 8, 2, {80, 'GPa'}, {1, 'N'}, {900, 'MPa'})",
            "between 3 and 30",
        ),
        (
            "coil_spring({3, 'mm'}, {25, 'mm'}, 0, 2, {80, 'GPa'}, {1, 'N'}, {900, 'MPa'})",
            "turns must be",
        ),
        (
            "torsion_spring({2, 'mm'}, {20, 'mm'}, 6, {206, 'GPa'}, {2, 'N*m'}, {1200, 'MPa'})",
            "more stress in the wire",
        ),
        (
            "gas_spring({400, 'N'}, {430, 'N'}, {590, 'N'}, {200, 'mm'}, {8, 'mm'}, 1)",
            "out_push must be",
        ),
        (
            "gas_spring({430, 'N'}, {400, 'N'}, {420, 'N'}, {200, 'mm'}, {8, 'mm'}, 1)",
            "in_push must be",
        ),
        (
            "gas_spring({430, 'N'}, {400, 'N'}, {590, 'N'}, {200, 'mm'}, {8, 'mm'}, 2)",
            "exponent must be",
        ),
        ("rubber_mount({100, 'N/mm'}, {90, 'N/mm'}, 0.1, {15, 'Hz'})", "dynamic_stiffness must be"),
        ("rubber_mount({100, 'N/mm'}, {130, 'N/mm'}, 0, {15, 'Hz'})", "loss_factor must be"),
        ("tuned_damper({100, 'kg'}, {10, 'Hz'}, {0, 'kg'})", "mass and machine_mass must be"),
        ("damped_stop({20, 'kg'}, {0, 'm/s'}, {25, 'mm'}, {0, 'N'})", "speed must be"),
        ("damped_stop({20, 'kg'}, {1, 'm/s'}, {25, 'mm'}, {-5, 'N'})", "push must be"),
    ] {
        let sections = format!(
            "parameters (Access = private)\nfound = mechanics.data_sheets.{call};\nend\n\
             components\nframe = reference;\nend"
        );
        let errors =
            try_compile(PACKS, &sections).err().unwrap_or_else(|| panic!("`{call}` was accepted"));
        assert!(errors.contains(message), "`{call}`: {errors}");
    }
    // The same in a part
    refuses(PACKS, "mechanics.springs.coil_spring(len = {20, 'mm'})", "C", "len must be longer");
}
