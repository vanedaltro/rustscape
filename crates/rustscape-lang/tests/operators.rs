//! Operators, ranges, brackets, subscripts and units.

mod common;

use common::{agree, assert_agree, c, call, dq, evaluator, hollow, l, m, member, nd, q, s};
use rustscape_ir::{Diagnostic, Origin};
use rustscape_lang::value::{
    Array, BinaryOperator as B, Index, Problem, UnaryOperator as U, Value, end,
};
use rustscape_units::{Registry, Temperature};

fn b(left: &Value, operator: B, right: &Value) -> Result<Value, Problem> {
    evaluator().binary(operator, left, right)
}

fn n(value: f64) -> Value {
    value.into()
}

fn message(result: Result<Value, Problem>) -> String {
    result.expect_err("should fail").message().to_owned()
}

#[test]
fn arithmetic_with_expansion() {
    for (left, operator, right, expected) in [
        (m("1 2"), B::Add, m("10; 20"), m("11 12; 21 22")),
        (m("1 2; 3 4"), B::Subtract, m("1 2"), m("0 0; 2 2")),
        (nd(&[1, 1, 2], "1 2"), B::ElementMultiply, m("3 4"), nd(&[1, 2, 2], "3 4 6 8")),
        (hollow(&[0, 3]), B::Add, n(1.0), hollow(&[0, 3])),
        (hollow(&[0, 1]), B::Add, m("1 2"), hollow(&[0, 2])),
        (n(1.0), B::ElementDivide, m("2 4"), m("0.5 0.25")),
        (m("2 4"), B::ElementLeftDivide, n(1.0), m("0.5 0.25")),
        (n(2.0), B::ElementPower, m("1 2 3"), m("2 4 8")),
        (n(2.0), B::Power, n(-1.0), n(0.5)),
        (l("1"), B::Add, l("1"), n(2.0)),
        (member("mode", "b", 3), B::Add, n(1.0), n(4.0)),
        (n(0.0), B::Power, n(0.0), n(1.0)),
    ] {
        let found = b(&left, operator, &right).unwrap();
        assert_eq!(found, expected, "{left:?} {} {right:?}", operator.symbol());
    }
    assert_eq!(message(b(&m("1 2 3"), B::Add, &m("1 2"))), "sizes 1x3 and 1x2 do not match");
    assert_eq!(message(b(&c("a"), B::Add, &n(1.0))), "expected a number");
    let problem = b(&n(-8.0), B::Power, &n(1.0 / 3.0)).unwrap_err();
    assert!(problem.message().contains("complex"));
}

#[test]
fn matrices() {
    let a = m("1 2; 3 4");
    assert_eq!(b(&a, B::Multiply, &m("1 0 1; 0 1 1")).unwrap(), m("1 2 3; 3 4 7"));
    assert_eq!(b(&hollow(&[2, 0]), B::Multiply, &hollow(&[0, 2])).unwrap(), m("0 0; 0 0"));
    assert_eq!(b(&m("1 2"), B::Multiply, &m("3; 4")).unwrap(), n(11.0));
    // x + 2y = 5 and 3x + 4y = 11.
    assert_agree(&b(&a, B::LeftDivide, &m("5; 11")).unwrap(), &m("1; 2"));
    // The same system with rows and columns swapped.
    assert_agree(&b(&m("5 11"), B::Divide, &m("1 3; 2 4")).unwrap(), &m("1 2"));
    // A pivot of zero needs a row exchange.
    assert_eq!(b(&m("0 1; 1 0"), B::LeftDivide, &m("2; 3")).unwrap(), m("3; 2"));
    // The best line through (0, 1), (1, 1) and (2, 4) is 1/2 + 3/2 x.
    let line = b(&m("1 0; 1 1; 1 2"), B::LeftDivide, &m("1; 1; 4")).unwrap();
    assert!(agree(&line, &m("0.5; 1.5"), 1e-13), "{line:?}");
    // One equation, two unknowns: only the larger coefficient is used.
    assert_agree(&b(&m("1 2"), B::LeftDivide, &n(4.0)).unwrap(), &m("0; 2"));
    // Columns that depend on each other.
    let line = b(&m("1 1; 1 1; 1 1"), B::LeftDivide, &m("2; 2; 2")).unwrap();
    assert!(agree(&call("sum", &[line]).unwrap(), &n(2.0), 1e-13));
    assert_agree(&b(&a, B::Power, &n(3.0)).unwrap(), &m("37 54; 81 118"));
    assert_eq!(b(&a, B::Power, &n(0.0)).unwrap(), m("1 0; 0 1"));
    assert!(agree(&b(&a, B::Power, &n(-1.0)).unwrap(), &m("-2 1; 1.5 -0.5"), 1e-13));
    let transposed = evaluator().unary(U::Transpose, &m("1 2 3")).unwrap();
    assert_eq!(transposed, m("1; 2; 3"));
}

