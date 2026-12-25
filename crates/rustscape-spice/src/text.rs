//! Reading files and turning them into statements.
//!
//! A statement is a line with its continuations and without comments. Files can
//! come from anywhere, so nothing outside the allowed directories is opened, and
//! there are limits for their size, number and nesting.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape_ir::{Diagnostic, Origin};

use crate::Dialect;
use crate::token::{Kind, Token, check_closed, tokenize};

/// How many bytes all files may have together, each as often as it is read.
const BYTES: usize = 16 << 20;
/// How many lines with content all files may have together.
const LINES: usize = 500_000;
/// How many files may be read, each as often as it is included.
const FILES: usize = 2_000;
/// How deeply files may include each other.
const DEPTH: usize = 32;

/// A position in a statement, as lines and columns from one.
#[derive(Debug, Clone, Copy)]
struct Piece {
    /// Where the piece begins in the statement.
    start: usize,
    line: u32,
    column: u32,
}

/// A line with everything that continues it.
#[derive(Debug, Clone)]
pub(crate) struct Statement {
    pub file: Arc<str>,
    pub text: Vec<char>,
    pieces: Vec<Piece>,
}

impl Statement {
    fn new(file: &Arc<str>) -> Self {
        Self { file: Arc::clone(file), text: Vec::new(), pieces: Vec::new() }
    }

    /// Adds the part of a line that begins at a column, counted from zero.
    fn add(&mut self, text: &[char], line: usize, column: usize) {
        if !self.text.is_empty() {
            self.text.push(' ');
        }
        let small = |number: usize| u32::try_from(number + 1).unwrap_or(u32::MAX);
        self.pieces.push(Piece {
            start: self.text.len(),
            line: small(line),
            column: small(column),
        });
        self.text.extend_from_slice(text);
    }

    /// Where a character stands in its file.
    pub fn place(&self, position: usize) -> Origin {
        let index = self.pieces.partition_point(|piece| piece.start <= position);
        let piece = self.pieces.get(index.saturating_sub(1)).copied();
        let piece = piece.unwrap_or(Piece { start: 0, line: 1, column: 1 });
        let offset = u32::try_from(position.saturating_sub(piece.start)).unwrap_or(0);
        Origin::Source {
            file: Arc::clone(&self.file),
            line: piece.line,
            column: piece.column.saturating_add(offset),
        }
    }

    /// A statement that did not come from a file, such as a value given by the
    /// user.
    pub fn made(name: &str, text: &str) -> Self {
        let mut statement = Self::new(&name.into());
        statement.add(&text.chars().collect::<Vec<_>>(), 0, 0);
        statement
    }

    /// A statement that stands for something in a file, so that all of it has
    /// the place of this.
    pub fn standing_for(place: &Origin, text: &str) -> Self {
        let Origin::Source { file, line, column } = place else { return Self::made("", text) };
        let text: Vec<char> = text.chars().collect();
        let (line, column) = (*line, *column);
        let pieces = (0..text.len()).map(|start| Piece { start, line, column }).collect();
        Self { file: Arc::clone(file), text, pieces }
    }
}

/// The text of all files, for messages.
#[derive(Debug, Clone, Default)]
pub(crate) struct Texts(BTreeMap<Arc<str>, Arc<str>>);

impl Texts {
    /// A line, counted from one.
    pub fn line(&self, file: &str, line: u32) -> Option<&str> {
        let index = usize::try_from(line.checked_sub(1)?).ok()?;
        self.0.get(file)?.lines().nth(index)
    }

    /// Adds the source line to a message, if it is known.
    pub fn explain(&self, message: Diagnostic) -> Diagnostic {
        let line = match message.labels.first() {
            Some((Origin::Source { file, line, .. }, _)) if message.excerpt.is_none() => {
                self.line(file, *line)
            }
            _ => None,
        };
        // A line can be as long as a file; nobody reads that.
        match line.filter(|line| line.len() <= 500).map(str::to_owned) {
            Some(line) => message.with_excerpt(line),
            None => message,
        }
    }
}

