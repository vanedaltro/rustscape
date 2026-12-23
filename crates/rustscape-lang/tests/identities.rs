//! Algebraic identities that hold for any numbers.

mod common;

use common::{agree, evaluator};
use proptest::prelude::*;
use rustscape_lang::value::{
    Array, BinaryOperator as B, Evaluator, Index, UnaryOperator as U, Value,
};
use rustscape_units::Temperature;

fn matrix(rows: usize, columns: usize) -> impl Strategy<Value = Value> {
    prop::collection::vec(-100.0..100.0_f64, rows * columns)
        .prop_map(move |items| Value::number(Array::new(vec![rows, columns], items).unwrap()))
}

/// Whole numbers, so that sums and products are exact.
fn whole(rows: usize, columns: usize) -> impl Strategy<Value = Value> {
    prop::collection::vec(-50..50_i32, rows * columns).prop_map(move |items| {
        let items = items.into_iter().map(f64::from).collect();
        Value::number(Array::new(vec![rows, columns], items).unwrap())
    })
}

fn any_shape() -> impl Strategy<Value = Value> {
    (0_usize..5, 0_usize..5).prop_flat_map(|(rows, columns)| whole(rows, columns))
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_quantity().unwrap().values.items().to_vec()
}

fn largest(value: &Value) -> f64 {
    numbers(value).iter().fold(0.0, |largest, x| x.abs().max(largest))
}

