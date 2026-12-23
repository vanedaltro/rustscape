//! Inputs at the edge of what an operation is made for, where a plausible
//! implementation gives a wrong answer without a message.

mod common;

use common::{agree, assert_agree, c, call, dq, evaluator, hollow, l, m, q, s};
use proptest::prelude::*;
use rustscape_lang::value::{Array, BinaryOperator as B, Index, Value, end};
use rustscape_units::Temperature;

fn n(value: f64) -> Value {
    value.into()
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_quantity().unwrap().values.items().to_vec()
}

/// Whole numbers stay whole, so they can be used as sizes and positions.
#[test]
fn evenly_spaced_whole_numbers_are_exact() {
    for last in 1..=300_u32 {
        let points = call("linspace", &[n(0.0), n(last.into()), n(f64::from(last) + 1.0)]);
        let expected: Vec<f64> = (0..=last).map(f64::from).collect();
        assert_eq!(numbers(&points.unwrap()), expected);
    }
    // The width of the interval does not have to be representable.
    let wide = numbers(&call("linspace", &[n(-1.5e308), n(1.5e308), n(3.0)]).unwrap());
    assert_eq!(wide, [-1.5e308, 0.0, 1.5e308]);
}

#[test]
fn no_points_are_an_empty_row() {
    for count in [0.0, -3.0, 0.5] {
        for name in ["linspace", "logspace"] {
            assert_eq!(call(name, &[n(0.0), n(1.0), n(count)]).unwrap(), hollow(&[1, 0]));
        }
    }
}

/// Seven centimetres are seventy millimetres and not almost seventy.
#[test]
fn conversion_by_a_whole_factor_is_exact() {
    for i in 1..=1000_u32 {
        let x = f64::from(i);
        for (from, to, factor) in [("cm", "mm", 10.0), ("ft", "in", 12.0), ("km", "cm", 1e5)] {
            let big = evaluator().with_unit(&n(x), from, Temperature::Absolute).unwrap();
            assert_eq!(call("value", &[big, c(to)]).unwrap(), n(x * factor), "{x} {from}");
            let small = evaluator().with_unit(&n(x), to, Temperature::Absolute).unwrap();
            assert_eq!(call("value", &[small, c(from)]).unwrap(), n(x / factor), "{x} {to}");
        }
        let (a, b) = (q(&format!("{}", x / 100.0), "m"), q(&i.to_string(), "cm"));
        assert_eq!(call("isequal", &[a, b]).unwrap(), true.into(), "{i} cm");
    }
}

/// 1 is a multiple of 0.1 although 0.1 is not exact.
#[test]
fn remainders_allow_for_rounding() {
    for name in ["mod", "rem"] {
        for (a, b) in [(1.0, 0.1), (0.3, 0.1), (-0.3, 0.1), (0.6, 0.2), (4.35, 0.01)] {
            assert_eq!(numbers(&call(name, &[n(a), n(b)]).unwrap()), [0.0], "{name}({a}, {b})");
        }
        // Whole divisors are exact and need no allowance.
        let large = call(name, &[n(9_007_199_254_740_991.0), n(2.0)]);
        assert_eq!(large.unwrap(), n(1.0));
        assert_eq!(call(name, &[n(5.0), n(f64::INFINITY)]).unwrap(), n(5.0));
        assert_eq!(call(name, &[n(1e-300), n(1.5)]).unwrap(), n(1e-300));
        assert_agree(&call(name, &[n(1.05), n(0.1)]).unwrap(), &n(1.05 - 10.0 * 0.1));
    }
}

#[test]
fn polynomials_at_infinity() {
    let far = m("inf -inf");
    assert_eq!(call("polyval", &[n(5.0), far.clone()]).unwrap(), m("5 5"));
    assert_eq!(call("polyval", &[m("2 0"), far]).unwrap(), m("inf -inf"));
}

/// Squares of these numbers do not fit in the range of floating point.
#[test]
fn least_squares_of_tiny_and_huge_numbers() {
    for scale in ["1e-200", "1e200"] {
        let a = m(&format!("{scale}; {scale}"));
        let x = evaluator().binary(B::LeftDivide, &a, &a).unwrap();
        assert!(agree(&x, &n(1.0), 1e-14), "{scale}: {x:?}");
    }
}