/// Bytes as text. Old netlists are not always UTF-8; every byte of others is
/// taken as one character of Latin-1, where the micro sign is.
fn decode(bytes: Vec<u8>) -> String {
    let text = String::from_utf8(bytes);
    let text = text.unwrap_or_else(|e| e.into_bytes().into_iter().map(char::from).collect());
    text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text)
}

/// Where a line ends if a comment begins in it.
fn comment(text: &[char], dialect: Dialect) -> usize {
    let mut quote = None;
    for (k, &c) in text.iter().enumerate() {
        if let Some(open) = quote {
            if c == open {
                quote = None;
            }
            continue;
        }
        let after_blank = k == 0 || text[k - 1].is_whitespace() || text[k - 1] == ',';
        match c {
            '"' | '\'' => quote = Some(c),
            ';' => return k,
            '$' if dialect == Dialect::Ngspice && after_blank => return k,
            '/' if dialect == Dialect::Ngspice && text.get(k + 1) == Some(&'/') => return k,
            _ => {}
        }
    }
    text.len()
}

/// What reading one file is about.
struct Job<'a> {
    /// The directory of the file, if it has one.
    folder: Option<&'a Path>,
    /// Read only this section of a library.
    section: Option<&'a str>,
    /// The first line is a title.
    titled: bool,
    depth: usize,
}

/// Reads files with everything they include.
pub(crate) struct Reader<'a> {
    dialect: Dialect,
    /// Directories from which files may be read, without links.
    allowed: Vec<PathBuf>,
    /// Directories that are searched after that of the file.
    libraries: &'a [PathBuf],
    bytes: usize,
    files: usize,
    /// The name of the main file in messages.
    pub name: String,
    pub title: String,
    pub statements: Vec<Statement>,
    pub texts: Texts,
    pub errors: Vec<Diagnostic>,
}

fn unreadable(text: String) -> Diagnostic {
    Diagnostic::error("unreadable", text)
}

impl<'a> Reader<'a> {
    pub fn new(dialect: Dialect, libraries: &'a [PathBuf]) -> Self {
        let allowed = libraries.iter().filter_map(|path| path.canonicalize().ok()).collect();
        Self {
            dialect,
            allowed,
            libraries,
            bytes: 0,
            files: 0,
            name: String::new(),
            title: String::new(),
            statements: Vec::new(),
            texts: Texts::default(),
            errors: Vec::new(),
        }
    }

    /// Reads the main file. Its directory is allowed for what it includes.
    pub fn open(&mut self, path: &Path) -> Result<(), Diagnostic> {
        let real = path.canonicalize().map_err(|problem| {
            unreadable(format!("cannot open `{}`: {problem}", path.display()))
        })?;
        let text = self.load(&real, path)?;
        let folder = real.parent().map(Path::to_owned);
        self.allowed.extend(folder.clone());
        let job = Job { folder: path.parent(), section: None, titled: true, depth: 0 };
        self.text(&path.display().to_string(), text, &job);
        Ok(())
    }

    /// Reads a text as the main file. It can include files of the libraries.
    pub fn given(&mut self, name: &str, text: &str) -> Result<(), Diagnostic> {
        self.count(text.len())?;
        self.text(
            name,
            text.to_owned(),
            &Job { folder: None, section: None, titled: true, depth: 0 },
        );
        Ok(())
    }

    fn count(&mut self, bytes: usize) -> Result<(), Diagnostic> {
        self.bytes = self.bytes.saturating_add(bytes);
        self.files += 1;
        if self.bytes > BYTES {
            let text = format!("the files of this netlist have more than {BYTES} bytes together");
            return Err(Diagnostic::error("too-large", text));
        }
        if self.files > FILES {
            let text = format!("this netlist includes more than {FILES} files");
            return Err(Diagnostic::error("too-large", text));
        }
        Ok(())
    }

