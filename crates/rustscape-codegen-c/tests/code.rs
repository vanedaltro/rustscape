//! What generated code looks like, and what is refused. No C compiler is needed.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::models::{self, FILTER, MIXED};
use rustscape_codegen_c::{Options, generate, generate_model};
use rustscape_compile::compile;
use rustscape_ir::{ComponentBuilder, Expr, Library};
use rustscape_realtime::{Initial, Settings, prepare};

fn codes(errors: &[rustscape_ir::Diagnostic]) -> Vec<&str> {
    errors.iter().filter_map(|error| error.code.as_deref()).collect()
}

/// Each equation names its component and the line it comes from.
#[test]
fn equations_can_be_traced() {
    let settings = Settings::new(1e-3);
    let model = common::model(MIXED);
    let code = generate_model(&model, &settings, &Initial::default(), &Options::default()).unwrap();
    let line = MIXED.lines().position(|line| line.contains("der(x)*{0.1")).unwrap() + 1;
    let place = format!("mixed.scape:{line}");
    let at = code.source.lines().filter(|line| line.contains(&place)).count();
    assert!(at >= 2, "{place} is in {at} comments");
    // A path that the caller knows is not written.
    let options = Options { root: Some("/work/project".into()), ..Options::default() };
    let same = generate_model(&model, &settings, &Initial::default(), &options).unwrap();
    assert_eq!(code, same);
}

#[test]
fn the_same_model_gives_the_same_code() {
    let one = || {
        let model = common::model(MIXED);
        generate_model(&model, &Settings::new(1e-3), &Initial::default(), &Options::default())
    };
    assert_eq!(one().unwrap(), one().unwrap());
}

#[test]
fn all_that_is_not_supported_is_listed() {
    let text = "component both
  variables
    a = 0;
    b = 0;
    x = {value = 0, priority = priority.high};
  end
  equations
    der(x) == {1, '1/s'};
    a == delay(x, {0.1, 's'});
    b == integ(x, {0.5, 's'})/{1, 's'};
  end
end
";
    let options = Options { name: Some("2 bad".to_owned()), ..Options::default() };
    let settings = Settings::new(1e-3);
    let model = common::model(text);
    let errors = generate_model(&model, &settings, &Initial::default(), &options).unwrap_err();
    let codes = codes(&errors);
    assert_eq!(codes[0], "invalid-c-name");
    assert!(codes[1..].iter().all(|code| *code == "no-fixed-cost") && codes.len() >= 3);
    let messages = common::messages(&errors);
    assert!(messages.contains("delay") && messages.contains("integral"), "{messages}");
}

/// A function of the program around the model, such as one in Python.
#[test]
fn functions_of_the_host_are_named() {
    let mut library = Library::new();
    let host = library.add_host_function("measured_torque", &["1"], "1", &[None]).unwrap();
    let mut c = ComponentBuilder::new(&library, "drive");
    let y = c.variable("y", "1").unwrap();
    let now = Expr::time() / Expr::quantity(1.0, "s");
    c.equation(y, Expr::call(host, vec![now])).unwrap();
    let drive = c.finish().unwrap();
    let drive = library.add(drive);
    let model = library.flatten(drive).unwrap();
    let model = Arc::new(compile(&model, &rustscape_compile::Options::default()).unwrap());
    let settings = Settings::new(0.1);
    let errors =
        generate_model(&model, &settings, &Initial::default(), &Options::default()).unwrap_err();
    assert_eq!(codes(&errors), ["no-fixed-cost"]);
    assert!(common::messages(&errors).contains("`measured_torque`"));
}

#[test]
fn names_follow_from_the_model() {
    let model = common::adjustable(FILTER, &["C"]);
    let plan = prepare(&model, &Settings::new(1e-3), &Initial::default()).unwrap();
    let options = Options { name: Some("low_pass".to_owned()), ..Options::default() };
    let code = generate(&plan, &options).unwrap();
    assert_eq!(code.name, "low_pass");
    assert_eq!(code.inputs, ["low_pass_u_u"]);
    assert_eq!(code.parameters, ["low_pass_p_C"]);
    assert_eq!(code.values.len(), plan.symbols.len());
    assert!(code.values.contains(&"low_pass_v_v".to_owned()));
}

/// Large systems get loops, whose code grows only by data.
#[test]
fn large_systems_get_loops() {
    let code = |sections| {
        let model = common::model(&models::ladder(sections));
        generate_model(&model, &Settings::new(1e-4), &Initial::default(), &Options::default())
            .unwrap()
            .source
    };
    assert!(!code(3).contains("factor_divides["));
    assert!(code(150).contains("factor_divides["));
}
