//! A model with everything that belongs to it in the window, as it is kept in a
//! browser, put into a link, and read from files.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::document::{File, LARGEST, Shape, Shapes, TESTS, end, is_shape, is_stored, plain};
use crate::fit::{is_meant, is_table};
use crate::save::Given;
use crate::scape;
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
    /// The CAD files that the texts name. They are kept apart from the rest.
    #[serde(skip)]
    pub shapes: Shapes,
    /// Those that the browser had no longer, with what would find them.
    #[serde(skip)]
    pub lost: Ids,
    /// Measurements that came with the model. They are kept nowhere.
    #[serde(skip)]
    pub tables: Given,
}

/// What somebody has given to be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    Work(Work),
    /// Nothing but CAD files, which no text names yet.
    Shapes(Shapes),
    /// Nothing but a question about the best design of the model that is open.
    Question(String),
    /// Tests for the model that is open, with their stored curves.
    Tests(Vec<File>),
    /// Tables with measurements, and a question about them if there is one.
    Fit(Option<String>, Given),
}

/// Names of CAD files with what finds their contents in the storage of a browser.
pub type Ids = BTreeMap<String, String>;

/// How a model is kept: with all its texts, and with the names of its CAD files.
#[cfg(any(test, target_family = "wasm"))]
#[derive(Default, Serialize, Deserialize)]
struct Stored {
    #[serde(flatten)]
    work: Work,
    /// The page reads this too, see `web/page.js`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    shapes: Ids,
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
        Self {
            files: vec![File::new(text)],
            settings,
            show: show.to_vec(),
            saved: true,
            shapes: Shapes::default(),
            lost: Ids::new(),
            tables: Given::new(),
        }
    }

    /// The model that a visitor sees first.
    pub fn first() -> Self {
        Self::one(FIRST, STOP, &SHOWN.map(str::to_owned))
    }

    /// Reads what [`Self::text`] made. Something else is no work. `find` gets the
    /// content of a CAD file.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn read(text: &str, mut find: impl FnMut(&str) -> Option<Vec<u8>>) -> Option<Self> {
        let Stored { mut work, shapes } = serde_json::from_str(text).ok()?;
        for (path, id) in shapes {
            match find(&id).map(Shape::new).filter(|own| own.id() == id) {
                Some(own) => work.shapes.insert(path, own),
                None => drop(work.lost.insert(path, id)),
            }
        }
        (!work.files.is_empty()).then_some(work)
    }

    /// What finds the CAD files of a work that is kept.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn ids(text: &str) -> Vec<String> {
        let own = serde_json::from_str::<Stored>(text).unwrap_or_default();
        own.shapes.into_values().collect()
    }

    /// The form in which it is kept.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn text(&self) -> String {
        let ids = self.shapes.iter().map(|(path, own)| (path.to_owned(), own.id().to_owned()));
        // One that is lost may be there again, such as after an error of the storage.
        let shapes = self.lost.clone().into_iter().chain(ids).collect();
        let own = Stored { work: self.clone(), shapes };
        serde_json::to_string(&own).unwrap_or_default()
    }

    /// The models of the files. The others have tests.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn models(&self) -> impl Iterator<Item = &File> {
        self.files.iter().filter(|own| own.is_model())
    }

    /// What a link has. It cannot carry CAD files, tests are nothing that the page for runs
    /// can use, and what somebody asks about their
    /// measurements stays with them. The page that runs models reads the same links.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn plan(&self) -> String {
        let (model, others) = (&self.files[0], self.models().skip(1));
        let mut plan = Plan {
            text: model.text.clone(),
            stop: String::new(),
            files: others.map(|own| (own.path.clone(), own.text.clone())).collect(),
            more: self.settings.clone(),
            show: self.show.clone(),
            ..Plan::default()
        };
        plan.more.remove(crate::fit::KEY);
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
        let Plan { text, stop, rtol, every, set, show, files, more } =
            serde_json::from_str(plan).ok()?;
        let mut settings = more;
        let stop = if stop.is_empty() { stop_of(&text).to_owned() } else { stop };
        // The editor has no place for values besides the text. Its window says so.
        settings
            .extend(Some(set).filter(|own| !own.trim().is_empty()).map(|own| (SET.into(), own)));
        let given = [("stop", stop), ("rtol", rtol), ("interval", every)];
        let given = given.into_iter().filter(|(_, own)| !own.is_empty() && own != USUAL);
        settings.extend(given.map(|(name, own)| (name.to_owned(), own)));
        let mut all = vec![File::new(text)];
        all.extend(files.into_iter().map(|(path, text)| File { path, text }));
        Some(Self {
            files: all,
            settings,
            show,
            saved: true,
            shapes: Shapes::default(),
            lost: Ids::new(),
            tables: Given::new(),
        })
    }

    /// The name and the contents of a file with all of it. The questions are that about the
    /// best design and that about measurements, or empty.
    pub fn packed(
        files: &[File],
        shapes: &Shapes,
        [question, fit]: [&str; 2],
    ) -> Option<(String, &'static str, Vec<u8>)> {
        let name = files[0].name();
        let last = name.rsplit('.').next().unwrap_or("model");
        if let [one] = files
            && shapes.is_empty()
            && question.is_empty()
            && fit.is_empty()
        {
            return Some((format!("{last}.scape"), "text/plain", one.text.clone().into_bytes()));
        }
        let texts = files.iter().map(|own| (&*own.path, own.text.as_bytes()));
        let shapes = shapes.iter().map(|(path, own)| (path, &**own.bytes()));
        let name = format!("{last}.json");
        let question = (!question.is_empty()).then_some((&*name, question.as_bytes()));
        let own = format!("{last}-fit.json");
        let fit = (!fit.is_empty()).then_some((&*own, fit.as_bytes()));
        let all = texts.chain(shapes).chain(question).chain(fit);
        Some((format!("{last}.zip"), "application/zip", zip::write(all)?))
    }

    /// Reads files that somebody has given: models with their tests, CAD files, questions about the best
    /// design and about measurements with their tables, and zip files with all of them.
    ///
    /// The error is why this is not possible, in words.
    pub fn given(given: Given) -> Result<Opened, String> {
        let mut files: Vec<File> = Vec::new();
        let mut shapes = Shapes::default();
        let (mut question, mut fit, mut tables) = (None, None, Given::new());
        let mut tests: Vec<File> = Vec::new();
        for (name, bytes) in given {
            let is_zip = bytes.starts_with(b"PK");
            let inside = unpacked(&name, bytes)?;
            for (path, bytes) in inside {
                if is_shape(&path) {
                    if shapes.get(&path).is_some() {
                        return Err(format!("Two of these files have the name {path}"));
                    }
                    shapes.insert(path, Shape::new(bytes));
                    continue;
                }
                if is_table(&path) && !is_stored(&path) {
                    tables.push((path, bytes));
                    continue;
                }
                let is_fit = is_question(&path) && is_meant(&bytes);
                let text = String::from_utf8(bytes).map_err(|_| format!("{name} is no text"))?;
                if is_question(&path) {
                    let (own, read) = if is_fit {
                        (&mut fit, crate::fit::is_question(&text))
                    } else {
                        (&mut question, crate::design::is_question(&text))
                    };
                    match read {
                        Err(why) if is_zip => return Err(format!("{path} in {name}: {why}")),
                        Err(why) => return Err(format!("{name}: {why}")),
                        Ok(()) if own.is_some() => {
                            return Err("Two of these files have a question".to_owned());
                        }
                        Ok(()) => *own = Some(text),
                    }
                    continue;
                }
                // Some programs begin a text with a mark that nobody sees.
                let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
                if is_test(&path) {
                    add_test(&mut tests, File { path, text })?;
                    continue;
                }
                let mut file = File::new(text);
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
        if shapes.size() > LARGEST {
            return Err(too_large(&shapes));
        }
        if files.is_empty() && !tests.is_empty() {
            let is_all = shapes.is_empty() && tables.is_empty() && question.or(fit).is_none();
            let why = || "Open tests alone, or together with their model".to_owned();
            return is_all.then_some(Opened::Tests(tests)).ok_or_else(why);
        }
        if files.is_empty() && (fit.is_some() || !tables.is_empty()) {
            if !shapes.is_empty() || question.is_some() {
                let text = "Open tables with measurements alone, or together with a model";
                return Err(text.to_owned());
            }
            return Ok(Opened::Fit(fit, tables));
        }
        if files.is_empty()
            && shapes.is_empty()
            && let Some(own) = question
        {
            return Ok(Opened::Question(own));
        }
        if files.is_empty() {
            // No text names them yet, so they can have names that a text can have.
            let mut named = Shapes::default();
            shapes.iter().for_each(|(path, own)| named.insert(plain(path), own.clone()));
            return Ok(Opened::Shapes(named));
        }
        // The model that runs is the one that no other one uses.
        let is_used = |own: &File| {
            let others = files.iter().filter(|other| other.path != own.path);
            others.into_iter().any(|other| uses(&other.text, &own.name()))
        };
        let runs = |own: &File| scape::runs(&own.text);
        let first = files.iter().position(|own| runs(own) && !is_used(own));
        let first = first.or_else(|| files.iter().position(runs)).unwrap_or(0);
        let first = files.remove(first);
        files.insert(0, first);
        files.extend(tests);
        let mut settings = Self::one(&files[0].text, "", &[]).settings;
        settings.extend(question.map(|own| (crate::design::KEY.to_owned(), own)));
        settings.extend(fit.map(|own| (crate::fit::KEY.to_owned(), own)));
        Ok(Opened::Work(Self {
            files,
            settings,
            saved: true,
            show: Vec::new(),
            shapes,
            lost: Ids::new(),
            tables,
        }))
    }
}

fn add_test(tests: &mut Vec<File>, new: File) -> Result<(), String> {
    if tests.iter().any(|own| own.path == new.path) {
        return Err(format!("Two of these files have the name {}", new.path));
    }
    tests.push(new);
    Ok(())
}

/// The files in one that somebody has given, which is one itself or a zip file.
fn unpacked(name: &str, bytes: Vec<u8>) -> Result<Given, String> {
    let inside = if bytes.starts_with(b"PK") {
        let is_wanted = |own: &str| {
            (is_model(own) || is_shape(own) || is_question(own) || is_table(own) || is_test(own))
                && !own.starts_with("__MACOSX/")
        };
        let mut inside = zip::read(&bytes, is_wanted)
            .ok_or_else(|| format!("{name} is damaged, or has more than a model"))?;
        // Folders have such files for many programs.
        let is_fit = |own: &(String, Vec<u8>)| is_question(&own.0) && is_meant(&own.1);
        let has_fit = inside.iter().any(is_fit);
        inside.retain(|own| {
            is_test(&own.0)
                || is_table(&own.0) && has_fit
                || !is_table(&own.0) && !is_question(&own.0)
                || is_question(&own.0) && (is_fit(own) || crate::design::is_meant(&own.1))
        });
        inside
    } else if is_model(name) {
        vec![(String::new(), bytes)]
    } else if is_shape(name) {
        vec![(plain(name), bytes)]
    } else if is_question(name) || is_table(name) || is_test(name) {
        vec![(name.to_owned(), bytes)]
    } else {
        return Err(format!(
            "{name} is no model, no CAD file and no table. The editor reads .scape, .zip, \
             .json, .step, .stp, .stl, .obj, .gltf, .glb, .csv, .tsv, .txt, .dat, .asc and \
             .test.toml"
        ));
    };
    let inside = without_folder(inside);
    if inside.is_empty() {
        return Err(format!(
            "{name} has no file whose name ends in .scape, no CAD file, and no table with a \
             question about it"
        ));
    }
    Ok(inside)
}

/// Why the editor does not take so many bytes.
pub fn too_large(shapes: &Shapes) -> String {
    let (size, most) = (shapes.size().div_ceil(1 << 20), LARGEST >> 20);
    format!("The CAD files have {size} MB, and the editor takes {most} MB for a model")
}

fn is_model(name: &str) -> bool {
    end(name) == "scape"
}

/// Whether a file has tests or their stored curves.
fn is_test(name: &str) -> bool {
    let is_below = name.split(['/', '\\']).all(|own| own != "..");
    is_below && (name.ends_with(TESTS) || is_stored(name))
}

/// Whether a file can have a question.
fn is_question(name: &str) -> bool {
    end(name) == "json"
}

/// When a run of a text ends, if its comment says that, or as on the command line.
fn stop_of(text: &str) -> &str {
    let said = text.lines().find_map(|own| own.trim_start().strip_prefix("% Run:"));
    said.map_or("10 s", str::trim)
}

/// Whether a text has parts of a component, or extends it. The same name can also
/// be that of a variable, which says nothing about files.
fn uses(text: &str, name: &str) -> bool {
    let mut is_inside = false;
    scape::without_comments(text).lines().map(str::trim_start).any(|line| {
        let word = line.split(|own: char| !is_part(own)).next().unwrap_or_default();
        if scape::SECTIONS.contains(&word) {
            is_inside = word == "components";
        }
        match line.split_once('<') {
            Some((_, base)) if word == "component" => has(base, name),
            _ => is_inside && line.split_once('=').is_some_and(|(_, own)| has(own, name)),
        }
    })
}

/// Whether a letter can be in a name.
fn is_part(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

/// Whether a full name stands somewhere in a line.
fn has(line: &str, name: &str) -> bool {
    line.match_indices(name).any(|(at, _)| {
        let before = |own: char| is_part(own) || own == '.';
        !line[..at].ends_with(before) && !line[at + name.len()..].starts_with(is_part)
    })
}

/// Files without the folder that all of them are in. Many programs put the folder
/// of a project around its files, and it is no part of the names then.
fn without_folder(mut files: Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)> {
    while let Some(folder) = files.first().and_then(|own| own.0.split_once('/')) {
        let folder = format!("{}/", folder.0);
        // The files say so if it is a part of their names.
        let name = format!("{}.", folder.trim_start_matches('+').trim_end_matches('/'));
        let is_name = |text: &[u8]| {
            let text = scape::without_comments(&String::from_utf8_lossy(text));
            let begins = |own: (&str, &str)| own.1.trim_start().starts_with(&name);
            text.lines().any(|own| own.split_once(['=', '<']).is_some_and(begins))
        };
        if !files.iter().all(|own| own.0.starts_with(&folder))
            || folder.starts_with('+')
            || files.iter().any(|own| is_model(&own.0) && is_name(&own.1))
        {
            break;
        }
        for own in &mut files {
            own.0.drain(..folder.len());
        }
    }
    files
}

/// The name among the settings of values that a link has beside its text.
pub const SET: &str = "set";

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
    /// Values of parameters, which only the page that runs models has.
    #[serde(skip_serializing_if = "String::is_empty")]
    set: String,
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
    /// Other models and CAD files that it needs, by their names.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

impl Example {
    /// The model with all its files, or why there is none, in words.
    pub fn work(&self) -> Result<Work, String> {
        let one = Work::one(&self.text, &self.stop, &self.show);
        if self.files.is_empty() {
            return Ok(one);
        }
        let bytes = |own: &String| own.clone().into_bytes();
        let mut given = vec![("model.scape".to_owned(), bytes(&self.text))];
        given.extend(self.files.iter().map(|(name, own)| (name.clone(), bytes(own))));
        match Work::given(given)? {
            Opened::Work(own) => Ok(Work { settings: one.settings, show: one.show, ..own }),
            _ => Err("This example has no model".to_owned()),
        }
    }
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

    fn work(given: Given) -> Result<Work, String> {
        match Work::given(given)? {
            Opened::Work(own) => Ok(own),
            own => panic!("{own:?}"),
        }
    }

    fn given(all: &[(&str, &str)]) -> Result<Work, String> {
        let own = all.iter().map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec()));
        work(own.collect())
    }

    fn read(text: &str) -> Option<Work> {
        Work::read(text, |_| None)
    }

    #[test]
    fn measurements_come_alone_or_with_a_model() {
        let fit = r#"{"trials": [{"file": "b.csv"}]}"#;
        let files = |all: &[(&str, &str)]| -> Given {
            all.iter().map(|own| (own.0.to_owned(), own.1.as_bytes().to_vec())).collect()
        };
        let own = Work::given(files(&[("b.csv", "t;x"), ("q.json", fit)])).unwrap();
        assert_eq!(own, Opened::Fit(Some(fit.to_owned()), files(&[("b.csv", "t;x")])));
        let model = ("a/a.scape", "component a\nend\n");
        let all = [model, ("a/b.csv", "t;x"), ("a/q.json", fit), ("a/other.json", "{}")];
        let zip = |all: &[(&str, &str)]| {
            zip::write(all.iter().map(|own| (own.0, own.1.as_bytes()))).unwrap()
        };
        let own = work(vec![("a.zip".to_owned(), zip(&all))]).unwrap();
        assert_eq!((&*own.settings[crate::fit::KEY], &*own.tables[0].0), (fit, "b.csv"));
        // A table that belongs to no question is one of the many files of a folder.
        let own = work(vec![("a.zip".to_owned(), zip(&all[..2]))]).unwrap();
        assert!(own.tables.is_empty() && !own.settings.contains_key(crate::fit::KEY));
        let own = files(&[("b.csv", "t;x"), ("c.stl", "solid")]);
        assert!(Work::given(own).unwrap_err().contains("alone"));
    }

    #[test]
    fn cad_files_belong_to_a_model() {
        let text = "mechanism a\n bodies\n  b = mesh('cad/b.stl', mass = {1, 'kg'});\n end\nend\n";
        let zip = zip::write([("x/a.scape", text.as_bytes()), ("x/cad/b.stl", b"solid")]).unwrap();
        let own = work(vec![("x.zip".into(), zip)]).unwrap();
        assert_eq!((own.files.len(), &*own.shapes.names()), (1, "cad/b.stl"));
        let (name, _, bytes) = Work::packed(&own.files, &own.shapes, ["", ""]).unwrap();
        assert_eq!((&*name, work(vec![(name.clone(), bytes)]).unwrap()), ("a.zip", own.clone()));
        // What is kept has only their names, and says which ones are lost.
        let kept = own.text();
        assert!(kept.len() < 1000);
        let id = Work::ids(&kept).pop().unwrap();
        let found = Work::read(&kept, |own| (own == id).then(|| b"solid".to_vec())).unwrap();
        assert_eq!(found, own);
        for other in [None, Some(b"other".to_vec())] {
            let found = Work::read(&kept, |_| other.clone()).unwrap();
            assert!(found.shapes.is_empty() && found.files == own.files);
            assert_eq!((found.lost["cad/b.stl"] == id, found.text()), (true, kept.clone()));
        }
        // Without a model they are only looked at.
        let alone = |name: &str| Work::given(vec![(name.into(), b"solid".to_vec())]).unwrap();
        let Opened::Shapes(own) = alone("it's #1.STL") else { panic!() };
        assert_eq!(own.names(), "it_s _1.STL");
        let large = vec![("a.stl".to_owned(), vec![0; LARGEST + 1])];
        assert!(Work::given(large).unwrap_err().contains("33 MB"));
    }

    #[test]
    fn a_project_is_the_same_after_it_was_saved() {
        // The browser gives files in no certain order.
        let own = given(&[("gear.scape", TWO[0]), ("m.scape", TWO[1])]).unwrap();
        assert_eq!(own.settings["stop"], "10 s");
        assert_eq!(stop_of("component a\n  % Run: 2 ms\nend\n"), "2 ms");
        let paths: Vec<&str> = own.files.iter().map(|own| &*own.path).collect();
        assert_eq!(paths, ["motor.scape", "gear.scape"]);
        let (name, _, bytes) = Work::packed(&own.files, &own.shapes, ["", ""]).unwrap();
        assert_eq!(name, "motor.zip");
        assert_eq!(work(vec![(name, bytes)]).unwrap(), own);
        let (name, _, bytes) = Work::packed(&own.files[1..], &own.shapes, ["", ""]).unwrap();
        assert_eq!((&*name, &*bytes), ("gear.scape", TWO[0].as_bytes()));
        // Folders stay a part of the names.
        let mut own = own;
        own.files[1].path = "parts/gear.scape".to_owned();
        let (name, _, bytes) = Work::packed(&own.files, &own.shapes, ["", ""]).unwrap();
        assert_eq!(work(vec![(name, bytes)]).unwrap().files[1].name(), "parts.gear");
    }

    #[test]
    fn tests_and_stored_curves_stay_with_their_model() {
        let files = |all: &[(&str, &str)]| -> Given {
            all.iter().map(|own| (own.0.to_owned(), own.1.as_bytes().to_vec())).collect()
        };
        let (path, curve) = ("shop/a.test.toml", "shop/a.test/x.csv");
        let test = "[[test]]\nname = 'x'\ncurves = ['y within 1']\n";
        let all =
            [(path, test), ("shop/a.scape", TWO[0]), (curve, "time [s]\n0\n"), ("shop/b.csv", "t")];
        let zip = zip::write(all.iter().map(|own| (own.0, own.1.as_bytes()))).unwrap();
        let own = work(vec![("shop.zip".to_owned(), zip)]).unwrap();
        let paths =
            |own: &Work| -> Vec<String> { own.files.iter().map(|own| own.path.clone()).collect() };
        assert_eq!(paths(&own), ["gear.scape", "a.test.toml", "a.test/x.csv"]);
        assert_eq!(own.tables, Given::new());
        let (name, _, bytes) = Work::packed(&own.files, &own.shapes, ["", ""]).unwrap();
        assert_eq!(
            (name.as_str(), work(vec![(name.clone(), bytes)]).unwrap()),
            ("gear.zip", own.clone())
        );
        assert_eq!(read(&own.text()), Some(own.clone()));
        assert_eq!(paths(&Work::linked(&own.plan()).unwrap()), ["gear.scape"]);
        // Without a model they are for the one that is open.
        let alone = Work::given(files(&[("a.test.toml", "stop = '1 s'\r\n")]));
        let wanted = File { path: "a.test.toml".to_owned(), text: "stop = '1 s'\n".to_owned() };
        assert_eq!(alone, Ok(Opened::Tests(vec![wanted])));
        let mixed = Work::given(files(&[("a.test.toml", ""), ("b.csv", "t;x")]));
        assert!(mixed.unwrap_err().contains("alone"));
        let twice = Work::given(files(&[("a.test.toml", ""), ("a.test.toml", "")]));
        assert!(twice.unwrap_err().contains("a.test.toml"));
    }

    #[test]
    fn a_question_belongs_to_its_model() {
        let question = "{\n  \"goals\": [\n    \"smallest x\"\n  ]\n}\n";
        let own = given(&[("a.scape", TWO[0])]).unwrap();
        let (name, _, bytes) = Work::packed(&own.files, &own.shapes, [question, ""]).unwrap();
        assert_eq!(name, "gear.zip");
        let mut wanted = own.clone();
        wanted.settings.insert(crate::design::KEY.to_owned(), question.to_owned());
        assert_eq!(work(vec![(name, bytes)]).unwrap(), wanted);
        assert_eq!(given(&[("q.json", question), ("a.scape", TWO[0])]).unwrap(), wanted);
        assert_eq!(read(&wanted.text()).as_ref(), Some(&wanted));
        assert_eq!(Work::linked(&wanted.plan()).as_ref(), Some(&wanted));
        let alone = Work::given(vec![("q.json".into(), question.into())]);
        assert_eq!(alone, Ok(Opened::Question(question.to_owned())));
        // Other files of this kind are left out of a folder, and refused alone.
        let zip = zip::write([("a.scape", TWO[0].as_bytes()), ("b.json", b"[3]")]).unwrap();
        assert_eq!(work(vec![("a.zip".into(), zip)]).unwrap(), own);
        assert!(given(&[("b.json", "[3]")]).unwrap_err().contains("no question"));
        let own = given(&[("a.scape", TWO[0])]).unwrap();
        let zipped = |all: &[(&str, &[u8])]| {
            Work::given(vec![("a.zip".into(), zip::write(all.iter().copied()).unwrap())])
        };
        let text = TWO[0].as_bytes();
        let others: [&[u8]; 3] = [b"\xff\xfe{", b"{}", b"{\"name\": \"x\"}"];
        for other in others {
            // They also do not decide about the folder of the model.
            let found = zipped(&[("x/a.scape", text), ("package.json", other)]);
            assert_eq!(found, Ok(Opened::Work(own.clone())));
            assert!(zipped(&[("package.json", other)]).unwrap_err().contains("no file"));
        }
        // A question with a mistake is not left out without a word.
        let wrong = b"{\"goals\": [], \"limit\": []}";
        let why = zipped(&[("a.scape", text), ("b.json", wrong)]).unwrap_err();
        assert!(why.contains("b.json") && why.contains("`limit`"), "{why}");
        assert!(given(&[("b.json", question), ("c.json", question)]).unwrap_err().contains("Two"));
    }

    #[test]
    fn other_files_are_refused_with_a_reason() {
        let why = |all: &[(&str, &str)]| given(all).unwrap_err();
        assert!(why(&[("a.doc", "x")]).contains(".scape"));
        assert!(why(&[("a.zip", "PK\x03\x04")]).contains("damaged"));
        assert!(why(&[("a.scape", TWO[0]), ("b.scape", TWO[0])]).contains("define gear"));
        let empty = zip::write([("readme", &b"x"[..])]).unwrap();
        assert!(Work::given(vec![("a.zip".into(), empty)]).unwrap_err().contains("no file"));
        assert!(Work::given(vec![("a.scape".into(), vec![0xff])]).unwrap_err().contains("text"));
    }

    #[test]
    fn the_model_that_runs_is_found_by_its_parts() {
        // Both others have a variable with the name of the model.
        let copy = "component my_gear\n variables\n  motor = 1;\n end\n equations\n  \
                    motor == motor;\n end\nend\n";
        let left = "component old\n variables\n  motor = 1;\n end\nend\n";
        let model = "component motor\n components\n  g(1) = my_gear(a = 1);\n end\nend\n";
        let helper = "function y = double(x)\n y = 2*x;\nend\n";
        let all = [("h.scape", helper), ("a.scape", copy), ("b.scape", model), ("c.scape", left)];
        assert_eq!(given(&all).unwrap().files[0].name(), "motor");
        let base = [("a.scape", "component a\nend\n"), ("b.scape", "component b < a\nend\n")];
        assert_eq!(given(&base).unwrap().files[0].name(), "b");
        assert_eq!(given(&all[..1]).unwrap().files[0].name(), "double");
        // Some programs for Windows begin a text with a mark.
        let marked = given(&[("a.scape", "\u{feff}component a\r\nend\r\n")]).unwrap();
        assert_eq!((&*marked.files[0].path, &*marked.files[0].text), ("a.scape", base[0].1));
    }

    #[test]
    fn the_folder_around_a_project_is_no_part_of_its_names() {
        let names = |files: &[(&str, &str)]| {
            let zip = zip::write(files.iter().map(|own| (own.0, own.1.as_bytes()))).unwrap();
            let own = work(vec![("a.zip".into(), zip)]).unwrap();
            own.files.iter().map(File::name).collect::<Vec<_>>()
        };
        let both = [("drive/gear.scape", TWO[0]), ("drive/motor.scape", TWO[1])];
        assert_eq!(names(&both), ["motor", "gear"]);
        let part = TWO[1].replace("= gear", "= parts.gear");
        let inner = [("drive/parts/gear.scape", TWO[0]), ("drive/motor.scape", &part)];
        assert_eq!(names(&inner), ["motor", "parts.gear"]);
        let full = TWO[1].replace("= gear", "= drive.gear");
        assert_eq!(names(&[both[0], ("drive/motor.scape", &full)]), ["drive.motor", "drive.gear"]);
        assert_eq!(names(&[("+drive/gear.scape", TWO[0])]), ["drive.gear"]);
    }

    #[test]
    fn values_beside_the_text_of_a_link_are_not_forgotten() {
        let own = Work::linked(r#"{"text":"component a\n% Run: 3 s\nend\n","set":"R = 5 Ohm"}"#);
        let own = own.unwrap();
        assert_eq!((&*own.settings[SET], &*own.settings["stop"]), ("R = 5 Ohm", "3 s"));
    }

    #[test]
    fn work_is_kept_and_linked_without_a_loss() {
        let mut own = given(&[("gear.scape", TWO[0]), ("motor.scape", TWO[1])]).unwrap();
        for (name, value) in [("stop", "2 s"), ("method", "bdf2"), ("interval", "1 ms")] {
            own.settings.insert(name.to_owned(), value.to_owned());
        }
        own.show = vec!["g.w".to_owned()];
        assert_eq!(read(&own.text()).as_ref(), Some(&own));
        assert_eq!(Work::linked(&own.plan()).as_ref(), Some(&own));
        assert_eq!(read("{}"), None);
        assert_eq!(read(r#"{"files":[],"settings":{},"show":[],"saved":true}"#), None);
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
