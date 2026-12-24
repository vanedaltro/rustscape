//! Native code gives what the reference operations of `rustscape_ir` give.
#![allow(clippy::unwrap_used)]

use proptest::prelude::*;
use rustscape_compile::native::{Accelerator, Listing, Operand, Step};
use rustscape_ir::{BinaryOp, Number, UnaryOp};
use rustscape_jit::Jit;

const UNARY: [UnaryOp; 28] = [
    UnaryOp::Quiet,
    UnaryOp::Negate,
    UnaryOp::Not,
    UnaryOp::Abs,
    UnaryOp::Sign,
    UnaryOp::Floor,
    UnaryOp::Ceil,
    UnaryOp::Sqrt,
    UnaryOp::Exp,
    UnaryOp::Ln,
    UnaryOp::Log10,
    UnaryOp::Sin,
    UnaryOp::Cos,
    UnaryOp::Tan,
    UnaryOp::Asin,
    UnaryOp::Acos,
    UnaryOp::Atan,
    UnaryOp::Sinh,
    UnaryOp::Cosh,
    UnaryOp::Tanh,
    UnaryOp::Asinh,
    UnaryOp::Acosh,
    UnaryOp::Atanh,
    UnaryOp::Erf,
    UnaryOp::Erfc,
    // Often again, because conditions take their own way through the translator.
    UnaryOp::Not,
    UnaryOp::Quiet,
    UnaryOp::Not,
];

const BINARY: [BinaryOp; 17] = [
    BinaryOp::Add,
    BinaryOp::Subtract,
    BinaryOp::Multiply,
    BinaryOp::Divide,
    BinaryOp::Power,
    BinaryOp::Atan2,
    BinaryOp::Minimum,
    BinaryOp::Maximum,
    BinaryOp::Modulo,
    BinaryOp::Less,
    BinaryOp::LessEqual,
    BinaryOp::Greater,
    BinaryOp::GreaterEqual,
    BinaryOp::Equal,
    BinaryOp::NotEqual,
    BinaryOp::And,
    BinaryOp::Or,
];

/// Zeros, limits, values that are not finite, and ordinary ones.
const SPECIAL: [f64; 31] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    0.5,
    -0.5,
    2.0,
    -2.0,
    3.0,
    4.0,
    -3.0,
    0.1,
    -7.25,
    1e-300,
    -1e-300,
    1e300,
    -1e300,
    1.4e154,
    1e-155,
    1e103,
    f64::MIN_POSITIVE,
    -f64::MIN_POSITIVE,
    5e-324,
    -5e-324,
    3e-310,
    f64::MAX,
    f64::MIN,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
    std::f64::consts::PI,
];

/// Exponents that native code replaces by multiplications and the like.
const EXPONENTS: [f64; 6] = [-1.0, 0.5, 1.0, 2.0, 3.0, 4.0];

/// How many numbers lie between two. Zeros with different signs are one apart.
fn distance(a: f64, b: f64) -> u64 {
    if a.is_nan() || b.is_nan() {
        return if a.is_nan() && b.is_nan() { 0 } else { u64::MAX };
    }
    let position = |x: f64| {
        let size = (x.abs().to_bits()).cast_signed();
        if x.is_sign_negative() { -1 - size } else { size }
    };
    position(a).abs_diff(position(b))
}

/// The reference for a step.
fn reference(step: &Step, get: impl Fn(Operand) -> f64) -> f64 {
    match step {
        Step::Unary(op, a) => get(*a).unary(*op),
        Step::Binary(op, a, b) => get(*a).binary(*op, get(*b)),
        Step::Select(c, a, b) => get(if get(*c) == 0.0 { *b } else { *a }),
        other => panic!("{other:?} has its own tests"),
    }
}

fn replaced(step: &Step) -> bool {
    matches!(step, Step::Binary(BinaryOp::Power, _, Operand::Constant(b)) if EXPONENTS.contains(b))
}

/// A listing whose results are all of its steps.
fn all(steps: Vec<Step>) -> Listing {
    let count = u32::try_from(steps.len()).unwrap();
    let results = (0..count).map(|k| (Operand::Step(k), k)).collect();
    Listing { tables: Vec::new(), steps, results, scratch: count }
}

