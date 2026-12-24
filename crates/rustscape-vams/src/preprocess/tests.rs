use super::*;

/// Runs the preprocessor and checks that no text was lost.
fn run(input: &Input) -> Preprocessed {
    let result = preprocess(input);
    if !result.reports.list().iter().any(|error| error.code.as_deref() == Some("too-large")) {
        for file in result.sources.ids() {
            assert_eq!(result.file_text(file), result.sources.text_of(file));
        }
    }
    result
}

fn one(text: &str) -> Input {
    Input { texts: vec![("a.va".into(), text.into())], ..Input::default() }
}

/// The tokens that the parser sees.
fn solid(result: &Preprocessed) -> String {
    let solid = result.tokens.iter().filter(|token| !token.kind.is_trivia());
    solid.map(|token| result.sources.text(token.span)).collect::<Vec<_>>().join(" ")
}

fn codes(result: &Preprocessed) -> Vec<String> {
    let list = result.reports.list().iter();
    list.map(|message| message.code.as_deref().unwrap_or_default().to_owned()).collect()
}

/// What the parser sees of a text without mistakes.
fn expand(text: &str) -> String {
    let result = run(&one(text));
    assert_eq!(codes(&result), [""; 0], "{text}");
    solid(&result)
}

fn failing(text: &str) -> Vec<String> {
    codes(&run(&one(text)))
}

#[test]
fn replaces_macros() {
    assert_eq!(expand("`define A 1+2\n`A * `A;"), "1 + 2 * 1 + 2 ;");
    assert_eq!(
        expand("`define F(x, y) (x)*(y) // note\n`F(a+b, f(c,d))"),
        "( a + b ) * ( f ( c , d ) )"
    );
    assert_eq!(expand("`define F(x) \\\n  x; \\\n  x;\n`F(\n a )"), "a ; a ;");
    assert_eq!(expand("`define A `B\n`define B 7\n`A"), "7");
    assert_eq!(expand("`define F(x) x \"x\"\n`F(`F(1))"), "1 \"x\" \"x\"");
    assert_eq!(expand("`define F(a, b=2, c=(3,4)) a b c\n`F(1) `F(1,,5)"), "1 2 ( 3 , 4 ) 1 2 5");
    assert_eq!(expand("`define F (x)\n`F"), "( x )");
    assert_eq!(expand("`define F(x) [x]\n`F()"), "[ ]");
    assert_eq!(expand("`define A 1\n`define A 2\n`A"), "2");
    assert_eq!(expand("`define F(x) x // more \\\n + 1\n`F(2)"), "2 + 1");
    // The name and the arguments may come from different places.
    assert_eq!(expand("`define F(x) <x>\n`define G `F\n`G (3)"), "< 3 >");
    assert_eq!(expand("`define \\n 4\n`\\n "), "4");
}

#[test]
fn handles_directives_within_macros() {
    let text =
        "`define F(x) \\\n`ifdef x \\\n yes \\\n`else \\\n no \\\n`endif\n`define A\n`F(A) `F(B)";
    assert_eq!(expand(text), "yes no");
}

#[test]
fn follows_conditions() {
    let text =
        "`define B\n`ifdef A\n 1 `undefined \n`elsif B\n 2\n`elsif B\n 3\n`else\n 4\n`endif 5";
    assert_eq!(expand(text), "2 5");
    let text = "`ifndef A\n`ifdef A 1 `else 2 `endif `else `ifndef A 3 `else 4 `endif `endif";
    assert_eq!(expand(text), "2");
    assert_eq!(expand("`define A\n`undef A\n`ifdef A 1 `else 2 `endif"), "2");
    assert_eq!(expand("`ifdef __VAMS_ENABLE__ 1 `endif `ifdef __RUSTSCAPE__ 2 `endif"), "1 2");
    assert_eq!(failing("`ifdef A"), ["missing-end"]);
    assert_eq!(failing("`endif"), ["unexpected"]);
    assert_eq!(failing("`ifdef A\n`else\n`else\n`endif"), ["unexpected"]);
    assert_eq!(failing("`ifdef\n`endif"), ["unexpected"]);
}

