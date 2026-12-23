//! Small libraries shared by the tests.
#![allow(dead_code, clippy::unwrap_used, clippy::many_single_char_names)]

use std::collections::HashMap;

use rustscape_ir::{
    ComponentBuilder, ComponentId, Diagnostic, DomainBuilder, DomainId, Environment, Graph, HostId,
    Library, Model, Op, Priority, Shape,
};

pub type Outcome<T = ()> = Result<T, Diagnostic>;

pub struct Electrical {
    pub library: Library,
    pub domain: DomainId,
    pub resistor: ComponentId,
    pub capacitor: ComponentId,
    pub source: ComponentId,
    pub ground: ComponentId,
}

pub fn electrical_domain(library: &mut Library) -> Outcome<DomainId> {
    let mut domain = DomainBuilder::new(library, "electrical");
    domain.across("v", "V", Shape::SCALAR)?;
    domain.through("i", "A", Shape::SCALAR)?;
    domain.require_reference("connect an electrical reference to this circuit");
    let domain = domain.finish()?;
    Ok(library.add_domain(domain))
}

pub fn electrical() -> Outcome<Electrical> {
    let mut library = Library::new();
    let domain = electrical_domain(&mut library)?;

    let mut c = ComponentBuilder::new(&library, "Resistor");
    let r = c.parameter("R", 1.0, "kOhm")?;
    let (p, n) = (c.node("p", domain)?, c.node("n", domain)?);
    let i = c.branch("i", "i", p, Some(n))?;
    c.equation(c.across(p, "v")? - c.across(n, "v")?, r * i)?;
    let component = c.finish()?;
    let resistor = library.add(component);

    let mut c = ComponentBuilder::new(&library, "Capacitor");
    let capacitance = c.parameter("C", 1.0, "uF")?;
    let (p, n) = (c.node("p", domain)?, c.node("n", domain)?);
    let i = c.branch("i", "i", p, Some(n))?;
    let v = c.variable("v", "V")?;
    c.initial(&v, rustscape_ir::Expr::quantity(0.0, "V"), Priority::High)?;
    c.equation(&v, c.across(p, "v")? - c.across(n, "v")?)?;
    c.equation(i, capacitance * v.der())?;
    let component = c.finish()?;
    let capacitor = library.add(component);

    let mut c = ComponentBuilder::new(&library, "VoltageSource");
    let voltage = c.parameter("V", 5.0, "V")?;
    let (p, n) = (c.node("p", domain)?, c.node("n", domain)?);
    c.branch("i", "i", p, Some(n))?;
    c.equation(c.across(p, "v")? - c.across(n, "v")?, voltage)?;
    let component = c.finish()?;
    let source = library.add(component);

    let mut c = ComponentBuilder::new(&library, "Ground");
    let p = c.node("p", domain)?;
    c.branch("i", "i", p, None)?;
    c.equation(c.across(p, "v")?, rustscape_ir::Expr::quantity(0.0, "V"))?;
    let component = c.finish()?;
    let ground = library.add(component);

    Ok(Electrical { library, domain, resistor, capacitor, source, ground })
}

/// Values by hierarchical name; `der` holds derivatives and `pre` values
/// before the event. Parameters are computed from their expressions.
pub struct Values<'a> {
    pub model: &'a Model,
    pub now: HashMap<&'a str, f64>,
    pub der: HashMap<&'a str, f64>,
    pub time: f64,
}

impl<'a> Values<'a> {
    pub fn new(model: &'a Model, now: &[(&'a str, f64)], der: &[(&'a str, f64)]) -> Self {
        Self {
            model,
            now: now.iter().copied().collect(),
            der: der.iter().copied().collect(),
            time: 0.0,
        }
    }
}

impl Environment<f64> for Values<'_> {
    fn atom(&self, graph: &Graph, atom: &Op, _element: u32) -> f64 {
        let name = |op: &Op| match op {
            Op::Variable(id) => self.model.variables[id.index()].name.as_str(),
            other => panic!("unexpected {other:?}"),
        };
        let find = |map: &HashMap<&str, f64>, name: &str| {
            *map.get(name).unwrap_or_else(|| panic!("no value for {name}"))
        };
        match atom {
            Op::Time => self.time,
            Op::Parameter(id) => {
                graph.evaluate(self.model.parameters[id.index()].value.unwrap(), self)
            }
            Op::Derivative(of) => find(&self.der, name(graph.op(*of))),
            Op::Previous(of) => find(&self.now, name(graph.op(*of))),
            op => find(&self.now, name(op)),
        }
    }

    fn call(&self, _host: HostId, arguments: &[f64]) -> f64 {
        arguments.iter().map(|x| x * x * x).sum()
    }
}
