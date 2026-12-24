//! Domains, connections, hierarchy and hybrid behaviour.
#![allow(clippy::unwrap_used, clippy::many_single_char_names, clippy::cast_precision_loss)]

mod common;

use common::{Outcome, Values, electrical, electrical_domain};
use rustscape_ir::{
    BinaryOp, ChartBuilder, ComponentBuilder, ComponentId, Direction, DomainBuilder, DomainId,
    Expr, Library, Model, Operator, Origin, Shape, Trigger, UnaryOp,
};

fn add(
    library: &mut Library,
    name: &str,
    build: impl FnOnce(&mut ComponentBuilder) -> Outcome,
) -> Outcome<ComponentId> {
    let mut c = ComponentBuilder::new(library, name);
    build(&mut c)?;
    let component = c.finish()?;
    Ok(library.add(component))
}

/// Residuals at a known state must all vanish.
fn assert_solves(model: &Model, now: &[(&str, f64)], der: &[(&str, f64)]) {
    let values = Values::new(model, now, der);
    for equation in &model.equations {
        let residual = model.graph.evaluate(equation.residual, &values);
        assert!(residual.abs() < 1e-12, "{} {}: {residual}", equation.owner, equation.origin);
    }
}

#[test]
fn two_level_composite_flattens() {
    let mut e = electrical().unwrap();
    // A divider whose resistance is a parameter, inside a test circuit.
    let divider = add(&mut e.library, "Divider", |c| {
        let total = c.parameter("total", 4.0, "kOhm")?;
        let (p, m, n) = (c.node("p", e.domain)?, c.node("m", e.domain)?, c.node("n", e.domain)?);
        let (upper, lower) = (c.child("upper", e.resistor)?, c.child("lower", e.resistor)?);
        c.set(upper, "R", &total * 0.25)?;
        c.set(lower, "R", &total * 0.75)?;
        c.connect(p, c.port(upper, "p")?)?;
        c.connect(c.port(upper, "n")?, m)?;
        c.connect(m, c.port(lower, "p")?)?;
        c.connect(c.port(lower, "n")?, n)
    })
    .unwrap();
    let circuit = add(&mut e.library, "Circuit", |c| {
        let (d, s, g) = (c.child("d", divider)?, c.child("s", e.source)?, c.child("g", e.ground)?);
        c.set(d, "total", Expr::quantity(8.0, "kOhm"))?;
        c.set(s, "V", Expr::quantity(8.0, "V"))?;
        c.connect(c.port(s, "p")?, c.port(d, "p")?)?;
        c.connect(c.port(s, "n")?, c.port(d, "n")?)?;
        c.connect(c.port(g, "p")?, c.port(d, "n")?)
    })
    .unwrap();
    let model = e.library.flatten(circuit).unwrap();
    assert_eq!(model.balance(), 0);
    // Four components, three connection points.
    assert_eq!((model.equations.len(), model.variables.len()), (7, 7));
    let names: Vec<&str> = model.variables.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["d.upper.i", "d.lower.i", "s.i", "g.i", "d.p.v", "d.m.v", "d.n.v"]);
    // 8 V across 2 kOhm and 6 kOhm.
    assert_solves(
        &model,
        &[
            ("d.p.v", 8.0),
            ("d.m.v", 6.0),
            ("d.n.v", 0.0),
            ("d.upper.i", 1e-3),
            ("d.lower.i", 1e-3),
            ("s.i", -1e-3),
            ("g.i", 0.0),
        ],
        &[],
    );
    assert_eq!(model.equations[0].owner, "d.upper");
    assert!(model.equations[0].origin.to_string().contains("mod.rs"));
}

/// Between two calls, the library can grow and the builder can wait.
#[test]
fn a_builder_can_let_go_of_its_library() {
    let mut library = Library::new();
    let place = |line| Origin::Source { file: "a.py".into(), line, column: 1 };
    let mut c = ComponentBuilder::new(&library, "Late");
    c.locate(&place(3));
    let x = c.variable("x", "V").unwrap();
    let waiting = c.suspend();
    let domain = electrical_domain(&mut library).unwrap();
    let mut c = waiting.resume(&library);
    c.node("p", domain).unwrap();
    // It still knows its names and the last place.
    let error = c.variable("x", "V").unwrap_err();
    assert_eq!(error.labels[0].0, place(3));
    c.equation(&x, Expr::quantity(1.0, "V")).unwrap();
    let component = c.finish().unwrap();
    let count = (component.variables.len(), component.nodes.len(), component.equations.len());
    assert_eq!((count, component.origin), ((1, 1, 1), place(3)));
}

