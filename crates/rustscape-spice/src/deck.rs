//! What the statements of a netlist define.

use std::collections::BTreeMap;
use std::sync::Arc;

use rustscape_ir::{Diagnostic, Origin};

use crate::Dialect;
use crate::expression::{Node, Tree, parse};
use crate::text::Statement;
use crate::token::{Cursor, Kind, Token, check_closed, tokenize, tokens};

/// How deeply definitions of subcircuits can be nested.
const NESTED: usize = 20;

/// A result, or what is wrong with the netlist.
pub(crate) type Parsed<T> = Result<T, Diagnostic>;

/// A name with a value.
#[derive(Debug, Clone)]
pub(crate) struct Assignment {
    pub name: String,
    pub value: Tree,
    pub origin: Origin,
}

/// A function made with `.func`.
#[derive(Debug, Clone)]
pub(crate) struct Function {
    pub arguments: Vec<String>,
    pub body: Tree,
}

/// A model card: a kind of device with its parameters.
#[derive(Debug, Clone)]
pub(crate) struct Card {
    pub name: String,
    /// The type, such as `sw` or `npn`.
    pub kind: String,
    pub parameters: Vec<Assignment>,
    pub origin: Origin,
}

impl Card {
    /// The value of a parameter; of several, the last one counts.
    pub fn get(&self, name: &str) -> Option<&Tree> {
        let found = self.parameters.iter().rev().find(|own| own.name == name);
        found.map(|own| &own.value)
    }

    /// Warnings about parameters that a device does not use.
    pub fn unused(&self, known: &[&str]) -> Vec<Diagnostic> {
        let foreign = self.parameters.iter().filter(|own| !known.contains(&own.name.as_str()));
        let warn = |own: &Assignment| {
            let text = format!("the parameter `{}` of model `{}` is ignored", own.name, self.name);
            Diagnostic::warning("no-effect", text).at(&own.origin, "is not supported")
        };
        foreign.map(warn).collect()
    }
}

/// An element, whose parts depend on its first letter.
#[derive(Debug, Clone)]
pub(crate) struct Element {
    pub name: String,
    pub statement: Arc<Statement>,
    pub tokens: Arc<[Token]>,
}

impl Element {
    pub fn letter(&self) -> char {
        self.name.chars().next().unwrap_or(' ')
    }

    /// The parts after the name.
    pub fn cursor(&self) -> Cursor<'_> {
        Cursor { next: 1, ..Cursor::new(&self.statement, &self.tokens) }
    }

    pub fn origin(&self) -> Origin {
        self.statement.place(0)
    }
}

/// A subcircuit, or the circuit itself.
#[derive(Debug, Clone)]
pub(crate) struct Scope {
    pub name: String,
    pub origin: Origin,
    pub pins: Vec<(String, Origin)>,
    /// Parameters that the user of a subcircuit can set.
    pub formals: Vec<Assignment>,
    pub parameters: Vec<Assignment>,
    pub functions: BTreeMap<String, Function>,
    pub models: BTreeMap<String, Card>,
    pub elements: Vec<Element>,
    pub inner: BTreeMap<String, usize>,
    /// The scope that this one is defined in.
    pub parent: Option<usize>,
}

/// A voltage that is wanted at the start.
#[derive(Debug, Clone)]
pub(crate) struct Condition {
    pub node: String,
    pub value: Tree,
    /// Whether it is held, and not only a first guess.
    pub held: bool,
}

/// A statement that is used by the whole circuit, such as `.tran`.
#[derive(Debug, Clone)]
pub(crate) struct Command {
    pub statement: Arc<Statement>,
    pub tokens: Vec<Token>,
}

/// Everything that a netlist defines. The first scope is the circuit.
#[derive(Debug, Clone)]
pub(crate) struct Deck {
    pub dialect: Dialect,
    pub title: String,
    pub scopes: Vec<Scope>,
    pub globals: Vec<String>,
    pub conditions: Vec<Condition>,
    pub commands: Vec<Command>,
}

