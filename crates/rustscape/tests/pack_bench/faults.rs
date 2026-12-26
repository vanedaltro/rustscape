//! Runs circuits in which a part has one of its stated faults, compares them with
//! values that were found in another way, and audits their energy. Also finds the
//! faults that no circuit tests.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rustscape::session::{
    CompileOptions, FaultCase, FaultStudy, Options, Project, SampleOutcome, Simulation,
};

/// Energy that may be missing, relative to what the sources gave or took.
const CLOSED: f64 = 1e-6;

enum Expected {
    Value(f64),
    /// The value of another variable, such as that of a healthy part beside the
    /// faulty one with what the fault should amount to in its parameters.
    Same(String),
    /// What the healthy circuit shows at a time, scaled and shifted.
    Healthy {
        time: f64,
        gain: f64,
        offset: f64,
    },
}

/// A circuit with a fault, and what it has to show at the end.
pub struct Case {
    fault: String,
    model: String,
    choice: String,
    stop: f64,
    expected: Vec<(String, Expected, f64)>,
}

/// A test of the fault `fault`, such as `electrical.elements.resistor.open`.
///
/// `parts` are members of a component, and `nets` lists the nodes of each net,
/// separated by semicolons. `choice` is the fault as a user chooses it.
pub fn case(fault: &str, parts: &str, nets: &str, choice: &str, stop: f64) -> Case {
    let nets: Vec<String> = nets
        .split(';')
        .map(|net| net.split_whitespace().collect::<Vec<_>>().join(", "))
        .filter(|net| !net.is_empty())
        .map(|net| format!("    connect({net});\n"))
        .collect();
    Case {
        fault: fault.to_owned(),
        model: format!(
            "component bench\n  components\n    {parts}\n  end\n  connections\n{}  end\nend\n",
            nets.concat()
        ),
        choice: choice.to_owned(),
        stop,
        expected: Vec::new(),
    }
}

impl Case {
    pub fn is(mut self, name: &str, expected: f64, tolerance: f64) -> Self {
        self.expected.push((name.to_owned(), Expected::Value(expected), tolerance));
        self
    }

    pub fn same(mut self, name: &str, other: &str, tolerance: f64) -> Self {
        self.expected.push((name.to_owned(), Expected::Same(other.to_owned()), tolerance));
        self
    }

    /// The tolerance is relative here.
    pub fn healthy(mut self, name: &str, [time, gain, offset]: [f64; 3], tolerance: f64) -> Self {
        let expected = Expected::Healthy { time, gain, offset };
        self.expected.push((name.to_owned(), expected, tolerance));
        self
    }

    /// Runs until `stop`, with the packages and imports of the test program.
    fn run(
        &self,
        [packs, imports]: [&str; 2],
        faults: &[&str],
        stop: f64,
    ) -> Result<Simulation, String> {
        let mut project = Project::from_text("bench.scape", &format!("{imports}\n{}", self.model));
        for pack in packs.split_whitespace() {
            project.add_library(root().join("packs").join(pack).join("models")).map_err(text)?;
        }
        let model = project.model_with_faults(Some("bench"), &[], faults).map_err(text)?;
        let options = Options { energy: true, rtol: 1e-9, atol: 1e-12, ..Options::until(stop) };
        let compiled = model.compile(&CompileOptions::default()).map_err(text)?;
        let mut run = compiled.simulate(&options).map_err(text)?;
        run.run().map_err(text)?;
        Ok(run)
    }

    /// The first difference from what is expected, with `slack` times the tolerance.
    fn difference(
        &self,
        bench: [&str; 2],
        run: &Simulation,
        slack: f64,
    ) -> Result<Option<String>, String> {
        let value = |name: &str| run.value(name, None).map_err(text);
        for (name, expected, tolerance) in &self.expected {
            let (expected, tolerance) = match expected {
                Expected::Value(value) => (*value, *tolerance),
                Expected::Same(other) => (value(other)?, *tolerance),
                Expected::Healthy { time, gain, offset } => {
                    let healthy = self.run(bench, &[], *time)?;
                    let expected = gain * healthy.value(name, None).map_err(text)? + offset;
                    (expected, tolerance * expected.abs())
                }
            };
            let actual = value(name)?;
            if (actual - expected).abs() > slack * tolerance || actual.is_nan() {
                return Ok(Some(format!("`{name}` is {actual} instead of {expected}")));
            }
        }
        Ok(None)
    }

