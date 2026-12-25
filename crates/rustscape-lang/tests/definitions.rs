//! Functions and enumerations that users define.

mod support;

use support::models::*;

/// Builds a component `m` from sections, followed by local definitions.
fn with_local(sections: &str, definitions: &str) -> String {
    format!("{}\n{definitions}", component(sections))
}

fn function(name: &str, inputs: &str, body: &str) -> String {
    format!("function y = {name}({inputs})\n definitions\n {body}\n end\nend\n")
}

#[track_caller]
fn y(files: &[(&str, &str)], time: f64) -> f64 {
    values(&model_of(files, "m", &[]), time, &["y"])[0]
}

#[test]
fn a_function_works_for_constants_and_equations() {
    let main = component(
        "parameters
           a = {3, 'm'};
           area = tools.squared(a);
           n = tools.squared(2);
         end
         variables
           v = zeros(1, n);
           y = {0, 'm^2'};
         end
         equations
           v == tools.squared([1, 2, 3, 4]);
           y == tools.squared({1, 'm/s'}*time) + area;
         end",
    );
    let squared = function("squared", "x", "y = x.*x;");
    let files = [("m.scape", main.as_str()), ("tools/squared.scape", &squared)];
    let model = model_of(&files, "m", &[]);
    let found = values(&model, 2.0, &["y", "v(4)"]);
    close(found[0], 13.0, 1e-9);
    assert_eq!(found[1], 16.0);
    // `a` stays adjustable, and with it what is computed from it.
    let changed = model_of(&files, "m", &[("a", "1 m")]);
    close(values(&changed, 2.0, &["y"])[0], 5.0, 1e-9);
    assert!(!model.parameters.iter().find(|p| p.name == "a").unwrap().structural);
}

#[test]
fn imported_and_local_functions_are_found() {
    let main = with_local(
        "variables
           y = 0;
         end
         equations
           y == half(100) + third(90) + max(1);
         end",
        // A local function hides others, also a built-in one.
        &(function("third", "x", "y = x/3;") + &function("max", "x", "y = 1000*third(x)*3;")),
    );
    let main = format!("import tools.half;\nimport tools.*;\n{main}");
    let files = [
        ("m.scape", main.as_str()),
        ("tools/half.scape", &function("half", "x", "y = x/2;")),
        ("tools/third.scape", &function("third", "x", "y = 0;")),
    ];
    assert_eq!(y(&files, 0.0), 1080.0);
}

#[test]
fn several_results_and_intermediate_names() {
    let polar = "function [r, angle] = polar(x, y)
           definitions
             square = x^2 + y^2;
             r = sqrt(square);
             angle = atan2(y, x);
           end
         end";
    let main = component(
        "parameters
           [R, PHI] = polar({3, 'm'}, {4, 'm'});
         end
         variables
           y = {0, 'm'};
           z = 0;
         end
         equations
           let
             [r, ~] = polar({3, 'm/s'}*time, {4, 'm/s'}*time);
             [~, phi] = polar(1, time/{1, 's'});
           in
             y == r + R + polar({0, 'm'}, {1, 'm'});
             z == phi;
           end
         end",
    );
    let files = [("m.scape", main.as_str()), ("polar.scape", polar)];
    let found = values(&model_of(&files, "m", &[]), 1.0, &["y", "z"]);
    close(found[0], 11.0, 1e-9);
    close(found[1], std::f64::consts::FRAC_PI_4, 1e-9);
    let main = component("parameters\n [a, b, c] = polar(1, 2);\n end");
    let files = [("m.scape", main.as_str()), ("polar.scape", polar)];
    let message = error_of("argument-count", &files, "m", &[]);
    assert!(message.contains("2 results") && message.contains("polar.scape:1:"), "{message}");
}

#[test]
fn a_function_can_refuse_its_arguments() {
    let wire = "function [r, i] = wire(volts, amperes, watts)
           definitions
             fits = abs(volts*amperes - watts) < 0.01*watts;
             r = checked(volts/amperes, fits, 'volts, amperes and watts contradict each other');
             i = amperes;
           end
         end";
    let main = |watts: &str| {
        component(&format!(
            "parameters
               [R, I] = tools.wire({{12, 'V'}}, {{2, 'A'}}, {{{watts}, 'W'}});
             end
             variables
               y = {{0, 'V'}};
             end
             equations
               y == R*I;
             end"
        ))
    };
    assert_eq!(y(&[("m.scape", &main("24")), ("tools/wire.scape", wire)], 0.0), 12.0);
    let files = [("m.scape", &*main("30")), ("tools/wire.scape", wire)];
    let message = error_of("invalid-value", &files, "m", &[]);
    assert!(message.contains("volts, amperes and watts contradict each other"), "{message}");
    assert!(message.contains("m.scape") && message.contains("called here"), "{message}");
    let old = component("parameters\n x = checked(1, true, 'a');\n end");
    let message = error_of("scape-only", &[("m.ssc", &old)], "m", &[]);
    assert!(message.contains("`checked`"), "{message}");
}

