//! Precedence, white space rules and the shape of the typed tree.

use rustscape_lang::syntax::ast::{
    Argument, Component, Conditional, Definition, Expr, ExprKind, File, Function, MemberClass,
    Section, Statement, Target,
};
use rustscape_lang::syntax::{
    ErrorCode, MAX_CHAIN, Profile, Span, SyntaxKind, format, parse, tokenize,
};

fn read(text: &str) -> File {
    let file = parse("test.scape", text, Profile::Native);
    let messages: Vec<_> = file.diagnostics().iter().map(ToString::to_string).collect();
    assert!(file.is_valid(), "{text}\n{}", messages.join("\n"));
    file.ast()
}

fn component(sections: &str) -> Component {
    match read(&format!("component c\n{sections}\nend\n")).definition {
        Some(Definition::Component(component)) => component,
        other => panic!("{other:?}"),
    }
}

fn equations(text: &str) -> Vec<Statement> {
    match component(&format!("equations\n{text}\nend")).sections.remove(0) {
        Section::Equations(block) => block.items,
        other => panic!("{other:?}"),
    }
}

/// Codes of the errors in an `equations` section.
fn errors(text: &str) -> Vec<ErrorCode> {
    let text = format!("component c\nequations\n{text}\nend\nend\n");
    let file = parse("test.scape", &text, Profile::Native);
    file.errors().iter().map(|error| error.code).collect()
}

/// Writes an expression with every operation in parentheses.
fn show(expr: &Expr) -> String {
    let list = |items: &[Expr]| items.iter().map(show).collect::<Vec<_>>().join(" ");
    let arguments = |items: &[Argument]| {
        let text = |argument: &Argument| match &argument.name {
            Some(name) => format!("{}={}", name.text(), show(&argument.value)),
            None => show(&argument.value),
        };
        items.iter().map(text).collect::<Vec<_>>().join(" ")
    };
    match &expr.kind {
        ExprKind::Number(value) => value.to_string(),
        ExprKind::Text(text) => format!("<{text}>"),
        ExprKind::Name(name) => name.clone(),
        ExprKind::Field(object, name) => format!("{}.{}", show(object), name.text),
        ExprKind::Call(callee, list) => format!("{}({})", show(callee), arguments(list)),
        ExprKind::Paren(inner) => show(inner),
        ExprKind::Matrix(rows) => {
            format!("[{}]", rows.iter().map(|row| list(row)).collect::<Vec<_>>().join("; "))
        }
        ExprKind::Quantity(value, unit) => format!("{{{}, {}}}", show(value), show(unit)),
        ExprKind::Fields(fields) => format!("{{{}}}", arguments(fields)),
        ExprKind::Cell(rows) => format!("cell of {}", rows.len()),
        ExprKind::Unary(operator, operand) => format!("({operator:?} {})", show(operand)),
        ExprKind::Binary(operator, left, right) => {
            format!("({} {operator:?} {})", show(left), show(right))
        }
        ExprKind::Transpose(operand) => format!("{}'", show(operand)),
        ExprKind::Range { start, step, stop } => match step {
            Some(step) => format!("({}:{}:{})", show(start), show(step), show(stop)),
            None => format!("({}:{})", show(start), show(stop)),
        },
        ExprKind::If(conditional) => {
            let Conditional { clauses, otherwise, elementwise, .. } = &**conditional;
            let clauses =
                clauses.iter().map(|c| format!("{}? {}", show(&c.condition), list(&c.items)));
            let clauses: Vec<_> = clauses.collect();
            let otherwise = list(otherwise.as_deref().unwrap_or_default());
            let dot = if *elementwise { "." } else { "" };
            format!("{dot}if({} : {otherwise})", clauses.join(" "))
        }
        ExprKind::Let(block) => {
            format!("let({} in {})", block.definitions.len(), list(&block.items))
        }
        ExprKind::All => ":".to_owned(),
        ExprKind::Last => "end".to_owned(),
        ExprKind::Reference => "*".to_owned(),
        ExprKind::Placeholder => "~".to_owned(),
        ExprKind::Missing => "missing".to_owned(),
    }
}

