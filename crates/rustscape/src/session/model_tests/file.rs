//! Files with tests.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::super::question::{case_texts, similar, tidy};
use super::super::{Error, Outcome, method, seconds};
use crate::packages::{TomlItem, TomlValue};
use crate::solver::Method;
use crate::{Diagnostic, Origin};

/// The end of the name of every file with tests.
pub const ENDING: &str = ".test.toml";

/// A text of a file and where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TestText {
    /// The text.
    pub text: String,
    /// The line, counted from one.
    pub line: u32,
    /// The column, counted in characters from one.
    pub column: u32,
}

/// A situation of a test.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TestCase {
    /// Its name.
    pub name: String,
    /// Parameters and inputs with the texts of their values.
    pub values: Vec<(String, String)>,
    /// The text of the file.
    pub place: TestText,
}

/// How a test runs. What is `None` is as for `rustscape run`.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct TestSettings {
    /// The component, or `None` for the one that the file is named after.
    pub component: Option<TestText>,
    /// How long each run is, in seconds.
    pub stop: Option<f64>,
    /// The time between two recorded values, in seconds, or `None` for 200 of
    /// them.
    pub interval: Option<f64>,
    /// Error allowed relative to the value of a variable.
    pub rtol: Option<f64>,
    /// Error allowed relative to the typical size of a variable.
    pub atol: Option<f64>,
    /// Longest step of the solver, in seconds.
    pub max_step: Option<f64>,
    /// The integration method.
    pub method: Option<Method>,
    /// Values of parameters for all cases, such as `R = 2 Ohm`.
    pub set: Vec<TestText>,
}

/// One test of a file.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct ModelTest {
    /// Its name, which no other test of the file has.
    pub name: String,
    /// The line of its name.
    pub line: u32,
    /// The column of its name.
    pub column: u32,
    /// How it runs, with what the file says for all tests.
    pub settings: TestSettings,
    /// The cases, or none for one run with the values of the model.
    pub cases: Vec<TestCase>,
    /// What must hold, such as `max(T) <= 80 degC`.
    pub limits: Vec<TestText>,
    /// Variables that must stay near stored curves, such as
    /// `motor.w within 0.1 rad/s and 1 ms`.
    pub curves: Vec<TestText>,
    /// The code of the error that must happen.
    pub error: Option<TestText>,
    /// What this error must say, among other things.
    pub message: Option<TestText>,
}

impl ModelTest {
    /// The keys that only a test has.
    pub const KEYS: &'static [&'static str] = &TEST_KEYS;
    /// The keys that say how a test runs, in a test or for all of them.
    pub const SETTINGS: &'static [&'static str] = &SETTING_KEYS;
}

/// The tests of a model, from a file such as `motor.test.toml` beside
/// `motor.scape`. `docs/model-tests.md` describes the file.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct ModelTests {
    /// The file.
    pub path: PathBuf,
    /// The tests in the order of the file.
    pub tests: Vec<ModelTest>,
    /// The directory in which the names of components begin, if the file says so.
    pub models: Option<TestText>,
    /// More files and directories with components.
    pub libraries: Vec<TestText>,
    /// Files in Verilog-A whose modules the models use.
    pub verilog: Vec<TestText>,
    /// The text, for the lines in messages.
    text: String,
}

/// A name for the file of a stored curve: small letters and digits with `-`
/// between them.
pub(super) fn plain(name: &str) -> String {
    let letters = name.chars().flat_map(char::to_lowercase);
    let letters: String = letters.map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let words: Vec<&str> = letters.split('-').filter(|word| !word.is_empty()).collect();
    words.join("-")
}

/// Reads a file and collects its mistakes.
struct Reader<'t> {
    file: String,
    text: &'t str,
    errors: Vec<Diagnostic>,
}

const FILE_KEYS: [&str; 3] = ["models", "library", "verilog"];
const SETTING_KEYS: [&str; 8] =
    ["component", "stop", "interval", "rtol", "atol", "max-step", "method", "set"];
const TEST_KEYS: [&str; 6] = ["name", "cases", "limits", "curves", "error", "message"];

