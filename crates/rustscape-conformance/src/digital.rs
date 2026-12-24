//! Cases for the digital subset of Verilog: programs whose comments say what
//! they write.

use std::path::Path;

use rustscape::digital::{Engine, Settings, Value};
use rustscape::verilog::Project;

use crate::clauses::Shown;

/// The time in ticks at which a case ends if it does not end itself.
const END: u64 = 1_000_000;

/// A program, and what the rules of the standard give for it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DigitalCase {
    /// The name of its file.
    pub name: String,
    /// The program.
    pub text: String,
    /// The clauses of IEEE Std 1364-2005 that it shows: `// clauses: 9.2, 9.3`.
    pub clauses: Vec<String>,
    /// Whether the standard leaves the result open, so that the rule is that of
    /// rustscape: `// own rule: ...`.
    pub own_rule: bool,
    /// The lines that it writes: `//= text`.
    pub lines: Vec<String>,
    /// The values of nets and variables from their times on: `//@ t.a 0=x 5=1`.
    pub waves: Vec<(String, Vec<(u64, String)>)>,
    /// Whether only the values count that the program itself records:
    /// `//@ dump`.
    pub dumps: bool,
    /// The code and the line of the error that it gives: `//! code 4`.
    pub error: Option<(String, u32)>,
}

impl DigitalCase {
    /// Reads the comments of a program.
    ///
    /// # Errors
    ///
    /// Returns a message if they are malformed or say nothing.
    pub fn parse(name: &str, text: &str) -> Result<Self, String> {
        let mut case = Self { name: name.to_owned(), text: text.to_owned(), ..Self::default() };
        for line in text.lines() {
            let wrong = || format!("{name}: cannot read `{line}`");
            if let Some(clauses) = line.strip_prefix("// clauses:") {
                case.clauses = clauses.split(',').map(|own| own.trim().to_owned()).collect();
            } else if line.starts_with("// own rule:") {
                case.own_rule = true;
            } else if let Some(expected) = line.strip_prefix("//=") {
                case.lines.push(expected.strip_prefix(' ').unwrap_or(expected).to_owned());
            } else if line == "//@ dump" {
                case.dumps = true;
            } else if let Some(wave) = line.strip_prefix("//@ ") {
                let mut words = wave.split(' ');
                let path = words.next().ok_or_else(wrong)?.to_owned();
                let change = |word: &str| {
                    let (time, value) = word.split_once('=')?;
                    Some((time.parse().ok()?, value.to_owned()))
                };
                let changes = words.map(change).collect::<Option<Vec<_>>>();
                case.waves.push((path, changes.ok_or_else(wrong)?));
            } else if let Some(error) = line.strip_prefix("//! ") {
                let (code, line) = error.split_once(' ').ok_or_else(wrong)?;
                case.error = Some((code.to_owned(), line.parse().map_err(|_| wrong())?));
            }
        }
        if case.clauses.is_empty() {
            return Err(format!("{name}: it names no clause"));
        }
        if case.lines.is_empty() && case.waves.is_empty() && case.error.is_none() {
            return Err(format!("{name}: it does not say what is expected"));
        }
        Ok(case)
    }

    /// Runs the program and compares.
    ///
    /// # Errors
    ///
    /// Returns what is different.
    pub fn judge(&self, directory: &Path) -> Result<(), String> {
        let project = Project::new().source(&self.name, &self.text).include_directory(directory);
        let program = project.parse();
        let design = match (program.digital(&[], &[]), &self.error) {
            (Ok(design), None) => design,
            (Ok(_), Some((code, _))) => return Err(format!("there is no error `{code}`")),
            (Err(errors), expected) => return self.judge_error(&errors, expected.as_ref()),
        };
        let settings = Settings { directories: vec![directory.to_owned()], ..Settings::default() };
        let mut engine = Engine::new(design.program, settings).map_err(|e| e.to_string())?;
        if !self.dumps {
            let items: Vec<u32> = (0..).take(engine.program().items.len()).collect();
            engine.record(&items);
        }
        engine.advance(END).map_err(|error| error.to_string())?;
        let text: String = engine.take_messages().into_iter().map(|(_, text)| text).collect();
        let found: Vec<&str> = text.lines().map(str::trim_end).collect();
        let expected: Vec<&str> = self.lines.iter().map(|line| line.trim_end()).collect();
        if found != expected {
            return Err(format!(
                "it wrote\n{}\ninstead of\n{}",
                found.join("\n"),
                expected.join("\n")
            ));
        }
        self.judge_waves(&mut engine)
    }

