//! Runs of the command line, whose results the pages show.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::{at, read, write};

/// Files that are needed only while the site is built.
const PLACE: &str = "target/site-work";
/// How long a machine of the gallery may take, and a model of a page.
const LONGEST: Duration = Duration::from_secs(120);
const SHORT: Duration = Duration::from_secs(20);

/// The command line and a directory to work in.
pub struct Command {
    program: PathBuf,
    place: PathBuf,
}

/// What a run recorded, by the names of the variables.
#[derive(Debug, Default)]
pub struct Results(BTreeMap<String, Vec<f64>>);

impl Results {
    /// Reads the table that a run writes, with names such as `motor.i [A]`.
    /// Columns with names of modes are left out.
    pub fn read(table: &str) -> Option<Self> {
        let mut lines = table.lines();
        let names: Vec<String> = fields(lines.next()?);
        let mut columns = vec![Some(Vec::new()); names.len()];
        for line in lines {
            for (column, value) in columns.iter_mut().zip(fields(line)) {
                match value.parse() {
                    Ok(value) => column.iter_mut().for_each(|own| own.push(value)),
                    Err(_) => *column = None,
                }
            }
        }
        let name = |own: String| own.rsplit_once(" [").map(|(name, _)| name.to_owned());
        let columns = names.into_iter().zip(columns);
        Some(Self(columns.filter_map(|(own, values)| Some((name(own)?, values?))).collect()))
    }

    pub fn column(&self, name: &str) -> Result<&[f64], String> {
        let found = self.0.get(name).filter(|own| !own.is_empty());
        found.map(Vec::as_slice).ok_or_else(|| format!("the results have no numbers of `{name}`"))
    }
}

/// The fields of a line of CSV.
fn fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut inside = false;
    for letter in line.trim_end().chars() {
        match letter {
            '"' => inside = !inside,
            ',' if !inside => fields.push(String::new()),
            _ => fields.last_mut().into_iter().for_each(|own| own.push(letter)),
        }
    }
    fields
}

impl Command {
    /// Builds the command line and installs the packages, all of which lie in
    /// this repository.
    pub fn build(packages: &[(String, bool)]) -> Result<Self, String> {
        // Some optimisation, as for tests, makes the runs much quicker.
        let own = ["build", "--locked", "--package", "rustscape-cli", "--profile", "test"];
        crate::cargo(&own)?;
        let target =
            std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| "target".into(), PathBuf::from);
        let program =
            target.join("debug").join(format!("rustscape{}", std::env::consts::EXE_SUFFIX));
        let command = Self { program, place: PLACE.into() };
        fs::create_dir_all(PLACE).map_err(|problem| at(Path::new(PLACE), &problem))?;
        let mut project =
            String::from("[package]\nname = \"pages\"\nversion = \"0.1.0\"\n\n[dependencies]\n");
        for (name, needs) in packages {
            let _ =
                writeln!(project, "{name} = {{ version = \"*\", path = \"../../packs/{name}\" }}");
            if *needs {
                command.install(&["install", "--locked"], &format!("packs/{name}"))?;
            }
        }
        write(&command.place.join("rustscape.toml"), project.as_bytes())?;
        command.install(&["update"], PLACE)?;
        Ok(command)
    }

    fn install(&self, task: &[&str], project: &str) -> Result<(), String> {
        let arguments = [&["package"], task, &["--offline", "--project", project]].concat();
        let arguments: Vec<String> = arguments.into_iter().map(str::to_owned).collect();
        let said = self.run(&arguments, SHORT)?;
        said.map_err(|text| format!("the packages of {project}: {text}"))
    }

    /// Runs the command. The inner result has what it said if it failed.
    fn run(&self, arguments: &[String], limit: Duration) -> Result<Result<(), String>, String> {
        let path = self.place.join("said.txt");
        let said = File::create(&path).map_err(|problem| at(&path, &problem))?;
        let mut child = std::process::Command::new(&self.program)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(said)
            .spawn()
            .map_err(|problem| at(&self.program, &problem))?;
        let end = Instant::now() + limit;
        loop {
            if let Some(status) = child.try_wait().map_err(|problem| at(&self.program, &problem))? {
                return Ok(if status.success() { Ok(()) } else { Err(read(&path)?) });
            }
            if Instant::now() > end {
                child.kill().and_then(|()| child.wait()).map_err(|own| at(&self.program, &own))?;
                return Ok(Err(format!("it did not end within {} s", limit.as_secs())));
            }
            sleep(Duration::from_millis(10));
        }
    }

    /// Whether a model can run by itself. A page may also show a part that
    /// needs others; every other failure is a mistake of the page or the engine.
    pub fn runs(&self, text: &str, stop: &str) -> Result<bool, String> {
        let Some(name) = name(text) else { return Ok(false) };
        let path = self.place.join(format!("{name}.scape"));
        write(&path, text.as_bytes())?;
        let file = path.to_string_lossy().into_owned();
        let table = self.place.join("trial.csv").to_string_lossy().into_owned();
        let arguments = ["run".to_owned(), file, "--stop".into(), stop.into(), "-o".into(), table];
        let ended = self.run(&arguments, SHORT)?;
        fs::remove_file(&path).map_err(|problem| at(&path, &problem))?;
        match ended {
            Ok(()) => Ok(true),
            Err(said) if needs_others(&said, text) => Ok(false),
            Err(said) => Err(format!("the model `{name}` does not run: {}", said.trim_end())),
        }
    }

    /// Runs a machine, and also writes the page with its motion to `view`.
    pub fn results(&self, arguments: &[String], view: Option<&Path>) -> Result<Results, String> {
        let table = self.place.join("machine.csv");
        let mut arguments = [&["run".to_owned()], arguments].concat();
        arguments.extend(["-o".to_owned(), table.to_string_lossy().into_owned()]);
        if let Some(view) = view {
            arguments.extend(["--view".to_owned(), view.to_string_lossy().into_owned()]);
        }
        self.run(&arguments, LONGEST)??;
        Results::read(&read(&table)?).ok_or_else(|| "the run wrote no table".to_owned())
    }
}