#[test]
fn unusable_matrices() {
    let a = m("1 2; 3 4");
    assert_eq!(
        message(b(&a, B::Multiply, &m("1 2 3"))),
        "cannot multiply matrices of sizes 2x2 and 1x3"
    );
    assert_eq!(message(b(&m("1 2; 2 4"), B::LeftDivide, &m("1; 1"))), "this matrix is singular");
    assert_eq!(
        message(b(&a, B::LeftDivide, &m("1 1"))),
        "matrix division needs equal numbers of rows"
    );
    assert!(message(b(&a, B::Power, &n(0.5))).contains("whole number"));
    assert!(message(b(&n(2.0), B::Power, &a)).contains("whole number"));
    assert!(message(b(&m("1 2"), B::Power, &n(2.0))).contains("square"));
    assert!(message(b(&nd(&[1, 1, 2], "1 2"), B::Multiply, &a)).contains("needs matrices"));
    let mut e = evaluator();
    let hilbert = Array::new(
        vec![14, 14],
        (0..196_u32).map(|i| 1.0 / f64::from(i / 14 + i % 14 + 1)).collect(),
    );
    e.call("inv", &[Value::number(hilbert.unwrap())]).unwrap();
    assert!(e.take_warnings()[0].message().contains("nearly singular"));
    assert_eq!(e.take_warnings(), Vec::<Problem>::new());
}

#[test]
fn comparisons_and_logic() {
    for (left, operator, right, expected) in [
        (c("abc"), B::Equal, c("abd"), l("1 1 0")),
        (s("abc"), B::Equal, c("abc"), l("1")),
        (s("abc"), B::NotEqual, s("abd"), l("1")),
        (member("mode", "a", 1), B::Equal, member("mode", "b", 1), l("1")),
        (member("mode", "a", 1), B::Less, member("mode", "b", 2), l("1")),
        (member("mode", "a", 1), B::Equal, n(1.0), l("1")),
        (q("1", "m"), B::Equal, q("100", "cm"), l("1")),
        (q("1", "in"), B::Greater, q("2.5", "cm"), l("1")),
        (q("20", "degC"), B::Less, q("300", "K"), l("1")),
        (m("1 0"), B::And, m("2; 0"), l("1 0; 0 0")),
        (n(0.0), B::Or, l("1 0"), l("1 0")),
        (n(1.0), B::ShortAnd, n(2.0), l("1")),
        (n(0.0), B::ShortOr, l("0"), l("0")),
    ] {
        let found = b(&left, operator, &right).unwrap();
        assert_eq!(found, expected, "{left:?} {} {right:?}", operator.symbol());
    }
    assert!(message(b(&c("abc"), B::Equal, &c("ab"))).contains("do not match"));
    assert!(message(b(&c("abc"), B::Equal, &n(1.0))).contains("cannot compare"));
    assert!(message(b(&s("a"), B::Less, &s("b"))).contains("cannot compare"));
    let other = b(&member("mode", "a", 1), B::Equal, &member("phase", "a", 1));
    assert!(message(other).contains("different enumerations"));
    assert!(message(b(&q("1", "V"), B::Greater, &n(0.0))).contains("cannot compare `V` and `1`"));
    assert!(message(b(&n(f64::NAN), B::And, &n(1.0))).contains("NaN"));
}