#[test]
fn undetermined_least_squares_are_reported() {
    let mut e = evaluator();
    e.binary(B::LeftDivide, &m("1 1; 1 1; 1 1"), &m("2; 2; 2")).unwrap();
    assert!(e.take_warnings()[0].message().contains("depend on each other"));
    // All points have the same position, so any slope would do.
    e.call("polyfit", &[m("1 1 1"), m("1 2 3"), n(1.0)]).unwrap();
    assert_eq!(e.take_warnings().len(), 1);
    e.binary(B::LeftDivide, &m("1 0; 1 1; 1 2"), &m("1; 1; 4")).unwrap();
    // Fewer equations than unknowns have many solutions by design.
    e.binary(B::LeftDivide, &m("1 2"), &n(4.0)).unwrap();
    assert_eq!(e.take_warnings().len(), 0);
}

/// Powers of large positions differ in size by many orders of magnitude.
#[test]
fn polynomials_through_distant_points() {
    let mut e = evaluator();
    let x = m("100000 100001 100002 100003 100004");
    // (x - 100002)^2
    let y = m("4 1 0 1 4");
    let p = e.call("polyfit", &[x.clone(), y.clone(), n(2.0)]).unwrap();
    assert_eq!(e.take_warnings().len(), 0);
    assert!((numbers(&p)[0] - 1.0).abs() < 1e-5, "{p:?}");
}

/// A narrow system has little to compute, however many rows there are.
#[test]
fn long_least_squares_are_not_refused() {
    let mut e = evaluator();
    let ones = e.call("ones", &[n(200_000.0), n(1.0)]).unwrap();
    let ramp = e.range(&n(1.0), None, &n(200_000.0)).unwrap();
    let ramp = e.call("transpose", &[ramp]).unwrap();
    let a = e.matrix(&[vec![ones, ramp.clone()]]).unwrap();
    let x = e.binary(B::LeftDivide, &a, &ramp).unwrap();
    let error = e.binary(B::Subtract, &x, &m("0; 1")).unwrap();
    assert!(numbers(&error).iter().all(|x| x.abs() < 1e-9), "{x:?}");
}

#[test]
fn extremes_of_empty_arrays() {
    for name in ["min", "max"] {
        assert_eq!(call(name, &[n(5.0), m("")]).unwrap(), m(""));
        assert!(call(name, &[m("1 2"), m("")]).is_err());
        assert_eq!(call(name, &[hollow(&[3, 0])]).unwrap(), hollow(&[1, 0]));
        assert_eq!(call(name, &[hollow(&[0, 3])]).unwrap(), hollow(&[0, 3]));
        assert_eq!(call(name, &[hollow(&[0, 3]), m(""), n(2.0)]).unwrap(), hollow(&[0, 1]));
    }
    assert_eq!(call("unique", &[hollow(&[1, 0])]).unwrap(), hollow(&[1, 0]));
}

#[test]
fn differences_of_empty_arrays() {
    let along = |rows, columns, dimension| {
        call("diff", &[hollow(&[rows, columns]), n(1.0), n(dimension)]).unwrap()
    };
    assert_eq!(along(0, 3, 2.0), hollow(&[0, 2]));
    assert_eq!(along(3, 0, 1.0), hollow(&[2, 0]));
    assert_eq!(along(0, 3, 1.0), hollow(&[0, 3]));
    assert_eq!(call("diff", &[hollow(&[3, 0]), n(9e15)]).unwrap(), hollow(&[1, 0]));
    assert_eq!(call("diff", &[m("")]).unwrap(), m(""));
}

#[test]
fn empty_values_are_equal_if_their_sizes_are() {
    assert_eq!(call("isequal", &[m(""), c("")]).unwrap(), true.into());
    assert_eq!(call("isequal", &[hollow(&[0, 3]), c("")]).unwrap(), false.into());
    assert_eq!(call("isequal", &[m(""), s("")]).unwrap(), false.into());
}

/// The largest number has no larger neighbour, but a smaller one.
#[test]
fn distance_to_the_neighbour_of_the_largest_number() {
    assert_eq!(call("eps", &[n(f64::MAX)]).unwrap(), n(2.0_f64.powi(971)));
}

#[test]
fn empty_text_is_one_string() {
    let mut e = evaluator();
    let found = e.matrix(&[vec![s("a"), c(""), c("b")]]).unwrap();
    let expected = ["a", "", "b"].map(str::to_owned).to_vec();
    assert_eq!(found, Value::Strings(Array::row(expected)));
    assert_eq!(e.matrix(&[vec![c("a"), c(""), c("b")]]).unwrap(), c("ab"));
}

/// The first power is the matrix itself, whatever it contains.
#[test]
fn first_power_of_a_matrix() {
    let a = m("inf 0; 0 1");
    assert_eq!(evaluator().binary(B::Power, &a, &n(1.0)).unwrap(), a);
}

