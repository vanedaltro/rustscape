//! Assertions, annotations, and every row about the language in
//! `docs/compatibility.md`.

mod support;

use rustscape_ir::Severity;
use rustscape_solve::Settings;
use support::models::*;

// --- Assertions

/// A tank that drains and must not run dry.
fn tank(assertion: &str) -> String {
    format!(
        "component tank
  variables
    level = {{value = {{1, 'm'}}, priority = priority.high}};
  end
  equations
    der(level) == {{-0.1, 'm/s'}};
    {assertion}
  end
end"
    )
}

const PLANT: &str = "component plant\ncomponents\n north = tank;\nend\nend";

#[test]
fn a_failed_check_stops_the_run_and_says_where() {
    let text = tank("assert(level > {30, 'cm'}, 'the tank runs dry');");
    let model = model_of(&[("tank.scape", &text), ("plant.scape", PLANT)], "plant", &[]);
    let message = failure(&model, 20.0);
    for part in ["the tank runs dry", "`north`", "tank.scape:7:", "at 7"] {
        assert!(message.contains(part), "`{part}` is not in {message}");
    }
}

#[test]
fn a_check_without_a_message_shows_its_condition() {
    let model = model_of(&[("tank.scape", &tank("assert(level > {0.3, 'm'});"))], "tank", &[]);
    let message = failure(&model, 20.0);
    assert!(message.contains("`level > {0.3, 'm'}`"), "{message}");
}

#[test]
fn the_action_of_a_check_can_be_chosen() {
    let with = |rest: &str| {
        let text = tank(&format!("assert(level > {{0.3, 'm'}}, 'dry', {rest});"));
        let text = format!("import simscape.enum.assert.action;\n{text}");
        model_of(&[("tank.scape", &text)], "tank", &[])
    };
    for (rest, warnings) in [
        ("Action = action.warn", 1),
        ("Action = simscape.enum.assert.action.none", 0),
        ("Warn = true", 1),
    ] {
        let mut run = simulator(&with(rest), Settings::default());
        run.advance(9.0).unwrap();
        assert_eq!(run.warnings().len(), warnings, "{rest}");
    }
    for rest in ["Action = action.error", "Warn = false"] {
        assert!(failure(&with(rest), 9.0).contains("dry"));
    }
}

#[test]
fn checks_can_stand_in_every_kind_of_equation() {
    // Only one branch of a conditional is active.
    let text = tank("if level > {0.5, 'm'}\n assert(level > {2, 'm'}, 'low');\n else\n end");
    assert!(failure(&model_of(&[("tank.scape", &text)], "tank", &[]), 1.0).contains("low"));
    let text = tank("if level < {0.5, 'm'}\n assert(time > {6, 's'}, 'soon');\n else\n end");
    assert!(failure(&model_of(&[("tank.scape", &text)], "tank", &[]), 7.0).contains("soon"));

    // A check of the start ends after it.
    let start = |limit: &str| {
        let text = tank("");
        let checks = format!(
            "equations (Initial = true)\n assert(level > {{{limit}, 'm'}}, 'at the start');\nend\nend"
        );
        let text = format!("{}{checks}", text.strip_suffix("end").unwrap());
        model_of(&[("tank.scape", &text)], "tank", &[])
    };
    close(values(&start("0.9"), 5.0, &["level"])[0], 0.5, 1e-9);
    assert!(failure(&start("1.1"), 5.0).contains("at the start"));

    // A domain checks its own variables.
    let pipe = "domain pipe\nvariables\n p = {1, 'bar'};\nend\nvariables (Balancing = true)\n q = {0, 'l/s'};\nend\nequations\n assert(p > {0, 'bar'}, 'negative pressure');\nend\nend";
    let pump = "component pump\nnodes\n a = pipe;\nend\nvariables\n q = {0, 'l/s'};\nend\nbranches\n q : a.q -> *;\nend\nequations\n a.p == {1, 'bar'} - time*{1, 'bar/s'};\nend\nend";
    let pump = model_of(&[("pipe.scape", pipe), ("pump.scape", pump)], "pump", &[]);
    let message = failure(&pump, 2.0);
    assert!(
        message.contains("negative pressure") && message.contains("pipe.scape:9:"),
        "{message}"
    );

    // `all` joins the elements of an array.
    let sections = "variables\n x = [1, 2];\n y = 0;\n end\n equations\n x == [1, 2];\n y == 1;\n assert(all(x > 1), 'small');\n end";
    assert!(failure(&model(sections), 1.0).contains("small"));
}