impl Reader<'_> {
    fn wrong(&mut self, item: &TomlItem, text: impl Into<String>) {
        self.add(item, Diagnostic::error("invalid-test", text));
    }

    fn add(&mut self, item: &TomlItem, error: Diagnostic) {
        self.errors.push(placed(&self.file, self.text, (item.line, item.column), error));
    }

    /// Says which names have a meaning.
    fn unknown(&mut self, name: &TomlItem, known: &[&[&str]]) {
        let own = name.text().unwrap_or_default();
        let known: Vec<&str> = known.concat();
        let text = format!("`{own}` has no meaning here");
        let error = Diagnostic::error("invalid-test", text);
        let help = match similar(own, known.iter().copied()).first() {
            Some(near) => format!("did you mean `{near}`?"),
            None => format!("there are `{}`", known.join("`, `")),
        };
        self.add(name, error.help(help));
    }

    fn text(&mut self, name: &str, item: &TomlItem) -> Option<TestText> {
        let text = item.text().map(tidy).filter(|text| !text.is_empty());
        let Some(text) = text.filter(|text| !text.contains(char::is_control)) else {
            self.wrong(item, format!("`{name}` needs a text"));
            return None;
        };
        Some(TestText { text, line: item.line, column: item.column })
    }

    /// One text or a list of them.
    fn texts(&mut self, name: &str, item: &TomlItem) -> Vec<TestText> {
        match &item.value {
            TomlValue::List(list) => list.iter().filter_map(|own| self.text(name, own)).collect(),
            _ => self.text(name, item).into_iter().collect(),
        }
    }

    fn time(&mut self, name: &str, item: &TomlItem) -> Option<f64> {
        let time = match &item.value {
            TomlValue::Number(own) => Some(*own),
            TomlValue::Text(text) => seconds(text).ok(),
            _ => None,
        };
        let least = if name == "stop" { 0.0 } else { f64::MIN_POSITIVE };
        let time = time.filter(|time| time.is_finite() && *time >= least);
        if time.is_none() {
            self.wrong(item, format!("`{name}` needs a time such as `\"2 ms\"`"));
        }
        time
    }

    fn number(&mut self, name: &str, item: &TomlItem) -> Option<f64> {
        match item.value {
            TomlValue::Number(own) if own.is_finite() && own > 0.0 => Some(own),
            _ => {
                self.wrong(item, format!("`{name}` needs a positive number"));
                None
            }
        }
    }

    /// Reads a setting. Returns whether it is one.
    fn setting(&mut self, own: &mut TestSettings, name: &str, item: &TomlItem) -> bool {
        match name {
            "component" => own.component = self.text(name, item),
            "stop" => own.stop = self.time(name, item),
            "interval" => own.interval = self.time(name, item),
            "max-step" => own.max_step = self.time(name, item),
            "rtol" => own.rtol = self.number(name, item),
            "atol" => own.atol = self.number(name, item),
            "method" => match item.text().map(method) {
                Some(Ok(found)) => own.method = Some(found),
                Some(Err(error)) => self.wrong(item, error.message()),
                None => self.wrong(item, "`method` needs a text"),
            },
            "set" => {
                let texts = self.texts(name, item);
                for one in &texts {
                    let pair = one.text.split_once('=');
                    if !pair.is_some_and(|(a, b)| !a.trim().is_empty() && !b.trim().is_empty()) {
                        let item = placed_item(one);
                        self.wrong(&item, "`set` needs texts such as `R = 4.7 kOhm`");
                    }
                }
                own.set.extend(texts);
            }
            _ => return false,
        }
        true
    }

    fn test(&mut self, item: &TomlItem, common: &TestSettings) -> Option<ModelTest> {
        let TomlValue::Table(all) = &item.value else {
            self.wrong(item, "a test begins with a line `[[test]]`");
            return None;
        };
        let before = self.errors.len();
        let mut own = ModelTest { settings: common.clone(), ..ModelTest::default() };
        (own.line, own.column) = (item.line, item.column);
        for (key, value) in all {
            let name = key.text().unwrap_or_default();
            if self.setting(&mut own.settings, name, value) {
                continue;
            }
            match name {
                "name" => {
                    if let Some(text) = self.text(name, value) {
                        (own.name, own.line, own.column) = (text.text, text.line, text.column);
                    }
                }
                "cases" => {
                    for text in self.texts(name, value) {
                        self.case(&mut own, text);
                    }
                }
                "limits" => own.limits = self.texts(name, value),
                "curves" => own.curves = self.texts(name, value),
                "error" => own.error = self.text(name, value),
                "message" => own.message = self.text(name, value),
                _ => self.unknown(key, &[&TEST_KEYS, &SETTING_KEYS]),
            }
        }
        if all.iter().all(|(key, _)| key.text() != Some("name")) {
            self.wrong(item, "this test has no `name`");
        }
        let has = |name: &str| all.iter().find(|(key, _)| key.text() == Some(name));
        let checks = has("limits").or(has("curves"));
        match (has("error"), checks, has("message")) {
            (Some((key, _)), Some(_), _) => {
                self.wrong(key, "a test wants either an error or a run with limits and curves");
            }
            // A misspelt word has been named already.
            (None, None, _) if self.errors.len() == before => {
                self.wrong(item, "this test checks nothing; give it `limits`, `curves` or `error`");
            }
            (None, _, Some((key, _))) => {
                self.wrong(key, "`message` has a meaning only with `error`");
            }
            _ => {}
        }
        if has("error").is_none()
            && let Some((_, item)) = checks
            && own.limits.is_empty()
            && own.curves.is_empty()
            && self.errors.len() == before
        {
            self.wrong(item, "this list is empty, so the test checks nothing");
        }
        Some(own)
    }

    fn case(&mut self, test: &mut ModelTest, place: TestText) {
        let item = placed_item(&place);
        let (name, values) = match case_texts(&place.text) {
            Ok(found) => found,
            Err(error) => return self.wrong(&item, error.message),
        };
        if test.cases.iter().any(|own| plain(&own.name) == plain(name)) {
            return self.wrong(&item, format!("there are two cases with the name `{name}`"));
        }
        if plain(name).is_empty() {
            return self.wrong(&item, "the name of a case needs a letter or a digit");
        }
        let (name, values) = (
            name.to_owned(),
            values.iter().map(|(name, value)| ((*name).to_owned(), value.trim().to_owned())),
        );
        let values = values.collect();
        test.cases.push(TestCase { name, values, place });
    }
}

