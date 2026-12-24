//! What a front end needs: places in model files, members of children,
//! supplied inputs, references and flows on existing variables.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use common::{Values, electrical};
use rustscape_ir::{
    BinaryOp, ChartBuilder, ChildId, ComponentBuilder, Diagnostic, DomainBuilder, Expr, ExprKind,
    Library, Number, Operator, Origin, Priority, Shape, UnaryOp, VariableKind,
};

fn place(line: u32, column: u32) -> Origin {
    Origin::Source { file: "tank.scape".into(), line, column }
}

#[test]
fn parts_have_the_place_a_front_end_gives() {
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Tank");
    c.locate(&place(1, 1));
    c.locate(&place(3, 5));
    c.parameter("area", 1.0, "m^2").unwrap();
    let error = c.parameter("area", 1.0, "m^2").unwrap_err();
    assert_eq!(error.code.as_deref(), Some("duplicate-name"));
    assert_eq!(error.labels[0].0, place(3, 5));
    let component = c.finish().unwrap();
    assert_eq!(
        (component.origin, component.parameters[0].origin.clone()),
        (place(1, 1), place(3, 5))
    );
}

#[test]
fn a_message_shows_its_source_line() {
    let error = Diagnostic::error("unit-mismatch", "cannot add `m` and `s`")
        .at(&place(2, 6), "has unit m")
        .with_excerpt("\ta + b")
        .help("check the units");
    assert_eq!(
        error.to_string(),
        "error: cannot add `m` and `s`\n  tank.scape:2:6: has unit m\n    | \ta + b\n    | \t    ^\n  \
         help: check the units"
    );
    let text = serde_json::to_string(&error).unwrap();
    assert_eq!(serde_json::from_str::<Diagnostic>(&text).unwrap(), error);
}

#[test]
fn a_parent_can_use_and_supply_members_of_a_child() {
    let mut library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Gain");
    let k = c.parameter("k", 3.0, "1").unwrap();
    let u = c.input("u", "m", Expr::quantity(5.0, "m")).unwrap();
    let y = c.variable("y", "m").unwrap();
    c.equation(&y, &k * &u).unwrap();
    let gain = c.finish().unwrap();
    let gain = library.add(gain);

    let mut c = ComponentBuilder::new(&library, "Two");
    let (first, second) = (c.child("g(1)", gain).unwrap(), c.child("g(2)", gain).unwrap());
    let of =
        |child: ChildId, inner: &Expr| Expr::within(std::slice::from_ref(inner), child).remove(0);
    let sum = c.variable("sum", "m/s").unwrap();
    // An expression of the child keeps its form.
    let square = of(first, &(&y * 2.0));
    c.equation(&sum, square.der() + of(second, &y).der()).unwrap();
    c.supply(&of(second, &u), of(first, &y)).unwrap();
    assert_eq!(c.supply(&of(second, &y), 1.0).unwrap_err().code.as_deref(), Some("not-a-variable"));
    assert!(c.derived_parameter("p", "1", of(first, &k)).is_ok());
    assert!(c.derived_parameter("q", "m", of(first, &y)).is_err());
    let foreign = Expr::new(ExprKind::Member(ChildId::from_index(7), y.clone()), place(1, 1));
    assert_eq!(c.equation(&foreign, 0.0).unwrap_err().code.as_deref(), Some("foreign-name"));
    let two = c.finish().unwrap();
    let two = library.add(two);
    let model = library.flatten(two).unwrap();
    let kind = |name: &str| model.variables[model.variable(name).unwrap().index()].kind;
    assert_eq!(kind("g(1).u"), VariableKind::Input);
    assert_eq!(kind("g(2).u"), VariableKind::Continuous);
    // The derivative of an expression needs a variable of its own.
    assert_eq!(model.balance(), 0);

    let mut c = ComponentBuilder::new(&library, "Clash");
    let child = c.child("g", gain).unwrap();
    c.supply(&of(child, &u), Expr::quantity(1.0, "m")).unwrap();
    c.supply(&of(child, &u), Expr::quantity(2.0, "m")).unwrap();
    let clash = c.finish().unwrap();
    let clash = library.add(clash);
    let errors = library.flatten(clash).unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some("conflicting-sources"));
}