    fn judge_waves(&self, engine: &mut Engine) -> Result<(), String> {
        let moments = engine.take_moments();
        for (path, expected) in &self.waves {
            let item = engine.find(path).ok_or_else(|| format!("there is no `{path}`"))?;
            let changes = moments.iter().flat_map(|moment| {
                let own = moment.values.iter().filter(|(number, _)| *number == item);
                own.map(|(_, value)| match value {
                    Value::Bits(bits) => (moment.time, bits.to_letters()),
                    Value::Real(value) => (moment.time, value.to_string()),
                })
            });
            let found: Vec<(u64, String)> = changes.collect();
            if found != *expected {
                return Err(format!("`{path}` was {found:?} instead of {expected:?}"));
            }
        }
        Ok(())
    }

    /// The error has the right code and line, and names the clause if the
    /// construct is not supported.
    fn judge_error(
        &self,
        errors: &[rustscape::Diagnostic],
        expected: Option<&(String, u32)>,
    ) -> Result<(), String> {
        let texts: Vec<String> = errors.iter().map(ToString::to_string).collect();
        let Some((code, line)) = expected else { return Err(texts.join("\n")) };
        let place = format!("{}:{line}:", self.name);
        let named = |text: &str| {
            code != "unsupported"
                || self.clauses.iter().any(|own| text.contains(&format!("clause {own} ")))
        };
        let found = errors.iter().zip(&texts).any(|(error, text)| {
            error.code.as_deref() == Some(code) && text.contains(&place) && named(text)
        });
        if found {
            Ok(())
        } else {
            Err(format!("no `{code}` in line {line}:\n{}", texts.join("\n")))
        }
    }
}

impl From<&DigitalCase> for Shown {
    fn from(case: &DigitalCase) -> Self {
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
pub fn load(directory: &Path) -> Result<Vec<DigitalCase>, Vec<String>> {
    let context = |e: &dyn std::fmt::Display| vec![format!("{}: {e}", directory.display())];
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(|e| context(&e))? {
        let path = entry.map_err(|e| context(&e))?.path();
        if path.extension().is_some_and(|ending| ending == "v") {
            paths.push(path);
        }
    }
    paths.sort();
    let (mut cases, mut problems) = (Vec::new(), Vec::new());
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"));
        match text.and_then(|text| DigitalCase::parse(&name, &text.replace("\r\n", "\n"))) {
            Ok(case) => cases.push(case),
            Err(problem) => problems.push(problem),
        }
    }
    if problems.is_empty() { Ok(cases) } else { Err(problems) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn judge(text: &str) -> Result<(), String> {
        DigitalCase::parse("t.v", &format!("// clauses: 9\n{text}")).unwrap().judge(Path::new("."))
    }

    #[test]
    fn differences_are_found() {
        let program = "module t; reg a = 0; initial begin #3 a = 1; $display(a); end endmodule\n";
        assert_eq!(judge(&format!("{program}//= 1\n//@ t.a 0=0 3=1\n")), Ok(()));
        assert!(judge(&format!("{program}//= 0\n")).unwrap_err().contains("instead of"));
        assert!(judge(&format!("{program}//= 1\n//@ t.a 0=0 4=1\n")).is_err());
        assert!(judge(&format!("{program}//! unsupported 2\n")).unwrap_err().contains("no error"));
        let wrong = "module t; wire a; tran (a, a); endmodule\n";
        assert!(judge(&format!("{wrong}//= 1\n")).unwrap_err().contains("tran"));
        // Clause 7 is not among those of the case.
        assert!(judge(&format!("{wrong}//! unsupported 2\n")).unwrap_err().contains("line 2"));
    }

    #[test]
    fn comments_must_say_something() {
        for text in ["module t; endmodule", "// clauses: 9\n", "// clauses: 9\n//@ a 1\n"] {
            assert!(DigitalCase::parse("t.v", text).is_err(), "{text}");
        }
    }
}
