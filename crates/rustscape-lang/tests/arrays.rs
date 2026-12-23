//! Element-wise conditionals, arrays of nodes, and changes to inherited
//! members.

mod support;

use support::models::*;

#[test]
fn a_vector_is_limited_element_by_element() {
    let model = model(
        "variables
           u = {[0, 0, 0], 'V'};
           y = {[0, 0, 0], 'V'};
           z = {[0, 0, 0], 'V'};
           w = [0, 0, 0];
         end
         parameters
           most = {2, 'V'};
           table = .if [1, 5, 9] > 4, [10, 20, 30] .else 0 .end;
         end
         equations
           u == {[1, 2, 3], 'V/s'}*time;
           y == .if u > most, most .elseif u < {-1, 'V'}, {-1, 'V'} .else u .end;
           z/{1, 'V'} == .if u > most; most/{1, 'V'}; .else 10*u/{1, 'V'} .end;
           let
             part = .if u > most, 1 .else u/most .end;
           in
             w == part + table;
           end
         end",
    );
    let names = ["y(1)", "y(2)", "y(3)", "z(1)", "z(2)", "z(3)", "w(1)", "w(2)", "w(3)"];
    let found = values(&model, 0.9, &names);
    let expected = [0.9, 1.8, 2.0, 9.0, 18.0, 2.0, 0.45, 20.9, 31.0];
    for (found, expected) in found.iter().zip(expected) {
        close(*found, expected, 1e-9);
    }
}

#[test]
fn mistakes_in_elementwise_conditionals_are_explained() {
    let with =
        |equation: &str| format!("variables\n x = [0, 0];\n end\n equations\n {equation}\n end");
    let cases = [
        ("x == .if x > 1, [1, 2, 3] .else 2 .end;", "size-mismatch", "1x3"),
        ("x == .if x > 1, 1 .elseif [1, 2, 3] > 2, 3 .else 2 .end;", "size-mismatch", "1x3"),
        ("x == .if x > 1, {1, 'V'} .else 2 .end;", "unit-mismatch", "V"),
        (".if x > 1\n x == 1;\n .else\n x == 2;\n .end", "not-an-equation", "left == right"),
    ];
    for (equation, code, part) in cases {
        let message = error(code, &with(equation));
        assert!(message.contains(part), "{message}");
    }
}

// --- Arrays of nodes

const CELL: &str = "component cell < foundation.electrical.branch
  parameters
    R = {1, 'Ohm'};
  end
  equations
    v == i*R;
  end
end";

/// A component with `n` parallel resistors between two arrays of nodes.
fn harness(a: &str, b: &str) -> String {
    format!(
        "component harness
           parameters
             n = 3;
           end
           for k = 1:n
             nodes
               p(k) = foundation.electrical.electrical;
             end
             components (ExternalAccess = observe)
               wire(k) = cell(R = {{k, 'Ohm'}});
             end
           end
           nodes
             q = foundation.electrical.electrical;
           end
           connections
             connect({a}, {b});
           end
           for k = 1:n
             connections
               connect(wire(k).n, q);
             end
           end
         end"
    )
}

/// A source of 6 V that drives every wire of a harness in turn.
const BENCH: &str = "component bench
  components
    one = harness;
    source = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'});
  end
  connections
    connect([source.p, source.p, source.p], one.p);
    connect(one.q, source.n, *);
  end
end";

#[test]
fn arrays_of_nodes_are_connected_element_by_element() {
    for (a, b) in [
        ("p", "[wire.p]"),
        ("[p(1), p(2:n)]", "cat(2, wire.p)"),
        ("p(end:-1:1)", "[wire([3, 2, 1]).p]"),
    ] {
        let text = harness(a, b);
        let files =
            [("harness.scape", text.as_str()), ("cell.scape", CELL), ("bench.scape", BENCH)];
        let found =
            values(&model_of(&files, "bench", &[]), 0.0, &["one.wire(1).i", "one.wire(3).i"]);
        close(found[0], 6.0, 1e-9);
        close(found[1], 2.0, 1e-9);
    }
}

#[test]
fn a_chain_can_be_connected_at_once() {
    let text = "component chain
      parameters
        n = 4;
      end
      nodes
        a = foundation.electrical.electrical;
        b = foundation.electrical.electrical;
      end
      for k = 1:n
        components
          cells(k) = cell;
        end
      end
      connections
        connect([a, cells.n], [cells.p, b]);
      end
    end";
    let bench = "component bench
      components
        all = chain;
        source = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'});
      end
      connections
        connect(source.p, all.a);
        connect(all.b, source.n, *);
      end
    end";
    for (n, current) in [("4", 1.5), ("1", 6.0)] {
        let chain = text.replace("n = 4", &format!("n = {n}"));
        let files = [("chain.scape", chain.as_str()), ("cell.scape", CELL), ("bench.scape", bench)];
        let name = if n == "1" { "all.cells.i" } else { "all.cells(2).i" };
        close(values(&model_of(&files, "bench", &[]), 0.0, &[name])[0], current, 1e-9);
    }
}