/// Directives that change nothing about the circuit. They are ignored with a
/// warning. Any other unknown directive is an error, because it could change it.
const IGNORED: [&str; 32] = [
    ".print",
    ".plot",
    ".save",
    ".probe",
    ".meas",
    ".measure",
    ".four",
    ".fourier",
    ".noise",
    ".sens",
    ".tf",
    ".pz",
    ".disto",
    ".sp",
    ".hb",
    ".pss",
    ".width",
    ".step",
    ".mc",
    ".wcase",
    ".wave",
    ".backanno",
    ".net",
    ".savebias",
    ".loadbias",
    ".csparam",
    ".machine",
    ".tf2",
    ".view",
    ".watch",
    ".stimlib",
    ".text",
];

/// Directives that are read as commands of the circuit.
const COMMANDS: [&str; 8] = [".op", ".dc", ".ac", ".tran", ".temp", ".options", ".option", ".opt"];

/// Reads one value: an expression in braces or a word such as `10k` or `2*r`.
pub(crate) fn value(cursor: &mut Cursor, dialect: Dialect) -> Parsed<Tree> {
    match cursor.peek() {
        Some(token) if matches!(token.kind, Kind::Word | Kind::Expression) => {
            let tree = parse(cursor.statement, (token.start, token.end), dialect)?;
            cursor.next += 1;
            Ok(tree)
        }
        _ => Err(cursor.error("unexpected", "expected a value")),
    }
}

/// Where a value ends that is not in braces: before the next name with `=`.
fn raw_end(statement: &Statement, from: usize) -> usize {
    let text = &statement.text;
    let mut depth = 0_u32;
    for k in from..text.len() {
        match text[k] {
            '(' | '{' => depth += 1,
            // Brackets around the whole list.
            ')' if depth == 0 => return k,
            ')' | '}' => depth = depth.saturating_sub(1),
            '=' if depth == 0 => {
                let compared = text.get(k + 1) == Some(&'=')
                    || k > from && matches!(text[k - 1], '=' | '<' | '>' | '!');
                if compared {
                    continue;
                }
                let mut name = k;
                while name > from && text[name - 1].is_whitespace() {
                    name -= 1;
                }
                let end = name;
                while name > from && (text[name - 1].is_alphanumeric() || text[name - 1] == '_') {
                    name -= 1;
                }
                // Otherwise the sign compares two values.
                if name < end
                    && name > from
                    && matches!(text[name - 1], c if c.is_whitespace() || ",})".contains(c))
                {
                    return name;
                }
            }
            _ => {}
        }
    }
    text.len()
}

/// Reads an expression that may stand without braces, up to the next name with
/// `=`.
pub(crate) fn raw(cursor: &mut Cursor, dialect: Dialect) -> Parsed<Tree> {
    let Some(first) = cursor.peek() else {
        return Err(cursor.error("unexpected", "expected a value"));
    };
    let statement = cursor.statement;
    let whole = raw_end(statement, first.start);
    let after = cursor.tokens[cursor.next..].iter().position(|t| t.start >= whole);
    let after = after.map_or(cursor.tokens.len(), |count| cursor.next + count);
    // An expression in quotes or braces that stands alone.
    let mut own = cursor.tokens[cursor.next..after].iter().filter(|t| t.kind != Kind::Comma);
    if let (Some(Token { kind: Kind::Expression, start, end, .. }), None) = (own.next(), own.next())
    {
        cursor.next = after;
        return parse(statement, (*start, *end), dialect);
    }
    let mut end = whole;
    while end > first.start
        && (statement.text[end - 1].is_whitespace() || statement.text[end - 1] == ',')
    {
        end -= 1;
    }
    let tree = parse(statement, (first.start, end), dialect)?;
    cursor.next = after;
    Ok(tree)
}

/// Reads names with values up to the end of a statement. `flags` are words that
/// may stand without a value; others are errors.
pub(crate) fn assignments(
    cursor: &mut Cursor,
    dialect: Dialect,
    flags: &[&str],
) -> Parsed<Vec<Assignment>> {
    let mut list = Vec::new();
    loop {
        cursor.skip();
        if cursor.peek().is_none() {
            return Ok(list);
        }
        if let Some(token) = cursor.peek()
            && flags.contains(&token.text.as_str())
            && !cursor.at_assignment()
        {
            cursor.next += 1;
            continue;
        }
        if !cursor.at_assignment() {
            return Err(cursor.error("unexpected", "expected a name with `=`"));
        }
        let origin = cursor.place();
        let name = cursor.take().map_or_else(String::new, |token| token.text.clone());
        cursor.next += 1;
        if name != "tc" {
            // Before a flag, a value ends with its word.
            let value =
                if flags.is_empty() { raw(cursor, dialect)? } else { value(cursor, dialect)? };
            list.push(Assignment { name, value, origin });
            continue;
        }
        // One or two coefficients, as in `tc=0.01, 0.002`.
        let first = value(cursor, dialect)?;
        list.push(Assignment { name: "tc1".to_owned(), value: first, origin: origin.clone() });
        cursor.accept(Kind::Comma);
        let more = |token: &Token| {
            token.kind == Kind::Expression
                || token.text.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c))
        };
        if cursor.peek().is_some_and(more) {
            let second = value(cursor, dialect)?;
            list.push(Assignment { name: "tc2".to_owned(), value: second, origin });
        }
    }
}

