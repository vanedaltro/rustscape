//! The equations of all modes as one system.
#![allow(clippy::unwrap_used)]

use rustscape_compile::{Options, Point, Whole, compile};
use rustscape_ir::{BinaryOp, ComponentBuilder, Diagnostic, Expr, Library, Op, Priority};

fn whole(define: impl FnOnce(&mut ComponentBuilder) -> Result<(), Diagnostic>) -> Whole {
    let mut library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Test");
    define(&mut c).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = library.flatten(id).unwrap();
    compile(&model, &Options::default()).unwrap().whole().unwrap()
}

fn names(whole: &Whole) -> Vec<String> {
    whole.unknowns().iter().map(|id| whole.name(*id)).collect()
}

#[test]
fn conditions_stay_inside() {
    let whole = whole(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.initial(&x, 1.0, Priority::High)?;
        c.equation(x.der() * Expr::quantity(1.0, "s^2"), &y * Expr::time())?;
        let large = Expr::from(&x).combine(BinaryOp::Greater, 2.0);
        c.equation(&y * &y, large.select(1.0, 4.0))
    });
    assert_eq!(names(&whole), ["x", "y"]);
    let equations = whole.equations();
    let graph = whole.graph();
    let selects = |id| matches!(graph.op(id), Op::Select(..));
    assert!(graph.reachable(&equations).into_iter().any(selects));
    assert_eq!(equations.len(), 2);
    assert!(whole.source(1).is_some() && whole.source(2).is_none());
    assert_eq!(whole.notes(), []);

    // Both equations hold for y = 1 while x is large, and for y = 2 otherwise.
    let error = |x: f64, y: f64| {
        let values: Vec<f64> = (0..whole.symbol_count())
            // At one second, the derivative of `x` equals `y`.
            .map(|k| if whole.name(whole.symbol_at(k)) == "x" { x } else { y })
            .collect();
        let point = Point { time: 1.0, symbols: &values, parameters: &[], host: None };
        equations.iter().map(|id| graph.evaluate(*id, &point).abs()).sum::<f64>()
    };
    assert!(error(3.0, 1.0) < 1e-15 && error(1.0, 2.0) < 1e-15);
    assert!(error(3.0, 2.0) > 1.0 && error(1.0, 1.0) > 1.0);
}

/// `v` equals a function of time. Its derivative must not be replaced by that of
/// the function, because constant steps would miss the jumps of the function.
#[test]
fn differentiated_unknowns_are_not_replaced_by_functions_of_time() {
    let build = |used: bool| {
        whole(|c| {
            let (v, w, i) = (c.variable("v", "V")?, c.variable("w", "V")?, c.variable("i", "A")?);
            let late = Expr::time().combine(BinaryOp::Greater, Expr::quantity(1.0, "s"));
            let volts = |value| Expr::quantity(value, "V");
            c.equation(&w, late.select(volts(1.0), volts(0.0)))?;
            c.equation(&v, 2.0 * &w)?;
            let size = Expr::quantity(1.0, "F");
            let ohms = Expr::quantity(1.0, "Ohm");
            c.equation(i, if used { size * v.der() } else { Expr::from(&v) / ohms })
        })
    };
    // Everything can be computed directly unless the derivative is needed.
    assert_eq!(names(&build(false)), Vec::<String>::new());
    let whole = build(true);
    assert_eq!(names(&whole).len(), 1);
    let rate = whole.derivative(whole.unknowns()[0]);
    assert!(rate.is_some_and(|rate| whole.symbol(rate).order == 1));
    let removed: Vec<String> = whole.eliminated().iter().map(|(id, _)| whole.name(*id)).collect();
    assert!(removed.contains(&"i".to_owned()), "{removed:?}");
}
