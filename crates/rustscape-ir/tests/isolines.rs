//! Tables on isolines, against values worked out by hand.
#![allow(clippy::unwrap_used)]

use std::fmt::Write;

use rustscape_ir::{Ending, Line, Origin, Partial, Style, Table};
use rustscape_units::Registry;

fn origin() -> Origin {
    Origin::Source { file: "data.tbl".into(), line: 1, column: 1 }
}

fn table(rows: &str, inputs: usize, control: &str) -> Result<Table, String> {
    let columns = Table::read_columns(rows, &origin()).map_err(|e| e.to_string())?;
    let units = Registry::default();
    Table::from_columns(&units, &columns, inputs, control, &origin()).map_err(|e| e.to_string())
}

fn at(table: &Table, point: &[f64]) -> f64 {
    table.evaluate(Partial::VALUE, point)
}

#[track_caller]
fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-12, "{actual} instead of {expected}");
}

/// 2 u - 3 v + 1 on lines with different breakpoints, out of order.
const PLANE: &str = "
# u v w
2 0 5    # a comment
0 1 -2
0 0 1
0 3 -8

2 5 -10
5 -1 14
2\t1 2
5 4 -1
5 4 -1
";

#[test]
fn every_method_reproduces_a_plane() {
    for control in ["", "1,1", "3L,3LL", "2,3", "3,1L", "1LL,2;1"] {
        let table = table(PLANE, 2, control).unwrap();
        for (u, v) in [(0.0, 0.0), (1.3, 0.7), (4.0, 4.5), (-2.0, -3.0), (9.0, 11.0), (2.0, 5.0)] {
            close(at(&table, &[u, v]), 2.0 * u - 3.0 * v + 1.0);
            close(table.evaluate(Partial([1, 0, 0, 0]), &[u, v]), 2.0);
            close(table.evaluate(Partial([0, 1, 0, 0]), &[u, v]), -3.0);
        }
    }
}

/// Files may contain a zero with a sign. It is the same breakpoint.
#[test]
fn zeros_with_a_sign_are_zeros() {
    let table = table("-0 5 5\n0 1 1\n-0.0 3 3\n1 1 1\n1 5 5", 2, "").unwrap();
    close(at(&table, &[0.0, 2.0]), 2.0);
    close(at(&table, &[0.5, 4.0]), 4.0);
}

/// A tent through 0, 1 and 0.
const TENT: &str = "0 0\n1 1\n2 0";

#[test]
fn splines_follow_their_end_conditions() {
    // No curvature at the ends: x + (x - x^3) / 2 up to one.
    let natural = table(TENT, 1, "3").unwrap();
    close(at(&natural, &[0.5]), 0.6875);
    close(at(&natural, &[-1.0]), -1.5);
    close(at(&natural, &[4.0]), -3.0);
    // No slope at the ends.
    let flat = table(TENT, 1, "3C").unwrap();
    close(at(&flat, &[0.5]), 0.5);
    close(at(&flat, &[-1.0]), 0.0);
    // No slope below, no curvature above: slopes of 0, 3/7 and -12/7.
    let mixed = table(TENT, 1, "3CL").unwrap();
    close(at(&mixed, &[-9.0]), 0.0);
    close(at(&mixed, &[3.0]), -12.0 / 7.0);
    close(mixed.evaluate(Partial([1, 0, 0, 0]), &[1.0]), 3.0 / 7.0);
}

#[test]
fn parabolas_have_a_continuous_slope() {
    // From a flat start, the data of x^2 gives x^2.
    let square = table("0 0\n1 1\n3 9", 1, "2CL").unwrap();
    close(at(&square, &[2.0]), 4.0);
    close(at(&square, &[4.0]), 15.0);
    close(at(&square, &[-4.0]), 0.0);
    // The same from the other end: (3 - x)^2.
    let back = table("0 9\n2 1\n3 0", 1, "2LC").unwrap();
    close(at(&back, &[1.0]), 4.0);
    close(at(&back, &[-1.0]), 15.0);
    // The least curvature through the tent: slopes of 2, 0 and -2.
    let free = table(TENT, 1, "2").unwrap();
    close(at(&free, &[0.5]), 0.75);
    close(at(&free, &[3.0]), -2.0);
}

#[test]
fn the_closest_point_is_further_from_zero_if_in_doubt() {
    let table = table("-3 1\n-1 2\n1 3\n3 4", 1, "D").unwrap();
    for (x, y) in [
        (-9.0, 1.0),
        (-2.1, 1.0),
        (-2.0, 1.0),
        (-1.9, 2.0),
        (0.0, 3.0),
        (1.9, 3.0),
        (2.0, 4.0),
        (9.0, 4.0),
    ] {
        close(at(&table, &[x]), y);
    }
}