fn placed_item(text: &TestText) -> TomlItem {
    let value = TomlValue::Text(text.text.clone());
    TomlItem { value, line: text.line, column: text.column }
}

/// Adds a place in a file with tests to a message, in front of others.
fn placed(file: &str, text: &str, (line, column): (u32, u32), mut own: Diagnostic) -> Diagnostic {
    let place = Origin::Source { file: file.into(), line, column };
    let position = usize::try_from(line).unwrap_or(usize::MAX).saturating_sub(1);
    let excerpt: String =
        text.lines().nth(position).unwrap_or_default().chars().take(200).collect();
    own.labels.insert(0, (place, "here".to_owned()));
    own.with_excerpt(excerpt.trim_end())
}

impl ModelTests {
    /// The keys that stand before the first test, besides those of
    /// [`ModelTest::SETTINGS`], which count for all tests there.
    pub const KEYS: &'static [&'static str] = &FILE_KEYS;

    /// Reads a file with tests.
    ///
    /// # Errors
    ///
    /// Fails if it cannot be read, or like [`from_text`](Self::from_text).
    pub fn open(path: impl Into<PathBuf>) -> Outcome<Self> {
        let path = path.into();
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::from_text(path, &text),
            Err(problem) => {
                let text = format!("cannot open `{}`: {problem}", path.display());
                Err(Diagnostic::error("unreadable", text).into())
            }
        }
    }

    /// Reads the text of a file with tests. Its path tells which model it is
    /// about, and where stored curves are.
    ///
    /// # Errors
    ///
    /// Fails with all mistakes of the file, each with its line.
    pub fn from_text(path: impl Into<PathBuf>, text: &str) -> Outcome<Self> {
        let path = path.into();
        let file = path.display().to_string();
        let root = TomlItem::read(&file, text)?;
        let mut own = Self { path, text: text.to_owned(), ..Self::default() };
        let TomlValue::Table(all) = &root.value else { return Ok(own) };
        let mut reader = Reader { file, text, errors: Vec::new() };
        let mut common = TestSettings::default();
        let mut tests: &[TomlItem] = &[];
        for (key, value) in all {
            let name = key.text().unwrap_or_default();
            if reader.setting(&mut common, name, value) {
                continue;
            }
            match (name, &value.value) {
                ("models", _) => own.models = reader.text(name, value),
                ("library", _) => own.libraries = reader.texts(name, value),
                ("verilog", _) => own.verilog = reader.texts(name, value),
                ("test", TomlValue::List(list)) => tests = list,
                ("test", _) => reader.wrong(key, "a test begins with a line `[[test]]`"),
                _ => reader.unknown(key, &[&["test"], &FILE_KEYS, &SETTING_KEYS]),
            }
        }
        let mut names = BTreeSet::new();
        for item in tests {
            let Some(found) = reader.test(item, &common) else { continue };
            let short = plain(&found.name);
            let place = TestText { text: String::new(), line: found.line, column: found.column };
            let place = placed_item(&place);
            if !found.name.is_empty() && short.is_empty() {
                reader.wrong(&place, "the name of a test needs a letter or a digit");
            } else if !found.name.is_empty() && !names.insert(short) {
                let text = format!("there are two tests with a name like `{}`", found.name);
                reader.wrong(&place, text);
            }
            own.tests.push(found);
        }
        if tests.is_empty() && reader.errors.is_empty() {
            reader.wrong(&root, "this file has no test; one begins with a line `[[test]]`");
        }
        if reader.errors.is_empty() { Ok(own) } else { Err(Error::from(reader.errors)) }
    }

    /// Adds a place in this file to a message, in front of others.
    pub(super) fn placed(&self, place: &TestText, message: Diagnostic) -> Diagnostic {
        let file = self.path.display().to_string();
        placed(&file, &self.text, (place.line, place.column), message)
    }

    /// The name of the model that the file is named after, without a namespace.
    #[must_use]
    pub fn stem(&self) -> &str {
        let name = self.path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        name.strip_suffix(ENDING).unwrap_or(name)
    }

    /// The directory of the file.
    pub(super) fn directory(&self) -> &Path {
        match self.path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        }
    }

    /// The directory with the stored curves, such as `motor.test` for
    /// `motor.test.toml`.
    #[must_use]
    pub fn curves(&self) -> PathBuf {
        self.path.with_extension("")
    }
}

