//! Unit syntax, conversion factors and temperature rules.

use proptest::prelude::*;
use rustscape_units::Temperature::{Absolute, Difference};
use rustscape_units::{Ratio, Registry, Symbol, Temperature, UnitError, UnitExpr};

fn factor(from: &str, to: &str) -> f64 {
    let units = Registry::standard();
    let (from, to) = (units.parse(from).unwrap(), units.parse(to).unwrap());
    from.convert(1.0, &to, Temperature::Difference).unwrap()
}

fn close(actual: f64, expected: f64, relative: f64) -> bool {
    (actual - expected).abs() <= relative * expected.abs()
}

/// Values printed in NIST SP 811 (2008), appendix B, to the digits given there.
#[test]
fn factors_match_published_values() {
    for (from, to, published, digits) in [
        ("lbf", "N", 4.448_222, 7),
        ("psi", "Pa", 6.894_757e3, 7),
        ("hp", "W", 7.456_999e2, 7),
        ("Btu_IT", "J", 1.055_056e3, 7),
        ("slug", "kg", 1.459_390e1, 7),
        ("gal", "m^3", 3.785_412e-3, 7),
        ("gpm", "m^3/s", 6.309_020e-5, 7),
        ("mph", "m/s", 4.4704e-1, 12),
        ("oz", "kg", 2.834_952e-2, 7),
        ("rpm", "rad/s", 1.047_198e-1, 7),
        ("deg", "rad", 1.745_329e-2, 7),
        ("lbf*ft", "N*m", 1.355_818, 7),
        ("atm", "Pa", 1.013_25e5, 12),
        ("kWh", "J", 3.6e6, 12),
        ("cP", "Pa*s", 1e-3, 12),
        ("cSt", "m^2/s", 1e-6, 12),
        ("lm", "cd", 1.0, 12),
        ("lx", "lm/m^2", 1.0, 12),
        ("mi", "km", 1.609_344, 12),
    ] {
        let actual = factor(from, to);
        assert!(close(actual, published, 0.51 * 10_f64.powi(1 - digits)), "{from}: {actual}");
    }
}

#[test]
fn coherent_si_units_agree() {
    for (left, right) in [
        ("kg*m^2/s^3", "W"),
        ("V*A", "W"),
        ("Ohm*F", "s"),
        ("H/Ohm", "s"),
        ("T*m^2", "Wb"),
        ("N*m*rad", "J"),
        ("C*V", "J"),
        ("(kg/s)^(1/2)*(kg*s)^(1/2)", "kg"),
    ] {
        assert_eq!(factor(left, right), 1.0, "{left} and {right}");
    }
}

#[test]
fn small_energies_and_the_powers_of_alternating_currents() {
    for (from, to, wanted) in [
        ("mJ", "J", 1e-3),
        ("mJ", "uJ", 1e3),
        ("uJ", "V*uA*s", 1.0),
        ("VA", "W", 1.0),
        ("kVA", "kV*A", 1.0),
        ("MVA", "kW", 1e3),
        ("var", "VA", 1.0),
        ("kvar", "V*A", 1e3),
        ("Mvar", "kvar", 1e3),
    ] {
        let actual = factor(from, to);
        assert!(close(actual, wanted, 1e-15), "{from} is {actual} {to}");
    }
    // The case tells a million from a thousandth, and a volt-ampere from others.
    for unknown in ["VAR", "Var", "KVA", "kVAr", "va"] {
        assert!(Registry::standard().parse(unknown).is_err(), "{unknown}");
    }
}

#[test]
fn temperatures_convert_as_points_or_intervals() {
    let units = Registry::standard();
    let convert = |value: f64, from: &str, to: &str, kind| {
        units.parse(from).unwrap().convert(value, &units.parse(to).unwrap(), kind).unwrap()
    };

    assert_eq!(convert(25.0, "degC", "K", Absolute), 298.15);
    assert_eq!(convert(25.0, "degC", "K", Difference), 25.0);
    assert!(close(convert(32.0, "degF", "K", Absolute), 273.15, 1e-14));
    assert!(close(convert(212.0, "degF", "degC", Absolute), 100.0, 1e-13));
    assert!(close(convert(9.0, "degF", "K", Difference), 5.0, 1e-14));
    assert!(close(convert(9.0, "degF", "degC", Difference), 5.0, 1e-14));
    assert!(close(convert(-40.0, "degC", "degF", Absolute), -40.0, 1e-12));
    assert!(close(convert(491.67, "degR", "degC", Absolute) + 1.0, 1.0, 1e-12));
}

#[test]
fn offset_units_are_rejected_in_compounds() {
    let units = Registry::standard();
    for source in ["W/degC", "degF*m", "degC^2"] {
        let error = units.parse(source).unwrap_err();
        assert!(error.to_string().contains("deltadeg"), "{source}: {error}");
    }
    assert!(units.parse("W/deltadegC").unwrap().is_commensurate(&units.parse("W/K").unwrap()));
}

