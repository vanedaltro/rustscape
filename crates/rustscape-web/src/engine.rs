//! Requests of the page and their answers.

use std::cell::Cell;
use std::collections::BTreeMap;

use rustscape::diagram::Action;
use rustscape::language::syntax::{Profile, parse};
use rustscape::results::ExportUnits;
use rustscape::session::{
    Channel, CompileOptions, CompiledModel, Error, Format, Model, Options, Outcome, Project,
    Simulation, Turn, ViewOptions, Watch, WatchOptions, interruptible, method, seconds,
    write_changes,
};
use rustscape::solver::Progress;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::cad::{self, Cad};
use crate::editor::{Editor, Files, Packages, Subject};
use crate::reply;

/// The name of a text that does not say what it defines.
const UNNAMED: &str = "model";

/// What the page can ask for.
///
/// A model can have several own files. Then `files` has the others by their
/// paths, as in `my_gear.scape`, besides the text itself.
#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    /// The version of the engine.
    About,
    /// Adds the files of a package, by their paths below its models.
    Package { name: String, files: BTreeMap<String, String> },
    /// Looks for mistakes in a text.
    Check { text: String },
    /// The faults that the parts of a model can have.
    Faults {
        text: String,
        #[serde(default)]
        files: Files,
    },
    /// Compiles a text and begins a run, which `advance` continues.
    Start(Box<Plan>),
    /// Continues the run for so many steps of the solver, or to its end. If
    /// somebody watches, `now` is the time of the page in seconds. The answer
    /// then has `wait`, if there is nothing to do for so many seconds, and with
    /// `look` a `picture` as a text in JSON, if there is a new one.
    Advance {
        steps: u32,
        #[serde(default)]
        now: f64,
        #[serde(default)]
        look: bool,
    },
    /// What is there to see of a run before it ends: its variables, bodies and
    /// inputs.
    Open,
    /// Changes how a run that somebody watches goes on: `paused` is a choice, a
    /// `pace` of 0 means none, and `input` has a value in its declared unit.
    Steer { paused: Option<bool>, pace: Option<f64>, input: Option<(String, f64)> },
    /// What the run has given up to now.
    Results,
    /// Draws the parts of the model that ran last.
    Diagram,
    /// The page that shows the mechanisms of the run in motion.
    Motion,
    /// The motion of the mechanisms as data, for a program that draws it itself.
    Scene,
    /// The results as a table; the answer is the file and not JSON.
    Table,
    /// Describes the components of the library and the packages in alphabetical
    /// order: all, or `count` of them after the first `from`. Their `total`
    /// tells when to stop.
    Catalogue {
        #[serde(default)]
        from: usize,
        count: Option<usize>,
    },
    /// Everything that is wrong with a text, for an editor. A text with mistakes
    /// is an answer here and not a failure. What has no `span` is about the
    /// whole model.
    Messages {
        text: String,
        path: Option<String>,
        #[serde(default)]
        files: Files,
    },
    /// What can be written at a place, as items of the language server protocol.
    Complete(Spot),
    /// What the name or unit at a place is, in Markdown.
    Describe(Spot),
    /// The diagram of a text, with the places of its parts in the text, or the
    /// diagram of another component that the text can use.
    Sheet {
        text: String,
        path: Option<String>,
        #[serde(default)]
        files: Files,
        component: Option<String>,
    },
    /// Does something to the diagram of a text. The answer has the edits of the
    /// text, those that take them back, and the new diagram.
    Change {
        text: String,
        path: Option<String>,
        #[serde(default)]
        files: Files,
        action: Action,
    },
    /// Copies the component of a part into an own file and uses the copy there.
    /// `way` has the names of parts: one of the text, one in that one, and so
    /// on to the part. The answer has `files`, pairs of a path and a text, for
    /// all that is new or different; the last one is the wanted copy.
    Own {
        text: String,
        path: Option<String>,
        #[serde(default)]
        files: Files,
        way: Vec<String>,
    },
    /// Works on a CAD file that was given to the engine, by its path.
    Cad { path: String, action: cad::Action },
    /// Works on a search for the best design.
    #[cfg(feature = "analyses")]
    Design { action: crate::design::Action },
    /// Works on a fit to measurements.
    #[cfg(feature = "fit")]
    Fit { action: crate::fit::Action },
    /// Asks why a run did what it did.
    #[cfg(feature = "why")]
    Why { action: crate::why::Action },
    /// Runs the tests that stand beside models.
    #[cfg(feature = "tests")]
    Tests { action: crate::model_tests::Action },
    /// Asks about a radio circuit.
    #[cfg(feature = "radio")]
    Radio { action: crate::radio::Action },
}

