//! Lookup tables: values at and beyond the edges, derivatives, checks.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use common::Values;
use rustscape_ir::{
    BinaryOp, ComponentBuilder, DEFAULT_SIZE_LIMIT, Diagnostic, Expr, Extrapolation, Interpolation,
    Library, Model, Number, Partial, Shape, Table, UnaryOp, compare,
};

use Extrapolation::{Error, Linear, Nearest};
use Interpolation::Smooth;

const EXTRAPOLATIONS: [Extrapolation; 3] = [Linear, Nearest, Error];

/// Fixed pseudo-random numbers from zero to one.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963);
        f64::from(u32::try_from(self.0 >> 32).unwrap()) / f64::from(u32::MAX)
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }
}

/// `a + b h`, where `h * h` is zero. The second part of `f(x + h)` is the
/// derivative of `f`.
#[derive(Debug, Clone, Copy)]
struct Dual(f64, f64);

impl Number for Dual {
    fn from_f64(value: f64) -> Self {
        Self(value, 0.0)
    }

    fn real(self) -> f64 {
        self.0
    }

    fn unary(self, op: UnaryOp) -> Self {
        panic!("{op:?} is not used by tables")
    }

    fn binary(self, op: BinaryOp, other: Self) -> Self {
        match op {
            BinaryOp::Add => Self(self.0 + other.0, self.1 + other.1),
            BinaryOp::Subtract => Self(self.0 - other.0, self.1 - other.1),
            BinaryOp::Multiply => Self(self.0 * other.0, self.0 * other.1 + self.1 * other.0),
            comparison => Self(f64::from(compare(comparison, self.0, other.0)), 0.0),
        }
    }
}

fn grid(axes: &[Vec<f64>], f: impl Fn(&[f64]) -> f64, i: Interpolation, e: Extrapolation) -> Table {
    let mut points = vec![vec![]];
    for axis in axes {
        points = points
            .iter()
            .flat_map(|point: &Vec<f64>| {
                axis.iter().map(|x| point.iter().copied().chain([*x]).collect())
            })
            .collect();
    }
    let values: Vec<f64> = points.iter().map(|point| f(point)).collect();
    let axes: Vec<(&[f64], &str)> = axes.iter().map(|axis| (axis.as_slice(), "1")).collect();
    Library::new().gridded_table(&axes, (&values, "1"), i, e).unwrap()
}

fn cloud(points: &[Vec<f64>], f: impl Fn(&[f64]) -> f64, outside: Extrapolation) -> Table {
    let values: Vec<f64> = points.iter().map(|point| f(point)).collect();
    let axes: Vec<Vec<f64>> =
        (0..points[0].len()).map(|k| points.iter().map(|point| point[k]).collect()).collect();
    let axes: Vec<(&[f64], &str)> = axes.iter().map(|axis| (axis.as_slice(), "1")).collect();
    Library::new().scattered_table(&axes, (&values, "1"), outside).unwrap()
}

fn random_points(random: &mut Random, count: usize, dimensions: usize) -> Vec<Vec<f64>> {
    (0..count).map(|_| (0..dimensions).map(|_| random.between(-1.0, 3.0)).collect()).collect()
}

#[track_caller]
fn close(actual: f64, expected: f64, tolerance: f64) {
    let error = (actual - expected).abs();
    assert!(error <= tolerance, "{actual} instead of {expected}, off by {error:e}");
}

fn value(table: &Table, point: &[f64]) -> f64 {
    table.evaluate(Partial::VALUE, point)
}

fn partial(orders: &[u8]) -> Partial {
    let mut partial = Partial::VALUE;
    partial.0[..orders.len()].copy_from_slice(orders);
    partial
}

/// Uneven breakpoints for each of four coordinates.
fn uneven() -> Vec<Vec<f64>> {
    vec![
        vec![-1.0, -0.2, 0.7, 1.0, 2.5],
        vec![0.0, 0.5, 2.0],
        vec![3.0, 4.0, 4.5, 6.0],
        vec![-2.0, -1.0, 0.5],
    ]
}