#[test]
fn conservation_holds_for_any_number_of_nodes() {
    for count in [2_usize, 3, 50] {
        let mut library = Library::new();
        let domain = electrical_domain(&mut library).unwrap();
        // Alternating directions, to test the signs.
        let part = |library: &mut Library, name: &str, inward: bool| {
            add(library, name, |c| {
                let (a, b) = (c.node("a", domain)?, c.node("b", domain)?);
                let (from, to) = if inward { (a, b) } else { (b, a) };
                c.branch("i", "i", from, Some(to))?;
                c.branch("leak", "i", b, None).map(drop)
            })
            .unwrap()
        };
        let parts = [part(&mut library, "In", true), part(&mut library, "Out", false)];
        let star = add(&mut library, "Star", |c| {
            let children: Vec<_> = (0..count)
                .map(|k| c.child(&format!("c{k}"), parts[k % 2]))
                .collect::<Outcome<_>>()?;
            for pair in children.windows(2) {
                c.connect(c.port(pair[0], "a")?, c.port(pair[1], "a")?)?;
            }
            Ok(())
        })
        .unwrap();
        let model = library.flatten(star).unwrap();
        let equation = model.equations.iter().find(|e| e.owner == "c0.a").unwrap();
        let Origin::Generated { reason, from } = &equation.origin else { panic!("not generated") };
        assert_eq!(reason, "conservation of i");
        assert_eq!(from.len(), count, "lists every connected port");
        let names: Vec<String> = (0..count).map(|k| format!("c{k}.i")).collect();
        let currents: Vec<(&str, f64)> =
            names.iter().enumerate().map(|(k, n)| (n.as_str(), (k * k + 1) as f64)).collect();
        let expected: f64 =
            currents.iter().enumerate().map(|(k, (_, i))| if k % 2 == 0 { *i } else { -i }).sum();
        let values = Values::new(&model, &currents, &[]);
        assert_eq!(model.graph.evaluate(equation.residual, &values), expected);
        // One shared voltage for all connected nodes.
        let voltages = model.variables.iter().filter(|v| v.name.ends_with(".a.v")).count();
        assert_eq!(voltages, 1);
    }
}

#[test]
fn floating_networks_are_reported() {
    let mut e = electrical().unwrap();
    let circuit = add(&mut e.library, "Loop", |c| {
        let (s, r) = (c.child("s", e.source)?, c.child("r", e.resistor)?);
        c.connect(c.port(s, "p")?, c.port(r, "p")?)?;
        c.connect(c.port(s, "n")?, c.port(r, "n")?)
    })
    .unwrap();
    let errors = e.library.flatten(circuit).unwrap_err();
    assert_eq!(errors.len(), 1);
    let text = errors[0].to_string();
    for part in ["s.p", "s.n", "r.p", "r.n", "connect an electrical reference"] {
        assert!(text.contains(part), "`{part}` missing from: {text}");
    }
}

/// Pressure and mass flow, where the reference is a volume of fluid.
fn fluid(library: &mut Library) -> Outcome<(DomainId, ComponentId, ComponentId)> {
    let mut d = DomainBuilder::new(library, "liquid");
    d.across("p", "Pa", Shape::SCALAR)?;
    d.through("mdot", "kg/s", Shape::SCALAR)?;
    d.parameter("density", 998.0, "kg/m^3")?;
    d.require_reference("add a component that holds a volume of fluid, such as a tank");
    let domain = d.finish()?;
    let domain = library.add_domain(domain);
    let pipe = add(library, "Pipe", |c| {
        let (a, b) = (c.node("a", domain)?, c.node("b", domain)?);
        let flow = c.branch("mdot", "mdot", a, Some(b))?;
        let k = c.parameter("k", 1.0, "l/(s*Pa)")?;
        let density = c.domain_parameter(a, "density")?;
        c.equation(flow, k * density * (c.across(a, "p")? - c.across(b, "p")?))
    })?;
    let tank = add(library, "Tank", |c| {
        let a = c.node("a", domain)?;
        let flow = c.branch("mdot", "mdot", a, None)?;
        let compliance = c.parameter("c", 1.0, "kg/Pa")?;
        c.equation(flow, compliance * c.across(a, "p")?.der())
    })?;
    Ok((domain, pipe, tank))
}