/// Whether a model failed only because its circuit, another part or a file is
/// not there. Only the first component runs. If it has ports of its own, nothing
/// is connected to them here, so it may also find no state to start from.
fn needs_others(said: &str, text: &str) -> bool {
    let codes = ["no-reference", "unknown-name", "unreadable-file"];
    let is_part = first(text).any(|line| line.trim() == "nodes");
    let first = said.lines().find_map(|line| line.strip_prefix("error[")?.split_once(']'));
    first.is_some_and(|(code, _)| codes.contains(&code) || (is_part && code == "no-start"))
}

/// What follows `component` or `mechanism` in a line that begins one.
fn begins(line: &str) -> Option<&str> {
    line.strip_prefix("component ").or_else(|| line.strip_prefix("mechanism "))
}

/// The lines of the first component or mechanism after the one with its name.
fn first(text: &str) -> impl Iterator<Item = &str> {
    let lines = text.lines().skip_while(|line| begins(line).is_none()).skip(1);
    lines.take_while(|line| begins(line).is_none())
}

/// The name of the first component or mechanism.
fn name(text: &str) -> Option<&str> {
    let rest = text.lines().find_map(begins)?;
    let end = rest.find(|own: char| !own.is_alphanumeric() && own != '_').unwrap_or(rest.len());
    Some(&rest[..end]).filter(|own| !own.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_have_columns_by_name() {
        let table = "time [s],\"a(1, 2) [V]\",mode [1]\n0,1.5,OPEN\n1,-2e3,SHUT\n";
        let results = Results::read(table).unwrap();
        assert_eq!(results.column("a(1, 2)").unwrap(), [1.5, -2e3]);
        assert_eq!(results.column("time").unwrap(), [0.0, 1.0]);
        assert!(results.column("mode").unwrap_err().contains("mode"));
        assert!(Results::read("").is_none());
    }

    #[test]
    fn a_part_of_a_model_is_told_from_a_mistake() {
        let needs = |said: &str| needs_others(said, "component lamp\nend\n");
        assert!(needs("warning[x]: y\nerror[no-reference]: this network has none\n"));
        assert!(needs("error[unknown-name]: nothing is called `heat` here"));
        assert!(!needs("error[unknown-section]: `jointz` is not a section"));
        assert!(!needs("it did not end within 20 s"));
        assert!(!needs("error[unit-mismatch]: a\nerror[no-reference]: b"));
        // Only a part with open ports may find no start, and only if it is the one that runs.
        let start = "error[no-start]: no consistent values were found to start from";
        assert!(!needs(start));
        let (whole, part) = ("component lamp\nend\n", "component wire\n    nodes\n    end\nend\n");
        assert!(needs_others(start, part));
        assert!(needs_others(start, &format!("% A wire\n{part}{whole}")));
        assert!(!needs_others(start, &format!("{whole}{part}")));
    }

    #[test]
    fn models_have_the_name_of_their_component() {
        assert_eq!(name("import a.b;\ncomponent pump < c.d\nend"), Some("pump"));
        assert_eq!(name("mechanism arm(Hidden = true)\nend"), Some("arm"));
        assert_eq!(name("domain heat\nend"), None);
    }
}
