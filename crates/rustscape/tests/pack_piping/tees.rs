//! Losses in tees: all ways of dividing and joining, against Gardel's formulas in their published
//! form, a table of handbooks, symmetry, and the loss of energy.

use crate::{Bench, FIXED, bench, closes, disc, near, root};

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
    [run.value("w.A.p"), run.value("x.B.p"), run.value("x.C.p")].map(|p| (p - 9e5) / dynamic)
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
fn tees_are_near_a_table_of_handbooks() {
    // For equal pipes at right angles with sharp edges: the share of the branch of the whole
    // flow, and the losses of run and branch. These are other measurements than Gardel's, and
    // books differ by 0.1 to 0.2.
    for (q, to_run, to_branch) in
        [(0.2, -0.08, 0.88), (0.4, -0.05, 0.89), (0.6, 0.07, 0.95), (0.8, 0.21, 1.10)]
    {
        let [_, b, c] = tee("", [2.0, -2.0 * (1.0 - q), -2.0 * q]);
        close(-b, to_run, 0.15);
        close(-c, to_branch, 0.15);
    }
    for (q, from_run, from_branch) in [(0.2, 0.17, -0.40), (0.4, 0.30, 0.08), (0.6, 0.41, 0.47)] {
        let [_, b, c] = tee("", [2.0 * (1.0 - q), -2.0, 2.0 * q]);
        close(-b, from_run, 0.08);
        close(c - b, from_branch, 0.08);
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
fn a_tee_divides_a_flow_between_two_branches() {
    // Behind the tee, each branch has a loss coefficient of 5 and the same pressure at its end.
    let mut run = bench(
        &format!(
            "{FIXED} x = piping.fittings.tee; f = piping.fittings.fitting(K = 5); g = piping.fittings.fitting(K = 5);
            r1 = TL.reservoir(p0 = {{3e5, 'Pa'}}); r2 = TL.reservoir(p0 = {{2.8e5, 'Pa'}});"
        ),
        "w.A r1.A x.A; x.B f.A; x.C g.A; f.B g.B r2.A",
    );
    run.to(5.0);
    let along = |q: f64| dividing(q, 1.0, 0.0)[0] + 5.0 * (1.0 - q) * (1.0 - q);
    let aside = |q: f64| dividing(q, 1.0, 0.0)[1] + 5.0 * q * q;
    let q = root(0.01, 0.99, |q| along(q) - aside(q));
    let whole = (2000.0 * 2e4 / along(q)).sqrt() * disc(0.025);
    near(run.value("x.way_A.mdot"), whole, 1e-3);
    near(run.value("x.way_C.mdot"), -whole * q, 1e-3);
}

#[test]
fn a_fast_flow_in_a_tee_draws_water_from_a_lower_pressure() {
    let mut run = bench(
        &format!(
            "{FIXED} x = piping.fittings.tee; r1 = TL.reservoir(p0 = {{3e5, 'Pa'}}); r2 = TL.reservoir(p0 = {{2.9e5, 'Pa'}}); r3 = TL.reservoir(p0 = {{2.8e5, 'Pa'}});"
        ),
        "w.A r1.A x.A; r2.A x.B; r3.A x.C",
    );
    run.to(5.0);
    // No other pattern of flow has a solution at these pressures: C lies as far below B as A above it.
    let q = root(0.01, 0.5, |q| joining(q, 1.0, 0.0).iter().sum());
    let whole = (2000.0 * 1e4 / joining(q, 1.0, 0.0)[0]).sqrt() * disc(0.025);
    near(run.value("x.way_B.mdot"), -whole, 2e-3);
    near(run.value("x.way_C.mdot"), whole * q, 5e-3);
}
