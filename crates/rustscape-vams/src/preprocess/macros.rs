//! Definition and replacement of macros.

use std::sync::Arc;

use rustscape_ir::Diagnostic;

use super::{Frame, MAX_MACRO_DEPTH, Preprocessor};
use crate::report::closest;
use crate::source::Span;
use crate::token::{Expansion, Token, TokenKind};

pub(super) struct Macro {
    /// The name in the definition.
    pub defined: Span,
    /// The arguments, if it was defined with parentheses.
    formals: Option<Vec<Formal>>,
    body: Vec<Piece>,
    /// Defined by the program itself.
    pub fixed: bool,
}

struct Formal {
    name: String,
    default: Option<Vec<Token>>,
}

#[derive(Clone, Copy)]
enum Piece {
    Token(Token),
    /// The argument with this index.
    Argument(usize),
}

/// What reading the arguments of a macro found.
type Arguments = Vec<Vec<Token>>;

fn is_space(token: Token) -> bool {
    matches!(token.kind, TokenKind::Space | TokenKind::LineEnd | TokenKind::Comment)
}

/// Removes white space from both ends.
fn trim(tokens: &mut Vec<Token>) {
    let end = tokens.iter().rposition(|token| !is_space(*token)).map_or(0, |last| last + 1);
    tokens.truncate(end);
    let start = tokens.iter().position(|token| !is_space(*token)).unwrap_or(0);
    tokens.drain(..start);
}