    /// The text of a file. `shown` is its name in messages.
    fn load(&mut self, path: &Path, shown: &Path) -> Result<String, Diagnostic> {
        let failed = |problem: std::io::Error| {
            unreadable(format!("cannot read `{}`: {problem}", shown.display()))
        };
        // Opening a pipe or a device could wait forever.
        if !path.metadata().map_err(failed)?.is_file() {
            return Err(unreadable(format!("`{}` is not a file", shown.display())));
        }
        let mut bytes = Vec::new();
        let left = BYTES.saturating_sub(self.bytes) as u64;
        File::open(path)
            .and_then(|file| file.take(left + 1).read_to_end(&mut bytes))
            .map_err(failed)?;
        self.count(bytes.len())?;
        Ok(decode(bytes))
    }

    /// Finds an included file. It must be below an allowed directory.
    fn find(&self, name: &str, folder: Option<&Path>) -> Result<(PathBuf, PathBuf), Diagnostic> {
        // Many netlists were written on Windows.
        let name = if cfg!(windows) { name.to_owned() } else { name.replace('\\', "/") };
        let folders = folder.into_iter().chain(self.libraries.iter().map(PathBuf::as_path));
        let mut outside = false;
        for folder in folders {
            let shown = if folder.as_os_str().is_empty() {
                PathBuf::from(&name)
            } else {
                folder.join(&name)
            };
            let Ok(real) = shown.canonicalize() else { continue };
            if self.allowed.iter().any(|allowed| real.starts_with(allowed)) {
                return Ok((real, shown));
            }
            outside = true;
        }
        if outside {
            let text = format!("`{name}` is outside the directory of the netlist");
            return Err(Diagnostic::error("not-allowed", text)
                .help("name its directory as a library to allow this"));
        }
        let error = unreadable(format!("cannot find the file `{name}`"));
        Err(if folder.is_none() && self.libraries.is_empty() {
            error.help("a netlist that is not a file can include only files of libraries")
        } else {
            error.help("it is looked for beside the file that includes it and in the libraries")
        })
    }

    fn text(&mut self, name: &str, text: String, job: &Job) {
        let file: Arc<str> = name.into();
        let text: Arc<str> = text.into();
        self.texts.0.insert(Arc::clone(&file), Arc::clone(&text));
        let mut lines = text.lines().enumerate();
        if job.titled {
            name.clone_into(&mut self.name);
            lines.next().map_or("", |(_, line)| line.trim()).clone_into(&mut self.title);
        }
        let mut state = Sections { wanted: job.section, active: job.section.is_none(), open: None };
        let mut statement: Option<Statement> = None;
        for (number, line) in lines {
            let chars: Vec<char> = line.chars().collect();
            let start = chars.iter().position(|c| !c.is_whitespace()).unwrap_or(chars.len());
            let end = start + comment(&chars[start..], self.dialect);
            let text = &chars[start..end];
            // A comment between a line and its continuation separates nothing.
            if text.is_empty() || text[0] == '*' {
                continue;
            }
            if text[0] == '+'
                && let Some(statement) = &mut statement
            {
                statement.add(&text[1..], number, start + 1);
                continue;
            }
            if let Some(statement) = statement.take()
                && !self.take(statement, job, &mut state)
            {
                return;
            }
            statement = Some(Statement::new(&file));
            if let Some(statement) = &mut statement {
                statement.add(text, number, start);
            }
        }
        if let Some(statement) = statement
            && !self.take(statement, job, &mut state)
        {
            return;
        }
        if let Some((name, place)) = state.open {
            let text = format!("the section `{name}` has no `.endl`");
            self.errors.push(Diagnostic::error("missing-end", text).at(&place, "begins here"));
        } else if let Some(wanted) = job.section
            && !state.active
        {
            let text = format!("`{file}` has no section `{wanted}`");
            self.errors.push(Diagnostic::error("unknown-name", text));
        }
    }

