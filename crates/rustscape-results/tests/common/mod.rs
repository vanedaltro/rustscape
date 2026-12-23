//! Components and helpers shared by the tests.
#![allow(dead_code, clippy::unwrap_used, clippy::many_single_char_names)]

use std::sync::Arc;

use rustscape_compile::{Options, compile};
use rustscape_ir::{
    BinaryOp, ChartBuilder, ComponentBuilder, ComponentId, Diagnostic, DomainBuilder, DomainId,
    Expr, Library, Priority, Shape,
};
use rustscape_solve::{Settings, Simulator};

pub type Outcome<T = ()> = Result<T, Diagnostic>;

pub fn q(value: f64, unit: &str) -> Expr {
    Expr::quantity(value, unit)
}

/// A library that grows.
pub struct Kit {
    pub library: Library,
    pub electrical: DomainId,
    pub rotational: DomainId,
    pub translational: DomainId,
}

/// Names a domain with one across and one through variable.
pub fn domain(
    library: &mut Library,
    name: &str,
    across: [&str; 2],
    through: [&str; 2],
) -> DomainId {
    let mut domain = DomainBuilder::new(library, name);
    domain.across(across[0], across[1], Shape::SCALAR).unwrap();
    domain.through(through[0], through[1], Shape::SCALAR).unwrap();
    let domain = domain.finish().unwrap();
    library.add_domain(domain)
}

impl Kit {
    pub fn new() -> Self {
        let mut library = Library::new();
        let electrical = domain(&mut library, "electrical", ["v", "V"], ["i", "A"]);
        let rotational = domain(&mut library, "rotational", ["w", "rad/s"], ["t", "N*m"]);
        let translational = domain(&mut library, "translational", ["v", "m/s"], ["f", "N"]);
        Self { library, electrical, rotational, translational }
    }

    pub fn add(
        &mut self,
        name: &str,
        define: impl FnOnce(&mut ComponentBuilder) -> Outcome,
    ) -> ComponentId {
        let mut builder = ComponentBuilder::new(&self.library, name);
        define(&mut builder).unwrap();
        let component = builder.finish().unwrap();
        self.library.add(component)
    }

    /// A component between two nodes. `define` gets the difference of the
    /// across variable and the flow from `p` to `n`.
    pub fn dipole(
        &mut self,
        domain: DomainId,
        define: impl FnOnce(&mut ComponentBuilder, Expr, Expr) -> Outcome,
    ) -> ComponentId {
        let (across, through) = {
            let domain = self.library.domain(domain);
            (domain.across[0].name.clone(), domain.through[0].name.clone())
        };
        self.add("Dipole", |c| {
            let (p, n) = (c.node("p", domain)?, c.node("n", domain)?);
            let flow = c.branch("flow", &through, p, Some(n))?;
            let drop = c.across(p, &across)? - c.across(n, &across)?;
            define(c, drop, flow)
        })
    }

    pub fn resistor(&mut self, ohms: f64) -> ComponentId {
        self.dipole(self.electrical, |c, v, i| c.equation(v, q(ohms, "Ohm") * i))
    }

    pub fn capacitor(&mut self, farads: f64, volts: f64) -> ComponentId {
        self.dipole(self.electrical, |c, drop, i| {
            let v = c.variable("v", "V")?;
            c.initial(&v, q(volts, "V"), Priority::High)?;
            c.equation(&v, drop)?;
            c.equation(i, q(farads, "F") * v.der())
        })
    }

    pub fn inductor(&mut self, henries: f64) -> ComponentId {
        self.dipole(self.electrical, |c, v, i| {
            c.initial(&i, q(0.0, "A"), Priority::High)?;
            c.equation(v, q(henries, "H") * i.der())
        })
    }

    pub fn battery(&mut self, volts: f64) -> ComponentId {
        self.dipole(self.electrical, |c, v, _| c.equation(v, q(volts, "V")))
    }

    /// Fixes the across variable of a domain at zero.
    pub fn ground(&mut self, domain: DomainId) -> ComponentId {
        let (across, through, unit) = {
            let domain = self.library.domain(domain);
            let across = &domain.across[0];
            (across.name.clone(), domain.through[0].name.clone(), across.unit.to_string())
        };
        self.add("Ground", |c| {
            let p = c.node("p", domain)?;
            c.branch("flow", &through, p, None)?;
            c.equation(c.across(p, &across)?, q(0.0, &unit))
        })
    }

    /// Joins parts at common points. A connection such as `a.p b.n` lists the
    /// ports at one point.
    pub fn assemble(
        &mut self,
        name: &str,
        parts: &[(&str, ComponentId)],
        points: &[&str],
    ) -> ComponentId {
        self.add(name, |c| {
            let mut children = Vec::new();
            for (name, id) in parts {
                children.push((*name, c.child(name, *id)?));
            }
            for point in points {
                let joined = point.split(' ').map(|port| {
                    let (part, node) = port.split_once('.').unwrap();
                    let child = children.iter().find(|(name, _)| *name == part).unwrap().1;
                    c.port(child, node)
                });
                let joined: Vec<_> = joined.collect::<Result<_, _>>()?;
                for pair in joined.windows(2) {
                    c.connect(pair[0], pair[1])?;
                }
            }
            Ok(())
        })
    }

    pub fn simulator(&self, id: ComponentId, tolerance: f64) -> Simulator {
        let settings = Settings {
            relative_tolerance: tolerance,
            absolute_tolerance: tolerance,
            ..Settings::default()
        };
        self.simulator_with(id, settings)
    }

    pub fn simulator_with(&self, id: ComponentId, settings: Settings) -> Simulator {
        let model = self.library.flatten(id).unwrap();
        let compiled = compile(&model, &Options::default()).unwrap();
        Simulator::new(Arc::new(compiled), settings).unwrap()
    }
}

/// A battery of 5 V, a switch that opens at 1 ms, and two resistors of 1 and
/// 1.5 Ohm, which carry 2 A before.
pub fn switched(kit: &mut Kit) -> ComponentId {
    let switch = kit.dipole(kit.electrical, |c, v, i| {
        let mut chart = ChartBuilder::new();
        let closed = chart.mode("closed");
        let open = chart.mode("open");
        chart.equation(closed, v, q(0.0, "V"));
        chart.equation(open, i, q(0.0, "A"));
        let late = Expr::time().combine(BinaryOp::GreaterEqual, q(1.0, "ms"));
        chart.transition(closed, open, late);
        c.chart("state", &chart).map(|_| ())
    });
    let (battery, ground) = (kit.battery(5.0), kit.ground(kit.electrical));
    let (first, second) = (kit.resistor(1.0), kit.resistor(1.5));
    let electrical = kit.electrical;
    let load = kit.add("Load", |c| {
        let (p, n) = (c.node("p", electrical)?, c.node("n", electrical)?);
        let (a, b) = (c.child("a", first)?, c.child("b", second)?);
        c.connect(p, c.port(a, "p")?)?;
        c.connect(c.port(a, "n")?, c.port(b, "p")?)?;
        c.connect(c.port(b, "n")?, n)
    });
    kit.assemble(
        "Switched",
        &[("battery", battery), ("switch", switch), ("load", load), ("ground", ground)],
        &["battery.p switch.p", "switch.n load.p", "load.n battery.n ground.p"],
    )
}

pub fn text(errors: &[Diagnostic]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

#[track_caller]
pub fn close(actual: f64, expected: f64, tolerance: f64) {
    let error = (actual - expected).abs();
    assert!(error <= tolerance, "{actual} instead of {expected}, off by {error:e}");
}
