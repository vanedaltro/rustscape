//! Compares diodes and transistors with values from ngspice 47, over a grid of
//! regions and temperatures.

use rustscape::session::{Computed, Netlist};
use rustscape::spice::Options;

use super::{at, corpus, without_warnings};

/// The largest difference that is allowed: of each value for `.dc` and `.ac`,
/// and of the largest value of the column for `.tran`.
const LIMIT: f64 = 1e-3;

/// A circuit with its analysis, and what ngspice found.
struct Case<'a> {
    text: &'a str,
    /// Values below this are compared as if they had this size.
    floor: f64,
    names: Vec<&'a str>,
    rows: Vec<Vec<f64>>,
}

fn cases(text: &str) -> Vec<Case<'_>> {
    let parts = text.strip_prefix("= ").unwrap().split("\n= ");
    let read = |part| {
        let (text, values): (&str, &str) = str::split_once(part, "\n- ").unwrap();
        let mut lines = values.lines();
        let mut head = lines.next().unwrap().split(' ');
        let floor = head.next().unwrap().parse().unwrap();
        let rows = lines.map(|line| line.split(' ').map(|cell| cell.parse().unwrap()).collect());
        Case { text, floor, names: head.collect(), rows: rows.collect() }
    };
    parts.map(read).collect()
}

/// `i(v1)` is `v1.i`, and `v(a).re` is `a.v.re`.
fn variable(name: &str) -> String {
    let (kind, rest) = name.split_once('(').unwrap();
    let (inner, end) = rest.split_once(')').unwrap();
    format!("{inner}.{kind}{end}")
}

/// The largest difference and where it is.
fn difference(case: &Case) -> (f64, String) {
    let netlist = Netlist::from_text("grid.cir", case.text, &Options::default());
    let netlist = netlist.unwrap_or_else(|error| panic!("{}\n{error}", case.text));
    let computed = without_warnings(&netlist, &netlist.analyses()[0]);
    let mut worst = (0.0, String::new());
    let mut add = |error: f64, name: &str, row: &[f64]| {
        assert!(error.is_finite());
        if error > worst.0 {
            worst = (error, format!("{name} at {}", row[0]));
        }
    };
    let columns: Vec<Vec<f64>> = match &computed {
        Computed::Run(results) => {
            let column = |name: &&str| {
                case.rows.iter().map(|row| at(results, &variable(name), row[0])).collect()
            };
            case.names.iter().map(column).collect()
        }
        Computed::Table(table) => {
            assert_eq!(table.len(), case.rows.len(), "{}", case.text);
            for (found, row) in table.columns[0].values.iter().zip(&case.rows) {
                let error = (found - row[0]).abs();
                assert!(error <= 1e-7 * (1.0 + row[0].abs()), "{found} instead of {}", row[0]);
            }
            let column = |name: &&str| table.column(&variable(name)).unwrap().to_vec();
            case.names.iter().map(column).collect()
        }
        _ => unreachable!(),
    };
    let run = matches!(computed, Computed::Run(_));
    for (k, name) in case.names.iter().enumerate() {
        let largest = case.rows.iter().fold(case.floor, |most, row| most.max(row[k + 1].abs()));
        // The parts of a complex value belong together.
        let other = match name.split_once(").") {
            Some((_, "re")) if case.names.get(k + 1).is_some_and(|own| is_imaginary(own)) => {
                Some(k + 1)
            }
            Some((_, "im")) => Some(k - 1),
            _ => None,
        };
        for (found, row) in columns[k].iter().zip(&case.rows) {
            let second = other.map_or(0.0, |other| row[other + 1]);
            let size = if run { largest } else { row[k + 1].hypot(second).max(case.floor) };
            add((found - row[k + 1]).abs() / size, name, row);
        }
    }
    worst
}

/// Compares all circuits of a file, of which there are at least `count`.
#[track_caller]
fn compare(file: &str, count: usize) {
    let path = corpus().join("devices").join(file);
    let text = std::fs::read_to_string(path).unwrap();
    let cases = cases(&text);
    assert!(cases.len() >= count, "{}", cases.len());
    let mut wrong = Vec::new();
    for case in &cases {
        let (error, place) = difference(case);
        if error > LIMIT {
            wrong.push(format!("{}: {error:.1e}, {place}", case.text.lines().next().unwrap()));
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

#[test]
fn diodes_agree_with_ngspice() {
    compare("diode.txt", 90);
}

#[test]
fn bipolar_transistors_agree_with_ngspice() {
    compare("bipolar.txt", 170);
}

#[test]
fn junction_transistors_agree_with_ngspice() {
    compare("jfet.txt", 70);
}

#[test]
fn transistors_of_level_1_agree_with_ngspice() {
    compare("mos1.txt", 120);
}

#[test]
fn transistors_of_level_2_agree_with_ngspice() {
    compare("mos2.txt", 200);
}

#[test]
fn transistors_of_level_3_agree_with_ngspice() {
    compare("mos3.txt", 190);
}

/// Amplifiers, gates and references, whose operating points are found without
/// any hint.
#[test]
fn circuits_with_several_transistors_agree_with_ngspice() {
    compare("circuits.txt", 24);
}

fn is_imaginary(column: &str) -> bool {
    column.strip_suffix(".im").is_some()
}

/// A repeated waveform can have begun long before the run. Its value is that of
/// a triangle of 1 V with a period of 2 ms, moved by the delay; the last one
/// repeats only its falling half from 0.5 V on.
#[test]
fn a_repeated_waveform_can_begin_before_the_run() {
    for (options, expected) in [
        ("r=0 td=-10.2m", [0.5, 0.9]),
        ("r=0 td=-5.1m", [0.4, 0.0]),
        ("r=0 td=-1.6m", [0.9, 0.5]),
        ("r=1.5m td=-20.3m", [0.4, 0.3]),
    ] {
        let text = format!("t\nv1 a 0 pwl(0 0 1m 1 2m 0) {options}\nr1 a 0 1k\n.tran 10u 5m");
        let results = crate::run(&text);
        for (time, expected) in [1.3e-3, 4.9e-3].into_iter().zip(expected) {
            crate::close(crate::at(&results, "a.v", time), expected, 1e-6);
        }
    }
}