/// Contains every product of different coordinates.
fn multilinear(x: &[f64]) -> f64 {
    x.iter().enumerate().fold(0.7, |product, (k, x)| {
        product * (1.0 - 0.4 * x) + 0.3 * f64::from(u8::try_from(k).unwrap()) * x
    })
}

#[test]
fn multilinear_functions_are_exact_everywhere() {
    let mut random = Random(1);
    for count in 1..=4 {
        let axes = uneven()[..count].to_vec();
        for interpolation in [Interpolation::Linear, Smooth] {
            let table = grid(&axes, multilinear, interpolation, Linear);
            let nearest = grid(&axes, multilinear, interpolation, Nearest);
            for _ in 0..300 {
                // Half of the points lie outside in at least one direction.
                let point: Vec<f64> = axes
                    .iter()
                    .map(|axis| random.between(axis[0] - 0.4, axis[axis.len() - 1] + 0.4))
                    .collect();
                close(value(&table, &point), multilinear(&point), 1e-12);
                let edge: Vec<f64> = point
                    .iter()
                    .zip(&axes)
                    .map(|(x, axis)| x.clamp(axis[0], axis[axis.len() - 1]))
                    .collect();
                close(value(&nearest, &point), multilinear(&edge), 1e-12);
                assert_eq!(nearest.contains(&point), point == edge);
            }
        }
    }
}

#[test]
fn data_points_are_met_exactly() {
    let mut random = Random(2);
    let axes = uneven();
    let count: usize = axes.iter().map(Vec::len).product();
    let values: Vec<f64> = (0..count).map(|_| random.between(-5.0, 5.0)).collect();
    let list: Vec<(&[f64], &str)> = axes.iter().map(|axis| (axis.as_slice(), "1")).collect();
    for interpolation in [Interpolation::Linear, Smooth] {
        for outside in EXTRAPOLATIONS {
            let table = Library::new()
                .gridded_table(&list, (&values, "1"), interpolation, outside)
                .unwrap();
            let mut index = 0;
            for a in &axes[0] {
                for b in &axes[1] {
                    for c in &axes[2] {
                        for d in &axes[3] {
                            assert_eq!(value(&table, &[*a, *b, *c, *d]), values[index]);
                            index += 1;
                        }
                    }
                }
            }
        }
    }
}

fn steps(count: u32, low: f64, high: f64) -> Vec<f64> {
    (0..=count).map(|k| low + (high - low) * f64::from(k) / f64::from(count)).collect()
}

/// Largest error of a table of `f` with twice as many cells each time.
fn orders(
    interpolation: Interpolation,
    dimensions: usize,
    sizes: &[u32],
    f: impl Fn(&[f64]) -> f64,
) -> Vec<f64> {
    let mut random = Random(3);
    let samples: Vec<Vec<f64>> =
        (0..2000).map(|_| (0..dimensions).map(|_| random.next()).collect()).collect();
    let errors: Vec<f64> = sizes
        .iter()
        .map(|size| {
            let table = grid(&vec![steps(*size, 0.0, 1.0); dimensions], &f, interpolation, Error);
            let error = |x: &Vec<f64>| (value(&table, x) - f(x)).abs();
            samples.iter().map(error).fold(0.0, f64::max)
        })
        .collect();
    println!("{interpolation:?} {dimensions}: {errors:?}");
    errors.windows(2).map(|pair| (pair[0] / pair[1]).log2()).collect()
}

#[test]
fn smooth_functions_converge_at_the_expected_order() {
    let wave = |x: &[f64]| {
        x.iter().enumerate().map(|(k, x)| (x + 0.2 * f64::from(k == 1)).exp()).product()
    };
    for (dimensions, sizes) in [(1, vec![20, 40, 80]), (2, vec![10, 20, 40]), (3, vec![8, 16])] {
        for order in orders(Interpolation::Linear, dimensions, &sizes, wave) {
            assert!((order - 2.0).abs() < 0.25, "linear, {dimensions}: {order}");
        }
        for order in orders(Smooth, dimensions, &sizes, wave) {
            assert!(order > 2.6, "smooth, {dimensions}: {order}");
        }
    }
}

