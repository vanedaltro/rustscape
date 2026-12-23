//! Functions and operators on values that change during a run agree with the
//! constant evaluator, and with adjustable parameters.

mod support;

use support::models::{component, error, model_of, started};

/// Expressions in `a`, `b` and `c`, with values for these.
const CASES: &[(&str, &str, &str, &str)] = &[
    ("a + b", "[1, 2, 3]", "[10; 20]", "0"),
    ("a - b.*c", "[1, 2; 3, 4]", "[5, 6]", "2"),
    ("a*b", "[1, 2; 3, 4]", "[5; 6]", "0"),
    ("a.'*b", "[1; 2]", "[3; 4]", "0"),
    ("a*b", "3", "[1, 2, 3]", "0"),
    ("a/c + c\\b", "[1, 2; 3, 4]", "[5, 6; 7, 8]", "4"),
    ("a./b + a.\\b", "[1, 2, 4]", "[8; 5]", "0"),
    ("a^2", "[1, 2; 3, 4]", "0", "0"),
    ("a.^b", "[1, 2, 3]", "[2; 0.5]", "0"),
    ("2^c + c^3", "0", "0", "1.5"),
    ("-a + +b", "[1, 2]", "[3, 4]", "0"),
    ("a', ", "[1, 2, 3]", "0", "0"),
    ("(a < 2) + (a <= 2) + (a > 2) + (a >= 2)", "[1, 2, 3]", "0", "0"),
    ("(a > 1 & b > 1) + (a > 1 | b > 1) + ~(a > 1)", "[0, 2, 0, 2]", "[0, 0, 2, 2]", "0"),
    ("(c > 1 && b > 0) + (c > 9 || b > 0)", "0", "1", "2"),
    ("abs(a) + sign(a)", "[-2, 0, 3]", "0", "0"),
    ("sqrt(a) + exp(a) + log(a) + log10(a)", "[0.5, 2]", "0", "0"),
    ("sin(a) + cos(a) + tan(a)", "[0.3, -1.2]", "0", "0"),
    ("asin(a) + acos(a) + atan(a) + atan2(a, c)", "[0.3, -0.4]", "0", "2"),
    ("sinh(a) + cosh(a) + tanh(a)", "[0.3, -1.2]", "0", "0"),
    ("asinh(b) + acosh(a) + atanh(b)", "[1.3, 2]", "[0.2, -0.5]", "0"),
    ("erf(a) + erfc(a)*2", "[-0.4, 0.1, 1.7]", "0", "0"),
    ("floor(a) + 10*ceil(a) + 100*round(a) + 1000*fix(a)", "[-2.5, -0.2, 0.5, 1.7]", "0", "0"),
    ("mod(a, b)", "[-7, 7, 5.5]", "[3, -3, 0]", "0"),
    ("max(a, b) + min(a, c)", "[1, 5, 3]", "[2, 2, 2]", "2"),
    ("max(a) - min(a)", "[1, 5; 3, 2]", "0", "0"),
    ("max(a, [], 2)", "[1, 5; 3, 2]", "0", "0"),
    ("sum(a) + prod(a)", "[1, 5; 3, 2]", "0", "0"),
    ("sum(a, 2)", "[1, 5; 3, 2]", "0", "0"),
    ("sum(a(:))", "[1, 5; 3, 2]", "0", "0"),
    ("cumsum(a)", "[1, 5, 3, 2]", "0", "0"),
    ("diff(a)", "[1, 5, 3, 2]", "0", "0"),
    ("dot(a, b)", "[1, 2, 3]", "[4, 5, 6]", "0"),
    ("cross(a, b)", "[1, 2, 3]", "[4, -5, 6]", "0"),
    ("any(a > 2) + 2*all(a > 0)", "[1, 5, 3, 2]", "0", "0"),
    ("a(2) + a(end)", "[1, 5, 3, 2]", "0", "0"),
    ("a(2, :) + a(1, end)", "[1, 5; 3, 2]", "0", "0"),
    ("a(end:-1:1)", "[1, 5, 3, 2]", "0", "0"),
    ("a(:, [true, false])", "[1, 5; 3, 2]", "0", "0"),
    ("[a, b; c, c, c]", "[1, 5]", "3", "7"),
    ("reshape(a, 2, 2)", "[1, 5, 3, 2]", "0", "0"),
    ("repmat(a, 2, 1)", "[1, 5]", "0", "0"),
    ("numel(a) + size(a, 2)*10", "[1, 5, 3]", "0", "0"),
    ("if c > 1, a else b end", "[1, 5]", "[3, 4]", "2"),
    ("if c > 3, a elseif c > 1, 2*a else b end", "[1, 5]", "[3, 4]", "2"),
    ("let k = a.*b; m = k + c; in m.*k end", "[1, 5]", "[3, 4]", "2"),
    ("a.*true + (c > 1)", "[1, 5]", "0", "2"),
];