impl Preprocessor<'_> {
    /// Defines the macros that exist from the start.
    pub(super) fn predefine(&mut self) {
        let fixed = ["__VAMS_ENABLE__", "__VAMS_COMPACT_MODELING__", "__RUSTSCAPE__"];
        let line = |name: &str, value: &str| format!("`define {name} {value}\n");
        let text: String = fixed.iter().map(|name| line(name, "1")).collect();
        self.open("predefined".into(), text.into(), None);
        self.run();
        for found in self.macros.values_mut() {
            if let Some(found) = Arc::get_mut(found) {
                found.fixed = true;
            }
        }
        if !self.input.defines.is_empty() {
            let lines = self.input.defines.iter();
            let text: String = lines.map(|(name, value)| line(name, value)).collect();
            self.open("definitions".into(), text.into(), None);
            self.run();
        }
    }

    /// Whether a macro has a name.
    pub(super) fn is_defined(&self, name: &str) -> bool {
        matches!(name, "__FILE__" | "__LINE__") || self.macros.contains_key(name)
    }

    /// Reads a definition after its directive.
    pub(super) fn define(&mut self, directive: Token) {
        let Some(name) = self.word(directive, "the name of a macro") else { return };
        let text = self.text(name).trim_start_matches('\\').to_owned();
        let fixed = self.macros.get(&*text).is_some_and(|found| found.fixed);
        let named = matches!(name.kind, TokenKind::Identifier | TokenKind::EscapedIdentifier);
        // The first text defines the predefined macros.
        let reserved = text.starts_with("__VAMS_") && self.out.sources.len() > 1;
        if !named || fixed || reserved || Self::is_directive(&text) {
            let message = if named {
                format!("the name `{text}` is reserved and cannot be defined")
            } else {
                format!("expected the name of a macro, found `{text}`")
            };
            self.error(if named { "reserved-name" } else { "unexpected" }, name, message);
            self.definition_text();
            return;
        }
        let first = self.next_here();
        let opens = first.is_some_and(|token| {
            token.span.start == name.span.end && self.text(token).starts_with('(')
        });
        let mut formals = None;
        if let Some(token) = first {
            if opens {
                self.emit_as(token, TokenKind::Directive);
                let Some(found) = self.formals(directive, name) else {
                    self.definition_text();
                    return;
                };
                formals = Some(found);
            } else {
                self.returned = Some(token);
            }
        }
        let mut tokens = self.definition_text();
        trim(&mut tokens);
        let pieces = tokens.into_iter().map(|token| {
            let list = formals.as_deref().unwrap_or_default();
            let index = (token.kind == TokenKind::Identifier)
                .then(|| list.iter().position(|formal: &Formal| formal.name == self.text(token)));
            index.flatten().map_or(Piece::Token(token), Piece::Argument)
        });
        let body = pieces.collect();
        let made = Macro { defined: name.span, formals, body, fixed: false };
        self.macros.insert(text.into(), Arc::new(made));
    }

    /// Reads up to the end of a definition, which is the end of the line
    /// unless a backslash stands before it.
    fn definition_text(&mut self) -> Vec<Token> {
        let mut tokens = Vec::new();
        let mut continued = false;
        while let Some(token) = self.next_here() {
            match token.kind {
                TokenKind::LineEnd if !continued => {
                    self.returned = Some(token);
                    break;
                }
                TokenKind::Continuation => {
                    tokens.push(Token { kind: TokenKind::LineEnd, ..token });
                }
                TokenKind::Comment => {
                    // The backslash also continues a line that ends with a
                    // comment.
                    let text = self.text(token).trim_end_matches('\r');
                    continued = text.starts_with("//") && text.ends_with('\\');
                    self.emit_as(token, TokenKind::Directive);
                    continue;
                }
                _ => tokens.push(token),
            }
            continued = false;
            self.emit_as(token, TokenKind::Directive);
        }
        tokens
    }

    /// Reads the names of the arguments after the opening parenthesis.
    fn formals(&mut self, directive: Token, name: Token) -> Option<Vec<Formal>> {
        let mut formals: Vec<Formal> = Vec::new();
        loop {
            let token = self.word(directive, "the name of an argument")?;
            let text = self.text(token).to_owned();
            if text == ")" && formals.is_empty() {
                return Some(formals);
            }
            if token.kind != TokenKind::Identifier {
                self.error(
                    "unexpected",
                    token,
                    format!("expected the name of an argument, found `{text}`"),
                );
                return None;
            }
            if formals.iter().any(|formal| formal.name == text) {
                self.error(
                    "duplicate-name",
                    token,
                    format!("two arguments have the name `{text}`"),
                );
                return None;
            }
            let mut end = self.word(directive, "`)`")?;
            let mut default = None;
            if self.text(end) == "=" {
                let (tokens, last) = self.argument(name, TokenKind::Directive)?;
                default = Some(tokens);
                end = last;
            }
            formals.push(Formal { name: text, default });
            match self.text(end) {
                "," => {}
                ")" => return Some(formals),
                other => {
                    let message = format!("expected `,` or `)`, found `{other}`");
                    self.error("unexpected", end, message);
                    return None;
                }
            }
        }
    }

    /// Reads one argument up to the comma or parenthesis after it.
    fn argument(&mut self, name: Token, kind: TokenKind) -> Option<(Vec<Token>, Token)> {
        let mut tokens = Vec::new();
        let mut depth = 0_usize;
        while let Some(mut token) = self.next_in_file() {
            if !self.count(0) {
                return None;
            }
            self.emit_as(token, kind);
            if token.kind == TokenKind::Continuation {
                token.kind = TokenKind::LineEnd;
            }
            if token.kind == TokenKind::Symbol {
                match self.text(token) {
                    "," | ")" if depth == 0 => {
                        trim(&mut tokens);
                        return Some((tokens, token));
                    }
                    "(" | "[" | "{" | "'{" | "(*" => depth += 1,
                    ")" | "]" | "}" | "*)" => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
            tokens.push(token);
        }
        let error = Diagnostic::error("missing-end", "a list of arguments has no `)`");
        self.report(error, name, "the macro is used here");
        None
    }

    /// Replaces a macro.
    pub(super) fn replace(&mut self, token: Token) {
        let name = self.text(token)[1..].trim_start_matches('\\').to_owned();
        if matches!(name.as_str(), "__FILE__" | "__LINE__") {
            self.replace_place(token, &name);
            return;
        }
        let Some((key, found)) = self.macros.get_key_value(&*name) else {
            let known = self.macros.keys().map(|key| &**key);
            let near = if self.out.reports.is_full() { None } else { closest(&name, known) };
            let error = Diagnostic::error("unknown-macro", format!("there is no macro `{name}`"));
            let error = match near {
                Some(near) => error.help(format!("did you mean `{near}`?")),
                None => error,
            };
            self.report(error, token, "");
            // The parser does not complain again about the gap.
            self.put(Token { kind: TokenKind::Unknown, ..token });
            return;
        };
        let (key, found) = (Arc::clone(key), Arc::clone(found));
        self.emit_as(token, TokenKind::MacroUse);
        let arguments = match &found.formals {
            Some(formals) => match self.arguments(token, formals) {
                Some(arguments) => arguments,
                None => return,
            },
            None => Vec::new(),
        };
        if self.out.contains(token.expansion, &name) {
            let error =
                Diagnostic::error("recursive-macro", format!("the macro `{name}` uses itself"));
            self.report(error, token, "");
            return;
        }
        let depth = token.expansion.map_or(0, |id| self.out.expansions.get(id).depth) + 1;
        if depth as usize > MAX_MACRO_DEPTH {
            let message = format!("more than {MAX_MACRO_DEPTH} macros use each other");
            self.error("too-deep", token, message);
            return;
        }
        let id = self.out.expansions.add(Expansion {
            name: key,
            used: token.span,
            defined: Some(found.defined),
            parent: token.expansion,
            depth,
        });
        let length = found.body.iter().map(|piece| match piece {
            Piece::Token(_) => 1,
            Piece::Argument(index) => arguments[*index].len(),
        });
        if !self.count(length.sum()) {
            return;
        }
        let mut tokens = Vec::new();
        for piece in &found.body {
            match piece {
                Piece::Token(token) => {
                    tokens.push(Token { expansion: Some(id), replaced: true, ..*token });
                }
                Piece::Argument(index) => {
                    let argument = arguments[*index].iter();
                    tokens.extend(argument.map(|token| Token { replaced: true, ..*token }));
                }
            }
        }
        self.frames.push(Frame { tokens: tokens.into(), position: 0, file: None });
    }

    /// The name or line of the place where the outermost macro is used.
    fn replace_place(&mut self, token: Token, name: &str) {
        let outermost = self.out.expansions.chain(token.expansion).last();
        let used = outermost.map_or(token.span, |expansion| expansion.used);
        let (file, line) = self.out.sources.line(used.file, used.start);
        let (kind, text) = if name == "__LINE__" {
            (TokenKind::Integer, line.to_string())
        } else {
            let escaped = file.replace('\\', "\\\\").replace('"', "\\\"");
            (TokenKind::String, format!("\"{escaped}\""))
        };
        self.emit_as(token, TokenKind::MacroUse);
        let span = self.out.sources.generate(text.into());
        let expansion = self.out.expansions.add(Expansion {
            name: name.into(),
            used: token.span,
            defined: None,
            parent: token.expansion,
            depth: 0,
        });
        self.put(Token { kind, span, expansion: Some(expansion), replaced: true });
    }

    /// Reads the arguments of a macro and completes them with the defaults.
    fn arguments(&mut self, name: Token, formals: &[Formal]) -> Option<Arguments> {
        let text = self.text(name)[1..].to_owned();
        loop {
            let Some(token) = self.next_in_file() else { break };
            if is_space(token) {
                self.emit_as(token, TokenKind::MacroUse);
                continue;
            }
            // `(*` can only be an argument that begins with a star, which is
            // no value.
            if self.text(token) == "(" {
                self.emit_as(token, TokenKind::MacroUse);
                return self.argument_list(name, &text, formals);
            }
            self.returned = Some(token);
            break;
        }
        let error =
            Diagnostic::error("wrong-arguments", format!("the macro `{text}` needs arguments"))
                .help("write them in parentheses after the name");
        self.report(error, name, "");
        None
    }

    fn argument_list(&mut self, name: Token, text: &str, formals: &[Formal]) -> Option<Arguments> {
        let mut arguments = Vec::new();
        loop {
            let (argument, end) = self.argument(name, TokenKind::MacroUse)?;
            arguments.push(argument);
            if self.text(end) == ")" {
                break;
            }
        }
        if formals.is_empty() && arguments.iter().all(Vec::is_empty) {
            arguments.pop();
        }
        let given = arguments.len();
        let needed = formals.iter().rposition(|formal| formal.default.is_none());
        let needed = needed.map_or(0, |last| last + 1);
        if given > formals.len() || given < needed {
            let wanted = if needed == formals.len() {
                format!("{needed}")
            } else {
                format!("{needed} to {}", formals.len())
            };
            let message = format!("the macro `{text}` takes {wanted} arguments, not {given}");
            self.error("wrong-arguments", name, message);
            return None;
        }
        arguments.resize(formals.len(), Vec::new());
        for (argument, formal) in arguments.iter_mut().zip(formals) {
            if let (true, Some(default)) = (argument.is_empty(), &formal.default) {
                argument.clone_from(default);
            }
        }
        Some(arguments)
    }
}