struct Parser {
    deck: Deck,
    /// The definitions that the present statement is in, the innermost last.
    open: Vec<usize>,
    /// Where a skipped block of commands began.
    control: Option<Origin>,
    messages: Vec<Diagnostic>,
}

/// Reads the statements of a netlist.
pub(crate) fn read(
    statements: Vec<Statement>,
    (file, title): (&str, String),
    dialect: Dialect,
) -> (Deck, Vec<Diagnostic>) {
    let first = Statement::made(file, "").place(0);
    let origin = statements.first().map_or(first, |statement| statement.place(0));
    let deck = Deck {
        dialect,
        title,
        scopes: vec![Scope::new("circuit", origin, None)],
        globals: Vec::new(),
        conditions: Vec::new(),
        commands: Vec::new(),
    };
    let mut parser = Parser { deck, open: vec![0], control: None, messages: Vec::new() };
    for statement in statements {
        if let Err(error) = parser.statement(statement) {
            parser.messages.push(error);
        }
    }
    if let Some(place) = &parser.control {
        let error = Diagnostic::error("missing-end", "`.control` has no `.endc`");
        parser.messages.push(error.at(place, "begins here"));
    }
    for scope in parser.open.iter().skip(1) {
        let scope = &parser.deck.scopes[*scope];
        let error = Diagnostic::error("missing-end", format!("`{}` has no `.ends`", scope.name));
        parser.messages.push(error.at(&scope.origin, "begins here"));
    }
    (parser.deck, parser.messages)
}

impl Scope {
    pub fn new(name: &str, origin: Origin, parent: Option<usize>) -> Self {
        Self {
            name: name.to_owned(),
            origin,
            pins: Vec::new(),
            formals: Vec::new(),
            parameters: Vec::new(),
            functions: BTreeMap::new(),
            models: BTreeMap::new(),
            elements: Vec::new(),
            inner: BTreeMap::new(),
            parent,
        }
    }
}

fn twice(what: &str, name: &str, first: &Origin, second: &Origin) -> Diagnostic {
    Diagnostic::error("duplicate-name", format!("{what} `{name}` is defined twice"))
        .at(second, "defined again here")
        .at(first, "first defined here")
}

impl Parser {
    fn scope(&mut self) -> &mut Scope {
        let index = self.open.last().copied().unwrap_or(0);
        &mut self.deck.scopes[index]
    }

