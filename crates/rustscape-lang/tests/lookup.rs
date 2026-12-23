//! Lookup tables, from text to results.

mod support;

use support::models::*;

/// The value of a lookup in a component with an adjustable `at`.
#[track_caller]
fn looked_up(call: &str, at: f64) -> f64 {
    let sections = format!(
        "parameters
           axis = {{[1, 2, 4], 's'}};
           data = {{[10, 20, 0], 'V'}};
           at = {at:?};
         end
         variables
           y = {{0, 'V'}};
         end
         equations
           y == {call};
         end"
    );
    value_at(&sections, 0.0)
}

#[test]
fn one_dimension_with_every_option() {
    let at = "at*{1000, 'ms'}";
    let cases = [
        ("", 1.5, 15.0),
        ("", 3.0, 10.0),
        ("", 5.0, -10.0),
        (", extrapolation = nearest", 5.0, 0.0),
        (", extrapolation = simscape.enum.extrapolation.nearest", 0.0, 10.0),
        (", interpolation = linear, extrapolation = linear", 0.0, 0.0),
        (", extrapolation = error", 1.5, 15.0),
        (", interpolation = smooth", 2.0, 20.0),
        (", interpolation = simscape.enum.interpolation.smooth", 1.0, 10.0),
    ];
    for (options, x, expected) in cases {
        close(looked_up(&format!("tablelookup(axis, data, {at}{options})"), x), expected, 1e-9);
    }
    let smooth = looked_up(&format!("tablelookup(axis, data, {at}, interpolation = smooth)"), 1.5);
    assert!((smooth - 15.0).abs() > 0.1 && smooth > 10.0 && smooth <= 20.0, "{smooth}");
}

/// A function of up to four coordinates that is linear in each.
fn plane(x: &[f64]) -> f64 {
    x.iter().zip([1.0, 10.0, 100.0, 1000.0]).map(|(x, factor)| x * factor).sum()
}

#[test]
fn grids_of_two_to_four_dimensions() {
    let axes = [vec![0.0, 1.0], vec![0.0, 2.0, 3.0], vec![-1.0, 4.0], vec![0.0, 5.0, 6.0, 7.0]];
    let point = [0.25, 2.5, 1.0, 5.5];
    for count in 2..=4 {
        // The first coordinate runs along columns.
        let sizes: Vec<usize> = axes[..count].iter().map(Vec::len).collect();
        let total: usize = sizes.iter().product();
        let numbers: Vec<String> = (0..total)
            .map(|mut position| {
                let mut x = Vec::new();
                for axis in &axes[..count] {
                    x.push(axis[position % axis.len()]);
                    position /= axis.len();
                }
                format!("{:?}", plane(&x))
            })
            .collect();
        let sizes: Vec<String> = sizes.iter().map(ToString::to_string).collect();
        let list = |x: &[f64]| format!("{x:?}");
        let coordinates: Vec<String> = axes[..count].iter().map(|axis| list(axis)).collect();
        let at: Vec<String> =
            point[..count].iter().map(|x| format!("{x:?} + 0*time/{{1, 's'}}")).collect();
        let sections = format!(
            "parameters
               data = reshape([{}], {});
             end
             variables
               y = 0;
             end
             equations
               y == tablelookup({}, data, {});
             end",
            numbers.join(", "),
            sizes.join(", "),
            coordinates.join(", "),
            at.join(", "),
        );
        close(value_at(&sections, 0.0), plane(&point[..count]), 1e-9);
    }
}

#[test]
fn a_query_can_be_an_array_and_vary() {
    let model = model(
        "variables
           y = [0, 0];
           x = {value = 0, priority = priority.high};
         end
         equations
           y == tablelookup([0, 1, 2], [0, 10, 0], [1, 2]*time/{1, 's'});
           der(x) == tablelookup([0, 1, 2], [0, 10, 0], time/{1, 's'})/{1, 's'};
         end",
    );
    let found = values(&model, 0.75, &["y(1)", "y(2)", "x"]);
    close(found[0], 7.5, 1e-9);
    close(found[1], 5.0, 1e-9);
    close(found[2], 5.0 * 0.75 * 0.75, 1e-6);
}