#[test]
fn conditions() {
    let mut e = evaluator();
    // The left side decides, so the right side is not needed.
    assert_eq!(e.short_circuit(B::ShortAnd, &n(0.0)).unwrap(), Some(false.into()));
    assert_eq!(e.short_circuit(B::ShortOr, &n(3.0)).unwrap(), Some(true.into()));
    assert_eq!(e.short_circuit(B::ShortAnd, &n(1.0)).unwrap(), None);
    assert_eq!(e.short_circuit(B::Add, &n(1.0)).unwrap(), None);
    assert!(e.short_circuit(B::ShortAnd, &m("1 1")).is_err());
    assert!(e.short_circuit(B::ShortOr, &m("")).is_err());
    assert!(e.condition(&m("1 2")).unwrap());
    assert!(!e.condition(&m("1 0")).unwrap());
    assert!(!e.condition(&m("")).unwrap());
    assert!(e.condition(&c("yes")).is_err());
}

#[test]
fn ranges() {
    let mut e = evaluator();
    let mut range = |first: &Value, step: Option<&Value>, last: &Value| e.range(first, step, last);
    assert_eq!(range(&n(1.0), None, &n(4.0)).unwrap(), m("1 2 3 4"));
    assert_eq!(range(&n(1.0), None, &n(3.9)).unwrap(), m("1 2 3"));
    assert_eq!(range(&n(5.0), Some(&n(-2.0)), &n(0.0)).unwrap(), m("5 3 1"));
    assert_eq!(range(&n(2.0), None, &n(1.0)).unwrap(), hollow(&[1, 0]));
    assert_eq!(range(&n(1.0), Some(&n(0.0)), &n(2.0)).unwrap(), hollow(&[1, 0]));
    assert_eq!(range(&n(3.0), None, &n(3.0)).unwrap(), n(3.0));
    // 0.3 / 0.1 is a little less than 3.
    let tenths = range(&n(0.0), Some(&n(0.1)), &n(0.3)).unwrap();
    assert_agree(&tenths, &m("0 0.1 0.2 0.3"));
    let lengths = range(&q("0", "cm"), Some(&q("5", "mm")), &q("0.01", "m")).unwrap();
    assert_eq!(lengths, q("0 0.5 1", "cm"));
    let temperatures = range(&q("20", "degC"), Some(&q("5", "K")), &q("30", "degC")).unwrap();
    assert_eq!(temperatures, q("20 25 30", "degC"));
    assert!(message(range(&q("1", "m"), None, &q("3", "m"))).contains("needs a step"));
    assert!(message(range(&q("1", "m"), None, &n(3.0))).contains("cannot make a range"));
    assert!(message(range(&n(1.0), None, &n(f64::INFINITY))).contains("finite"));
    assert!(message(range(&m("1 2"), None, &n(3.0))).contains("single"));
    assert!(message(range(&n(0.0), Some(&n(1e-300)), &n(1e300))).contains("than can be counted"));
}

/// Every step from 1/1 to 1/200 reaches the end exactly.
#[test]
fn range_length_does_not_depend_on_rounding() {
    let mut e = evaluator();
    for parts in 1..=200_u32 {
        let step = 1.0 / f64::from(parts);
        for start in [0.0, 1.0, -7.0, 1000.0] {
            let range = e.range(&n(start), Some(&n(step)), &n(start + 1.0)).unwrap();
            assert_eq!(range.len(), parts as usize + 1, "{start}, {parts}");
            let last = range.as_quantity().unwrap().values.items().last().copied();
            assert_eq!(last, Some(start + 1.0));
        }
    }
}