#[test]
fn reports_wrong_macros() {
    assert_eq!(failing("`nothing"), ["unknown-macro"]);
    assert_eq!(failing("`define A `A\n`A"), ["recursive-macro"]);
    assert_eq!(failing("`define A `B\n`define B `A\n`A"), ["recursive-macro"]);
    assert_eq!(failing("`define F(x) `G(`F(x))\n`define G(x) x\n`F(1)"), ["recursive-macro"]);
    assert_eq!(failing("`define F(x) x\n`F"), ["wrong-arguments"]);
    assert_eq!(failing("`define F(x) x\n`F(1,2)"), ["wrong-arguments"]);
    assert_eq!(failing("`define F(x,y) x\n`F(1)"), ["wrong-arguments"]);
    assert_eq!(failing("`define F(x) x\n`F(1"), ["missing-end"]);
    assert_eq!(failing("`define F(x,x) x"), ["duplicate-name"]);
    assert_eq!(failing("`define F(1) x"), ["unexpected"]);
    assert_eq!(failing("`define"), ["unexpected"]);
    assert_eq!(failing("`define ifdef 1"), ["reserved-name"]);
    assert_eq!(failing("`define __VAMS_X 1"), ["reserved-name"]);
    assert_eq!(failing("`undef __VAMS_ENABLE__\n`__VAMS_ENABLE__"), ["reserved-name"]);
    // A mistake in a macro matters only if it is used.
    assert_eq!(failing("`define A 9.\n"), [""; 0]);
    assert_eq!(failing("`define A 9.\n`A"), ["invalid-number"]);
    assert_eq!(failing("`define F(a) a``b\n`F(1)"), ["invalid-character"; 1]);
}

#[test]
fn names_the_use_and_the_definition() {
    let result = run(&one("`define IN 9.\n`define OUT(x) x + `IN\n\n  `OUT(1)"));
    let text = result.reports.list()[0].to_string();
    for part in ["a.va:4:3", "a.va:2:20", "a.va:1:12", "`IN` is used in the definition of `OUT`"] {
        assert!(text.contains(part), "{part} in {text}");
    }
    // A mistake in an argument is where the argument is.
    let result = run(&one("`define F(x) x\n`F(9.)"));
    let labels = &result.reports.list()[0].labels;
    assert_eq!((labels.len(), labels[0].0.to_string()), (1, "a.va:2:4".to_owned()));
}

#[test]
fn includes_files() {
    let includes = vec![
        ("lib/a.inc".into(), "`include \"b.inc\"\n".into()),
        ("lib/b.inc".into(), "b `__FILE__ `__LINE__".into()),
        ("self".into(), "`include \"self\"\n".into()),
        ("open".into(), "`ifdef X\n".into()),
        ("wrong".into(), "\n $x 9.".into()),
    ];
    let with = |text: &str| run(&Input { includes: includes.clone(), ..one(text) });
    let result = with("`include \"lib/a.inc\"\n`__LINE__");
    assert_eq!((solid(&result), codes(&result)), ("b \"lib/b.inc\" 1 2".into(), vec![]));
    let result = with("`define N \"lib/a.inc\"\n`include `N\n");
    assert_eq!(codes(&result), [""; 0]);
    assert_eq!(codes(&with("`include \"none\"")), ["unknown-file"]);
    assert_eq!(codes(&with("`include none")), ["unexpected"]);
    assert_eq!(codes(&with("`include \"self\"")), ["too-deep"]);
    // Conditions end in the file where they begin.
    assert_eq!(codes(&with("`include \"open\"\n`endif")), ["missing-end", "unexpected"]);
    let error = with("`include \"wrong\"").reports.list()[0].to_string();
    assert!(error.contains("wrong:2:5") && error.contains("a.va:1:1"), "{error}");
}

#[test]
fn has_the_standard_files() {
    for name in ["disciplines.vams", "constants.vams", "driver_access.vams", "constants.h"] {
        let result = run(&one(&format!("`include \"{name}\"\n`include \"{name}\"\n")));
        assert_eq!(codes(&result), [""; 0], "{name}");
    }
    let constant = |define: &str| {
        let text = format!("{define}\n`include \"constants.vams\"\n`P_Q `P_K `P_U0_NIST2018");
        expand(&text)
    };
    // Compared by hand with the tables of the standard.
    assert_eq!(constant(""), "1.602176462e-19 1.3806503e-23 1.25663706212e-6");
    let new = constant("`define PHYSICAL_CONSTANTS_NIST2018");
    assert_eq!(new, "1.602176634e-19 1.380649e-23 1.25663706212e-6");
    let old = constant("`define PHYSICAL_CONSTANTS_NIST2010");
    assert_eq!(old, "1.602176565e-19 1.3806488e-23 1.25663706212e-6");
}

#[test]
fn selects_reserved_words() {
    use TokenKind::{Identifier, Keyword};
    let text = "sin `begin_keywords \"1364-2005\"\nsin module `end_keywords sin";
    let result = run(&one(text));
    let kinds: Vec<_> = result.tokens.iter().filter(|token| !token.kind.is_trivia()).collect();
    let kinds: Vec<_> = kinds.iter().map(|token| token.kind).collect();
    assert_eq!(kinds, [Keyword, Identifier, Keyword]);
    // The last directive stands in the module.
    assert_eq!(codes(&result), ["misplaced", "missing-end"]);
    assert_eq!(failing("`begin_keywords \"2050\"\n`end_keywords"), ["unknown-edition"]);
    assert_eq!(failing("`end_keywords"), ["unexpected"]);
}