#[test]
fn data_can_be_computed() {
    let model = model(
        "parameters
           scale = {2, 'V'};
           axis = {(0:10)/10, 's'};
         end
         parameters (Access = private)
           data = scale*(axis/{1, 's'}).^2;
         end
         variables
           y = {0, 'V'};
         end
         equations
           y == tablelookup(axis, data, {0.5, 's'});
         end",
    );
    close(values(&model, 0.0, &["y"])[0], 0.5, 1e-9);
    // The table is fixed when the model is built, so what it depends on is.
    let adjustable =
        |name: &str| !model.parameters.iter().find(|p| p.name == name).unwrap().structural;
    assert!(!adjustable("scale") && !adjustable("axis(1)"));
}

#[test]
fn options_can_be_parameters() {
    let files = [(
        "m.scape",
        "import simscape.enum.*;
         component m
         parameters
           outside = extrapolation.nearest;
         end
         variables
           y = 0;
         end
         equations
           y == tablelookup([0, 1], [0, 1], 2, extrapolation = outside);
         end
         end",
    )];
    assert_eq!(values(&model_of(&files, "m", &[]), 0.0, &["y"]), [1.0]);
    let straight = [("outside", "simscape.enum.extrapolation.linear")];
    assert_eq!(values(&model_of(&files, "m", &straight), 0.0, &["y"]), [2.0]);
}

/// Points of a plane at irregular places.
const SCATTERED: &str = "parameters
       xs = {[0, 4, 1, 3, 0, 5], 'm'};
       ys = {[0, 0, 2, 3, 5, 5], 'm'};
       data = {xs/{1, 'm'} + 2*ys/{1, 'm'}, 'K'};
     end
     variables
       y = {0, 'K'};
     end";

#[test]
fn scattered_data_use_a_triangulation() {
    let at = |x: f64, y: f64, options: &str| {
        let sections = format!(
            "{SCATTERED}
             equations
               y == scatteredlookup(xs, ys, data, {{{x:?}, 'm'}}, {{{y:?}, 'm'}}{options});
             end"
        );
        value_at(&sections, 0.0)
    };
    for (x, y) in [(1.0, 1.0), (2.5, 2.0), (3.0, 4.0)] {
        close(at(x, y, ""), x + 2.0 * y, 1e-9);
    }
    close(at(2.0, -1.0, ""), 0.0, 1e-9);
    close(at(2.0, -1.0, ", extrapolation = nearest"), 2.0, 1e-9);

    let space = "variables
           y = 0;
         end
         equations
           y == scatteredlookup([0, 2, 0, 0, 1], [0, 0, 2, 0, 1], [0, 0, 0, 2, 1], [1, 3, 5, 7, 9], 0.25, 0.5, 0.75);
         end";
    // The last point lies inside of the sphere through the others, so every
    // tetrahedron has it as a corner. The one around the query leaves out the
    // second point. Its corners have the weights 0.375, 0.125, 0.25 and 0.25.
    let expected = 0.375 * 1.0 + 0.125 * 5.0 + 0.25 * 7.0 + 0.25 * 9.0;
    close(value_at(space, 0.0), expected, 1e-9);
}

#[test]
fn a_query_outside_of_the_data_stops_the_run() {
    let grid = model(
        "variables
           y = 0;
         end
         equations
           y == tablelookup({[0, 1], 's'}, [0, 1], time, extrapolation = error);
         end",
    );
    let message = failure(&grid, 2.0);
    for part in ["m.scape:6:", "coordinate 1 is 1.0", "covers 0 to 1"] {
        assert!(message.contains(part), "{message}");
    }
    let sections = format!(
        "{SCATTERED}
         equations
           y == scatteredlookup(xs, ys, data, {{1, 'm/s'}}*time, {{1, 'm'}}, extrapolation = error);
         end"
    );
    let message = failure(&model(&sections), 9.0);
    // At y = 1, the edge from (4, 0) to (5, 5) lies at x = 4.2.
    for part in ["m.scape:11:", "coordinate 1 is 4.2", "coordinate 2 is 1 ", "covers 0 to 5"] {
        assert!(message.contains(part), "no `{part}` in {message}");
    }
}

