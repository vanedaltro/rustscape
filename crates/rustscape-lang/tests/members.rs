//! Parameters, variables, access and values from outside.

mod support;

use support::models::{
    close, component, error, error_of, model, model_of, started, value_at, values,
};

#[test]
fn parameters_can_depend_on_each_other_in_any_order() {
    let model = model(
        "parameters
           area = width*height;
           width = {20, 'cm'};
           height = 2*width;
           count = numel([1, 2, 3]);
           name = 'left';
           wide = width > {10, 'cm'};
         end
         variables
           y = {0, 'm^2'};
         end
         equations
           y == if wide && strcmp(name, 'left'), count*area else 0*area end;
         end",
    );
    close(values(&model, 0.0, &["y"])[0], 3.0 * 0.2 * 0.4, 1e-12);
}

#[test]
fn several_parameters_come_from_one_call() {
    let sections =
        "parameters\n [big, place] = max([3, 7, 5]);\n [~, n] = size([1, 2; 3, 4; 5, 6]);\n end
         variables\n y = 0;\n end\n equations\n y == 100*big + 10*place + n;\n end";
    close(value_at(sections, 0.0), 722.0, 0.0);
}

#[test]
fn arrays_become_named_elements() {
    let model = model(
        "parameters
           k = [1, 2; 3, 4];
         end
         variables
           x = {value = {[1; 2; 3], 'm'}, priority = priority.high};
           z = zeros(2, 2);
         end
         equations
           der(x) == {[1; 1; 1], 'm/s'}.*[1; 2; 3];
           z == k*2;
         end",
    );
    let found = values(&model, 2.0, &["x(1)", "x(2)", "x(3)", "z(1,2)", "z(2,1)"]);
    for (found, expected) in found.iter().zip([3.0, 6.0, 9.0, 4.0, 6.0]) {
        close(*found, expected, 1e-6);
    }
    assert!(model.parameter("k(2,1)").is_some());
}

#[test]
fn settings_of_variables_reach_the_model() {
    let model = model(
        "variables
           x = {value = {5, 'mm'}, priority = priority.low, nominal = {2, 'cm'}, imin = {0, 'm'}, imax = {1, 'km'}};
         end
         equations
           der(x) == {1, 'm/s'};
         end",
    );
    let x = &model.variables[0];
    let initial = x.initial.as_ref().unwrap();
    assert_eq!(initial.priority, rustscape_ir::Priority::Low);
    close(x.nominal.unwrap(), 0.02, 1e-15);
    let (low, high) = x.bounds.unwrap();
    close(low, 0.0, 0.0);
    close(high, 1000.0, 1e-9);
}

#[test]
fn event_variables_keep_their_value() {
    let sections = "variables (Event = true)\n n = 4;\n end\n variables\n y = 0;\n end
                    equations\n y == 2*n;\n end";
    close(value_at(sections, 1.0), 8.0, 1e-12);
}

#[test]
fn wrong_declarations_are_refused() {
    let with = |code: &str, members: &str| error(code, members);
    with("missing-expression", "parameters\n R;\n end");
    with("missing-expression", "variables\n x;\n end");
    with("no-value", "variables\n x = {priority = priority.high};\n end");
    with(
        "not-fixed",
        "variables\n x = 1;\n end\n parameters\n R = x;\n end\n equations\n x == 1;\n end",
    );
    with("cyclic-value", "parameters\n a = b;\n b = 2*a;\n end");
    with(
        "duplicate-name",
        "parameters\n a = 1;\n end\n nodes\n a = foundation.electrical.electrical;\n end",
    );
    with(
        "unknown-name",
        "variables\n x = {value = 1, nominl = 2};\n end\n equations\n x == 1;\n end",
    );
    with(
        "invalid-nominal",
        "variables\n x = {value = 1, nominal = 0};\n end\n equations\n x == 1;\n end",
    );
    with(
        "unit-mismatch",
        "variables\n x = {value = {1, 'm'}, nominal = {1, 's'}};\n end\n equations\n x == {1, 'm'};\n end",
    );
    with("time-dependent", "parameters\n a = time;\n end");
    with("type-mismatch", "nodes\n a = foundation.electrical.elements.resistor;\n end");
    let message = with("unknown-name", "parameters\n radius = 1;\n a = 2*radus;\n end");
    assert!(message.contains("did you mean `radius`?"), "{message}");
}

