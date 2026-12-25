//! Test circuits from text with the parts of the package.

use std::path::Path;

use rustscape::Model;
use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::results::{Audit, EnergyMeter, EnergyReport};
use rustscape::solver::{Settings, Simulator};

const IMPORTS: &str = "
import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.thermal.sources.constant_temperature;
import foundation.mechanical.sources.*;
import electrical.semiconductors.*;
import electrical.thermal.*;
import electrical.converters.*;
import electrical.signals.*;
import electrical.machines.*;
import electrical.networks.*;
";

/// A complete circuit. Its text has the sections of a component; the parts of
/// the package and of the electrical library go by their short names.
pub struct Bench {
    pub model: Model,
}

/// Joins messages for comparisons.
pub fn text(errors: &[rustscape::Diagnostic]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// Narrow tolerances.
pub fn narrow() -> Settings {
    Settings { relative_tolerance: 1e-8, absolute_tolerance: 1e-10, ..Settings::default() }
}

impl Bench {
    #[track_caller]
    pub fn new(sections: &str) -> Self {
        Self::attempt(sections).unwrap_or_else(|errors| panic!("{errors}"))
    }

    pub fn attempt(sections: &str) -> Result<Self, String> {
        let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/electrical/models");
        let main = format!("{IMPORTS}component bench\n{sections}\nend\n");
        let project = Project::new().root(models).source("bench.scape", main);
        let model = project.model("bench", &[]).map_err(|errors| text(&errors))?;
        Ok(Self { model })
    }

    /// Prepares a run.
    #[track_caller]
    pub fn start(&self, settings: Settings) -> Run {
        self.prepare(settings, false)
    }

    /// Prepares a run that keeps accounts of energy, which takes longer.
    #[track_caller]
    pub fn start_metered(&self, settings: Settings) -> Run {
        self.prepare(settings, true)
    }

    #[track_caller]
    fn prepare(&self, settings: Settings, metered: bool) -> Run {
        let compiled = compile(&self.model, &Options::default());
        let compiled = compiled.unwrap_or_else(|errors| panic!("{}", text(&errors)));
        let mut simulator = Simulator::new(compiled.into(), settings)
            .unwrap_or_else(|errors| panic!("{}", text(&errors)));
        let warnings = text(simulator.warnings());
        assert!(warnings.is_empty(), "{warnings}");
        let meter = metered.then(|| EnergyMeter::new(simulator.model()));
        if let Some(meter) = &meter {
            meter.attach(&mut simulator).unwrap();
        }
        Run { simulator, meter }
    }

    /// An audit with narrow tolerances, to be completed with what is expected.
    pub fn audit(&self) -> Audit<'_> {
        Audit::of_model(&self.model).settings(narrow()).tolerance(1e-6)
    }
}

/// A circuit that is being simulated.
pub struct Run {
    pub simulator: Simulator,
    meter: Option<EnergyMeter>,
}

impl Run {
    /// Advances to a time.
    #[track_caller]
    pub fn to(&mut self, time: f64) -> &mut Self {
        self.simulator.advance(time).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        self
    }

    #[track_caller]
    pub fn value(&self, name: &str) -> f64 {
        self.simulator.value(name).unwrap_or_else(|| panic!("there is no `{name}`"))
    }

    /// The three elements of a variable.
    #[track_caller]
    pub fn three(&self, name: &str) -> [f64; 3] {
        [1, 2, 3].map(|k| self.value(&format!("{name}({k})")))
    }

    /// The accounts so far. Nothing may be missing in total, and the start must
    /// be the one that was asked for.
    #[track_caller]
    pub fn energy(&self) -> EnergyReport {
        let warnings = text(self.simulator.warnings());
        assert!(warnings.is_empty(), "{warnings}");
        let report = self.meter.as_ref().expect("a metered run").report(&self.simulator).unwrap();
        let total = report.total();
        assert!(total.resolved && total.exchanged > 0.0, "{report}");
        assert!(report.imbalance().abs() <= 1e-6 * total.exchanged, "{report}");
        report
    }
}

/// Runs an audit and demands that every account is resolved and that all
/// energy that was supplied is stored or dissipated.
#[track_caller]
pub fn balanced(audit: &Audit, until: f64) -> EnergyReport {
    let report = audit.run(until).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let total = report.total();
    assert!(total.resolved, "{report}");
    assert!(total.exchanged > 0.0, "nothing happened in the circuit");
    assert!(report.imbalance().abs() <= 1e-6 * total.exchanged, "{report}");
    report
}

/// Demands that what the part `name` says itself about its energy closes its
/// account, and that it is what `declare` adds to the audit.
#[track_caller]
pub fn stated<'l>(
    audit: impl Fn() -> Audit<'l>,
    name: &str,
    declare: impl FnOnce(Audit<'l>) -> Audit<'l>,
    until: f64,
) {
    let own = balanced(&audit(), until);
    let wanted = balanced(&declare(audit()), until);
    let [own, wanted] = [&own, &wanted].map(|report| report.account(name).unwrap());
    let allowed = 1e-6 * wanted.exchanged;
    assert!(own.mismatch.is_some(), "`{name}` says nothing");
    for (own, wanted) in [(own.stored, wanted.stored), (own.dissipated, wanted.dissipated)] {
        assert!((own - wanted).abs() <= allowed, "{own} J instead of {wanted} J");
    }
}

/// Compares with a tolerance relative to the wanted value.
#[track_caller]
pub fn close(value: f64, wanted: f64, share: f64) {
    assert!((value - wanted).abs() <= share * wanted.abs(), "{value} instead of {wanted}");
}

/// Straight lines through points, and beyond them.
pub fn along(points: &[(f64, f64)], x: f64) -> f64 {
    let last = points.len() - 2;
    let k = points[1..=last].iter().position(|point| x < point.0).unwrap_or(last);
    let ((x0, y0), (x1, y1)) = (points[k], points[k + 1]);
    y0 + (y1 - y0) * (x - x0) / (x1 - x0)
}