/// A place in a text, in bytes of UTF-8.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Spot {
    text: String,
    path: Option<String>,
    #[serde(default)]
    files: Files,
    at: usize,
}

/// A text of an editor with its path below the root of all names. Without one,
/// it is the name in the text, so that a change of the name takes longer.
///
/// A path that no model file can have is refused: nothing would be found wrong
/// with a text that nobody reads.
fn subject(text: String, path: Option<String>, mut files: Files) -> Outcome<Subject> {
    let path = path.unwrap_or_else(|| format!("{}.scape", name_in(&text)));
    files.remove(&path);
    for own in files.keys().chain([&path]) {
        check_path(own)?;
    }
    Ok(Subject { path, text, files })
}

fn check_path(path: &str) -> Outcome<()> {
    let is_part = |part: &str| !matches!(part.trim_start_matches('+'), "" | "." | "..");
    if Profile::of_file(path).is_none() || path.contains('\\') || !path.split('/').all(is_part) {
        let text = format!("`{path}` cannot be the path of a model file");
        let help = "write it from the root of all names, as in `pumps/gear.scape`";
        return Err(rustscape::Diagnostic::error("invalid-request", text).help(help).into());
    }
    Ok(())
}

/// How to run a text. What is left out is as on the command line.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plan {
    pub text: String,
    #[serde(default)]
    pub files: Files,
    /// Such as `20 ms`, or in seconds.
    stop: Option<String>,
    rtol: Option<f64>,
    atol: Option<f64>,
    /// The method, by its name on the command line.
    method: Option<String>,
    /// The longest step.
    max_step: Option<String>,
    /// The length of all steps, whose errors are then not checked.
    fixed_step: Option<String>,
    /// Record at multiples of this time instead of after each step.
    interval: Option<String>,
    /// Whether to keep accounts of energy, which takes time in each step.
    #[serde(default)]
    energy: bool,
    /// Names of parameters with their values, as after `--set`.
    #[serde(default)]
    pub parameters: Vec<(String, String)>,
    /// Values that inputs have from the start in place of those in the text, each
    /// with its unit, or none for the declared one. A search has them in its cases.
    #[serde(default)]
    pub inputs: Vec<(String, f64, Option<String>)>,
    /// Faults that parts have, as after `--fault`.
    #[serde(default)]
    pub faults: Vec<String>,
    /// Whether somebody watches the run.
    #[serde(default)]
    watch: bool,
    /// Seconds of the model in a second of the clock, for a run that somebody
    /// watches.
    pace: Option<f64>,
}

impl Plan {
    /// The options of the run.
    pub fn options(&self) -> Outcome<Options> {
        let usual = Options::default();
        Ok(Options {
            stop: self.stop.as_deref().map_or(Ok(usual.stop), time)?,
            rtol: self.rtol.unwrap_or(usual.rtol),
            atol: self.atol.unwrap_or(usual.atol),
            method: self.method.as_deref().map_or(Ok(usual.method), method)?,
            max_step: self.max_step.as_deref().map(time).transpose()?,
            fixed_step: self.fixed_step.as_deref().map(time).transpose()?,
            interval: self.interval.as_deref().map(time).transpose()?,
            energy: self.energy,
            ..usual
        })
    }
}

/// Something that was begun.
struct Run {
    project: Project,
    parameters: Vec<(String, String)>,
    simulation: Simulation,
    /// The side of who watches, with the time of the newest picture.
    watch: Option<(Watch, f64)>,
}

impl std::fmt::Debug for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Run").field("time", &self.simulation.time()).finish_non_exhaustive()
    }
}