#[test]
fn attributes_are_checked() {
    let message = error("unknown-attribute", "parameters (Acess = private)\n a = 1;\n end");
    assert!(message.contains("did you mean `Access`?"), "{message}");
    error(
        "unknown-attribute",
        "nodes (Balancing = true)\n a = foundation.electrical.electrical;\n end",
    );
    let message = error("invalid-attribute", "parameters (Access = secret)\n a = 1;\n end");
    assert!(message.contains("`public`, `protected` or `private`"), "{message}");
    let text = component("parameters (MATLABEvaluation = compiletime)\n a = 1;\n end");
    let model = model_of(&[("m.ssc", &text)], "m", &[]);
    assert_eq!(model.warnings.len(), 1);
    assert_eq!(model.warnings[0].code.as_deref(), Some("no-effect"));
}

const VAULT: &str = "component vault
  parameters
    open = 1;
  end
  parameters (Access = protected)
    kept = 2;
  end
  parameters (Access = private)
    secret = 3;
  end
  variables (ExternalAccess = observe)
    seen = {value = 0, priority = priority.high};
  end
  variables
    y = 0;
  end
  equations
    der(seen) == {1, '1/s'};
    y == open + kept + secret;
  end
end";

#[test]
fn parents_can_set_only_public_members() {
    let with = |arguments: &str| {
        let user = format!("component user\ncomponents\n v = vault({arguments});\nend\nend");
        (user, VAULT)
    };
    let (user, vault) = with("open = 5, seen = {value = 7, priority = priority.high}");
    let files = [("vault.scape", vault), ("user.scape", user.as_str())];
    let found = values(&model_of(&files, "user", &[]), 0.0, &["v.y", "v.seen"]);
    assert_eq!(found, [10.0, 7.0]);
    for (arguments, code, name) in [
        ("secret = 1", "access", "`secret` of component `vault` is private"),
        ("kept = 1", "access", "`kept` of component `vault` is protected"),
        ("opn = 1", "unknown-name", "did you mean `open`?"),
        ("open = {1, 'V'}", "unit-mismatch", "`open`"),
        ("open = 1, open = 2", "duplicate-name", "set twice"),
        ("5", "argument-count", "need names"),
        ("open = 'text'", "type-mismatch", "must be a number"),
    ] {
        let (user, vault) = with(arguments);
        let files = [("vault.scape", vault), ("user.scape", user.as_str())];
        let message = error_of(code, &files, "user", &[]);
        assert!(message.contains(name) && message.contains("user.scape:3:"), "{message}");
    }
}

#[test]
fn parents_can_read_only_public_members() {
    let read = |name: &str| {
        format!(
            "component user\nvariables\n y = 0;\nend\ncomponents\n v = vault;\nend
             equations\n y == 2*v.{name};\nend\nend"
        )
    };
    let user = read("y");
    let files = [("vault.scape", VAULT), ("user.scape", user.as_str())];
    close(values(&model_of(&files, "user", &[]), 0.0, &["y"])[0], 12.0, 1e-12);
    let user = read("secret");
    let files = [("vault.scape", VAULT), ("user.scape", user.as_str())];
    let message = error_of("access", &files, "user", &[]);
    assert!(message.contains("vault.scape:9:"), "declared at: {message}");
}

#[test]
fn derived_components_see_protected_members() {
    let derived =
        "component derived < vault\nvariables\n z = 0;\nend\nequations\n z == kept;\nend\nend";
    let files = [("vault.scape", VAULT), ("derived.scape", derived)];
    let found = values(&model_of(&files, "derived", &[]), 0.0, &["z", "y"]);
    assert_eq!(found, [2.0, 6.0]);
    let derived = derived.replace("kept", "secret");
    let files = [("vault.scape", VAULT), ("derived.scape", derived.as_str())];
    error_of("unknown-name", &files, "derived", &[]);
    // A private name is free for others to use.
    let derived =
        "component derived < vault\nparameters\n secret = 30;\nend\nvariables\n z = 0;\nend
                   equations\n z == secret;\nend\nend";
    let files = [("vault.scape", VAULT), ("derived.scape", derived)];
    let found = values(&model_of(&files, "derived", &[]), 0.0, &["z", "y"]);
    assert_eq!(found, [30.0, 6.0]);
}

