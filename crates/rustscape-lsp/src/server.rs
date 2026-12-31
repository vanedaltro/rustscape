//! The conversation with an editor.

use std::collections::BTreeMap;
use std::io::{self, BufReader, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use rustscape::language::syntax::{FormatError, Span, format};
use serde_json::{Value, json};

use crate::bench::{News, is_test};
use crate::jobs::{Done, Worker};
use crate::project::{Project, Settings};
use crate::rpc::{self, Refusal};
use crate::snapshot::{is_file, is_scape};
use crate::text::{Text, difference};
use crate::{complete, hover, parts, rename, uri};

mod bench;

use bench::Tests;

/// How long results are collected before the editor gets them, while there is
/// more to find.
const PATIENCE: Duration = Duration::from_millis(200);

/// Files whose changes outside of the editor matter.
const WATCHED: &str =
    "**/*.{scape,ssc,m,va,vams,vh,inc,urdf,fmu,cir,ckt,net,sp,spi,spice,cki,toml,lock,csv}";

/// Directories matter as well if they appear or disappear, which is one event
/// for everything inside. No pattern stands for them alone, so all files are
/// reported, and most are ignored.
const PLACES: &str = "**/*";

/// The sum of the numbers that the protocol gives to these events.
const APPEARS_OR_DISAPPEARS: u8 = 1 + 4;

/// Something to react to.
enum Event {
    Message(Value),
    Done(Box<Done>),
    /// Something about the tests beside models.
    Tests(News),
    /// The input ended, perhaps with an error.
    End(Option<io::Error>),
}

/// A text that is open in the editor.
#[derive(Debug)]
struct Document {
    /// How the editor calls it.
    uri: String,
    version: Value,
    /// The version whose messages the editor has.
    shown: Option<Value>,
}

/// What the editor understands.
#[derive(Debug, Default, Clone, Copy)]
#[expect(clippy::struct_excessive_bools, reason = "the protocol has one for each")]
struct Abilities {
    snippets: bool,
    /// Edits with versions, and files that get another name with them.
    changes: bool,
    moves: bool,
    watches: bool,
    /// Windows with the progress of something that the server does.
    progress: bool,
    /// Commands above lines can be asked for once more.
    lenses: bool,
}

struct Server<'o> {
    output: &'o mut dyn Write,
    project: Project,
    /// What the user has to know from the start.
    problems: Vec<String>,
    documents: BTreeMap<String, Document>,
    /// The messages that the editor has, by path.
    shown: BTreeMap<String, Vec<Value>>,
    folders: Vec<PathBuf>,
    options: Value,
    abilities: Abilities,
    /// The first looks at files and programs, the second solves whole models.
    workers: [Worker; 2],
    tests: Tests,
    last_shown: Instant,
    is_ready: bool,
    is_ending: bool,
    requests: u64,
}

/// Answers an editor until it says goodbye. Returns whether it did so in the
/// order that the protocol asks for.
///
/// `libraries` are complete paths of compiled compact models, whose code this
/// loads. Nothing in the conversation can name others: settings that an editor
/// sends can come from a project that somebody only wants to read.
///
/// # Errors
///
/// Fails if the input or output fails, if the input does not follow the
/// protocol, or if no thread can be started.
pub fn serve(
    input: impl Read + Send + 'static,
    output: &mut dyn Write,
    libraries: &[PathBuf],
) -> io::Result<bool> {
    let (events, incoming) = channel();
    let done = |done| Event::Done(Box::new(done));
    let workers = [Worker::new(events.clone(), done)?, Worker::new(events.clone(), done)?];
    let tests = Tests::new(&events)?;
    std::thread::Builder::new().name("input".to_owned()).spawn(move || {
        let mut input = BufReader::new(input);
        loop {
            let event = match rpc::read(&mut input) {
                Ok(Some(message)) => Event::Message(message),
                Ok(None) => Event::End(None),
                Err(error) => Event::End(Some(error)),
            };
            let is_end = matches!(event, Event::End(_));
            if events.send(event).is_err() || is_end {
                break;
            }
        }
    })?;
    let (compiled, problems) = parts::load(libraries);
    let server = Server {
        output,
        project: Project::new(compiled),
        problems,
        documents: BTreeMap::new(),
        shown: BTreeMap::new(),
        folders: Vec::new(),
        options: Value::Null,
        abilities: Abilities::default(),
        workers,
        tests,
        last_shown: Instant::now(),
        is_ready: false,
        is_ending: false,
        requests: 0,
    };
    server.run(&incoming)
}