#[test]
fn mistakes_in_checks_are_explained() {
    let cases = [
        ("assert()", "argument-count", "1 or 2"),
        ("assert([level, level] > {1, 'm'})", "size-mismatch", "`all`"),
        ("assert(level > {1, 'm'}, 3)", "type-mismatch", "must be text"),
        ("assert(level > {1, 'm'}, 'a', Action = 3)", "type-mismatch", "`warn`"),
        ("assert(level > {1, 'm'}, 'a', Warn = true, Action = 3)", "argument-count", "together"),
        ("assert(level > {1, 'm'}, 'a', Acton = 3)", "unknown-name", "Action"),
    ];
    for (assertion, code, part) in cases {
        let text = tank(&format!("{assertion};"));
        let message = error_of(code, &[("tank.scape", &text)], "tank", &[]);
        assert!(message.contains(part) && message.contains("tank.scape:7:"), "{message}");
    }
}

// --- Annotations

const HEATER: &str = "component heater
  parameters
    power = {20, 'W'};
  end
  nodes
    p = foundation.electrical.electrical;   % +
  end
  variables
    x = {0, 'J'};
  end
  equations
    der(x) == power;
  end
  connections
    connect(p, *);
  end
  ANNOTATIONS
end";

#[test]
fn settings_for_the_look_have_no_effect() {
    let plain = HEATER.replace("ANNOTATIONS", "");
    let looks = "annotations
    p : Side = right;
    power : UnitDropdown = {'W', 'kW'};
    Icon = 'heater.svg';
    UILayout = [UIGroup('Main', power)]
  end";
    let marked = HEATER.replace("ANNOTATIONS", looks);
    // The first line of the changed part is behind everything else.
    let build = |text: &str| model_of(&[("heater.ssc", text)], "heater", &[]);
    let (plain, marked) = (build(&plain), build(&marked));
    assert_eq!(plain.dump(), marked.dump());
    assert_eq!(marked.warnings, []);
    assert_eq!(values(&marked, 2.0, &["x"]), values(&plain, 2.0, &["x"]));
}

#[test]
fn a_fault_annotation_gives_a_note_and_the_equations_run() {
    let text = "component fuse
  parameters
    armed = true;
  end
  variables
    x = {0, 'C'};
  end
  variables (Event = true)
    broken = 0;
  end
  events
    when edge(armed && time > {1, 's'})
      broken = 1;
    end
  end
  equations
    der(x) == if broken > 0, {0, 'A'} else {2, 'A'} end;
  end
  annotations
    Faults = Fault('Blown', armed, simscape.fault.triggertype.temporal);
  end
end";
    let model = model_of(&[("fuse.ssc", text)], "fuse", &[]);
    close(values(&model, 3.0, &["x"])[0], 2.0, 1e-6);
    let notes: Vec<_> = model.warnings.iter().collect();
    assert_eq!(notes.len(), 1, "{}", self::text(&model.warnings));
    assert_eq!(notes[0].severity, Severity::Note);
    let note = notes[0].to_string();
    assert!(note.contains("not available") && note.contains("fuse.ssc:20:"), "{note}");
}

#[test]
fn mistakes_in_annotations_are_explained() {
    let with = |line: &str| {
        let text = HEATER.replace("ANNOTATIONS", &format!("annotations\n {line}\n end"));
        errors_of(&[("heater.scape", &text)], "heater", &[])
    };
    assert!(with("Icn = 'heater.svg';")[0].starts_with("unknown-attribute"));
    assert!(with("pover : Side = left;")[0].starts_with("unknown-name"));
    assert!(with("power : ExternalAccess = maybe;")[0].starts_with("invalid-attribute"));
}

// --- The published list