#[test]
fn a_port_can_be_connected_to_the_reference() {
    let mut e = electrical().unwrap();
    let mut c = ComponentBuilder::new(&e.library, "Loop");
    let (r, s) = (c.child("r", e.resistor).unwrap(), c.child("s", e.source).unwrap());
    c.connect(c.port(s, "p").unwrap(), c.port(r, "p").unwrap()).unwrap();
    c.connect(c.port(s, "n").unwrap(), c.port(r, "n").unwrap()).unwrap();
    c.connect_reference(c.port(r, "n").unwrap());
    let circuit = c.finish().unwrap();
    let circuit = e.library.add(circuit);
    let model = e.library.flatten(circuit).unwrap();
    assert_eq!(model.balance(), 0);
    let count = |reason: &str| {
        model.equations.iter().filter(|e| e.origin.to_string().starts_with(reason)).count()
    };
    assert_eq!(count("conservation"), 1);
}

#[test]
fn an_existing_variable_can_flow_between_domains() {
    let mut library = Library::new();
    let mut domains = Vec::new();
    for (name, across) in [("wire", "v"), ("rail", "u")] {
        let mut d = DomainBuilder::new(&library, name);
        let v = d.across(across, "V", Shape::SCALAR).unwrap();
        d.typical(&v, 2.0, Some(10.0), Some((-5.0, 5.0))).unwrap();
        d.through("i", "mA", Shape::SCALAR).unwrap();
        let domain = d.finish().unwrap();
        domains.push(library.add_domain(domain));
    }
    let mut c = ComponentBuilder::new(&library, "Clip");
    let (a, b) = (c.node("a", domains[0]).unwrap(), c.node("b", domains[1]).unwrap());
    let i = c.variable("i", "A").unwrap();
    let v = c.variable("v", "V").unwrap();
    let (from, to) = (c.flow_end(a, "i").unwrap(), c.flow_end(b, "i").unwrap());
    c.flow(&i, Some(from), Some(to)).unwrap();
    assert_eq!(c.flow(&v, Some(from), None).unwrap_err().code.as_deref(), Some("unit-mismatch"));
    let (va, vb) = (c.across(a, "v").unwrap(), c.across(b, "u").unwrap());
    c.equation(&v, va - vb).unwrap();
    c.equation(&v, Expr::quantity(1.0, "Ohm") * &i).unwrap();
    let clip = c.finish().unwrap();
    let clip = library.add(clip);
    let model = library.flatten(clip).unwrap();
    assert_eq!(model.balance(), 0);
    let start = &model.variables[model.variable("a.v").unwrap().index()];
    assert_eq!((start.nominal, start.bounds), (Some(10.0), Some((-5.0, 5.0))));
    let initial = start.initial.unwrap();
    assert_eq!(initial.priority, Priority::None);
    let values = Values::new(&model, &[], &[]);
    let value: f64 = model.graph.evaluate(initial.value, &values);
    assert_eq!(value, 2.0);
}

#[test]
fn array_elements_and_nested_bundles_have_names() {
    let mut library = Library::new();
    let mut d = DomainBuilder::new(&library, "wire");
    d.across("v", "V", Shape::SCALAR).unwrap();
    d.through("i", "A", Shape::SCALAR).unwrap();
    let wire = d.finish().unwrap();
    let wire = library.add_domain(wire);
    let mut d = DomainBuilder::new(&library, "cable");
    d.member("inner.plus", wire).unwrap();
    assert!(d.member("inner.", wire).is_err());
    let mut c = ComponentBuilder::new(&library, "C");
    assert!(c.variable("x(1,20)", "1").is_ok());
    for name in ["x(1", "x()", "x(a)", "(1)", "a.b", "x(1,)", "1x", ""] {
        let error = c.variable(name, "1").unwrap_err();
        assert_eq!(error.code.as_deref(), Some("invalid-name"), "{name}");
    }
}

