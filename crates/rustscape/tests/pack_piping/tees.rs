//! Losses in tees: all ways of dividing and joining, against Gardel's formulas in their published
//! form, a table of a handbook, and the balance of momentum.

use crate::{Bench, FIXED, bench, closes, disc, near};

/// Loss coefficients relative to the whole flow, for a tee with given flows in kg/s at two ports. The third is open.
/// The result is the total pressure at each port above that at A.
fn tee(options: &str, [a, b, c]: [f64; 3]) -> [f64; 3] {
    assert!((a + b + c).abs() < 1e-12);
    let mut run: Bench = bench(
        &format!("{FIXED} x = piping.fittings.tee({options}); qb = TLS.constant_mass_flow(mdot0 = {{{b}, 'kg/s'}}); qc = TLS.constant_mass_flow(mdot0 = {{{c}, 'kg/s'}});
            r1 = TL.reservoir(p0 = {{9e5, 'Pa'}}); r2 = TL.reservoir(p0 = {{9e5, 'Pa'}}); r3 = TL.reservoir(p0 = {{9e5, 'Pa'}});"),
        "w.A r1.A x.A; r2.A qb.A; qb.B x.B; r3.A qc.A; qc.B x.C",
    );
    run.to(3.0);
    closes(&mut run, &["qb", "qc"]);
    let whole = a.abs().max(b.abs()).max(c.abs());
    let dynamic = (whole / disc(0.025)).powi(2) / 2000.0;
    [run.value("x.A.p"), run.value("x.B.p"), run.value("x.C.p")].map(|p| (p - 9e5) / dynamic)
}

/// Gardel for a flow that divides: loss to the run and to the branch.
fn dividing(q: f64, a: f64, r: f64) -> [f64; 2] {
    let first = (1.0 + (0.4 - 0.1 * a) / (a * a)) * (1.0 - 0.9 * (r / a).sqrt());
    let rest = 1.0 - q;
    [
        0.03 * rest * rest + 0.35 * q * q - 0.2 * q * rest,
        0.95 * rest * rest + first * q * q + 0.4 * q * rest * (1.0 + a) / a,
    ]
}

/// Gardel for a flow that joins: loss from the run and from the branch.
fn joining(q: f64, a: f64, r: f64) -> [f64; 2] {
    let rest = 1.0 - q;
    [
        0.03 * rest * rest + (1.0 - r.sqrt() - 0.38 * a) * q * q + (2.0 - a) * q * rest,
        -0.92 * rest * rest + (0.4 - r.sqrt() + 0.8 / (a * a)) * q * q + (2.0 - a) * q * rest,
    ]
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual - expected).abs() < tolerance, "{actual} instead of {expected}");
}

#[test]
fn tees_agree_with_the_formulas_of_gardel() {
    let narrow = "branch_diameter = {20, 'mm'}, rounding = 0.1";
    for (options, a, r) in [("rounding = 0", 1.0, 0.0), (narrow, 0.64, 0.1)] {
        for q in [0.2, 0.5, 0.8] {
            let (run, branch) = (1.0 - q, q);
            // Divides from A, and mirrored from B
            let [to_run, to_branch] = dividing(q, a, r);
            let [_, b, c] = tee(options, [2.0, -2.0 * run, -2.0 * branch]);
            close(-b, to_run, 2e-3);
            close(-c, to_branch, 2e-3);
            let [_, b, c] = tee(options, [-2.0 * run, 2.0, -2.0 * branch]);
            close(b, to_run, 2e-3);
            close(b - c, to_branch, 2e-3);
            // Joins towards B, and mirrored towards A
            let [from_run, from_branch] = joining(q, a, r);
            let [_, b, c] = tee(options, [2.0 * run, -2.0, 2.0 * branch]);
            close(-b, from_run, 2e-3);
            close(c - b, from_branch, 2e-3);
            let [_, b, c] = tee(options, [-2.0, 2.0 * run, 2.0 * branch]);
            close(b, from_run, 2e-3);
            close(c, from_branch, 2e-3);
        }
    }
}

#[test]
fn a_dividing_tee_agrees_with_the_table_of_handbooks() {
    // For equal pipes at right angles with sharp edges, with the share of the branch of the whole flow
    let table = [(0.2, -0.08, 0.88), (0.4, -0.05, 0.89), (0.6, 0.07, 0.95), (0.8, 0.21, 1.10)];
    for (q, to_run, to_branch) in table {
        let [_, b, c] = tee("", [2.0, -2.0 * (1.0 - q), -2.0 * q]);
        close(-b, to_run, 0.05);
        close(-c, to_branch, 0.05);
    }
}

#[test]
fn a_joining_branch_agrees_with_the_balance_of_momentum() {
    // The run keeps its momentum and the branch brings none along the run. The pressure is that of
    // the run at both. So the loss of the branch is 1 + (q/a)^2 - 2 (1 - q)^2.
    for q in [0.2, 0.4, 0.6] {
        let [_, b, c] = tee("", [2.0 * (1.0 - q), -2.0, 2.0 * q]);
        let expected = 1.0 + q * q - 2.0 * (1.0 - q) * (1.0 - q);
        close(c - b, expected, 0.4);
    }
}

#[test]
fn flows_against_each_other_and_out_of_the_branch_are_symmetric() {
    // Both ends into the branch, and the branch into both ends
    for sign in [1.0, -1.0] {
        let [_, b, c] = tee("", [sign, sign, -2.0 * sign]);
        close(b, 0.0, 1e-6);
        // At q = 1 less 0.3 (1 - 1/4)
        let whole = if sign > 0.0 { 1.3 } else { 1.2 };
        close(-sign * c, whole - 0.3 * 0.75, 2e-3);
        let [_, b, c] = tee("", [0.5 * sign, 1.5 * sign, -2.0 * sign]);
        let [_, e, f] = tee("", [1.5 * sign, 0.5 * sign, -2.0 * sign]);
        close(b, -e, 1e-6);
        close(c - b, f, 1e-6);
    }
}

#[test]
fn a_tee_loses_energy_in_every_pattern() {
    // A single leg may win what a faster one gives it, but never both together.
    for first in 0..12 {
        let angle = f64::from(first) * std::f64::consts::PI / 6.0 + 0.1;
        let [a, b] = [angle.cos(), (angle - 2.0).cos()];
        let flows = [a, b, -a - b];
        let falls = tee("", flows);
        let lost: f64 = flows.iter().zip(falls).map(|(flow, fall)| flow * fall).sum();
        assert!(lost > 0.0, "{flows:?} {falls:?}");
    }
}

#[test]
fn a_tee_finds_its_flows_between_three_pressures() {
    let mut run = bench(
        &format!(
            "{FIXED} x = piping.fittings.tee; r1 = TL.reservoir(p0 = {{3e5, 'Pa'}}); r2 = TL.reservoir(p0 = {{2.9e5, 'Pa'}}); r3 = TL.reservoir(p0 = {{2.8e5, 'Pa'}});"
        ),
        "w.A r1.A x.A; r2.A x.B; r3.A x.C",
    );
    run.to(5.0);
    let flows = ["A", "B", "C"].map(|leg| run.value(&format!("x.way_{leg}.mdot")));
    near(flows[0], -flows[1] - flows[2], 1e-9);
    let q = -flows[2] / flows[0];
    let dynamic = (flows[0] / disc(0.025)).powi(2) / 2000.0;
    let [to_run, to_branch] = dividing(q, 1.0, 0.0);
    close(1e4 / dynamic, to_run, 3e-3);
    close(2e4 / dynamic, to_branch, 3e-3);
}