#[test]
fn fluid_circuit_without_volume_is_reported() {
    let mut library = Library::new();
    let (_, pipe, tank) = fluid(&mut library).unwrap();
    let closed = |with_tank: bool| {
        move |c: &mut ComponentBuilder| {
            let (x, y) = (c.child("x", pipe)?, c.child("y", pipe)?);
            c.connect(c.port(x, "a")?, c.port(y, "a")?)?;
            c.connect(c.port(x, "b")?, c.port(y, "b")?)?;
            if with_tank {
                let t = c.child("t", tank)?;
                c.connect(c.port(t, "a")?, c.port(x, "a")?)?;
            }
            Ok(())
        }
    };
    let without = add(&mut library, "Without", closed(false)).unwrap();
    let text = library.flatten(without).unwrap_err()[0].to_string();
    assert!(text.contains("x.a") && text.contains("holds a volume"), "{text}");
    let with = add(&mut library, "With", closed(true)).unwrap();
    assert_eq!(library.flatten(with).unwrap().balance(), 0);
}

#[test]
fn bundled_domains_connect_member_by_member() {
    let mut library = Library::new();
    let electrical = electrical_domain(&mut library).unwrap();
    let mut d = DomainBuilder::new(&library, "rotational");
    d.across("w", "rad/s", Shape::SCALAR).unwrap();
    d.through("t", "N*m", Shape::SCALAR).unwrap();
    let domain = d.finish().unwrap();
    let rotational = library.add_domain(domain);
    let mut d = DomainBuilder::new(&library, "motor_port");
    d.member("shaft", rotational).unwrap();
    d.member("supply", electrical).unwrap();
    let domain = d.finish().unwrap();
    let bundle = library.add_domain(domain);
    let mut nested = DomainBuilder::new(&library, "nested");
    assert!(nested.member("inner", bundle).unwrap_err().to_string().contains("bundle"));

    let part = add(&mut library, "Part", |c| {
        let port = c.node("port", bundle)?;
        assert!(c.across(port, "v").unwrap_err().to_string().contains("shaft, supply"));
        let (shaft, supply) = (c.member(port, "shaft")?, c.member(port, "supply")?);
        let torque = c.branch("t", "t", shaft, None)?;
        let current = c.branch("i", "i", supply, None)?;
        let k = c.parameter("k", 2.0, "V*s/rad")?;
        c.equation(c.across(supply, "v")?, &k * c.across(shaft, "w")?)?;
        c.equation(torque, -k * current)
    })
    .unwrap();
    let pair = add(&mut library, "Pair", |c| {
        let (a, b) = (c.child("a", part)?, c.child("b", part)?);
        let text = c.connect(c.port(a, "port.shaft")?, c.port(b, "port.supply")?).unwrap_err();
        assert!(text.to_string().contains("`a.port.shaft` (rotational)"), "{text}");
        assert!(text.to_string().contains("`b.port.supply` (electrical)"), "{text}");
        c.connect(c.port(a, "port")?, c.port(b, "port")?)
    })
    .unwrap();
    let model = library.flatten(pair).unwrap();
    let generated: Vec<String> = model
        .equations
        .iter()
        .filter(|e| matches!(e.origin, Origin::Generated { .. }))
        .map(|e| e.origin.to_string())
        .collect();
    assert_eq!(
        generated,
        [
            "conservation of t at a.port.shaft, b.port.shaft",
            "conservation of i at a.port.supply, b.port.supply"
        ]
    );
    // Units stay flagged: V*s/rad and N*m/A are the same without the angle.
    assert_eq!((model.variables.len(), model.balance()), (6, 0));
}

#[test]
fn domains_supply_missing_relations() {
    let library = &mut Library::new();
    // Position and velocity share one force.
    let position = |with_relation: bool| {
        let mut d = DomainBuilder::new(library, "position");
        let x = d.across("x", "m", Shape::SCALAR)?;
        let v = d.across("v", "m/s", Shape::SCALAR)?;
        d.through("f", "N", Shape::SCALAR)?;
        if with_relation {
            d.equation(x.der(), v)?;
        }
        d.finish()
    };
    let text = position(false).unwrap_err().to_string();
    assert!(
        text.contains("2 across and 1 through") && text.contains("needs 1 equations"),
        "{text}"
    );
    let domain = position(true).unwrap();
    let domain = library.add_domain(domain);
    let mass = add(library, "Mass", |c| {
        let a = c.node("a", domain)?;
        let f = c.branch("f", "f", a, None)?;
        c.equation(f, Expr::quantity(2.0, "kg") * c.across(a, "v")?.der())
    })
    .unwrap();
    let model = library.flatten(mass).unwrap();
    assert_eq!(model.balance(), 0);
    assert_solves(&model, &[("f", 0.0), ("a.x", 1.0), ("a.v", 3.0)], &[("a.x", 3.0), ("a.v", 0.0)]);
}