    /// Uses a statement. Returns whether to go on with the file.
    fn take(&mut self, statement: Statement, job: &Job, state: &mut Sections) -> bool {
        let word = |statement: &Statement| -> String {
            let text = statement.text.iter().take_while(|c| !c.is_whitespace());
            text.map(char::to_ascii_lowercase).collect()
        };
        let command = if statement.text[0] == '.' { word(&statement) } else { String::new() };
        match command.as_str() {
            ".lib" => return self.library(&statement, job, state),
            ".endl" => {
                if state.open.take().is_none() {
                    let error = Diagnostic::error("stray-end", "`.endl` closes no section");
                    self.errors.push(error.at(&statement.place(0), "here"));
                }
                return true;
            }
            _ if !state.reads() => return true,
            ".include" | ".inc" | ".incl" => {
                let tokens = tokenize(&statement);
                let place = statement.place(0);
                if let Err(error) = check_closed(&statement, &tokens) {
                    self.errors.push(error);
                } else if let [_, name] = tokens.as_slice() {
                    self.include(&name.original(&statement), None, &place, job);
                } else {
                    let error = Diagnostic::error("argument-count", "`.include` needs one file");
                    let error = error.at(&place, "here");
                    self.errors.push(error.help("a name with blanks needs quotes"));
                }
                return true;
            }
            ".end" => return false,
            _ => {}
        }
        if self.statements.len() >= LINES {
            let text = format!("this netlist has more than {LINES} statements");
            self.errors.push(Diagnostic::error("too-large", text).at(&statement.place(0), "here"));
            return false;
        }
        self.statements.push(statement);
        true
    }

    /// Handles `.lib`, which begins a section or reads one of another file.
    fn library(&mut self, statement: &Statement, job: &Job, state: &mut Sections) -> bool {
        let tokens = tokenize(statement);
        let place = statement.place(0);
        let one_is_file = self.dialect != Dialect::Ngspice
            || tokens.get(1).is_some_and(|token| token.kind == Kind::Quoted);
        match tokens.as_slice() {
            [_, file, section] => {
                if state.reads() {
                    let section = section.text.clone();
                    self.include(&file.original(statement), Some(&section), &place, job);
                }
            }
            [_, file] if one_is_file => {
                if state.reads() {
                    self.include(&file.original(statement), None, &place, job);
                }
            }
            [_, Token { text, .. }] => {
                if let Some((other, before)) = &state.open {
                    let message = format!("the section `{other}` has no `.endl`");
                    let error = Diagnostic::error("missing-end", message);
                    self.errors.push(error.at(before, "begins here").at(&place, "the next begins"));
                    return false;
                }
                state.active |= state.wanted == Some(text);
                state.open = Some((text.clone(), place));
            }
            _ => {
                let error =
                    Diagnostic::error("argument-count", "`.lib` needs a file and a section");
                self.errors.push(error.at(&place, "here"));
            }
        }
        true
    }

    fn include(&mut self, name: &str, section: Option<&str>, place: &Origin, job: &Job) {
        let result = (|| {
            if job.depth >= DEPTH {
                let text = format!("files include each other more than {DEPTH} times");
                return Err(Diagnostic::error("too-deep", text));
            }
            let (real, shown) = self.find(name, job.folder)?;
            let text = self.load(&real, &shown)?;
            Ok((shown, text))
        })();
        match result {
            Ok((shown, text)) => {
                let before = self.errors.len();
                let folder = shown.parent();
                let inner = Job { folder, section, titled: false, depth: job.depth + 1 };
                self.text(&shown.display().to_string(), text, &inner);
                // A missing section is a mistake of the line that asks for it.
                for error in &mut self.errors[before..] {
                    if error.labels.is_empty() {
                        *error = error.clone().at(place, "asked for here");
                    }
                }
            }
            Err(error) => self.errors.push(error.at(place, "included here")),
        }
    }
}

/// Which parts of a library are read.
struct Sections<'a> {
    wanted: Option<&'a str>,
    /// Whether the wanted section was found.
    active: bool,
    /// The section that the present line is in, and where it begins.
    open: Option<(String, Origin)>,
}

impl Sections<'_> {
    /// Whether the present line counts. Without a wanted section, those that
    /// have a name wait for somebody to ask for them.
    fn reads(&self) -> bool {
        match (&self.wanted, &self.open) {
            (None, open) => open.is_none(),
            (Some(wanted), Some((open, _))) => wanted == open,
            (Some(_), None) => false,
        }
    }
}