#[test]
fn arrays_of_different_sizes_do_not_connect() {
    let text = "component m
      for k = 1:10
        nodes
          p(k) = foundation.electrical.electrical;
        end
      end
      for k = 1:12
        nodes
          q(k) = foundation.electrical.electrical;
        end
      end
      connections
        connect(p, q);
      end
    end";
    let message = error_of("size-mismatch", &[("m.scape", text)], "m", &[]);
    assert!(message.contains("1x10") || message.contains("10x1"), "{message}");
    assert!(message.contains("1x12") || message.contains("12x1"), "{message}");
    assert!(message.contains("m.scape:13:"), "{message}");
    for ports in ["p, q(1)", "p, *", "p(1:3), q(1:2)"] {
        let text = text.replace("p, q", ports);
        error_of("size-mismatch", &[("m.scape", &text)], "m", &[]);
    }
    error_of("index-out-of-range", &[("m.scape", &text.replace("p, q", "p(11), q(1)"))], "m", &[]);
}

#[test]
fn branches_and_variables_use_arrays_of_nodes() {
    let text = "component star
      for k = 1:2
        nodes
          p(k) = foundation.electrical.electrical;
        end
      end
      variables
        i = {[0, 0], 'A'};
        v = {[0, 0], 'V'};
      end
      branches
        i : p.i -> *;
      end
      equations
        v == [p(1).v, p(2).v];
        v == {[2, 3], 'Ohm'}.*i;
      end
    end";
    let bench = "component bench
      components
        star = star;
        source = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'});
      end
      connections
        connect(source.p, star.p(1), star.p(2));
        connect(source.n, *);
      end
    end";
    let files = [
        ("star.scape", text),
        ("bench.scape", &bench.replace("star = star", "hub = star").replace("star.p", "hub.p")),
    ];
    let found = values(&model_of(&files, "bench", &[]), 0.0, &["hub.i(1)", "hub.i(2)"]);
    close(found[0], 3.0, 1e-9);
    close(found[1], 2.0, 1e-9);
}

#[test]
fn arrays_can_be_arranged_without_loops() {
    let text = "component bench
      parameters
        n = 3;
      end
      nodes
        top = foundation.electrical.electrical;
        low = repmat(foundation.electrical.electrical, 1, n);
      end
      components
        source = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'});
        upper = repmat(cell(R = {2, 'Ohm'}), [1, n]);
        lower = repmat(cell, [1, n]);
      end
      variables
        y = 0;
        z = 0;
      end
      connections
        connect(source.p, top);
        connect(repmat(top, 1, n), [upper.p]);
        connect([upper.n], low, reshape([lower.p], 1, n));
        connect(lower.n, source.n, *);
      end
      equations
        y == numel(upper) + 10*size(low, 2) + 100*ndims(top);
        z == sum([upper.i])/{1, 'A'};
      end
    end";
    let files = [("bench.scape", text), ("cell.scape", CELL)];
    let model = model_of(&files, "bench", &[]);
    let found = values(&model, 0.0, &["upper(2).i", "y", "z"]);
    for (found, expected) in found.iter().zip([2.0, 233.0, 6.0]) {
        close(*found, expected, 1e-9);
    }
    for (old, new, code) in [
        ("lower = repmat(cell, [1, n])", "lower = repmat(cell, [1, 0])", "missing-element"),
        ("repmat(top, 1, n)", "repmat(top, 1, 2)", "size-mismatch"),
        ("[upper.n], low", "[upper.n, 1], low", "type-mismatch"),
        ("[upper.n], low", "[upper.n, upper], low", "domain-mismatch"),
        ("repmat(top, 1, n)", "upper", "domain-mismatch"),
    ] {
        assert!(text.contains(old), "{old}");
        let text = text.replace(old, new);
        error_of(code, &[("bench.scape", &text), ("cell.scape", CELL)], "bench", &[]);
    }
}

// --- Changes to inherited members

const BASE: &str = "component base
  parameters
    a = {1, 'V'};
    kind = 'plain';
  end
  parameters (Access = private)
    secret = 1;
  end
  parameters (Access = protected)
    inner = 5;
  end
  variables
    x = {value = {1, 'V'}, priority = priority.low};
    y = {0, 'V'};
    z = {0, 'V'};
  end
  intermediates
    drive = 2*a;
  end
  equations
    der(x) == {0, 'V/s'};
    y == a;
    z == drive*inner;
  end