#[test]
fn bad_data_are_reported_where_they_are_written() {
    let sections = |axis: &str, data: &str| {
        format!(
            "parameters
               axis = {axis};
               data = {data};
             end
             variables
               y = 0;
             end
             equations
               y == tablelookup(axis, data, y);
             end"
        )
    };
    let cases = [
        ("[1, 2, 2]", "[1, 2, 3]", 3, "rise or fall"),
        ("[1, 3, 2]", "[1, 2, 3]", 3, "element 3"),
        ("[1, 2, 3]", "[1, 2]", 4, "3 values"),
        ("[1, 2, NaN]", "[1, 2, 3]", 3, ""),
        ("[1, 2, 3]", "[1, NaN, 3]", 4, ""),
        ("[1, 2; 3, 4]", "[1, 2, 3, 4]", 3, "a row or a column"),
    ];
    for (axis, data, line, part) in cases {
        let message = error("invalid-table", &sections(axis, data));
        let first = message.lines().nth(1).unwrap();
        assert!(first.contains(&format!("m.scape:{line}:")), "{message}");
        assert!(message.contains("m.scape:10:") && message.contains(part), "{message}");
    }
    let grid = "variables\n y = 0;\n end\n equations\n y == tablelookup([1, 2], [1, 2, 3], [1, 2; 3, 4], y, y);\n end";
    let message = error("invalid-table", grid);
    assert!(message.contains("2x3") && message.contains("2x2"), "{message}");
}

#[test]
fn mistakes_in_lookups_are_explained() {
    let cases = [
        ("tablelookup([1, 2], [1, 2])", "argument-count", "four"),
        ("tablelookup([1, 2], [1, 2], x, extrapolation = neerest)", "unknown-name", "`nearest`"),
        ("tablelookup([1, 2], [1, 2], x, extrapolate = nearest)", "unknown-name", "extrapolation"),
        (
            "tablelookup([1, 2], [1, 2], x, interpolation = nearest)",
            "unknown-name",
            "linear, smooth",
        ),
        ("tablelookup([1, 2], [1, 2], x, interpolation = 3)", "type-mismatch", "a number"),
        ("tablelookup([x, 2], [1, 2], x)", "not-fixed", "before the run"),
        ("tablelookup('ab', [1, 2], x)", "type-mismatch", "numbers"),
        ("tablelookup({[1, 2], 's'}, [1, 2], x)", "unit-mismatch", "coordinate"),
        ("scatteredlookup([1, 2], [1, 2], x)", "argument-count", "third"),
        ("scatteredlookup([1, 2, 3], [1, 2], [1, 2, 3], x, x)", "invalid-table", "1x2"),
        ("scatteredlookup([1, 2, 3], [1, 2, 3], [1, 2, 3], x, x)", "invalid-table", ""),
        (
            "scatteredlookup([0, 1, 0], [0, 0, 1], [1, 2, 3], x, x, interpolation = linear)",
            "unknown-name",
            "extrapolation",
        ),
    ];
    for (call, code, part) in cases {
        let message =
            error(code, &format!("variables\n x = 0;\n end\n equations\n x == {call};\n end"));
        assert!(message.contains(part) && message.contains("m.scape:6:"), "{call}: {message}");
    }
}

#[test]
fn compatible_files_have_no_error_outside_scattered_data() {
    let text = component(&format!(
        "{SCATTERED}
         equations
           y == scatteredlookup(xs, ys, data, {{1, 'm'}}, {{1, 'm'}}, extrapolation = error);
         end"
    ));
    let message = error_of("scape-only", &[("m.ssc", &text)], "m", &[]);
    assert!(message.contains("m.ssc:11:") && message.contains(".scape"), "{message}");
}
