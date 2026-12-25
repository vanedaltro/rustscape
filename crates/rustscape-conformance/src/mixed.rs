//! Cases for programs with a digital and an analog part, whose comments say
//! what they do.

use std::path::Path;

use rustscape::session::{MixedModel, MixedOptions, Options, Project};

use crate::clauses::Shown;

/// The time in seconds at which a case ends if it does not say another one.
const END: f64 = 1e-6;

/// A value that a variable of the analog part has at a time.
#[derive(Debug, Clone, PartialEq)]
struct Expected {
    variable: String,
    time: f64,
    value: f64,
    tolerance: f64,
}

/// A program, and what the rules of the manual give for it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MixedCase {
    /// The name of its file.
    pub name: String,
    /// The clauses of the Verilog-AMS manual that it shows:
    /// `// clauses: 7.3.1, 7.3.3`.
    pub clauses: Vec<String>,
    /// Whether the manual leaves the result open: `// own rule: ...`.
    pub own_rule: bool,
    /// The end in seconds: `// stop: 1e-6`.
    stop: Option<f64>,
    /// Whether disciplines are resolved in the detailed way: `// detailed`.
    detailed: bool,
    /// The lines that it writes: `//= text`.
    lines: Vec<String>,
    /// Values with their time and tolerance: `//~ y.V 1e-7 2.5 1e-6`.
    values: Vec<Expected>,
    /// Converters, by the upper net, the module and the lower nets:
    /// `//# top.x logic_to_electrical top.u.d`.
    converters: Vec<String>,
    /// A part of the message with which the run fails: `//? text`.
    failure: Option<String>,
    /// The code and the line of the error that it gives: `//! code 4`.
    pub error: Option<(String, u32)>,
}

impl MixedCase {
    /// Reads the comments of a program.
    ///
    /// # Errors
    ///
    /// Returns a message if they are malformed or say nothing.
    pub fn parse(name: &str, text: &str) -> Result<Self, String> {
        let mut case = Self { name: name.to_owned(), ..Self::default() };
        for line in text.lines() {
            let wrong = || format!("{name}: cannot read `{line}`");
            if let Some(clauses) = line.strip_prefix("// clauses:") {
                case.clauses = clauses.split(',').map(|own| own.trim().to_owned()).collect();
            } else if line.starts_with("// own rule:") {
                case.own_rule = true;
            } else if let Some(stop) = line.strip_prefix("// stop:") {
                case.stop = Some(stop.trim().parse().map_err(|_| wrong())?);
            } else if line == "// detailed" {
                case.detailed = true;
            } else if let Some(expected) = line.strip_prefix("//=") {
                case.lines.push(expected.strip_prefix(' ').unwrap_or(expected).to_owned());
            } else if let Some(converter) = line.strip_prefix("//# ") {
                case.converters.push(converter.trim().to_owned());
            } else if let Some(value) = line.strip_prefix("//~ ") {
                let words: Vec<&str> = value.split_whitespace().collect();
                let [variable, numbers @ ..] = &words[..] else { return Err(wrong()) };
                let numbers: Vec<f64> = numbers.iter().filter_map(|one| one.parse().ok()).collect();
                let [time, value, tolerance] = numbers[..] else { return Err(wrong()) };
                let variable = (*variable).to_owned();
                case.values.push(Expected { variable, time, value, tolerance });
            } else if let Some(failure) = line.strip_prefix("//? ") {
                case.failure = Some(failure.trim().to_owned());
            } else if let Some(error) = line.strip_prefix("//! ") {
                let (code, line) = error.split_once(' ').ok_or_else(wrong)?;
                case.error = Some((code.to_owned(), line.parse().map_err(|_| wrong())?));
            }
        }
        if case.clauses.is_empty() {
            return Err(format!("{name}: it names no clause"));
        }
        if case.lines.is_empty()
            && case.values.is_empty()
            && case.converters.is_empty()
            && case.failure.is_none()
            && case.error.is_none()
        {
            return Err(format!("{name}: it does not say what is expected"));
        }
        Ok(case)
    }

    /// Runs the program, which is in a file in this directory, and compares.
    ///
    /// # Errors
    ///
    /// Returns what is different.
    pub fn judge(&self, directory: &Path) -> Result<(), String> {
        let project = Project::open(directory.join(&self.name)).map_err(|e| e.to_string())?;
        let options = MixedOptions { detailed: self.detailed, ..MixedOptions::default() };
        let model = match (project.mixed(None, &[], &options), &self.error) {
            (Ok(model), None) => model,
            (Ok(_), Some((code, _))) => return Err(format!("there is no error `{code}`")),
            (Err(error), Some((code, line))) => {
                let place = format!("{}:{line}:", self.name);
                let found = error.messages().iter().any(|own| {
                    own.code.as_deref() == Some(code) && own.to_string().contains(&place)
                });
                let problem = || format!("no `{code}` in line {line}:\n{error}");
                return if found { Ok(()) } else { Err(problem()) };
            }
            (Err(error), None) => return Err(error.to_string()),
        };
        self.judge_run(&model)
    }

