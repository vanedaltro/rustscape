//! The preprocessor: compiler directives, macros and include files.
//!
//! It turns the source texts into one sequence of tokens. Every token of a
//! text appears in it exactly once, those of directives and unused parts as
//! tokens that the parser passes over, so nothing is lost. The replacement of
//! a macro follows the tokens of its use.
//!
//! Work is done with a stack of open texts and replacements, not by functions
//! that call themselves, so nesting cannot exhaust the program's stack.

mod directives;
mod files;
mod keywords;
mod macros;
mod standard;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use rustscape_ir::Diagnostic;

use crate::lexer::{LexError, tokenize};
use crate::report::{Reported, Reports, locate};
use crate::source::{FileId, Sources, Span};
use crate::token::{ExpansionId, Expansions, Token, TokenKind};
use keywords::{Edition, is_keyword};
use macros::Macro;

/// Files that may include each other.
pub const MAX_INCLUDE_DEPTH: usize = 64;

/// Macros that may use each other.
pub const MAX_MACRO_DEPTH: usize = 200;

/// Tokens that one compilation may have, including those of replacements. A
/// large transistor model has some hundred thousand.
const MAX_TOKENS: usize = 8_000_000;

/// Texts that one compilation may open.
const MAX_FILES: usize = 20_000;

/// What the preprocessor starts from.
#[derive(Debug, Clone, Default)]
pub(crate) struct Input {
    /// The texts to compile, in order: name and text.
    pub texts: Vec<(String, String)>,
    /// A text before all others, with the modules for parts of circuit
    /// simulators.
    pub parts: Option<(String, String)>,
    /// What offers parts of netlists.
    pub circuits: Vec<Arc<dyn rustscape_ir::Guest>>,
    /// Files to compile after them.
    pub files: Vec<PathBuf>,
    /// What files contain in place of what is stored.
    pub unsaved: Vec<(PathBuf, String)>,
    /// Texts that can be included, by name.
    pub includes: Vec<(String, String)>,
    /// Directories searched for included files.
    pub directories: Vec<PathBuf>,
    /// Macros defined at the start.
    pub defines: Vec<(String, String)>,
    /// What `$simparam` gives, by name.
    pub simulator: BTreeMap<String, f64>,
}

/// What directives say about the text after them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    /// Unit and precision of times in seconds, from `timescale`.
    pub timescale: Option<(f64, f64)>,
    /// The type of nets without a declaration, from `default_nettype`;
    /// nothing if such nets are forbidden.
    pub implicit_nets: ImplicitNets,
    /// Within `celldefine`.
    pub cell: bool,
    /// The rise and fall time in seconds of transitions that give none, from
    /// `default_transition`.
    pub transition: Option<f64>,
    /// What unconnected inputs are pulled to, from `unconnected_drive`.
    pub unconnected: Option<bool>,
    /// The discipline of digital nets that have none, from
    /// `default_discipline`.
    pub discipline: Option<std::sync::Arc<str>>,
}

/// What a net without a declaration is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImplicitNets {
    /// An interconnection.
    #[default]
    Wire,
    /// A net type of the digital language, by its name.
    Digital(&'static str),
    /// An error.
    Forbidden,
}

/// The result of the preprocessor.
#[derive(Debug, Default)]
pub(crate) struct Preprocessed {
    pub sources: Sources,
    pub expansions: Expansions,
    pub tokens: Vec<Token>,
    /// The settings from a token on, in rising order.
    pub settings: Vec<(usize, Settings)>,
    pub reports: Reports,
}

/// One open text or replacement.
struct Frame {
    tokens: Arc<[Token]>,
    position: usize,
    file: Option<OpenFile>,
}

struct OpenFile {
    id: FileId,
    /// How many conditions were open before it.
    conditions: usize,
}

/// One `ifdef` that is not finished.
struct Condition {
    /// The directive.
    at: Token,
    /// Its text is used.
    active: bool,
    /// One of its parts was used already.
    done: bool,
    /// Everything around it is used.
    outer: bool,
    /// The `else`, after which only the end can follow.
    otherwise: Option<Token>,
}