end";

#[track_caller]
fn changed(text: &str) -> rustscape_ir::Model {
    model_of(&[("m.scape", text), ("base.scape", BASE)], "m", &[])
}

#[test]
fn defaults_targets_and_intermediates_can_be_changed() {
    let model = changed(
        "component m < base(a = {500, 'mV'}, x.value = {b, 'V'}, x.priority = priority.high, drive = 3*a, inner = 2)
           parameters
             b = 7;
           end
         end",
    );
    let found = values(&model, 0.0, &["x", "y", "z"]);
    assert_eq!(found, [7.0, 0.5, 3.0]);
    let grouped =
        changed("component m < base(x = {value = {3, 'V'}, priority = priority.high})\nend");
    assert_eq!(values(&grouped, 0.0, &["x", "z"]), [3.0, 10.0]);
}

#[test]
fn instances_use_the_changed_default_and_can_change_it_again() {
    let files = [
        ("base.scape", BASE),
        ("mid.scape", "component mid < base(a = {2, 'V'})\nend"),
        ("top.scape", "component top < mid(a = {3, 'V'})\nend"),
        (
            "m.scape",
            "component m\ncomponents\n u = mid;\n v = top;\n w = top(a = {4, 'V'});\n end\nend",
        ),
    ];
    let found = values(&model_of(&files, "m", &[]), 0.0, &["u.y", "v.y", "w.y"]);
    assert_eq!(found, [2.0, 3.0, 4.0]);
    let given = model_of(&files, "top", &[("a", "9 V")]);
    assert_eq!(values(&given, 0.0, &["y"]), [9.0]);
}

#[test]
fn private_members_and_access_cannot_be_changed() {
    let cases = [
        ("secret = 2", "access", "`secret` is private"),
        ("inner.Access = public", "access", "`inner`"),
        ("a.priority = priority.high", "access", "no priority"),
        ("a = {1, 'A'}", "unit-mismatch", "`V`"),
        ("kind = 3", "type-mismatch", "text"),
        ("draive = 3", "unknown-name", "`drive`"),
        ("x.valeu = 3", "unknown-name", "`value`"),
        ("a = {1, 'V'}, a = {2, 'V'}", "duplicate-name", "twice"),
        ("a = x", "not-fixed", "only on parameters"),
    ];
    for (change, code, part) in cases {
        let text = format!("component m < base({change})\nend");
        let files = [("m.scape", text.as_str()), ("base.scape", BASE)];
        let message = error_of(code, &files, "m", &[]);
        assert!(message.contains(part) && message.contains("m.scape:1:"), "{message}");
    }
    let public = "component m < base\nparameters\n inner = 5;\nend\nend";
    let message =
        error_of("duplicate-name", &[("m.scape", public), ("base.scape", BASE)], "m", &[]);
    assert!(message.contains("`inner`") && message.contains("base.scape:10:"), "{message}");
}

#[test]
fn a_change_to_an_optional_member_waits_for_it() {
    let base = "component base
      parameters
        hot = false;
      end
      variables
        y = 0;
      end
      if hot
        parameters
          level = 1;
        end
        equations
          y == level;
        end
      else
        equations
          y == 0;
        end
      end
    end";
    let files = [("m.scape", "component m < base(level = 5)\nend"), ("base.scape", base)];
    assert_eq!(values(&model_of(&files, "m", &[]), 0.0, &["y"]), [0.0]);
    let hot = model_of(&files, "m", &[("hot", "true")]);
    assert_eq!(values(&hot, 0.0, &["y"]), [5.0]);
}

#[test]
fn a_parent_sets_the_scale_and_limits_of_a_part() {
    let main = "component m\ncomponents\n b = base(x.nominal = {20, 'mV'}, y.imin = {-1, 'V'}, y.imax = {5, 'V'});\nend\nend";
    let model = model_of(&[("m.scape", main), ("base.scape", BASE)], "m", &[]);
    let of = |name: &str| model.variables.iter().find(|v| v.name == name).unwrap();
    assert_eq!(of("b.x").nominal, Some(0.02));
    assert_eq!(of("b.y").bounds, Some((-1.0, 5.0)));
    for (setting, code) in [
        ("x.nominal = {1, 'A'}", "unit-mismatch"),
        ("x.nominal = {-1, 'V'}", "invalid-nominal"),
        ("x = {imin = {2, 'V'}, imax = {1, 'V'}}", "invalid-bounds"),
        ("a.nominal = {1, 'V'}", "access"),
    ] {
        let main = format!("component m\ncomponents\n b = base({setting});\nend\nend");
        error_of(code, &[("m.scape", &main), ("base.scape", BASE)], "m", &[]);
    }
}