#[test]
fn monotonic_data_gives_a_monotonic_curve() {
    let mut random = Random(4);
    for _ in 0..200 {
        let (mut x, mut y) = (vec![0.0], vec![0.0]);
        for k in 0..8 {
            x.push(x[k] + random.between(0.01, 1.0));
            // Steps of very different size, some of them flat.
            let step = random.next();
            let size = random.next();
            y.push(y[k] + if step < 0.3 { 0.0 } else { size.powi(12) * 100.0 });
        }
        let last = x[8];
        for sign in [1.0, -1.0] {
            let y: Vec<f64> = y.iter().map(|y| sign * y).collect();
            let table =
                Library::new().gridded_table(&[(&x, "1")], (&y, "1"), Smooth, Linear).unwrap();
            let mut before = sign * value(&table, &[0.0]);
            for x in steps(2000, 0.0, last) {
                let now = sign * value(&table, &[x]);
                assert!(now >= before - 1e-12 * y[8].abs(), "falls at {x}");
                before = now;
            }
        }
    }
}

#[test]
fn smooth_tables_have_no_kinks() {
    let mut random = Random(5);
    let axes = uneven()[..2].to_vec();
    let table = grid(&axes, |x| (3.0 * x[0]).sin() * (2.0 * x[1]).cos() + x[0], Smooth, Linear);
    let gap = 1e-9;
    for (axis, points) in axes.iter().enumerate() {
        for at in points {
            for _ in 0..20 {
                let mut point = [random.between(-1.5, 3.0), random.between(-0.5, 2.5)];
                for orders in [[0, 0], [1, 0], [0, 1]] {
                    point[axis] = at - gap;
                    let below = table.evaluate(partial(&orders), &point);
                    point[axis] = at + gap;
                    close(table.evaluate(partial(&orders), &point), below, 1e-6);
                }
            }
        }
    }
}

/// Compares every derivative that exists with dual numbers and with
/// differences of the derivative below it.
fn check_slopes(table: &Table, points: &[Vec<f64>], highest: u8, limit: u32) {
    let dimensions = points[0].len();
    let mut list = vec![vec![]];
    for _ in 0..dimensions {
        list = list
            .iter()
            .flat_map(|orders: &Vec<u8>| {
                (0..=highest).map(|order| orders.iter().copied().chain([order]).collect())
            })
            .collect();
    }
    for orders in list {
        let lower = partial(&orders);
        if lower.total() >= limit {
            continue;
        }
        for axis in 0..dimensions {
            let mut higher = lower;
            higher.0[axis] += 1;
            for point in points {
                let exact = table.evaluate(higher, point);
                let dual = |(k, x): (usize, &f64)| Dual(*x, f64::from(u8::from(k == axis)));
                let duals: Vec<Dual> = point.iter().enumerate().map(dual).collect();
                let slope = table.evaluate_with(lower, &duals).1;
                close(exact, slope, 1e-9 * slope.abs().max(1.0));
                let moved = |step: f64| {
                    let mut point = point.clone();
                    point[axis] += step;
                    table.evaluate(lower, &point)
                };
                let slope = (moved(1e-6) - moved(-1e-6)) / 2e-6;
                close(exact, slope, 2e-4 * slope.abs().max(1.0));
            }
        }
    }
}

#[test]
fn slopes_of_gridded_tables_are_exact() {
    let mut random = Random(6);
    for count in 1..=4_usize {
        let axes = uneven()[..count].to_vec();
        let points: Vec<Vec<f64>> = (0..40)
            .map(|_| {
                axes.iter().map(|a| random.between(a[0] - 0.5, a[a.len() - 1] + 0.5)).collect()
            })
            .collect();
        let f = |x: &[f64]| x.iter().map(|x| (1.3 * x).sin() + 0.2).product();
        for outside in EXTRAPOLATIONS {
            check_slopes(&grid(&axes, f, Interpolation::Linear, outside), &points, 1, 4);
            check_slopes(&grid(&axes, f, Smooth, outside), &points, 2, 3);
        }
    }
}