struct Preprocessor<'i> {
    input: &'i Input,
    out: Preprocessed,
    current: Settings,
    macros: HashMap<Arc<str>, Arc<Macro>>,
    frames: Vec<Frame>,
    conditions: Vec<Condition>,
    editions: Vec<(Token, Edition)>,
    /// A token that was read too early.
    returned: Option<Token>,
    /// Tokens with a mistake. They matter only where they are used.
    problems: HashMap<Span, LexError>,
    /// Within a module or another design element.
    element: bool,
    /// Tokens produced so far, also by replacements that leave nothing.
    work: usize,
    known: HashMap<PathBuf, Arc<str>>,
    /// The reserved words of the present text without a directive.
    edition: Edition,
}

/// Whether a text is a program in the digital language alone, by the ending of
/// its name.
pub(crate) fn is_digital(name: &str) -> bool {
    let ending = std::path::Path::new(name).extension();
    ending.is_some_and(|ending| ending.eq_ignore_ascii_case("v"))
}

fn edition(name: &str) -> Edition {
    if is_digital(name) { Edition::Verilog2005 } else { Edition::Ams2023 }
}

/// Whether any edition reserves a word.
pub(crate) fn is_reserved(word: &str) -> bool {
    is_keyword(word, Edition::Ams2023)
}

/// Runs the preprocessor. It always succeeds; mistakes are in the reports.
pub(crate) fn preprocess(input: &Input) -> Preprocessed {
    let unsaved = input.unsaved.iter().map(|(path, text)| (path.clone(), text.as_str().into()));
    let mut preprocessor = Preprocessor {
        input,
        out: Preprocessed::default(),
        current: Settings::default(),
        macros: HashMap::new(),
        frames: Vec::new(),
        conditions: Vec::new(),
        editions: Vec::new(),
        returned: None,
        problems: HashMap::new(),
        element: false,
        work: 0,
        known: unsaved.collect(),
        edition: Edition::Ams2023,
    };
    preprocessor.predefine();
    if let Some((name, text)) = &input.parts {
        preprocessor.open(name.as_str().into(), &text.as_str().into(), None);
        preprocessor.run();
    }
    for (name, text) in &input.texts {
        preprocessor.edition = edition(name);
        preprocessor.open(name.as_str().into(), &text.as_str().into(), None);
        preprocessor.run();
    }
    for path in &input.files {
        if let Some((name, text)) = preprocessor.load(path, None) {
            preprocessor.edition = edition(&name);
            preprocessor.open(name, &text, None);
            preprocessor.run();
        }
    }
    if let Some((token, _)) = preprocessor.editions.first() {
        let token = *token;
        let error = Diagnostic::error("missing-end", "`begin_keywords` has no `end_keywords`");
        preprocessor.report(error, token, "begins here");
    }
    preprocessor.out
}

