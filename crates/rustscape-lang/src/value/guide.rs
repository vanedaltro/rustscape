//! The reference page about functions, written from the table of functions.

use std::fmt::Write;

use super::functions::{Function, Group, UnitRule, Varying, functions, time_operators};

const HEAD: &str = "\
# Functions in constant expressions

<!-- Generated from the table in crates/rustscape-lang/src/value/functions/table.rs.
     To update it, run: UPDATE_GUIDE=1 cargo test -p rustscape-lang --test guide -->

Declarations, sizes and the arguments of other constants are computed before a simulation starts. They may use the functions on this page and [functions of your own](reference.md#functions), and no others.

## General rules

- Every value is an array. A single number is an array of size 1x1, and positions count from 1.
- Functions of one number work on each element. Functions of two arrays repeat a dimension of size 1 to fit the other array.
- Functions that combine elements work along `dim`, or along the first dimension whose size is not 1.
- A result that would be complex, such as `sqrt(-1)`, is an error.
- Dividing by a singular matrix is an error. A nearly singular matrix gives a warning. A system that is not square is solved by least squares.
- `int32` and `uint32` round and limit a number, but the result behaves like any other number afterwards.
- A result may have at most 10 million elements unless the host program sets another limit. Longer computations are refused as well.

## Units

The column *Units* says what happens to the units of the arguments:

| Rule | Meaning |
|---|---|
";

const TEMPERATURES: &str = "
Arguments that give a size, dimension, position or count never have a unit.

Units such as `degC` whose zero is not absolute zero follow extra rules. A temperature plus a difference is a temperature, and the difference of two temperatures is a difference. Choosing, ordering and averaging keep the unit. All other operations convert to kelvin first, as equations do. There is a warning where that is probably not what was meant, for example in `2*{20, 'degC'}`.
";

const EQUATIONS: &str = "
## In equations

Functions marked *yes* may also be used on values that change with time. *Jumps* means that the result or its slope can jump, so the solver looks for the moment at which it does. A function marked *planned* belongs to the language, but the engine cannot compute it during a simulation yet.
";

const RULES: [UnitRule; 13] = [
    UnitRule::Ignored,
    UnitRule::Dimensionless,
    UnitRule::Same,
    UnitRule::Common,
    UnitRule::CommonToNumber,
    UnitRule::Product,
    UnitRule::Quotient,
    UnitRule::Power,
    UnitRule::SquareRoot,
    UnitRule::PowerOfCount,
    UnitRule::Inverse,
    UnitRule::Values,
    UnitRule::Named,
];

/// A short name and a description.
fn rule(rule: UnitRule) -> (&'static str, &'static str) {
    match rule {
        UnitRule::Ignored => ("any", "Any unit; the result has none"),
        UnitRule::Dimensionless => ("none", "Arguments and result have no unit"),
        UnitRule::Same => ("same", "The result has the unit of the first argument"),
        UnitRule::Common => {
            ("common", "Arguments are converted to one of their units, which the result has too")
        }
        UnitRule::CommonToNumber => {
            ("common to none", "Arguments are converted to one of their units; the result has none")
        }
        UnitRule::Product => ("product", "Units are multiplied"),
        UnitRule::Quotient => ("quotient", "Units are divided"),
        UnitRule::Power => (
            "power",
            "The unit is raised to the exponent, which has no unit and must be the same simple \
             fraction for all elements unless the base has no unit either",
        ),
        UnitRule::SquareRoot => ("root", "The square root of the unit"),
        UnitRule::PowerOfCount => {
            ("power of count", "The unit to the power of the number of factors")
        }
        UnitRule::Inverse => ("inverse", "One divided by the unit"),
        UnitRule::Values => (
            "values",
            "The result has the unit of the values; positions have no unit, or for `interp1` \
             a common one",
        ),
        UnitRule::Named => ("named", "Converted to the unit that is named; the result has none"),
    }
}

const GROUPS: [(Group, &str); 13] = [
    (Group::Constants, "Constants"),
    (Group::Creation, "Creating arrays"),
    (Group::Shape, "Size and shape"),
    (Group::Arithmetic, "Arithmetic"),
    (Group::Rounding, "Rounding"),
    (Group::Exponential, "Roots, exponentials and logarithms"),
    (Group::Trigonometric, "Trigonometric and hyperbolic functions"),
    (Group::Logic, "Conditions and comparisons"),
    (Group::Reduction, "Sums, products and differences"),
    (Group::Ordering, "Minimum, maximum and order"),
    (Group::LinearAlgebra, "Linear algebra"),
    (Group::Interpolation, "Interpolation and polynomials"),
    (Group::Conversion, "Conversion"),
];

fn in_equations(function: &Function) -> String {
    match function.varying() {
        Varying::Never => "no".to_owned(),
        Varying::Allowed { lowering, discontinuous, restriction } => {
            let mut text = if lowering == super::functions::Lowering::Missing {
                "planned".to_owned()
            } else {
                "yes".to_owned()
            };
            if discontinuous {
                text += ", jumps";
            }
            if let Some(restriction) = restriction {
                text = format!("{text}; {restriction}");
            }
            text
        }
    }
}

/// The text of `docs/language/functions.md`.
#[must_use]
pub fn guide() -> String {
    let mut page = HEAD.to_owned();
    // Writing to a string cannot fail.
    for (name, meaning) in RULES.map(rule) {
        let _ = writeln!(page, "| {name} | {meaning} |");
    }
    page += TEMPERATURES;
    page += EQUATIONS;
    page += "\nThese names depend on time. They are allowed in equations, but not in constant \
             expressions or in the body of a function:\n\n";
    for operator in time_operators() {
        let _ = writeln!(page, "- `{}`: {}", operator.name, operator.summary);
    }
    page += "\nA program that runs a model can declare [functions of its own]\
             (../bindings.md#functions-of-the-program) with other names. They can be used in the \
             same places as `time`. Each argument is one value with the declared unit or one that \
             can be converted.\n";
    for (group, title) in GROUPS {
        let _ = write!(
            page,
            "\n## {title}\n\n| Function | Usage | Result | Units | In equations |\n|---|---|---|---|---|\n"
        );
        for function in functions().iter().filter(|function| function.group() == group) {
            let usage = function.usage().replace('|', "\\|");
            let _ = writeln!(
                page,
                "| `{}` | `{usage}` | {} | {} | {} |",
                function.name(),
                function.summary().replace('|', "\\|"),
                rule(function.units()).0,
                in_equations(function),
            );
        }
    }
    page
}