#[test]
fn a_breakpoint_has_the_slope_above_it() {
    let table = |outside| {
        Library::new()
            .gridded_table(
                &[(&[0.0, 1.0, 3.0], "1")],
                (&[0.0, 2.0, 3.0], "1"),
                Interpolation::Linear,
                outside,
            )
            .unwrap()
    };
    for outside in EXTRAPOLATIONS {
        let slope = |x: f64| table(outside).evaluate(partial(&[1]), &[x]);
        assert_eq!([slope(0.0), slope(0.5), slope(1.0), slope(3.0)], [2.0, 2.0, 0.5, 0.5]);
        let beyond = if outside == Nearest { [0.0, 0.0] } else { [2.0, 0.5] };
        assert_eq!([slope(-1.0), slope(4.0)], beyond);
    }
}

#[test]
fn scattered_tables_reproduce_any_plane() {
    let mut random = Random(7);
    for dimensions in [2, 3] {
        let plane = |x: &[f64]| x.iter().fold(0.4, |sum, x| 1.7 * sum - 2.3 * x);
        let mut sets = vec![random_points(&mut random, 60, dimensions)];
        // A regular grid with decimal steps: nearly all points are almost on
        // common circles and spheres, but round-off keeps them from it.
        let side = if dimensions == 2 { 12 } else { 6 };
        let count = (0..dimensions).map(|_| side).product::<u32>();
        let mut regular = vec![];
        for k in 0..count {
            let digit = |axis: u32| f64::from(k / side.pow(axis) % side) * 0.1 + 0.3;
            regular.push((0..).take(dimensions).map(digit).collect::<Vec<f64>>());
        }
        // The same grid turned, so that its sides are not along the axes.
        let turned = regular.iter().map(|p| {
            let mut p = p.clone();
            (p[0], p[1]) = (0.6 * p[0] - 0.8 * p[1], 0.8 * p[0] + 0.6 * p[1]);
            p
        });
        sets.push(turned.collect());
        sets.push(regular);
        for points in sets {
            for outside in [Linear, Error] {
                let table = cloud(&points, plane, outside);
                for point in &points {
                    close(value(&table, point), plane(point), 1e-11);
                    assert!(table.contains(point));
                }
                for _ in 0..500 {
                    let point: Vec<f64> =
                        (0..dimensions).map(|_| random.between(-3.0, 5.0)).collect();
                    close(value(&table, &point), plane(&point), 1e-7);
                    for axis in 0..dimensions {
                        let mut orders = vec![0; dimensions];
                        orders[axis] = 1;
                        let power = i32::try_from(dimensions - 1 - axis).unwrap();
                        let slope = table.evaluate(partial(&orders), &point);
                        close(slope, -2.3 * 1.7_f64.powi(power), 1e-6);
                    }
                }
            }
        }
    }
}

#[test]
fn scattered_tables_are_continuous_and_have_exact_slopes() {
    let mut random = Random(8);
    for dimensions in [2, 3] {
        let points = random_points(&mut random, 40, dimensions);
        let f = |x: &[f64]| x.iter().map(|x| x.sin() + 1.0).product();
        for outside in EXTRAPOLATIONS {
            let table = cloud(&points, f, outside);
            let mut place = |low, high| -> Vec<f64> {
                (0..dimensions).map(|_| random.between(low, high)).collect()
            };
            let samples: Vec<Vec<f64>> = (0..100).map(|_| place(-4.0, 6.0)).collect();
            check_slopes(&table, &samples, 2, if outside == Nearest { 1 } else { 2 });
            // A walk across many cells, edges and corners never jumps.
            for _ in 0..20 {
                let (from, to) = (place(-3.0, 5.0), place(-3.0, 5.0));
                let mut before: Option<f64> = None;
                for t in steps(4000, 0.0, 1.0) {
                    let point: Vec<f64> =
                        from.iter().zip(&to).map(|(a, b)| a + (b - a) * t).collect();
                    let now = value(&table, &point);
                    if let Some(before) = before {
                        assert!((now - before).abs() < 0.15, "jumps at {point:?}");
                    }
                    before = Some(now);
                }
            }
        }
    }
}

