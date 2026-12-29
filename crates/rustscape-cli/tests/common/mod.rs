//! Helpers for tests that run the command.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

pub const RC: &str = "component rc
  parameters
    R = {1, 'kOhm'};
  end
  variables
    v = {value = {1, 'V'}, priority = priority.high};
    i = {0, 'mA'};
  end
  equations
    v == R*i;
    {1, 'uF'}*der(v) == -i;
  end
end
";

/// The repository.
pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// A directory that is removed at the end of a test.
pub struct Directory(pub PathBuf);

impl Directory {
    pub fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("cli-{}-{number}", std::process::id());
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// With some files.
    pub fn with(files: &[(&str, &str)]) -> Self {
        let directory = Self::new();
        for (name, text) in files {
            directory.write(name, text);
        }
        directory
    }

    pub fn write(&self, name: &str, contents: impl AsRef<[u8]>) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }

    pub fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap()
    }

    pub fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rustscape"));
        command.current_dir(&self.0);
        command
    }

    /// Runs the command here.
    pub fn run<S: AsRef<OsStr>>(&self, arguments: &[S]) -> Done {
        Done::from(self.command().args(arguments).output().unwrap())
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// How the command ended and what it wrote.
#[derive(Debug)]
pub struct Done {
    pub code: Option<i32>,
    pub output: String,
    pub errors: String,
}

impl From<Output> for Done {
    fn from(output: Output) -> Self {
        Self {
            code: output.status.code(),
            output: String::from_utf8(output.stdout).unwrap(),
            errors: String::from_utf8(output.stderr).unwrap(),
        }
    }
}

impl Done {
    /// Checks the exit code.
    #[track_caller]
    pub fn with(self, code: i32) -> Self {
        assert_eq!(self.code, Some(code), "{self:?}");
        self
    }

    /// The last value of a column of CSV on standard output.
    #[track_caller]
    pub fn last(&self, title: &str) -> f64 {
        let mut lines = self.output.lines();
        let titles: Vec<&str> = lines.next().unwrap().split(',').collect();
        let place = titles.iter().position(|other| *other == title);
        let place = place.unwrap_or_else(|| panic!("no `{title}` in {titles:?}"));
        lines.next_back().unwrap().split(',').nth(place).unwrap().parse().unwrap()
    }
}

/// Runs the commands of a page of the guide in a folder, with its models `here`. With
/// `UPDATE_GUIDE=1`, it writes what they print into the page.
pub fn check_page(name: &str, least: usize, here: &Directory, folder: &Path) {
    let path = repository().join("docs").join(name);
    let page = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    let mut written = String::new();
    let (mut commands, mut model) = (0, "");
    for (index, part) in page.split("```").enumerate() {
        if index > 0 {
            written.push_str("```");
        }
        if let Some(text) = part.strip_prefix("scape\n") {
            model = text.strip_prefix("component ").unwrap().lines().next().unwrap();
            here.write(&format!("{model}.scape"), text);
        }
        // A module in Verilog-A, and a netlist whose first line is its name.
        if let Some(text) = part.strip_prefix("verilog\n").filter(|own| own.contains("\nmodule ")) {
            let name = text.split("\nmodule ").nth(1).unwrap().split('(').next().unwrap();
            here.write(&format!("{name}.va"), text);
        }
        if let Some((name, _)) = part.strip_prefix("spice\n* ").and_then(|own| own.split_once('\n'))
            && Path::new(name).extension().is_some_and(|own| own == "cir")
        {
            here.write(name, &part["spice\n".len()..]);
        }
        // The tests of the model before them.
        if let Some(tests) = part.strip_prefix("toml\n").filter(|own| own.contains("[[test]]")) {
            here.write(&format!("{model}.test.toml"), tests);
        }
        if let Some(table) = part.strip_prefix("csv\n") {
            here.write("measured.csv", table);
        }
        if let Some(problem) = part.strip_prefix("json\n").filter(|own| own.contains("\"vary\"")) {
            here.write("problem.json", problem);
        }
        if let Some(text) = part.strip_prefix("console\n$ rustscape ") {
            let command = text.lines().next().unwrap();
            let arguments: Vec<&str> = command
                .split('"')
                .enumerate()
                .flat_map(|(position, own)| match position % 2 {
                    0 => own.split_whitespace().collect(),
                    _ => vec![own],
                })
                .collect();
            let mut run = here.command();
            let done = Done::from(run.current_dir(folder).args(&arguments).output().unwrap());
            let output = format!("{}{}", done.output, done.errors);
            assert!(!output.contains("error["), "{command}\n{output}");
            written += &["console\n$ rustscape ", command, "\n", &output].concat();
            commands += 1;
        } else {
            written.push_str(part);
        }
    }
    assert!(commands >= least);
    if std::env::var_os("UPDATE_GUIDE").is_some() {
        std::fs::write(&path, &written).unwrap();
        return;
    }
    // Other processors may round the last digits in another way.
    let (found, shown) = (words(&written), words(&page));
    assert_eq!(found.len(), shown.len(), "{written}");
    for (found, shown) in found.iter().zip(&shown) {
        match (found.parse::<f64>(), shown.parse::<f64>()) {
            (Ok(a), Ok(b)) => assert!((a - b).abs() <= 1e-9 + 1e-5 * b.abs(), "{a} is not {b}"),
            _ => assert_eq!(found, shown),
        }
    }
}

fn words(text: &str) -> Vec<&str> {
    text.split([' ', ',', '\n']).filter(|word| !word.is_empty()).collect()
}