#[test]
fn keeps_settings() {
    let text = "a `timescale 10 ns / 1ps\nb `default_transition 2*(1n+3n)\n`default_nettype none\nc \
        `resetall d";
    let result = run(&one(text));
    assert_eq!(codes(&result), [""; 0]);
    let at = |name: &str| {
        let is = |token: &Token| result.sources.text(token.span) == name && !token.kind.is_trivia();
        result.settings_at(result.tokens.iter().position(is).unwrap())
    };
    assert_eq!(at("a"), Settings::default());
    assert!(at("b").timescale.is_some_and(|(unit, step)| {
        (unit - 1e-8).abs() < 1e-20 && (step - 1e-12).abs() < 1e-24
    }));
    assert!(at("c").transition.is_some_and(|time| (time - 8e-9).abs() < 1e-20));
    assert_eq!(at("c").implicit_nets, ImplicitNets::Forbidden);
    assert_eq!(at("d"), Settings::default());
    for text in ["`timescale 3ns/1ns", "`timescale 1ps/1ns", "`default_transition -1"] {
        assert_eq!(failing(text), ["invalid-value"], "{text}");
    }
    assert_eq!(failing("`default_transition x"), ["unexpected"]);
    assert_eq!(failing("module `timescale 1ns/1ns\nendmodule"), ["misplaced"]);
}

#[test]
fn renumbers_lines() {
    let result = run(&one("\n`line 100 \"b.va\" 0\n`nothing"));
    assert!(result.reports.list()[0].to_string().contains("b.va:100:1"));
    assert_eq!(expand("`line 7 \"b.va\" 0\n`__LINE__ `__FILE__"), "7 \"b.va\"");
}

#[test]
fn stops_at_limits() {
    use std::fmt::Write;
    let mut text = String::from("`define M0 x\n");
    for index in 1..=300 {
        writeln!(text, "`define M{index} `M{}", index - 1).unwrap();
    }
    assert_eq!(failing(&format!("{text}`M150")), [""; 0]);
    assert_eq!(failing(&format!("{text}`M300")), ["too-deep"]);
    let mut text = String::from("`define M0 x\n");
    for index in 1..=60 {
        writeln!(text, "`define M{index} `M{0} `M{0}", index - 1).unwrap();
    }
    assert_eq!(failing(&format!("{text}`M60")), ["too-large"]);
    let mut text = String::from("`define M0(x) x\n");
    for index in 1..=60 {
        writeln!(text, "`define M{index}(x) `M{}(x x)", index - 1).unwrap();
    }
    assert_eq!(failing(&format!("{text}`M60(a)")), ["too-large"]);
}

#[test]
fn reads_files_from_disk() {
    let directory = std::env::temp_dir().join(format!("rustscape-vams-{}", std::process::id()));
    std::fs::create_dir_all(directory.join("inc")).unwrap();
    std::fs::write(directory.join("a.va"), "`include \"near.vams\"\n`include \"far.vams\"\n")
        .unwrap();
    std::fs::write(directory.join("inc/far.vams"), b"far // \xe9\n".as_slice()).unwrap();
    // A file that an included file includes is searched beside that one.
    std::fs::write(directory.join("near.vams"), "`include \"nearer.vams\"").unwrap();
    std::fs::write(directory.join("nearer.vams"), "near").unwrap();
    let input = Input {
        files: vec![directory.join("./inc/../a.va"), directory.join("none.va")],
        directories: vec![directory.join("inc")],
        ..Input::default()
    };
    let result = run(&input);
    std::fs::remove_dir_all(&directory).unwrap();
    assert_eq!(solid(&result), "near far");
    assert_eq!(codes(&result), ["invalid-encoding", "unreadable-file"]);
}

#[test]
fn defines_macros_from_outside() {
    let defines = vec![("A".into(), "3".into()), ("F(x)".into(), "x+x".into())];
    let result = run(&Input { defines, ..one("`A `F(2)") });
    assert_eq!((solid(&result).as_str(), codes(&result).len()), ("3 2 + 2", 0));
}

#[test]
fn prefers_unsaved_texts_to_files() {
    let input = Input {
        files: vec!["nowhere/main.va".into()],
        unsaved: vec![
            ("nowhere/main.va".into(), "`include \"parts/a.vams\"\n".into()),
            ("nowhere/parts/a.vams".into(), "`include \"b.vams\"\n".into()),
            ("nowhere/parts/b.vams".into(), "inner".into()),
        ],
        ..Input::default()
    };
    let result = preprocess(&input);
    assert_eq!(result.reports.error_count(), 0);
    // The first has the macros that are always there.
    let ids = result.sources.ids().skip(1);
    let names: Vec<&str> = ids.map(|id| result.sources.name(id)).collect();
    assert_eq!(names, ["nowhere/main.va", "nowhere/parts/a.vams", "nowhere/parts/b.vams"]);
}