type Answer = Result<Value, Refusal>;

fn invalid(text: &str) -> Refusal {
    Refusal::new(Refusal::INVALID, text)
}

/// The path of the document that a request is about.
fn path_of(params: &Value) -> Result<String, Refusal> {
    let uri = params["textDocument"]["uri"].as_str().ok_or_else(|| invalid("a URI is missing"))?;
    uri::to_path(uri).ok_or_else(|| invalid("only files can be read"))
}

impl Server<'_> {
    fn run(mut self, events: &Receiver<Event>) -> io::Result<bool> {
        while let Ok(event) = events.recv() {
            match event {
                Event::Message(message) => {
                    if message["method"] == "exit" {
                        return Ok(self.is_ending);
                    }
                    self.message(&message)?;
                }
                Event::Done(done) => {
                    // As for messages: this must not end the conversation.
                    let result = catch_unwind(AssertUnwindSafe(|| self.done(*done)));
                    match result {
                        Ok(result) => result?,
                        Err(_) => self.log("showing messages failed; please report this")?,
                    }
                }
                Event::Tests(news) => {
                    let result = catch_unwind(AssertUnwindSafe(|| self.news(news)));
                    match result {
                        Ok(result) => result?,
                        Err(_) => self.log("showing tests failed; please report this")?,
                    }
                }
                Event::End(None) => return Ok(self.is_ending),
                Event::End(Some(error)) => return Err(error),
            }
            if self.is_ready && !self.is_ending {
                self.follow_tests()?;
                self.work();
            }
        }
        Ok(self.is_ending)
    }

    fn send(&mut self, message: &Value) -> io::Result<()> {
        rpc::write(self.output, message)
    }

    fn notify(&mut self, method: &str, params: &Value) -> io::Result<()> {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    fn log(&mut self, text: &str) -> io::Result<()> {
        self.notify("window/logMessage", &json!({ "type": 2, "message": text }))
    }

    /// Gives the threads something to do.
    fn work(&mut self) {
        let [files, wholes] = &mut self.workers;
        if !files.is_busy
            && let Some(job) = self.project.next()
        {
            files.start(job, self.project.loads);
        }
        if !wholes.is_busy
            && let Some(job) = self.project.next_whole()
        {
            wholes.start(job, self.project.loads);
        }
        self.check_tests();
    }

    fn done(&mut self, done: Done) -> io::Result<()> {
        let is_whole = matches!(done, Done::Whole(..))
            || matches!(&done, Done::Failed(name) if name.starts_with(crate::jobs::WHOLE));
        let worker = &mut self.workers[usize::from(is_whole)];
        worker.is_busy = false;
        if worker.loads != self.project.loads {
            return Ok(());
        }
        let path = match &done {
            Done::File(path, _) => Some(path.clone()),
            _ => None,
        };
        if let Some(problem) = self.project.take(done) {
            self.log(&problem)?;
        }
        let is_open = path.is_some_and(|path| self.documents.contains_key(&path));
        if is_open || self.project.is_settled() || self.last_shown.elapsed() > PATIENCE {
            self.show()?;
        }
        Ok(())
    }

    /// Sends the messages that have changed.
    fn show(&mut self) -> io::Result<()> {
        let mut found = self.project.messages();
        // Those of the tests stand in files of their own.
        let is_pending = |own: &Self, path: &str| {
            own.project.is_pending(path) || own.tests.benches.is_pending(path)
        };
        let waits: Vec<String> =
            self.documents.keys().filter(|path| is_pending(self, path)).cloned().collect();
        for (path, messages) in self.tests.benches.messages(&self.project) {
            found.entry(path).or_default().extend(messages);
        }
        let mut paths: Vec<String> = self.shown.keys().chain(found.keys()).cloned().collect();
        paths.extend(self.documents.keys().cloned());
        paths.sort_unstable();
        paths.dedup();
        for path in paths {
            // The old messages stay until there are new ones.
            if waits.contains(&path) || self.project.is_pending(&path) {
                continue;
            }
            let list = found.remove(&path).unwrap_or_default();
            let document = self.documents.get_mut(&path);
            let is_new = document.as_ref().is_some_and(|d| d.shown.as_ref() != Some(&d.version));
            if !is_new && self.shown.get(&path).map_or(&[][..], Vec::as_slice) == list {
                continue;
            }
            let mut params = json!({ "diagnostics": list });
            if let Some(document) = document {
                document.shown = Some(document.version.clone());
                params["uri"] = document.uri.as_str().into();
                params["version"] = document.version.clone();
            } else {
                params["uri"] = uri::from_path(&path).into();
            }
            self.notify("textDocument/publishDiagnostics", &params)?;
            if list.is_empty() {
                self.shown.remove(&path)
            } else {
                self.shown.insert(path, list)
            };
        }
        self.last_shown = Instant::now();
        Ok(())
    }

    fn message(&mut self, message: &Value) -> io::Result<()> {
        let Some(method) = message["method"].as_str() else {
            // An answer to a request of the server, none of which needs one.
            return Ok(());
        };
        let params = &message["params"];
        let Some(id) = message.get("id") else {
            // A mistake in the server must not end the conversation.
            let result = catch_unwind(AssertUnwindSafe(|| self.notification(method, params)));
            return match result {
                Ok(result) => result,
                Err(_) => self.log(&format!("`{method}` failed; please report this")),
            };
        };
        if method == "workspace/executeCommand" && self.is_ready && !self.is_ending {
            return match self.execute(id, params) {
                Ok(()) => Ok(()),
                Err(refusal) => self.send(&rpc::answer(id, Err(refusal))),
            };
        }
        let answer = if self.is_ending {
            Err(Refusal::new(Refusal::ENDING, "the server is ending"))
        } else if !self.is_ready && method != "initialize" && method != "shutdown" {
            Err(Refusal::new(Refusal::NOT_READY, "the first request is `initialize`"))
        } else {
            let answer = catch_unwind(AssertUnwindSafe(|| self.request(method, params)));
            answer.unwrap_or_else(|_| {
                let text = format!("`{method}` failed; please report this");
                Err(Refusal::new(Refusal::INTERNAL, text))
            })
        };
        self.send(&rpc::answer(id, answer))
    }

    fn notification(&mut self, method: &str, params: &Value) -> io::Result<()> {
        match method {
            "initialized" => {
                for problem in std::mem::take(&mut self.problems) {
                    self.notify("window/showMessage", &json!({ "type": 1, "message": problem }))?;
                }
                self.watch()
            }
            "textDocument/didOpen" => {
                let document = &params["textDocument"];
                if let (Ok(path), Some(text)) = (path_of(params), document["text"].as_str())
                    && is_file(&path)
                {
                    let uri = document["uri"].as_str().unwrap_or_default().to_owned();
                    let version = document["version"].clone();
                    self.documents.insert(path.clone(), Document { uri, version, shown: None });
                    self.write(&path, Text::new(text));
                    self.show_if_known(&path)?;
                }
                Ok(())
            }
            "textDocument/didChange" => self.change(params),
            "textDocument/didClose" => {
                if let Ok(path) = path_of(params)
                    && self.documents.remove(&path).is_some()
                {
                    self.close(&path);
                    self.show_if_known(&path)?;
                }
                Ok(())
            }
            "workspace/didChangeWatchedFiles" => {
                let changes = params["changes"].as_array().into_iter().flatten();
                let uris = changes.filter_map(|change| change["uri"].as_str());
                for path in uris.filter_map(uri::to_path).filter(|path| is_file(path)) {
                    self.reread(&path);
                }
                self.show_if_settled()
            }
            "workspace/didChangeWorkspaceFolders" => {
                let list = |name: &str| -> Vec<PathBuf> {
                    let folders = params["event"][name].as_array().into_iter().flatten();
                    let uris = folders.filter_map(|folder| folder["uri"].as_str());
                    uris.filter_map(uri::to_path).map(PathBuf::from).collect()
                };
                let (added, removed) = (list("added"), list("removed"));
                self.folders.retain(|folder| !removed.contains(folder));
                self.folders.extend(added);
                self.load();
                self.show_if_settled()
            }
            "workspace/didChangeConfiguration" => {
                let options = &params["settings"]["rustscape"];
                if options.is_object() && *options != self.options {
                    self.options = options.clone();
                    self.load();
                }
                self.show_if_settled()
            }
            "$/cancelRequest" => {
                self.tests.cancel(|own| own.request == params["id"]);
                Ok(())
            }
            "window/workDoneProgress/cancel" => {
                self.tests.cancel(|own| own.token.as_ref() == Some(&params["token"]));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// If a change leaves nothing to look at, no result will bring the news.
    fn show_if_settled(&mut self) -> io::Result<()> {
        if self.project.is_settled() { self.show() } else { Ok(()) }
    }

    /// The same for a single file, such as one that is opened without a change.
    fn show_if_known(&mut self, path: &str) -> io::Result<()> {
        let is_pending = self.project.is_pending(path) || self.tests.benches.is_pending(path);
        if is_pending { Ok(()) } else { self.show() }
    }

    fn load(&mut self) {
        self.project.load(Settings::read(&self.options, &self.folders));
    }

    /// Asks the editor to report changes of files.
    fn watch(&mut self) -> io::Result<()> {
        if !self.abilities.watches {
            return Ok(());
        }
        self.requests += 1;
        let method = "workspace/didChangeWatchedFiles";
        let places = json!({ "globPattern": PLACES, "kind": APPEARS_OR_DISAPPEARS });
        let options = json!({ "watchers": [{ "globPattern": WATCHED }, places] });
        let registration = json!({ "id": "files", "method": method, "registerOptions": options });
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": self.requests,
            "method": "client/registerCapability",
            "params": { "registrations": [registration] },
        }))
    }

    fn change(&mut self, params: &Value) -> io::Result<()> {
        let Ok(path) = path_of(params) else { return Ok(()) };
        let Some(document) = self.documents.get_mut(&path) else { return Ok(()) };
        document.version = params["textDocument"]["version"].clone();
        let Some(mut text) = self.project.text(&path) else { return Ok(()) };
        for change in params["contentChanges"].as_array().into_iter().flatten() {
            let Some(new) = change["text"].as_str() else { continue };
            text = match change.get("range").and_then(|range| text.span(range)) {
                Some(span) => text.replaced(span, new),
                None => Text::new(new),
            };
        }
        self.write(&path, text);
        self.show_if_known(&path)
    }

    fn initialize(&mut self, params: &Value) -> Value {
        let folders = params["workspaceFolders"].as_array().into_iter().flatten();
        let folders = folders.filter_map(|folder| folder["uri"].as_str());
        let mut folders: Vec<PathBuf> =
            folders.filter_map(uri::to_path).map(PathBuf::from).collect();
        if folders.is_empty() {
            let root = params["rootUri"].as_str().and_then(uri::to_path);
            folders.extend(root.map(PathBuf::from));
        }
        self.folders = folders;
        self.options = params["initializationOptions"].clone();
        let abilities = &params["capabilities"];
        let edits = &abilities["workspace"]["workspaceEdit"];
        let operations = edits["resourceOperations"].as_array();
        let changes = edits["documentChanges"] == true;
        let item = &abilities["textDocument"]["completion"]["completionItem"];
        let watched = &abilities["workspace"]["didChangeWatchedFiles"];
        self.abilities = Abilities {
            snippets: item["snippetSupport"] == true,
            changes,
            moves: changes && operations.is_some_and(|list| list.iter().any(|o| o == "rename")),
            watches: watched["dynamicRegistration"] == true,
            progress: abilities["window"]["workDoneProgress"] == true,
            lenses: abilities["workspace"]["codeLens"]["refreshSupport"] == true,
        };
        self.load();
        self.is_ready = true;
        json!({
            "capabilities": {
                "positionEncoding": "utf-16",
                "textDocumentSync": { "openClose": true, "change": 2 },
                "completionProvider": { "triggerCharacters": [".", "'", "`", "$"] },
                "hoverProvider": true,
                "definitionProvider": true,
                "referencesProvider": true,
                "renameProvider": { "prepareProvider": true },
                "documentFormattingProvider": true,
                "codeLensProvider": {},
                "executeCommandProvider": { "commands": [bench::RUN], "workDoneProgress": true },
                "workspace": {
                    "workspaceFolders": { "supported": true, "changeNotifications": true },
                },
            },
            "serverInfo": { "name": "rustscape-lsp", "version": env!("CARGO_PKG_VERSION") },
        })
    }

    fn request(&mut self, method: &str, params: &Value) -> Answer {
        match method {
            "initialize" if self.is_ready => {
                Err(Refusal::new(Refusal::ENDING, "`initialize` comes only once"))
            }
            "initialize" => Ok(self.initialize(params)),
            "shutdown" => {
                self.is_ending = true;
                self.tests.cancel(|_| true);
                Ok(Value::Null)
            }
            "rustscape/text" => {
                let uri = params["uri"].as_str().ok_or_else(|| invalid("a URI is missing"))?;
                let path = uri::to_path(uri).ok_or_else(|| invalid("this is no text"))?;
                let text = self.project.text(&path);
                Ok(text.map_or(Value::Null, |text| text.source().into()))
            }
            "textDocument/codeLens" => {
                let path = path_of(params)?;
                Ok(self.lenses(&path, params))
            }
            "textDocument/formatting" => self.format(params),
            "textDocument/hover"
            | "textDocument/completion"
            | "textDocument/definition"
            | "textDocument/references"
            | "textDocument/prepareRename"
            | "textDocument/rename" => {
                let path = path_of(params)?;
                self.project.settle(&path);
                let Some(text) = self.project.text(&path) else { return Ok(Value::Null) };
                let offset = text.offset(&params["position"]);
                let offset = offset.ok_or_else(|| invalid("a position is missing"))?;
                if is_test(&path) && method == "textDocument/completion" {
                    return Ok(self.tests.benches.complete(&path, &text, offset));
                }
                self.at_place(method, params, (&path, &text, offset))
            }
            _ => {
                let text = format!("the method `{method}` is not known");
                Err(Refusal::new(Refusal::UNKNOWN_METHOD, text))
            }
        }
    }

    /// Answers a question about a place in a text.
    fn at_place(&self, method: &str, params: &Value, place: (&str, &Text, usize)) -> Answer {
        let (path, text, offset) = place;
        let files = &self.project.files;
        let refuse = |reason: String| Refusal::new(Refusal::FAILED, reason);
        Ok(match method {
            "textDocument/hover" => {
                let found = hover::hover(files, path, offset);
                found.map_or(Value::Null, |(span, shown)| {
                    let contents = json!({ "kind": "markdown", "value": shown });
                    json!({ "contents": contents, "range": text.range(span) })
                })
            }
            "textDocument/completion" => {
                complete::complete(files, path, offset, self.abilities.snippets).into()
            }
            "textDocument/definition" => {
                let found = files.at(path, offset);
                let place = found.and_then(|found| files.declaration(&found.target));
                place.map_or(Value::Null, |place| {
                    let span = Span::new(place.start, place.end);
                    self.location(&place.path, span)
                })
            }
            "textDocument/references" => {
                let Some(found) = files.at(path, offset) else { return Ok(json!([])) };
                let declared = files.declaration(&found.target);
                let with_declaration = params["context"]["includeDeclaration"] == true;
                let is_declaration = |path: &str, span: Span| {
                    declared.as_ref().is_some_and(|d| d.path == path && d.start == span.start)
                };
                let references = files.references(&found.target);
                let all = references.iter().flat_map(|(path, found)| {
                    found.iter().map(move |found| (path.as_str(), found.span))
                });
                let all = all.filter(|(p, span)| with_declaration || !is_declaration(p, *span));
                all.map(|(path, span)| self.location(path, span)).collect()
            }
            "textDocument/prepareRename" => {
                let found = rename::prepare(files, path, offset).map_err(refuse)?;
                let name = &text.source()[found.span.start..found.span.end];
                json!({ "range": text.range(found.span), "placeholder": name })
            }
            _ => {
                let name =
                    params["newName"].as_str().ok_or_else(|| invalid("a name is missing"))?;
                let renaming = rename::rename(files, path, offset, name).map_err(refuse)?;
                self.edit(&renaming, name).map_err(refuse)?
            }
        })
    }

    fn uri(&self, path: &str) -> String {
        self.documents.get(path).map_or_else(|| uri::from_path(path), |d| d.uri.clone())
    }

    fn location(&self, path: &str, span: Span) -> Value {
        let text = self.project.text(path).unwrap_or_else(|| Text::new(""));
        json!({ "uri": self.uri(path), "range": text.range(span) })
    }

    /// The changes of a new name for the editor.
    fn edit(&self, renaming: &rename::Renaming, name: &str) -> Result<Value, String> {
        if renaming.moved.is_some() && !self.abilities.moves {
            return Err("the name is also that of the file, and this editor cannot rename files \
                        in the same step"
                .to_owned());
        }
        let edits = |path: &str, spans: &[Span]| -> Vec<Value> {
            let text = self.project.text(path).unwrap_or_else(|| Text::new(""));
            let edit = |span: &Span| json!({ "range": text.range(*span), "newText": name });
            spans.iter().map(edit).collect()
        };
        let all = renaming.edits.iter().map(|(path, spans)| (path, edits(path, spans)));
        if !self.abilities.changes {
            let changes = all.map(|(path, edits)| (self.uri(path), Value::from(edits)));
            return Ok(json!({ "changes": Value::Object(changes.collect()) }));
        }
        let document = |path: &str| {
            let version = self.documents.get(path).map_or(Value::Null, |d| d.version.clone());
            json!({ "uri": self.uri(path), "version": version })
        };
        let mut changes: Vec<Value> = all
            .map(|(path, edits)| json!({ "textDocument": document(path), "edits": edits }))
            .collect();
        if let Some((from, to)) = &renaming.moved {
            changes.push(json!({
                "kind": "rename",
                "oldUri": self.uri(from),
                "newUri": uri::from_path(to),
            }));
        }
        Ok(json!({ "documentChanges": changes }))
    }

    fn format(&mut self, params: &Value) -> Answer {
        let path = path_of(params)?;
        if is_test(&path) {
            return Ok(json!([]));
        }
        self.project.settle(&path);
        let Some(text) = self.project.text(&path) else { return Ok(Value::Null) };
        let new = if is_scape(&path) {
            let Some(file) = self.project.files.files.file(&path) else { return Ok(Value::Null) };
            match format(file.parse()) {
                Ok(new) => Some(new),
                // The messages about the mistakes are already there.
                Err(FormatError::Syntax(_)) => None,
                Err(problem) => return Err(Refusal::new(Refusal::INTERNAL, problem.to_string())),
            }
        } else {
            crate::format::format(text.source())
        };
        let change = new.as_deref().and_then(|new| difference(text.source(), new));
        Ok(change.map_or_else(
            || json!([]),
            |(span, new)| json!([{ "range": text.range(span), "newText": new }]),
        ))
    }
}
