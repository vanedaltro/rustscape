//! The `case.toml` format.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::expr::Expr;
use crate::trajectory::Trajectories;

/// Tools whose output may not be used as a reference.
const EXCLUDED_TOOLS: [&str; 3] = ["matlab", "simulink", "simscape"];

/// A validated case and where it was loaded from.
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    /// Directory name, unique within the suite.
    pub name: String,
    /// Directory holding the case.
    pub directory: PathBuf,
    /// The parsed manifest.
    pub manifest: Manifest,
}

/// The contents of `case.toml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// One sentence saying what the case proves.
    pub description: String,
    /// Tracked features this case provides evidence for.
    pub features: Vec<String>,
    /// What the guides leave open and which rule of our own the case shows.
    /// Such a case is no evidence of compatibility.
    pub own_rule: Option<String>,
    /// Model file, relative to the case directory.
    pub model: Option<PathBuf>,
    /// Component to build from the `.ssc` and `.scape` files of the case,
    /// instead of `model`.
    pub component: Option<String>,
    /// Files in Verilog-A. The component is then a module, unless the case is
    /// in both languages.
    #[serde(default)]
    pub verilog: Vec<PathBuf>,
    /// Whether the modules belong to a project together with the `.scape`
    /// files of the case and the built-in library.
    #[serde(default)]
    pub both_languages: bool,
    /// Domains for disciplines, if the case is in both languages.
    #[serde(default)]
    pub disciplines: BTreeMap<String, String>,
    /// Clauses of the Verilog-AMS manual for which the case is evidence.
    #[serde(default)]
    pub clauses: Vec<String>,
    /// Files that the model finds next to the others, but that may not be in
    /// this repository, such as protected files. They are empty.
    #[serde(default)]
    pub stand_ins: Vec<String>,
    /// How the model is driven. Not needed if it cannot be built.
    #[serde(default)]
    pub stimulus: Stimulus,
    /// Settings of the solver.
    #[serde(default)]
    pub solver: Solver,
    /// Permitted difference from the reference.
    pub tolerance: Option<Tolerance>,
    /// Every message that the compiler and the run must give. Others are
    /// failures, so that no difference stays unnoticed.
    #[serde(default)]
    pub messages: Vec<Expected>,
    /// Expected results.
    pub reference: Reference,
}

/// How a model is driven.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stimulus {
    /// End of the simulation in seconds; it starts at zero.
    #[serde(default)]
    pub stop_time: f64,
    /// Values for members of the component, such as `4.7 kOhm`, from which the
    /// model is built.
    #[serde(default)]
    pub overrides: BTreeMap<String, String>,
    /// Parameter values in SI units, set in the finished model.
    #[serde(default)]
    pub parameters: BTreeMap<String, f64>,
    /// Optional CSV file of input signals over time.
    pub inputs: Option<PathBuf>,
    /// An analysis at the end of the run instead of the signals over time.
    pub spectrum: Option<Spectrum>,
}

/// A small-signal analysis. Its signals are `abs(x)` and `arg(x)`, or
/// `density(x)` for noise.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spectrum {
    /// Which one.
    pub analysis: SmallSignals,
    /// Lowest frequency in Hz.
    pub from: f64,
    /// Highest frequency in Hz.
    pub to: f64,
}

/// Kinds of small-signal analyses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SmallSignals {
    /// The response to the sources of the model, in amplitude and phase.
    Ac,
    /// The spectral density of the noise.
    Noise,
}

/// Settings that differ from the defaults of the solver.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Solver {
    /// Error of each step relative to the value of a variable.
    pub relative_tolerance: Option<f64>,
    /// Error of each step relative to the typical size of a variable.
    pub absolute_tolerance: Option<f64>,
    /// Longest step in seconds.
    pub max_step: Option<f64>,
    /// Rounds of events allowed at one moment.
    pub micro_step_limit: Option<usize>,
    /// Whether sudden changes keep momentum and charge.
    pub conserve_impulses: bool,
    /// Whether the run starts from rest.
    pub steady_start: bool,
}

