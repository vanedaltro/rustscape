//! Tables made from data that belong to a network.

mod support;

use support::models::{brief, error_of, failure, model_of, project, text, values};

/// A fluid with a table over two coordinates, one with a single one, and a
/// number.
const FLUID: &str = "domain fluid
  parameters
    at_x = {[0, 1, 2], 'm'};
    at_y = {[0; 10], 's'};
    v = {[0, 100; 10, 110; 20, 120], 'kg'};
    curve = {[0, 2, 4], 'm/s'};
  end
  variables
    p = {0, 'm'};
  end
  variables (Balancing = true)
    q = {0, 'kg/s'};
  end
end";

const PROBE: &str = "component probe
  nodes
    a = fluid;
  end
  variables
    found = {0, 'kg'}; line = {0, 'm/s'}; third = {0, 'm/s'}; q = {0, 'kg/s'};
  end
  intermediates
    whole = tablelookup(a.at_x, a.at_y, a.v, a.p, {2.5, 's'}, interpolation = linear);
  end
  branches
    q : a.q -> *;
  end
  equations
    a.p == {150, 'cm'};
    found == whole;
    line == look(a.at_x, a.curve, a.p);
    third == a.curve(3);
  end
end
function y = look(x, values, at)
  definitions
    y = tablelookup(x, values, at, extrapolation = error);
  end
end";

const SETTINGS: &str = "component settings
  parameters
    x = {[0, 100, 200, 300], 'cm'};
    values = {[0, 4, 8, 12], 'm/s'};
  end
  nodes
    n = fluid(at_x = x, v = {[0, 0; 1000, 1000; 2000, 2000; 3000, 3000], 'g'}, curve = values);
  end
end";

const PAIR: &str = "component pair
  components
    p = probe; s = settings;
  end
  variables
    seen = {0, 'kg'};
  end
  equations
    seen == p.whole;
  end
  connections
    connect(p.a, s.n);
  end
end";

fn files<'a>(probe: &'a str, settings: &'a str) -> [(&'a str, &'a str); 4] {
    [
        ("fluid.scape", FLUID),
        ("probe.scape", probe),
        ("settings.scape", settings),
        ("pair.scape", PAIR),
    ]
}

/// All messages of a model with errors, each of which must have this code.
fn refused(code: &str, files: &[(&str, &str)]) -> String {
    let errors = project(files).model("pair", &[]).err().unwrap_or_default();
    assert!(!errors.is_empty(), "expected `{code}`");
    for error in &errors {
        assert!(brief(error).starts_with(code), "{error}");
    }
    text(&errors)
}

fn close(found: &[f64], expected: &[f64]) {
    for (found, expected) in found.iter().zip(expected) {
        assert!((found - expected).abs() < 1e-9, "{found} is not {expected}");
    }
}

#[test]
fn the_default_data_hold_without_a_source() {
    let model = model_of(&files(PROBE, SETTINGS), "probe", &[]);
    // At x = 1.5 between 10 and 20, a quarter of the way to 110 and 120.
    close(&values(&model, 0.0, &["found", "line", "third"]), &[40.0, 3.0, 4.0]);
}

#[test]
fn a_component_gives_its_network_other_data_of_another_size() {
    let probe = PROBE.replace("third == a.curve(3)", "third == {0, 'm/s'}");
    let model = model_of(&files(&probe, SETTINGS), "pair", &[]);
    close(&values(&model, 0.0, &["p.found", "p.line", "seen"]), &[1.5, 6.0, 1.5]);
}

#[test]
fn wrong_data_are_explained() {
    let probe = PROBE.replace("third == a.curve(3)", "third == {0, 'm/s'}");
    let error = |code: &str, probe: &str, settings: &str| refused(code, &files(probe, settings));
    // Its elements are used as if there were three.
    let message = error("size-mismatch", PROBE, SETTINGS);
    assert!(message.contains("`p.a.curve` has size 1x4"), "{message}");
    // The offending entry is shown in the unit of the domain.
    let falling = SETTINGS.replace("[0, 100, 200, 300]", "[0, 200, 100, 300]");
    let message = error("invalid-table", &probe, &falling);
    assert!(message.contains("number 2 is 2 and number 3 is 1"), "{message}");
    assert!(message.contains("p.a.at_x"), "{message}");
    let short = SETTINGS.replace("; 3000, 3000", "");
    let message = error("invalid-table", &probe, &short);
    assert!(message.contains("has size 3x2") && message.contains("4x2 values"), "{message}");
    let unit = SETTINGS.replace("'cm'", "'s'");
    error("unit-mismatch", &probe, &unit);
    // Data from the network and from elsewhere cannot be mixed.
    let mixed = probe.replace("look(a.at_x,", "look({[0, 1, 2], 'm'},");
    error("not-fixed", &mixed, SETTINGS);
    let part = probe.replace("look(a.at_x, a.curve,", "look(a.at_x(1:2), a.curve(1:2),");
    error("not-fixed", &part, SETTINGS);
}