    fn statement(&mut self, statement: Statement) -> Parsed<()> {
        let tokens = tokenize(&statement);
        let place = statement.place(0);
        let Some(first) = tokens.first().map(|token| token.text.clone()) else { return Ok(()) };
        if self.control.is_some() {
            if first == ".endc" {
                self.control = None;
            }
            return Ok(());
        }
        check_closed(&statement, &tokens)?;
        if !first.starts_with('.') {
            return self.element(statement, tokens);
        }
        let dialect = self.deck.dialect;
        let mut cursor = Cursor { next: 1, ..Cursor::new(&statement, &tokens) };
        match first.as_str() {
            ".subckt" | ".macro" => self.begin(cursor, &place)?,
            ".ends" | ".eom" => self.end(&cursor, &place)?,
            ".param" | ".params" | ".parameter" => {
                let list = assignments(&mut cursor, dialect, &[])?;
                self.scope().parameters.extend(list);
            }
            ".func" | ".function" => self.function(cursor)?,
            ".model" => self.model(cursor, &place)?,
            ".global" => {
                while cursor.peek().is_some() {
                    let node = node_name(cursor.name("a node")?);
                    if node != "0" && !self.deck.globals.contains(&node) {
                        self.deck.globals.push(node);
                    }
                }
            }
            ".ic" | ".nodeset" => self.conditions(cursor, first == ".ic")?,
            ".title" => {
                self.deck.title = statement.text[first.len()..].iter().collect::<String>();
                self.deck.title = self.deck.title.trim().to_owned();
            }
            ".control" => {
                let text = "the commands between `.control` and `.endc` are ignored";
                self.messages.push(
                    Diagnostic::warning("unsupported-directive", text)
                        .at(&place, "begins here")
                        .help("write analyses as directives, such as `.tran 1u 1m`"),
                );
                self.control = Some(place);
            }
            name if COMMANDS.contains(&name) => {
                if self.open.len() > 1 {
                    let text = format!("`{name}` cannot stand in a subcircuit");
                    return Err(Diagnostic::error("misplaced", text).at(&place, "here"));
                }
                self.deck.commands.push(Command { statement: Arc::new(statement), tokens });
            }
            name if IGNORED.contains(&name) => {
                let text = format!("`{name}` is not supported and is ignored");
                self.messages
                    .push(Diagnostic::warning("unsupported-directive", text).at(&place, "here"));
            }
            name => {
                let text = format!("the directive `{name}` is not supported");
                return Err(Diagnostic::error("unsupported-directive", text)
                    .at(&place, "here")
                    .help("the circuit could be another one without it; remove or replace it"));
            }
        }
        Ok(())
    }

    fn element(&mut self, statement: Statement, tokens: Vec<Token>) -> Parsed<()> {
        let place = statement.place(0);
        let name = tokens[0].text.clone();
        if tokens[0].kind != Kind::Word || !name.starts_with(char::is_alphabetic) {
            let shown: String = name.chars().take(40).collect();
            let text = format!("`{shown}` is neither an element nor a directive");
            return Err(Diagnostic::error("unexpected", text).at(&place, "here"));
        }
        let tokens = tokens.into();
        self.scope().elements.push(Element { name, statement: Arc::new(statement), tokens });
        Ok(())
    }

    fn begin(&mut self, mut cursor: Cursor, place: &Origin) -> Parsed<()> {
        // What follows belongs to the definition, even if its first line is wrong.
        let parent = self.open.last().copied().unwrap_or(0);
        let index = self.deck.scopes.len();
        self.deck.scopes.push(Scope::new("", place.clone(), Some(parent)));
        self.open.push(index);
        if self.open.len() > NESTED {
            let text = format!("definitions are nested more than {NESTED} times");
            return Err(Diagnostic::error("too-deep", text).at(place, "here"));
        }
        let dialect = self.deck.dialect;
        let name = cursor.name("the name of the subcircuit")?.text.clone();
        self.deck.scopes[index].name.clone_from(&name);
        let mut pins: Vec<(String, Origin)> = Vec::new();
        loop {
            cursor.skip();
            let Some(token) = cursor.peek() else { break };
            if cursor.at_assignment() || token.text == "params:" {
                break;
            }
            if token.text == "optional:" {
                return Err(cursor.error("unsupported", "optional pins are not supported"));
            }
            let pin = cursor.name("a pin")?;
            let (pin, at) = (node_name(pin), cursor.statement.place(pin.start));
            if let Some((_, first)) = pins.iter().find(|(other, _)| *other == pin) {
                return Err(twice("the pin", &pin, first, &at));
            }
            pins.push((pin, at));
        }
        cursor.accept_word("params:");
        let formals = assignments(&mut cursor, dialect, &[])?;
        let scope = &mut self.deck.scopes[index];
        (scope.pins, scope.formals) = (pins, formals);
        if let Some(first) = self.deck.scopes[parent].inner.insert(name.clone(), index) {
            let first = self.deck.scopes[first].origin.clone();
            return Err(twice("the subcircuit", &name, &first, place));
        }
        Ok(())
    }

    fn end(&mut self, cursor: &Cursor, place: &Origin) -> Parsed<()> {
        if self.open.len() < 2 {
            let error = Diagnostic::error("stray-end", "`.ends` closes no subcircuit");
            return Err(error.at(place, "here"));
        }
        let index = self.open.pop().unwrap_or(0);
        let scope = &self.deck.scopes[index];
        if let Some(name) = cursor.peek()
            && name.text != scope.name
        {
            let text = format!("`.ends {}` closes the subcircuit `{}`", name.text, scope.name);
            return Err(Diagnostic::error("stray-end", text)
                .at(&cursor.place(), "another name")
                .at(&scope.origin, "begins here"));
        }
        Ok(())
    }