#[test]
fn columns_can_be_left_out_and_chosen() {
    let rows = "0 7 0 1 10\n0 8 1 2 20\n4 9 0 3 30\n4 9 1 4 40";
    // The second column does not count; the values are in the last one.
    let table = table(rows, 2, "D, I, 1C; 2").unwrap();
    close(at(&table, &[1.0, 0.5]), 15.0);
    close(at(&table, &[3.0, 2.0]), 40.0);
}

/// Derivatives agree with differences, also between lines.
#[test]
fn derivatives_match_the_curve() {
    let mut rows = String::new();
    for u in [0.0, 0.7, 1.5, 2.0] {
        for k in 0..6 {
            let v = f64::from(k) * 0.5 + 0.1 * u;
            let value = (u * v).sin() + 0.1 * u * f64::from(k % 3) * v;
            writeln!(rows, "{u} {v} {value}").unwrap();
        }
    }
    for control in ["1,3", "3,2CL", "2,3C", "3C,1", "3,3"] {
        let table = table(&rows, 2, control).unwrap();
        for point in [[0.33, 1.21], [1.71, 0.72], [-0.4, 1.3], [1.1, 4.0]] {
            for axis in 0..2 {
                for (low, high) in [([0, 0], [1, 0]), ([0, 1], [1, 1]), ([1, 0], [2, 0])] {
                    let turn = |mut orders: [u8; 2]| {
                        orders.rotate_right(axis);
                        Partial([orders[0], orders[1], 0, 0])
                    };
                    let step = 1e-5;
                    let moved = |by: f64| {
                        let mut point = point;
                        point[axis] += by;
                        table.evaluate(turn(low), &point)
                    };
                    let difference = (moved(step) - moved(-step)) / (2.0 * step);
                    let exact = table.evaluate(turn(high), &point);
                    assert!((difference - exact).abs() < 1e-5, "{control}: {exact} {difference}");
                }
            }
        }
    }
}

#[test]
fn a_table_tells_where_it_has_no_data() {
    let table = table("0 0 1\n0 1 1\n1 0 1\n1 5 1\n2 0 1\n2 5 1", 2, "1C,1LE").unwrap();
    // The first line ends at one, the others at five.
    assert!(table.contains(&[1.5, 4.0]));
    assert!(!table.contains(&[0.5, 4.0]));
    assert!(!table.contains(&[1.5, 6.0]));
    assert!(table.contains(&[-3.0, 0.5]) && table.contains(&[0.5, -3.0]));
}

#[test]
fn a_stored_table_is_the_same() {
    let units = Registry::default();
    let line = Line { style: Style::Cubic, below: Ending::Constant, above: Ending::Error };
    let axis: (&[f64], &str, Line) = (&[0.0, 1.0, 4.0], "mV", line);
    let table = Table::isolines(&units, &[axis], (&[1.0, 3.0, 2.0], "A"), &origin()).unwrap();
    let text = serde_json::to_string(&table).unwrap();
    let back: Table = serde_json::from_str(&text).unwrap();
    assert_eq!(table, back);
    close(at(&back, &[1e-3]), 3.0);
}

#[test]
fn bad_tables_are_explained() {
    for (rows, inputs, control, expected) in [
        ("0 1\n1 x", 1, "", "line 2 has `x` instead of a number"),
        ("0 1\n1", 1, "", "line 2 has 1 columns and not 2"),
        ("0 1", 1, "", "at least two breakpoints"),
        ("", 1, "", "column 2 of a table with 0 columns"),
        ("0 1\n1 1", 1, "1;2", "column 3 of a table with 2 columns"),
        ("0 1\n1 1", 1, "1;0", "`0` is not the number"),
        ("0 1\n1 1", 1, "4", "unknown part `4`"),
        ("0 1\n1 1", 1, "1CCC", "unknown part `1CCC`"),
        ("0 1\n1 1", 1, "1,1", "rules for 2 coordinates, not 1"),
        ("0 1\n1 1\n1 2", 1, "", "different values at the same point, 1"),
        ("0 1\n1 inf", 1, "", "must be finite"),
        ("1 1 1 1 1 1\n2 2 2 2 2 2", 5, "", "1 to 4 coordinates, not 5"),
        ("0 0 1\n1 0 1\n1 1 1", 2, "", "at least two breakpoints"),
    ] {
        let message = table(rows, inputs, control).unwrap_err();
        assert!(message.contains(expected), "{message}");
    }
}
