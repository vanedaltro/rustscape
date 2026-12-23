//! Components in components, inheritance, arrays and loops.

mod support;

use support::models::{close, error, error_of, model_of, started, values};

const CELL: &str = "component cell < foundation.electrical.branch
  parameters
    R = {1, 'Ohm'};
    taps = 1;
  end
  variables
    part = zeros(taps, 1);
  end
  equations
    v == R*i;
    part == ones(taps, 1);
  end
end";

#[test]
fn a_component_inherits_from_the_library() {
    let user = "component user\ncomponents\n c = cell;\nend\nconnections\n connect(c.p, c.n, *);\nend\nend";
    let model = model_of(&[("cell.ssc", CELL), ("user.ssc", user)], "user", &[]);
    let names: Vec<&str> = model.variables.iter().map(|v| v.name.as_str()).collect();
    assert!(names.contains(&"c.i") && names.contains(&"c.v"), "{names:?}");
    assert!(names.contains(&"c.p.v"), "both terminals are on this node: {names:?}");
}

/// A parent with several cells, given the lines that declare and use them.
fn bank(sections: &str) -> String {
    format!(
        "component bank
           parameters
             R = {{2, 'Ohm'}};
             N = 3;
             factors = [1, 2, 4];
           end
           {sections}
         end"
    )
}

#[test]
fn values_from_the_parent_follow_its_parameters() {
    let bank = bank(
        "components
           s = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'});
           c = cell(R = 3*R, taps = N - 1);
         end
         connections
           connect(s.p, c.p);
           connect(s.n, c.n, *);
         end",
    );
    let files = [("cell.scape", CELL), ("bank.scape", bank.as_str())];
    let model = model_of(&files, "bank", &[]);
    close(values(&model, 0.0, &["c.i"])[0], 1.0, 1e-12);
    assert!(model.variable("c.part(2)").is_some() && model.variable("c.part(3)").is_none());
    let model = model_of(&files, "bank", &[("R", "4 Ohm"), ("N", "5")]);
    close(values(&model, 0.0, &["c.i"])[0], 0.5, 1e-12);
    assert!(model.variable("c.part(4)").is_some());
    // The size of the child depends on N, so N is structural and R is not.
    let structural: Vec<&str> =
        model.parameters.iter().filter(|p| p.structural).map(|p| p.name.as_str()).collect();
    assert_eq!(structural, ["N", "c.taps"]);
}

#[test]
fn arrays_of_components_can_have_two_dimensions() {
    let bank = bank(
        "nodes
           top = foundation.electrical.electrical;
         end
         components
           s = foundation.electrical.sources.dc_voltage(v0 = {8, 'V'});
         end
         connections
           connect(s.p, top);
           connect(s.n, *);
         end
         for i = 1:2
           for j = 1:N
             components
               c(i, j) = cell(R = R*i*factors(j));
             end
             connections
               connect(c(i, j).p, top);
               connect(c(i, j).n, *);
             end
           end
         end
         variables
           total = {0, 'A'}; last = {0, 'A'};
         end
         equations
           total == sum([c.i]);
           last == c(end, end).i;
         end",
    );
    let files = [("cell.scape", CELL), ("bank.scape", bank.as_str())];
    let model = model_of(&files, "bank", &[]);
    let found = values(&model, 0.0, &["total", "last", "c(1,2).i"]);
    for (found, expected) in found.iter().zip([4.0 * 1.75 * 1.5, 0.5, 2.0]) {
        close(*found, expected, 1e-9);
    }
}

#[test]
fn wrong_loops_are_refused() {
    let with = |code: &str, sections: &str| {
        let bank = bank(sections);
        error_of(code, &[("cell.scape", CELL), ("bank.scape", bank.as_str())], "bank", &[])
    };
    with("missing-element", "for i = 2:3\n components\n c(i) = cell;\n end\n end");
    with("duplicate-name", "for i = 1:3\n components\n c(1) = cell;\n end\n end");
    with("duplicate-name", "for i = 1:3\n components\n c = cell;\n end\n end");
    with("invalid-range", "for i = 0:0.5:3\n components\n c(i) = cell;\n end\n end");
    with("index-out-of-range", "for i = 0:3\n components\n c(i) = cell;\n end\n end");
    with(
        "index-out-of-range",
        "for i = 1:2\n components\n c(i) = cell;\n end\n end\n connections\n connect(c(3).p, *);\n end",
    );
    with("invalid-value", "for i = 1:1e9\n components\n c(i) = cell;\n end\n end");
}

#[test]
fn deep_nesting_ends_with_an_error() {
    let chain: Vec<String> = (1..5000).map(|k| format!("p{k} = p{} + 1;", k + 1)).collect();
    let chain = chain.join("\n");
    let sections = format!("parameters\n p0 = p1;\n {chain}\n p5000 = 1;\n end");
    error("too-complex", &sections);
}