#[test]
fn domains_with_several_pairs() {
    let library = &mut Library::new();
    let mut d = DomainBuilder::new(library, "thermal_liquid");
    d.across("p", "Pa", Shape::SCALAR).unwrap();
    d.across("T", "K", Shape::SCALAR).unwrap();
    d.through("mdot", "kg/s", Shape::SCALAR).unwrap();
    d.through("phi", "W", Shape::SCALAR).unwrap();
    let domain = d.finish().unwrap();
    let domain = library.add_domain(domain);
    let chamber = add(library, "Chamber", |c| {
        let a = c.node("a", domain)?;
        c.across(a, "p")?;
        c.across(a, "T")?;
        c.branch("mdot", "mdot", a, None)?;
        c.branch("phi", "phi", a, None)?;
        c.equation(c.across(a, "p")?, Expr::quantity(1.0, "atm"))?;
        c.equation(c.across(a, "T")?, Expr::quantity(20.0, "degC"))
    })
    .unwrap();
    let model = library.flatten(chamber).unwrap();
    assert_eq!((model.equations.len(), model.balance()), (4, 0));
}

#[test]
fn domain_parameters_spread_through_components() {
    let mut library = Library::new();
    let (domain, pipe, tank) = fluid(&mut library).unwrap();
    let fill = add(&mut library, "Fill", |c| {
        let a = c.node("a", domain)?;
        let density = c.parameter("density", 1.2, "g/ml")?;
        c.set_domain_parameter(a, "density", density)
    })
    .unwrap();
    let wall = add(&mut library, "Wall", |c| {
        let (a, b) = (c.node("a", domain)?, c.node("b", domain)?);
        c.block_domain_parameters();
        let flow = c.branch("mdot", "mdot", a, Some(b))?;
        c.equation(flow, Expr::quantity(0.0, "kg/s"))
    })
    .unwrap();
    // fill - x - y | wall | z - tank, optionally with a second source.
    let mut chain = |second: bool| {
        let id = add(&mut library, "Chain", |c| {
            let (x, y, z) = (c.child("x", pipe)?, c.child("y", pipe)?, c.child("z", pipe)?);
            let (w, f, t) = (c.child("w", wall)?, c.child("f", fill)?, c.child("t", tank)?);
            for (a, b) in [((x, "b"), (y, "a")), ((y, "b"), (w, "a")), ((w, "b"), (z, "a"))] {
                c.connect(c.port(a.0, a.1)?, c.port(b.0, b.1)?)?;
            }
            c.connect(c.port(f, "a")?, c.port(x, "a")?)?;
            c.connect(c.port(z, "b")?, c.port(t, "a")?)?;
            if second {
                let g = c.child("g", fill)?;
                c.connect(c.port(g, "a")?, c.port(y, "b")?)?;
            }
            Ok(())
        })?;
        Ok::<_, rustscape_ir::Diagnostic>(library.flatten(id))
    };
    let model = chain(false).unwrap().unwrap();
    let values = Values::new(&model, &[], &[]);
    let densities: Vec<(&str, f64)> = model
        .parameters
        .iter()
        .filter(|p| p.name.ends_with("a.density"))
        .map(|p| (p.name.as_str(), model.graph.evaluate(p.value.unwrap(), &values)))
        .collect();
    // One value before the wall, taken from `f`, and the default after it.
    assert_eq!(densities, [("x.a.density", 1200.0), ("z.a.density", 998.0)]);

    let errors = chain(true).unwrap().unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].to_string().contains("`f` and `g` both set"), "{}", errors[0]);
}