#[test]
fn brackets() {
    let mut e = evaluator();
    let found = e.matrix(&[vec![m("1 2"), n(3.0)], vec![m("4 5 6")]]).unwrap();
    assert_eq!(found, m("1 2 3; 4 5 6"));
    assert_eq!(e.matrix(&[]).unwrap(), m(""));
    assert_eq!(e.matrix(&[vec![m(""), n(1.0)], vec![]]).unwrap(), n(1.0));
    assert_eq!(e.matrix(&[vec![c("ab"), c("cd")]]).unwrap(), c("abcd"));
    let text = e.matrix(&[vec![s("ab"), c("cd")]]).unwrap();
    assert_eq!(text, Value::Strings(Array::row(vec!["ab".to_owned(), "cd".to_owned()])));
    assert_eq!(e.matrix(&[vec![l("1"), l("0")]]).unwrap(), l("1 0"));
    assert_eq!(e.matrix(&[vec![l("1"), n(2.0)]]).unwrap(), m("1 2"));
    let mixed = e.matrix(&[vec![q("1", "m")], vec![q("5", "cm")]]).unwrap();
    assert_agree(&mixed, &q("1; 0.05", "m"));
    let pages = e.concatenate(2, &[m("1 2"), m("3 4")]).unwrap();
    assert_eq!(pages, nd(&[1, 2, 2], "1 2 3 4"));

    let problem = e.matrix(&[vec![n(1.0), n(2.0)], vec![n(3.0)]]).unwrap_err();
    assert_eq!(problem.message(), "parts of this array have different columns");
    assert_eq!(problem.operands(), [(0, "is 1x2".to_owned()), (2, "is 1x1".to_owned())]);
    let problem = e.matrix(&[vec![n(1.0)], vec![n(2.0), m("1; 2")]]).unwrap_err();
    assert_eq!(problem.operands()[1].0, 2);
    let problem = e.matrix(&[vec![q("1", "m"), n(2.0)]]).unwrap_err();
    assert!(problem.to_string().contains("help: give the number a unit, as in `{1, 'm'}`"));
    assert!(message(e.matrix(&[vec![n(1.0), c("a")]])).contains("different kinds"));
    let members = [member("mode", "a", 1), member("phase", "a", 1)];
    assert!(message(e.matrix(&[members.to_vec()])).contains("different kinds"));
    let kelvin = [q("20", "degC"), dq("20", "degC")];
    assert!(message(e.concatenate(0, &kelvin)).contains("temperature difference"));
}

#[test]
fn subscripts() {
    let mut e = evaluator();
    let at = |text: &str| Index::At(m(text));
    let a = m("1 2 3; 4 5 6");
    for (subscripts, expected) in [
        (vec![at("2"), at("3")], n(6.0)),
        (vec![at("2"), Index::All], m("4 5 6")),
        (vec![Index::All, at("3 1")], m("3 1; 6 4")),
        (vec![at("2 2"), at("1")], m("4; 4")),
        (vec![at("4")], n(5.0)),
        (vec![at("1 6")], m("1 6")),
        (vec![at("1 2; 3 4")], m("1 4; 2 5")),
        (vec![Index::All], m("1; 4; 2; 5; 3; 6")),
        (vec![at("")], m("")),
        (vec![at("2"), at("1"), at("1")], n(4.0)),
        (vec![Index::At(l("0 1")), Index::All], m("4 5 6")),
        (vec![Index::At(l("1 0 0; 0 0 1"))], m("1; 6")),
        (vec![Index::All, at("")], hollow(&[2, 0])),
        (vec![], a.clone()),
    ] {
        assert_eq!(e.index(&a, &subscripts).unwrap(), expected, "{subscripts:?}");
    }
    // A vector keeps its orientation, a scalar takes that of the subscript.
    assert_eq!(e.index(&m("5 6 7"), &[at("3; 1")]).unwrap(), m("7 5"));
    assert_eq!(e.index(&m("5; 6; 7"), &[at("3 1")]).unwrap(), m("7; 5"));
    assert_eq!(e.index(&m("5 6 7"), &[Index::At(l("1; 0; 1"))]).unwrap(), m("5 7"));
    assert_eq!(e.index(&n(5.0), &[at("1; 1")]).unwrap(), m("5; 5"));
    assert_eq!(e.index(&q("5 6", "V"), &[at("2")]).unwrap(), q("6", "V"));
    assert_eq!(e.index(&c("abc"), &[at("3 2")]).unwrap(), c("cb"));
    // The last subscript covers the remaining dimensions.
    let cube = nd(&[2, 2, 2], "1 2 3 4 5 6 7 8");
    assert_eq!(e.index(&cube, &[at("1"), at("4")]).unwrap(), n(7.0));
    assert_eq!(end(&cube, 1, 2), n(4.0));
    assert_eq!(end(&cube, 0, 1), n(8.0));
    assert_eq!(end(&cube, 2, 3), n(2.0));
    assert_eq!(end(&cube, 3, 4), n(1.0));

    let mut fail = |subscripts: &[Index]| e.index(&a, subscripts).unwrap_err();
    let problem = fail(&[at("1"), at("4")]);
    assert_eq!(problem.message(), "index 4 is out of range: dimension 2 has size 3");
    assert_eq!(problem.operands()[1].0, 2);
    assert_eq!(fail(&[at("7")]).message(), "index 7 is out of range: the array has 6 elements");
    assert!(fail(&[at("0")]).to_string().contains("the first element has index 1"));
    assert_eq!(fail(&[at("1.5")]).message(), "1.5 is not an index");
    assert_eq!(fail(&[at("-1")]).message(), "-1 is not an index");
    assert_eq!(fail(&[at("nan")]).message(), "NaN is not an index");
    assert!(fail(&[Index::At(q("1", "m"))]).message().contains("without a unit"));
    assert!(fail(&[Index::At(c("a"))]).message().contains("must be a number"));
    assert!(fail(&[Index::At(l("0 0 1")), Index::All]).message().contains("index 3"));
}