/// A message that must appear.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expected {
    /// How serious it is.
    pub severity: Severity,
    /// Its code. Messages of a running simulation have none.
    pub code: Option<String>,
    /// File and line it points at, such as `pump.ssc:7`.
    pub place: Option<String>,
    /// Texts that it contains.
    #[serde(default)]
    pub contains: Vec<String>,
}

/// How serious a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// The model cannot be used, or the run stops.
    Error,
    /// Something is probably wrong.
    Warning,
    /// Information only.
    Note,
}

/// Permitted difference from the reference.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tolerance {
    /// Absolute part, in the unit of the signal.
    pub absolute: f64,
    /// Part proportional to the reference value.
    pub relative: f64,
}

/// Expected results and where they came from.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Reference {
    /// Formulas in `t` and the case parameters.
    ClosedForm {
        /// Formula for each signal.
        signals: BTreeMap<String, String>,
        /// Number of equally spaced comparison times.
        samples: usize,
        /// How the reference was obtained.
        origin: Origin,
    },
    /// Sampled values in a CSV file.
    Csv {
        /// File relative to the case directory.
        file: PathBuf,
        /// How the reference was obtained.
        origin: Origin,
    },
    /// The model cannot be built or its run stops. `messages` lists the errors.
    Error {
        /// When the run stops. Without it, the model cannot be built.
        time: Option<f64>,
        /// Why an error is right.
        origin: Origin,
    },
}

/// How a reference was obtained.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "method", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Origin {
    /// Solved by hand or taken from a textbook.
    ClosedForm {
        /// Derivation or citation.
        derivation: String,
    },
    /// Chosen in advance, with the model built to satisfy it.
    Manufactured {
        /// Derivation or citation.
        derivation: String,
    },
    /// A rule of the language that a document states.
    Documented {
        /// The document and the rule in our own words.
        rule: String,
    },
    /// Computed by independent programs that agree with each other.
    Software {
        /// The programs used; at least two.
        tools: Vec<Tool>,
        /// Settings needed to repeat the computation.
        settings: String,
    },
}

/// A program used to compute a reference.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    /// Program name.
    pub name: String,
    /// Exact version.
    pub version: String,
}

impl Case {
    /// Loads and validates the case in `directory`.
    ///
    /// # Errors
    ///
    /// Returns a message naming the manifest and the problem.
    pub fn load(directory: &Path) -> Result<Self, String> {
        let path = directory.join("case.toml");
        let context = |message: &dyn std::fmt::Display| format!("{}: {message}", path.display());
        let name = directory
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| context(&"the directory name is not valid text"))?
            .to_owned();
        let text = std::fs::read_to_string(&path).map_err(|e| context(&e))?;
        let manifest = Manifest::parse(&text).map_err(|e| context(&e))?;
        let case = Self { name, directory: directory.to_owned(), manifest };
        for file in case.manifest.files() {
            if !directory.join(file).is_file() {
                return Err(context(&format!("`{}` does not exist", file.display())));
            }
        }
        case.reference().map_err(|e| context(&e))?;
        Ok(case)
    }

    /// Computes or reads the reference trajectories, if the case has any.
    ///
    /// # Errors
    ///
    /// Returns a message if a formula or file is invalid.
    pub fn reference(&self) -> Result<Option<Trajectories>, String> {
        let stimulus = &self.manifest.stimulus;
        let trajectories = match &self.manifest.reference {
            Reference::Error { .. } => return Ok(None),
            Reference::Csv { file, .. } => Trajectories::read_csv(&self.directory.join(file))?,
            Reference::ClosedForm { signals, samples, .. } => {
                let axis = stimulus.axis(*samples);
                let mut values = BTreeMap::new();
                for (name, source) in signals {
                    let mut known = stimulus.parameters.clone();
                    if stimulus.spectrum.is_some() {
                        known.insert("f".to_owned(), 0.0);
                    }
                    let formula =
                        Expr::parse(source, &known).map_err(|e| format!("signal `{name}`: {e}"))?;
                    let at = |&x: &f64| {
                        known.entry("f".to_owned()).and_modify(|f| *f = x);
                        formula.evaluate(x, &known)
                    };
                    values.insert(name.clone(), axis.iter().map(at).collect());
                }
                Trajectories::new(axis, values)?
            }
        };
        if trajectories.signals().is_empty() {
            return Err("the reference has no signals".to_owned());
        }
        for (name, values) in trajectories.signals() {
            if values.iter().any(|v| !v.is_finite()) {
                return Err(format!("the reference for `{name}` is not finite everywhere"));
            }
        }
        let range = 0.0..=stimulus.stop_time;
        if stimulus.spectrum.is_none() && trajectories.time().iter().any(|t| !range.contains(t)) {
            return Err("the reference has samples outside the simulated time".to_owned());
        }
        Ok(Some(trajectories))
    }
}

