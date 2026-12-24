//! Compares the original netlists with values from ngspice 47.

use std::collections::BTreeMap;

use rustscape::session::{Computed, Netlist};
use rustscape::spice::Options;

use super::{at, corpus};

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
    assert!(netlist.warnings().is_empty(), "{:?}", netlist.warnings());
    let analysis = netlist.analyses().iter().find(|own| own.name() == analysis).unwrap();
    // With the tolerances that everybody gets.
    let computed = netlist.run(analysis, &netlist.options(analysis));
    let computed = computed.unwrap_or_else(|error| panic!("{name}: {error}"));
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