    fn function(&mut self, mut cursor: Cursor) -> Parsed<()> {
        let name = cursor.name("the name of the function")?.text.clone();
        if !cursor.accept(Kind::Open) {
            return Err(cursor.error("unexpected", "expected `(`"));
        }
        let mut arguments: Vec<String> = Vec::new();
        while !cursor.accept(Kind::Close) {
            let argument = cursor.name("an argument")?.text.clone();
            if arguments.contains(&argument) {
                cursor.next -= 1;
                return Err(cursor.error("duplicate-name", "two arguments have the same name"));
            }
            arguments.push(argument);
            cursor.accept(Kind::Comma);
        }
        cursor.accept(Kind::Equals);
        let body = raw(&mut cursor, self.deck.dialect)?;
        if cursor.peek().is_some() {
            return Err(cursor.error("unexpected", "expected the end of the statement"));
        }
        self.scope().functions.insert(name, Function { arguments, body });
        Ok(())
    }

    fn model(&mut self, mut cursor: Cursor, place: &Origin) -> Parsed<()> {
        let dialect = self.deck.dialect;
        let name = cursor.name("the name of the model")?.text.clone();
        let kind = cursor.name("the type of the model")?;
        if kind.text.starts_with("ako:") {
            cursor.next -= 1;
            return Err(cursor.error("unsupported", "models made from others are not supported"));
        }
        let kind = kind.text.clone();
        // Types of LTspice may have words without a value, and some cards have
        // a version or a level among them.
        let parameters = assignments(&mut cursor, dialect, &[])?;
        let card = Card { name: name.clone(), kind, parameters, origin: place.clone() };
        match self.scope().models.insert(name.clone(), card) {
            Some(first) => Err(twice("the model", &name, &first.origin, place)),
            None => Ok(()),
        }
    }

    /// `v(node)=value` any number of times.
    fn conditions(&mut self, mut cursor: Cursor, held: bool) -> Parsed<()> {
        if self.open.len() > 1 {
            let error = Diagnostic::error("misplaced", "start values cannot stand in a subcircuit");
            return Err(error
                .at(&cursor.statement.place(0), "here")
                .help("name the node from outside, as in `v(x1.node)`"));
        }
        while cursor.peek().is_some() {
            if !cursor.accept_word("v") || !cursor.accept(Kind::Open) {
                return Err(cursor.error("unexpected", "expected `v(node)=value`"));
            }
            let node = node_name(cursor.name("a node")?);
            if !cursor.accept(Kind::Close) || !cursor.accept(Kind::Equals) {
                return Err(cursor.error("unexpected", "expected `v(node)=value`"));
            }
            let value = value(&mut cursor, self.deck.dialect)?;
            self.deck.conditions.push(Condition { node, value, held });
            cursor.accept(Kind::Comma);
        }
        Ok(())
    }
}

/// The name of a node. `gnd` is another name of node 0.
pub(crate) fn node_name(token: &Token) -> String {
    ground(&token.text)
}

pub(crate) fn ground(name: &str) -> String {
    if name == "gnd" { "0".to_owned() } else { name.to_owned() }
}

/// Reads an expression that is given as a text by the user.
pub(crate) fn given(name: &str, text: &str, dialect: Dialect) -> Parsed<Tree> {
    let statement = Statement::made(&format!("override of `{name}`"), text);
    let found = tokens(&statement.text, 0);
    let range = match found.as_slice() {
        [Token { kind: Kind::Expression, start, end, .. }] => (*start, *end),
        _ => (0, statement.text.len()),
    };
    let explain = |error: Diagnostic| error.with_excerpt(text);
    let tree = parse(&statement, range, dialect).map_err(explain)?;
    let foreign = |node: &Node| matches!(node, Node::Voltage(..) | Node::Current(_));
    if tree.any(&foreign) {
        let error = Diagnostic::error("not-fixed", "a parameter cannot depend on the circuit");
        return Err(explain(error.at(tree.origin(), "here")));
    }
    Ok(tree)
}