/// The files with tests in a directory and those in it, in the order of their
/// names, or the file itself. Directories whose names begin with a point, and
/// those with a file `CACHEDIR.TAG`, are left out.
///
/// # Errors
///
/// Fails if a directory cannot be read, or if a file is named whose name does not
/// end in `.test.toml`.
pub fn find_tests(path: impl AsRef<Path>) -> Outcome<Vec<PathBuf>> {
    let path = path.as_ref();
    let is_test =
        |path: &Path| path.file_name().is_some_and(|name| name.to_string_lossy().ends_with(ENDING));
    if path.is_file() {
        if is_test(path) {
            return Ok(vec![path.to_owned()]);
        }
        let shown = path.display();
        let text = format!("`{shown}` is no file with tests; their names end in `{ENDING}`");
        return Err(Diagnostic::error("unreadable", text).into());
    }
    let mut files = Vec::new();
    walk(path, &is_test, &mut files)?;
    Ok(files)
}

fn walk(path: &Path, wanted: &dyn Fn(&Path) -> bool, files: &mut Vec<PathBuf>) -> Outcome<()> {
    let entries = std::fs::read_dir(path).and_then(Iterator::collect::<Result<Vec<_>, _>>);
    let mut entries = entries.map_err(|problem| {
        let text = format!("cannot open `{}`: {problem}", path.display());
        Error::from(Diagnostic::error("unreadable", text))
    })?;
    // Programs mark folders in this way that they can make again, such as `target`.
    if path.join("CACHEDIR.TAG").is_file() {
        return Ok(());
    }
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let own = if path == Path::new(".") { entry.file_name().into() } else { entry.path() };
        // Links to directories could lead in circles.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            walk(&own, wanted, files)?;
        } else if own.is_file() && wanted(&own) {
            files.push(own);
        }
    }
    Ok(())
}