/// The engine with the packages and the last run of a page.
#[derive(Debug, Default)]
pub struct Engine {
    packages: Packages,
    editor: Editor,
    run: Option<Run>,
    /// CAD files, by the paths with which texts name them.
    pub(crate) files: rustscape::multibody::Files,
    cad: Cad,
    #[cfg(feature = "analyses")]
    pub(crate) search: Option<crate::design::Search>,
    #[cfg(feature = "fit")]
    pub(crate) fitting: Option<crate::fit::Fitting>,
    #[cfg(feature = "why")]
    pub(crate) asking: crate::why::Asking,
    #[cfg(feature = "tests")]
    pub(crate) testing: Option<crate::model_tests::Testing>,
    /// Ends tests from another thread.
    #[cfg(feature = "tests")]
    pub(crate) stop: Option<rustscape::analysis::Stop>,
    /// The last state that repeats.
    #[cfg(feature = "radio")]
    pub(crate) state: Option<rustscape::session::SteadyState>,
}

/// The name that a text defines.
fn name_in(text: &str) -> String {
    let name = parse(UNNAMED, text, Profile::Native).ast().definition;
    name.map_or_else(|| UNNAMED.to_owned(), |own| own.name().text.clone())
}

/// The name of the file in which a text would stand.
fn file_of(text: &str) -> (String, Vec<rustscape::Diagnostic>) {
    // A mistake is reported with the name of the file, so the name comes first.
    let name = name_in(text);
    let file = format!("{name}.scape");
    let mistakes = parse(&file, text, Profile::Native).diagnostics();
    (name, mistakes)
}

/// The name that a path gives to what is defined there.
pub fn component_of(path: &str) -> String {
    let stem = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
    let parts: Vec<&str> = stem.split('/').map(|part| part.trim_start_matches('+')).collect();
    parts.join(".")
}

/// A positive time, given as on the command line.
fn time(text: &str) -> Outcome<f64> {
    let time = seconds(text)?;
    if time > 0.0 && time.is_finite() {
        return Ok(time);
    }
    let text = format!("a time above zero is needed, not `{text}`");
    Err(rustscape::Diagnostic::error("invalid-value", text).into())
}

fn borrowed(list: &[(String, String)]) -> Vec<(&str, &str)> {
    list.iter().map(|(name, value)| (&**name, &**value)).collect()
}