struct Short(Evaluator<'static>);

impl Short {
    fn op(&mut self, a: &Value, operator: B, b: &Value) -> Value {
        self.0.binary(operator, a, b).unwrap()
    }

    fn call(&mut self, name: &str, arguments: &[&Value]) -> Value {
        let arguments: Vec<Value> = arguments.iter().map(|value| (*value).clone()).collect();
        self.0.call(name, &arguments).unwrap()
    }

    fn transpose(&mut self, a: &Value) -> Value {
        self.0.unary(U::Transpose, a).unwrap()
    }
}

fn short() -> Short {
    Short(evaluator())
}

proptest! {
    #[test]
    fn products(a in whole(3, 4), b in whole(4, 2), d in whole(2, 3)) {
        let mut e = short();
        let ab = e.op(&a, B::Multiply, &b);
        let bd = e.op(&b, B::Multiply, &d);
        prop_assert_eq!(e.op(&ab, B::Multiply, &d), e.op(&a, B::Multiply, &bd));
        let (at, bt) = (e.transpose(&a), e.transpose(&b));
        let product = e.op(&bt, B::Multiply, &at);
        prop_assert_eq!(e.transpose(&ab), product);
        // The trace does not depend on the order of factors.
        let (abd, dab) = (e.op(&ab, B::Multiply, &d), e.op(&d, B::Multiply, &ab));
        prop_assert_eq!(e.call("trace", &[&abd]), e.call("trace", &[&dab]));
    }

    #[test]
    fn division_solves_the_system(a in matrix(4, 4), b in matrix(4, 2)) {
        let mut e = short();
        // A strong diagonal keeps the system well away from singular.
        let weight = e.op(&e_eye(4), B::Multiply, &500.0.into());
        let a = e.op(&a, B::Add, &weight);
        let x = e.op(&a, B::LeftDivide, &b);
        let back = e.op(&a, B::Multiply, &x);
        let error = e.op(&back, B::Subtract, &b);
        prop_assert!(largest(&error) < 1e-11);
        let (at, bt) = (e.transpose(&a), e.transpose(&b));
        let xt = e.op(&bt, B::Divide, &at);
        prop_assert!(agree(&e.transpose(&x), &xt, 1e-9));
        let inverse = e.call("inv", &[&a]);
        let unit = e.op(&a, B::Multiply, &inverse);
        let error = e.op(&unit, B::Subtract, &e_eye(4));
        prop_assert!(largest(&error) < 1e-12);
        let (da, di) = (e.call("det", &[&a]), e.call("det", &[&inverse]));
        prop_assert!(agree(&e.op(&da, B::Multiply, &di), &1.0.into(), 1e-11));
    }

    #[test]
    fn residual_is_orthogonal_to_the_columns(a in matrix(6, 3), b in matrix(6, 1)) {
        let mut e = short();
        let x = e.op(&a, B::LeftDivide, &b);
        let fit = e.op(&a, B::Multiply, &x);
        let residual = e.op(&fit, B::Subtract, &b);
        let at = e.transpose(&a);
        let along = e.op(&at, B::Multiply, &residual);
        prop_assert!(largest(&along) < 1e-8 * (1.0 + largest(&x)));
    }

    #[test]
    fn powers_add_up(a in whole(3, 3), i in 0..4_i32, j in 0..4_i32) {
        let mut e = short();
        let (left, right) = (e.op(&a, B::Power, &f64::from(i).into()),
                             e.op(&a, B::Power, &f64::from(j).into()));
        let both = e.op(&a, B::Power, &f64::from(i + j).into());
        prop_assert_eq!(e.op(&left, B::Multiply, &right), both);
    }

    #[test]
    fn rearranging_loses_nothing(a in any_shape(), shift in -9..9_i32) {
        let mut e = short();
        let twice = e.transpose(&a);
        prop_assert_eq!(&e.transpose(&twice), &a);
        for name in ["fliplr", "flipud"] {
            let once = e.call(name, &[&a]);
            prop_assert_eq!(&e.call(name, &[&once]), &a);
        }
        let there = e.call("circshift", &[&a, &f64::from(shift).into()]);
        prop_assert_eq!(&e.call("circshift", &[&there, &f64::from(-shift).into()]), &a);
        let sizes = e.call("size", &[&a]);
        let column = e.0.index(&a, &[Index::All]).unwrap();
        prop_assert_eq!(&e.call("reshape", &[&column, &sizes]), &a);
    }

    #[test]
    fn parts_can_be_taken_out_again(a in whole(3, 2), b in whole(3, 4)) {
        let mut e = short();
        let joined = e.0.matrix(&[vec![a.clone(), b.clone()]]).unwrap();
        let mut columns = |from: f64, to: f64| {
            let range = e.0.range(&from.into(), None, &to.into()).unwrap();
            e.0.index(&joined, &[Index::All, Index::At(range)]).unwrap()
        };
        prop_assert_eq!(columns(1.0, 2.0), a);
        prop_assert_eq!(columns(3.0, 6.0), b);
    }

    #[test]
    fn sums_and_differences(a in any_shape(), b in whole(1, 6)) {
        let mut e = short();
        let (rows, columns) = (e.call("sum", &[&a, &1.0.into()]), e.call("sum", &[&a, &2.0.into()]));
        let all = Value::characters("all");
        prop_assert_eq!(e.call("sum", &[&rows, &all]), e.call("sum", &[&columns, &all]));
        let running = e.call("cumsum", &[&b]);
        let steps = e.call("diff", &[&running]);
        prop_assert_eq!(&numbers(&steps)[..], &numbers(&b)[1..]);
    }

    #[test]
    fn remainders(a in -1000..1000_i32, b in prop_oneof![-20..0_i32, 1..20_i32]) {
        let mut e = short();
        let (x, y) = (f64::from(a), f64::from(b));
        let modulus = numbers(&e.call("mod", &[&x.into(), &y.into()]))[0];
        let remainder = numbers(&e.call("rem", &[&x.into(), &y.into()]))[0];
        prop_assert_eq!(modulus, x - y * (x / y).floor());
        prop_assert_eq!(remainder, x - y * (x / y).trunc());
        prop_assert!(modulus.abs() < y.abs() && modulus * y >= 0.0 && remainder * x >= 0.0);
    }

    #[test]
    fn sorting(a in whole(1, 12)) {
        let mut e = short();
        let results = e.0.call_multiple("sort", std::slice::from_ref(&a), 2).unwrap();
        let sorted = numbers(&results[0]);
        prop_assert!(sorted.windows(2).all(|pair| pair[0] <= pair[1]));
        prop_assert_eq!(&e.0.index(&a, &[Index::At(results[1].clone())]).unwrap(), &results[0]);
        let unique = e.0.call_multiple("unique", std::slice::from_ref(&a), 3).unwrap();
        let index = Index::At(unique[2].clone());
        prop_assert_eq!(e.0.index(&unique[0], &[index]).unwrap(), a.clone());
        prop_assert_eq!(e.call("min", &[&a]), sorted[0].into());
        prop_assert_eq!(e.call("max", &[&a]), sorted[11].into());
    }

    #[test]
    fn units_do_not_change_quantities(x in 0.1..100.0_f64, y in 0.1..100.0_f64) {
        let mut e = short();
        let mut with = |value: f64, unit: &str| {
            e.0.with_unit(&value.into(), unit, Temperature::Absolute).unwrap()
        };
        let (a, b, same) = (with(x, "cm"), with(y, "in"), with(x / 100.0, "m"));
        prop_assert!(agree(&a, &same, 1e-14));
        for operator in [B::Add, B::Multiply, B::Divide] {
            let (one, other) = (e.op(&a, operator, &b), e.op(&same, operator, &b));
            prop_assert!(agree(&one, &other, 1e-13));
        }
        let ratio = e.op(&a, B::Divide, &b);
        let back = e.op(&ratio, B::Multiply, &b);
        prop_assert!(agree(&back, &a, 1e-14));
    }

    #[test]
    fn temperatures_shift(t in -200.0..500.0_f64, step in -50.0..50.0_f64) {
        let mut e = short();
        let start = e.0.with_unit(&t.into(), "degF", Temperature::Absolute).unwrap();
        let step = e.0.with_unit(&step.into(), "deltadegC", Temperature::Absolute).unwrap();
        let end = e.op(&start, B::Add, &step);
        let found = e.op(&end, B::Subtract, &start);
        let error = e.op(&found, B::Subtract, &step);
        prop_assert!(largest(&error) < 1e-11);
    }

    #[test]
    fn polynomials_are_recovered(p in whole(1, 4)) {
        let mut e = short();
        let x = e.0.range(&(-3.0).into(), None, &4.0.into()).unwrap();
        let y = e.call("polyval", &[&p, &x]);
        let found = e.call("polyfit", &[&x, &y, &3.0.into()]);
        let error = e.op(&found, B::Subtract, &p);
        prop_assert!(largest(&error) < 1e-10);
        prop_assert!(agree(&e.call("interp1", &[&x, &y, &x]), &y, 0.0));
    }

    #[test]
    fn largest_stretch(a in matrix(3, 3), v in matrix(3, 1)) {
        let mut e = short();
        let (norm, length) = (e.call("norm", &[&a]), e.call("norm", &[&v]));
        let image = e.op(&a, B::Multiply, &v);
        let image = numbers(&e.call("norm", &[&image]))[0];
        prop_assert!(image <= numbers(&norm)[0] * numbers(&length)[0] * (1.0 + 1e-12));
        let at = e.transpose(&a);
        prop_assert!(agree(&e.call("norm", &[&at]), &norm, 1e-12));
        let fro = numbers(&e.call("norm", &[&a, &Value::characters("fro")]))[0];
        prop_assert!(numbers(&norm)[0] <= fro * (1.0 + 1e-12));
    }
}

fn e_eye(size: u32) -> Value {
    evaluator().call("eye", &[f64::from(size).into()]).unwrap()
}