impl Stimulus {
    /// Equally spaced times, or frequencies with equal ratios.
    #[allow(clippy::cast_precision_loss)]
    fn axis(&self, samples: usize) -> Vec<f64> {
        let shares = (0..samples).map(|i| i as f64 / (samples - 1) as f64);
        match &self.spectrum {
            None => shares.map(|share| self.stop_time * share).collect(),
            Some(Spectrum { from, to, .. }) => {
                shares.map(|share| from * (to / from).powf(share)).collect()
            }
        }
    }
}

impl Manifest {
    /// Parses and validates manifest text.
    ///
    /// # Errors
    ///
    /// Returns a message describing the first problem.
    pub fn parse(text: &str) -> Result<Self, String> {
        let manifest: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        manifest.validate()?;
        Ok(manifest)
    }

    fn files(&self) -> impl Iterator<Item = &PathBuf> {
        let reference = match &self.reference {
            Reference::Csv { file, .. } => Some(file),
            Reference::ClosedForm { .. } | Reference::Error { .. } => None,
        };
        let single = [self.model.as_ref(), self.stimulus.inputs.as_ref(), reference];
        single.into_iter().flatten().chain(&self.verilog)
    }

    fn validate(&self) -> Result<(), String> {
        require_text("description", &self.description)?;
        if self.features.is_empty() {
            return Err("`features` must name at least one tracked feature".to_owned());
        }
        for file in self.files() {
            if !file.components().all(|c| matches!(c, Component::Normal(_))) {
                return Err(format!("`{}` must stay inside the case directory", file.display()));
            }
        }
        if self.model.is_some() == self.component.is_some() {
            return Err("give either `model` or `component`".to_owned());
        }
        if self.model.is_some() && !self.verilog.is_empty() {
            return Err("a case in Verilog-A needs a `component`".to_owned());
        }
        if self.verilog.is_empty() && (self.both_languages || !self.clauses.is_empty()) {
            return Err("`both_languages` and `clauses` need files in `verilog`".to_owned());
        }
        if !self.both_languages && !self.disciplines.is_empty() {
            return Err("`disciplines` needs `both_languages`".to_owned());
        }
        if let Some(rule) = &self.own_rule {
            require_text("own_rule", rule)?;
        }
        for name in ["t", "pi"] {
            if self.stimulus.parameters.contains_key(name) {
                return Err(format!("`{name}` has a meaning in formulas; rename the parameter"));
            }
        }
        for message in &self.messages {
            if message.code.is_none() && message.contains.is_empty() {
                return Err("a message needs a `code` or a text that it `contains`".to_owned());
            }
        }
        let errors = self.messages.iter().any(|message| message.severity == Severity::Error);
        let fails = matches!(self.reference, Reference::Error { .. });
        if errors != fails {
            return Err(
                "errors in `messages` and a reference of kind `error` belong together".to_owned()
            );
        }
        if !matches!(self.reference, Reference::Error { time: None, .. }) {
            self.validate_run()?;
        }
        self.reference.validate()
    }

    /// Checks what only a model that runs needs.
    fn validate_run(&self) -> Result<(), String> {
        let Some(Tolerance { absolute, relative }) = self.tolerance else {
            return Err("`tolerance` is missing".to_owned());
        };
        let valid = |x: f64| x.is_finite() && x >= 0.0;
        if !valid(absolute) || !valid(relative) || absolute + relative == 0.0 {
            return Err("tolerances must be finite, not negative, and not both zero".to_owned());
        }
        if let Some(Spectrum { from, to, .. }) = self.stimulus.spectrum
            && !(from > 0.0 && to > from && to.is_finite())
        {
            return Err("frequencies must be positive and rise".to_owned());
        }
        let stop = self.stimulus.stop_time;
        if !(stop.is_finite() && stop > 0.0) {
            return Err("`stop_time` must be positive".to_owned());
        }
        if let Reference::Error { time: Some(time), .. } = self.reference
            && !(0.0..=stop).contains(&time)
        {
            return Err("the run must stop between zero and `stop_time`".to_owned());
        }
        Ok(())
    }
}