#[test]
fn units() {
    for (left, operator, right, expected) in [
        // The coarser unit is kept.
        (q("2.2", "cm"), B::Add, q("2", "mm"), q("2.4", "cm")),
        (q("2", "mm"), B::Subtract, q("2.2", "cm"), q("-2", "cm")),
        (q("2", "N"), B::Multiply, q("3", "m"), q("6", "J")),
        (n(2.0), B::Multiply, q("3", "cm"), q("6", "cm")),
        (q("6", "V"), B::Divide, q("3", "mA"), q("2", "kOhm")),
        (n(1.0), B::Divide, q("2", "s"), q("0.5", "Hz")),
        (q("4", "m"), B::LeftDivide, q("8", "J"), q("2", "N")),
        (q("3", "cm"), B::Power, n(2.0), q("9", "cm^2")),
        (q("4", "m^2"), B::ElementPower, n(0.5), q("2", "m")),
        (q("2 3", "m"), B::ElementPower, n(2.0), q("4 9", "m^2")),
        (q("1 2; 3 4", "m"), B::Multiply, q("1; 1", "N"), q("3; 7", "J")),
        (q("2 0; 0 4", "Ohm"), B::LeftDivide, q("2; 4", "V"), q("1; 1", "A")),
        (q("1 1; 0 1", "s"), B::Power, n(2.0), q("1 2; 0 1", "s^2")),
    ] {
        let found = b(&left, operator, &right).unwrap();
        assert!(agree(&found, &expected, 1e-14), "{left:?} {} {right:?}", operator.symbol());
    }
    // Numbers in the same unit divide without rounding.
    assert_eq!(b(&q("3", "mm"), B::Divide, &q("1", "mm")).unwrap(), n(3.0));
    let problem = b(&q("1", "m"), B::Add, &q("1", "s")).unwrap_err();
    assert_eq!(problem.message(), "cannot add `m` and `s`");
    assert_eq!(message(b(&n(2.0), B::Power, &q("1", "m"))), "an exponent must be dimensionless");
    assert!(message(b(&q("2", "m"), B::ElementPower, &m("1 2"))).contains("different units"));
    assert!(message(b(&q("2", "m"), B::Power, &n(1.023))).contains("simple fraction"));
}

#[test]
fn giving_and_removing_units() {
    let mut e = evaluator();
    assert_eq!(e.with_unit(&n(5.0), "1", Temperature::Absolute).unwrap(), {
        let one = Registry::standard().parse("1").unwrap();
        Value::quantity(Array::scalar(5.0), one)
    });
    let again = e.with_unit(&q("1", "m"), "m", Temperature::Absolute);
    assert!(message(again).contains("only a pure number"));
    let unknown = e.with_unit(&n(1.0), "furlong", Temperature::Absolute);
    assert!(message(unknown).contains("unknown unit `furlong`"));
    let ratio = b(&q("1", "m"), B::Divide, &q("1", "cm")).unwrap();
    let speed = e.with_unit(&ratio, "m/s", Temperature::Absolute).unwrap();
    assert_agree(&speed, &q("100", "m/s"));
}