/// What a construct of the list does in this version.
enum Expected {
    /// It compiles, runs to 1 s, and `y` has this value.
    Value(f64),
    /// It gives an error with this code, at a place.
    Error(&'static str),
}
use Expected::{Error, Value};

/// Sources for `m.ssc` and other files, for one row of the list.
type Case = (&'static str, &'static [(&'static str, &'static str)], Expected);

/// `m.ssc` with these sections.
fn sections(text: &str) -> String {
    let whole = ["component ", "import "].iter().any(|word| text.starts_with(word));
    if whole { text.to_owned() } else { component(text) }
}

const PAIR: (&str, &str) = (
    "pair.ssc",
    "domain pair\nnodes\n a = foundation.electrical.electrical;\n b = foundation.electrical.electrical;\nend\nend",
);
const OIL: (&str, &str) = (
    "oil.ssc",
    "domain oil\nparameters\n rho = {800, 'kg/m^3'};\nend\nvariables\n p = {0, 'Pa'};\nend\nvariables (Balancing = true)\n q = {0, 'kg/s'};\nend\nintermediates\n head = p/rho;\nend\nequations\n assert(p < {1, 'GPa'});\nend\nend",
);
const HALF: (&str, &str) = (
    "tools/half.ssc",
    "function y = half(x)\n definitions\n y = part(x);\n end\nend\nfunction y = part(x)\n definitions\n y = x/2;\n end\nend",
);
const FINISH: (&str, &str) =
    ("finish.m", "classdef finish < int32\n enumeration\n rough (0)\n fine (3)\n end\nend");

#[rustfmt::skip]
const CASES: &[Case] = &[
    ("Component and domain files, namespaces, imports",
        &[("m.ssc", "import tools.*;\ncomponent m\nvariables\n y = 0;\nend\nequations\n y == half(6);\nend\nend"), HALF], Value(3.0)),
    ("Bundled (composite) domains",
        &[("m.ssc", "nodes\n n = pair;\nend\nvariables\n y = {0, 'V'};\nend\nconnections\n connect(n.a, s.p);\n connect(n.b, s.n, *);\nend\ncomponents\n s = foundation.electrical.sources.dc_voltage(v0 = {2, 'V'});\nend\nequations\n y == n.a.v - n.b.v;\nend"), PAIR], Value(2.0)),
    ("Domain parameters set by a source component",
        &[("m.ssc", "nodes\n n = oil(rho = {900, 'kg/m^3'});\nend\nvariables\n y = {0, 'kg/m^3'};\nend\nequations\n n.p == {0, 'Pa'};\n y == n.rho;\nend"), OIL], Value(900.0)),
    ("Parameters, variables, inputs, outputs, nodes",
        &[("m.ssc", "parameters\n a = 2;\nend\ninputs\n u = 3;\nend\noutputs\n y = 0;\nend\nequations\n y == a*u;\nend")], Value(6.0)),
    ("Member attributes and access control",
        &[("m.ssc", "component (CompileReuse = true) m\nparameters (Access = private, ExternalAccess = none)\n a = 2;\nend\nvariables\n y = 0;\nend\nequations\n y == a;\nend\nend")], Value(2.0)),
    ("Units on values, automatic conversion",
        &[("m.ssc", "parameters\n a = {2, 'km'};\nend\nvariables\n y = {0, 'm'};\nend\nequations\n y == a;\nend")], Value(2000.0)),
    ("Branches and connections",
        &[("m.ssc", "component m < foundation.electrical.branch\ncomponents\n s = foundation.electrical.sources.dc_voltage(v0 = {4, 'V'});\nend\nvariables\n y = {0, 'V'};\nend\nconnections\n connect(s.p, p);\n connect(s.n, n, *);\nend\nequations\n v == i*{2, 'Ohm'};\n y == v;\nend\nend")], Value(4.0)),
    ("Equations, `let`, intermediates, conditionals",
        &[("m.ssc", "variables\n y = 0;\nend\nintermediates\n a = 3;\nend\nequations\n let\n b = 2*a;\n in\n if b > 5\n y == b;\n else\n y == 0;\n end\n end\nend")], Value(6.0)),
    ("Initial equations",
        &[("m.ssc", "variables\n y = {0, 'm'};\nend\nequations\n der(y) == {1, 'm/s'};\nend\nequations (Initial = true)\n y == {2, 'm'};\nend")], Value(3.0)),
    ("Priorities, nominal values, initial bounds",
        &[("m.ssc", "variables\n y = {value = {2, 'm'}, priority = priority.high, nominal = {1, 'm'}, imin = {0, 'm'}, imax = {5, 'm'}};\nend\nequations\n der(y) == {1, 'm/s'};\nend")], Value(3.0)),
    ("Element-wise conditionals",
        &[("m.ssc", "variables\n x = [0, 0];\n y = 0;\nend\nequations\n x == .if [1, 2] > 1, 5 .else 7 .end;\n y == x(1);\nend")], Value(7.0)),
    ("Run-time assertions",
        &[("m.ssc", "variables\n y = 0;\nend\nequations\n y == 1;\n assert(y > 0, 'positive', Action = simscape.enum.assert.action.warn);\nend")], Value(1.0)),
    ("Table lookup, 1-D to 4-D",
        &[("m.ssc", "variables\n y = 0;\nend\nequations\n y == tablelookup([1, 2], [1, 2], [1, 2; 3, 4], 1.5, 2, interpolation = linear, extrapolation = error);\nend")], Value(3.0)),
    ("Scattered lookup, 2-D and 3-D",
        &[("m.ssc", "variables\n y = 0;\nend\nequations\n y == scatteredlookup([0, 1, 0], [0, 0, 1], [1, 2, 3], 0.5, 0.25);\nend")], Value(2.0)),
    ("Composite components, arrays, loops, conditional sections",
        &[("m.ssc", "parameters\n n = 3;\nend\nvariables\n y = {0, 'V'};\nend\nfor k = 1:n\n components\n s(k) = foundation.electrical.sources.dc_voltage(v0 = {k, 'V'});\n end\n connections\n connect(s(k).n, *);\n end\nend\nif n > 2\n equations\n y == sum([s.v]);\n end\nend")], Value(6.0)),
    ("Inheritance with overrides, enumerations",
        &[("m.ssc", "component m < base(a = 4, kind = finish.fine)\nend"), ("base.ssc", "component base\nparameters\n a = 1;\n kind = finish.rough;\nend\nvariables\n y = 0;\nend\nequations\n if kind == finish.fine\n y == a;\n else\n y == 0;\n end\nend\nend"), FINISH], Value(4.0)),
    ("Main and local functions",
        &[("m.ssc", "variables\n y = 0;\nend\nequations\n y == tools.half(time/{1, 's'});\nend"), HALF], Value(0.5)),
    ("Arrays of nodes",
        &[("m.ssc", "for k = 1:2\n nodes\n n(k) = foundation.electrical.electrical;\n end\n components\n s(k) = foundation.electrical.sources.dc_voltage(v0 = {2*k, 'V'});\n end\nend\nconnections\n connect(n, [s.p]);\n connect(s.n, *);\nend\nvariables\n y = {0, 'V'};\nend\nequations\n y == n(2).v;\nend")], Value(4.0)),
    ("Domain equations",
        &[("m.ssc", "nodes\n n = oil;\nend\nvariables\n y = {0, 'm^2/s^2'};\nend\nequations\n n.p == {1600, 'Pa'};\n y == n.head;\nend"), OIL], Value(2.0)),
    ("Events, event variables, start event",
        &[("m.ssc", "variables\n y = 0;\nend\nvariables (Event = true)\n n = 0;\nend\nevents\n when initialevent\n n = 4;\n elsewhen edge(time > {0.5, 's'})\n n = n + 1;\n end\nend\nequations\n y == n;\nend")], Value(5.0)),
    ("Mode charts, entry actions",
        &[("m.ssc", "variables\n y = 0;\nend\nvariables (Event = true)\n n = 1;\nend\nmodecharts\n c = modechart\n modes\n mode A\n equations\n y == 0;\n end\n end\n mode B\n entry\n n = 7;\n end\n equations\n y == n;\n end\n end\n end\n transitions\n A -> B : time > {0.5, 's'};\n end\n end\nend")], Value(7.0)),
    ("State resets through a pass-through mode",
        &[("m.ssc", "variables\n y = {value = 0, priority = priority.high};\nend\nmodecharts\n c = modechart\n modes\n mode A\n equations\n der(y) == {1, '1/s'};\n end\n end\n mode B\n equations\n y == 0;\n end\n end\n end\n transitions\n A -> B -> A : y > 0.75;\n end\n end\nend")], Value(0.25)),
    ("Impulse propagation",
        &[("m.ssc", "variables\n y = {value = 6, priority = priority.high};\n b = {value = 0, priority = priority.high};\n f = {0, '1/s'};\nend\nequations\n der(y) == -f;\n 2*der(b) == f;\nend\nmodecharts\n c = modechart\n modes\n mode A\n equations\n f == {0, '1/s'};\n end\n end\n mode B\n equations\n y == b;\n end\n end\n end\n transitions\n A -> B : time > {0.5, 's'};\n end\n end\nend")], Value(2.0)),
    ("Event iteration limit",
        &[("m.ssc", "variables\n y = 0;\nend\nvariables (Event = true)\n n = 0;\nend\nevents\n when edge(n < 5 || time > {9, 's'})\n n = n + 1;\n end\nend\nequations\n y == n;\nend")], Value(0.0)),
    ("Delays",
        &[("m.ssc", "variables\n y = {0, 's'};\nend\nequations\n y == delay(time, {0.25, 's'}, History = {0, 's'});\nend")], Value(0.75)),
    ("Running integrals",
        &[("m.ssc", "variables\n y = {0, 's'};\nend\nequations\n y == integ(3);\nend")], Value(3.0)),
    ("Zero-crossing suppression",
        &[("m.ssc", "variables\n y = 0;\nend\nequations\n y == if nozc(time) > {0.5, 's'}, 1 else 0 end;\nend")], Value(1.0)),
    ("Block annotations",
        &[("m.ssc", "variables\n y = 0;\nend\nequations\n y == 1;\nend\nannotations\n Icon = 'm.svg';\nend")], Value(1.0)),
    ("Fault annotations",
        &[("m.ssc", "parameters\n armed = true;\nend\nvariables\n y = 0;\nend\nequations\n y == 1;\nend\nannotations\n Faults = Fault('Broken', armed);\nend")], Value(1.0)),
    ("MATLAB declaration functions",
        &[("m.ssc", "parameters\n a = quadprog(1);\nend")], Error("unknown-name")),
    ("`setup` section",
        &[("m.ssc", "parameters\n a = 1;\nend\n function setup\n a = 2;\n end")], Error("obsolete")),
    ("`.slx` models and protected files",
        &[("m.slx", "")], Error("unknown-name")),
    ("`.slx` models and protected files",
        &[("m.ssc", "components\n p = pump;\nend"), ("pump.sscp", "")], Error("unknown-name")),
];

/// The first cells of the table about the language.
fn features() -> Vec<String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/compatibility.md");
    let page = std::fs::read_to_string(path).unwrap();
    let part = page.split("## Simscape language").nth(1).unwrap().split("\n## ").next().unwrap();
    let rows = part.lines().filter(|line| line.starts_with('|')).skip(2);
    rows.map(|row| row.split('|').nth(1).unwrap().trim().to_owned()).collect()
}