impl Reference {
    fn validate(&self) -> Result<(), String> {
        let origin = match self {
            Self::ClosedForm { origin, samples, .. } => {
                if *samples < 2 {
                    return Err("`samples` must be at least 2".to_owned());
                }
                if matches!(origin, Origin::Software { .. }) {
                    return Err("software results must be stored as a CSV reference".to_owned());
                }
                origin
            }
            Self::Csv { origin, .. } | Self::Error { origin, .. } => origin,
        };
        if matches!(origin, Origin::Documented { .. }) && !matches!(self, Self::Error { .. }) {
            return Err("values need a derivation, not only a document".to_owned());
        }
        origin.validate()
    }
}

impl Origin {
    fn validate(&self) -> Result<(), String> {
        let (tools, settings) = match self {
            Self::ClosedForm { derivation } | Self::Manufactured { derivation } => {
                return require_text("derivation", derivation);
            }
            Self::Documented { rule } => return require_text("rule", rule),
            Self::Software { tools, settings } => (tools, settings),
        };
        require_text("settings", settings)?;
        for tool in tools {
            require_text("name", &tool.name)?;
            require_text("version", &tool.version)?;
            let name = tool.name.to_lowercase();
            if EXCLUDED_TOOLS.iter().any(|excluded| name.contains(excluded)) {
                return Err(format!("results from {} may not be used as a reference", tool.name));
            }
        }
        let mut names: Vec<_> = tools.iter().map(|tool| tool.name.to_lowercase()).collect();
        names.sort();
        names.dedup();
        if names.len() < 2 {
            return Err("a software reference needs two independent tools that agree".to_owned());
        }
        Ok(())
    }
}

