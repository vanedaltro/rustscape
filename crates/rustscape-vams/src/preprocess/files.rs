//! Finding and reading include files.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use rustscape_ir::Diagnostic;

use super::{MAX_INCLUDE_DEPTH, Preprocessor, standard};
use crate::source::decode;
use crate::token::{Token, TokenKind};

/// The most bytes of a file.
const LARGEST_FILE: u64 = 256 << 20;

/// A path without `.` and without `..` where that is possible.
fn tidy(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(result.components().next_back(), Some(Component::Normal(_))) =>
            {
                result.pop();
            }
            other => result.push(other),
        }
    }
    result
}

/// The spelling of a path in messages and for the names of texts.
fn spell(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

impl Preprocessor<'_> {
    /// Reads a file and reports if that fails.
    pub(super) fn load(&mut self, path: &Path, at: Option<Token>) -> Option<(Arc<str>, Arc<str>)> {
        let name: Arc<str> = spell(path).into();
        if let Some(text) = self.known.get(path) {
            return Some((name, Arc::clone(text)));
        }
        let mut bytes = Vec::new();
        // Some paths, such as those of devices, have no end.
        let read = std::fs::File::open(path)
            .and_then(|file| file.take(LARGEST_FILE + 1).read_to_end(&mut bytes));
        let message = match read {
            Ok(size) if size as u64 > LARGEST_FILE => {
                format!("cannot read `{name}`: it has more than 256 MiB")
            }
            Ok(_) => {
                let (text, latin) = decode(bytes);
                if latin {
                    let message = format!("`{name}` is not UTF-8 text and is read as Latin-1");
                    let warning = Diagnostic::warning("invalid-encoding", message);
                    self.out.reports.push(warning.help("save the file with the encoding UTF-8"));
                }
                let text: Arc<str> = text.into();
                self.known.insert(path.to_owned(), Arc::clone(&text));
                return Some((name, text));
            }
            Err(error) => format!("cannot read `{name}`: {error}"),
        };
        let error = Diagnostic::error("unreadable-file", message);
        match at {
            Some(token) => self.report(error, token, "included here"),
            None => self.out.reports.push(error),
        };
        None
    }

    /// Opens the file that a directive names.
    pub(super) fn include(&mut self, name: &str, at: Token) {
        let depth = self.frames.iter().filter(|frame| frame.file.is_some()).count();
        if depth > MAX_INCLUDE_DEPTH {
            let message = format!("more than {MAX_INCLUDE_DEPTH} files include each other");
            let error = Diagnostic::error("too-deep", message)
                .help("protect the file with `ifndef`, `define` and `endif`");
            self.report(error, at, "");
            return;
        }
        let errors = self.out.reports.error_count();
        if let Some((name, text)) = self.find(name, at) {
            self.open(name, &text, Some(at.span));
        } else if self.out.reports.error_count() == errors {
            // Otherwise the file is there but cannot be read.
            let error = Diagnostic::error("unknown-file", format!("cannot find `{name}`")).help(
                "the directory of the including file and the include directories are searched",
            );
            self.report(error, at, "included here");
        }
    }

    /// Looks beside the including file, in the given directories, among the
    /// given texts and last among the standard files.
    fn find(&mut self, name: &str, at: Token) -> Option<(Arc<str>, Arc<str>)> {
        let input = self.input;
        let own = self.frames.iter().rev().find_map(|frame| frame.file.as_ref())?;
        let own = PathBuf::from(self.out.sources.name(own.id));
        let beside = tidy(&own.parent().unwrap_or(Path::new("")).join(name));
        let given = [spell(&beside), spell(&tidy(Path::new(name)))];
        for wanted in &given {
            let texts = input.includes.iter().chain(&input.texts);
            for (other, text) in texts {
                if spell(&tidy(Path::new(other))) == *wanted {
                    return Some((other.as_str().into(), text.as_str().into()));
                }
            }
        }
        // A text that came from no file has no directory.
        let beside = self.known.contains_key(&own).then_some(beside);
        let elsewhere = input.directories.iter().map(|directory| tidy(&directory.join(name)));
        let mut paths = beside.into_iter().chain(elsewhere);
        if let Some(path) = paths.find(|path| self.known.contains_key(path) || path.is_file()) {
            return self.load(&path, Some(at));
        }
        let text = standard::text(name)?;
        let known = self.known.entry(PathBuf::from(format!("<{name}>")));
        Some((name.into(), Arc::clone(known.or_insert_with(|| text.into()))))
    }

    /// Reads the name in an include directive.
    pub(super) fn include_name(&mut self, directive: Token) -> Option<String> {
        let line = self.expanded_line(directive);
        let first = *line.first()?;
        let text = self.text(first);
        if first.kind == TokenKind::String {
            return Some(text.trim_matches('"').to_owned());
        }
        if text == "<" {
            let name: String = line[1..].iter().map(|token| self.text(*token)).collect();
            if let Some((name, _)) = name.split_once('>') {
                return Some(name.to_owned());
            }
        }
        let error = Diagnostic::error("unexpected", "expected the name of a file")
            .help("write the name in double quotes");
        self.report(error, first, "");
        None
    }
}
