//! An editor for tests, which starts the real program.

#![allow(dead_code)] // Each test uses a part of it.
#![allow(clippy::needless_pass_by_value)] // Values are written where they are used.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::{Value, json};

/// How long an answer may take, also on a busy computer.
const PATIENCE: Duration = Duration::from_secs(60);

pub struct Client {
    child: Child,
    input: Option<ChildStdin>,
    messages: Receiver<Value>,
    pub directory: PathBuf,
    requests: u64,
    /// The last messages about each file, with the version.
    pub shown: BTreeMap<String, (Value, Vec<Value>)>,
}

fn receive(input: &mut impl Read) -> Option<Value> {
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        input.read_exact(&mut byte).ok()?;
        header.extend(byte);
    }
    let header = String::from_utf8(header).unwrap();
    let length = header.trim().strip_prefix("Content-Length: ").unwrap();
    let mut body = vec![0; length.parse().unwrap()];
    input.read_exact(&mut body).ok()?;
    Some(serde_json::from_slice(&body).unwrap())
}

impl Client {
    /// Writes files into a new directory and opens it as a project.
    pub fn new(name: &str, files: &[(&str, &str)], options: Value) -> Self {
        let mut client = Self::without_start(name, files);
        client.initialize(options);
        client
    }

    pub fn without_start(name: &str, files: &[(&str, &str)]) -> Self {
        Self::with_arguments(&Self::directory(name, files), &[])
    }