#[test]
fn temperatures() {
    let (warm, cold) = (q("30", "degC"), q("20", "degC"));
    let mut e = evaluator();
    let mut b = |left: &Value, operator: B, right: &Value| {
        let result = e.binary(operator, left, right).unwrap();
        (result, e.take_warnings().len())
    };
    // Differences and points.
    assert_eq!(b(&warm, B::Subtract, &cold), (dq("10", "degC"), 0));
    assert_eq!(b(&cold, B::Add, &q("9", "deltadegF")).0, q("25", "degC"));
    assert_eq!(b(&q("5", "K"), B::Add, &cold), (q("25", "degC"), 0));
    assert_eq!(b(&cold, B::Add, &dq("5", "degC")), (q("25", "degC"), 0));
    assert_eq!(b(&cold, B::Subtract, &q("5", "K")), (q("15", "degC"), 0));
    let (difference, _) = b(&q("300", "K"), B::Subtract, &q("26.85", "degC"));
    assert!((difference.as_quantity().unwrap().to_si().items()[0]).abs() < 1e-10);
    // A heat flow uses the absolute temperature.
    let (flow, warnings) = b(&cold, B::Multiply, &q("2", "W/K"));
    assert_agree(&flow, &q("586.3", "W"));
    assert_eq!(warnings, 0);
    // Probably a mistake, but well defined.
    let (sum, warnings) = b(&cold, B::Add, &warm);
    assert_agree(&sum, &q("596.3", "K"));
    assert_eq!(warnings, 1);
    let (double, warnings) = b(&n(2.0), B::Multiply, &cold);
    assert_agree(&double, &q("586.3", "K"));
    assert_eq!(warnings, 1);
    let (scaled, warnings) = b(&n(2.0), B::Multiply, &dq("20", "degC"));
    assert_agree(&scaled, &q("40", "K"));
    assert_eq!(warnings, 0);
    assert!(message(e.binary(B::Less, &cold, &dq("1", "degC"))).contains("difference"));
}

#[test]
fn cycles_and_angle() {
    let mut e = evaluator();
    let speed = q("50", "rad/s");
    e.binary(B::Add, &q("50", "Hz"), &speed).unwrap();
    assert!(e.take_warnings()[0].message().contains("factor of 2*pi"));
    // Multiplying by 2*pi is the remedy, so there is nothing to warn about.
    let angular = e.binary(B::Multiply, &n(std::f64::consts::TAU), &q("50", "Hz")).unwrap();
    e.binary(B::Add, &angular, &speed).unwrap();
    assert_eq!(e.take_warnings(), Vec::<Problem>::new());
}

#[test]
fn problems_point_at_operands() {
    let place = |column| Origin::Source { file: "tank.scape".into(), line: 3, column };
    let problem = b(&q("1", "m"), B::Add, &q("1", "s")).unwrap_err();
    let diagnostic = problem.clone().locate(&place(1), &[place(5), place(9)]);
    assert_eq!(
        diagnostic.to_string(),
        "error: cannot add `m` and `s`\n  tank.scape:3:5: has unit m\n  tank.scape:3:9: has unit s"
    );
    // Without places for the operands, the whole operation is shown.
    assert_eq!(problem.clone().locate(&place(1), &[]).labels[0].0, place(1));
    assert_eq!(Diagnostic::from(problem).labels, []);
    let unknown = call("sine", &[]).unwrap_err().locate(&place(2), &[]);
    assert_eq!(unknown.labels, [(place(2), "here".to_owned())]);
}

#[test]
fn values_describe_themselves() {
    for (value, text) in [
        (n(1.0), "a number"),
        (q("1", "m"), "a number with unit m"),
        (q("1 2", "m"), "a 1x2 array of numbers with unit m"),
        (dq("1", "degC"), "a number with unit degC (difference)"),
        (l("1 0"), "a 1x2 array of truth values"),
        (c("abc"), "text"),
        (s("abc"), "text"),
        (member("mode", "a", 1), "a member of `mode`"),
        (m(""), "a 0x0 array of numbers"),
    ] {
        assert_eq!(value.describe(), text);
    }
    assert_eq!(c("abc").as_text().as_deref(), Some("abc"));
    assert_eq!(c("").as_text().as_deref(), Some(""));
    assert_eq!(n(1.0).as_text(), None);
    assert!(Array::new(vec![2, 2], vec![0; 3]).is_none());
    assert!(Array::new(vec![usize::MAX, 2], vec![0; 3]).is_none());
    assert!(Array::<f64>::new(vec![usize::MAX, 0], vec![]).is_none());
}
