//! The supercapacitor.

use crate::bench::text;
use crate::{bench, near, root};

/// Charge of a cell with the default values.
fn charge(v_1: f64, v_2: f64) -> f64 {
    280.0 * v_1 + 17.5 * v_1 * v_1 + 30.0 * v_2
}

fn stored(v_1: f64, v_2: f64) -> f64 {
    140.0 * v_1 * v_1 + 35.0 / 3.0 * v_1.powi(3) + 15.0 * v_2 * v_2
}

/// Voltages of both branches after a time with a resistance across a cell, by the method of Runge and Kutta.
fn alone(mut v: [f64; 2], outside: f64, leakage: f64, time: f64) -> [f64; 2] {
    let slope = |v: [f64; 2]| {
        let between = (v[0] - v[1]) / 8.0;
        let out = v[0] / (outside + 3.2e-3) + v[0] / leakage;
        [-(between + out) / (280.0 + 35.0 * v[0]), between / 30.0]
    };
    let steps = 20_000;
    let h = time / f64::from(steps);
    let along = |v: [f64; 2], k: [f64; 2], h: f64| [v[0] + h * k[0], v[1] + h * k[1]];
    for _ in 0..steps {
        let a = slope(v);
        let b = slope(along(v, a, h / 2.0));
        let c = slope(along(v, b, h / 2.0));
        let d = slope(along(v, c, h));
        for k in 0..2 {
            v[k] += h / 6.0 * (a[k] + 2.0 * b[k] + 2.0 * c[k] + d[k]);
        }
    }
    v
}

fn cell(rest: &str, load: f64) -> String {
    format!(
        "components
           x = energy.storage.supercapacitor(v_1.value = {{2.5, 'V'}}{rest});
           load = EE.resistor(R = {{{load}, 'Ohm'}});
         end
         connections
           connect(x.p, load.p); connect(x.n, load.n, *);
         end"
    )
}

#[test]
fn charge_moves_into_the_pores_at_rest() {
    // Without leakage the charge stays, and in the end both branches have the same voltage.
    let mut run = bench(&cell(", R_leak = {1e12, 'Ohm'}", 1e12));
    run.to(1e4);
    let all = charge(2.5, 0.0);
    let rest = root(0.0, 2.5, |v| charge(v, v) - all);
    run.is("x.v", rest, 1e-6).is("x.v_2", rest, 1e-6);
    assert!(rest < 2.35, "the voltage should fall: {rest}");
    let lost = stored(2.5, 0.0) - stored(rest, rest);
    let report = run.audit_beside(&[], stored(2.5, 0.0));
    let account = report.account("x").unwrap();
    near(-account.stored, lost, 1e-6);
    near(account.dissipated, lost, 1e-6);
}

#[test]
fn a_cell_leaks_and_feeds_a_load() {
    for (outside, time) in [(1e12, 36_000.0), (2.0, 500.0)] {
        let mut run = bench(&cell("", outside));
        run.to(time);
        let expected = alone([2.5, 0.0], outside, 5000.0, time);
        near(run.value("x.v_1"), expected[0], 1e-6);
        near(run.value("x.v_2"), expected[1], 1e-6);
        let report = run.audit_beside(&[], stored(2.5, 0.0));
        let given = stored(2.5, 0.0) - stored(expected[0], expected[1]);
        near(-report.account("x").unwrap().stored, given, 1e-5);
    }
}

#[test]
fn cells_share_voltage_and_current() {
    let mut run = bench(&cell(", series = 6, parallel = 2", 6.0));
    run.to(500.0);
    // A cell sees the load times 2/6.
    let expected = alone([2.5, 0.0], 2.0, 5000.0, 500.0);
    near(run.value("x.v_1"), expected[0], 1e-6);
    near(run.value("x.v"), 6.0 * expected[0] * 2.0 / 2.0032, 1e-6);
    near(-run.value("x.i"), run.value("x.v") / 6.0, 1e-9);
}

#[test]
fn a_cell_that_is_charged_the_wrong_way_stops_the_run() {
    let mut run = bench(
        "components
           x = energy.storage.supercapacitor;
           s = ES.dc_voltage(v0 = {-1, 'V'});
           r = EE.resistor(R = {0.1, 'Ohm'});
         end
         connections
           connect(s.p, r.p); connect(r.n, x.p); connect(x.n, s.n, *);
         end",
    );
    let errors = run.run.advance(60.0).unwrap_err();
    assert!(text(&errors).contains("wrong way round"), "{}", text(&errors));
}