#[test]
fn bases_contribute_equations_and_connections() {
    let base = "component base
      parameters
        R = {5, 'Ohm'};
      end
      nodes
        p = foundation.electrical.electrical;
      end
      components
        load = foundation.electrical.elements.resistor(R = R);
      end
      connections
        connect(load.p, p);
        connect(load.n, *);
      end
    end";
    let derived = "component derived < base
      components
        s = foundation.electrical.sources.dc_voltage(v0 = {10, 'V'});
      end
      connections
        connect(s.p, p);
        connect(s.n, *);
      end
    end";
    let files = [("base.scape", base), ("derived.scape", derived)];
    let model = model_of(&files, "derived", &[("R", "20 Ohm")]);
    close(started(&model).value("load.i").unwrap(), 0.5, 1e-12);
    let again =
        derived.replace("components\n", "parameters\n R = {1, 'Ohm'};\n end\n components\n");
    let files = [("base.scape", base), ("derived.scape", again.as_str())];
    let message = error_of("duplicate-name", &files, "derived", &[]);
    assert!(message.contains("base.scape:3:"), "{message}");
}

#[test]
fn unused_branches_may_not_fit_but_must_have_known_names() {
    let sections = |inside: &str| {
        format!(
            "component m\nparameters\n N = 1;\n k = [1, 2, 3];\nend\nvariables\n y = 0;\nend
             equations\n y == if N > 1, {inside} else k(1) end;\nend\nend"
        )
    };
    let fits = sections("k(N + 3)");
    let model = model_of(&[("m.scape", &fits)], "m", &[]);
    close(values(&model, 0.0, &["y"])[0], 1.0, 0.0);
    let unknown = sections("kk(N)");
    error_of("unknown-name", &[("m.scape", &unknown)], "m", &[]);
}

#[test]
fn parameters_that_follow_others_follow_the_parent() {
    let filter = "component filter
      parameters
        gains = [1, 2, 3];
        order = numel(gains);
        half = {2, 's'};
        whole = 2*half;
      end
      variables
        y = zeros(order, 1); t = {0, 's'};
      end
      equations
        y == gains.';
        t == whole;
      end
    end";
    let user = "component user
      parameters
        first = 7;
        rest = [8, 9, 10];
        pause = {1, 'min'};
      end
      components
        a = filter;
        b = filter(gains = [first, rest], half = pause/2);
        c = filter(whole = pause);
      end
    end";
    let files = [("filter.scape", filter), ("user.scape", user)];
    let model = model_of(&files, "user", &[]);
    let found = values(&model, 0.0, &["a.y(3)", "a.t", "b.y(1)", "b.y(4)", "b.t", "c.t"]);
    assert_eq!(found, [3.0, 4.0, 7.0, 10.0, 60.0, 60.0]);
    assert!(model.variable("a.y(4)").is_none());
    let changed = [("rest", "[1, 2]"), ("pause", "4 s")];
    let model = model_of(&files, "user", &changed);
    assert_eq!(values(&model, 0.0, &["b.y(3)", "b.t", "c.t"]), [2.0, 4.0, 4.0]);
    assert!(model.variable("b.y(4)").is_none());
}

#[test]
fn a_part_can_be_checked_by_conditions_of_its_parent() {
    let picker = "component picker
      parameters
        kind = 'fast';
        rate = {1, 's'};
      end
      variables
        y = 0;
      end
      if strcmp(kind, 'fast')
        equations
          y == rate/{1, 's'};
        end
      else
        equations
          y == -rate/{1, 's'};
        end
      end
    end";
    let user = "component user
      components
        a = picker(rate = {3, 's'}); b = picker(kind = 'slow', rate = {4, 's'});
      end
    end";
    let files = [("picker.scape", picker), ("user.scape", user)];
    assert_eq!(values(&model_of(&files, "user", &[]), 0.0, &["a.y", "b.y"]), [3.0, -4.0]);
    let changed = [("kind", "'slow'"), ("rate", "2 s")];
    assert_eq!(values(&model_of(&files, "picker", &changed), 0.0, &["y"]), [-2.0]);
}

#[test]
fn members_of_missing_sections_are_explained() {
    let sections = "parameters
           n = 2;
           fast = false;
         end
         for k = 1:LAST
           components
             r(k) = foundation.electrical.elements.resistor;
           end
         end
         if fast
           parameters
             extra = 3;
           end
         end
         variables
           x = 0;
         end
         equations
           x == numel(r) + SECOND;
         end";
    // A wrong range has one error, not one for each use of the array.
    let wrong = sections.replace("LAST", "last").replace("SECOND", "1");
    assert!(error("unknown-name", &wrong).contains("m.scape:6:"));
    let absent = sections.replace("LAST", "n").replace("SECOND", "extra");
    assert!(
        error("unknown-name", &absent).contains("condition"),
        "{}",
        error("unknown-name", &absent)
    );
}