#[test]
fn the_nearest_point_of_a_square_decides_outside() {
    let corners = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(|p| p.to_vec());
    let table = cloud(&corners, |x| x[0] + 10.0 * x[1], Nearest);
    for (point, expected) in [
        ([0.5, 0.5], 5.5),
        ([2.0, 0.25], 3.5),
        ([0.25, -3.0], 0.25),
        ([5.0, 9.0], 11.0),
        ([-1.0, -1.0], 0.0),
    ] {
        close(value(&table, &point), expected, 1e-12);
    }
    assert!(table.contains(&[1.0, 0.5]) && table.contains(&[1.0 + 1e-12, 0.5]));
    assert!(!table.contains(&[1.0 + 1e-6, 0.5]));
}

fn message(result: Result<Table, Diagnostic>) -> String {
    result.unwrap_err().to_string()
}

#[test]
fn unsuitable_data_is_explained() {
    let library = Library::new();
    let make =
        |x: &[f64], y: &[f64], i| message(library.gridded_table(&[(x, "mm")], (y, "1"), i, Linear));
    let linear = Interpolation::Linear;
    for (text, expected) in [
        (make(&[1.0], &[1.0], linear), "coordinate 1 has 1 breakpoints but needs at least 2"),
        (make(&[1.0, 2.0], &[1.0, 2.0], Smooth), "needs at least 3"),
        (make(&[1.0, 2.0, 2.0], &[0.0; 3], linear), "number 2 is 2 and number 3 is 2"),
        (make(&[3.0, 2.0, 2.5], &[0.0; 3], linear), "must always rise or always fall"),
        (make(&[1.0, f64::NAN], &[0.0; 2], linear), "number 2 is NaN"),
        (make(&[1.0, 2.0], &[0.0, f64::INFINITY], linear), "the values must be finite"),
        (make(&[1.0, 2.0, 3.0], &[0.0; 2], linear), "3 breakpoints needs as many values"),
        (make(&[0.0, 1e-320], &[0.0; 2], linear), "too steep"),
        (make(&[0.0, 1.0], &[-1e308, 1e308], linear), "the values are too far apart"),
    ] {
        println!("{text}");
        assert!(text.contains("tables.rs:"), "{text}");
        assert!(text.contains(expected), "{text}");
    }
    let five = [(&[0.0, 1.0][..], "1"); 5];
    let text = message(library.gridded_table(&five, (&[0.0; 32], "1"), linear, Linear));
    assert!(text.contains("1 to 4 coordinates, not 5"), "{text}");

    let scatter = |x: &[f64], y: &[f64], z: &[f64]| {
        message(library.scattered_table(&[(x, "1"), (y, "K")], (z, "1"), Linear))
    };
    let line = [0.1, 0.2, 0.3, 0.7];
    for (text, expected) in [
        (scatter(&[0.0, 1.0], &[0.0, 1.0], &[0.0; 2]), "needs at least 3 points, not 2"),
        (scatter(&[0.0, 1.0, 2.0], &[0.0, 1.0], &[0.0; 3]), "coordinate 2 has 2 numbers"),
        (scatter(&line, &line.map(|x| 3.0 * x + 0.1), &[0.0; 4]), "lie on one line"),
        (scatter(&[1.0; 4], &line, &[0.0; 4]), "lie on one line"),
        (
            scatter(&[0.0, 5.0, 1.0, 5.0], &[0.0, 2.0, 1.0, 2.0], &[0.0; 4]),
            "points 2 and 4 are at the same place",
        ),
    ] {
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn falling_breakpoints_are_reversed() {
    let library = Library::new();
    let make = |a: &[f64], b: &[f64], v: &[f64]| {
        library
            .gridded_table(&[(a, "1"), (b, "1")], (v, "1"), Interpolation::Linear, Linear)
            .unwrap()
    };
    let rising = make(&[0.0, 1.0], &[0.0, 1.0, 5.0], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    let falling = make(&[1.0, 0.0], &[5.0, 1.0, 0.0], &[6.0, 5.0, 4.0, 3.0, 2.0, 1.0]);
    assert_eq!(rising, falling);
}

/// `y = table(u)` with `u` in millimetres and a table in metres.
fn model(library: &mut Library, table: &Table) -> Model {
    let mut c = ComponentBuilder::new(library, "Curve");
    let (u, y) = (c.variable("u", "mm").unwrap(), c.variable("y", "kW").unwrap());
    c.equation(&y, Expr::lookup(table, vec![u.clone()])).unwrap();
    c.equation(&u, Expr::lookup(table, vec![&u * 2.0]) * Expr::quantity(1.0, "m/W")).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    library.flatten(id).unwrap()
}

fn power_table(library: &Library, outside: Extrapolation) -> Table {
    library
        .gridded_table(&[(&[0.0, 1.0, 2.0], "m")], (&[0.0, 10.0, 40.0], "W"), Smooth, outside)
        .unwrap()
}

#[test]
fn units_are_checked_and_converted() {
    let mut library = Library::new();
    let table = power_table(&library, Linear);
    let model = model(&mut library, &table);
    let values = Values::new(&model, &[("u", 1.0), ("y", 10.0)], &[]);
    assert_eq!(model.graph.evaluate(model.equations[0].residual, &values), 0.0);

    let mut c = ComponentBuilder::new(&library, "Wrong");
    let (t, y) = (c.variable("t", "s").unwrap(), c.variable("y", "W").unwrap());
    let error = c.equation(&y, Expr::lookup(&table, vec![t.clone()])).unwrap_err().to_string();
    assert!(error.contains("cannot look up between `m` and `s`"), "{error}");
    let x = Expr::quantity(1.0, "m");
    let error = c.equation(t, Expr::lookup(&table, vec![x.clone()])).unwrap_err().to_string();
    assert!(error.contains("cannot equate `s` and `W`"), "{error}");
    let error = c.equation(y, Expr::lookup(&table, vec![x.clone(), x])).unwrap_err().to_string();
    assert!(error.contains("has 1 coordinates, not 2"), "{error}");
}

#[test]
fn celsius_breakpoints_are_points_on_the_scale() {
    let table = Library::new()
        .gridded_table(&[(&[0.0, 100.0], "degC")], (&[0.0, 1.0], "1"), Interpolation::Linear, Error)
        .unwrap();
    close(value(&table, &[298.15]), 0.25, 1e-12);
    let text = table.describe(&[378.15]);
    assert_eq!(text, "coordinate 1 is 105 [degC] and the table covers 0 to 100 [degC]");
}

#[test]
fn arrays_are_looked_up_element_by_element() {
    let mut library = Library::new();
    let table = power_table(&library, Linear);
    let mut c = ComponentBuilder::new(&library, "Row");
    let u = c.array_variable("u", "m", Shape::vector(2)).unwrap();
    let y = c.array_variable("y", "W", Shape::vector(2)).unwrap();
    c.equation(y, Expr::lookup(&table, vec![u])).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let mut model = library.flatten(id).unwrap();
    let residual = model.equations[0].residual;
    assert_eq!(model.graph.shape(residual), Shape::vector(2));
    let parts = model.graph.elements(residual);
    assert_eq!(parts.len(), 2);
    assert!(parts.iter().all(|part| model.graph.shape(*part).is_scalar()));
}

#[test]
fn equal_tables_are_stored_once_and_survive_storage() {
    let mut library = Library::new();
    let (first, second) = (power_table(&library, Error), power_table(&library, Error));
    let mut parts = vec![];
    for (name, table) in [("A", first), ("B", second)] {
        let mut c = ComponentBuilder::new(&library, name);
        let (u, y) = (c.variable("u", "m").unwrap(), c.variable("y", "W").unwrap());
        c.equation(y, Expr::lookup(&table, vec![u.clone()])).unwrap();
        c.equation(u, Expr::quantity(1.0, "m")).unwrap();
        let component = c.finish().unwrap();
        parts.push(library.add(component));
    }
    let mut c = ComponentBuilder::new(&library, "Both");
    c.child("a", parts[0]).unwrap();
    c.child("b", parts[1]).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = library.flatten(id).unwrap();
    let owners: Vec<&str> = model.queries.iter().map(|query| query.owner.as_str()).collect();
    assert_eq!(owners, ["a", "b"]);

    let dump = model.dump();
    println!("{dump}");
    assert_eq!(dump.matches("smooth, outside error").count(), 1);
    assert!(dump.contains("a: a.y = table1(a.u)") && dump.contains("b: b.y = table1(b.u)"));
    assert!(dump.contains("from [m] 0, 1, 2") || dump.contains("0, 1, 2"));

    let text = serde_json::to_string(&model).unwrap();
    let back: Model = serde_json::from_str(&text).unwrap();
    assert_eq!(model, back);
    assert_eq!(back.dump(), dump);
    let broken = text.replace("[0.0,1.0,2.0]", "[0.0,2.0,2.0]");
    assert_ne!(broken, text);
    let error = serde_json::from_str::<Model>(&broken).unwrap_err().to_string();
    assert!(error.contains("must always rise"), "{error}");
}

#[test]
fn the_graph_differentiates_through_tables() {
    let mut library = Library::new();
    let mut random = Random(9);
    let points = random_points(&mut random, 30, 2);
    let axes = [steps(6, -1.0, 2.0), steps(5, 0.0, 3.0)];
    let f = |x: &[f64]| (x[0] + 0.3).sin() * (0.7 * x[1]).cos();
    for table in [
        grid(&axes, f, Interpolation::Linear, Linear),
        grid(&axes, f, Smooth, Linear),
        cloud(&points, f, Linear),
    ] {
        let mut c = ComponentBuilder::new(&library, "Chain");
        let (x, y) = (c.variable("x", "1").unwrap(), c.variable("y", "1").unwrap());
        let inner = vec![x.apply(UnaryOp::Sin) + &y, &x * &y];
        c.equation(Expr::lookup(&table, inner) * &x, 0.0).unwrap();
        let component = c.finish().unwrap();
        let id = library.add(component);
        let mut model = library.flatten(id).unwrap();
        let root = model.equations[0].residual;
        let atoms = ["x", "y"].map(|name| {
            let id = model.variable(name).unwrap();
            model.graph.variable(id, Shape::SCALAR)
        });
        for a in 0..2 {
            let mut slope = |root, k: usize| {
                let made = model.graph.differentiate(root, atoms[k], &[], DEFAULT_SIZE_LIMIT);
                made.unwrap().expression.unwrap()
            };
            let first = slope(root, a);
            let mixed = [slope(first, 0), slope(first, 1)];
            for _ in 0..50 {
                let place = [random.between(-0.8, 1.2), random.between(0.1, 1.4)];
                let at = |id, place: [f64; 2]| {
                    let list = [("x", place[0]), ("y", place[1])];
                    model.graph.evaluate(id, &Values::new(&model, &list, &[]))
                };
                let differ = |id, k: usize| {
                    let (mut up, mut down) = (place, place);
                    up[k] += 1e-6;
                    down[k] -= 1e-6;
                    (at(id, up) - at(id, down)) / 2e-6
                };
                close(at(first, place), differ(root, a), 1e-6);
                for (b, slope) in mixed.into_iter().enumerate() {
                    close(at(slope, place), differ(first, b), 1e-4);
                }
            }
        }
    }
}

#[test]
fn a_wrong_number_of_coordinates_is_not_a_number() {
    let table = power_table(&Library::new(), Linear);
    // Nothing changes with a coordinate that a table does not have.
    assert_eq!(table.evaluate(partial(&[0, 1]), &[1.0]), 0.0);
    assert!(value(&table, &[]).is_nan() && value(&table, &[f64::NAN]).is_nan());
    assert!(!table.contains(&[0.0, 0.0]) && !table.contains(&[f64::NAN]));
    let cloud = cloud(&random_points(&mut Random(10), 10, 2), |x| x[0], Linear);
    assert!(value(&cloud, &[f64::NAN, 0.0]).is_nan() && !cloud.contains(&[f64::NAN, 0.0]));
}

#[test]
fn any_axis_can_fall() {
    let axes = uneven();
    let f = |x: &[f64]| (1.3 * x[0]).sin() * x[1] + x[2] * x[3] * x[0];
    for mask in 1..16 {
        let mut turned = axes.clone();
        for (axis, points) in turned.iter_mut().enumerate() {
            if mask >> axis & 1 == 1 {
                points.reverse();
            }
        }
        assert_eq!(grid(&turned, f, Smooth, Linear), grid(&axes, f, Smooth, Linear));
    }
}

#[test]
fn a_flat_edge_stays_flat_far_outside() {
    // A pulse of nanoseconds is still looked up after a long time.
    let axis: (&[f64], &str) = (&[0.0, 1.0, 2.0], "ns");
    let values: (&[f64], &str) = (&[0.3, 0.1, 0.1], "1");
    let linear = Interpolation::Linear;
    let pulse = Library::new().gridded_table(&[axis], values, linear, Linear).unwrap();
    for time in [1.0, 1e3, 1e9] {
        close(value(&pulse, &[time]), 0.1, 1e-15);
    }
    let ramp = Library::new()
        .gridded_table(
            &[(&[0.0, 1e-9], "1"), (&[0.0, 1.0], "1")],
            (&[5.0, 7.0, 5.0, 7.0], "1"),
            Interpolation::Linear,
            Linear,
        )
        .unwrap();
    close(value(&ramp, &[1e6, 0.25]), 5.5, 1e-14);
    close(value(&ramp, &[-1e6, 2.0]), 9.0, 1e-14);
}

#[test]
fn the_nearest_point_is_found_from_far_away() {
    let corners = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(|p| p.to_vec());
    let table = cloud(&corners, |x| x[0] + 10.0 * x[1], Nearest);
    let mut far = 10.0;
    while far < 1e200 {
        close(value(&table, &[far, 0.25]), 3.5, 1e-12);
        close(value(&table, &[-far, 0.25]), 2.5, 1e-12);
        close(value(&table, &[0.25, far]), 10.25, 1e-12);
        close(value(&table, &[far, far]), 11.0, 1e-12);
        far *= 10.0;
    }
}

/// Round-off must not split the squares between turned cubes differently on
/// their two sides, because the value would then jump there.
#[test]
fn a_turned_regular_grid_has_no_jumps() {
    let turn = |[x, y, z]: [f64; 3]| {
        [2.0 * x - y + 2.0 * z, 2.0 * x + 2.0 * y - z, 2.0 * y + 2.0 * z - x].map(|x| x / 3.0)
    };
    let mut points = vec![];
    for k in 0..216 {
        points.push(turn([k % 6, k / 6 % 6, k / 36].map(|x| 0.2 * f64::from(x))).to_vec());
    }
    let table = cloud(&points, |x| x[0] * x[1] + 2.0 * x[1] * x[2] + x[0] * x[0], Linear);
    let mut random = Random(11);
    for k in 0..6000 {
        let at = |side: f64, place: [f64; 3]| {
            let mut place = place;
            place[k % 3] = 0.2 * [1.0, 2.0, 3.0, 4.0][k / 3 % 4] + side * 1e-8;
            value(&table, &turn(place))
        };
        let place = [random.next(), random.next(), random.next()];
        close(at(1.0, place), at(-1.0, place), 1e-6);
    }
}

#[test]
fn points_almost_on_a_line_are_not_ignored() {
    // Most triangles are too flat to be used, so most points would be in none.
    let x = steps(39, 0.0, 1.0);
    let mut y = x.clone();
    y[20] += 1e-9;
    let made = Library::new().scattered_table(&[(&x, "1"), (&y, "1")], (&x, "1"), Linear);
    let text = message(made);
    assert!(text.contains("lie on one line, apart from round-off"), "{text}");
    // Far enough from a line, every point keeps its value.
    let points: Vec<Vec<f64>> =
        x.iter().zip(0..).map(|(x, k)| vec![*x, x + 1e-6 * f64::from(k * k % 7)]).collect();
    let table = cloud(&points, |x| x[0].sin(), Linear);
    for point in &points {
        close(value(&table, point), point[0].sin(), 1e-9);
    }
}