#[test]
fn varying_values_agree_with_constants() {
    let mut failures = Vec::new();
    for (expression, a, b, c) in CASES {
        let expression = expression.trim_end_matches(", ");
        let text = component(&format!(
            "parameters
               pa = {a}; pb = {b}; pc = {c};
               expected = let a = {a}; b = {b}; c = {c}; in {expression} end;
             end
             variables
               a = {{value = pa, priority = priority.high}};
               b = {{value = pb, priority = priority.high}};
               c = {{value = pc, priority = priority.high}};
               varying = 0*expected;
               adjustable = 0*expected;
               constant = 0*expected;
             end
             equations
               der(a) == {{0, '1/s'}};
               der(b) == {{0, '1/s'}};
               der(c) == {{0, '1/s'}};
               varying == {expression};
               adjustable == let a = pa; b = pb; c = pc; in {expression} end;
               constant == expected;
             end"
        ));
        let project = support::models::project(&[("m.scape", &text)]);
        let model = match project.model("m", &[]) {
            Ok(model) => model,
            Err(errors) => {
                failures.push(format!("{expression}\n{}", support::models::text(&errors)));
                continue;
            }
        };
        let simulator = started(&model);
        for variable in &model.variables {
            let Some(element) = variable.name.strip_prefix("constant") else { continue };
            let constant = simulator.value(&variable.name).unwrap();
            for other in ["varying", "adjustable"] {
                let found = simulator.value(&format!("{other}{element}")).unwrap();
                if (found - constant).abs() > 1e-9 * constant.abs().max(1.0) {
                    failures
                        .push(format!("{expression}: {other}{element} is {found}, not {constant}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn units_go_through_varying_expressions() {
    let text = component(
        "variables
           v = {value = {2, 'V'}, priority = priority.high};
           i = {value = {500, 'mA'}, priority = priority.high};
           p = {0, 'W'};
           r = {0, 'kOhm'};
           n = 0;
           s = {0, 'V'};
         end
         equations
           der(v) == {0, 'V/s'};
           der(i) == {0, 'A/s'};
           p == v*i;
           r == v/i;
           n == value(v, 'mV');
           s == sqrt(v^2 + {5, 'mV^2'}*0) + {3, 'V'};
         end",
    );
    let model = model_of(&[("m.scape", &text)], "m", &[]);
    let simulator = started(&model);
    let value = |name| simulator.value(name).unwrap();
    for (name, expected) in [("p", 1.0), ("r", 4.0), ("n", 2000.0), ("s", 5.0)] {
        support::models::close(value(name), expected, 1e-9);
    }
}

#[test]
fn functions_that_need_constants_say_so() {
    let varying = |expression: &str| {
        let text = format!(
            "variables
               x = 0; y = 0;
             end
             equations
               der(x) == {{1, '1/s'}};
               y == {expression};
             end"
        );
        error("not-fixed", &text)
    };
    let message = varying("zeros(x)");
    assert!(message.contains("`zeros`") && message.contains("m.scape:7:"), "{message}");
    varying("inv(x)");
    varying("mean([x, 1])");
    varying("sum(1:x)");
}