#[test]
fn parameters_without_a_value_are_reported() {
    let library = &mut Library::new();
    let part = add(library, "Part", |c| c.required_parameter("k", "N/m").map(drop)).unwrap();
    let unset = add(library, "Unset", |c| c.child("part", part).map(drop)).unwrap();
    let text = library.flatten(unset).unwrap_err()[0].to_string();
    assert!(text.contains("`part.k` has no value"), "{text}");
    let set = add(library, "Set", |c| {
        let child = c.child("part", part)?;
        let text = c.set(child, "k", Expr::quantity(1.0, "N")).unwrap_err().to_string();
        assert!(text.contains("`N/m` and `N`"), "{text}");
        let text = c.set(child, "q", 1.0).unwrap_err().to_string();
        assert!(text.contains("it has: k"), "{text}");
        c.set(child, "k", Expr::quantity(1.0, "N/mm"))
    })
    .unwrap();
    assert!(library.flatten(set).is_ok());
}

#[test]
fn values_that_vary_cannot_set_parameters() {
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Test");
    let x = c.variable("x", "1").unwrap();
    let text = c.derived_parameter("k", "1", x).unwrap_err().to_string();
    assert!(text.contains("may depend only on parameters"), "{text}");
}

fn round_trip(model: &Model) {
    let text = serde_json::to_string(model).unwrap();
    let back: Model = serde_json::from_str(&text).unwrap();
    assert_eq!(&back, model);
    assert_eq!(back.dump(), model.dump());
}

/// JSON has no infinity, so a missing limit must be stored in another way.
#[test]
fn bounds_with_one_side_survive_serialisation() {
    let library = &mut Library::new();
    let id = add(library, "Bounded", |c| {
        for (name, low, high) in [("low", 0.0, f64::INFINITY), ("high", f64::NEG_INFINITY, 3.0)] {
            let x = c.variable(name, "m")?;
            c.bounds(&x, low, high)?;
            c.equation(&x, Expr::quantity(1.0, "m"))?;
        }
        let free = c.variable("free", "m")?;
        c.equation(&free, Expr::quantity(1.0, "m"))
    })
    .unwrap();
    let model = library.flatten(id).unwrap();
    let bounds: Vec<_> = model.variables.iter().map(|variable| variable.bounds).collect();
    let expected = [Some((0.0, f64::INFINITY)), Some((f64::NEG_INFINITY, 3.0)), None];
    assert_eq!(bounds, expected);
    round_trip(&model);
}

#[test]
fn hybrid_behaviour_survives_serialisation() {
    let library = &mut Library::new();
    let id = add(library, "Hybrid", |c| {
        let x = c.variable("x", "m")?;
        let count = c.discrete("count", "1", 0.0)?;
        let limit = c.discrete("limit", "m", Expr::quantity(1.0, "m"))?;
        c.equation(x.der(), Expr::quantity(1.0, "m/s") - &x / Expr::quantity(3.0, "s"))?;
        let passed = x.combine(BinaryOp::Greater, &limit);
        c.clause(&[
            (Trigger::Start, &[(&count, Expr::from(1.0))]),
            (
                Trigger::BecomesTrue(passed.clone()),
                &[(&count, count.previous() + 1.0), (&limit, limit.previous() * 2.0)],
            ),
        ])?;
        let seconds = |value| Expr::quantity(value, "s");
        let input = || x.clone();
        for (name, operator) in [
            (
                "area",
                Operator::Integral {
                    input: input(),
                    initial: Expr::quantity(0.0, "m*s"),
                    reset: Some(passed),
                },
            ),
            (
                "late",
                Operator::Delay {
                    input: input(),
                    delay: seconds(0.1),
                    maximum: Some(seconds(0.5)),
                    history: None,
                },
            ),
            (
                "ramp",
                Operator::Transition {
                    input: limit.clone(),
                    delay: seconds(0.0),
                    rise: seconds(1e-9),
                    fall: seconds(0.3),
                },
            ),
            (
                "slow",
                Operator::Slew {
                    input: input(),
                    rise: Expr::quantity(1.0, "m/s"),
                    fall: Expr::quantity(0.1, "m/s"),
                },
            ),
            (
                "crossed",
                Operator::LastCrossing { input: &x - &limit, direction: Direction::Rising },
            ),
            (
                "filtered",
                Operator::Laplace {
                    input: input(),
                    numerator: vec![Expr::from(1.0)],
                    denominator: vec![Expr::from(1.0), seconds(1.0 / 3.0)],
                },
            ),
        ] {
            c.operator(name, &operator)?;
        }
        Ok(())
    })
    .unwrap();
    let model = library.flatten(id).unwrap();
    assert_eq!((model.events.len(), model.operators.len(), model.balance()), (2, 6, 0));
    let unit = |name: &str| {
        model.variables[model.variable(name).unwrap().index()].unit.dimension().to_string()
    };
    assert_eq!([unit("area"), unit("crossed"), unit("filtered")], ["m*s", "s", "m"]);
    round_trip(&model);

    // An update uses the values from before the event.
    let values = Values::new(&model, &[("count", 4.0), ("limit", 3.0)], &[]);
    let updates: Vec<f64> =
        model.events[1].updates.iter().map(|(_, v)| model.graph.evaluate(*v, &values)).collect();
    assert_eq!(updates, [5.0, 6.0]);
}

