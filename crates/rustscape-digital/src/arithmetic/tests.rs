use super::*;

fn bits(text: &str) -> Bits {
    Bits::from_letters(text).unwrap()
}

/// The rows and columns are 0, 1, x and z.
fn table(operator: Binary, expected: [&str; 4]) {
    for (a, row) in "01xz".chars().zip(expected) {
        for (b, result) in "01xz".chars().zip(row.chars()) {
            let found = operator.apply(&bits(&a.to_string()), &bits(&b.to_string()));
            assert_eq!(found.to_letters(), result.to_string(), "{operator:?} {a} {b}");
        }
    }
}

/// The tables follow from what each operator means: a result is known if it is
/// the same for both values that an unknown bit can have.
#[test]
fn has_the_truth_tables() {
    table(Binary::And, ["0000", "01xx", "0xxx", "0xxx"]);
    table(Binary::Or, ["01xx", "1111", "x1xx", "x1xx"]);
    table(Binary::Xor, ["01xx", "10xx", "xxxx", "xxxx"]);
    table(Binary::Xnor, ["10xx", "01xx", "xxxx", "xxxx"]);
    table(Binary::Equal, ["10xx", "01xx", "xxxx", "xxxx"]);
    table(Binary::Unequal, ["01xx", "10xx", "xxxx", "xxxx"]);
    table(Binary::Same, ["1000", "0100", "0010", "0001"]);
    table(Binary::Different, ["0111", "1011", "1101", "1110"]);
    table(Binary::MatchZ, ["1001", "0101", "0011", "1111"]);
    table(Binary::MatchX, ["1011", "0111", "1111", "1111"]);
    table(Binary::Both, ["0000", "01xx", "0xxx", "0xxx"]);
    table(Binary::Either, ["01xx", "1111", "x1xx", "x1xx"]);
    for (a, inverted) in [("0", "1"), ("1", "0"), ("x", "x"), ("z", "x")] {
        assert_eq!(Unary::Not.apply(&bits(a)).to_letters(), inverted);
        assert_eq!(Unary::False.apply(&bits(a)).to_letters(), inverted);
    }
}

#[test]
fn reduces() {
    for (text, all, any, odd) in [
        ("000", "0", "0", "0"),
        ("111", "1", "1", "1"),
        ("011", "0", "1", "0"),
        ("1x1", "x", "1", "x"),
        ("0z0", "0", "x", "x"),
        ("0x1", "0", "1", "x"),
    ] {
        let value = bits(text);
        let result = |operator: Unary| operator.apply(&value).to_letters();
        assert_eq!(result(Unary::All), all, "{text}");
        assert_eq!(result(Unary::Any), any, "{text}");
        assert_eq!(result(Unary::Odd), odd, "{text}");
        let not = |text: &str| Unary::Not.apply(&bits(text)).to_letters();
        assert_eq!(result(Unary::NotAll), not(all), "{text}");
        assert_eq!(result(Unary::None), not(any), "{text}");
        assert_eq!(result(Unary::Even), not(odd), "{text}");
    }
}

fn numbers() -> Vec<i128> {
    let mut list = vec![0, 1, -1, 2, -2, 3, 7, -7, 10, 1 << 31, -(1 << 31), 1 << 63, (1 << 64) - 1];
    list.extend([1 << 64, (1 << 64) + 1, -(1 << 90) - 12_345, (1 << 99) - 1, 1 << 98]);
    let mut state = 1_u64;
    for _ in 0..40 {
        let mut next = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            i128::from(state >> 7)
        };
        let shift = (next() % 60).cast_unsigned();
        list.push((next() << 40 ^ next()) >> shift);
    }
    list
}

fn wide(number: i128, width: u32) -> Bits {
    let raw = number.cast_unsigned();
    let sign = if number < 0 { u64::MAX } else { 0 };
    Bits::build(width, |index| {
        [
            match index {
                0 => halves(raw).0,
                1 => halves(raw).1,
                _ => sign,
            },
            0,
        ]
    })
}

