//! Equations, branches, connections and domains.

mod support;

use support::models::{
    close, error, error_of, errors, model, model_of, project, started, text, value_at, values,
};

const HEAT: &str = "domain heat
  parameters
    ambient = {20, 'degC'};
    scale = 1;
  end
  variables
    T = {value = {300, 'K'}, nominal = {100, 'K'}};
  end
  variables (Balancing = true)
    q = {0, 'W'};
  end
  intermediates
    above = T - ambient;
  end
end";

#[test]
fn branches_of_conditionals_need_equally_many_equations() {
    let sections = |last: &str| {
        format!(
            "variables\n x = {{value = 1, priority = priority.high}}; y = [0; 0]; z = 0;\n end
             equations
               der(x) == {{-1, '1/s'}};
               if x > 1
                 y == [1; 2];
                 z == 3;
               elseif x > 0
                 y(1) == 4;
                 y(2) == 5;
                 z == 6;
               else
                 {last}
               end
             end"
        )
    };
    let model = model(&sections("[y; z] == [7; 8; 9];"));
    assert_eq!(values(&model, 0.5, &["y(1)", "y(2)", "z"]), [4.0, 5.0, 6.0]);
    assert_eq!(values(&model, 2.0, &["y(1)", "y(2)", "z"]), [7.0, 8.0, 9.0]);
    let message = error("equation-count", &sections("z == 7;"));
    for part in [
        "`if` branch has 3 equations",
        "`elseif` branch has 3 equations",
        "`else` branch has 1 equation",
    ] {
        assert!(message.contains(part), "no `{part}` in\n{message}");
    }
    let missing = error("equation-count", &sections(""));
    assert!(missing.contains("`else` branch has 0 equations"), "{missing}");
}

#[test]
fn structural_conditions_choose_a_branch_when_compiling() {
    let text = "component m
      parameters
        n = 2;
        extended = n > 2;
      end
      variables
        y = zeros(n, 1);
      end
      equations
        if extended
          y(1) == 1;
          y(2) == 2;
          y(3) == 3;
        else
          y == [5; 6];
        end
      end
    end";
    let files = [("m.scape", text)];
    let model = model_of(&files, "m", &[]);
    assert_eq!(values(&model, 0.0, &["y(1)", "y(2)"]), [5.0, 6.0]);
    let model = model_of(&files, "m", &[("n", "3")]);
    assert_eq!(values(&model, 0.0, &["y(1)", "y(2)", "y(3)"]), [1.0, 2.0, 3.0]);
}

#[test]
fn definitions_of_let_have_any_order_and_their_own_scope() {
    let sections = "parameters\n a = 2;\n end\n variables\n y = 0; z = 0;\n end
         equations
           let
             b = c + 1;
             c = 3*a;
             [d, e] = if a > 1, 10; 20 else 30; 40 end;
             if a > 5
               f = 1;
             else
               f = 2;
             end
           in
             y == let a = 100; in a + b end + d + e;
             z == a + f;
           end
         end";
    let model = model(sections);
    assert_eq!(values(&model, 0.0, &["y", "z"]), [137.0, 4.0]);
    let with = |code: &str, definitions: &str| {
        error(
            code,
            &format!(
                "variables\n y = 0;\n end\n equations\n let\n {definitions}\n in\n y == a;\n end\n end"
            ),
        )
    };
    with("cyclic-value", "a = b; b = a;");
    with("duplicate-name", "a = 1; a = 2;");
    with("unknown-name", "a = nothing;");
    with("unknown-name", "a = 1; b = nothing;");
    with("argument-count", "[a, b] = 5;");
}

#[test]
fn mistakes_in_equations_are_reported() {
    let with = |code: &str, equation: &str| {
        let sections = format!(
            "variables\n x = {{0, 'm'}}; w = [0, 0, 0];\n end\n equations\n x == {{1, 'm'}};\n {equation}\n end"
        );
        let found = errors(&sections);
        let expected = format!("{code}: ");
        assert!(found.iter().any(|e| e.starts_with(&expected)), "{equation}: {found:#?}");
    };
    with("unit-mismatch", "w == x;");
    with("unit-mismatch", "w == sin(x);");
    with("size-mismatch", "w == [1, 2];");
    with("not-an-equation", "w;");
    with("wrong-equals", "w = 1;");
    with("no-derivative", "w == der(x > {1, 'm'});");
    with("argument-count", "w == der(x, x);");
    with("unknown-name", "w == wrong;");
    with("index-out-of-range", "w == w(4);");
    with("not-fixed", "w == w(value(x, 'm'));");
}