#[test]
fn two_sources_of_data_are_refused() {
    let both = PAIR.replace("s = settings;", "s = settings; t = settings;");
    let both = both.replace("connect(p.a, s.n)", "connect(p.a, s.n, t.n)");
    let probe = PROBE.replace("third == a.curve(3)", "third == {0, 'm/s'}");
    let mut files = files(&probe, SETTINGS);
    files[3].1 = &both;
    let message = refused("conflicting-sources", &files);
    assert!(message.contains("`s` and `t`"), "{message}");
}

#[test]
fn a_domain_cannot_use_its_own_arrays() {
    let rule = "equations\n assert(p < at_x(3));\nend\nend";
    let fluid = format!("{}{rule}", FLUID.strip_suffix("end").unwrap_or(FLUID));
    let mut files = files(PROBE, SETTINGS);
    files[0].1 = &fluid;
    error_of("misplaced", &files, "probe", &[]);
}

/// An intermediate of a domain is written out where it is used, so there it
/// takes the arrays of the network of that place.
#[test]
fn intermediates_of_a_domain_use_its_arrays() {
    let more = "intermediates\n speed = tablelookup(at_x, curve, p);\nend\nend";
    let fluid = format!("{}{more}", FLUID.strip_suffix("end").unwrap_or(FLUID));
    let probe = PROBE.replace("third == a.curve(3)", "third == a.speed");
    let with = |settings| {
        let mut files = files(&probe, settings);
        files[0].1 = &fluid;
        files
    };
    let model = model_of(&with(SETTINGS), "probe", &[]);
    close(&values(&model, 0.0, &["third"]), &[3.0]);
    // Four points of another component
    let model = model_of(&with(SETTINGS), "pair", &[]);
    close(&values(&model, 0.0, &["p.third"]), &[6.0]);
}

#[test]
fn a_query_outside_the_data_of_a_network_names_the_component() {
    let probe = PROBE.replace("a.p == {150, 'cm'}", "a.p == {1, 'm/s'}*time");
    let model = model_of(&files(&probe, SETTINGS), "probe", &[]);
    let text = failure(&model, 5.0);
    assert!(text.contains("outside its data at 2") && text.contains("covers 0 to 2 [m]"), "{text}");
}

/// Three coordinates and smooth interpolation give what the same data give as
/// a table of the component, inside and outside the data.
#[test]
fn a_smooth_table_over_three_coordinates() {
    let grid = "domain grid
  parameters
    x = {[0, 1], 'm'}; y = {[0, 1], 's'}; z = {[0, 1], 'K'};
    v = {zeros(2, 2, 2), 'kg'};
  end
  variables
    p = {0, 'm'};
  end
  variables (Balancing = true)
    q = {0, 'kg/s'};
  end
end";
    let both = "component both
  parameters
    X = {[0, 1, 2, 4], 'm'}; Y = {[0, 1, 3], 's'}; Z = {[0, 1, 2], 'K'};
    V = {cat(3, [1, 2, 4; 3, 5, 7; 11, 13, 17; 5, 1, 8], [2, 3, 5; 30, 20, 10; 1, 1, 2; 3, 9, 4], ...
        [7, 3, 5; 3, 2, 1; 1, 1, 2; 0, 9, 4]), 'kg'};
  end
  nodes
    a = grid(x = X, y = Y, z = Z, v = V);
  end
  variables
    q = {0, 'kg/s'}; shared = {0, 'kg'}; own = {0, 'kg'}; corner = {0, 'kg'};
  end
  branches
    q : a.q -> *;
  end
  equations
    a.p == {0.37, 'm/s'}*time;
    shared == tablelookup(a.x, a.y, a.z, a.v, a.p, 0.29*time, {0.17, 'K/s'}*time, ...
        interpolation = smooth, extrapolation = linear);
    own == tablelookup(X, Y, Z, V, a.p, 0.29*time, {0.17, 'K/s'}*time, ...
        interpolation = smooth, extrapolation = linear);
    corner == tablelookup(a.x, a.y, a.z, a.v, {2, 'm'}, {1, 's'}, {1, 'K'}, ...
        interpolation = smooth);
  end
end";
    let model = model_of(&[("grid.scape", grid), ("both.scape", both)], "both", &[]);
    for time in [0.7, 3.1, 8.3, 12.0] {
        let found = values(&model, time, &["shared", "own", "corner"]);
        // The third row and second column of the second page is 1.
        close(&found, &[found[1], found[1], 1.0]);
    }
}
