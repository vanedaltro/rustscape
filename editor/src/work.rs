//! A model with everything that belongs to it in the window, as it is kept in a
//! browser, put into a link, and read from files.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::document::File;
use crate::save::Given;
use crate::zip;

/// The model that a visitor sees first, how long it runs and what it shows.
pub const FIRST: &str = include_str!("../../docs/examples/motor.scape");
pub const STOP: &str = "0.5 s";
pub const SHOWN: [&str; 2] = ["rotor.w", "winding.i"];

/// Settings of a run by their names on the command line. Those that are not
/// here are as usual.
pub type Settings = BTreeMap<String, String>;

/// A model that is open or can be opened.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    /// The first one runs.
    pub files: Vec<File>,
    pub settings: Settings,
    /// The variables to show after a run, or none if nobody has said which.
    pub show: Vec<String>,
    /// Whether nothing was changed since it was opened or saved.
    pub saved: bool,
}

impl Default for File {
    fn default() -> Self {
        Self::new("")
    }
}

impl Work {
    /// A model of one file with the time at which it ends.
    pub fn one(text: &str, stop: &str, show: &[String]) -> Self {
        let mut settings = Settings::new();
        let stop = if stop.is_empty() { stop_of(text) } else { stop };
        settings.insert("stop".to_owned(), stop.to_owned());
        Self { files: vec![File::new(text)], settings, show: show.to_vec(), saved: true }
    }

    /// The model that a visitor sees first.
    pub fn first() -> Self {
        Self::one(FIRST, STOP, &SHOWN.map(str::to_owned))
    }

    /// Reads what [`Self::text`] made. Something else is no work.
    pub fn read(text: &str) -> Option<Self> {
        serde_json::from_str::<Self>(text).ok().filter(|own| !own.files.is_empty())
    }

    /// The form in which it is kept.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// What a link has. The page that runs models reads the same links.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn plan(&self) -> String {
        let (model, others) = (&self.files[0], &self.files[1..]);
        let mut plan = Plan {
            text: model.text.clone(),
            stop: String::new(),
            files: others.iter().map(|own| (own.path.clone(), own.text.clone())).collect(),
            more: self.settings.clone(),
            show: self.show.clone(),
            ..Plan::default()
        };
        let mut take = |name: &str| plan.more.remove(name).unwrap_or_default();
        (plan.stop, plan.rtol, plan.every) = (take("stop"), take("rtol"), take("interval"));
        if plan.rtol.is_empty() {
            USUAL.clone_into(&mut plan.rtol);
        }
        serde_json::to_string(&plan).unwrap_or_default()
    }

    /// The model of a link.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn linked(plan: &str) -> Option<Self> {
        let Plan { text, stop, rtol, every, show, files, more } =
            serde_json::from_str(plan).ok()?;
        let mut settings = more;
        let given = [("stop", stop), ("rtol", rtol), ("interval", every)];
        let given = given.into_iter().filter(|(_, own)| !own.is_empty() && own != USUAL);
        settings.extend(given.map(|(name, own)| (name.to_owned(), own)));
        let mut all = vec![File::new(text)];
        all.extend(files.into_iter().map(|(path, text)| File { path, text }));
        Some(Self { files: all, settings, show, saved: true })
    }

    /// The name and the contents of a file with all of it.
    pub fn packed(files: &[File]) -> Option<(String, &'static str, Vec<u8>)> {
        let name = files[0].name();
        let last = name.rsplit('.').next().unwrap_or("model");
        if let [one] = files {
            return Some((format!("{last}.scape"), "text/plain", one.text.clone().into_bytes()));
        }
        let all = files.iter().map(|own| (&*own.path, own.text.as_bytes()));
        Some((format!("{last}.zip"), "application/zip", zip::write(all)?))
    }

    /// Reads files that somebody has given: models, and zip files with models.
    ///
    /// The error is why this is not possible, in words.
    pub fn given(given: Given) -> Result<Self, String> {
        let mut files: Vec<File> = Vec::new();
        for (name, bytes) in given {
            let is_zip = bytes.starts_with(b"PK");
            let inside = if is_zip {
                let is_model = |own: &str| is_model(own) && !own.starts_with("__MACOSX/");
                zip::read(&bytes, is_model)
                    .ok_or_else(|| format!("{name} is damaged, or has more than a model"))?
            } else if is_model(&name) {
                vec![(String::new(), bytes)]
            } else {
                return Err(format!("{name} is no model. Its name should end in .scape or .zip"));
            };
            if inside.is_empty() {
                return Err(format!("{name} has no file whose name ends in .scape"));
            }
            for (path, bytes) in inside {
                let text = String::from_utf8(bytes).map_err(|_| format!("{name} is no text"))?;
                let mut file = File::new(text.replace("\r\n", "\n"));
                // Folders belong to the names of components.
                if let Some((folder, _)) = path.rsplit_once('/') {
                    file.path = format!("{folder}/{}", file.path);
                }
                if let Some(old) = files.iter().find(|own| own.path == file.path) {
                    return Err(format!("Two of these files define {}", old.name()));
                }
                files.push(file);
            }
        }
        // The model that runs is the one that no other one uses.
        let is_used = |own: &File| {
            let others = files.iter().filter(|other| other.path != own.path);
            others.into_iter().any(|other| mentions(&other.text, &own.name()))
        };
        let first = files.iter().position(|own| !is_used(own)).unwrap_or(0);
        let first = files.remove(first);
        files.insert(0, first);
        let settings = Self::one(&files[0].text, "", &[]).settings;
        Ok(Self { files, settings, saved: true, show: Vec::new() })
    }
}

fn is_model(name: &str) -> bool {
    std::path::Path::new(name).extension().is_some_and(|own| own == "scape")
}