fn run(listing: &Listing, given: &[f64]) -> Vec<f64> {
    let native = Jit::new().compile(listing).unwrap();
    let mut memory = vec![f64::NAN; native.room()];
    native.run(&[given], &mut memory, None);
    memory
}

/// Checks each step against the reference with the operands that native code
/// found itself. Returns the largest distance.
fn check(listing: &Listing, given: &[f64]) -> u64 {
    let results = run(listing, given);
    let mut largest = 0;
    for (k, step) in listing.steps.iter().enumerate() {
        let expected = reference(step, |operand| match operand {
            Operand::Given(_, k) => given[k as usize],
            Operand::Place(_) => panic!("not used here"),
            Operand::Constant(value) => value,
            Operand::Step(k) => results[k as usize],
        });
        let off = distance(results[k], expected);
        let limit = if replaced(step) { 4 } else { 0 };
        assert!(off <= limit, "{step:?} gave {:e} instead of {expected:e}", results[k]);
        largest = largest.max(off);
    }
    largest
}

/// Every operation with given numbers and with constants.
fn everything(count: usize) -> Listing {
    let given = |k: usize| Operand::Given(0, u32::try_from(k).unwrap());
    let mut steps = Vec::new();
    for a in 0..count {
        steps.extend(UNARY.iter().map(|op| Step::Unary(*op, given(a))));
        for b in 0..count {
            for op in BINARY {
                steps.push(Step::Binary(op, given(a), given(b)));
            }
        }
    }
    all(steps)
}

#[test]
fn operations_on_special_values_give_the_same_bits() {
    assert_eq!(check(&everything(SPECIAL.len()), &SPECIAL), 0);
}

#[test]
fn constants_give_the_same_bits() {
    let mut steps = Vec::new();
    for a in SPECIAL.map(Operand::Constant) {
        steps.extend(UNARY.iter().map(|op| Step::Unary(*op, a)));
        for (k, b) in (0..).zip(SPECIAL.map(Operand::Constant)) {
            for op in BINARY {
                steps.push(Step::Binary(op, a, b));
                steps.push(Step::Binary(op, a, Operand::Given(0, k)));
                steps.push(Step::Binary(op, Operand::Given(0, k), b));
            }
            steps.push(Step::Select(a, b, Operand::Given(0, 0)));
            steps.push(Step::Select(Operand::Given(0, k), a, b));
        }
    }
    check(&all(steps), &SPECIAL);
}

/// Truths can stay in a form of their own from one step to the next.
#[test]
fn conditions_can_be_used_as_numbers() {
    let mut steps = Vec::new();
    for k in 0..u32::try_from(SPECIAL.len()).unwrap() {
        let x = Operand::Given(0, k);
        let first = u32::try_from(steps.len()).unwrap();
        let step = |k: u32| Operand::Step(first + k);
        steps.extend([
            Step::Binary(BinaryOp::Less, x, Operand::Constant(1.0)),
            Step::Unary(UnaryOp::Not, step(0)),
            Step::Unary(UnaryOp::Quiet, step(1)),
            Step::Binary(BinaryOp::And, step(2), x),
            Step::Binary(BinaryOp::Or, step(3), step(0)),
            Step::Select(step(4), step(3), x),
            Step::Binary(BinaryOp::Add, step(4), step(1)),
            Step::Unary(UnaryOp::Not, x),
            Step::Unary(UnaryOp::Not, step(7)),
            Step::Unary(UnaryOp::Exp, step(8)),
            Step::Select(x, step(8), step(7)),
        ]);
    }
    assert_eq!(check(&all(steps), &SPECIAL), 0);
}

/// A number with any exponent and any digits.
fn any_number() -> impl Strategy<Value = f64> {
    prop_oneof![
        3 => any::<u64>().prop_map(f64::from_bits),
        3 => -10.0..10.0_f64,
        2 => prop::sample::select(SPECIAL.to_vec()),
    ]
}

fn any_operand() -> impl Strategy<Value = (u8, u32, f64)> {
    (0..10_u8, any::<u32>(), any_number())
}