#[test]
fn events_and_operators_check_their_operands() {
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Test");
    let x = c.variable("x", "m").unwrap();
    let n = c.discrete("n", "1", 0.0).unwrap();
    let positive = x.combine(BinaryOp::Greater, Expr::quantity(0.0, "m"));
    let text = c.when(positive.clone(), &[(&x, x.clone())]).unwrap_err().to_string();
    assert!(text.contains("not discrete"), "{text}");
    let twice = [(&n, Expr::from(1.0)), (&n, Expr::from(2.0))];
    assert!(c.when(positive, &twice).unwrap_err().to_string().contains("assigned twice"));
    assert!(c.when(x.clone(), &[]).unwrap_err().to_string().contains("condition"));
    assert!(c.equation(n.der(), 0.0).unwrap_err().to_string().contains("no time derivative"));
    let bad = Operator::Delay { input: x.clone(), delay: x, maximum: None, history: None };
    assert!(c.operator("late", &bad).unwrap_err().to_string().contains("`s` and `m`"));
}

/// A diode with stored charge: `i = Is (exp(v/Vt) - 1) + d/dt (tt * Id + Cj v)`,
/// a textbook model, to show that charge-based devices need nothing new.
fn diode(library: &mut Library, domain: DomainId) -> Outcome<ComponentId> {
    add(library, "Diode", |c| {
        let saturation = c.parameter("Is", 1e-14, "A")?;
        let thermal = c.parameter("Vt", 25.85, "mV")?;
        let transit = c.parameter("tt", 5.0, "ns")?;
        let junction = c.parameter("Cj", 2.0, "pF")?;
        let (p, n) = (c.node("p", domain)?, c.node("n", domain)?);
        let i = c.branch("i", "i", p, Some(n))?;
        let v = c.across(p, "v")? - c.across(n, "v")?;
        let forward = saturation * ((&v / thermal).apply(UnaryOp::Exp) - 1.0);
        let charge = transit * &forward + junction * v;
        c.equation(i, forward + charge.der())
    })
}

/// A switch branch: a short or an open circuit depending on a condition.
fn switch(library: &mut Library, domain: DomainId) -> Outcome<ComponentId> {
    add(library, "Switch", |c| {
        let period = c.parameter("period", 1.0, "ms")?;
        let (p, n) = (c.node("p", domain)?, c.node("n", domain)?);
        let i = c.branch("i", "i", p, Some(n))?;
        let v = c.across(p, "v")? - c.across(n, "v")?;
        let closed =
            Expr::time().combine(BinaryOp::Modulo, &period).combine(BinaryOp::Less, period / 2.0);
        let (volt, ampere) = (Expr::quantity(1.0, "V"), Expr::quantity(1.0, "A"));
        c.equation(closed.select(v / volt, i / ampere), 0.0)
    })
}