impl Preprocessor<'_> {
    fn text(&self, token: Token) -> &str {
        self.out.sources.text(token.span)
    }

    fn report(&mut self, diagnostic: Diagnostic, token: Token, label: &str) -> Reported {
        let diagnostic = locate(diagnostic, &self.out.sources, &self.out.expansions, token, label);
        self.out.reports.push(diagnostic)
    }

    fn error(&mut self, code: &'static str, token: Token, message: impl Into<String>) {
        if self.out.reports.is_full() {
            return;
        }
        self.report(Diagnostic::error(code, message), token, "");
    }

    /// Opens a text, whose tokens come next.
    fn open(&mut self, name: Arc<str>, text: &Arc<str>, included: Option<Span>) {
        if self.out.sources.len() >= MAX_FILES || text.len() >= u32::MAX as usize {
            self.give_up("too many or too large files");
            return;
        }
        let id = self.out.sources.add(name, Arc::clone(text), included);
        let (tokens, errors) = tokenize(id, text);
        self.problems.extend(errors.into_iter().map(|(index, error)| (tokens[index].span, error)));
        let file = OpenFile { id, conditions: self.conditions.len() };
        self.frames.push(Frame { tokens: tokens.into(), position: 0, file: Some(file) });
    }

    /// Ends the compilation because a limit is exceeded.
    fn give_up(&mut self, reason: &str) {
        let error = Diagnostic::error("too-large", format!("the program is too large: {reason}"));
        match self.out.tokens.last() {
            Some(token) => {
                let token = *token;
                self.report(error, token, "the last part that was read");
            }
            None => {
                self.out.reports.push(error);
            }
        }
        self.frames.clear();
        self.conditions.clear();
        self.returned = None;
    }

    /// Counts new tokens, and ends the compilation if there are too many.
    fn count(&mut self, tokens: usize) -> bool {
        self.work += tokens + 1;
        if self.work > MAX_TOKENS {
            self.give_up("macros or include files make too many tokens");
            return false;
        }
        true
    }

    /// The next token of the innermost open text or replacement.
    fn next_here(&mut self) -> Option<Token> {
        if let Some(token) = self.returned.take() {
            return Some(token);
        }
        let frame = self.frames.last_mut()?;
        let token = *frame.tokens.get(frame.position)?;
        frame.position += 1;
        Some(token)
    }

    /// The next token, also after the end of replacements, but not after the
    /// end of a file.
    fn next_in_file(&mut self) -> Option<Token> {
        loop {
            if let Some(token) = self.next_here() {
                return Some(token);
            }
            if self.frames.last()?.file.is_some() {
                return None;
            }
            self.frames.pop();
        }
    }

    /// Whether the conditional directives leave the current text in.
    fn active(&self) -> bool {
        self.conditions.last().is_none_or(|condition| condition.active)
    }

    fn run(&mut self) {
        while !self.frames.is_empty() {
            if let Some(token) = self.next_in_file() {
                if !self.count(0) {
                    return;
                }
                if token.kind == TokenKind::Accent {
                    self.accent(token);
                } else if self.active() {
                    self.emit(token);
                } else {
                    self.emit_as(token, TokenKind::Skipped);
                }
            } else {
                self.close_file();
            }
        }
    }

    fn close_file(&mut self) {
        let Some(Frame { file: Some(file), .. }) = self.frames.pop() else { return };
        while self.conditions.len() > file.conditions {
            let Some(condition) = self.conditions.pop() else { break };
            let error = Diagnostic::error("missing-end", "a condition has no `endif`")
                .help("add `endif` with a grave accent in the same file");
            self.report(error, condition.at, "begins here");
        }
    }

    /// Puts a token into the result.
    fn emit(&mut self, token: Token) {
        if let Some((code, message)) = self.problems.get(&token.span) {
            let (code, message) = (*code, message.clone());
            if code == "continued-text" {
                self.report(Diagnostic::warning("continued-text", message), token, "");
            } else {
                self.error(code, token, message);
            }
        }
        let kind = match token.kind {
            TokenKind::LineEnd => TokenKind::Space,
            TokenKind::Continuation => {
                self.error("invalid-character", token, "a line can only continue in a macro");
                TokenKind::Space
            }
            TokenKind::Identifier => {
                let edition = self.editions.last().map_or(self.edition, |(_, edition)| *edition);
                let text = self.out.sources.text(token.span);
                if is_keyword(text, edition) {
                    match text {
                        "module" | "macromodule" | "connectmodule" | "primitive" | "config"
                        | "paramset" | "connectrules" => self.element = true,
                        "endmodule" | "endprimitive" | "endconfig" | "endparamset"
                        | "endconnectrules" => self.element = false,
                        _ => {}
                    }
                    TokenKind::Keyword
                } else {
                    TokenKind::Identifier
                }
            }
            kind => kind,
        };
        self.put(Token { kind, ..token });
    }

    /// Puts a token into the result as something the parser passes over.
    fn emit_as(&mut self, token: Token, kind: TokenKind) {
        let kind = match token.kind {
            TokenKind::Space | TokenKind::LineEnd => TokenKind::Space,
            TokenKind::Comment => TokenKind::Comment,
            _ => kind,
        };
        self.put(Token { kind, ..token });
    }

    fn put(&mut self, token: Token) {
        if !token.replaced || !token.kind.is_trivia() {
            self.out.tokens.push(token);
        }
    }

    /// The settings from the next token on.
    fn settle(&mut self) {
        let at = self.out.tokens.len();
        self.out.settings.push((at, self.current.clone()));
    }
}

impl Preprocessed {
    /// The settings that hold at a token.
    #[cfg(test)]
    pub fn settings_at(&self, token: usize) -> Settings {
        let after = self.settings.partition_point(|(start, _)| *start <= token);
        after.checked_sub(1).map_or_else(Settings::default, |index| self.settings[index].1.clone())
    }

    /// Puts the text of a file together from its tokens.
    #[cfg(test)]
    pub fn file_text(&self, file: FileId) -> String {
        let own = self.tokens.iter().filter(|token| !token.replaced && token.span.file == file);
        own.map(|token| self.sources.text(token.span)).collect()
    }

    /// Whether the replacement of a macro contains another one with its name.
    fn contains(&self, id: Option<ExpansionId>, name: &str) -> bool {
        self.expansions.chain(id).any(|expansion| *expansion.name == *name)
    }
}
