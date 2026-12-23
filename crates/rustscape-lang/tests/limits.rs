//! Large requests are refused at once, and nothing panics.

mod common;

use common::{c, call, evaluator, hollow, l, m, member, nd, q, s};
use proptest::prelude::*;
use rustscape_lang::value::{
    BinaryOperator as B, DEFAULT_ELEMENT_LIMIT, Index, UnaryOperator as U, Value, functions,
};

fn n(value: f64) -> Value {
    value.into()
}

#[test]
fn large_results_are_refused() {
    let big = n(1e9);
    for (name, arguments) in [
        ("zeros", vec![big.clone()]),
        ("ones", vec![n(1e300), n(1e300)]),
        ("zeros", vec![n(1e300), n(0.0)]),
        ("true", vec![big.clone(), n(1.0)]),
        ("eye", vec![big.clone()]),
        ("linspace", vec![n(0.0), n(1.0), big.clone()]),
        ("logspace", vec![n(0.0), n(1.0), big.clone()]),
        ("repmat", vec![m("1 2"), n(1e10)]),
        ("diag", vec![m("1 2"), big.clone()]),
    ] {
        let problem = call(name, &arguments).expect_err(name);
        assert!(problem.message().contains("above the limit of 10000000 elements"), "{problem}");
    }
    let mut e = evaluator();
    assert!(e.range(&n(0.0), None, &big).is_err());
    let line = e.range(&n(1.0), None, &n(5000.0)).unwrap();
    let column = e.unary(U::Transpose, &line).unwrap();
    assert!(e.binary(B::Add, &line, &column).is_err());
    assert!(e.binary(B::Multiply, &column, &line).is_err());
    assert!(e.index(&line, &[Index::At(column.clone()), Index::At(column)]).is_err());
    assert!(
        call("zeros", &[Value::number(rustscape_lang::value::Array::row(vec![1.0; 33]))]).is_err()
    );
}

#[test]
fn the_limit_can_be_changed() {
    assert_eq!(DEFAULT_ELEMENT_LIMIT, 10_000_000);
    let mut e = evaluator().with_element_limit(6);
    assert!(e.call("zeros", &[n(2.0), n(3.0)]).is_ok());
    assert!(e.call("zeros", &[n(1.0), n(7.0)]).is_err());
    assert!(e.concatenate(0, &[m("1 2 3 4"), m("1 2 3 4")]).is_err());
}

/// The result would be small enough, but not the effort.
#[test]
fn long_computations_are_refused() {
    let mut e = evaluator();
    let square = e.call("ones", &[n(2000.0)]).unwrap();
    let line = e.call("ones", &[n(1.0), n(1e6)]).unwrap();
    for (name, arguments) in [
        ("mtimes", vec![square.clone(), square.clone()]),
        ("det", vec![square.clone()]),
        ("inv", vec![square.clone()]),
        ("norm", vec![square.clone()]),
        ("mpower", vec![square.clone(), n(9e15)]),
        ("mldivide", vec![square.clone(), square]),
        ("polyval", vec![line.clone(), line.clone()]),
        ("movsum", vec![line.clone(), n(1e6)]),
        ("diff", vec![line, n(1e6)]),
    ] {
        let problem = e.call(name, &arguments).expect_err(name);
        assert!(problem.message().contains("steps, above the limit"), "{name}: {problem}");
    }
    assert_eq!(e.call("diff", &[m("1 2 3"), n(9e15)]).unwrap(), m(""));
    let one = e.call("mpower", &[m("1 0; 0 1"), n(-9e15)]).unwrap();
    assert_eq!(one, m("1 0; 0 1"));
}

/// Values of all kinds, with everything that might upset a function.
fn awkward() -> impl Strategy<Value = Value> {
    let numbers = prop_oneof![
        Just(0.0),
        Just(-0.0),
        Just(1.0),
        Just(2.0),
        Just(3.0),
        Just(-1.0),
        Just(0.5),
        Just(33.0),
        Just(1e18),
        Just(1e300),
        Just(5e-324),
        Just(f64::NAN),
        Just(f64::INFINITY),
        Just(f64::NEG_INFINITY),
        -10.0..10.0,
    ];
    let shaped = (0_usize..4, 0_usize..4, 1_usize..3)
        .prop_flat_map(move |(r, c, p)| {
            (Just(vec![r, c, p]), prop::collection::vec(numbers.clone(), r * c * p))
        })
        .prop_map(|(dims, items)| {
            Value::number(rustscape_lang::value::Array::new(dims, items).unwrap())
        });
    prop_oneof![
        6 => shaped.clone(),
        2 => shaped.prop_map(|value| evaluator()
            .with_unit(&value, "degC", rustscape_units::Temperature::Absolute)
            .unwrap()),
        8 => prop::sample::select(vec![
            m(""), m("1 2 3"), m("1; 2; 3"), m("4 1; 2 3"), m("0"), m("1"), m("2"),
            l("1 0 1"), l("0"), c("all"), c("descend"), c("last"), c("extrap"), c("inf"), c(""),
            c("K"), s("linear"), s("m"), member("mode", "a", 1), member("phase", "b", -2),
            q("1 2 3", "m"), q("2", "mm"), q("0 1", "deg"), hollow(&[0, 3]), hollow(&[3, 0]),
            nd(&[1, 1, 2], "1 2"), q("1", "Hz"),
        ]),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    fn functions_never_panic(
        which in 0..functions().len(),
        arguments in prop::collection::vec(awkward(), 0..5),
        outputs in 1_usize..4,
    ) {
        let mut e = evaluator().with_element_limit(1000);
        let name = functions()[which].name();
        if let Ok(results) = e.call_multiple(name, &arguments, outputs) {
            prop_assert_eq!(results.len(), outputs);
            for result in &results {
                prop_assert_eq!(result.dims().iter().product::<usize>(), result.len());
            }
            // The same call gives the same result, also if it contains NaN.
            let again = e.call_multiple(name, &arguments, outputs).unwrap();
            prop_assert_eq!(format!("{results:?}"), format!("{again:?}"));
        }
    }

    #[test]
    fn operators_never_panic(a in awkward(), b in awkward(), d in awkward()) {
        let mut e = evaluator().with_element_limit(1000);
        for operator in [
            B::Add, B::Subtract, B::Multiply, B::Divide, B::LeftDivide, B::Power,
            B::ElementMultiply, B::ElementDivide, B::ElementLeftDivide, B::ElementPower, B::Less,
            B::LessEqual, B::Greater, B::GreaterEqual, B::Equal, B::NotEqual, B::And, B::Or,
            B::ShortAnd, B::ShortOr,
        ] {
            let _ = e.binary(operator, &a, &b);
        }
        for operator in [U::Plus, U::Minus, U::Not, U::Transpose] {
            let _ = e.unary(operator, &a);
        }
        let _ = e.condition(&a);
        let _ = e.range(&a, Some(&b), &d);
        let _ = e.range(&a, None, &b);
        let _ = e.matrix(&[vec![a.clone(), b.clone()], vec![d.clone()]]);
        let _ = e.concatenate(2, &[a.clone(), b.clone(), d.clone()]);
        let _ = e.index(&a, &[Index::At(b.clone())]);
        let _ = e.index(&a, &[Index::At(b.clone()), Index::At(d), Index::All]);
        let _ = e.index(&a, &[Index::All, Index::At(b)]);
    }
}