#[test]
fn charge_storing_diode_and_switch_branch_are_expressible() {
    let mut library = Library::new();
    let domain = electrical_domain(&mut library).unwrap();
    let ids = [diode(&mut library, domain).unwrap(), switch(&mut library, domain).unwrap()];
    let ground = add(&mut library, "Ground", |c| {
        let p = c.node("p", domain)?;
        c.branch("i", "i", p, None)?;
        c.equation(c.across(p, "v")?, Expr::quantity(0.0, "V"))
    })
    .unwrap();
    let circuit = add(&mut library, "Circuit", |c| {
        let (d, s, g) = (c.child("d", ids[0])?, c.child("s", ids[1])?, c.child("g", ground)?);
        c.connect(c.port(d, "p")?, c.port(s, "p")?)?;
        c.connect(c.port(d, "n")?, c.port(s, "n")?)?;
        c.connect(c.port(d, "n")?, c.port(g, "p")?)
    })
    .unwrap();
    let model = library.flatten(circuit).unwrap();
    assert_eq!(model.balance(), 0);
    round_trip(&model);

    // The charge is a variable of its own and its derivative is used directly.
    let charge = model.variables.iter().find(|v| v.name.starts_with("d.der#")).unwrap();
    assert_eq!(charge.unit.dimension().to_string(), "s*A");
    let v: f64 = 0.6;
    let current = 1e-14 * ((v / 0.025_85).exp() - 1.0);
    let q = 5e-9 * current + 2e-12 * v;
    let name = charge.name.as_str();
    let mut values = Values::new(
        &model,
        &[
            ("d.p.v", v),
            ("d.n.v", 0.0),
            ("d.i", current + 0.25),
            ("s.i", 0.0),
            ("g.i", 0.0),
            (name, q),
        ],
        &[(name, 0.25)],
    );
    let residuals = |values: &Values, owner: &str| -> Vec<f64> {
        let own = model.equations.iter().filter(|e| e.owner == owner);
        own.map(|e| model.graph.evaluate(e.residual, values)).collect()
    };
    for residual in residuals(&values, "d") {
        assert!(residual.abs() < 1e-15, "{residual}");
    }
    // Closed: the voltage must vanish. Open: the current must.
    assert_eq!(residuals(&values, "s"), [0.6]);
    values.time = 0.7e-3;
    assert_eq!(residuals(&values, "s"), [0.0]);
}

/// A mass that bounces or is held, with every kind of trigger and memory.
fn contact(c: &mut ComponentBuilder) -> Outcome {
    let held = c.parameter("held", 0.0, "1")?;
    let (x, v) = (c.variable("x", "m")?, c.variable("v", "m/s")?);
    c.equation(x.der(), &v)?;
    let leaving = c.discrete("leaving", "m/s", Expr::quantity(0.0, "m/s"))?;
    let mut chart = ChartBuilder::new();
    let (free, rest) = (chart.mode("free"), chart.mode("rest"));
    let bounce = chart.mode("bounce");
    chart.equation(free, v.der(), Expr::quantity(-9.81, "m/s^2"));
    chart.equation(rest, &v, Expr::quantity(0.0, "m/s"));
    chart.equation(bounce, &v, &leaving);
    chart.on_entry(bounce, &leaving, -0.6 * &v);
    chart.initial(rest, held.combine(BinaryOp::Greater, 0.5));
    let low = x.combine(BinaryOp::Less, Expr::quantity(0.0, "m"));
    let late = Expr::time().combine(BinaryOp::Greater, Expr::quantity(9.0, "s"));
    chart.transition_through(free, bounce, free, low.clone());
    chart.transition(free, rest, late.clone());
    let mode = c.chart("contact", &chart)?;

    let count = c.discrete("count", "1", 0.0)?;
    let edge = |condition: &Expr| Trigger::BecomesTrue(condition.clone());
    let quick = Trigger::While(Box::new(edge(&low)), free.is_active(&mode));
    let either = Trigger::Any(vec![Trigger::Start, edge(&late)]);
    let both = Trigger::All(vec![edge(&late), edge(&low)]);
    c.clause(&[
        (Trigger::Unless(Box::new(either), Box::new(both)), &[(&count, 0.0.into())]),
        (quick, &[(&count, count.previous() + 1.0)]),
    ])?;
    let (delay, history) = (Expr::quantity(0.1, "s"), Some(Expr::quantity(1.0, "m")));
    c.operator("late", &Operator::Delay { input: x.clone(), delay, maximum: None, history })?;
    let window = Expr::quantity(2.0, "s");
    c.operator("recent", &Operator::MovingIntegral { input: x, window })?;
    Ok(())
}