    fn judge_run(&self, model: &MixedModel) -> Result<(), String> {
        // Their order means nothing.
        let mut converters: Vec<String> = model
            .converters()
            .iter()
            .map(|own| format!("{} {} {}", own.above, own.module, own.below.join(" ")))
            .collect();
        converters.sort();
        let mut expected = self.converters.clone();
        expected.sort();
        if !expected.is_empty() && converters != expected {
            return Err(format!("the converters are\n{}", converters.join("\n")));
        }
        let stop = self.stop.unwrap_or(END);
        let mut run = model.simulate(&Options::until(stop)).map_err(|e| e.to_string())?;
        let mut values = self.values.clone();
        values.sort_by(|a, b| a.time.total_cmp(&b.time));
        for Expected { variable, time, value, tolerance } in values {
            run.advance_to(time).map_err(|e| e.to_string())?;
            let found = run.analog().value(&variable, None).map_err(|e| e.to_string())?;
            if (found - value).abs() > tolerance {
                return Err(format!("`{variable}` is {found} instead of {value} at {time} s"));
            }
        }
        match (run.advance_to(stop), &self.failure) {
            (Ok(_), None) => {}
            (Err(error), Some(part)) if error.to_string().contains(part) => {}
            (Ok(_), Some(part)) => return Err(format!("the run does not fail with `{part}`")),
            (Err(error), _) => return Err(error.to_string()),
        }
        let text: String = run.take_messages().into_iter().map(|own| own.text).collect();
        let found: Vec<&str> = text.lines().map(str::trim_end).collect();
        let expected: Vec<&str> = self.lines.iter().map(|line| line.trim_end()).collect();
        if found == expected {
            return Ok(());
        }
        Err(format!("it wrote\n{}\ninstead of\n{}", found.join("\n"), expected.join("\n")))
    }
}

impl From<&MixedCase> for Shown {
    fn from(case: &MixedCase) -> Self {
        Self {
            name: case.name.clone(),
            clauses: case.clauses.clone(),
            own_rule: case.own_rule,
            refused: case.error.is_some(),
        }
    }
}

/// Reads all programs in a directory, in the order of their names.
///
/// # Errors
///
/// Returns every file that is malformed.
pub fn load(directory: &Path) -> Result<Vec<MixedCase>, Vec<String>> {
    let context = |e: &dyn std::fmt::Display| vec![format!("{}: {e}", directory.display())];
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(|e| context(&e))? {
        let path = entry.map_err(|e| context(&e))?.path();
        if path.extension().is_some_and(|ending| ending == "vams") {
            paths.push(path);
        }
    }
    paths.sort();
    let (mut cases, mut problems) = (Vec::new(), Vec::new());
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"));
        match text.and_then(|text| MixedCase::parse(&name, &text.replace("\r\n", "\n"))) {
            Ok(case) => cases.push(case),
            Err(problem) => problems.push(problem),
        }
    }
    if problems.is_empty() { Ok(cases) } else { Err(problems) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_must_say_something() {
        for text in ["module t; endmodule", "// clauses: 7\n", "// clauses: 7\n//~ a 1 2\n"] {
            assert!(MixedCase::parse("t.vams", text).is_err(), "{text}");
        }
    }

    #[test]
    fn differences_are_found() {
        let directory = std::env::temp_dir().join(format!("mixed-case-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let program = "// clauses: 7\n`include \"disciplines.vams\"\nmodule t; electrical a;\n\
            analog V(a) <+ 2; initial $display(\"x\"); endmodule\n";
        let judge = |expected: &str| {
            let text = format!("{program}{expected}\n");
            std::fs::write(directory.join("t.vams"), &text).unwrap();
            MixedCase::parse("t.vams", &text).unwrap().judge(&directory)
        };
        assert_eq!(judge("//= x\n//~ a.V 1e-7 2 1e-9"), Ok(()));
        for wrong in
            ["//= y", "//= x\n//~ a.V 0 3 1e-9", "//= x\n//# t.a b c", "//! x 3", "//= x\n//? y"]
        {
            assert!(judge(wrong).is_err(), "{wrong}");
        }
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
