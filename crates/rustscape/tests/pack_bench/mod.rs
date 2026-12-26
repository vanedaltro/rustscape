//! Runs circuits with the parts of a package below `packs`, and audits their
//! energy. Shared by the test programs of several packages.
#![allow(dead_code)]

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use rustscape::Diagnostic;
use rustscape::compiler::{CompiledModel, Options, compile};
use rustscape::language::model::Project;
use rustscape::results::{EnergyMeter, EnergyReport};
use rustscape::solver::{Settings, Simulator};

/// Energy that may be missing, relative to what passed the ports.
const CLOSED: f64 = 1e-6;

pub type Energy = dyn Fn(&[f64]) -> f64 + Send + Sync;

/// What a part stores in joules, as a function of some variables. It has to be
/// declared for parts whose equations use signals, because a meter cannot tell how
/// these would behave with time reversed.
pub struct Store {
    pub part: String,
    pub variables: Vec<String>,
    pub energy: Arc<Energy>,
}

pub fn text(messages: &[Diagnostic]) -> String {
    messages.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// Compiles a component `bench` with the given sections. Packages that a package
/// needs follow its name after a space.
pub fn try_compile(pack: &str, sections: &str) -> Result<CompiledModel, String> {
    compile_with(pack, sections, &[], &[])
}

/// Like [`try_compile`], with values for members of parts, and with the names and
/// texts of other components.
fn compile_with(
    pack: &str,
    sections: &str,
    values: &[(&str, &str)],
    others: &[(&str, &str)],
) -> Result<CompiledModel, String> {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let file = format!(
        "import foundation.mechanical.rotational.*;\n\
         import foundation.mechanical.sources.*;\n\
         component bench\n{sections}\nend\n"
    );
    let project = pack
        .split_whitespace()
        .fold(Project::new(), |project, name| project.root(packs.join(name).join("models")))
        .source("bench.scape", file);
    let project = others
        .iter()
        .fold(project, |project, (name, text)| project.source(format!("{name}.scape"), *text));
    let model = project.model("bench", values).map_err(|errors| text(&errors))?;
    compile(&model, &Options::default()).map_err(|errors| text(&errors))
}

/// A circuit that is being simulated and audited.
pub struct Bench {
    pub run: Simulator,
    meter: EnergyMeter,
}

impl Bench {
    #[track_caller]
    pub fn new(pack: &str, sections: &str) -> Self {
        Self::with(pack, sections, tight(), &[])
    }

    #[track_caller]
    pub fn with(pack: &str, sections: &str, settings: Settings, stores: &[Store]) -> Self {
        Self::start(try_compile(pack, sections), settings, stores)
    }

    /// Sets members of parts, such as `shaft.piece(1).w`.
    #[track_caller]
    pub fn set(pack: &str, sections: &str, values: &[(&str, &str)]) -> Self {
        Self::start(compile_with(pack, sections, values, &[]), tight(), &[])
    }

    /// Uses other components, given by name and text.
    #[track_caller]
    pub fn beside(pack: &str, sections: &str, others: &[(&str, &str)], how: Settings) -> Self {
        Self::start(compile_with(pack, sections, &[], others), how, &[])
    }

    #[track_caller]
    fn start(model: Result<CompiledModel, String>, settings: Settings, stores: &[Store]) -> Self {
        let model = model.unwrap_or_else(|errors| panic!("{errors}"));
        let mut run =
            Simulator::new(Arc::new(model), settings).unwrap_or_else(|e| panic!("{}", text(&e)));
        let mut meter = EnergyMeter::new(run.model());
        for store in stores {
            let energy = Arc::clone(&store.energy);
            let variables: Vec<&str> = store.variables.iter().map(String::as_str).collect();
            meter.stores(&store.part, &variables, move |x| energy(x)).unwrap();
        }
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

    /// Compares a variable with a value that was found in another way.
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
        self.audit_beside(sources, 0.0)
    }

    /// Like [`Bench::audit`], for a run in which some part holds `held` joules,
    /// much more than it gives. The solver knows its state to some digits only,
    /// and the errors of all steps add up: a hundred-millionth of `held` may be
    /// missing in what the parts say themselves.
    #[track_caller]
    pub fn audit_beside(&mut self, sources: &[&str], held: f64) -> EnergyReport {
        let report = self.meter.report(&self.run).unwrap();
        for account in &report.accounts {
            let name = account.component.as_str();
            assert!(account.resolved, "`{name}` is not resolved:\n{report}");
            let allowed = CLOSED * account.exchanged + 1e-15;
            let created = account.gained > allowed && !sources.contains(&name);
            assert!(!created, "`{name}` created {} J:\n{report}", account.gained);
        }
        // What the parts say themselves agrees with their equations.
        let doubts = self.meter.doubts(&self.run);
        assert!(doubts.is_empty(), "{}", text(&doubts));
        for account in &report.accounts {
            let missing = account.mismatch.unwrap_or(0.0);
            let allowed = CLOSED * account.exchanged + 1e-8 * held + 1e-15;
            assert!(missing <= allowed, "`{}` hides {missing} J:\n{report}", account.component);
        }
        let total = report.total();
        assert!(total.absorbed.abs() <= CLOSED * total.exchanged + 1e-15, "{report}");
        assert!(report.accounts.len() > 1 && total.exchanged > 0.0, "nothing happened: {report}");
        report
    }
}

/// Checks what a part stored and dissipated, also if this left it as heat at a port.
#[track_caller]
pub fn account(report: &EnergyReport, name: &str, stored: f64, dissipated: f64) {
    let account = report.account(name).unwrap();
    let allowed = 1e-5 * account.exchanged + 1e-12;
    let close = |actual: f64, expected: f64| (actual - expected).abs() <= allowed;
    assert!(close(account.stored, stored), "`{name}` should store {stored} J:\n{report}");
    assert!(
        close(account.dissipated + account.heat - account.supplied, dissipated),
        "`{name}` should dissipate {dissipated} J:\n{report}"
    );
}

/// Every part, with some nodes connected to the reference, refuses parameters outside its range with a message, instead of
/// computing something or panicking.
#[track_caller]
pub fn refuses(pack: &str, part: &str, nodes: &str, message: &str) {
    let mut sections = format!("components\npart = {part};\nend\nconnections\n");
    for node in nodes.split_whitespace() {
        let _ = writeln!(sections, "connect(part.{node}, *);");
    }
    sections += "end";
    let outcome = try_compile(pack, &sections).and_then(|model| {
        Simulator::new(Arc::new(model), Settings::default()).map(|_| ()).map_err(|e| text(&e))
    });
    match outcome {
        Ok(()) => panic!("`{part}` was accepted"),
        Err(errors) => assert!(errors.contains(message), "`{part}`: {errors}"),
    }
}

pub fn tight() -> Settings {
    Settings { relative_tolerance: 1e-9, absolute_tolerance: 1e-11, ..Settings::default() }
}

/// The message of a circuit that compiles but does not start.
#[track_caller]
pub fn fails_to_start(pack: &str, sections: &str) -> String {
    let model = try_compile(pack, sections).unwrap_or_else(|errors| panic!("{errors}"));
    match Simulator::new(Arc::new(model), Settings::default()).and_then(|mut run| run.advance(1e-3))
    {
        Ok(_) => panic!("it started"),
        Err(errors) => text(&errors),
    }
}
