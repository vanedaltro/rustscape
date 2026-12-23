//! Runs test circuits and audits their energy.

use std::sync::Arc;

use rustscape::Diagnostic;
use rustscape::compiler::{CompiledModel, InputDerivative, Options, compile};
use rustscape::language::model::Project;
use rustscape::results::{EnergyMeter, EnergyReport};
use rustscape::solver::{Settings, Simulator};

/// Energy that may be missing, relative to what passed the ports.
const CLOSED: f64 = 1e-6;

pub fn text(messages: &[Diagnostic]) -> String {
    messages.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// Compiles a component `bench` with the given imports and sections.
pub fn try_compile(imports: &[&str], sections: &str) -> Result<CompiledModel, String> {
    compile_with(imports, sections, &Options::default())
}

fn compile_with(
    imports: &[&str],
    sections: &str,
    options: &Options,
) -> Result<CompiledModel, String> {
    let imports: Vec<String> = imports.iter().map(|name| format!("import {name};\n")).collect();
    let imports = imports.concat();
    let file = format!("{imports}component bench\n{sections}\nend\n");
    let project = Project::new().source("bench.scape", file);
    let model = project.model("bench", &[]).map_err(|errors| text(&errors))?;
    compile(&model, options).map_err(|errors| text(&errors))
}

/// A test circuit that is being simulated and audited.
pub struct Bench {
    pub run: Simulator,
    meter: EnergyMeter,
}

impl Bench {
    #[track_caller]
    pub fn new(imports: &[&str], sections: &str) -> Self {
        Self::with_settings(imports, sections, tight())
    }

    /// A circuit in which the rate of an input matters.
    #[track_caller]
    pub fn following(imports: &[&str], input: &str, rate: InputDerivative, sections: &str) -> Self {
        let options =
            Options { input_derivatives: [(input.to_owned(), rate)].into(), ..Options::default() };
        Self::start(compile_with(imports, sections, &options), tight())
    }

    #[track_caller]
    pub fn with_settings(imports: &[&str], sections: &str, settings: Settings) -> Self {
        Self::start(try_compile(imports, sections), settings)
    }

    #[track_caller]
    fn start(model: Result<CompiledModel, String>, settings: Settings) -> Self {
        let model = model.unwrap_or_else(|errors| panic!("{errors}"));
        let mut run =
            Simulator::new(Arc::new(model), settings).unwrap_or_else(|e| panic!("{}", text(&e)));
        let meter = EnergyMeter::new(run.model());
        meter.attach(&mut run).unwrap();
        Self { run, meter }
    }

    /// Advances to a time.
    #[track_caller]
    pub fn to(&mut self, time: f64) -> &mut Self {
        self.run.advance(time).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        self
    }

    #[track_caller]
    pub fn value(&self, name: &str) -> f64 {
        self.run.value(name).unwrap_or_else(|| panic!("no variable `{name}`"))
    }

    /// Compares a variable with its closed form.
    #[track_caller]
    pub fn is(&mut self, name: &str, expected: f64, tolerance: f64) -> &mut Self {
        let actual = self.value(name);
        let error = (actual - expected).abs();
        assert!(error <= tolerance, "`{name}` is {actual} instead of {expected}");
        self
    }

    /// Checks that the energy of every part is accounted for: what it stores is
    /// known, only `sources` bring in energy, and nothing is missing in total.
    #[track_caller]
    pub fn audit(&mut self, sources: &[&str]) -> EnergyReport {
        let warnings = text(self.run.warnings());
        assert!(warnings.is_empty(), "{warnings}");
        let report = self.meter.report(&self.run).unwrap();
        for account in &report.accounts {
            let name = account.component.as_str();
            assert!(account.resolved, "`{name}` is not resolved:\n{report}");
            let allowed = CLOSED * account.exchanged + 1e-15;
            let created = account.gained > allowed && !sources.contains(&name);
            assert!(!created, "`{name}` created {} J:\n{report}", account.gained);
        }
        let total = report.total();
        assert!(total.absorbed.abs() <= CLOSED * total.exchanged + 1e-15, "{report}");
        assert!(report.accounts.len() > 1 && total.exchanged > 0.0, "nothing happened: {report}");
        report
    }
}

/// Checks what a part stored and dissipated.
#[track_caller]
pub fn account(report: &EnergyReport, name: &str, stored: f64, dissipated: f64) {
    let account = report.account(name).unwrap();
    let allowed = 1e-5 * account.exchanged + 1e-12;
    let close = |actual: f64, expected: f64| (actual - expected).abs() <= allowed;
    assert!(close(account.stored, stored), "`{name}` should store {stored} J:\n{report}");
    assert!(
        close(account.dissipated - account.supplied, dissipated),
        "`{name}` should dissipate {dissipated} J:\n{report}"
    );
}

/// Checks what a source supplied.
#[track_caller]
pub fn supplied(report: &EnergyReport, name: &str, energy: f64) {
    account(report, name, 0.0, -energy);
}

pub fn tight() -> Settings {
    Settings { relative_tolerance: 1e-9, absolute_tolerance: 1e-11, ..Settings::default() }
}