#[test]
fn definitions_can_be_conditional() {
    let body = "if x > 2
             y = 2;
           elseif x < -2
             y = -2;
           else
             y = x;
           end";
    let text = with_local(
        "variables\n y = 0;\n end\n equations\n y == limited(3*sin({1, 'rad/s'}*time));\n end",
        &function("limited", "x", body),
    );
    let files = [("m.scape", text.as_str())];
    assert_eq!(y(&files, 1.5), 2.0);
    close(y(&files, 0.2), 3.0 * f64::sin(0.2), 1e-9);
    assert_eq!(y(&files, 4.7), -2.0);
}

#[test]
fn a_function_has_nothing_to_do_with_time() {
    let sections = "variables\n y = 0;\n end\n equations\n y == f(y);\n end";
    for (body, place) in [
        ("y = der(x)*{1, 's'};", "3:6"),
        ("y = x + time/{1, 's'};", "3:10"),
        ("y = integ(x)/{1, 's'};", "3:6"),
        ("y = delay(x, {1, 's'});", "3:6"),
        ("if edge(x > 1)\n y = 1;\n else\n y = 2;\n end", "3:5"),
        ("if initialevent\n y = 1;\n else\n y = 2;\n end", "3:5"),
    ] {
        let f = function("f", "x", body);
        let files = [("m.scape", component(sections)), ("f.scape", f.clone())];
        let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
        let message = error_of("time-dependent", &files, "m", &[]);
        assert!(message.contains(&format!("f.scape:{place}:")), "{message}");
        assert!(message.contains("called here") && message.contains("m.scape:6:"), "{message}");
        // It is an error even if nobody calls the function.
        let alone = project(&[("f.scape", &f)]).check();
        assert_eq!(alone.len(), 1, "{}", text(&alone));
        assert_eq!(alone[0].code.as_deref(), Some("time-dependent"));
        assert!(alone[0].to_string().contains(&format!("f.scape:{place}:")));
    }
}

#[test]
fn mistakes_in_functions_are_explained() {
    let call = "variables\n y = 0;\n end\n equations\n y == f(y);\n end";
    let cases = [
        (function("f", "x, z", "y = x + z;"), "argument-count", "2 arguments, not 1"),
        (function("f", "x", "z = x;"), "undefined-result", "`y`"),
        (
            function("f", "x", "y = g(x);") + &function("g", "x", "y = f(x);"),
            "recursion",
            "`f` -> `g` -> `f`",
        ),
        (function("f", "x", "y = f(x);"), "recursion", "`f` -> `f`"),
        (function("f", "x", "y = z; z = y;"), "cyclic-value", "depends on itself"),
        (function("f", "x", "y = x + secret;"), "unknown-name", "secret"),
        (function("f", "x", "y = x; y = 2;"), "duplicate-name", "twice"),
        (function("f", "x", "y = x + {1, 'V'};"), "unit-mismatch", "`V`"),
    ];
    for (definitions, code, part) in cases {
        let text = with_local(&format!("parameters\n secret_2 = 1;\n end\n {call}"), &definitions);
        let message = error_of(code, &[("m.scape", &text)], "m", &[]);
        assert!(message.contains(part), "{message}");
    }
    // A function cannot see the members of a component.
    let text =
        with_local(&format!("parameters\n k = 1;\n end\n {call}"), &function("f", "x", "y = k*x;"));
    error_of("unknown-name", &[("m.scape", &text)], "m", &[]);
}

#[test]
fn a_mistake_is_reported_once_for_all_calls() {
    let text = with_local(
        "variables\n y = [0, 0];\n end\n equations\n y == [f(1), f(2)] + f(3);\n end",
        &function("f", "x", "y = x + nothing;"),
    );
    error_of("unknown-name", &[("m.scape", &text)], "m", &[]);
}

#[test]
fn calls_that_multiply_are_limited() {
    // Each function calls the one before twice.
    let mut text = component("parameters\n p = f40(1);\n end");
    text += &function("f0", "x", "y = x;");
    for level in 1..=40 {
        let body = format!("y = f{0}(x) + f{0}(x + 1);", level - 1);
        text += &function(&format!("f{level}"), "x", &body);
    }
    error_of("too-complex", &[("m.scape", &text)], "m", &[]);
}

#[test]
fn unused_functions_are_checked_for_names() {
    let files = [
        ("a.scape", function("a", "x", "y = x(2) + sinn(x);")),
        ("b.scape", function("b", "x", "y = x(3) + {1, 'V'};")),
        (
            "c.scape",
            component("").replace("component m", "component c") + &function("d", "x", "y = z;"),
        ),
    ];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    let found = project(&files).check();
    let places: Vec<String> = found.iter().map(ToString::to_string).collect();
    assert_eq!(found.len(), 2, "{places:#?}");
    assert!(places[0].contains("a.scape:3:") && places[0].contains("`sinn`"), "{places:#?}");
    assert!(places[1].contains("c.scape:"), "{places:#?}");
    assert!(!places.concat().contains("called here"), "{places:#?}");
}