    fn check(&self, bench: [&str; 2]) -> Result<(), String> {
        let run = self.run(bench, &[&self.choice], self.stop)?;
        if let Some(difference) = self.difference(bench, &run, 1.0)? {
            return Err(difference);
        }
        if run.fault_changes().is_empty() {
            return Err("the fault never began".to_owned());
        }
        audit(&run)?;
        // Without the fault, something has to be clearly different.
        let healthy = self.run(bench, &[], self.stop)?;
        match self.difference(bench, &healthy, 10.0)? {
            Some(_) => Ok(()),
            None => Err("the circuit shows the same without the fault".to_owned()),
        }
    }
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn audit(run: &Simulation) -> Result<(), String> {
    let report = run.energy().map_err(text)?;
    let total = report.total();
    let scale = total.supplied.abs().max(total.dissipated.abs()).max(total.exchanged);
    if report.imbalance().abs() > CLOSED * scale || total.unresolved.abs() > CLOSED * scale {
        return Err(format!("energy is missing\n{report}"));
    }
    match report.accounts.iter().find(|own| !own.resolved || own.dissipated < -1e-9 * scale) {
        Some(own) => Err(format!("`{}` is wrong\n{report}", own.component)),
        None => Ok(()),
    }
}

/// Checks all cases and names each that fails.
#[track_caller]
pub fn check(packs: &str, imports: &str, cases: &[Case]) {
    let failed: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let error = case.check([packs, imports]).err()?;
            Some(format!("{} with {}: {error}", case.fault, case.choice))
        })
        .collect();
    assert!(failed.is_empty(), "{} of {}\n{}", failed.len(), cases.len(), failed.join("\n"));
}

/// Checks that the cases test exactly the faults that the files below a directory state.
#[track_caller]
pub fn complete<'a>(directory: &Path, tested: impl IntoIterator<Item = &'a str>) {
    let mut stated = BTreeSet::new();
    find(directory, "", &mut stated);
    let tested: BTreeSet<String> = tested.into_iter().map(str::to_owned).collect();
    let without: Vec<_> = stated.difference(&tested).collect();
    let unknown: Vec<_> = tested.difference(&stated).collect();
    assert!(without.is_empty() && unknown.is_empty(), "not tested {without:?}, gone {unknown:?}");
}

pub fn names(cases: &[Case]) -> Vec<&str> {
    cases.iter().map(|case| case.fault.as_str()).collect()
}

fn find(directory: &Path, package: &str, stated: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        let name = format!("{package}{}", path.file_stem().unwrap().to_str().unwrap());
        if path.is_dir() {
            find(&path, &format!("{name}."), stated);
        } else if path.extension().is_some_and(|kind| kind == "scape") {
            let text = std::fs::read_to_string(&path).unwrap();
            let faults = text.lines().filter_map(|line| line.trim_start().strip_prefix("fault "));
            stated.extend(faults.map(|fault| {
                let fault = fault.split_whitespace().next().unwrap();
                format!("{name}.{fault}")
            }));
        }
    }
}

/// Checks the cases of a package, and that they are all of its faults.
#[track_caller]
pub fn check_package(name: &str, needs: &str, imports: &str, cases: &[Case]) {
    complete(&root().join("packs").join(name).join("models"), names(cases));
    check(&format!("{name} {needs}"), imports, cases);
}

/// Runs an example of a package with each of the faults. Returns the values of the
/// outputs, or what went wrong.
#[track_caller]
pub fn study(
    packs: &str,
    example: &str,
    faults: &[&str],
    outputs: &[&str],
    stop: f64,
) -> Vec<Result<Vec<f64>, String>> {
    let mut names = packs.split_whitespace();
    let own = root().join("packs").join(names.next().unwrap());
    let path = own.join("examples").join(format!("{example}.scape"));
    let mut project = Project::from_text(example, &std::fs::read_to_string(path).unwrap());
    project.add_library(own.join("models")).unwrap();
    for name in names {
        project.add_library(root().join("packs").join(name).join("models")).unwrap();
    }
    let owned = |texts: &[&str]| texts.iter().map(ToString::to_string).collect::<Vec<_>>();
    let table = project
        .fault_study(&FaultStudy {
            cases: owned(faults),
            outputs: owned(outputs),
            run: Options::until(stop),
            ..FaultStudy::default()
        })
        .unwrap_or_else(|e| panic!("{e}"));
    let values = |case: FaultCase| match case.outcome {
        SampleOutcome::Done(values) => Ok(values),
        SampleOutcome::Failed(errors) => Err(errors.to_string()),
        SampleOutcome::Cancelled => Err("cancelled".to_owned()),
    };
    table.cases.into_iter().map(values).collect()
}