#[test]
fn overrides_are_checked() {
    let files = [("vault.scape", VAULT)];
    let model = model_of(&files, "vault", &[("open", "2^3"), ("y.priority", "low")]);
    close(started(&model).value("y").unwrap(), 13.0, 1e-12);
    for (name, value, code, part) in [
        ("open", "5 V", "unit-mismatch", "`open`"),
        ("open", "5 +", "", ""),
        ("open", "1; b = 2", "", ""),
        ("open", "1 % note", "", ""),
        ("open", "nothing", "unknown-name", "nothing is called `nothing`"),
        ("opem", "5", "unknown-name", "did you mean `open`?"),
        ("secret", "5", "access", "cannot be modified"),
        ("seen", "5", "access", "cannot be modified"),
        ("a.b.c", "5", "unknown-name", "no parameter"),
        ("y.priority", "highest", "type-mismatch", "`high`"),
    ] {
        let errors = support::models::project(&files).model("vault", &[(name, value)]);
        let errors = errors.map(|_| ()).expect_err(value);
        let all = support::models::text(&errors);
        if !code.is_empty() {
            assert_eq!(errors[0].code.as_deref(), Some(code), "{all}");
        }
        assert!(all.contains(part) && all.contains(&format!("override of `{name}`")), "{all}");
        assert!(!all.contains("component override"), "{all}");
    }
    let twice = [("open", "1"), ("open", "2")];
    error_of("duplicate-name", &files, "vault", &twice);
    let unit = "component m\nparameters\n R = {1, 'Ohm'};\nend\nend";
    let message = error_of("unit-mismatch", &[("m.scape", unit)], "m", &[("R", "5")]);
    assert!(message.contains("{1, 'Ohm'}"), "{message}");
}

#[test]
fn initial_targets_can_be_overridden() {
    let text = component(
        "variables\n x = {value = {1, 'm'}, priority = priority.high};\n end
         equations\n der(x) == {0, 'm/s'};\n end",
    );
    let files = [("m.scape", text.as_str())];
    for (name, value) in [("x", "25 cm"), ("x.value", "{0.25, 'm'}")] {
        close(values(&model_of(&files, "m", &[(name, value)]), 0.0, &["x"])[0], 0.25, 1e-12);
    }
    error_of("unit-mismatch", &files, "m", &[("x", "25 V")]);
}

#[test]
fn members_exist_only_under_their_condition() {
    let text = component(
        "parameters
           heated = false;
           R = {1, 'kOhm'};
         end
         nodes
           p = foundation.electrical.electrical;
         end
         variables
           i = {0, 'A'};
         end
         branches
           i : p.i -> *;
         end
         equations
           p.v == R*i;
         end
         if heated
           nodes
             q = foundation.mechanical.rotational.rotational;
           end
           variables
             loss = {0, 'W'};
           end
           equations
             loss == i*p.v;
           end
         end",
    );
    let user = |heated: &str, port: &str| {
        format!(
            "component user\ncomponents\n h = m(heated = {heated});\n s = foundation.electrical.sources.dc_voltage(v0 = {{10, 'V'}});\nend
             connections\n connect(h.p, s.p);\n connect(s.n, *);\n {port}\nend\nend"
        )
    };
    let build = |user: &str| model_of(&[("m.scape", &text), ("user.scape", user)], "user", &[]);
    let with = build(&user("true", "connect(h.q, *);"));
    close(values(&with, 0.0, &["h.loss"])[0], 0.1, 1e-12);
    let without = build(&user("false", ""));
    assert!(without.variable("h.loss").is_none());
    assert_eq!(with.variables.len(), without.variables.len() + 2, "the port and its variable");
    // Using the port without it is an error.
    let wrong = user("false", "connect(h.q, *);");
    let files = [("m.scape", text.as_str()), ("user.scape", wrong.as_str())];
    let message = error_of("unknown-name", &files, "user", &[]);
    assert!(message.contains("no member `q`"), "{message}");
}

