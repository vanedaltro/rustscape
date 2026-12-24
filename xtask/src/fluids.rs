//! Makes the property tables of the library from published correlations.
//!
//! The tables are the functions below `foundation/two_phase_fluid/media`.
//! `cargo xtask fluids` computes them again and compares.

mod equation;
mod jet;
mod r134a;
mod tables;
mod water;

use std::path::Path;

use tables::Plan;

const DIRECTORY: &str = "crates/rustscape-lang/library/foundation/two_phase_fluid/media";

const PLANS: [Plan; 2] = [
    Plan {
        name: "water",
        title: "Ordinary water",
        sources: &[
            "Thermodynamic properties: IAPWS R6-95(2018). Viscosity: IAPWS R12-08.",
            "Thermal conductivity: IAPWS R15-11. Both without the critical enhancement, so the",
            "conductivity is too low near the critical point: in vapour by up to 1 % at 5 MPa, 9 %",
            "at 12 MPa and 39 % at 20 MPa, and in liquid by up to 9 % at 20 MPa.",
            "The internal energy of the liquid at the triple point is zero.",
        ],
        fluid: water::FLUID,
        pressures: (1e3, 20e6),
        energies: (1e3, 3.6e6),
        start: (280.0, 999.9),
    },
    Plan {
        name: "r134a",
        title: "Refrigerant R134a",
        sources: &[
            "Thermodynamic properties: R. Tillner-Roth and H. D. Baehr, J. Phys. Chem. Ref.",
            "Data 23, 657 (1994). Viscosity: M. L. Huber et al., Ind. Eng. Chem. Res. 42, 3163",
            "(2003). Thermal conductivity: M. O. McLinden et al., Int. J. Refrig. 23, 43 (2000),",
            "without the critical enhancement, so the conductivity is too low near the critical",
            "point: in vapour by up to 3 % at 1 MPa, 11 % at 2.2 MPa and 30 % at 3.5 MPa, and in",
            "liquid by up to 10 % at 3.5 MPa.",
            "The enthalpy of the saturated liquid at 0 degC is 200 kJ/kg.",
        ],
        fluid: r134a::FLUID,
        pressures: (10e3, 3.6e6),
        energies: (100e3, 520e3),
        start: (206.0, 1430.0),
    },
];

/// Writes the files again.
pub fn update() -> Result<(), String> {
    for plan in &PLANS {
        let path = Path::new(DIRECTORY).join(format!("{}.scape", plan.name));
        let text = tables::file(plan)?;
        std::fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(())
}

/// Compares the files with new tables.
pub fn check() -> Result<(), String> {
    for plan in &PLANS {
        let path = Path::new(DIRECTORY).join(format!("{}.scape", plan.name));
        let failed = |e| format!("cannot read {}: {e}", path.display());
        let found = std::fs::read_to_string(&path).map_err(failed)?;
        if let Some(difference) = difference(&found, &tables::file(plan)?) {
            return Err(format!(
                "{}: {difference}; run `cargo xtask fluids update`",
                path.display()
            ));
        }
    }
    Ok(())
}

/// The first difference between two texts, apart from the last digits.
fn difference(found: &str, wanted: &str) -> Option<String> {
    let words = |text: &str| -> Vec<String> {
        let ends = |c: char| c.is_whitespace() || matches!(c, ',' | ';' | '[' | ']' | '{' | '}');
        // Line breaks depend on the number of digits.
        text.split(ends).filter(|word| !matches!(*word, "" | "...")).map(str::to_owned).collect()
    };
    let (found, wanted) = (words(found), words(wanted));
    if found.len() != wanted.len() {
        return Some(format!("it has {} entries instead of {}", found.len(), wanted.len()));
    }
    // Mathematical functions differ in their last digits between systems, which
    // can change how a number is rounded.
    let digits = |text: &str| {
        let mantissa = text.split('e').next().unwrap_or(text);
        mantissa.trim_start_matches(['-', '0', '.']).chars().filter(char::is_ascii_digit).count()
    };
    let same = |a: &str, b: &str| match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(x), Ok(y)) => {
            let tolerance = if digits(a).max(digits(b)) > 5 { 1e-7 } else { 1e-4 };
            (x - y).abs() <= tolerance * y.abs()
        }
        _ => a == b,
    };
    let mut pairs = found.iter().zip(&wanted);
    pairs.find(|(a, b)| !same(a, b)).map(|(a, b)| format!("`{a}` should be `{b}`"))
}

#[cfg(test)]
fn close(found: f64, expected: f64, tolerance: f64) {
    let error = (found / expected - 1.0).abs();
    assert!(error <= tolerance, "{found} instead of {expected}, relative error {error:e}");
}

#[cfg(test)]
mod tests {
    use super::difference;

    #[test]
    fn only_real_differences_count() {
        let text = "x = {[1.23456789, 0.00012346; -3], 'Pa'};";
        assert_eq!(difference("x = {[1.23456788, ...\n 0.00012347; -3], 'Pa'};", text), None);
        for other in ["1.23456989", "0.00012546", "-3.1", "'bar'"] {
            let own = match other {
                "1.23456989" => "1.23456789",
                "0.00012546" => "0.00012346",
                "-3.1" => "-3",
                _ => "'Pa'",
            };
            assert!(difference(&text.replace(own, other), text).is_some(), "{other}");
        }
        assert!(difference("x", text).is_some_and(|text| text.contains("entries")));
    }
}