#[test]
fn intermediates_are_shared_expressions() {
    let sections =
        "variables\n x = {value = {3, 'm'}, priority = priority.high}; y = {0, 'm^2'};\n end
        intermediates\n square = x^2;\n twice = 2*square;\n end
        equations\n der(x) == {1, 'm/s'};\n y == twice + square;\n end";
    close(value_at(sections, 1.0), 48.0, 1e-6);
}

#[test]
fn initial_equations_hold_at_the_start() {
    let sections = "variables\n x = 0; y = 0;\n end
        equations\n der(x) == -x*{1, '1/s'};\n y == 2*x;\n end
        equations (Initial = true)\n y == 6;\n end";
    close(value_at(sections, 0.0), 6.0, 1e-9);
    close(value_at(sections, 1.0), 6.0 * f64::exp(-1.0), 1e-6);
}

#[test]
fn time_and_suppressed_crossings_can_be_used() {
    let sections = "variables\n y = 0;\n end
        equations\n y == nozc(if time > {1, 's'}, value(time, 's') else 1 end);\n end";
    close(value_at(sections, 3.0), 3.0, 1e-9);
}

#[test]
fn domains_carry_parameters_through_their_networks() {
    let tank = "component tank
      parameters
        G = {2, 'W/K'};
      end
      nodes
        a = heat;
      end
      variables
        q = {0, 'W'}; warm = {0, 'K'}; s = 0; first = {0, 'K'};
      end
      branches
        q : a.q -> *;
      end
      equations
        q == G*a.above;
        warm == a.above;
        s == a.scale;
        first == a.T;
      end
    end";
    let feed = "component feed
      parameters
        k = 3;
      end
      nodes
        b = heat(scale = 2*k);
      end
      variables
        q = {0, 'W'};
      end
      branches
        q : * -> b.q;
      end
      equations
        q == {10, 'W'};
      end
    end";
    let user = "component user
      components
        t = tank; f = feed(k = 4);
      end
      connections
        connect(t.a, f.b);
      end
    end";
    let files =
        [("heat.scape", HEAT), ("tank.scape", tank), ("feed.scape", feed), ("user.scape", user)];
    assert!(project(&files).check().is_empty(), "{}", text(&project(&files).check()));
    let model = model_of(&files, "user", &[]);
    let found = values(&model, 0.0, &["t.warm", "t.s", "t.first"]);
    for (found, expected) in found.iter().zip([5.0, 8.0, 298.15]) {
        close(*found, expected, 1e-9);
    }
    // Without a source, the default holds.
    let files = [("heat.scape", HEAT), ("tank.scape", tank)];
    close(values(&model_of(&files, "tank", &[]), 0.0, &["s"])[0], 1.0, 0.0);
    let wrong = feed.replace("scale =", "scael =");
    let files = [("heat.scape", HEAT), ("feed.scape", wrong.as_str())];
    let message = error_of("unknown-name", &files, "feed", &[]);
    assert!(message.contains("did you mean `scale`?"), "{message}");
}

#[test]
fn wrong_uses_of_nodes_are_refused() {
    let with = |code: &str, sections: &str| {
        let text = format!(
            "component m\nnodes\n p = heat;\n e = foundation.electrical.electrical;\nend\nvariables\n q = {{0, 'W'}};\nend\n{sections}\nend"
        );
        let errors =
            support::models::errors_of(&[("heat.scape", HEAT), ("m.scape", &text)], "m", &[]);
        assert!(
            errors.iter().any(|e| e.starts_with(&format!("{code}: "))),
            "{sections}: {errors:#?}"
        );
    };
    with("misplaced", "equations\n q == p.q;\nend");
    with("unknown-name", "equations\n q == p.x*{1, 'W'};\nend");
    with("unknown-name", "branches\n q : p.r -> *;\nend");
    with("unit-mismatch", "branches\n q : p.q -> *;\nq : e.i -> *;\nend");
    with("domain-mismatch", "connections\n connect(p, e);\nend");
    with("not-a-variable", "branches\n time : p.q -> *;\nend");
    with("type-mismatch", "equations\n q == p;\nend");
}

#[test]
fn a_domain_can_have_equations() {
    let domain = "domain gauge
      variables
        x = {0, 'm'}; half = {0, 'm'};
      end
      variables (Balancing = true)
        f = {0, 'N'};
      end
      equations
        half == x/2;
      end
    end";
    let user = "component user
      nodes
        a = gauge; b = gauge;
      end
      variables
        f = {0, 'N'}; y = {0, 'm'};
      end
      branches
        f : a.f -> *;
      end
      equations
        a.x == {3, 'm'};
        y == b.half;
      end
      connections
        connect(a, b);
      end
    end";
    let files = [("gauge.scape", domain), ("user.scape", user)];
    close(values(&model_of(&files, "user", &[]), 0.0, &["y"])[0], 1.5, 1e-12);
}