#[test]
fn remainders_and_error_functions() {
    let modulo = |a: f64, b: f64| a.binary(BinaryOp::Modulo, b);
    assert_eq!(modulo(5.0, 0.0), 5.0);
    assert_eq!(modulo(-1.0, 3.0), 2.0);
    assert_eq!(modulo(0.3, 0.1), 0.0);
    assert_eq!(modulo(5.0, -3.0), -1.0);
    // Published values.
    assert!((0.5.unary(UnaryOp::Erf) - 0.520_499_877_813_046_5).abs() < 1e-15);
    assert!((3.0.unary(UnaryOp::Erfc) - 2.209_049_699_858_544e-5).abs() < 1e-19);
}

#[test]
fn a_parent_sets_how_variables_of_a_child_start() {
    let mut library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Tank");
    let level = c.variable("level", "m").unwrap();
    c.initial(&level, Expr::quantity(1.0, "m"), Priority::High).unwrap();
    c.equation(level.der(), Expr::quantity(0.0, "m/s")).unwrap();
    let tank = library.add(c.finish().unwrap());

    let mut c = ComponentBuilder::new(&library, "Plant");
    let full = c.parameter("full", 3.0, "m").unwrap();
    let names = ["a", "b", "c", "d"];
    let children: Vec<_> = names.iter().map(|name| c.child(name, tank).unwrap()).collect();
    c.target(children[1], "level", Some(2.0 * full), None).unwrap();
    c.target(children[2], "level", None, Some(Priority::Low)).unwrap();
    c.target(children[3], "level", Some(Expr::quantity(5.0, "cm")), Some(Priority::None)).unwrap();
    assert!(c.target(children[0], "wrong", None, None).is_err());
    let seconds = Some(Expr::quantity(1.0, "s"));
    let error = c.target(children[0], "level", seconds, None).unwrap_err();
    assert_eq!(error.code.as_deref(), Some("unit-mismatch"));
    let plant = library.add(c.finish().unwrap());

    let model = library.flatten(plant).unwrap();
    let values = Values::new(&model, &[], &[]);
    let expected = [
        (1.0, Priority::High),
        (6.0, Priority::High),
        (1.0, Priority::Low),
        (0.05, Priority::None),
    ];
    for (variable, (value, priority)) in model.variables.iter().zip(expected) {
        let initial = variable.initial.as_ref().unwrap();
        assert_eq!(initial.priority, priority, "{}", variable.name);
        let found = model.graph.evaluate(initial.value, &values);
        assert!((found - value).abs() < 1e-12, "{}: {found}", variable.name);
    }
}

#[test]
fn a_parent_sets_the_scale_and_limits_of_a_variable_of_a_child() {
    let mut library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Tank");
    let level = c.variable("level", "m").unwrap();
    c.initial(&level, Expr::quantity(1.0, "m"), Priority::High).unwrap();
    c.bounds(&level, 0.0, 9.0).unwrap();
    c.equation(level.der(), Expr::quantity(0.0, "m/s")).unwrap();
    let tank = c.finish().unwrap();
    let tank = library.add(tank);

    let mut c = ComponentBuilder::new(&library, "Plant");
    let a = c.child("a", tank).unwrap();
    c.child("b", tank).unwrap();
    c.target_range(a, "level", Some(0.01), None, Some(5.0)).unwrap();
    for (name, nominal, lower, code) in [
        ("depth", None, None, "unknown-name"),
        ("level", Some(-1.0), None, "invalid-nominal"),
        ("level", Some(f64::NAN), None, "invalid-nominal"),
        ("level", None, Some(9.0), "invalid-bounds"),
        ("level", None, Some(f64::NAN), "invalid-bounds"),
    ] {
        let error = c.target_range(a, name, nominal, lower, None).unwrap_err();
        assert_eq!(error.code.as_deref(), Some(code), "{error}");
    }
    let plant = c.finish().unwrap();
    let plant = library.add(plant);
    let model = library.flatten(plant).unwrap();
    let (a, b) = (&model.variables[0], &model.variables[1]);
    assert_eq!((a.nominal, a.bounds), (Some(0.01), Some((0.0, 5.0))));
    assert_eq!((b.nominal, b.bounds), (None, Some((0.0, 9.0))));
    // The value of the start is still the child's own.
    assert_eq!(a.initial.unwrap().priority, Priority::High);
}