/// Random steps that use each other. `replaced` allows the exponents that native
/// code treats in its own way.
fn any_steps(count: usize, special: bool) -> impl Strategy<Value = Vec<Step>> {
    let one = (0..12_u8, any::<u32>(), any_operand(), any_operand(), any_operand());
    prop::collection::vec(one, 1..count).prop_map(move |list| {
        let mut steps = Vec::new();
        for (index, (kind, which, a, b, c)) in (0..).zip(list) {
            let operand = |(kind, k, value): (u8, u32, f64)| match kind {
                0..2 => Operand::Constant(value),
                2..5 => Operand::Given(0, k % GIVEN),
                _ if index == 0 => Operand::Given(0, k % GIVEN),
                // Mostly recent ones, so that chains become long.
                5..9 => Operand::Step(index - 1 - k % index.min(8)),
                _ => Operand::Step(k % index),
            };
            let (a, b, c) = (operand(a), operand(b), operand(c));
            let which = which as usize;
            let step = match kind {
                0..3 => Step::Unary(UNARY[which % UNARY.len()], a),
                3..5 => Step::Select(a, b, c),
                5 if special => {
                    let exponent = EXPONENTS[which % EXPONENTS.len()];
                    Step::Binary(BinaryOp::Power, a, Operand::Constant(exponent))
                }
                _ => Step::Binary(BINARY[which % BINARY.len()], a, b),
            };
            let skip = !special && replaced(&step);
            steps.push(if skip { Step::Unary(UnaryOp::Negate, a) } else { step });
        }
        steps
    })
}

const GIVEN: u32 = 12;

fn any_given() -> impl Strategy<Value = Vec<f64>> {
    prop::collection::vec(any_number(), GIVEN as usize)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// Every step of a random expression, powers included.
    #[test]
    fn steps_of_random_expressions_agree(steps in any_steps(60, true), given in any_given()) {
        check(&all(steps), &given);
    }

    /// Whole random expressions with only a few results, so that values stay in
    /// registers. Nothing may differ, as only powers with some exponents do.
    #[test]
    fn random_expressions_give_the_same_bits(
        steps in any_steps(200, false),
        given in any_given(),
        picks in prop::collection::vec(any::<u32>(), 1..6),
    ) {
        let mut expected = Vec::new();
        for step in &steps {
            let value = reference(step, |operand| match operand {
                Operand::Given(_, k) => given[k as usize],
                Operand::Constant(value) => value,
                Operand::Step(k) => expected[k as usize],
                Operand::Place(_) => f64::NAN,
            });
            expected.push(value);
        }
        let count = u32::try_from(steps.len()).unwrap();
        let results: Vec<_> =
            picks.iter().zip(0..).map(|(k, place)| (Operand::Step(k % count), place)).collect();
        let scratch = u32::try_from(results.len()).unwrap();
        let listing = Listing { tables: Vec::new(), steps, results, scratch };
        let found = run(&listing, &given);
        for ((k, value), found) in picks.iter().map(|k| k % count).map(|k| (k, expected[k as usize])).zip(&found) {
            prop_assert!(distance(value, *found) == 0, "step {k}: {found:e} instead of {value:e}");
        }
    }

    /// Powers over the whole range of numbers.
    #[test]
    fn replaced_powers_stay_within_four_units(given in prop::collection::vec(any_number(), 200)) {
        let mut steps = Vec::new();
        for k in 0..200 {
            for exponent in EXPONENTS {
                let exponent = Operand::Constant(exponent);
                steps.push(Step::Binary(BinaryOp::Power, Operand::Given(0, k), exponent));
            }
        }
        check(&all(steps), &given);
    }
}

/// Prints how far the replaced powers are off at most, for the documentation:
/// `cargo test -p rustscape-jit --test operations -- --nocapture powers`.
#[test]
fn powers_of_ordinary_numbers() {
    let given: Vec<f64> = (0..20_000).map(|k| 1.0 + f64::from(k) * 1.234_567_8e-4).collect();
    let native = |exponent: f64| {
        let count = u32::try_from(given.len()).unwrap();
        let exponent = Operand::Constant(exponent);
        let steps =
            (0..count).map(|k| Step::Binary(BinaryOp::Power, Operand::Given(0, k), exponent));
        check(&all(steps.collect()), &given)
    };
    println!(
        "units in the last place: {:?}",
        EXPONENTS.map(|exponent| (exponent, native(exponent)))
    );
}