/// Each network decides for itself, also where the default alone would decide.
#[test]
fn conditions_of_a_domain_follow_the_values_of_the_network() {
    let domain = "domain gauge
      parameters
        g = 0;
      end
      variables
        x = 0; either = 0; both = 0; after = 0;
      end
      variables (Balancing = true)
        f = 0;
      end
      equations
        either == (if g < 1 || g > 5, 10 else 20 end);
        both == (if g > 1 && g < 5, 30 else 40 end);
        after == (if g < 1, 50 else 60 end);
      end
    end";
    let user = "component user
      parameters
        g = 0;
      end
      nodes
        a = gauge(g = g);
      end
      variables
        f = 0; either = 0; both = 0; after = 0;
      end
      branches
        f : a.f -> *;
      end
      equations
        a.x == 1;
        either == a.either; both == a.both; after == a.after;
      end
    end";
    let files = [("gauge.scape", domain), ("user.scape", user)];
    for (g, wanted) in
        [("0", [10.0, 40.0, 50.0]), ("3", [20.0, 30.0, 60.0]), ("6", [10.0, 40.0, 60.0])]
    {
        let model = model_of(&files, "user", &[("g", g)]);
        assert_eq!(values(&model, 0.0, &["either", "both", "after"]), wanted, "{g}");
    }
}

#[test]
fn bundles_connect_all_their_parts() {
    let pair = "domain pair
      nodes
        a = foundation.electrical.electrical;
        b = foundation.electrical.electrical;
      end
    end";
    let load = "component load
      nodes
        both = pair;
      end
      variables
        i = {0, 'A'}; j = {0, 'A'};
      end
      branches
        i : both.a.i -> *;
        j : both.b.i -> both.a.i;
      end
      equations
        i == both.a.v/{1, 'Ohm'};
        j == (both.b.v - both.a.v)/{2, 'Ohm'};
      end
    end";
    let user = "component user
      nodes
        bus = pair;
      end
      components
        x = load;
        s = foundation.electrical.sources.dc_voltage(v0 = {4, 'V'});
        t = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'});
      end
      connections
        connect(x.both, bus);
        connect(s.p, bus.a);
        connect(t.p, x.both.b);
        connect(s.n, t.n, *);
      end
    end";
    let files = [("pair.scape", pair), ("load.scape", load), ("user.scape", user)];
    assert!(project(&files).check().is_empty(), "{}", text(&project(&files).check()));
    let found = values(&model_of(&files, "user", &[]), 0.0, &["x.i", "x.j", "s.i", "t.i"]);
    for (found, expected) in found.iter().zip([4.0, 1.0, -3.0, -1.0]) {
        close(*found, expected, 1e-9);
    }
    let wrong = user.replace("connect(s.p, bus.a)", "connect(s.p, bus)");
    let files = [("pair.scape", pair), ("load.scape", load), ("user.scape", wrong.as_str())];
    error_of("domain-mismatch", &files, "user", &[]);
}

const GAIN: &str = "component gain
  parameters
    k = 2;
  end
  inputs
    u = {0, 'm'};
  end
  outputs
    y = {0, 'm'};
  end
  equations
    y == k*u;
  end
end";

/// A chain of signals with a part for the last connections.
fn chain(connections: &str) -> String {
    format!(
        "component chain
           parameters
             start = {{7, 'cm'}};
           end
           outputs
             y = {{0, 'mm'}}; raw;
           end
           components
             first = level(value = start); a = gain; b = gain(k = 3);
           end
           connections
             connect(first.out, a.u, b.u, raw);
             {connections}
           end
         end"
    )
}

const LEVEL: &str = "component level
  parameters
    value = {1, 'm'};
  end
  outputs
    out;
  end
  equations
    out == value;
  end
end";