// --- Enumerations

const POSITION: &str = "enumeration position
  closed = 0   % Closed
  half
  open = 10
  wide = 10
end";

const CLASS: &str = "classdef position < int32
  enumeration
    closed (0)
    half (1)
    open (10)
    wide (10)
  end
end";

const VALVE: &str = "component m
  parameters
    rest = valves.position.half;
  end
  variables
    y = 0;
  end
  equations
    if rest == valves.position.open
      y == 1;
    else
      y == 2;
    end
  end
end";

#[test]
fn both_forms_of_an_enumeration_work() {
    for (path, text) in [("valves/position.scape", POSITION), ("valves/position.m", CLASS)] {
        let files = [("m.scape", VALVE), (path, text)];
        assert_eq!(y(&files, 0.0), 2.0);
        for (value, expected) in [("open", 1.0), ("wide", 1.0), ("closed", 2.0)] {
            let value = format!("valves.position.{value}");
            let model = model_of(&files, "m", &[("rest", &value)]);
            assert_eq!(values(&model, 0.0, &["y"]), [expected], "{value}");
        }
        let message = error_of("unknown-name", &files, "m", &[("rest", "valves.position.opn")]);
        assert!(message.contains("`open`"), "{message}");
        error_of("type-mismatch", &files, "m", &[("rest", "10")]);
        let other = [("rest", "simscape.enum.interpolation.linear")];
        error_of("type-mismatch", &files, "m", &other);
    }
}

#[test]
fn a_wrong_member_suggests_the_right_one() {
    let main = VALVE.replace("position.open", "position.opne");
    let files = [("m.scape", main.as_str()), ("valves/position.scape", POSITION)];
    let message = error_of("unknown-name", &files, "m", &[]);
    assert!(message.contains("did you mean `open`") && message.contains("m.scape:9:"), "{message}");
}

#[test]
fn members_have_numbers() {
    let sections = "parameters
           a = double(position.half);
           b = position.open == position.wide;
           c = double(position(10));
         end
         variables
           y = 0;
         end
         variables (Event = true)
           state = position.closed;
         end
         events
           when edge(time > {1, 's'})
             state = position.open;
           end
         end
         equations
           y == if state == position.wide, a + c else double(b) end;
         end";
    let text = with_local(sections, POSITION);
    let files = [("m.scape", text.as_str())];
    assert_eq!(y(&files, 0.5), 1.0);
    assert_eq!(y(&files, 1.5), 11.0);
}

#[test]
fn mistakes_in_enumerations_are_explained() {
    let use_it = "parameters\n p = kind.a;\n end";
    let cases = [
        ("enumeration kind\n a = 1.5\n end", "type-mismatch", "whole number"),
        ("enumeration kind\n a = 3000000000\n end", "type-mismatch", "32 bits"),
        ("enumeration kind\n a = 1\n a = 2\n end", "duplicate-name", "`a`"),
        ("enumeration kind\n z = 2147483647\n a\n end", "out-of-range", "no number left"),
        ("enumeration kind\n b = 1\n end", "unknown-name", "it has: b"),
    ];
    for (definition, code, part) in cases {
        let text = with_local(use_it, definition);
        let message = error_of(code, &[("m.scape", &text)], "m", &[]);
        assert!(message.contains(part), "{message}");
    }
    let base = CLASS.replace("int32", "double");
    let main = component("parameters\n p = position.half;\n end");
    let files = [("m.scape", main.as_str()), ("position.m", &base)];
    assert!(error_of("type-mismatch", &files, "m", &[]).contains("int32"));
    // Also if nothing uses it.
    let messages = project(&[("position.m", &base)]).check();
    assert_eq!(messages.len(), 1, "{}", text(&messages));
    let whole = with_local("parameters\n p = 2*position;\n end", POSITION);
    let message = error_of("type-mismatch", &[("m.scape", &whole)], "m", &[]);
    assert!(message.contains("one of its members"), "{message}");
    let number = with_local("parameters\n p = position(5);\n end", POSITION);
    error_of("unknown-name", &[("m.scape", &number)], "m", &[]);
}

#[test]
fn an_enumeration_chooses_the_structure() {
    let main = "component m
      parameters
        kind = shape.round;
      end
      if kind == shape.round
        parameters
          radius = 2;
        end
        variables
          y = 0;
        end
        equations
          y == radius;
        end
      else
        variables
          y = 0;
        end
        equations
          y == 7;
        end
      end
    end";
    let shape = "enumeration shape\n round\n square\n end";
    let files = [("m.scape", main), ("shape.scape", shape)];
    assert_eq!(y(&files, 0.0), 2.0);
    let square = model_of(&files, "m", &[("kind", "shape.square")]);
    assert_eq!(values(&square, 0.0, &["y"]), [7.0]);
}