#[test]
fn dumps_match_snapshots() {
    let e = &mut electrical().unwrap();
    let rc = add(&mut e.library, "RC", |c| {
        let (s, r) = (c.child("source", e.source)?, c.child("r", e.resistor)?);
        let (k, g) = (c.child("c", e.capacitor)?, c.child("ground", e.ground)?);
        c.connect(c.port(s, "p")?, c.port(r, "p")?)?;
        c.connect(c.port(r, "n")?, c.port(k, "p")?)?;
        c.connect(c.port(k, "n")?, c.port(s, "n")?)?;
        c.connect(c.port(g, "p")?, c.port(s, "n")?)
    })
    .unwrap();
    let diode = diode(&mut e.library, e.domain).unwrap();
    let rectifier = add(&mut e.library, "Rectifier", |c| {
        let (d, r) = (c.child("d", diode)?, c.child("r", e.resistor)?);
        let (s, g) = (c.child("s", e.source)?, c.child("g", e.ground)?);
        c.connect(c.port(s, "p")?, c.port(d, "p")?)?;
        c.connect(c.port(d, "n")?, c.port(r, "p")?)?;
        c.connect(c.port(r, "n")?, c.port(s, "n")?)?;
        c.connect(c.port(g, "p")?, c.port(r, "n")?)
    })
    .unwrap();
    let pendulum = add(&mut e.library, "Pendulum", |c| {
        let length = c.parameter("L", 1.0, "m")?;
        let (x, y) = (c.variable("x", "m")?, c.variable("y", "m")?);
        let (vx, vy) = (c.variable("vx", "m/s")?, c.variable("vy", "m/s")?);
        let tension = c.variable("tension", "1/s^2")?;
        c.equation(x.der(), &vx)?;
        c.equation(y.der(), &vy)?;
        c.equation(vx.der(), -&tension * &x)?;
        c.equation(vy.der(), -tension * &y - Expr::quantity(9.81, "m/s^2"))?;
        c.equation(x.pow(2.0) + y.pow(2.0), length.pow(2.0))?;
        c.initial_equation(x, length)
    })
    .unwrap();
    let counter = add(&mut e.library, "Counter", |c| {
        let level = c.discrete("level", "1", 0.0)?;
        let smooth = Operator::Transition {
            input: level.clone(),
            delay: Expr::quantity(0.0, "s"),
            rise: Expr::quantity(1.0, "us"),
            fall: Expr::quantity(2.0, "us"),
        };
        c.operator("out", &smooth)?;
        let late = Expr::time().combine(BinaryOp::GreaterEqual, Expr::quantity(1.0, "s"));
        c.clause(&[
            (Trigger::Start, &[(&level, Expr::from(1.0))]),
            (Trigger::BecomesTrue(late), &[(&level, 1.0 - level.previous())]),
        ])
    })
    .unwrap();
    let matrix = add(&mut e.library, "Matrix", |c| {
        let x = c.array_variable("x", "m", Shape::vector(2))?;
        let rate = |value: f64| Expr::quantity(value, "1/s");
        let a = Expr::array(vec![vec![rate(-1.0), rate(0.5)], vec![rate(0.0), rate(-2.0)]]);
        c.equation(x.der(), a * &x)?;
        c.nominal(&x, 0.001)
    })
    .unwrap();
    let contact = add(&mut e.library, "Contact", contact).unwrap();
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    for (name, id) in [
        ("rc", rc),
        ("rectifier", rectifier),
        ("pendulum", pendulum),
        ("counter", counter),
        ("matrix", matrix),
        ("contact", contact),
    ] {
        let model = e.library.flatten(id).unwrap();
        assert_eq!(model.balance(), 0, "{name}");
        round_trip(&model);
        let actual = model.dump();
        let path = folder.join(format!("{name}.txt"));
        // Set UPDATE_SNAPSHOTS=1 to rewrite the files after a wanted change.
        if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&path, &actual).unwrap();
        }
        assert_eq!(actual, std::fs::read_to_string(&path).unwrap(), "{name} changed");
    }
}

/// Parts of parts of parts multiply, so few lines can ask for any number.
#[test]
fn models_that_would_fill_the_memory_are_refused() {
    let mut e = electrical().unwrap();
    let one = e.library.size(e.resistor);
    let mut inner = e.resistor;
    let mut expected = one;
    for level in 0..30 {
        inner = add(&mut e.library, &format!("Level{level}"), |c| {
            (0..100).try_for_each(|k| c.child(&format!("part{k}"), inner).map(drop))
        })
        .unwrap();
        // What the level itself contains besides its parts.
        let own = e.library.component(inner).graph.len() + 1;
        expected = expected.saturating_mul(100).saturating_add(own);
        assert_eq!(e.library.size(inner), expected);
    }
    assert_eq!(expected, usize::MAX);
    let errors = e.library.flatten(inner).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code.as_deref(), Some("too-large"));
}
