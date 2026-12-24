//! Reading the text of netlists: what is understood, and what is refused.
#![allow(clippy::unwrap_used)]

use rustscape_ir::{Diagnostic, Library, Severity};
use rustscape_spice::{Analysis, Dialect, Netlist, Options, Spread, electrical};

fn parse(text: &str) -> Result<Netlist, Vec<Diagnostic>> {
    Netlist::parse("t.cir", text, &Options::default())
}

fn read(text: &str) -> Netlist {
    parse(text).unwrap_or_else(|errors| panic!("{}", shown(&errors)))
}

fn shown(messages: &[Diagnostic]) -> String {
    messages.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// Everything that is wrong, in the text or when the circuit is made.
fn messages(text: &str, dialect: Dialect) -> Vec<Diagnostic> {
    let options = Options { dialect, ..Options::default() };
    let netlist = match Netlist::parse("t.cir", text, &options) {
        Ok(netlist) => netlist,
        Err(messages) => return messages,
    };
    let mut library = Library::new();
    let domain = electrical(&mut library);
    let analysis = netlist.analyses().first().cloned().unwrap_or(Analysis::OperatingPoint);
    let made = match netlist.circuit(&mut library, domain, &analysis) {
        Ok(circuit) => circuit.warnings,
        Err(messages) => messages,
    };
    netlist.warnings().iter().cloned().chain(made).collect()
}

/// The value of an expression, which stands as a limit of a sweep.
fn computed(definitions: &str, expression: &str) -> f64 {
    let netlist = read(&format!("t\nv1 a 0 1\n{definitions}\n.dc v1 {expression} 1e9 1e9\n"));
    match &netlist.analyses()[0] {
        Analysis::Sweep(sweeps) => sweeps[0].start,
        other => panic!("{other:?}"),
    }
}

#[track_caller]
fn is(expression: &str, expected: f64) {
    let found = computed("", expression);
    assert!((found - expected).abs() <= 1e-14 * expected.abs(), "{expression}: {found}");
}

#[test]
fn the_first_line_is_only_a_title() {
    let netlist = read("r1 a 0 oops\nr1 a 0 1\n.op");
    assert_eq!(netlist.title(), "r1 a 0 oops");
    assert_eq!(read("t\n.title  Another one\nr1 a 0 1").title(), "Another one");
}

/// Comments, continuation and the end.
#[test]
fn lines_are_joined_and_comments_skipped() {
    let text = "t\n* a comment\n   * another\nv1 a 0 ; the source\n* between\n\n+ dc\n+ 1 $ volt\n\
                r1 a 0 1 // ohm\n.dc v1 0\n+ {1 +\n+ 2} 1\n.END\n.nonsense\nr1 again";
    let netlist = read(text);
    let Analysis::Sweep(sweeps) = &netlist.analyses()[0] else { panic!() };
    assert_eq!(sweeps[0].values(), [0.0, 1.0, 2.0, 3.0]);
    assert_eq!(netlist.warnings(), []);
}

#[test]
fn case_and_line_ends_do_not_matter() {
    let netlist = read("T\r\nV1 A 0 1\r\nR1 a 0 1K\r\n.DC V1 0 1 0.5\r\n.END\r\n");
    let Analysis::Sweep(sweeps) = &netlist.analyses()[0] else { panic!() };
    assert_eq!(sweeps[0].quantity, "v1");
    // Bytes that are not UTF-8 are taken as Latin-1 only in files.
    assert_eq!(netlist.title(), "T");
}

#[test]
fn expressions_follow_the_usual_order() {
    is("{1+2*3}", 7.0);
    is("{(1+2)*3}", 9.0);
    is("{10-4-3}", 3.0);
    is("{2**3}", 8.0);
    is("{-2**2}", -4.0);
    is("'6k/3'", 2000.0);
    is("{7%4}", 3.0);
    is("{1 < 2 ? 10 : 20}", 10.0);
    is("{0 ? 1/0 : 5}", 5.0);
    is("{(1 && 0) + (1 || 0) + !0}", 2.0);
    is("{(2 >= 2) + (2 != 2) + (2 == 2)}", 2.0);
}

/// `1d-3` was a one with the unit `d`, minus three.
#[test]
fn a_power_of_ten_as_in_fortran_is_refused() {
    for text in ["t\nr1 a 0 1d-3", "t\nr1 a 0 {2.D+3}"] {
        let errors = messages(text, Dialect::Ngspice);
        assert_eq!(errors[0].code.as_deref(), Some("invalid-number"), "{errors:?}");
    }
    is("{5d - 3}", 2.0);
    is("{5deg-3}", 2.0);
}

#[test]
fn functions_are_known() {
    is("{sqrt(16) + abs(-2)}", 6.0);
    is("{min(3, 1, 2) + max(3, 1, 2)}", 4.0);
    is("{limit(5, 3, 1)}", 3.0);
    is("{pwr(-3, 2)}", 9.0);
    is("{int(-2.7) + nint(2.5) + floor(-0.5) + ceil(0.5)}", 0.0);
    is("{sgn(-4) + u(3) + uramp(-1) + uramp(4)}", 4.0);
    is("{if(1, 2, 3)}", 2.0);
    is("{table(1.5, 1, 10, 2, 20)}", 15.0);
    is("{table(5, 1, 10, 2, 20)}", 20.0);
    is("{hypot(3, 4)}", 5.0);
    is("{ln(exp(2)) + log10(1000)}", 5.0);
    is("{atan2(1, 1)*4}", std::f64::consts::PI);
    is("{pi}", std::f64::consts::PI);
}

#[test]
fn parameters_and_functions_can_be_used_before_their_definition() {
    let definitions = ".param b={a*2} a=3\n.func f(x, y) {x + g(y)}\n.func g(z) {z*a}\n\
                       .param quoted='b + 1' plain = b+2 spaced = 2 * b\n";
    let value = |expression: &str| computed(definitions, expression);
    assert_eq!(value("{f(1, 2)}").to_bits(), 7f64.to_bits());
    assert_eq!(value("{quoted*100 + plain}").to_bits(), 708f64.to_bits());
    assert_eq!(value("spaced").to_bits(), 12f64.to_bits());
    // The last definition counts, everywhere.
    assert_eq!(computed(".param x=1 y={x}\n.param x=2", "{y}").to_bits(), 2f64.to_bits());
}

#[test]
fn analyses_are_read() {
    let netlist = read(
        "t\nv1 a 0 1\n.param n=5\n.ac lin 3 1 2\n.ac oct 1 1 9\n.ac dec {n*2} 1 10\n\
         .tran 1u 2m 1m 5u uic\n.tran 1n 1u\n.dc temp -10 10 -10 v1 1 1 0\n.op",
    );
    let all = netlist.analyses();
    assert_eq!(all[0].frequencies(), [1.0, 1.5, 2.0]);
    assert_eq!(all[1].frequencies(), [1.0, 2.0, 4.0, 8.0]);
    assert!(matches!(all[2], Analysis::Frequency { spread: Spread::Decade, points: 10, .. }));
    let Analysis::Transient { step, stop, start, max_step, given, .. } = all[3] else { panic!() };
    assert_eq!((step, stop, start, max_step, given), (1e-6, 2e-3, 1e-3, Some(5e-6), true));
    assert!(matches!(all[4], Analysis::Transient { max_step: None, given: false, .. }));
    let Analysis::Sweep(sweeps) = &all[5] else { panic!() };
    assert_eq!(sweeps[0].values(), [-10.0, 0.0, 10.0]);
    assert_eq!(sweeps[1].values(), [1.0]);
    assert_eq!(all[6], Analysis::OperatingPoint);
}

#[test]
fn settings_are_read_and_others_named() {
    let netlist =
        read("t\nr1 a 0 1\n.options temp=50 tnom=25 reltol=1e-4 gmin=2p abstol=1p\n.temp 60");
    let settings = netlist.settings();
    assert_eq!(settings.temperature, Some(60.0));
    assert_eq!(settings.nominal_temperature, Some(25.0));
    assert_eq!(settings.relative_tolerance, Some(1e-4));
    assert_eq!(settings.least_conductance, Some(2e-12));
    let warnings = netlist.warnings();
    assert_eq!(warnings.len(), 1);
    assert!(
        warnings[0].to_string().contains("`abstol`") && warnings[0].severity == Severity::Warning
    );
}

#[test]
fn a_block_of_commands_is_skipped_with_a_warning() {
    let netlist = read("t\nr1 a 0 1\n.control\nrun\nr1 b 0 1\n.endc\n.op");
    assert_eq!(netlist.warnings().len(), 1);
    assert_eq!(netlist.analyses(), [Analysis::OperatingPoint]);
}

/// Each of these must give a message with this code at this line.
#[test]
fn mistakes_have_a_code_and_a_line() {
    let mut wrong = Vec::new();
    for (text, code, line) in [
        // Directives and elements that are not supported.
        ("r1 a 0 1\n.nonsense 5", "unsupported-directive", 3),
        ("r1 a 0 1\n.four 1k v(a)", "unsupported-directive", 3),
        ("r1 a 0 1\nz1 a b 0 m", "unsupported-element", 3),
        ("u1 a b c d m", "unsupported-element", 2),
        ("*\n(1 a 0 1", "unexpected", 3),
        // Statements that do not fit.
        ("r1 a 0", "missing-value", 2),
        ("r1 a", "unexpected", 2),
        ("r1 a 0 1 2", "unexpected", 2),
        ("r1 a 0 1 color=3", "unsupported", 2),
        ("r1 a 0 1\nr1 b 0 1", "duplicate-name", 3),
        ("r1 a 0 {1 + }", "unexpected", 2),
        ("r1 a 0 {(1 + 2}", "unexpected", 2),
        ("r1 a 0 {1 + 2", "unclosed-bracket", 2),
        ("r1 a 0 '1 + 2", "unclosed-bracket", 2),
        ("r1 a 0 1\n.include \"x", "unclosed-bracket", 3),
        ("r1 a 0 {x}", "unknown-name", 2),
        ("r1 a 0 {f(2)}", "unknown-function", 2),
        ("r1 a 0 {sin(1, 2)}", "argument-count", 2),
        ("r1 a 0 {1/0}", "invalid-value", 2),
        ("r1 a 0 {gauss(1, 2, 3)}", "unsupported", 2),
        ("c1 a 0 {v(a)}", "unsupported", 2),
        ("v1 a 0 dc 1 distof1 2", "unsupported", 2),
        ("v1 a 0 pulse(0 1 a", "unclosed-bracket", 2),
        ("v1 a 0 pwl(0 0 1 1 1 2)\n.tran 1 2", "invalid-table", 2),
        ("e1 a 0 b 0", "unexpected", 2),
        ("b1 a 0 1", "unexpected", 2),
        ("b1 a 0 v=1 i=2", "missing-value", 2),
        ("b1 a 0 v=v(b)", "unknown-name", 2),
        ("b1 a 0 v=i(v9)", "unknown-name", 2),
        ("f1 a 0 v9 2", "unknown-name", 2),
        // Subcircuits.
        ("x1 a s", "unknown-name", 2),
        ("x1 a b s\n.subckt s p\nr1 p 0 1\n.ends", "argument-count", 2),
        ("x1 a s q=2\n.subckt s p\nr1 p 0 1\n.ends", "unknown-name", 2),
        ("x1 a s\n.subckt s p\nx1 p s\n.ends", "cyclic-composition", 3),
        ("r1 a 0 1\n.subckt s p", "missing-end", 3),
        ("r1 a 0 1\n.ends", "stray-end", 3),
        (".subckt s p\nr1 p 0 1\n.ends t", "stray-end", 4),
        (".subckt s p\n.tran 1 2\n.ends", "misplaced", 3),
        (".subckt s p p\nr1 p 0 1\n.ends", "duplicate-name", 2),
        // Models.
        ("s1 a 0 c 0 m", "unknown-name", 2),
        ("s1 a 0 c 0 m\n.model m d(is=1)", "wrong-model", 2),
        (".model m sw(vt=1)\n.model m sw(vt=2)", "duplicate-name", 3),
        ("d1 a 0 m", "unknown-name", 2),
        ("d1 a 0 m\n.model m npn()", "wrong-model", 2),
        ("q1 a b 0 m\n.model m d()", "wrong-model", 2),
        ("q1 a b 0 0 0 m\n.model m npn()", "unknown-name", 2),
        ("m1 a b 0 m\n.model m nmos()", "unexpected", 2),
        ("m1 a b 0 0 m\n.model m nmos(level=14)", "unsupported", 3),
        ("j1 a b 0 m\n.model m njf(level=2)", "unsupported", 3),
        ("d1 a 0 m w=1u\n.model m d()", "unsupported", 2),
        ("m1 a b 0 0 m area=2\n.model m nmos()", "unsupported", 2),
        ("d1 a 0 m 1 2\n.model m d()", "unexpected", 2),
        ("r1 a 0 1\n.options gmin=-1", "invalid-value", 3),
        // Values.
        (".param a={b} b={a}\nr1 a 0 {a}", "cyclic-value", 2),
        ("l1 a 0 1\nl2 b 0 1\nk1 l1 l2 1.1", "invalid-value", 4),
        ("l1 a 0 1\nk1 l1 l3 0.5", "unknown-name", 3),
        ("l1 a 0 1\nl2 b 0 1\nk1 l1 l2 0.1\nk2 l2 l1 0.2", "duplicate-name", 5),
        ("r1 a 0 1\n.temp -300", "invalid-value", 3),
        ("r1 a 0 1\n.tran 1u", "unexpected", 3),
        ("r1 a 0 1\n.tran 0 1", "invalid-value", 3),
        ("r1 a 0 1\n.tran 1 2 3", "invalid-value", 3),
        ("r1 a 0 1\n.ac dec 10 0 1k", "invalid-value", 3),
        ("r1 a 0 1\n.ac dec 10 1", "unexpected", 3),
        ("v1 a 0 1\n.dc v1 0 1 0", "invalid-value", 3),
        ("r1 a 0 1\n.ic v(b)=1", "unknown-name", 3),
        ("r1 a 0 1\n.ic i(b)=1", "unexpected", 3),
        // Files.
        ("r1 a 0 1\n.include nothing.inc", "unreadable", 3),
        ("r1 a 0 1\n.lib a b c", "argument-count", 3),
        ("r1 a 0 1\n.lib tt\nr2 a 0 1", "missing-end", 3),
        ("r1 a 0 1\n.control\nrun", "missing-end", 3),
    ] {
        let found = messages(&format!("t\n{text}\n"), Dialect::Ngspice);
        let matching = found.iter().any(|own| {
            let place = own.to_string();
            own.code.as_deref() == Some(code)
                && [":", ")", "\n"].iter().any(|end| place.contains(&format!("t.cir:{line}{end}")))
        });
        if !matching {
            let text = format!("{text}\nneeds `{code}` at line {line}, but has\n{}", shown(&found));
            wrong.push(text);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// All mistakes are found at once.
#[test]
fn several_mistakes_are_reported_together() {
    let errors = parse("t\nr1 a\n.bad\nc1 a 0 1\n.ends").unwrap_err();
    let codes: Vec<_> = errors.iter().filter_map(|own| own.code.as_deref()).collect();
    assert_eq!(codes, ["unsupported-directive", "stray-end"], "{}", shown(&errors));
    let found = messages("t\nr1 a\nd1 a 0 m\nr2 a 0 {x}", Dialect::Ngspice);
    assert_eq!(found.len(), 3, "{}", shown(&found));
}

#[test]
fn ignored_parameters_of_models_give_a_warning() {
    let found = messages("t\nr1 a 0 m l=1u\nv1 a 0 1\n.model m r(rsh=1 noisy=3)", Dialect::Ngspice);
    assert_eq!(found.len(), 1, "{}", shown(&found));
    assert_eq!(
        (found[0].severity, found[0].code.as_deref()),
        (Severity::Warning, Some("no-effect"))
    );
    assert!(found[0].to_string().contains("`noisy`") && found[0].to_string().contains("t.cir:4"));
}

#[test]
fn parameters_can_be_given_from_outside() {
    let given = |name: &str, value: &str| {
        let parameters = vec![(name.to_owned(), value.to_owned())];
        let text = "t\nv1 a 0 1\n.param r=1 s={r*2}\n.dc v1 {s} 1e9 1e9";
        let found = Netlist::parse("t.cir", text, &Options { parameters, ..Options::default() });
        found.map(|own| match &own.analyses()[0] {
            Analysis::Sweep(sweeps) => sweeps[0].start,
            _ => f64::NAN,
        })
    };
    assert_eq!(given("R", "2k").unwrap().to_bits(), 4e3_f64.to_bits());
    assert_eq!(given("r", "{3*5}").unwrap().to_bits(), 30f64.to_bits());
    for (name, value) in [("q", "1"), ("r", "1 +"), ("r", "{v(a)}"), ("r", "")] {
        let errors = given(name, value).unwrap_err();
        assert!(!errors.is_empty() && errors[0].code.is_some(), "{name}={value}");
    }
}

/// Names of nodes that are no names in the equation model get others.
#[test]
fn any_name_of_a_node_can_be_used() {
    let netlist = read("t\nv1 +5v 0 5\nr1 +5v n-1 1k\nr2 n-1 net#2 1k\nr3 net#2 gnd 1k\n.op");
    let mut library = Library::new();
    let domain = electrical(&mut library);
    let circuit = netlist.circuit(&mut library, domain, &Analysis::OperatingPoint).unwrap();
    let mut names: Vec<&String> = ["+5v", "n-1", "net#2"].map(|own| &circuit.nodes[own]).into();
    let model = library.flatten(circuit.component).unwrap();
    for name in &names {
        assert!(model.variables.iter().any(|own| own.name == **name), "{name}");
    }
    names.dedup();
    assert_eq!(names.len(), 3);
}

/// Whatever the text is, there is an answer and no panic.
#[test]
fn cut_and_damaged_netlists_do_not_panic() {
    let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let mut state = 0x9e37_79b9_u32;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        usize::try_from(state).unwrap() % below
    };
    let pieces = ["(", ")", "{", "}", "'", "\"", "=", ",", "\n+", "\n", ".", "-", "1e", "\u{b5}"];
    let mut count = 0;
    for entry in std::fs::read_dir(corpus).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|own| own != "cir") {
            continue;
        }
        let text: Vec<char> = std::fs::read_to_string(&path).unwrap().chars().collect();
        for _ in 0..60 {
            let mut own = text.clone();
            for _ in 0..=random(3) {
                let (at, piece) = (random(own.len()), pieces[random(pieces.len())]);
                match random(3) {
                    0 => own.truncate(at.max(1)),
                    1 => drop(own.splice(at..at, piece.chars())),
                    _ => drop(own.splice(at..(at + random(6)).min(own.len()), piece.chars())),
                }
            }
            let dialect = [Dialect::Ngspice, Dialect::Ltspice, Dialect::Pspice][random(3)];
            messages(&own.into_iter().collect::<String>(), dialect);
            count += 1;
        }
    }
    assert!(count > 900);
}

/// `docs/spice.md` tells what is ignored and which elements are missing.
#[test]
fn the_published_table_is_right() {
    let page = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/spice.md");
    let page = std::fs::read_to_string(page).unwrap();
    let words = |beginning: &str| -> Vec<String> {
        let line = page.lines().find(|line| line.starts_with(beginning)).unwrap();
        line.split('`').skip(1).step_by(2).map(str::to_owned).collect()
    };
    let ignored = words("These are ignored with a warning");
    assert!(ignored.len() > 30);
    for name in ignored.iter().filter(|name| !name.ends_with("control") && *name != ".endc") {
        let netlist = read(&format!("t\nr1 a 0 1\n{name} 1 2"));
        assert_eq!(netlist.warnings().len(), 1, "{name}");
        assert!(netlist.warnings()[0].to_string().contains(name.as_str()));
    }
    let missing = words("`A`, `N`");
    let missing: Vec<&String> = missing.iter().filter(|name| name.len() == 1).collect();
    assert_eq!(missing.len(), 7);
    let table = page.split("## Elements").nth(1).unwrap().split("| Waveform").next().unwrap();
    for letter in 'A'..='Z' {
        let found = messages(&format!("t\n{letter}1 a b c"), Dialect::Ngspice);
        let refused = found.iter().any(|own| own.code.as_deref() == Some("unsupported-element"));
        let rows = table.lines().filter(|line| line.starts_with("| `"));
        let read = rows.filter_map(|line| line.split('|').nth(1));
        let is_read = read.flat_map(|cell| cell.split('`')).any(|own| own == letter.to_string());
        assert_eq!(refused, !is_read, "{letter}");
        assert_eq!(missing.iter().any(|own| **own == letter.to_string()), refused, "{letter}");
    }
}

/// The table of the parameters of devices says what is read and what is not.
#[test]
fn the_published_parameters_are_right() {
    let page = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/spice.md");
    let page = std::fs::read_to_string(page).unwrap();
    let table = page.split("| Type | Read, with").nth(1).unwrap().split("\n\n").next().unwrap();
    let rows: Vec<Vec<Vec<&str>>> = table
        .lines()
        .skip(2)
        .map(|line| line.split('|').map(|cell| cell.split('`').skip(1).step_by(2).collect()))
        .map(Iterator::collect)
        .collect();
    let devices = [
        ("d1 a 0 x", "d", 0),
        ("q1 a b 0 x", "npn", 0),
        ("j1 a b 0 x", "njf", 0),
        ("m1 a b 0 0 x", "nmos", 0),
        ("m1 a b 0 0 x", "nmos", 1),
        ("m1 a b 0 0 x", "nmos", 2),
        ("m1 a b 0 0 x", "nmos", 3),
    ];
    assert_eq!(rows.len(), devices.len());
    for (row, (element, kind, only)) in rows.iter().zip(devices) {
        let levels = match (kind, only) {
            ("nmos", 0) => 1..=3,
            (_, 0) => 1..=1,
            _ => only..=only,
        };
        assert!(row[2].len() > 1 && row[3].len() > 2, "{row:?}");
        for level in levels {
            for (names, expected) in [(&row[2], false), (&row[3], true)] {
                for name in names {
                    let card = format!(".model x {kind}(level={level} {name}=0.7)");
                    let text = format!("t\nr1 a b 1\nr2 b 0 1\n{element}\n{card}\n.op");
                    let found = messages(&text, Dialect::Ngspice);
                    let text = shown(&found);
                    assert!(found.iter().all(|own| own.severity != Severity::Error), "{text}");
                    let ignored = text.contains(&format!("the parameter `{name}` of model `x`"));
                    assert_eq!(ignored, expected, "{kind} {level} {name}: {text}");
                }
            }
        }
    }
}
