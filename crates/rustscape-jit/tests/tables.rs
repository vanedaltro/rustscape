//! Lookups in machine code give the bits that the tables of `rustscape_ir` give.
#![allow(clippy::unwrap_used)]

use proptest::prelude::*;
use rustscape_compile::native::{Accelerator, Listing, Operand, Step};
use rustscape_ir::{
    Ending, Extrapolation, Interpolation, Library, Line, MAX_AXES, Origin, Partial, RANGE_SLACK,
    Style, Table,
};
use rustscape_jit::Jit;
use rustscape_units::Registry;

const KINDS: [Interpolation; 2] = [Interpolation::Linear, Interpolation::Smooth];
const OUTSIDE: [Extrapolation; 3] =
    [Extrapolation::Linear, Extrapolation::Nearest, Extrapolation::Error];

/// Every way to interpolate and to continue outside.
fn rules() -> impl Iterator<Item = (Interpolation, Extrapolation)> {
    KINDS.into_iter().flat_map(|kind| OUTSIDE.map(|out| (kind, out)))
}

/// Repeatable numbers from zero to one.
struct Numbers(u64);

impl Numbers {
    fn bits(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963);
        u32::try_from(self.0 >> 32).unwrap()
    }

    fn next(&mut self) -> f64 {
        f64::from(self.bits()) / f64::from(u32::MAX)
    }

    fn below(&mut self, end: usize) -> usize {
        self.bits() as usize % end
    }
}

/// Breakpoints with cells of very different widths.
fn breakpoints(numbers: &mut Numbers, count: usize) -> Vec<f64> {
    let mut at = -2.0 * numbers.next();
    let widths = [1e-9, 0.01, 1.0, 1.0, 300.0];
    (0..count)
        .map(|_| {
            at += widths[numbers.below(5)] * (0.1 + numbers.next());
            at
        })
        .collect()
}

fn grid(
    axes: &[Vec<f64>],
    numbers: &mut Numbers,
    kind: Interpolation,
    out: Extrapolation,
) -> Table {
    let count = axes.iter().map(Vec::len).product();
    // Some equal neighbours and zeros, where terms cancel.
    let value = |numbers: &mut Numbers| match numbers.below(4) {
        0 => 0.0,
        1 => -1.5,
        _ => 1e3 * (numbers.next() - 0.5),
    };
    let values: Vec<f64> = (0..count).map(|_| value(numbers)).collect();
    let axes: Vec<(&[f64], &str)> = axes.iter().map(|axis| (&axis[..], "1")).collect();
    Library::new().gridded_table(&axes, (&values, "1"), kind, out).unwrap()
}

/// Values at which something can go wrong for an axis.
fn special(axis: &[f64]) -> Vec<f64> {
    let (low, high) = (axis[0], axis[axis.len() - 1]);
    let slack = RANGE_SLACK * (high - low);
    let edges = [low - slack, high + slack, low - 1.0, high + 1.0];
    let near = |x: &f64| [x.next_down(), *x, x.next_up()];
    let mut list: Vec<f64> = axis.iter().chain(&edges).flat_map(near).collect();
    list.extend(axis.windows(2).map(|pair| 0.3 * pair[0] + 0.7 * pair[1]));
    list.extend([0.0, -0.0, 5e-324, -5e-324, 1e300, -1e300, f64::MAX, f64::MIN]);
    list.extend([f64::INFINITY, f64::NEG_INFINITY, f64::NAN]);
    list
}

/// The same bits, or both not a number.
fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
}

/// The value, some derivatives and the check of the range, all at one point.
fn steps(tables: &[Table], partials: &[Partial]) -> Vec<Step> {
    let mut steps = Vec::new();
    for (table, number) in tables.iter().zip(0..) {
        let count = u32::try_from(table.axes().len()).unwrap();
        let point: Vec<Operand> = (0..count).map(|axis| Operand::Given(0, axis)).collect();
        steps.extend(partials.iter().map(|p| Step::Lookup(number, *p, point.clone())));
        steps.push(Step::Inside(number, point));
    }
    steps
}

fn check(tables: &[Table], partials: &[Partial], points: &[Vec<f64>]) {
    let steps = steps(tables, partials);
    let count = u32::try_from(steps.len()).unwrap();
    let results = (0..count).map(|k| (Operand::Step(k), k)).collect();
    let listing = Listing { tables: tables.to_vec(), steps, results, scratch: count };
    let native = Jit::new().compile(&listing).unwrap();
    // The machine code has to keep what it needs of the tables.
    drop(listing);
    let mut memory = vec![0.0; native.room()];
    for point in points {
        native.run(&[point], &mut memory, None);
        let mut found = memory.iter();
        for table in tables {
            let point = &point[..table.axes().len()];
            for partial in partials {
                let (expected, found) = (table.evaluate(*partial, point), *found.next().unwrap());
                assert!(
                    same(expected, found),
                    "{partial:?} at {point:?}: {expected:e}, not {found:e}, in {:?} {:?} {:?}",
                    table.layout(),
                    table.extrapolation(),
                    table.axes()
                );
            }
            let inside = f64::from(table.contains(point));
            assert_eq!(inside, *found.next().unwrap(), "range at {point:?}");
        }
    }
}

