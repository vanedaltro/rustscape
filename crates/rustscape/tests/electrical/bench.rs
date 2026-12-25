//! Test circuits from text: values at the end of a run, and energy audits.

use rustscape::Model;
use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::results::{Audit, EnergyMeter, EnergyReport};
use rustscape::solver::{Settings, Simulator};

const IMPORTS: &str = "
import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.electrical.sensors.*;
import foundation.mechanical.rotational.rotational;
import foundation.mechanical.translational.translational;
";

/// Parts that only tests need: signals, and simple mechanical parts, so that
/// these tests depend on no other part of the library.
const HELPERS: [(&str, &str); 5] = [
    (
        "inertia",
        "component inertia
           parameters
             J = {0.01, 'kg*m^2'};
           end
           nodes
             I = foundation.mechanical.rotational.rotational;
           end
           variables
             w = {value = {0, 'rad/s'}, priority = priority.high};
             t = {0, 'N*m'};
           end
           branches
             t : I.t -> *;
           end
           equations
             w == I.w;
             t == J*der(w);
           end
         end",
    ),
    (
        "mass",
        "component mass
           parameters
             m = {0.1, 'kg'};
           end
           nodes
             M = foundation.mechanical.translational.translational;
           end
           variables
             v = {value = {0, 'm/s'}, priority = priority.high};
             f = {0, 'N'};
           end
           branches
             f : M.f -> *;
           end
           equations
             v == M.v;
             f == m*der(v);
           end
         end",
    ),
    (
        "spring",
        "component spring < foundation.mechanical.translational.branch
           parameters
             k = {1000, 'N/m'};
           end
           variables
             s = {value = {0, 'm'}, priority = priority.high};
           end
           equations
             der(s) == v;
             f == k*s;
           end
         end",
    ),
    (
        "damper",
        "component damper < foundation.mechanical.translational.branch
           parameters
             b = {1, 'N*s/m'};
           end
           equations
             f == b*v;
           end
         end",
    ),
    (
        "shaft_damper",
        "component shaft_damper < foundation.mechanical.rotational.branch
           parameters
             b = {0.001, 'N*m*s/rad'};
           end
           equations
             t == b*w;
           end
         end",
    ),
];

/// A signal `wave_V` for each unit of this list, such as `V`.
const WAVES: [&str; 8] = ["V", "A", "Ohm", "mF", "mH", "mm", "mWb", "one"];

fn wave(name: &str) -> String {
    let unit = if name == "one" { "1" } else { name };
    format!(
        "component wave_{name}
           parameters
             mean = 0; amp = 1; w = {{1, 'rad/s'}};
           end
           outputs
             y = {{0, '{unit}'}};
           end
           equations
             y == (mean + amp*sin(w*time))*{{1, '{unit}'}};
           end
         end"
    )
}

/// A complete circuit. Its text has the sections of a component; the parts of
/// the electrical library go by their short names.
pub struct Bench {
    pub model: Model,
}

/// Results of a run up to some moment.
pub struct Run {
    pub simulator: Simulator,
}

/// Joins messages for comparisons.
pub fn text(errors: &[rustscape::Diagnostic]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

pub fn settings() -> Settings {
    Settings { relative_tolerance: 1e-9, absolute_tolerance: 1e-11, ..Settings::default() }
}

impl Bench {
    /// Builds a circuit from the sections of its component.
    pub fn new(sections: &str) -> Self {
        Self::with(sections, &[]).unwrap_or_else(|errors| panic!("{}", text(&errors)))
    }

    /// Builds a circuit that uses further components.
    pub fn with(sections: &str, more: &[(&str, &str)]) -> Result<Self, Vec<rustscape::Diagnostic>> {
        let main = format!("{IMPORTS}component bench\n{sections}\nend\n");
        let mut project = Project::new().source("bench.scape", main);
        for name in WAVES {
            project = project.source(format!("wave_{name}.scape"), wave(name));
        }
        for (name, body) in HELPERS.iter().chain(more) {
            project = project.source(format!("{name}.scape"), *body);
        }
        project.model("bench", &[]).map(|model| Self { model })
    }

    /// Runs with narrow tolerances.
    pub fn run(&self, until: f64) -> Run {
        let compiled = compile(&self.model, &Options::default());
        let compiled = compiled.unwrap_or_else(|errors| panic!("{}", text(&errors)));
        let mut simulator = Simulator::new(compiled.into(), settings()).unwrap();
        simulator.advance(until).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        Run { simulator }
    }

    /// Values at one moment.
    pub fn at<const N: usize>(&self, time: f64, names: [&str; N]) -> [f64; N] {
        let run = self.run(time);
        names.map(|name| run.value(name))
    }

    /// An audit with narrow tolerances, to be completed with what is expected.
    pub fn audit(&self) -> Audit<'_> {
        Audit::of_model(&self.model).settings(settings()).tolerance(1e-6)
    }

    /// Checks all parts of a magnetic circuit. What they receive through other
    /// ports than their magnetic ones must be found in the field, whose energy
    /// is a function of some variables, and must be what they say that they
    /// store.
    pub fn check_field(
        &self,
        until: f64,
        parts: &[&str],
        variables: &[&str],
        energy: impl Fn(&[f64]) -> f64,
    ) -> EnergyReport {
        let compiled = compile(&self.model, &Options::default()).unwrap();
        let mut run = Simulator::new(compiled.into(), settings()).unwrap();
        let meter = EnergyMeter::new(run.model());
        meter.attach(&mut run).unwrap();
        let field = |run: &Simulator| {
            let values: Vec<f64> =
                variables.iter().map(|name| run.value(name).expect("a known variable")).collect();
            energy(&values)
        };
        run.advance(until * 1e-9).unwrap();
        let before = field(&run);
        run.advance(until).unwrap();
        let (stored, report) = (field(&run) - before, meter.report(&run).unwrap());
        let accounts = parts.iter().map(|part| report.account(part).unwrap());
        let (absorbed, exchanged, said) = accounts.fold((0.0, 0.0, 0.0), |(a, e, s), part| {
            (a + part.absorbed, e + part.exchanged, s + part.stored)
        });
        let error = (absorbed - stored).abs();
        assert!(error < 1e-6 * exchanged, "{absorbed} J became {stored} J of field\n{report}");
        assert!((said - stored).abs() < 1e-6 * exchanged, "{said} J, not {stored} J\n{report}");
        assert!(report.left_out.is_empty(), "{report}");
        assert!(meter.doubts(&run).is_empty(), "{}", text(&meter.doubts(&run)));
        assert!(exchanged > 0.0 && report.imbalance().abs() < 1e-6 * exchanged, "{report}");
        report
    }
}

impl Run {
    pub fn value(&self, name: &str) -> f64 {
        self.simulator.value(name).unwrap_or_else(|| panic!("there is no `{name}`"))
    }
}

/// Runs an audit and demands that every account is resolved and that all
/// energy that was supplied is stored or dissipated.
pub fn balanced(audit: &Audit, until: f64) -> EnergyReport {
    let report = audit.run(until).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let total = report.total();
    assert!(total.resolved, "{report}");
    assert!(total.exchanged > 0.0, "nothing happened in the circuit");
    assert!(report.imbalance().abs() <= 1e-6 * total.exchanged, "{report}");
    report
}

/// Compares with a tolerance relative to `size`.
#[track_caller]
pub fn close(value: f64, wanted: f64, size: f64) {
    assert!((value - wanted).abs() <= 1e-6 * size, "{value} instead of {wanted}");
}