#[test]
fn what_can_be_modified_may_depend_on_a_parameter() {
    let text = component(
        "annotations
           shape : ExternalAccess = none;
         end
         parameters
           round = true; shape = 1; width = 2;
         end
         if round
           annotations
             [width] : ExternalAccess = observe;
           end
         else
           annotations
             shape : ExternalAccess = modify;
           end
         end",
    );
    let files = [("m.ssc", text.as_str())];
    model_of(&files, "m", &[("round", "false"), ("shape", "3"), ("width", "4")]);
    for name in ["shape", "width"] {
        let message = error_of("access", &files, "m", &[(name, "3")]);
        assert!(message.contains("m.ssc:6:"), "{message}");
    }
    let wrong = text.replace("[width]", "[with]");
    let message = error_of("unknown-name", &[("m.ssc", &wrong)], "m", &[]);
    assert!(message.contains("did you mean `width`?"), "{message}");
}

/// A part whose parameter and variable read temperatures as differences.
const RISE: &str = "component rise
    parameters (Conversion = relative)
      step = {5, 'K'};
    end
    variables (Conversion = relative)
      T = {value = {5, 'K'}, priority = priority.high};
    end
    variables
      y = {0, 'K'};
    end
    equations
      der(T) == {0, 'K/s'};
      y == step;
    end
  end";