/// One radian would be a strange step from 0 to 90 degrees.
#[test]
fn ranges_of_scaled_numbers_need_a_step() {
    let mut e = evaluator();
    let problem = e.range(&q("0", "deg"), None, &q("90", "deg")).unwrap_err();
    assert!(problem.message().contains("needs a step"), "{problem}");
    assert!(e.range(&q("0", "deg"), Some(&q("30", "deg")), &q("90", "deg")).is_ok());
    assert!(e.range(&n(1.0), None, &q("3", "rad")).is_ok());
}

#[test]
fn nearly_nan_systems_are_reported() {
    let mut e = evaluator();
    let x = e.binary(B::LeftDivide, &m("nan 1; 1 1"), &m("1; 1")).unwrap();
    assert!(numbers(&x).iter().any(|x| x.is_nan()));
    assert_eq!(e.take_warnings().len(), 1);
}

#[test]
fn impossible_positions_and_dimensions() {
    let mut e = evaluator();
    for dimension in [32, 1 << 40, usize::MAX] {
        assert!(e.concatenate(dimension, &[n(1.0), n(2.0)]).is_err());
    }
    assert_eq!(end(&m("1 2 3"), usize::MAX, 1), n(1.0));
    let large = u32::MAX as usize;
    assert!(Array::<f64>::new(vec![0, large, large, large], vec![]).is_none());
}

/// An array of long texts takes memory for each character.
#[test]
fn copies_of_long_text_are_limited() {
    let mut e = evaluator().with_element_limit(1000);
    let text = s(&"x".repeat(100));
    assert!(e.call("repmat", &[text.clone(), n(3.0)]).is_ok());
    assert!(e.call("repmat", &[text.clone(), n(30.0)]).is_err());
    let ones = e.call("ones", &[n(30.0)]).unwrap();
    assert!(e.index(&text, &[Index::At(ones)]).is_err());
    let row = e.call("repmat", &[text, n(1.0), n(9.0)]).unwrap();
    assert!(e.call("ndgrid", &[row.clone(), row]).is_err());
}

#[test]
fn running_sums_of_temperatures_warn_like_sums() {
    let mut e = evaluator();
    for (name, more) in [("sum", None), ("cumsum", None), ("movsum", Some(n(2.0)))] {
        let arguments: Vec<Value> = std::iter::once(q("10 20", "degC")).chain(more).collect();
        e.call(name, &arguments).unwrap();
        assert_eq!(e.take_warnings().len(), 1, "{name}");
        let arguments: Vec<Value> =
            std::iter::once(dq("10 20", "degC")).chain(arguments[1..].to_vec()).collect();
        e.call(name, &arguments).unwrap();
        assert_eq!(e.take_warnings().len(), 0, "{name}");
    }
}

#[test]
fn a_difference_minus_a_temperature_is_suspicious() {
    let mut e = evaluator();
    e.binary(B::Subtract, &dq("5", "degC"), &q("20", "degC")).unwrap();
    assert_eq!(e.take_warnings()[0].operands()[0].0, 1);
    e.binary(B::Subtract, &q("300", "K"), &q("20", "degC")).unwrap();
    assert_eq!(e.take_warnings().len(), 0);
}

#[test]
fn masks_keep_their_kind() {
    let mut e = evaluator();
    let mask = e.matrix(&[vec![l("1 0"), l("1")]]).unwrap();
    assert_eq!(e.index(&m("5 6 7"), &[Index::At(mask)]).unwrap(), m("5 7"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200_000))]

    /// A range never leaves its bounds and never misses its end.
    #[test]
    fn ranges_stay_inside(
        first in -1e6..1e6_f64,
        step in prop_oneof![1e-3..1e3_f64, Just(0.1), Just(0.01), Just(0.3)],
        count in 0_u32..60,
        down in any::<bool>(),
        exact in any::<bool>(),
    ) {
        let step = if down { -step } else { step };
        let steps = f64::from(count) + if exact { 0.0 } else { 0.5 };
        let last = first + steps * step;
        let range = evaluator().range(&n(first), Some(&n(step)), &n(last)).unwrap();
        let items = numbers(&range);
        prop_assert_eq!(items.len(), count as usize + 1);
        let end = items[items.len() - 1];
        prop_assert!(if down { end >= last } else { end <= last }, "{} {}", end, last);
        if exact {
            prop_assert_eq!(end, last);
        }
    }
}
