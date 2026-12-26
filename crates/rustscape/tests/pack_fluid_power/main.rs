//! The package `packs/fluid_power` against closed forms and separate
//! calculations: hydraulics, pneumatics, functions for data sheets, a lifting
//! circuit and a clamping cycle.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../pack_bench/mod.rs"]
mod bench;
mod faults;
#[path = "../pack_bench/faults.rs"]
mod faulty;

mod clamping;
mod control;
mod cylinders;
mod data_sheets;
mod energy;
mod lifting;
mod limits;
mod machines;
mod oil;
mod pneumatics;
mod ratings;
mod storage;
mod thermal;
mod valves;

use std::fmt::Write as _;
use std::sync::Arc;

use rustscape::results::{FluidMeter, FluidReport};
use rustscape::solver::{Settings, Simulator};

use bench::{Bench, text, tight, try_compile};

const PACK: &str = "fluid_power";
const ATM: f64 = 101_325.0;
const BAR: f64 = 1e5;
const G: f64 = 9.81;

/// Writes the short names of namespaces out.
fn full(sections: &str) -> String {
    sections
        .replace("I.", "foundation.isothermal_liquid.elements.")
        .replace("IS.", "foundation.isothermal_liquid.sources.")
        .replace("TL.", "foundation.thermal_liquid.elements.")
        .replace("TS.", "foundation.thermal_liquid.sources.")
        .replace("GE.", "foundation.gas.elements.")
        .replace("GS.", "foundation.gas.sources.")
        .replace("MT.", "foundation.mechanical.translational.")
        .replace("MS.", "foundation.mechanical.sources.")
        .replace("SS.", "foundation.signal.sources.")
        .replace("F.", "fluid_power.")
}

#[track_caller]
fn bench(sections: &str) -> Bench {
    Bench::new(PACK, &full(sections))
}

/// Tolerances for long runs
fn loose() -> Settings {
    Settings { relative_tolerance: 1e-7, absolute_tolerance: 1e-9, ..Settings::default() }
}

/// A bench with tolerances for long runs.
#[track_caller]
fn quick(sections: &str) -> Bench {
    Bench::with(PACK, &full(sections), loose(), &[])
}

/// Compares with a tolerance relative to what is expected.
#[track_caller]
fn near(actual: f64, expected: f64, share: f64) {
    let error = (actual - expected).abs();
    assert!(error <= share * expected.abs(), "{actual} instead of {expected}");
}

/// The place at which a function that changes its sign once is zero.
fn root(mut low: f64, mut high: f64, f: impl Fn(f64) -> f64) -> f64 {
    let sign = f(low).signum();
    assert!(sign * f(high) < 0.0, "no root between {low} and {high}");
    for _ in 0..200 {
        let middle = f64::midpoint(low, high);
        if sign * f(middle) > 0.0 { low = middle } else { high = middle }
    }
    f64::midpoint(low, high)
}

/// One step of the method of Runge and Kutta of fourth order.
fn step<const N: usize>(x: &mut [f64; N], h: f64, rates: impl Fn(&[f64; N]) -> [f64; N]) {
    let at = |k: &[f64; N], h: f64| -> [f64; N] { std::array::from_fn(|i| x[i] + h * k[i]) };
    let a = rates(x);
    let b = rates(&at(&a, h / 2.0));
    let c = rates(&at(&b, h / 2.0));
    let d = rates(&at(&c, h));
    for i in 0..N {
        x[i] += h / 6.0 * (a[i] + 2.0 * b[i] + 2.0 * c[i] + d[i]);
    }
}

/// A part with pressures at its ports and numbers at its inputs, at rest. Ports are
/// `A=12.5` in bar above the air, and inputs `s:0.5`.
#[track_caller]
fn held(domain: &str, part: &str, ports: &str) -> Bench {
    let (first, element) = match domain {
        "liquid" => ("oil = F.liquids.oil;", "I.reservoir"),
        "thermal" => ("oil = F.thermal.oil;", "TL.reservoir"),
        _ => ("oil = GE.cap;", "GE.reservoir"),
    };
    let mut pieces = format!("components\n{first}\nx = F.{part};\n");
    let mut joins = String::from("connections\n");
    for port in ports.split_whitespace() {
        if let Some((name, bar)) = port.split_once('=') {
            let pascal = ATM + bar.parse::<f64>().unwrap() * BAR;
            let _ = writeln!(pieces, "at_{name} = {element}(p0 = {{{pascal}, 'Pa'}});");
            let _ = writeln!(joins, "connect(at_{name}.A, x.{name});");
            if joins.matches("oil.A").count() < 1 {
                let _ = writeln!(joins, "connect(oil.A, x.{name});");
            }
        } else if let Some((name, number)) = port.split_once(':') {
            let _ = writeln!(pieces, "to_{name} = SS.constant(c = {number});");
            let _ = writeln!(joins, "connect(to_{name}.y, x.{name});");
        }
    }
    bench(&format!("{pieces}end\n{joins}end"))
}

/// A circuit whose accounts of mass, and of energy where the fluid carries it, are kept.
struct Flows {
    run: Simulator,
    meter: FluidMeter,
}

impl Flows {
    /// `stores` names volumes whose variables `mass` and, where they exist, `energy` say
    /// what they contain.
    #[track_caller]
    fn new(sections: &str, stores: &[&str]) -> Self {
        Self::with(sections, stores, tight())
    }

    #[track_caller]
    fn with(sections: &str, stores: &[&str], settings: Settings) -> Self {
        let model = try_compile(PACK, &full(sections)).unwrap_or_else(|errors| panic!("{errors}"));
        let run =
            Simulator::new(Arc::new(model), settings).unwrap_or_else(|e| panic!("{}", text(&e)));
        let mut meter = FluidMeter::new(run.model());
        for store in stores {
            let mass = format!("{store}.mass");
            meter.stores(store, "mdot", &[&mass], |v| v[0]).unwrap();
            let energy = format!("{store}.energy");
            if run.value(&energy).is_some() {
                meter.stores(store, "energy", &[&energy], |v| v[0]).unwrap();
            }
        }
        Self { run, meter }
    }

    #[track_caller]
    fn to(&mut self, time: f64) -> &mut Self {
        if self.run.time() == 0.0 {
            self.meter.attach(&mut self.run).unwrap();
        }
        self.run.advance(time).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        self
    }

    #[track_caller]
    fn value(&self, name: &str) -> f64 {
        self.run.value(name).unwrap_or_else(|| panic!("no variable `{name}`"))
    }

    /// Checks that only `sources` give or take anything.
    #[track_caller]
    fn closes(&self, sources: &[&str], share: f64) -> FluidReport {
        let report = self.meter.report(&self.run).unwrap();
        let open = report.open(sources, share);
        assert!(open.is_empty(), "{open:?}\n{report}");
        assert!(report.accounts.iter().any(|account| account.exchanged > 0.0), "{report}");
        report
    }
}