#[test]
fn operators_and_charts_can_use_declared_variables() {
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Echo");
    let sound = c.variable("sound", "m").unwrap();
    let echo = c.variable("echo", "cm").unwrap();
    let held = c.discrete("held", "1", 0.0).unwrap();
    c.equation(sound.der(), Expr::quantity(1.0, "m/s")).unwrap();
    let delay = Operator::Delay {
        input: sound.clone(),
        delay: Expr::quantity(1.0, "s"),
        maximum: None,
        history: None,
    };
    let code = |result: Result<(), Diagnostic>| result.unwrap_err().code.unwrap().into_owned();
    c.operator_for(&echo, &delay).unwrap();
    assert_eq!(code(c.operator_for(&held, &delay)), "type-mismatch");
    assert_eq!(code(c.operator_for(&Expr::from(1.0), &delay)), "not-a-variable");

    let mut chart = ChartBuilder::new();
    chart.mode("only");
    assert_eq!(code(c.chart_for(&echo, &chart)), "type-mismatch");
    c.chart_for(&held, &chart).unwrap();
    assert_eq!(code(c.chart_for(&held, &chart)), "type-mismatch");
    let component = c.finish().unwrap();
    assert_eq!((component.operators.len(), component.charts.len()), (1, 1));
    assert_eq!(component.variables[component.charts[0].active.index()].name, "held");
}

#[test]
fn names_may_look_different_if_a_front_end_asks() {
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Circuit");
    assert_eq!(c.variable("I(p,n)", "A").unwrap_err().code.as_deref(), Some("invalid-name"));
    c.permit_any_names();
    c.variable("I(p,n)", "A").unwrap();
    c.variable("I(p,n)#sum", "A").unwrap();
    assert_eq!(c.variable("I(p,n)", "A").unwrap_err().code.as_deref(), Some("duplicate-name"));
    for name in ["", "I(p, n)", "a\tb"] {
        assert_eq!(c.variable(name, "A").unwrap_err().code.as_deref(), Some("invalid-name"));
    }
}

#[test]
fn a_partial_derivative_holds_everything_else() {
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Slope");
    let (x, y) = (c.variable("x", "V").unwrap(), c.variable("y", "V").unwrap());
    let z = c.variable("z", "V^2").unwrap();
    // Of x^2 y + dx/dt s y V by x: 2 x y.
    let whole = &x * &x * &y + x.der() * Expr::quantity(1.0, "V*s") * &y;
    let kept = c.keep(&whole).unwrap();
    c.equation(&z, kept.partial(&x)).unwrap();
    let error = c.keep(&whole.partial(&(&x * 2.0))).unwrap_err();
    assert_eq!(error.code.as_deref(), Some("not-a-variable"));
    let component = c.finish().unwrap();
    let mut library = library;
    let id = library.add(component);
    let model = library.flatten(id).unwrap();
    let values = Values::new(&model, &[("x", 3.0), ("y", 5.0), ("z", 1.0)], &[("x", 7.0)]);
    let residual: f64 = model.graph.evaluate(model.equations[0].residual, &values);
    assert_eq!(residual.abs(), 29.0);
}