#[test]
fn relative_temperatures_have_no_offset_wherever_they_come_from() {
    let parent = |step: &str, start: &str| {
        format!(
            "component m
             parameters
               number = 10;
             end
             components
               part = rise(step = {step}, T = {{value = {start}, priority = priority.high}});
             end
             end"
        )
    };
    let own = RISE.replace("{5, 'K'}", "{number, 'degC'}").replace(
        "parameters (",
        "parameters
           number = 10;
         end
         parameters (",
    );
    let both = |files: &[(&str, &str)], name: &str, overrides: &[(&str, &str)], at: [&str; 2]| {
        for value in values(&model_of(files, name, overrides), 0.0, &at) {
            close(value, 10.0, 1e-9);
        }
    };
    let given = [("step", "10 degC"), ("T", "10 degC")];
    both(&[("rise.scape", RISE)], "rise", &given, ["y", "T"]);
    both(&[("rise.scape", &own)], "rise", &[], ["y", "T"]);
    for value in ["{10, 'degC'}", "{number, 'degC'}", "{18, 'degF'}"] {
        let parent = parent(value, value);
        both(&[("m.scape", &parent), ("rise.scape", RISE)], "m", &[], ["part.y", "part.T"]);
    }
    // Without the attribute, they are points on the scale.
    let absolute = RISE.replace("(Conversion = relative)", "");
    let model = model_of(&[("rise.scape", &absolute)], "rise", &given);
    for value in values(&model, 0.0, &["y", "T"]) {
        close(value, 283.15, 1e-9);
    }
}

#[test]
fn limits_of_relative_variables_are_differences_too() {
    let start = "{value = {300, 'degC'}, nominal = {18, 'degF'}, imin = {5, 'degC'}, \
                 imax = {20, 'degC'}}";
    // Of the roots 15 and -15, only the first lies within the limits.
    let part = |start: &str| {
        format!(
            "component part\n variables (Conversion = relative)\n T = {start};\n end
             equations\n T^2 == {{225, 'K^2'}};\n end\n end"
        )
    };
    let own = part(start);
    let model = model_of(&[("part.scape", &own)], "part", &[]);
    close(values(&model, 0.0, &["T"])[0], 15.0, 1e-6);
    let parent = format!("component m\n components\n c = part(T = {start});\n end\n end");
    let files = [("m.scape", parent.as_str()), ("part.scape", &part("{0, 'K'}"))];
    close(values(&model_of(&files, "m", &[]), 0.0, &["c.T"])[0], 15.0, 1e-6);
}

const STAGE: &str = "component stage
  parameters
    gain = {2, 'V'};
    size = 1;
    kind = mode.quiet;
  end
  parameters (ExternalAccess = observe)
    fixed = 1;
  end
  parameters (Access = private)
    secret = 1;
  end
  variables
    x = {value = {1, 'V'}, priority = priority.high};
    y = {[0, 0], 'V'};
  end
  equations
    der(x) == {0, 'V/s'};
    y == [1, 2]*gain*size + {double(kind)*fixed*secret, 'V'};
  end
end
enumeration mode
  quiet = 0
  loud = 100
end";

const PAIR: &str = "component pair
  for k = 1:2
    components
      s(k) = stage(gain = {k, 'V'});
    end
  end
  components (ExternalAccess = observe)
    closed = stage;
  end
  parameters
    n = 1;
  end
end";

const PLANT: &str = "component plant
  components
    first = pair;
    second = pair;
    lone = stage(gain = {7, 'V'});
  end
end";

const NESTED: [(&str, &str); 3] =
    [("stage.scape", STAGE), ("pair.scape", PAIR), ("plant.scape", PLANT)];

#[test]
fn members_of_parts_can_be_overridden() {
    let names = ["first.s(1).y(1)", "first.s(2).y(1)", "second.s(2).y(1)", "lone.y(2)", "lone.x"];
    let of =
        |overrides: &[(&str, &str)]| values(&model_of(&NESTED, "plant", overrides), 0.0, &names);
    assert_eq!(of(&[]), [1.0, 2.0, 2.0, 14.0, 1.0]);
    assert_eq!(of(&[("lone.gain", "500 mV")]), [1.0, 2.0, 2.0, 1.0, 1.0]);
    assert_eq!(of(&[("first.s(2).gain", "5 V")]), [1.0, 5.0, 2.0, 14.0, 1.0]);
    // An element wins over the whole array, whatever the order.
    let both = [("first . s( 2 ) . gain", "5 V"), ("first.s.gain", "9 V")];
    assert_eq!(of(&both), [9.0, 5.0, 2.0, 14.0, 1.0]);
    assert_eq!(of(&[("lone.kind", "mode.loud")]), [1.0, 2.0, 2.0, 114.0, 1.0]);
    for name in ["lone.x", "lone.x.value"] {
        assert_eq!(of(&[(name, "30 mV"), ("lone.x.priority", "high")])[4], 0.03);
    }
}

#[test]
fn overrides_of_members_of_parts_are_checked() {
    for (name, value, code, part) in [
        ("lone.gain", "5 A", "unit-mismatch", "`gain`"),
        ("lone.gain", "5 +", "", ""),
        ("lone.gain", "5 volt", "invalid-unit", "unknown unit `volt`"),
        ("lone.gain", "5k", "invalid-unit", "unknown unit `k`"),
        ("lone.gian", "5 V", "unknown-name", "did you mean `gain`?"),
        ("lone.x", "5 A", "unit-mismatch", "`x` cannot start"),
        ("lone.y", "5 V", "unit-mismatch", "`y` cannot start"),
        ("lone.x.priority", "highest", "type-mismatch", "`high`"),
        ("lone.x.nominal", "5 V", "unknown-name", "cannot be set"),
        ("lone.gain.value", "5 V", "unknown-name", "cannot be set"),
        ("lone.fixed", "5", "access", "cannot be modified"),
        ("lone.secret", "5", "access", "cannot be modified"),
        ("first.closed.gain", "5 V", "access", "cannot be modified"),
        ("first.s(3).gain", "5 V", "unknown-name", "no part `s(3)`"),
        ("first.t.gain", "5 V", "unknown-name", "no member `t`"),
        ("first.n.gain", "5 V", "unknown-name", "cannot be set"),
        ("frist.n", "5", "unknown-name", "no parameter or variable"),
        ("first.", "5", "unknown-name", "no member"),
        ("lone(1).gain", "5 V", "unknown-name", "no part"),
    ] {
        let errors = support::models::project(&NESTED).model("plant", &[(name, value)]);
        let errors = errors.map(|_| ()).expect_err(name);
        let all = support::models::text(&errors);
        assert!(code.is_empty() || errors[0].code.as_deref() == Some(code), "{name}: {all}");
        assert!(all.contains(part) && all.contains(&format!("override of `{name}`")), "{all}");
    }
    for second in ["lone.x", "lone.x.value"] {
        error_of("duplicate-name", &NESTED, "plant", &[("lone.x", "1 V"), (second, "2 V")]);
    }
}