fn require_text(field: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("`{field}` must not be empty"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"
description = "Exponential decay"
features = ["equations"]
model = "model.scape"

[stimulus]
stop_time = 1.0
parameters = { k = 2.0 }

[tolerance]
absolute = 1e-6
relative = 1e-6

[reference]
kind = "closed-form"
samples = 11
signals = { "x" = "exp(-k*t)" }
origin = { method = "closed-form", derivation = "Separation of variables" }
"#;

    const SOFTWARE: &str = r#"{ method = "software", settings = "reltol 1e-9", tools = [
  { name = "ngspice", version = "44" }, { name = "OpenModelica", version = "1.25" } ] }"#;

    fn error(from: &str, to: &str) -> String {
        assert!(VALID.contains(from), "`{from}` is not in the sample manifest");
        Manifest::parse(&VALID.replace(from, to)).unwrap_err()
    }

    fn with_origin(origin: &str) -> Result<Manifest, String> {
        let start = VALID.find("[reference]").unwrap();
        Manifest::parse(&format!(
            "{}[reference]\nkind = \"csv\"\nfile = \"reference.csv\"\norigin = {origin}\n",
            &VALID[..start]
        ))
    }

    #[test]
    fn accepts_a_complete_manifest() {
        Manifest::parse(VALID).unwrap();
        with_origin(SOFTWARE).unwrap();
    }

    #[test]
    fn rejects_a_missing_reference() {
        let start = VALID.find("[reference]").unwrap();
        assert!(Manifest::parse(&VALID[..start]).unwrap_err().contains("`reference`"));
    }

    #[test]
    fn rejects_a_missing_tolerance() {
        let table = "[tolerance]\nabsolute = 1e-6\nrelative = 1e-6\n";
        assert!(error(table, "").contains("`tolerance`"));
        assert!(error("relative = 1e-6\n", "").contains("`relative`"));
    }

    #[test]
    fn rejects_a_missing_origin() {
        let line =
            "origin = { method = \"closed-form\", derivation = \"Separation of variables\" }";
        assert!(error(line, "").contains("`origin`"));
        assert!(error("Separation of variables", " ").contains("derivation"));
    }

    #[test]
    fn software_references_need_tools_with_versions() {
        let without_version = SOFTWARE.replace(", version = \"44\"", "");
        assert!(with_origin(&without_version).unwrap_err().contains("`version`"));
        let one_tool = SOFTWARE.replace("OpenModelica", "ngspice");
        assert!(with_origin(&one_tool).unwrap_err().contains("two independent tools"));
        let excluded = SOFTWARE.replace("ngspice", "Simscape");
        assert!(with_origin(&excluded).unwrap_err().contains("may not be used"));
    }

    #[test]
    fn rejects_invalid_values() {
        assert!(error("absolute = 1e-6", "absolute = -1.0").contains("tolerances"));
        assert!(error("stop_time = 1.0", "stop_time = 0.0").contains("stop_time"));
        assert!(error("[\"equations\"]", "[]").contains("features"));
        assert!(error("model.scape", "../model.scape").contains("inside"));
        assert!(error("samples = 11", "samples = 1").contains("samples"));
        assert!(error("stop_time", "extra = 1\nstop_time").contains("extra"));
        assert!(error("model =", "component = \"m\"\nmodel =").contains("either"));
        assert!(error("model = \"model.scape\"", "").contains("either"));
        assert!(error("features", "own_rule = \" \"\nfeatures").contains("own_rule"));
        assert!(error("{ k = 2.0 }", "{ k = 2.0, t = 1.0 }").contains("rename"));
        assert!(error("{ k = 2.0 }", "{ k = 2.0, pi = 3.0 }").contains("rename"));
        assert!(error("features", "verilog = [\"a.va\"]\nfeatures").contains("`component`"));
        assert!(error("features", "clauses = [\"4.5\"]\nfeatures").contains("`verilog`"));
        let band = "spectrum = { analysis = \"ac\", from = 10.0, to = 1.0 }\nstop_time";
        assert!(error("stop_time", band).contains("frequencies"));
        let documented = error("closed-form\", derivation", "documented\", rule");
        assert!(documented.contains("derivation"), "{documented}");
    }

    #[test]
    fn frequencies_have_equal_ratios() {
        let spectrum = "spectrum = { analysis = \"ac\", from = 1.0, to = 1e10 }\nstop_time";
        let text = VALID.replace("stop_time", spectrum).replace("exp(-k*t)", "k*f");
        let manifest = Manifest::parse(&text).unwrap();
        let case = Case { name: String::new(), directory: PathBuf::new(), manifest };
        let reference = case.reference().unwrap().unwrap();
        for (k, f) in (0..11).zip(reference.time()) {
            assert!((f / 10_f64.powi(k) - 1.0).abs() < 1e-12);
            let value = reference.signals()["x"][usize::try_from(k).unwrap()];
            assert!((value / (2.0 * f) - 1.0).abs() < 1e-12);
        }
    }

    const REFUSED: &str = r#"
description = "A model that cannot be built"
features = ["equations"]
component = "m"

[[messages]]
severity = "error"
code = "wrong"
place = "m.ssc:3"

[reference]
kind = "error"
origin = { method = "documented", rule = "The reference forbids it" }
"#;

    #[test]
    fn a_model_that_cannot_be_built_needs_only_its_errors() {
        Manifest::parse(REFUSED).unwrap();
        let warning = REFUSED.replace("severity = \"error\"", "severity = \"warning\"");
        assert!(Manifest::parse(&warning).unwrap_err().contains("belong together"));
        let vague = REFUSED.replace("code = \"wrong\"\n", "");
        assert!(Manifest::parse(&vague).unwrap_err().contains("needs a `code`"));
        // A run that stops has a time and therefore a tolerance.
        let stops = REFUSED.replace("kind = \"error\"", "kind = \"error\"\ntime = 1.0");
        assert!(Manifest::parse(&stops).unwrap_err().contains("`tolerance`"));
        let run = "[stimulus]\nstop_time = STOP\n[tolerance]\nabsolute = 1.0\nrelative = 0.0\n";
        let stops = |stop: &str| format!("{stops}\n{}", run.replace("STOP", stop));
        Manifest::parse(&stops("2.0")).unwrap();
        assert!(Manifest::parse(&stops("0.5")).unwrap_err().contains("between"));
    }
}