    /// A new directory with some files.
    pub fn directory(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lsp-{name}"));
        drop(fs::remove_dir_all(&directory));
        fs::create_dir_all(&directory).unwrap();
        for (path, text) in files {
            let path = directory.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        directory
    }

    /// Starts the program for a directory, in this directory as many editors
    /// do.
    pub fn with_arguments(directory: &Path, arguments: &[&OsStr]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rustscape-lsp"))
            .arg("--stdio")
            .args(arguments)
            .current_dir(directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (sender, messages) = channel();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        std::thread::spawn(move || {
            while let Some(message) = receive(&mut output) {
                if sender.send(message).is_err() {
                    break;
                }
            }
        });
        let input = child.stdin.take();
        let directory = directory.to_owned();
        Self { child, input, messages, directory, requests: 0, shown: BTreeMap::new() }
    }

    pub fn initialize(&mut self, options: Value) -> Value {
        let folder = json!({ "uri": self.uri(""), "name": "test" });
        let edits = json!({ "documentChanges": true, "resourceOperations": ["rename"] });
        let item = json!({ "completionItem": { "snippetSupport": true } });
        let answer = self.request(
            "initialize",
            json!({
                "processId": null,
                "workspaceFolders": [folder],
                "initializationOptions": options,
                "capabilities": {
                    "workspace": { "workspaceEdit": edits },
                    "textDocument": { "completion": item },
                },
            }),
        );
        self.notify("initialized", json!({}));
        answer
    }

    pub fn uri(&self, path: &str) -> String {
        let path = self.directory.join(path);
        let path = path.to_str().unwrap().replace('\\', "/");
        let path = path.trim_end_matches('/');
        // A letter of a drive on Windows; other paths of tests need no escapes.
        let path = path.replace(':', "%3A").replace(' ', "%20");
        if path.starts_with('/') { format!("file://{path}") } else { format!("file:///{path}") }
    }

    pub fn stored(&self, path: &str) -> String {
        fs::read_to_string(self.directory.join(path)).unwrap()
    }

    fn send(&mut self, message: &Value) {
        let body = message.to_string();
        let input = self.input.as_mut().unwrap();
        write!(input, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        input.flush().unwrap();
    }

    pub fn notify(&mut self, method: &str, params: Value) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// Takes the next message and remembers those about files.
    pub fn next(&mut self) -> Value {
        let message = self.messages.recv_timeout(PATIENCE);
        let message = message.unwrap_or_else(|_| panic!("silence after {:?}", self.shown));
        assert_ne!(message["method"], "window/logMessage", "{message}");
        if message["method"] == "textDocument/publishDiagnostics" {
            let params = &message["params"];
            let list = params["diagnostics"].as_array().unwrap().clone();
            let uri = params["uri"].as_str().unwrap().to_owned();
            self.shown.insert(uri, (params["version"].clone(), list));
        }
        message
    }

    /// The whole answer to a request.
    pub fn answer(&mut self, method: &str, params: Value) -> Value {
        let id = self.ask(method, params);
        self.answer_to(id)
    }

    /// Sends a request without waiting, and gives its number.
    pub fn ask(&mut self, method: &str, params: Value) -> u64 {
        self.requests += 1;
        let id = self.requests;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        id
    }

    pub fn answer_to(&mut self, id: u64) -> Value {
        self.until(|message| message["id"] == id && message.get("method").is_none())
    }

    /// Waits for a message.
    pub fn until(&mut self, fits: impl Fn(&Value) -> bool) -> Value {
        loop {
            let message = self.next();
            if fits(&message) {
                return message;
            }
        }
    }

    pub fn request(&mut self, method: &str, params: Value) -> Value {
        let mut answer = self.answer(method, params);
        assert_eq!(answer.get("error"), None, "{method}");
        answer["result"].take()
    }

    /// Opens a file with its stored text.
    pub fn open(&mut self, path: &str) {
        let text = self.stored(path);
        let document = json!({
            "uri": self.uri(path),
            "languageId": "scape",
            "version": 1,
            "text": text,
        });
        self.notify("textDocument/didOpen", json!({ "textDocument": document }));
    }

    /// Replaces the whole text of an open file.
    pub fn change(&mut self, path: &str, version: i64, text: &str) {
        let document = json!({ "uri": self.uri(path), "version": version });
        let changes = json!([{ "text": text }]);
        let params = json!({ "textDocument": document, "contentChanges": changes });
        self.notify("textDocument/didChange", params);
    }

    /// Waits until the messages about a file fit, and returns them.
    pub fn wait(&mut self, path: &str, fits: impl Fn(&Value, &[Value]) -> bool) -> Vec<Value> {
        let uri = self.uri(path);
        loop {
            if let Some((version, list)) = self.shown.get(&uri)
                && fits(version, list)
            {
                return list.clone();
            }
            self.next();
        }
    }

    /// The parameters of a request about the place `inside` characters after the
    /// beginning of the occurrence of a text with a number, in a stored file.
    pub fn at(&self, path: &str, text: &str, number: usize) -> Value {
        let stored = self.stored(path);
        let (offset, _) = stored.match_indices(text).nth(number).unwrap();
        self.position(path, &stored, offset)
    }

    pub fn position(&self, path: &str, text: &str, offset: usize) -> Value {
        let line = text[..offset].matches('\n').count();
        let start = text[..offset].rfind('\n').map_or(0, |end| end + 1);
        let character = text[start..offset].encode_utf16().count();
        json!({
            "textDocument": { "uri": self.uri(path) },
            "position": { "line": line, "character": character },
        })
    }

    /// Says goodbye and returns the exit code.
    pub fn end(mut self) -> Option<i32> {
        self.request("shutdown", Value::Null);
        self.notify("exit", Value::Null);
        self.input = None;
        self.child.wait().unwrap().code()
    }

    /// Ends the input without a goodbye.
    pub fn leave(mut self) -> Option<i32> {
        self.input = None;
        self.child.wait().unwrap().code()
    }

    /// Sends bytes as they are.
    pub fn raw(&mut self, bytes: &[u8]) {
        let input = self.input.as_mut().unwrap();
        input.write_all(bytes).unwrap();
        input.flush().unwrap();
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.input = None;
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

/// The text of a range in a text.
pub fn text_of<'t>(text: &'t str, range: &Value) -> &'t str {
    &text[offset(text, &range["start"])..offset(text, &range["end"])]
}

pub fn offset(text: &str, position: &Value) -> usize {
    let line = usize::try_from(position["line"].as_u64().unwrap()).unwrap();
    let start: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
    let mut rest = position["character"].as_u64().unwrap();
    for (index, sign) in text[start..].char_indices() {
        if rest == 0 {
            return start + index;
        }
        rest -= sign.len_utf16() as u64;
    }
    text.len()
}

/// A text after some edits.
pub fn edited(text: &str, edits: &Value) -> String {
    let mut edits: Vec<(usize, usize, &str)> = edits
        .as_array()
        .unwrap()
        .iter()
        .map(|edit| {
            let (start, end) = (&edit["range"]["start"], &edit["range"]["end"]);
            (offset(text, start), offset(text, end), edit["newText"].as_str().unwrap())
        })
        .collect();
    edits.sort_unstable();
    let mut result = String::new();
    let mut done = 0;
    for (start, end, new) in edits {
        assert!(done <= start, "edits overlap");
        result += &text[done..start];
        result += new;
        done = end;
    }
    result + &text[done..]
}