/// Compares with the arithmetic of the processor in 100 bits, and 200 to have
/// more than two words.
#[test]
fn calculates_with_many_bits() {
    for a in numbers() {
        for b in numbers() {
            for width in [100, 200] {
                let (left, right) = (wide(a, width), wide(b, width));
                let check = |operator: Binary, result: i128| {
                    let found = operator.apply(&left, &right);
                    assert_eq!(found, wide(result, width), "{a} {operator:?} {b}");
                };
                check(Binary::Add, a + b);
                check(Binary::Subtract, a - b);
                if let Some(product) = a.checked_mul(b) {
                    check(Binary::Multiply, product);
                }
                if b != 0 {
                    check(Binary::Divide { signed: true }, a / b);
                    check(Binary::Remainder { signed: true }, a % b);
                }
                if a >= 0 && b > 0 {
                    check(Binary::Divide { signed: false }, a / b);
                    check(Binary::Remainder { signed: false }, a % b);
                    assert_eq!(
                        Binary::Less { signed: false }.apply(&left, &right),
                        Bits::truth(a < b)
                    );
                }
                let order = Binary::Less { signed: true }.apply(&left, &right);
                assert_eq!(order, Bits::truth(a < b), "{a} < {b}");
                let order = Binary::LessOrEqual { signed: true }.apply(&left, &right);
                assert_eq!(order, Bits::truth(a <= b), "{a} <= {b}");
            }
        }
        let (minus, digits) = decimal(&wide(a, 200), true);
        assert_eq!(format!("{}{digits}", if minus { "-" } else { "" }), a.to_string());
        assert_eq!(
            from_decimal(&a.unsigned_abs().to_string()).unwrap().resize(200, false),
            wide(a.abs(), 200)
        );
        #[expect(clippy::cast_precision_loss)]
        let real = a as f64;
        assert_eq!(to_real(&wide(a, 100), true), real, "{a}");
        #[expect(clippy::cast_possible_truncation)]
        let back = real as i128;
        assert_eq!(from_real(real, 200), wide(back, 200), "{a}");
    }
}

#[test]
fn unknown_operands_and_zero_divisors_give_x() {
    let (one, x, zero) = (bits("0001"), bits("00x0"), bits("0000"));
    for operator in [
        Binary::Add,
        Binary::Multiply,
        Binary::Divide { signed: false },
        Binary::Power { base: false, exponent: false },
        Binary::ShiftLeft,
    ] {
        assert_eq!(operator.apply(&one, &x).to_letters(), "xxxx", "{operator:?}");
    }
    assert_eq!(Binary::Less { signed: false }.apply(&one, &x).to_letters(), "x");
    assert_eq!(Binary::Divide { signed: true }.apply(&one, &zero).to_letters(), "xxxx");
    assert_eq!(Binary::Remainder { signed: true }.apply(&one, &zero).to_letters(), "xxxx");
    // Different known bits decide.
    assert_eq!(Binary::Equal.apply(&bits("1x"), &bits("0x")).to_letters(), "0");
    assert_eq!(Binary::Equal.apply(&bits("1x"), &bits("1x")).to_letters(), "x");
}

#[test]
fn shifts_and_raises() {
    let apply =
        |operator: Binary, a: &str, b: &str| operator.apply(&bits(a), &bits(b)).to_letters();
    assert_eq!(apply(Binary::ShiftLeft, "1x01", "10"), "0100");
    assert_eq!(apply(Binary::ShiftRight, "1x01", "10"), "001x");
    assert_eq!(apply(Binary::ShiftSigned, "1001", "10"), "1110");
    assert_eq!(apply(Binary::ShiftSigned, "x001", "01"), "xx00");
    assert_eq!(apply(Binary::ShiftSigned, "1001", "1000000000"), "1111");
    assert_eq!(apply(Binary::ShiftLeft, "1001", "100"), "0000");
    let power = |a: i64, b: i64| {
        let operator = Binary::Power { base: true, exponent: true };
        operator.apply(&Bits::from_i64(16, a), &Bits::from_i64(8, b)).to_i64()
    };
    for (a, b, result) in [
        (2, 10, Some(1024)),
        (-3, 3, Some(-27)),
        (7, 0, Some(1)),
        (0, 0, Some(1)),
        (0, -1, None),
        (1, -5, Some(1)),
        (-1, -5, Some(-1)),
        (-1, -4, Some(1)),
        (2, -1, Some(0)),
        (-1, 127, Some(-1)),
    ] {
        assert_eq!(power(a, b), result, "{a} ** {b}");
    }
    let long = Binary::Power { base: false, exponent: false };
    let result = long.apply(&bits("0011"), &Bits::filled(40, Bit::One));
    // 3^2 = 9 and 3^4 = 81 = 1 modulo 16, and 2^40 - 1 = 3 modulo 4.
    assert_eq!(result.to_u64(), Some(27 % 16));
}

#[test]
fn counts_and_converts() {
    for (value, result) in [(0, 0), (1, 0), (2, 1), (3, 2), (4, 2), (5, 3), (256, 8), (257, 9)] {
        assert_eq!(clog2(&Bits::from_u64(32, value)).to_u64(), Some(result), "{value}");
    }
    for (value, result) in [(2.5, 3), (-2.5, -3), (0.49, 0), (-0.5, -1), (1e6, 1_000_000)] {
        assert_eq!(from_real(value, 32).to_i64(), Some(result), "{value}");
    }
    assert_eq!(from_real(f64::NAN, 2).to_letters(), "xx");
    assert_eq!(to_real(&bits("1x1"), false), 5.0);
    assert_eq!(from_decimal("12a"), None);
    assert_eq!(from_decimal("9").unwrap().width(), 4);
    assert_eq!(merge(&bits("01xz01"), &bits("01xz10")).to_letters(), "01xxxx");
}