#[test]
fn every_construct_of_the_list_works_or_explains_itself() {
    let features = features();
    assert!(features.len() > 25);
    for feature in &features {
        assert!(CASES.iter().any(|(name, ..)| name == feature), "no case for `{feature}`");
    }
    for (feature, files, expected) in CASES {
        assert!(features.iter().any(|name| name == feature), "`{feature}` is not in the list");
        let main = sections(files[0].1);
        let mut sources: Vec<(&str, &str)> = files.to_vec();
        sources[0].1 = &main;
        match expected {
            Value(expected) => {
                println!("{feature}");
                let model = model_of(&sources, "m", &[]);
                let settings = Settings { conserve_impulses: true, ..precise() };
                let mut run = simulator(&model, settings);
                run.advance(1.0).unwrap_or_else(|e| panic!("{feature}: {}", text(&e)));
                close(run.value("y").unwrap(), *expected, 1e-6);
            }
            Error(code) => {
                let errors = project(&sources).model("m", &[]).unwrap_err();
                assert_eq!(errors[0].code.as_deref(), Some(*code), "{feature}: {}", text(&errors));
                let first = errors[0].to_string();
                let placed = first.contains("m.ssc:") || files[0].0 == "m.slx";
                assert!(placed, "{first}");
                assert!(first.contains("docs/compatibility.md"), "{first}");
            }
        }
    }
}

// --- Profiles and names

#[test]
fn an_extension_in_a_compatible_file_suggests_the_other_ending() {
    let text = "import tools.half as h;\ncomponent m\nend";
    let errors = project(&[("m.ssc", text), HALF]).model("m", &[]).unwrap_err();
    let message = errors[0].to_string();
    assert!(message.contains(".scape") && message.contains("m.ssc:1:"), "{message}");
}

#[test]
fn foundation_names_resolve_or_say_what_is_missing() {
    let model = model(
        "components\n r = foundation.electrical.elements.resistor;\nend\nconnections\n connect(r.p, r.n, *);\nend",
    );
    for name in ["r.v", "r.i"] {
        assert!(model.variables.iter().any(|v| v.name == name), "{name}");
    }
    let message =
        error("not-available", "components\n d = foundation.electrical.elements.memristor;\nend");
    assert!(message.contains("foundation.electrical.elements.memristor"), "{message}");
    let message = error("not-available", "parameters\n d = simscape.enum.colour.red;\nend");
    assert!(message.contains("simscape.enum.colour"), "{message}");
}