/// When a run of a text ends, if its comment says that, or as on the command line.
fn stop_of(text: &str) -> &str {
    let said = text.lines().find_map(|own| own.trim_start().strip_prefix("% Run:"));
    said.map_or("10 s", str::trim)
}

/// Whether a text has a name outside of comments.
fn mentions(text: &str, name: &str) -> bool {
    let is_part = |letter: char| letter.is_alphanumeric() || letter == '_';
    let code = text.lines().map(|line| line.split('%').next().unwrap_or_default());
    code.into_iter().any(|line| {
        line.match_indices(name).any(|(at, _)| {
            !line[..at].ends_with(is_part) && !line[at + name.len()..].starts_with(is_part)
        })
    })
}

/// The usual tolerance, which the page that runs models writes into its links.
#[cfg(any(test, target_family = "wasm"))]
const USUAL: &str = "1e-6";

/// A model in a link, see `site/run/link.js`.
#[cfg(any(test, target_family = "wasm"))]
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Plan {
    text: String,
    stop: String,
    rtol: String,
    every: String,
    show: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    files: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    more: Settings,
}

/// A model of the site to begin with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Example {
    pub title: String,
    pub stop: String,
    pub show: Vec<String>,
    pub text: String,
}

/// Examples of one field.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Group {
    pub name: String,
    pub examples: Vec<Example>,
}

/// All examples, as `cargo xtask site` writes them for its pages.
#[cfg(any(test, target_family = "wasm"))]
#[derive(Deserialize)]
struct Examples {
    groups: Vec<Group>,
}

/// Reads the examples of the site.
#[cfg(any(test, target_family = "wasm"))]
pub fn examples(text: &str) -> Result<Vec<Group>, String> {
    let own: Examples = serde_json::from_str(text)
        .map_err(|problem| format!("The examples could not be read: {problem}"))?;
    Ok(own.groups)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: [&str; 2] = [
        "component gear % not motor\nend\n",
        "component motor\n components\n  g = gear;\n end\nend\n",
    ];

    fn given(all: &[(&str, &str)]) -> Result<Work, String> {
        let own = all.iter().map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec()));
        Work::given(own.collect())
    }

    #[test]
    fn a_project_is_the_same_after_it_was_saved() {
        // The browser gives files in no certain order.
        let own = given(&[("gear.scape", TWO[0]), ("m.scape", TWO[1])]).unwrap();
        assert_eq!(own.settings["stop"], "10 s");
        assert_eq!(stop_of("component a\n  % Run: 2 ms\nend\n"), "2 ms");
        let paths: Vec<&str> = own.files.iter().map(|own| &*own.path).collect();
        assert_eq!(paths, ["motor.scape", "gear.scape"]);
        let (name, _, bytes) = Work::packed(&own.files).unwrap();
        assert_eq!(name, "motor.zip");
        assert_eq!(Work::given(vec![(name, bytes)]).unwrap(), own);
        let (name, _, bytes) = Work::packed(&own.files[1..]).unwrap();
        assert_eq!((&*name, &*bytes), ("gear.scape", TWO[0].as_bytes()));
        // Folders stay a part of the names.
        let mut own = own;
        own.files[1].path = "parts/gear.scape".to_owned();
        let (name, _, bytes) = Work::packed(&own.files).unwrap();
        assert_eq!(Work::given(vec![(name, bytes)]).unwrap().files[1].name(), "parts.gear");
    }

    #[test]
    fn other_files_are_refused_with_a_reason() {
        let why = |all: &[(&str, &str)]| given(all).unwrap_err();
        assert!(why(&[("a.txt", "x")]).contains(".scape"));
        assert!(why(&[("a.zip", "PK\x03\x04")]).contains("damaged"));
        assert!(why(&[("a.scape", TWO[0]), ("b.scape", TWO[0])]).contains("define gear"));
        let empty = zip::write([("readme", &b"x"[..])]).unwrap();
        assert!(Work::given(vec![("a.zip".into(), empty)]).unwrap_err().contains("no file"));
        assert!(Work::given(vec![("a.scape".into(), vec![0xff])]).unwrap_err().contains("text"));
    }

    #[test]
    fn work_is_kept_and_linked_without_a_loss() {
        let mut own = given(&[("gear.scape", TWO[0]), ("motor.scape", TWO[1])]).unwrap();
        for (name, value) in [("stop", "2 s"), ("method", "bdf2"), ("interval", "1 ms")] {
            own.settings.insert(name.to_owned(), value.to_owned());
        }
        own.show = vec!["g.w".to_owned()];
        assert_eq!(Work::read(&own.text()).as_ref(), Some(&own));
        assert_eq!(Work::linked(&own.plan()).as_ref(), Some(&own));
        assert_eq!(Work::read("{}"), None);
        assert_eq!(Work::read(r#"{"files":[],"settings":{},"show":[],"saved":true}"#), None);
        // A link of the page that runs models.
        let plan = r#"{"text":"component a\nend\n","stop":"10 s","rtol":"1e-6","every":"","set":"","show":[]}"#;
        assert_eq!(Work::linked(plan).unwrap(), Work::one("component a\nend\n", "", &[]));
    }

    #[test]
    fn examples_of_the_site_are_read() {
        let text = r#"{"groups": [{"name": "Cars", "examples": [{"title": "A clutch", "file":
            "a.scape", "stop": "1 s", "show": ["w"], "text": "component a\nend\n"}]}]}"#;
        let all = examples(text).unwrap();
        assert_eq!((&*all[0].name, &*all[0].examples[0].title), ("Cars", "A clutch"));
        assert!(examples("{}").unwrap_err().contains("could not be read"));
    }
}