/// The right side of an equation, with every operation in parentheses.
fn grouped(text: &str) -> String {
    match &equations(&format!("x == {text}"))[..] {
        [Statement::Equation(equation)] => show(&equation.right),
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_kind_of_token_is_recognised() {
    use SyntaxKind as K;
    let kinds = |text: &str| {
        let (tokens, errors) = tokenize(text);
        assert_eq!(errors, [], "{text}");
        let kinds = tokens.iter().map(|token| token.kind).filter(|kind| *kind != K::Whitespace);
        kinds.take_while(|kind| *kind != K::EndOfFile).collect::<Vec<_>>()
    };
    let cases: [(&str, &[K]); 25] = [
        ("a' 'b'", &[K::Ident, K::Transpose, K::Transpose, K::Ident, K::Transpose]),
        ("[a' 'b']", &[K::LeftBracket, K::Ident, K::Transpose, K::SingleString, K::RightBracket]),
        ("[a 'b']", &[K::LeftBracket, K::Ident, K::SingleString, K::RightBracket]),
        (
            "{f(a ')}",
            &[
                K::LeftBrace,
                K::Ident,
                K::LeftParen,
                K::Ident,
                K::Transpose,
                K::RightParen,
                K::RightBrace,
            ],
        ),
        ("x(end')", &[K::Ident, K::LeftParen, K::EndKeyword, K::Transpose, K::RightParen]),
        ("a''", &[K::Ident, K::Transpose, K::Transpose]),
        ("else 'a'", &[K::ElseKeyword, K::SingleString]),
        ("= 'it''s'", &[K::Assign, K::SingleString]),
        ("\"a\"\"b\" \"c\"", &[K::DoubleString, K::DoubleString]),
        ("1.5e-3 .5 1. 2d3 1E+2", &[K::Number; 5]),
        ("1.*x", &[K::Number, K::DotStar, K::Ident]),
        ("1./x", &[K::Number, K::DotSlash, K::Ident]),
        ("1.\\x", &[K::Number, K::DotBackslash, K::Ident]),
        ("1.^x", &[K::Number, K::DotCaret, K::Ident]),
        ("1.'", &[K::Number, K::DotTranspose]),
        ("1...\n2", &[K::Number, K::Continuation, K::Number]),
        ("a ... any 'text\n b", &[K::Ident, K::Continuation, K::Ident]),
        ("a.b.*", &[K::Ident, K::Dot, K::Ident, K::DotStar]),
        (".if .elseif .else .end", &[K::DotIf, K::DotElseif, K::DotElse, K::DotEnd]),
        ("a->b - >c", &[K::Ident, K::Arrow, K::Ident, K::Minus, K::Greater, K::Ident]),
        (
            "== ~= <= >= < >",
            &[K::EqualEqual, K::NotEqual, K::LessEqual, K::GreaterEqual, K::Less, K::Greater],
        ),
        ("& && | || ~", &[K::And, K::AndAnd, K::Or, K::OrOr, K::Not]),
        ("% a\r\n%b", &[K::LineComment, K::Newline, K::LineComment]),
        ("  %{\n x\n %{\n %}\n\t%} \na", &[K::BlockComment, K::Newline, K::Ident]),
        ("a %{\n%}", &[K::Ident, K::LineComment, K::Newline, K::LineComment]),
    ];
    for (text, expected) in cases {
        assert_eq!(kinds(text), expected, "{text}");
    }
}

#[test]
fn operators_bind_as_in_matlab() {
    let cases = [
        ("a + b*c - d", "((a Add (b Multiply c)) Subtract d)"),
        ("-a^2", "(Minus (a Power 2))"),
        ("2^-1^2", "((2 Power (Minus 1)) Power 2)"),
        ("a^b'", "(a Power b)'"),
        ("a'*b", "(a' Multiply b)"),
        ("a*-b", "(a Multiply (Minus b))"),
        ("~a == b", "((Not a) Equal b)"),
        ("(a < b | c & d && e || f)", "((((a Less b) OrElements (c AndElements d)) And e) Or f)"),
        ("(1:n - 1)", "(1:(n Subtract 1))"),
        ("(0:0.1:a + 1)", "(0:0.1:(a Add 1))"),
        ("a\\b./c", "((a LeftDivide b) DivideElements c)"),
        ("a.b(1).c(2, :)", "a.b(1).c(2 :)"),
        ("a(end - 1, [1 end])", "a((end Subtract 1) [1 end])"),
        ("f(a, b = 2, c.d = 'x')", "f(a b=2 c.d=<x>)"),
    ];
    for (text, expected) in cases {
        let text = if text.contains("==") { format!("({text})") } else { text.to_owned() };
        assert_eq!(grouped(&text), expected, "{text}");
    }
}

#[test]
fn white_space_separates_array_elements() {
    let cases = [
        ("[1 -2]", "[1 (Minus 2)]"),
        ("[1 - 2]", "[(1 Subtract 2)]"),
        ("[1-2]", "[(1 Subtract 2)]"),
        ("[1- 2]", "[(1 Subtract 2)]"),
        ("[1 , -2]", "[1 (Minus 2)]"),
        ("[a' b']", "[a' b']"),
        ("[a 'b']", "[a <b>]"),
        ("[a'b']", "[a' b']"),
        ("[(1)(2)'(3)]", "[1 2' 3]"),
        ("[a (1)]", "[a 1]"),
        ("[a(1)]", "[a(1)]"),
        ("[a (1 -2)]", "[a (1 Subtract 2)]"),
        ("[f(1 -2) 3]", "[f((1 Subtract 2)) 3]"),
        ("[a ~b]", "[a (Not b)]"),
        ("[a ~= b]", "[(a NotEqual b)]"),
        ("[1 ...\n -2]", "[1 (Minus 2)]"),
        ("[1 2\n3 4;\n\n5 6;]", "[1 2; 3 4; 5 6]"),
        ("[1, 2, % text\n 3]", "[1 2; 3]"),
        ("{1 -2}", "{1, (Minus 2)}"),
        ("{value = {1, 'm'},\n priority = high}", "{value={1, <m>} priority=high}"),
        ("[if a, 1 else 2 end 3]", "[if(a? 1 : 2) 3]"),
    ];
    for (text, expected) in cases {
        assert_eq!(grouped(text), expected, "{text}");
    }
}

#[test]
fn conditional_values_hold_lists() {
    assert_eq!(
        grouped("if p > q, p; 2 else -q; 3*q end"),
        "if((p Greater q)? p 2 : (Minus q) (3 Multiply q))"
    );
    assert_eq!(grouped("if a\n (b)\n elseif c\n d\n else\n e\n end"), "if(a? b c? d : e)");
    assert_eq!(grouped("(if a,b;else c; end)*2"), "(if(a? b : c) Multiply 2)");
    assert_eq!(grouped(".if a, 1; .elseif b, 2; .else 3; .end"), ".if(a? 1 b? 2 : 3)");
    assert_eq!(grouped("let t = a; u = b in t; u end"), "let(2 in t u)");
}

#[test]
fn statements_keep_their_structure() {
    let found = equations(
        "assert(x > 0, 'message', Action = warn)\n if a, x == 1 else let k = 2 in x == k end end",
    );
    let [Statement::Assert(assert), Statement::If(conditional)] = &found[..] else {
        panic!("{found:?}")
    };
    assert_eq!(show(assert.condition().unwrap()), "(x Greater 0)");
    assert_eq!(show(assert.message().unwrap()), "<message>");
    assert_eq!(show(assert.option("Action").unwrap()), "warn");
    assert!(matches!(conditional.clauses[0].items[..], [Statement::Equation(_)]));
    let otherwise = conditional.otherwise.as_ref().unwrap();
    assert!(matches!(&otherwise[..], [Statement::Let(block)] if block.items.len() == 1));
}

#[test]
fn members_have_targets_values_and_comments() {
    let found = component(
        "inputs\n a; % Name of a\n b = 1; c = 2 % Name of c\n end\n\
         parameters (Access = private)\n [d, ~] = f(1); %\n % not for d\n e(i, 1) = 3; ...\n % no\n end",
    );
    let [Section::Members(inputs), Section::Members(parameters)] = &found.sections[..] else {
        panic!("{found:?}")
    };
    assert_eq!(inputs.class, MemberClass::Inputs);
    assert!(inputs.members[0].value.is_none());
    let comments: Vec<_> =
        inputs.members.iter().map(|m| m.comment.as_ref().map(|c| c.text.as_str())).collect();
    assert_eq!(comments, [Some("Name of a"), None, Some("Name of c")]);

    assert_eq!(parameters.attributes[0].name.text, "Access");
    let Target::List(names) = &parameters.members[0].target else { panic!("{parameters:?}") };
    assert_eq!(names.len(), 2);
    assert!(names[1].is_none());
    assert_eq!(parameters.members[0].comment.as_ref().unwrap().text, "");
    assert!(matches!(&parameters.members[1].target, Target::Element(name, at)
        if name.text == "e" && at.len() == 2));
}

#[test]
fn definitions_have_descriptions() {
    let text = "component c % aside\n\n  % First line\n  % Second line\n\n  % Not part of it\nend";
    let Some(Definition::Component(component)) = read(text).definition else { panic!() };
    let lines: Vec<_> = component.description.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(lines, ["First line", "Second line"]);
}

#[test]
fn a_file_has_imports_a_definition_and_local_functions() {
    let file = read(
        "edition 2026\nimport a.b.*; import c.d\ncomponent x < e.f(g = 1, h.value = 2)\nend\n\
         function [p, q] = r(s, t)\ndefinitions\np = s; q = t;\nend\nend\nenumeration u\nv = 1\nend",
    );
    assert_eq!(file.edition.unwrap().year, 2026);
    let imports: Vec<_> = file.imports.iter().map(|i| (i.path.text(), i.wildcard)).collect();
    assert_eq!(imports, [("a.b".to_owned(), true), ("c.d".to_owned(), false)]);
    let Some(Definition::Component(component)) = file.definition else { panic!() };
    let base = component.base.unwrap();
    assert_eq!(base.path.text(), "e.f");
    assert_eq!(base.overrides[1].name.as_ref().unwrap().text(), "h.value");
    let [Function { outputs, inputs, body, .. }] = &file.functions[..] else { panic!() };
    assert_eq!((outputs.len(), inputs.len(), body.len()), (2, 2, 2));
    assert_eq!(file.enumerations[0].members[0].name.text, "v");
}

#[test]
fn mode_charts_keep_order_and_transit_modes() {
    let found = component(
        "modecharts (ExternalAccess = observe)\nm = modechart\nmodes\nmode A\nequations\nx == 1\n\
         end\nend\nmode B\nentry\ny = x\nend\nequations\nx == 2\nend\nend\nend\ntransitions\n\
         A -> B -> A : x > 1\nB -> A : p\nend\ninitial\nB : p\nend\nend\nend",
    );
    let [Section::ModeCharts(charts)] = &found.sections[..] else { panic!("{found:?}") };
    let chart = &charts.items[0];
    assert_eq!(chart.modes[1].entry.len(), 1);
    assert_eq!(chart.transitions[0].through.as_ref().unwrap().text, "B");
    assert_eq!(chart.transitions[0].to.text, "A");
    assert!(chart.transitions[1].through.is_none());
    assert_eq!(show(&chart.transitions[1].condition), "p");
    assert_eq!(chart.initial[0].mode.text, "B");
}

#[test]
fn equations_need_one_equality() {
    use ErrorCode as E;
    let cases = [
        ("(a == b) == c", vec![]),
        ("a == (b < c)", vec![]),
        ("a == b == c", vec![E::AmbiguousEquation]),
        ("a == b < c", vec![E::AmbiguousEquation]),
        ("a <= b", vec![E::NotAnEquation]),
        ("a == b && c", vec![E::NotAnEquation]),
        ("a = b", vec![E::WrongEquals]),
        ("a", vec![E::NotAnEquation]),
        ("a ==\nb == 1", vec![E::MissingExpression]),
        ("if a, b == 1 end", vec![E::MissingElse]),
        ("x == (a + b\ny == 2", vec![E::UnclosedBracket]),
        ("x == f(a,\n", vec![E::UnclosedBracket]),
        ("x == [1 2\ny == 2", vec![E::UnclosedBracket]),
    ];
    for (text, expected) in cases {
        assert_eq!(errors(text), expected, "{text}");
    }
}

#[test]
fn spans_give_file_line_and_column() {
    let text = "component c\n  equations\n    a = b;\n  end\nend\n";
    let file = parse("models/c.ssc", text, Profile::Compatible);
    let message = file.diagnostics()[0].to_string();
    assert!(message.contains("models/c.ssc:3:7: `=`"), "{message}");
    assert!(message.contains("help: write `==`"), "{message}");
    assert_eq!(file.text(Span::new(0, 9)), "component");
    assert_eq!(file.text(Span::new(5, 9999)), "");
}

#[test]
fn deep_nesting_is_reported_without_overflow() {
    let deep = 100_000;
    let nested = [
        format!("x == {}1{}", "(".repeat(deep), ")".repeat(deep)),
        format!("x == {}1{}", "[".repeat(deep), "]".repeat(deep)),
        format!("x == {}1{}", "{a = ".repeat(deep), "}".repeat(deep)),
        format!("x == {}1{}", "f(".repeat(deep), ")".repeat(deep)),
        format!("x == {}1", "-".repeat(deep)),
        format!("x == 2^{}1", "-".repeat(deep)),
        format!("x == 2{}", "^-1".repeat(deep)),
        "if a\n".repeat(deep),
        "x == if a, ".repeat(deep),
        "let a = ".repeat(deep),
        format!("x == 1{}", " + 1".repeat(deep)),
        format!("x == a{}", ".b".repeat(deep)),
        format!("x == a{}", "'".repeat(deep)),
    ];
    let check = move || {
        for text in nested {
            let text = format!("component c\nequations\n{text}\nend\nend\n");
            let file = parse("deep.ssc", &text, Profile::Compatible);
            assert_eq!(file.tree().to_string(), text);
            assert!(file.errors().iter().any(|error| error.code == ErrorCode::TooDeep));
            assert!(file.errors().len() < 10, "{:?}", &file.errors()[..10]);
            drop(file.ast());
        }
        // The deepest text that is accepted.
        let text = format!(
            "component c\nequations\n{}x == {}1{}{}\nend\nend\n",
            "if a, x == 1; else ".repeat(48),
            "{a = ".repeat(48),
            "}".repeat(48),
            " end".repeat(48),
        );
        let file = parse("deep.ssc", &text, Profile::Compatible);
        assert_eq!(file.errors(), []);
        drop(file.ast());
        format(&file).unwrap();
        // Chains inside of deep nesting, just below and above the greatest height.
        for (length, expected) in [(90, vec![]), (MAX_CHAIN, vec![ErrorCode::TooDeep])] {
            let text = format!(
                "component c\nequations\nx == {}1{}{}\nend\nend\n",
                "f(1 + 2*".repeat(95),
                " + 1".repeat(length),
                ")".repeat(95),
            );
            let file = parse("deep.ssc", &text, Profile::Compatible);
            let found: Vec<_> = file.errors().iter().map(|error| error.code).collect();
            assert_eq!(found, expected, "{length}");
            drop((file.ast(), format(&file)));
        }
    };
    // Smaller than the stack of any main thread.
    std::thread::Builder::new().stack_size(1 << 20).spawn(check).unwrap().join().unwrap();
}

/// The tree of a long chain takes memory for each token, not for each pair of
/// them: a square would be several gigabytes here.
#[test]
fn a_very_long_chain_needs_little_memory() {
    for link in [" + 1", ".b", "'", "^-1"] {
        let chain = link.repeat(200_000);
        let text = format!("component c\nequations\nx == a{chain}\nend\nend\n");
        let file = parse("long.ssc", &text, Profile::Compatible);
        assert_eq!(file.tree().to_string(), text);
        assert_eq!(file.errors()[0].code, ErrorCode::TooDeep);
    }
}

#[test]
fn items_have_the_spans_of_their_text() {
    let text = "component c\nparameters\n  a = {1, 'm'}; % A\nend\nbranches\n i : p.i -> *;\nend\n\
                equations\n  if a > 1, x == -a' else y == 2 end\nend\nend\n";
    let file = parse("spans.ssc", text, Profile::Compatible);
    assert_eq!(file.errors(), []);
    let Some(Definition::Component(component)) = file.ast().definition else { panic!() };
    let [Section::Members(parameters), Section::Branches(branches), Section::Equations(equations)] =
        &component.sections[..]
    else {
        panic!("{component:?}")
    };
    let member = &parameters.members[0];
    assert_eq!(file.text(member.value.as_ref().unwrap().span), "{1, 'm'}");
    assert_eq!(file.text(member.comment.as_ref().unwrap().span), "% A");
    assert_eq!(file.text(branches.items[0].from.span), "p.i");
    assert_eq!(file.text(branches.items[0].to.span), "*");
    let Statement::If(conditional) = &equations.items[0] else { panic!("{equations:?}") };
    assert_eq!(file.text(conditional.span), "if a > 1, x == -a' else y == 2 end");
    assert_eq!(file.text(conditional.clauses[0].condition.span), "a > 1");
    let Statement::Equation(equation) = &conditional.clauses[0].items[0] else { panic!() };
    assert_eq!(file.text(equation.span), "x == -a'");
    assert_eq!(file.text(equation.right.span), "-a'");
    assert_eq!(file.origin(equation.span).to_string(), "spans.ssc:9:13");
}

/// Codes of the errors in a whole file.
fn codes(text: &str, profile: Profile) -> Vec<ErrorCode> {
    parse("test", text, profile).errors().iter().map(|error| error.code).collect()
}

#[test]
fn compatible_files_cannot_add_enumerations() {
    let text = "component c\nend\nenumeration level\nlow\nhigh\nend\n";
    let file = parse("c.ssc", text, Profile::Compatible);
    let message = file.diagnostics()[0].to_string();
    assert_eq!(file.errors().len(), 1, "{message}");
    assert_eq!(file.errors()[0].code, ErrorCode::ScapeOnly);
    assert!(message.contains("rename the file to `.scape`"), "{message}");
    assert_eq!(codes(text, Profile::Native), []);
}

#[test]
fn every_case_and_let_expression_has_a_value() {
    use ErrorCode::MissingExpression;
    let cases = [
        "x == if a, else 2 end",
        // This reads as `a - 1` without a value.
        "x == if a -1 else 2 end",
        "x == if a, 1 else end",
        "x == .if a, 1; .else .end",
        "x == let k = 1; in end",
    ];
    for text in cases {
        assert_eq!(errors(text), [MissingExpression], "{text}");
    }
    // Only assertions, so no equation, is a valid case.
    assert_eq!(errors("if a, assert(b) else end"), []);
}

#[test]
fn names_that_would_be_lost_are_reported() {
    use ErrorCode as E;
    let cases = [
        ("nodes (a.b = c)\np = q\nend", vec![E::Unexpected]),
        ("components\nr = q(s(2).v = 3)\nend", vec![E::InvalidTarget]),
        ("components\nr = q(s.v = 3)\nend", vec![]),
        ("annotations\n[a, b(2)] : Side = left\nend", vec![E::InvalidTarget]),
        ("annotations\na(3) : Side = left\nend", vec![E::InvalidTarget]),
        ("annotations\na.b : Side = left\nend", vec![E::InvalidTarget]),
        ("annotations\n[a, ~] : Side = left\nend", vec![E::InvalidTarget]),
        ("annotations\na.b = 3\nend", vec![E::InvalidTarget]),
        ("annotations\n[a b] : Side = left\nend", vec![]),
    ];
    for (text, expected) in cases {
        let file = format!("component c\n{text}\nend\n");
        assert_eq!(codes(&file, Profile::Compatible), expected, "{text}");
    }
}

#[test]
fn members_of_classes_have_one_number() {
    for (value, valid) in
        [("(1)", true), ("(-1)", true), ("()", false), ("(1, 2)", false), ("(n = 1)", false)]
    {
        let text = format!("classdef c < int32\nenumeration\na {value}\nend\nend\n");
        let expected = if valid { vec![] } else { vec![ErrorCode::Unexpected] };
        assert_eq!(codes(&text, Profile::Compatible), expected, "{value}");
    }
}

#[test]
fn functions_need_a_result() {
    let codes_of = |header| {
        let text = format!("function {header}\ndefinitions\ny = 1;\nend\nend\n");
        codes(&text, Profile::Compatible)
    };
    assert_eq!(codes_of("y = f"), []);
    assert_eq!(codes_of("f(x)"), [ErrorCode::Unexpected]);
    assert_eq!(codes_of("[] = f(x)"), [ErrorCode::Unexpected]);
}

#[test]
fn words_of_mode_charts_are_ordinary_names_elsewhere() {
    let found = component("inputs\ninitial\nfinal\nentry\nend");
    let [Section::Members(inputs)] = &found.sections[..] else { panic!("{found:?}") };
    assert_eq!(inputs.members.len(), 3);
    assert_eq!(grouped("if a\ninitial\nelse\nmodes\nend"), "if(a? initial : modes)");
    // In a chart, the same word still shows where an `end` is missing.
    let text = "component c\nmodecharts\nm = modechart\nmodes\nmode A\nequations\nx == 1\nend\nend\n\
                transitions\nA -> A : x > 1\nend\nend\nend\nend\n";
    assert_eq!(codes(text, Profile::Compatible), [ErrorCode::MissingEnd]);
}

#[test]
fn names_of_sections_can_be_elements_and_members() {
    assert_eq!(grouped("[a\nnodes\nb]"), "[a; nodes; b]");
    assert_eq!(grouped("[inputs\n1]"), "[inputs; 1]");
    let file = read("enumeration part\nnodes\ninitial\ninputs = 3\nend\n");
    let Some(Definition::Enumeration(part)) = file.definition else { panic!() };
    let names: Vec<_> = part.members.iter().map(|member| member.name.text.as_str()).collect();
    assert_eq!(names, ["nodes", "initial", "inputs"]);
    let found = component("inputs\nnodes;\nend");
    assert!(matches!(&found.sections[..], [Section::Members(inputs)] if inputs.members.len() == 1));
    // Without its closing bracket an array still ends before a section.
    let text = "component c\nparameters\na = [1 2\nend\nnodes\np = q\nend\nend\n";
    assert_eq!(codes(text, Profile::Compatible), [ErrorCode::UnclosedBracket]);
}

#[test]
fn equations_can_begin_with_a_conditional_or_let_expression() {
    let left = |text: &str| match &equations(text)[..] {
        [Statement::Equation(equation)] => show(&equation.left),
        other => panic!("{other:?}"),
    };
    assert_eq!(left("if a, 1 else 2 end == x"), "if(a? 1 : 2)");
    assert_eq!(left("if a, 1 else 2 end + y == x"), "(if(a? 1 : 2) Add y)");
    assert_eq!(left("if a, 1 else 2 end^2 == x"), "(if(a? 1 : 2) Power 2)");
    assert_eq!(left("let k = 1; in k end*y == x"), "(let(1 in k) Multiply y)");
}

#[test]
fn nested_expressions_are_not_counted_as_chains() {
    for (open, close) in [("f(1 + 2*", ")"), ("f(", ")"), ("{a = b(", ")}")] {
        let count = 96 / open.matches(['(', '{']).count();
        let text = format!("x == {}1{}", open.repeat(count), close.repeat(count));
        assert_eq!(errors(&text), [], "{open}");
    }
    let chain = |count| errors(&format!("x == 1{}", " + 1".repeat(count)));
    assert_eq!(chain(MAX_CHAIN), []);
    assert_eq!(chain(MAX_CHAIN + 1), [ErrorCode::TooDeep]);
}

#[test]
fn definitions_need_a_value_before_every_closing_word() {
    for text in ["let a in x == a end", "let if p, a else a = 1 end in x == a end", "let a; in end"]
    {
        assert_eq!(errors(text), [ErrorCode::MissingExpression], "{text}");
    }
    let text = "component c\nevents\nwhen p, a elsewhen q, a = 1; end\nend\nend\n";
    assert_eq!(codes(text, Profile::Compatible), [ErrorCode::MissingExpression]);
}

#[test]
fn fields_have_names_throughout() {
    let cases = [("{a = 1, b == 2}", "b == 2"), ("{a = 1, 'm'}", "'m'"), ("{3, a = 1}", "3")];
    for (value, offending) in cases {
        let text = format!("component c\nvariables\nx = {value};\nend\nend\n");
        let file = parse("c.ssc", &text, Profile::Compatible);
        let [error] = file.errors() else { panic!("{value}: {:?}", file.errors()) };
        assert_eq!((error.code, file.text(error.span)), (ErrorCode::Unexpected, offending));
    }
}

#[test]
fn conditions_and_loops_inside_of_sections_give_one_error() {
    let sections = [
        ("connections", "connect(a, b)"),
        ("branches", "i : p.i -> n.i"),
        ("annotations", "a : Side = left"),
        ("parameters", "x = 1"),
        ("inputs", "x"),
        ("events", "when edge(a), x = 1; end"),
        ("modecharts", "m = modechart\nend"),
    ];
    for (section, statement) in sections {
        for word in ["if a", "for k = 1:3"] {
            let text = format!(
                "component c\n{section}\n{word}\n{statement};\nend\nend\n\
                 equations\nx = 1;\nend\nend\n"
            );
            // The second error shows that the rest is still checked.
            let expected = [ErrorCode::Misplaced, ErrorCode::WrongEquals];
            assert_eq!(codes(&text, Profile::Compatible), expected, "{text}");
        }
    }
}

#[test]
fn numbers_have_no_members() {
    // These read as numbers with a member, which has no meaning. The
    // formatter could not write the first one: `7.n` is no number.
    for text in ["x == 7 .n", "x == 1.38.else9", "x == {1.38.m, 'J/K'}"] {
        assert_eq!(errors(text), [ErrorCode::Unexpected], "{text}");
    }
    let text = "component c\nequations\nx == 2 .^ 3 + 2. .^ 3 + 1 .';\nend\nend\n";
    let formatted = format(&parse("c.ssc", text, Profile::Compatible)).unwrap();
    assert!(formatted.contains("x == 2.^3 + 2. .^3 + 1.';"), "{formatted}");
}
