//! Every function against results worked out by hand.

mod common;

use std::collections::BTreeSet;
use std::f64::consts::{E, LN_2, PI};

use common::{agree, assert_agree, c, call, dq, evaluator, hollow, l, m, member, nd, q, s};
use rustscape_ir::{BinaryOp, UnaryOp};
use rustscape_lang::value::{
    Lowering, UnitRule, Value, Varying, function, functions, suggest, time_operator,
};

type Case = (&'static str, Vec<Value>, Value);

fn n(value: f64) -> Value {
    value.into()
}

fn creation() -> Vec<Case> {
    vec![
        ("pi", vec![], n(PI)),
        ("inf", vec![], n(f64::INFINITY)),
        ("Inf", vec![m("1 2")], m("inf inf")),
        ("nan", vec![], n(f64::NAN)),
        ("NaN", vec![n(1.0), n(2.0)], m("nan nan")),
        ("eps", vec![], n(2.0_f64.powi(-52))),
        (
            "eps",
            vec![m("1 -8 0")],
            Value::number(rustscape_lang::value::Array::row(vec![
                2.0_f64.powi(-52),
                2.0_f64.powi(-49),
                5e-324,
            ])),
        ),
        ("true", vec![], true.into()),
        ("true", vec![n(1.0), n(2.0)], l("1 1")),
        ("false", vec![], false.into()),
        ("zeros", vec![], n(0.0)),
        ("zeros", vec![n(2.0)], m("0 0; 0 0")),
        ("zeros", vec![m("1 3")], m("0 0 0")),
        ("zeros", vec![n(-2.0), n(3.0)], hollow(&[0, 3])),
        ("ones", vec![n(2.0), n(1.0), n(2.0)], nd(&[2, 1, 2], "1 1 1 1")),
        ("ones", vec![n(1.0), n(2.0), n(1.0), n(1.0)], m("1 1")),
        ("eye", vec![n(2.0)], m("1 0; 0 1")),
        ("eye", vec![n(2.0), n(3.0)], m("1 0 0; 0 1 0")),
        ("linspace", vec![n(0.0), n(1.0), n(5.0)], m("0 0.25 0.5 0.75 1")),
        ("linspace", vec![n(3.0), n(7.0), n(1.0)], n(7.0)),
        ("linspace", vec![q("0", "cm"), q("1", "m"), n(3.0)], q("0 50 100", "cm")),
        ("logspace", vec![n(0.0), n(3.0), n(4.0)], m("1 10 100 1000")),
        ("logspace", vec![n(0.0), n(PI), n(2.0)], m("1 3.141592653589793")),
        ("meshgrid", vec![m("1 2 3"), m("5 6")], m("1 2 3; 1 2 3")),
        ("ndgrid", vec![m("1 2 3"), m("5 6")], m("1 1; 2 2; 3 3")),
    ]
}

fn shapes() -> Vec<Case> {
    vec![
        ("size", vec![m("1 2 3; 4 5 6")], m("2 3")),
        ("size", vec![nd(&[1, 2, 2], "1 2 3 4"), n(3.0)], n(2.0)),
        ("size", vec![m("1 2"), n(4.0)], n(1.0)),
        ("size", vec![c("abc")], m("1 3")),
        ("numel", vec![m("1 2 3; 4 5 6")], n(6.0)),
        ("length", vec![m("1 2 3; 4 5 6")], n(3.0)),
        ("length", vec![hollow(&[0, 5])], n(0.0)),
        ("ndims", vec![n(1.0)], n(2.0)),
        ("ndims", vec![nd(&[1, 1, 2], "1 2")], n(3.0)),
        ("isempty", vec![m("")], true.into()),
        ("isempty", vec![s("")], false.into()),
        ("isempty", vec![c("")], true.into()),
        ("reshape", vec![m("1 2 3; 4 5 6"), n(3.0), n(2.0)], m("1 5; 4 3; 2 6")),
        ("reshape", vec![m("1 2 3 4"), m("2 2")], m("1 3; 2 4")),
        ("reshape", vec![m("1 2 3 4"), m(""), n(1.0)], m("1; 2; 3; 4")),
        ("repmat", vec![m("1 2"), n(2.0)], m("1 2 1 2; 1 2 1 2")),
        ("repmat", vec![m("1; 2"), n(1.0), n(3.0)], m("1 1 1; 2 2 2")),
        ("repmat", vec![m("1 2"), n(0.0), n(1.0)], hollow(&[0, 2])),
        ("cat", vec![n(3.0), m("1 2"), m("3 4")], nd(&[1, 2, 2], "1 2 3 4")),
        ("horzcat", vec![m("1; 2"), m("3 4; 5 6")], m("1 3 4; 2 5 6")),
        ("horzcat", vec![], m("")),
        ("vertcat", vec![m("1 2"), m(""), m("3 4")], m("1 2; 3 4")),
        ("transpose", vec![m("1 2 3; 4 5 6")], m("1 4; 2 5; 3 6")),
        ("fliplr", vec![m("1 2 3; 4 5 6")], m("3 2 1; 6 5 4")),
        ("flipud", vec![m("1 2; 3 4")], m("3 4; 1 2")),
        ("circshift", vec![m("1 2 3 4"), n(1.0)], m("4 1 2 3")),
        ("circshift", vec![m("1 2 3 4"), n(-5.0)], m("2 3 4 1")),
        ("circshift", vec![m("1 2; 3 4; 5 6"), n(1.0)], m("5 6; 1 2; 3 4")),
        ("circshift", vec![m("1 2; 3 4"), n(1.0), n(2.0)], m("2 1; 4 3")),
        ("circshift", vec![m("1 2; 3 4"), m("1 1")], m("4 3; 2 1")),
        ("diag", vec![m("1 2")], m("1 0; 0 2")),
        ("diag", vec![m("1 2"), n(-1.0)], m("0 0 0; 1 0 0; 0 2 0")),
        ("diag", vec![m("1 2 3; 4 5 6")], m("1; 5")),
        ("diag", vec![m("1 2 3; 4 5 6"), n(1.0)], m("2; 6")),
        ("diag", vec![m("1 2; 3 4"), n(9.0)], hollow(&[0, 1])),
    ]
}

fn arithmetic() -> Vec<Case> {
    vec![
        ("plus", vec![m("1 2"), m("10; 20")], m("11 12; 21 22")),
        ("minus", vec![m("5 6"), n(1.0)], m("4 5")),
        ("times", vec![m("1 2"), m("3 4")], m("3 8")),
        ("mtimes", vec![m("1 2; 3 4"), m("5; 6")], m("17; 39")),
        ("rdivide", vec![m("1 0"), m("4 0")], m("0.25 nan")),
        ("ldivide", vec![n(2.0), m("6 8")], m("3 4")),
        ("mrdivide", vec![m("4 6"), n(2.0)], m("2 3")),
        ("mldivide", vec![m("2 0; 0 4"), m("2; 4")], m("1; 1")),
        ("power", vec![m("2 3"), m("3 2")], m("8 9")),
        ("mpower", vec![m("1 1; 0 1"), n(5.0)], m("1 5; 0 1")),
        ("uplus", vec![l("1 0")], m("1 0")),
        ("uminus", vec![m("1 -2")], m("-1 2")),
        ("abs", vec![m("-1 2 -inf")], m("1 2 inf")),
        ("sign", vec![m("-3 0 5 nan")], m("-1 0 1 nan")),
        ("mod", vec![m("-1 5 5.5 -7 7"), m("3 3 2 -3 -3")], m("2 2 1.5 -1 -2")),
        ("mod", vec![m("5 -5 6"), m("0 0 3")], m("5 -5 0")),
        ("rem", vec![m("-1 5 -7 7 1"), m("3 3 -3 -3 0")], m("-1 2 -1 1 nan")),
        ("hypot", vec![m("3 1e200"), m("4 0")], m("5 1e200")),
        ("floor", vec![m("2.5 -2.5 3")], m("2 -3 3")),
        ("ceil", vec![m("2.5 -2.5 3")], m("3 -2 3")),
        ("round", vec![m("0.5 -0.5 2.5 -2.5 2.4 0.49999999999999994")], m("1 -1 3 -3 2 0")),
        ("fix", vec![m("2.7 -2.7")], m("2 -2")),
    ]
}

fn elementary() -> Vec<Case> {
    vec![
        ("sqrt", vec![m("4 2.25 0")], m("2 1.5 0")),
        ("exp", vec![n(1.0)], n(E)),
        ("log", vec![m("1 0")], m("0 -inf")),
        ("log10", vec![m("1000 0.01")], m("3 -2")),
        ("log2", vec![m("8 0.5")], m("3 -1")),
        // Abramowitz and Stegun, table 7.1.
        (
            "erf",
            vec![m("0 0.5 1 -1")],
            m("0 0.5204998778130465 0.8427007929497149 -0.8427007929497149"),
        ),
        ("erfc", vec![m("0 1 3 40")], m("1 0.15729920705028513 2.209049699858544e-5 0")),
        ("sin", vec![n(PI / 6.0)], n(0.5)),
        ("cos", vec![n(PI)], n(-1.0)),
        ("tan", vec![n(PI / 4.0)], n(1.0)),
        ("asin", vec![n(1.0)], n(PI / 2.0)),
        ("acos", vec![n(-1.0)], n(PI)),
        ("atan", vec![n(f64::INFINITY)], n(PI / 2.0)),
        (
            "atan2",
            vec![m("1 0 -1"), m("0 -1 0")],
            Value::number(rustscape_lang::value::Array::row(vec![PI / 2.0, PI, -PI / 2.0])),
        ),
        ("sinh", vec![n(LN_2)], n(0.75)),
        ("cosh", vec![n(LN_2)], n(1.25)),
        ("tanh", vec![n(LN_2)], n(0.6)),
        ("asinh", vec![n(0.75)], n(LN_2)),
        ("acosh", vec![n(1.25)], n(LN_2)),
        ("atanh", vec![n(0.6)], n(LN_2)),
    ]
}

fn conditions() -> Vec<Case> {
    vec![
        ("lt", vec![m("1 2 nan"), n(2.0)], l("1 0 0")),
        ("le", vec![m("1 2 nan"), n(2.0)], l("1 1 0")),
        ("gt", vec![m("3 2 nan"), n(2.0)], l("1 0 0")),
        ("ge", vec![m("3 2 nan"), n(2.0)], l("1 1 0")),
        ("eq", vec![m("1 2 nan"), m("1 3 nan")], l("1 0 0")),
        ("ne", vec![m("1 2 nan"), m("1 3 nan")], l("0 1 1")),
        ("and", vec![m("1 1 0"), m("5 0 0")], l("1 0 0")),
        ("or", vec![m("1 1 0"), m("5 0 0")], l("1 1 0")),
        ("not", vec![m("1 0")], l("0 1")),
        ("any", vec![m("0 0; 0 3")], l("0 1")),
        ("any", vec![m("nan 0")], false.into()),
        ("any", vec![m("")], false.into()),
        ("all", vec![m("1 0; 1 1")], l("1 0")),
        ("all", vec![m("1 0; 1 1"), n(2.0)], l("0; 1")),
        ("all", vec![m("1 0; 1 1"), c("all")], false.into()),
        ("all", vec![m("")], true.into()),
        ("isequal", vec![m("1 2"), m("1 2"), m("1 2")], true.into()),
        ("isequal", vec![m("1 2"), m("1; 2")], false.into()),
        ("isequal", vec![n(f64::NAN), n(f64::NAN)], false.into()),
        ("isequal", vec![l("1"), n(1.0)], true.into()),
        ("isequal", vec![q("1", "m"), q("100", "cm")], true.into()),
        ("isequal", vec![q("1", "m"), q("1", "s")], false.into()),
        ("isequal", vec![c("ab"), s("ab")], true.into()),
        ("isequal", vec![member("mode", "a", 1), member("mode", "b", 1)], true.into()),
        ("strcmp", vec![c("ab"), c("ab")], true.into()),
        ("strcmp", vec![c("ab"), s("AB")], false.into()),
        ("strcmp", vec![c("1"), n(1.0)], false.into()),
        ("checked", vec![q("1 2", "m"), true.into(), c("too long")], q("1 2", "m")),
        ("isfinite", vec![m("1 inf nan")], l("1 0 0")),
        ("isinf", vec![m("1 -inf nan")], l("0 1 0")),
        ("isnan", vec![m("1 inf nan")], l("0 0 1")),
    ]
}

fn reductions() -> Vec<Case> {
    vec![
        ("sum", vec![m("1 2; 3 4")], m("4 6")),
        ("sum", vec![m("1 2; 3 4"), n(2.0)], m("3; 7")),
        ("sum", vec![m("1 2; 3 4"), n(3.0)], m("1 2; 3 4")),
        ("sum", vec![m("1 2; 3 4"), c("all")], n(10.0)),
        ("sum", vec![m("")], n(0.0)),
        ("sum", vec![hollow(&[0, 3])], m("0 0 0")),
        ("sum", vec![hollow(&[1, 0])], n(0.0)),
        ("prod", vec![m("1 2 3 4")], n(24.0)),
        ("prod", vec![m("")], n(1.0)),
        ("mean", vec![m("1 2; 3 5")], m("2 3.5")),
        ("mean", vec![m("")], n(f64::NAN)),
        ("cumsum", vec![m("1 2; 3 4")], m("1 2; 4 6")),
        ("cumsum", vec![m("1 2; 3 4"), n(2.0)], m("1 3; 3 7")),
        ("cumprod", vec![m("1 2 3 4")], m("1 2 6 24")),
        ("movsum", vec![m("1 2 3 4 5"), n(3.0)], m("3 6 9 12 9")),
        ("movsum", vec![m("1 2 3 4 5"), n(2.0)], m("1 3 5 7 9")),
        ("movsum", vec![m("1 2 3 4 5"), m("0 2")], m("6 9 12 9 5")),
        ("movsum", vec![m("1 2; 3 4"), n(9.0), n(2.0)], m("3 3; 7 7")),
        ("diff", vec![m("1 4 9 16")], m("3 5 7")),
        ("diff", vec![m("1 4 9 16"), n(2.0)], m("2 2")),
        ("diff", vec![m("1 2; 4 8")], m("3 6")),
        ("diff", vec![m("1 2; 4 8"), n(2.0)], n(3.0)),
        ("diff", vec![m("1 2; 4 8"), n(1.0), n(2.0)], m("1; 4")),
        ("diff", vec![n(5.0)], m("")),
        ("trapz", vec![m("1 2 3")], n(4.0)),
        ("trapz", vec![m("0 1 3"), m("1 2 4")], n(7.5)),
        ("trapz", vec![m("0 2"), m("1 2; 3 4"), n(2.0)], m("3; 7")),
        ("trapz", vec![n(5.0)], n(0.0)),
    ]
}

fn ordering() -> Vec<Case> {
    vec![
        ("min", vec![m("3 1 2; 4 0 nan")], m("3 0 2")),
        ("min", vec![m("nan nan")], n(f64::NAN)),
        ("min", vec![m("1 nan 5"), m("2 7 nan")], m("1 7 5")),
        ("max", vec![m("3 1; 4 0"), m(""), n(2.0)], m("3; 4")),
        ("max", vec![m("1 5"), n(3.0)], m("3 5")),
        ("max", vec![m("")], m("")),
        ("max", vec![m("1 9; 3 4"), m(""), c("all")], n(9.0)),
        ("sort", vec![m("3 nan 1 2")], m("1 2 3 nan")),
        ("sort", vec![m("3 nan 1 2"), c("descend")], m("nan 3 2 1")),
        ("sort", vec![m("3 1; 2 4"), n(2.0)], m("1 3; 2 4")),
        ("unique", vec![m("3 1 3 2 1")], m("1 2 3")),
        ("unique", vec![m("3 1; 1 nan")], m("1; 3; nan")),
        ("unique", vec![m("nan nan")], m("nan nan")),
        ("find", vec![m("0 5 0 7")], m("2 4")),
        ("find", vec![m("0 1; 1 1")], m("2; 3; 4")),
        ("find", vec![m("0 5 6 7"), n(2.0), c("last")], m("3 4")),
        ("find", vec![m("0 0")], hollow(&[1, 0])),
        ("find", vec![n(0.0)], m("")),
    ]
}

fn algebra() -> Vec<Case> {
    vec![
        ("dot", vec![m("1 2 3"), m("4; 5; 6")], n(32.0)),
        ("dot", vec![m("1 2; 3 4"), m("5 6; 7 8")], m("26 44")),
        ("cross", vec![m("1 2 3"), m("4 5 6")], m("-3 6 -3")),
        ("cross", vec![m("1 0; 0 1; 0 0"), m("0 0; 1 0; 0 1")], m("0 1; 0 0; 1 0")),
        ("norm", vec![m("3 4")], n(5.0)),
        ("norm", vec![m("3 -4"), n(1.0)], n(7.0)),
        ("norm", vec![m("3 -4"), n(f64::INFINITY)], n(4.0)),
        ("norm", vec![m("3 -4"), n(f64::NEG_INFINITY)], n(3.0)),
        ("norm", vec![m("1 2; 3 4"), n(1.0)], n(6.0)),
        ("norm", vec![m("1 2; 3 4"), c("inf")], n(7.0)),
        ("norm", vec![m("1 1; 1 1"), c("fro")], n(2.0)),
        // Singular values of [3 0; 4 5] are the roots of 45 and 5.
        ("norm", vec![m("3 0; 4 5")], n(45_f64.sqrt())),
        ("norm", vec![m("3 0; 0 -7; 0 0")], n(7.0)),
        ("inv", vec![m("4 0; 0 2")], m("0.25 0; 0 0.5")),
        ("inv", vec![m("0 1; 1 0")], m("0 1; 1 0")),
        ("det", vec![m("1 2; 3 4")], n(-2.0)),
        ("det", vec![m("1 2; 2 4")], n(0.0)),
        ("det", vec![m("")], n(1.0)),
        ("trace", vec![m("1 2; 3 4")], n(5.0)),
        ("interp1", vec![m("1 2 4"), m("10 20 40"), m("1 1.5 3 4 5")], m("10 15 30 40 nan")),
        ("interp1", vec![m("4 1 2"), m("40 10 20"), n(3.0)], n(30.0)),
        ("interp1", vec![m("10 20 40"), m("2.5; 1")], m("30; 10")),
        ("interp1", vec![m("1 2"), m("10 20"), m("0 3"), c("linear"), c("extrap")], m("0 30")),
        ("interp1", vec![m("1 2"), m("10 20"), m("0 2"), c("linear"), n(-1.0)], m("-1 20")),
        ("polyval", vec![m("1 2 3"), m("0 1 2")], m("3 6 11")),
        ("polyval", vec![m(""), m("0 1")], m("0 0")),
        // The parabola x^2 through three points; checked loosely below.
        ("polyfit", vec![m("0 2"), m("1 5"), n(1.0)], m("2 1")),
        ("value", vec![q("10", "cm"), c("m")], n(0.1)),
        ("value", vec![q("10", "degC"), c("K")], n(283.15)),
        ("value", vec![q("10", "degC"), c("K"), c("affine")], n(283.15)),
        ("value", vec![q("10", "degC"), c("K"), c("linear")], n(10.0)),
        ("value", vec![dq("10", "degC"), c("K")], n(10.0)),
        ("unit", vec![q("10 20", "cm")], q("1", "cm")),
        ("unit", vec![m("7")], n(1.0)),
        ("double", vec![l("1 0")], m("1 0")),
        ("double", vec![member("mode", "b", 7)], n(7.0)),
        ("logical", vec![m("2 0 -1")], l("1 0 1")),
        ("int32", vec![m("2.5 -2.5 1e10 nan")], m("3 -3 2147483647 0")),
        ("uint32", vec![m("2.5 -2.5 1e10")], m("3 0 4294967295")),
    ]
}

#[test]
fn functions_give_hand_computed_results() {
    let mut seen = BTreeSet::new();
    for cases in [
        creation(),
        shapes(),
        arithmetic(),
        elementary(),
        conditions(),
        reductions(),
        ordering(),
        algebra(),
    ] {
        for (name, arguments, expected) in cases {
            seen.insert(name);
            let found = call(name, &arguments).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(
                agree(&found, &expected, 4e-15),
                "{name}({arguments:?})\nfound {found:?}\nexpected {expected:?}"
            );
        }
    }
    let all: BTreeSet<&str> =
        functions().iter().map(rustscape_lang::value::Function::name).collect();
    assert_eq!(seen, all, "every function has a case");
}

#[test]
fn defaults_for_the_number_of_points() {
    assert_eq!(call("linspace", &[n(0.0), n(1.0)]).unwrap().dims(), [1, 100]);
    assert_eq!(call("logspace", &[n(0.0), n(1.0)]).unwrap().dims(), [1, 50]);
}

#[test]
fn several_results() {
    let mut e = evaluator();
    let mut check = |name: &str, arguments: &[Value], expected: &[Value]| {
        let found = e.call_multiple(name, arguments, expected.len()).unwrap();
        assert_eq!(found, expected, "{name}");
    };
    check("max", &[m("3 7 7")], &[n(7.0), n(2.0)]);
    check("min", &[m("nan 7; 2 9")], &[m("2 7"), m("2 1")]);
    check("size", &[m("1 2 3; 4 5 6")], &[n(2.0), n(3.0)]);
    check("size", &[nd(&[1, 2, 2], "1 2 3 4")], &[n(1.0), n(4.0)]);
    check("sort", &[m("2 1 2")], &[m("1 2 2"), m("2 1 3")]);
    // Equal elements keep their order.
    check("sort", &[m("2 1 2"), c("descend")], &[m("2 2 1"), m("1 3 2")]);
    check("unique", &[m("5 4 5")], &[m("4 5"), m("2; 1"), m("2; 1; 2")]);
    check("find", &[m("0 1; 1 0")], &[m("2; 1"), m("1; 2")]);
    check("meshgrid", &[m("1 2 3"), m("5 6")], &[m("1 2 3; 1 2 3"), m("5 5 5; 6 6 6")]);
    check("meshgrid", &[m("1 2")], &[m("1 2; 1 2"), m("1 1; 2 2")]);
    check("ndgrid", &[m("1 2 3"), m("5 6")], &[m("1 1; 2 2; 3 3"), m("5 6; 5 6; 5 6")]);
    assert!(e.call_multiple("sum", &[n(1.0)], 2).is_err());
    assert!(e.call_multiple("sum", &[n(1.0)], 0).is_err());
    assert!(e.call_multiple("meshgrid", &[n(1.0), n(1.0)], 3).is_err());
    assert!(e.call_multiple("max", &[n(1.0), n(2.0)], 2).is_err());
}

#[test]
fn units_follow_the_operation() {
    for (name, arguments, expected) in [
        ("sum", vec![q("1 2", "cm")], q("3", "cm")),
        ("prod", vec![q("1 2 3", "m")], q("6", "m^3")),
        ("sqrt", vec![q("4", "cm^2")], q("2", "cm")),
        ("abs", vec![q("-3", "V")], q("3", "V")),
        ("sign", vec![q("-3", "V")], n(-1.0)),
        ("min", vec![q("1", "m"), q("50", "cm")], q("0.5", "m")),
        ("mod", vec![q("1", "m"), q("30", "cm")], q("10", "cm")),
        ("hypot", vec![q("3", "m"), q("400", "cm")], q("5", "m")),
        ("atan2", vec![q("1", "m"), q("100", "cm")], n(PI / 4.0)),
        ("sin", vec![q("90", "deg")], n(1.0)),
        ("dot", vec![q("1 2", "N"), q("3 4", "m")], q("11", "J")),
        ("cross", vec![q("1 0 0", "m"), q("0 1 0", "N")], q("0 0 1", "N*m")),
        ("trapz", vec![q("0 1000", "ms"), q("1 3", "W")], q("2", "J")),
        ("det", vec![q("1 0; 0 2", "m")], q("2", "m^2")),
        ("inv", vec![q("2 0; 0 4", "Ohm")], q("0.5 0; 0 0.25", "S")),
        ("norm", vec![q("3 4", "N")], q("5", "N")),
        ("diag", vec![q("1 2", "N")], q("1 0; 0 2", "N")),
        ("interp1", vec![q("0 1", "m"), q("0 10", "V"), q("50", "cm")], q("5", "V")),
        ("polyval", vec![q("1 0", "V"), n(3.0)], q("3", "V")),
        ("polyfit", vec![m("0 1"), q("1 3", "V"), n(1.0)], q("2 1", "V")),
        ("horzcat", vec![q("1", "m"), q("50", "cm")], q("1 0.5", "m")),
        ("numel", vec![q("1 2", "m")], n(2.0)),
        ("double", vec![call("rdivide", &[q("1", "m"), q("2", "cm")]).unwrap()], n(50.0)),
        ("logical", vec![q("2 0", "V")], l("1 0")),
        ("sort", vec![q("30 10", "degC")], q("10 30", "degC")),
        ("mean", vec![q("10 30", "degC")], q("20", "degC")),
        ("max", vec![q("300", "K"), q("30", "degC")], q("30", "degC")),
        ("diff", vec![q("10 30", "degC")], q("20", "K")),
        ("sqrt", vec![q("-273.15", "degC")], q("0", "K^(1/2)")),
    ] {
        let found = call(name, &arguments).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(agree(&found, &expected, 1e-14), "{name}: {found:?}");
    }
}

#[test]
fn unfit_arguments_are_explained() {
    for (name, arguments, expected) in [
        ("sin", vec![q("1", "m")], "argument 1 of `sin` must be dimensionless"),
        ("checked", vec![n(1.0), false.into(), c("too long")], "too long"),
        (
            "checked",
            vec![n(1.0), l("1 1"), c("a")],
            "argument 2 of `checked` must be a single condition",
        ),
        ("floor", vec![q("1.5", "m")], "argument 1 of `floor` must be dimensionless"),
        ("zeros", vec![q("1", "m")], "argument 1 of `zeros` must be dimensionless"),
        ("zeros", vec![n(1.5)], "argument 1 of `zeros` must be a whole number"),
        ("zeros", vec![n(f64::NAN)], "argument 1 of `zeros` must be a whole number"),
        ("max", vec![q("1", "m"), q("1", "s")], "cannot combine `m` and `s`"),
        ("sqrt", vec![n(-1.0)], "`sqrt` of -1 is not a real number"),
        ("log", vec![n(-1.0)], "`log` of -1 is not a real number"),
        ("acos", vec![n(2.0)], "`acos` of 2 is not a real number"),
        ("sum", vec![c("abc")], "expected a number"),
        ("sum", vec![n(1.0), n(0.0)], "argument 2 of `sum` must be a dimension from 1 to 32"),
        ("sum", vec![n(1.0), c("omitnan")], "`sum` does not support the option 'omitnan'"),
        ("sum", vec![], "`sum` takes 1 to 2 arguments, not 0"),
        ("pi", vec![n(1.0)], "`pi` takes no arguments, not 1"),
        (
            "reshape",
            vec![m("1 2 3"), n(2.0), n(2.0)],
            "cannot arrange 3 elements as 2x2; the number of elements must stay the same",
        ),
        (
            "reshape",
            vec![m("1 2 3"), n(2.0), m("")],
            "3 elements cannot be divided evenly among the given sizes",
        ),
        ("reshape", vec![m("1 2"), m(""), m("")], "only one size of `reshape` can be left open"),
        ("inv", vec![m("1 2; 2 4")], "this matrix is singular"),
        ("inv", vec![m("1 2 3")], "argument 1 of `inv` must be a square matrix"),
        ("cross", vec![m("1 2"), m("1 2")], "a cross product needs a dimension of size 3"),
        (
            "interp1",
            vec![m("1 1"), m("1 2"), n(1.0)],
            "the positions of `interp1` must be finite and different",
        ),
        (
            "interp1",
            vec![m("1 2"), m("1 2"), n(1.0), c("spline")],
            "`interp1` does not support the option 'spline'",
        ),
        (
            "polyfit",
            vec![m("1 2"), m("1 2"), n(2.0)],
            "a polynomial of degree 2 needs at least 3 points, not 2",
        ),
        ("value", vec![q("1", "m"), c("s")], "cannot convert between `m` and `s`"),
        (
            "value",
            vec![q("1", "m"), c("parsec")],
            "unknown unit `parsec` at character 1 of the unit",
        ),
        (
            "diag",
            vec![q("1 2", "degC")],
            "a diagonal matrix of temperatures would contain zero kelvin",
        ),
        ("logical", vec![q("1", "degC")], "a temperature is neither true nor false"),
    ] {
        let problem = call(name, &arguments).expect_err(name);
        assert_eq!(problem.message(), expected);
    }
}

#[test]
fn unknown_names_get_a_suggestion() {
    for (name, near) in [
        ("lenght", "length"),
        ("linspce", "linspace"),
        ("Sqrt", "sqrt"),
        ("numle", "numel"),
        ("transpos", "transpose"),
        ("dre", "der"),
    ] {
        assert_eq!(suggest(name), Some(near));
        let problem = call(name, &[]).unwrap_err();
        assert_eq!(problem.message(), format!("`{name}` is not a function that can be used here"));
        assert!(problem.to_string().contains(&format!("did you mean `{near}`?")));
    }
    assert_eq!(suggest("fourier"), None);
    assert_eq!(suggest(&"x".repeat(10_000)), None);
    assert!(call("fourier", &[]).unwrap_err().to_string().contains("docs/language/functions.md"));
}

#[test]
fn time_dependent_names_are_rejected() {
    for name in ["time", "der", "integ", "delay", "edge", "initialevent"] {
        assert!(time_operator(name).is_some());
        let message = call(name, &[n(1.0)]).unwrap_err().to_string();
        assert!(message.contains("depends on time"), "{message}");
    }
    assert!(time_operator("sin").is_none());
    assert!(call("tablelookup", &[]).unwrap_err().to_string().contains("in an equation"));
}

#[test]
fn varying_values_can_be_lowered() {
    let lowering = |name: &str| match function(name).unwrap().varying() {
        Varying::Allowed { lowering, discontinuous, .. } => Some((lowering, discontinuous)),
        Varying::Never => None,
    };
    assert_eq!(lowering("log"), Some((Lowering::Unary(UnaryOp::Ln), false)));
    assert_eq!(lowering("mod"), Some((Lowering::Binary(BinaryOp::Modulo), true)));
    assert_eq!(lowering("sum"), Some((Lowering::Fold(BinaryOp::Add), false)));
    assert_eq!(lowering("numel"), Some((Lowering::Size, false)));
    assert_eq!(lowering("interp1"), None);
    assert_eq!(function("sqrt").unwrap().units(), UnitRule::SquareRoot);
    assert_eq!(function("max").unwrap().arguments(), (1, Some(3)));
    assert_eq!(function("cat").unwrap().arguments(), (1, None));
}

/// Folds and single operations of the engine must agree with the constants.
#[test]
fn lowered_operations_give_the_same_numbers() {
    use rustscape_ir::Number;
    for function in functions() {
        let Varying::Allowed { lowering, .. } = function.varying() else { continue };
        for (x, y) in [(0.25, 0.5), (0.75, -2.0), (-0.5, 2.0)] {
            let (arguments, expected) = match lowering {
                Lowering::Unary(op) => (vec![n(x)], x.unary(op)),
                Lowering::Binary(op) => (vec![n(x), n(y)], x.binary(op, y)),
                Lowering::Fold(op) => (vec![m(&format!("{x} {y}"))], x.binary(op, y)),
                _ => continue,
            };
            let Ok(found) = call(function.name(), &arguments) else {
                assert!(expected.is_nan(), "{} of {x}, {y}", function.name());
                continue;
            };
            let found = call("double", &[found]).unwrap();
            assert_agree(&found, &n(expected));
        }
    }
}

#[test]
fn names_are_unique() {
    let names: BTreeSet<&str> =
        functions().iter().map(rustscape_lang::value::Function::name).collect();
    assert_eq!(names.len(), functions().len());
}
