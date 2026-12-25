//! Compares the original netlists with values from ngspice 47.

use std::collections::BTreeMap;

use rustscape::session::{Computed, Netlist};
use rustscape::spice::Options;

use super::{at, compute, corpus, read, without_warnings};

/// The largest difference that is allowed, relative to the size of the values.
const LIMIT: f64 = 1e-3;

/// The names of the columns and the rows of a file with expected values.
fn expected(file: &str) -> (Vec<String>, Vec<Vec<f64>>) {
    let text = std::fs::read_to_string(corpus().join("expected").join(file)).unwrap();
    let mut lines = text.lines();
    let names = lines.next().unwrap().split(',').map(str::to_owned).collect();
    let rows = lines.map(|line| line.split(',').map(|cell| cell.parse().unwrap()).collect());
    (names, rows.collect())
}

/// The variable that `v(out)` or `i(v1)` stands for.
fn variable(name: &str) -> String {
    let inner = name[2..].trim_end_matches(')');
    format!("{inner}.{}", &name[..1])
}

/// The largest difference of each column, with its name.
fn differences(name: &str, analysis: &str) -> Vec<(String, f64)> {
    let path = corpus().join(format!("{name}.cir"));
    let netlist = Netlist::open(path, &Options::default()).unwrap_or_else(|e| panic!("{e}"));
    let analysis = netlist.analyses().iter().find(|own| own.name() == analysis).unwrap();
    let computed = without_warnings(&netlist, analysis);
    let (names, rows) = expected(&format!("{name}.{}.csv", analysis.name()));
    assert!(rows.len() > 10);
    let column = |k: usize| rows.iter().map(move |row| row[k]);
    let largest = |k: usize| column(k).fold(0.0, |most: f64, value| most.max(value.abs()));
    let mut found = Vec::new();
    match &computed {
        Computed::Run(results) => {
            for (k, name) in names.iter().enumerate().skip(1) {
                let error = rows
                    .iter()
                    .map(|row| (at(results, &variable(name), row[0]) - row[k]).abs() / largest(k));
                found.push((name.clone(), error.fold(0.0, f64::max)));
            }
        }
        Computed::Table(table) => {
            assert_eq!(table.len(), rows.len(), "{name}");
            for (found, row) in table.columns[0].values.iter().zip(&rows) {
                let error = (found - row[0]).abs();
                assert!(error <= 1e-8 * largest(0), "{name}: {found} instead of {}", row[0]);
            }
            if analysis.name() == "dc" {
                for (k, name) in names.iter().enumerate().skip(1) {
                    let values = table.column(&variable(name)).unwrap();
                    let error = values.iter().zip(column(k)).map(|(a, b)| (a - b).abs());
                    found.push((name.clone(), error.fold(0.0, f64::max) / largest(k)));
                }
                return found;
            }
            for k in (1..names.len()).step_by(2) {
                let name = names[k].trim_end_matches(".re");
                let part = |end: &str| table.column(&format!("{}.{end}", variable(name))).unwrap();
                let (real, imaginary) = (part("re"), part("im"));
                let error = rows.iter().enumerate().map(|(row, own)| {
                    let difference = (real[row] - own[k]).hypot(imaginary[row] - own[k + 1]);
                    difference / own[k].hypot(own[k + 1])
                });
                found.push((name.to_owned(), error.fold(0.0, f64::max)));
            }
        }
        _ => unreachable!(),
    }
    found
}

/// Every file with expected values is used, so none can be forgotten.
#[test]
fn the_corpus_agrees_with_ngspice() {
    let mut worst = BTreeMap::new();
    for entry in std::fs::read_dir(corpus().join("expected")).unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        let mut parts = file.split('.');
        let (name, analysis) = (parts.next().unwrap(), parts.next().unwrap());
        for (column, error) in differences(name, analysis) {
            assert!(error.is_finite());
            worst.insert(format!("{name}.{analysis} {column}"), error);
        }
    }
    assert!(worst.len() > 45, "{}", worst.len());
    let wrong: Vec<_> = worst.iter().filter(|(_, error)| **error > LIMIT).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// An error estimate that is too small by chance must not lower the order of
/// the solver again and again: that took 8067 steps, with 763 rejected.
#[test]
fn the_order_of_the_solver_does_not_flip_forever() {
    let netlist = Netlist::open(corpus().join("supply.cir"), &Options::default()).unwrap();
    let analysis = &netlist.analyses()[0];
    let options =
        rustscape::session::Options { rtol: 1e-8, atol: 1e-11, ..netlist.options(analysis) };
    let mut run = netlist.simulate(analysis, &options).unwrap();
    run.run().unwrap();
    let steps = run.inner().statistics().steps;
    assert!(steps < 6500, "{steps}");
}

/// The charge of 1 mA (1 - cos) is that of 1 mA after whole periods. The longest
/// step is a period, and looks only at zeros of the current.
#[test]
fn a_sine_with_the_period_of_the_steps_is_seen() {
    let omega = 2000.0 * std::f64::consts::PI;
    let netlist =
        read(&format!("t\nb1 0 x i=1m*(1-cos({omega:?}*time))\nc1 x 0 1m ic=0\n.tran 1m 1 0 uic"));
    let Computed::Run(results) = compute(&netlist).unwrap() else { panic!("not a run") };
    let end = at(&results, "x.v", 1.0);
    assert!((end - 1.0).abs() < 1e-3, "{end}");
}