#[test]
fn signals_have_one_source_and_many_targets() {
    let user = chain("connect(b.y, y);");
    let files = [("gain.scape", GAIN), ("level.scape", LEVEL), ("chain.scape", user.as_str())];
    assert!(project(&files).check().is_empty(), "{}", text(&project(&files).check()));
    let model = model_of(&files, "chain", &[]);
    let found = values(&model, 0.0, &["a.y", "y", "raw"]);
    for (found, expected) in found.iter().zip([0.14, 0.21, 0.07]) {
        close(*found, expected, 1e-12);
    }
    let raw = &model.variables[model.variable("raw").unwrap().index()];
    assert!(raw.unit.to_string().contains('m'), "the type comes from the source: {}", raw.unit);
    for (connections, code, part) in [
        ("connect(a.y, y); connect(b.y, y);", "conflicting-sources", "has two sources"),
        ("connect(y, a.y);", "invalid-connection", "must supply a value"),
        ("connect(b.y, a.y);", "invalid-connection", "cannot receive"),
        ("connect(b.y, *);", "domain-mismatch", "no reference"),
        ("connect(b.y);", "argument-count", "two ends"),
        ("connect(a, b.y);", "domain-mismatch", "only nodes, inputs and outputs"),
    ] {
        let user = chain(connections);
        let files = [("gain.scape", GAIN), ("level.scape", LEVEL), ("chain.scape", user.as_str())];
        let message = error_of(code, &files, "chain", &[]);
        assert!(message.contains(part) && message.contains("chain.scape:13:"), "{message}");
    }
    let wrong = LEVEL.replace("{1, 'm'}", "{1, 's'}");
    let user = chain("connect(b.y, y);").replace("(value = start)", "");
    let files =
        [("gain.scape", GAIN), ("level.scape", wrong.as_str()), ("chain.scape", user.as_str())];
    let errors = support::models::errors_of(&files, "chain", &[]);
    assert!(errors[0].starts_with("unit-mismatch: cannot connect a signal in"), "{errors:#?}");
}

#[test]
fn inputs_of_a_model_can_be_set_from_outside() {
    let model = model_of(&[("gain.scape", GAIN)], "gain", &[]);
    let mut simulator = support::models::simulator(&model, support::models::precise());
    simulator.set_input("u", 4.0).unwrap();
    simulator.advance(1.0).unwrap();
    close(simulator.value("y").unwrap(), 8.0, 1e-12);
}

#[test]
fn untyped_inputs_take_what_is_connected() {
    let area = "component area
      inputs
        a; b;
      end
      outputs
        c;
      end
      equations
        c == a*b;
      end
    end";
    let user = "component user
      components
        w = level(value = {2, 'm'}); h = level(value = [1, 2, 3]); x = area; y = area;
      end
      connections
        connect(w.out, x.a, x.b, y.a);
        connect(h.out, y.b);
      end
    end";
    let level = LEVEL.replace("value = {1, 'm'};", "value = {1, 'm'};\n unused = 0;");
    let files = [("area.scape", area), ("level.scape", level.as_str()), ("user.scape", user)];
    let errors = support::models::errors_of(&files, "user", &[]);
    assert_eq!(errors.len(), 1, "a parameter in metres cannot be a pure number: {errors:#?}");
    let user = user.replace("[1, 2, 3]", "{[1, 2, 3], 'm'}");
    let files = [("area.scape", area), ("level.scape", LEVEL), ("user.scape", user.as_str())];
    assert!(project(&files).check().is_empty(), "{}", text(&project(&files).check()));
    let model = model_of(&files, "user", &[]);
    let simulator = started(&model);
    close(simulator.value("x.c").unwrap(), 4.0, 1e-12);
    close(simulator.value("y.c(3)").unwrap(), 6.0, 1e-12);
}

#[test]
fn signals_can_run_through_a_loop() {
    let stage = "component stage
      inputs
        u;
      end
      outputs
        y;
      end
      equations
        y == 2*u;
      end
    end";
    let user = "component user
      parameters
        N = 5;
      end
      components
        s = level(value = {3, 'm'});
      end
      for k = 1:N
        components
          g(k) = stage;
        end
      end
      for k = 1:N-1
        connections
          connect(g(k).y, g(k+1).u);
        end
      end
      connections
        connect(s.out, g(1).u);
      end
    end";
    let files = [("stage.scape", stage), ("level.scape", LEVEL), ("user.scape", user)];
    let back = user.replace("g(k).y, g(k+1).u", "g(k+1).y, g(k).u").replace("g(1).u", "g(N).u");
    let turned = [files[0], files[1], ("user.scape", back.as_str())];
    let model = model_of(&turned, "user", &[]);
    close(values(&model, 0.0, &["g(1).y"])[0], 96.0, 1e-9);
    assert!(project(&files).check().is_empty(), "{}", text(&project(&files).check()));
    let model = model_of(&files, "user", &[]);
    close(values(&model, 0.0, &["g(5).y"])[0], 96.0, 1e-9);
    let last = &model.variables[model.variable("g(5).y").unwrap().index()];
    assert_eq!(last.unit.to_string(), "m");
}