impl Engine {
    /// An engine that knows only the library.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            packages: BTreeMap::new(),
            editor: Editor::new(),
            run: None,
            files: rustscape::multibody::Files::new(),
            cad: Cad::new(),
            #[cfg(feature = "analyses")]
            search: None,
            #[cfg(feature = "fit")]
            fitting: None,
            #[cfg(feature = "why")]
            asking: crate::why::Asking::new(),
            #[cfg(feature = "tests")]
            testing: None,
            #[cfg(feature = "tests")]
            stop: None,
            #[cfg(feature = "radio")]
            state: None,
        }
    }

    /// Gives the engine a file that texts name, such as a STEP file, or takes it
    /// away. There are no others: the engine never looks on a disk.
    pub fn file(&mut self, path: &str, bytes: Option<Vec<u8>>) {
        match bytes {
            Some(bytes) => self.files.insert(path, bytes),
            None => drop(self.files.remove(path)),
        }
        // What was found about texts may depend on it.
        self.editor.clear();
        self.cad.clear();
        self.editor.words().set_files(self.files.clone());
    }

    /// Answers a request in JSON, with JSON except for a table. An answer has
    /// the field `ok`; if it is false, `messages` say why. With the field
    /// `lacks`, a model needs something that only the larger build has, and the
    /// answer is not to be used.
    #[must_use]
    pub fn answer(&mut self, request: &[u8]) -> Vec<u8> {
        let answer = match serde_json::from_slice(request) {
            Err(problem) => reply::refused(&format!("this request is not known: {problem}")),
            Ok(Request::Table) => match self.table() {
                Ok(table) => return table,
                Err(error) => reply::failed(&error),
            },
            Ok(request) => self.work(request).unwrap_or_else(|error| reply::failed(&error)),
        };
        let mut answer = answer;
        if rustscape::multibody::lacks_water() {
            answer["lacks"] = "water".into();
        }
        answer.to_string().into_bytes()
    }

    fn work(&mut self, request: Request) -> Outcome<Value> {
        match request {
            Request::About => Ok(json!({"ok": true, "version": env!("CARGO_PKG_VERSION")})),
            Request::Package { name, files } => {
                self.packages.insert(name, files);
                self.editor.clear();
                Ok(json!({"ok": true}))
            }
            Request::Check { text } => {
                let (_, model, compiled) = self.compile(&text, &Files::new(), &[], &[])?;
                Ok(json!({
                    "ok": true,
                    "name": model.name(),
                    "messages": reply::messages(&warnings(&model, &compiled)?)
                }))
            }
            Request::Faults { text, files } => {
                let (_, model) = self.model(&text, &files, &[], &[])?;
                Ok(json!({"ok": true, "faults": reply::faults(&model.stated_faults())}))
            }
            Request::Start(plan) => self.start(*plan),
            Request::Advance { steps, now, look } => {
                if self.run()?.watch.is_some() {
                    self.advance_watched(steps, now, look)
                } else {
                    self.advance(steps)
                }
            }
            Request::Open => self.open(),
            Request::Steer { paused, pace, input } => self.steer(paused, pace, input),
            Request::Results => self.results(),
            Request::Diagram => {
                let run = self.run()?;
                let diagram = run.project.diagram(
                    Some(run.simulation.model().name()),
                    &borrowed(&run.parameters),
                    1,
                )?;
                Ok(json!({"ok": true, "picture": diagram.svg()}))
            }
            Request::Motion => {
                let page = self.run()?.simulation.view(&ViewOptions::default())?;
                Ok(json!({"ok": true, "page": page}))
            }
            Request::Scene => {
                let motion = self.run()?.simulation.motion()?;
                Ok(json!({"ok": true, "motion": motion}))
            }
            Request::Table => Ok(Value::Null),
            Request::Catalogue { from, count } => {
                Ok(self.editor.catalogue(&self.packages, from, count.unwrap_or(usize::MAX)))
            }
            Request::Messages { text, path, files } => {
                Ok(self.editor.messages(&self.packages, &subject(text, path, files)?))
            }
            Request::Complete(Spot { text, path, files, at }) => {
                Ok(self.editor.complete(&self.packages, &subject(text, path, files)?, at))
            }
            Request::Describe(Spot { text, path, files, at }) => {
                Ok(self.editor.describe(&self.packages, &subject(text, path, files)?, at))
            }
            Request::Sheet { text, path, files, component } => {
                let own = subject(text, path, files)?;
                let component = component.unwrap_or_else(|| component_of(&own.path));
                Ok(self.editor.sheet(&self.packages, &own, &component))
            }
            Request::Change { text, path, files, action } => {
                let own = subject(text, path, files)?;
                let component = component_of(&own.path);
                Ok(self.editor.change(&self.packages, &own, &component, &action))
            }
            Request::Own { text, path, files, way } => {
                let own = subject(text, path, files)?;
                let component = component_of(&own.path);
                Ok(self.editor.own(&self.packages, &own, &component, &way))
            }
            Request::Cad { path, action } => self.cad.answer(&self.files, &path, action),
            #[cfg(feature = "analyses")]
            Request::Design { action } => self.design(action),
            #[cfg(feature = "fit")]
            Request::Fit { action } => self.fit(action),
            #[cfg(feature = "why")]
            Request::Why { action } => self.why(action),
            #[cfg(feature = "tests")]
            Request::Tests { action } => self.tests(action),
            #[cfg(feature = "radio")]
            Request::Radio { action } => self.radio(action),
        }
    }

    fn run(&mut self) -> Outcome<&mut Run> {
        self.run.as_mut().ok_or_else(|| {
            rustscape::Diagnostic::error("invalid-request", "nothing was started yet").into()
        })
    }

    pub(crate) fn model(
        &mut self,
        text: &str,
        files: &Files,
        parameters: &[(String, String)],
        faults: &[String],
    ) -> Outcome<(Project, Model)> {
        let (name, mistakes) = file_of(text);
        if !mistakes.is_empty() {
            return Err(Error::from(mistakes));
        }
        let mut project = Project::from_text(&format!("{name}.scape"), text);
        project.use_words(self.editor.words());
        for path in files.keys() {
            check_path(path)?;
        }
        let packed = self.packages.values().flatten();
        for (path, text) in packed.filter(|own| !files.contains_key(own.0)).chain(files) {
            project.add_text(path, text);
        }
        let faults: Vec<&str> = faults.iter().map(String::as_str).collect();
        let model = project.model_with_faults(Some(&name), &borrowed(parameters), &faults)?;
        // Else it would seem that the fault does nothing.
        if let Some(waiting) = model.chosen_faults().iter().find(|own| own.call.is_some()) {
            let text = format!("nothing calls the fault `{}` here", waiting.name);
            let error = rustscape::Diagnostic::error("invalid-value", text);
            return Err(error.help("give it a time or a condition").into());
        }
        Ok((project, model))
    }

    /// A project with what the models of a page can use besides their own files, without
    /// what these define themselves.
    #[cfg(feature = "tests")]
    pub(crate) fn library(&mut self, files: &Files) -> Project {
        let mut project = Project::new();
        project.use_words(self.editor.words());
        let packed = self.packages.values().flatten();
        for (path, text) in packed.filter(|own| !files.contains_key(own.0)) {
            project.add_text(path, text);
        }
        project
    }

    /// The units that the text of a model has for parameters of its parts.
    #[cfg(feature = "fit")]
    pub(crate) fn written_units(
        &mut self,
        text: &str,
        files: &Files,
        name: &str,
    ) -> BTreeMap<String, String> {
        let path = format!("{name}.scape");
        let own = Subject { path, text: text.to_owned(), files: files.clone() };
        self.editor.units(&self.packages, &own, name)
    }

    pub(crate) fn compile(
        &mut self,
        text: &str,
        files: &Files,
        parameters: &[(String, String)],
        faults: &[String],
    ) -> Outcome<(Project, Model, CompiledModel)> {
        let (project, model) = self.model(text, files, parameters, faults)?;
        let compiled = model.compile(&CompileOptions::default())?;
        Ok((project, model, compiled))
    }

    fn start(&mut self, plan: Plan) -> Outcome<Value> {
        // Its memory is needed for the new one.
        self.run = None;
        let options = plan.options()?;
        let (project, model, compiled) =
            self.compile(&plan.text, &plan.files, &plan.parameters, &plan.faults)?;
        let answer = json!({
            "ok": true,
            "name": model.name(),
            "stop": options.stop,
            "moves": !model.equations().scenes.is_empty(),
            "messages": reply::messages(&warnings(&model, &compiled)?)
        });
        let mut simulation = compiled.simulate(&options)?;
        for (name, value, unit) in &plan.inputs {
            simulation.set(name, *value, unit.as_deref())?;
        }
        let watch = if plan.watch {
            let wanted = WatchOptions { pace: plan.pace, ..WatchOptions::default() };
            Some((simulation.watch(&wanted)?, f64::NEG_INFINITY))
        } else {
            None
        };
        self.run = Some(Run { project, parameters: plan.parameters, simulation, watch });
        Ok(answer)
    }

    /// Pauses between two steps, so that the results do not depend on where.
    fn advance(&mut self, steps: u32) -> Outcome<Value> {
        let run = &mut self.run()?.simulation;
        let (cancel, left) = (run.canceller(), Cell::new(steps));
        let count = move || {
            left.set(left.get().saturating_sub(1));
            if left.get() == 0 {
                cancel.cancel();
            }
            Ok(())
        };
        let progress = interruptible(count, || run.run())?;
        let done = progress != Progress::Cancelled;
        if done {
            run.finish()?;
        }
        let said: Vec<String> = run.take_messages().into_iter().map(|own| own.text).collect();
        Ok(json!({"ok": true, "done": done, "time": run.time(), "said": said}))
    }

    /// The same for a run that somebody watches. The engine has no clock, so all
    /// steps of a part are at the time that the page gives.
    fn advance_watched(&mut self, steps: u32, now: f64, look: bool) -> Outcome<Value> {
        let own = self.run()?;
        let (run, mut left) = (&mut own.simulation, steps.max(1));
        let mut clock = || {
            left = left.checked_sub(1)?;
            Some(now)
        };
        let turn = run.advance_while(run.options().stop, &mut clock)?;
        let done = matches!(turn, Turn::Done(own) if own != Progress::Cancelled);
        if done {
            run.finish()?;
        }
        let wait = match turn {
            // JSON knows no endless times.
            Turn::Wait(seconds) => Some(seconds.min(1.0)),
            _ => None,
        };
        let picture = own.watch.as_mut().filter(|_| look).and_then(|(watch, shown)| {
            let picture = watch.latest()?;
            *shown = picture.time;
            Some(picture)
        });
        let said: Vec<String> = run.take_messages().into_iter().map(|own| own.text).collect();
        Ok(json!({
            "ok": true, "done": done, "time": run.time(), "said": said, "wait": wait,
            "picture": picture.map(|own| own.to_json())
        }))
    }

    fn open(&mut self) -> Outcome<Value> {
        let run = &mut self.run()?.simulation;
        let model = run.model().clone();
        let input = |own: &Channel| json!({"name": own.name, "unit": own.unit, "last": run.value(&own.name, Some(&own.unit)).ok()});
        let inputs: Vec<Value> = model.inputs().iter().map(input).collect();
        let columns = reply::columns(&run.results().columns(), |_| None);
        // Bodies that cannot be shown are explained after the run.
        let bodies = run.shapes().ok();
        Ok(json!({"ok": true, "columns": columns, "inputs": inputs, "bodies": bodies}))
    }

    fn steer(
        &mut self,
        paused: Option<bool>,
        pace: Option<f64>,
        input: Option<(String, f64)>,
    ) -> Outcome<Value> {
        let run = self.run()?;
        let Some((watch, _)) = &run.watch else {
            let text = "nobody watches this run";
            return Err(rustscape::Diagnostic::error("invalid-request", text).into());
        };
        match paused {
            Some(true) => watch.pause(),
            Some(false) => watch.resume(),
            None => {}
        }
        if let Some(pace) = pace {
            watch.set_pace(Some(pace).filter(|own| *own != 0.0))?;
        }
        if let Some((name, value)) = input {
            let inputs = run.simulation.model().inputs();
            let unit = inputs.iter().find(|own| own.name == name).map(|own| own.unit.as_str());
            watch.set(&name, value, unit)?;
        }
        Ok(json!({"ok": true}))
    }

    fn results(&mut self) -> Outcome<Value> {
        let run = &self.run()?.simulation;
        let results = run.results();
        let last = |own: &Channel| {
            run.value(&own.name, Some(&own.unit)).ok().filter(|value| value.is_finite())
        };
        Ok(json!({
            "ok": true,
            "rows": results.len(),
            "time": run.time(),
            "columns": reply::columns(&results.columns(), last),
            // Models without ports have no accounts.
            "energy": run.energy().ok().map(|report| reply::energy(&report)),
            // What somebody changed who watched, as `--changes` reads it.
            "steered": Some(run.changes()).filter(|own| !own.is_empty()).map(write_changes),
            // When faults began and ended.
            "changes": reply::changes(&run.fault_changes()),
            "messages": reply::messages(&run.warnings()),
            "summary": run.summary().to_string()
        }))
    }

    /// A column of the results in its declared unit. The first one, with
    /// `index` 0, has the times in seconds.
    #[must_use]
    pub fn column(&self, index: usize) -> Option<Vec<f64>> {
        let results = self.run.as_ref()?.simulation.results();
        let Some(index) = index.checked_sub(1) else { return Some(results.times().ok()?.to_vec()) };
        let columns = results.columns();
        let own = columns.get(index)?;
        results.values(&own.name, Some(&own.unit)).ok()
    }

    /// The values of a column from a row on, while somebody watches the run. It
    /// ends before the moment of the newest picture: a change of an input can
    /// make what comes after it once more.
    #[must_use]
    pub fn tail(&self, index: usize, from: usize) -> Option<Vec<f64>> {
        let run = self.run.as_ref()?;
        let shown = run.watch.as_ref()?.1;
        let results = run.simulation.results();
        let times = results.times().ok()?;
        let rows = from..times.partition_point(|own| *own < shown).max(from);
        let Some(index) = index.checked_sub(1) else { return Some(times.get(rows)?.to_vec()) };
        let own = results.columns().get(index)?.clone();
        let model = run.simulation.model();
        let convert = |value: &f64| model.from_si(&own.name, *value, &own.unit).ok();
        results.column_at(index).ok()?.get(rows)?.iter().map(convert).collect()
    }

    fn table(&mut self) -> Outcome<Vec<u8>> {
        let mut table = Vec::new();
        self.run()?.simulation.results().write(&mut table, Format::Csv, ExportUnits::Declared)?;
        Ok(table)
    }
}

/// What the compiler noticed, each once.
fn warnings(model: &Model, compiled: &CompiledModel) -> Outcome<Vec<rustscape::Diagnostic>> {
    let mut list = model.warnings();
    for own in compiled.simulate(&Options::until(0.0))?.warnings() {
        if !list.contains(&own) {
            list.push(own);
        }
    }
    Ok(list)
}