#[test]
fn errors_name_the_symbol_and_position() {
    let units = Registry::standard();
    let error = units.parse("kg*furlong").unwrap_err();
    assert_eq!(error, UnitError::Unknown { position: 3, symbol: "furlong".to_owned() });
    for (source, position) in [("", 0), ("m*", 2), ("(m", 2), ("m^x", 2), ("2*m", 0), ("m)", 1)] {
        assert_eq!(units.parse(source).unwrap_err().position(), Some(position), "`{source}`");
    }
    assert!(matches!(units.parse("m^99999999999999999999"), Err(UnitError::Exponent { .. })));
    assert!(matches!(units.parse("(m^9999)^9999"), Err(UnitError::Exponent { .. })));
    assert!(units.parse(&"(".repeat(100_000)).is_err());
}

#[test]
fn cycles_and_angle_are_commensurate_but_flagged() {
    let units = Registry::standard();
    let mixes = |a: &str, b: &str| {
        let (a, b) = (units.parse(a).unwrap(), units.parse(b).unwrap());
        assert!(a.is_commensurate(&b));
        assert_eq!(a.mixes_cycles_and_angle(&b), b.mixes_cycles_and_angle(&a));
        a.mixes_cycles_and_angle(&b)
    };
    assert!(mixes("Hz", "rad/s"));
    assert!(mixes("kHz", "rpm"));
    assert!(!mixes("Hz", "1/s"));
    assert!(!mixes("rad/s", "1/s"));
    assert!(!mixes("rad/s", "deg/s"));
    assert!(!mixes("N*m*rad", "J"));
}

#[test]
fn user_units() {
    let mut units = Registry::standard();
    units.define("smoot", 1.7018, "m").unwrap();
    units.define("smoot", 1.7018, "m").unwrap();
    units.define("smoot_speed", 1.0, "smoot/s").unwrap();
    assert_eq!(units.parse("smoot_speed").unwrap().scale(), 1.7018);
    let conflict = units.define("smoot", 2.0, "m").unwrap_err();
    assert!(conflict.to_string().contains("1.7018 m"), "{conflict}");
    assert!(units.define("V", 1.0, "A").unwrap_err().to_string().contains("W/A"));
    assert!(units.define("2x", 1.0, "m").is_err());
    assert!(units.define("x", 0.0, "m").is_err());
    assert!(units.define("x", 1.0, "degC").is_err());
}

#[test]
fn ratios_are_reduced_and_recognised() {
    assert_eq!(Ratio::new(2, -4), Ratio::new(-1, 2));
    assert_eq!(Ratio::from_f64(1.0 / 3.0), Ratio::new(1, 3));
    assert_eq!(Ratio::from_f64(-2.5), Ratio::new(-5, 2));
    assert_eq!(Ratio::from_f64(0.123_456), None);
    assert_eq!(Ratio::from_f64(f64::NAN), None);
}

fn expression() -> impl Strategy<Value = UnitExpr> {
    let leaf = prop_oneof![
        Just(UnitExpr::One),
        prop::sample::select(vec!["kg", "m", "s", "V", "kOhm", "rad", "psi"])
            .prop_map(|name| UnitExpr::Symbol(Symbol { name: name.to_owned(), position: 0 })),
    ];
    leaf.prop_recursive(5, 32, 2, |inner| {
        prop_oneof![
            (inner.clone(), inner.clone())
                .prop_map(|(a, b)| UnitExpr::Multiply(Box::new(a), Box::new(b))),
            (inner.clone(), inner.clone())
                .prop_map(|(a, b)| UnitExpr::Divide(Box::new(a), Box::new(b))),
            (inner, -3_i64..4, 1_i64..4)
                .prop_map(|(a, n, d)| UnitExpr::Power(Box::new(a), Ratio::new(n, d).unwrap())),
        ]
    })
}

proptest! {
    #[test]
    fn printing_round_trips(unit in expression()) {
        prop_assert_eq!(UnitExpr::parse(&unit.to_string()).unwrap(), unit);
    }

    #[test]
    fn products_are_associative(a in expression(), b in expression(), c in expression()) {
        let units = Registry::standard();
        let left = units.parse(&format!("(({a})*({b}))*({c})"));
        let right = units.parse(&format!("({a})*(({b})*({c}))"));
        // Extreme powers are rejected; both groupings must agree when accepted.
        if let (Ok(left), Ok(right)) = (left, right) {
            prop_assert_eq!(left.dimension(), right.dimension());
            let (x, y) = (left.scale(), right.scale());
            prop_assert!(x == y || close(x, y, 1e-9) || !x.is_normal() || !y.is_normal());
        }
    }

    #[test]
    fn conversion_is_reversible(value in -1e6_f64..1e6) {
        let units = Registry::standard();
        for (from, to) in [("psi", "bar"), ("degF", "degC"), ("mph", "m/s")] {
            let (from, to) = (units.parse(from).unwrap(), units.parse(to).unwrap());
            let there = from.convert(value, &to, Temperature::Absolute).unwrap();
            let back = to.convert(there, &from, Temperature::Absolute).unwrap();
            prop_assert!((back - value).abs() <= 1e-9 * value.abs().max(1.0));
        }
    }

    #[test]
    fn parser_never_panics(source in "[ -~µ]{0,24}") {
        let _ = Registry::standard().parse(&source);
    }
}