/// All derivatives up to an order by each coordinate, and one more than exists.
fn partials(axes: usize, most: u8) -> Vec<Partial> {
    let mut list = vec![[0; MAX_AXES]];
    for axis in 0..axes {
        let more = list.iter().flat_map(|partial| {
            (0..=most).map(move |order| {
                let mut partial = *partial;
                partial[axis] = order;
                partial
            })
        });
        list = more.collect();
    }
    if axes < MAX_AXES {
        list.push([0, 0, 0, 1]);
    }
    list.into_iter().map(Partial).collect()
}

/// Every number of breakpoints, because the search depends on it.
#[test]
fn one_coordinate_gives_the_same_bits_everywhere() {
    let mut numbers = Numbers(1);
    for count in (2..20).chain([64, 65, 100]) {
        for (kind, out) in rules() {
            if count == 2 && kind == Interpolation::Smooth {
                continue;
            }
            let axis = breakpoints(&mut numbers, count);
            let points: Vec<Vec<f64>> = special(&axis).into_iter().map(|x| vec![x]).collect();
            let table = grid(&[axis], &mut numbers, kind, out);
            check(&[table], &partials(1, 4), &points);
        }
    }
}

#[test]
fn two_coordinates_give_the_same_bits_everywhere() {
    let mut numbers = Numbers(2);
    for (kind, out) in rules() {
        let axes = [5, 4].map(|count| breakpoints(&mut numbers, count));
        let (first, second) = (special(&axes[0]), special(&axes[1]));
        let points = first.iter().flat_map(|x| second.iter().map(|y| vec![*x, *y]));
        let points: Vec<Vec<f64>> = points.collect();
        check(&[grid(&axes, &mut numbers, kind, out)], &partials(2, 3), &points);
    }
}

/// Signs of zeros and rounding of the smallest numbers.
#[test]
fn tiny_values_give_the_same_bits() {
    let axis = [-1.0, 0.0, 1.0, 3.0];
    for values in [[-5e-324, -5e-324, 5e-324, -5e-324], [0.0, -1e-310, 0.0, 0.0]] {
        for (kind, out) in rules() {
            let table =
                Library::new().gridded_table(&[(&axis, "1")], (&values, "1"), kind, out).unwrap();
            let points: Vec<Vec<f64>> = special(&axis).into_iter().map(|x| vec![x]).collect();
            check(&[table], &partials(1, 3), &points);
        }
    }
}

/// Isolines and scattered points are not translated, but still give their values.
#[test]
fn other_tables_give_the_same() {
    let (x, y) = ([0.0, 0.0, 1.0, 1.0], [0.0, 2.0, 0.0, 3.0]);
    let values = [1.0, 2.0, 4.0, 8.0];
    let library = Library::new();
    let columns: [(&[f64], &str); 2] = [(&x, "1"), (&y, "1")];
    let mesh = library.scattered_table(&columns, (&values, "1"), Extrapolation::Linear).unwrap();
    let line = Line { style: Style::Linear, below: Ending::Constant, above: Ending::Linear };
    let lines = [(&x[..], "1", line), (&y[..], "1", line)];
    let lines =
        Table::isolines(&Registry::standard(), &lines, (&values, "1"), &Origin::caller()).unwrap();
    let axes = [vec![0.0, 1.0], vec![0.0, 3.0]];
    let grid = grid(&axes, &mut Numbers(3), Interpolation::Linear, Extrapolation::Linear);
    let points = [[0.5, 1.0], [-1.0, 5.0], [f64::NAN, 0.0]].map(Vec::from);
    check(&[mesh, grid, lines], &partials(2, 1), &points);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Tables of any shape, some with the same breakpoints, which share their work.
    #[test]
    fn random_tables_give_the_same_bits(seed in any::<u64>(), count in 1..=MAX_AXES) {
        let mut numbers = Numbers(seed);
        let axes: Vec<Vec<f64>> = (0..count)
            .map(|_| { let length = 3 + numbers.below(5); breakpoints(&mut numbers, length) })
            .collect();
        let mut tables = Vec::new();
        for _ in 0..3 {
            let (kind, out) = (KINDS[numbers.below(2)], OUTSIDE[numbers.below(3)]);
            tables.push(grid(&axes, &mut numbers, kind, out));
        }
        // The same coordinate for two different axes, and the first axis alone.
        let mut turned = axes.clone();
        turned.reverse();
        tables.push(grid(&turned, &mut numbers, KINDS[1], OUTSIDE[0]));
        tables.push(grid(&axes[..1], &mut numbers, KINDS[1], OUTSIDE[1]));
        let special: Vec<Vec<f64>> = axes.iter().map(|axis| special(axis)).collect();
        let points: Vec<Vec<f64>> = (0..60)
            .map(|_| {
                let pick = |list: &Vec<f64>| list[numbers.below(list.len())];
                special.iter().map(pick).collect()
            })
            .collect();
        let mut partials = partials(count, 1);
        partials.push(Partial([2, 0, 0, 0]));
        check(&tables, &partials, &points);
    }
}
