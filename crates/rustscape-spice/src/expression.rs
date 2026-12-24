//! Expressions in netlists.

use std::sync::Arc;

use rustscape_ir::{Diagnostic, Origin};

use crate::Dialect;
use crate::number::number;
use crate::text::Statement;

/// How deeply expressions can be nested. A sum of many terms is nested too.
pub(crate) const DEPTH: u32 = 300;

/// How many brackets and signs can stand inside each other.
const BRACKETS: u32 = 60;

/// An operation on two values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Binary {
    Add,
    Subtract,
    Multiply,
    Divide,
    /// The quotient without its fraction.
    Whole,
    Remainder,
    Power,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
    NotEqual,
    And,
    Or,
    /// Exactly one of both, which `^` means in `LTspice`.
    Either,
}

/// What an expression does.
#[derive(Debug, Clone)]
pub(crate) enum Node {
    Number(f64),
    Name(String),
    Negate(Tree),
    Not(Tree),
    Binary(Binary, Tree, Tree),
    Choose(Tree, Tree, Tree),
    Call(String, Vec<Tree>),
    /// The voltage of a node, or between two.
    Voltage(String, Option<String>),
    /// The current through an element.
    Current(String),
    /// An expression whose names have their meaning in another definition, such
    /// as the one with a model card.
    In(usize, Tree),
    /// An expression of parameters in one that describes how the circuit behaves,
    /// such as a gain. Powers of negative numbers differ in both.
    Fixed(Tree),
}

/// An expression with its place.
#[derive(Debug, Clone)]
pub(crate) struct Tree(Arc<(Node, Origin, u32)>);

impl Tree {
    pub fn new(node: Node, origin: Origin) -> Self {
        let depth = match &node {
            Node::Number(_) | Node::Name(_) | Node::Voltage(..) | Node::Current(_) => 0,
            Node::Negate(a) | Node::Not(a) | Node::In(_, a) | Node::Fixed(a) => a.depth(),
            Node::Binary(_, a, b) => a.depth().max(b.depth()),
            Node::Choose(a, b, c) => a.depth().max(b.depth()).max(c.depth()),
            Node::Call(_, list) => list.iter().map(Self::depth).max().unwrap_or(0),
        };
        Self(Arc::new((node, origin, depth + 1)))
    }

    pub fn number(value: f64, origin: &Origin) -> Self {
        Self::new(Node::Number(value), origin.clone())
    }

    /// Combines two expressions at the place of the first.
    pub fn node(&self) -> &Node {
        &self.0.0
    }

    pub fn origin(&self) -> &Origin {
        &self.0.1
    }

    fn depth(&self) -> u32 {
        self.0.2
    }

    /// The operands of the outermost operation.
    pub fn parts(&self) -> Vec<&Self> {
        match self.node() {
            Node::Number(_) | Node::Name(_) | Node::Voltage(..) | Node::Current(_) => Vec::new(),
            Node::Negate(a) | Node::Not(a) | Node::In(_, a) | Node::Fixed(a) => vec![a],
            Node::Binary(_, a, b) => vec![a, b],
            Node::Choose(a, b, c) => vec![a, b, c],
            Node::Call(_, list) => list.iter().collect(),
        }
    }

    /// The same expression with other values for names, at another place.
    fn replaced(&self, names: &[(&str, &Self)], origin: &Origin) -> Self {
        let part = |tree: &Self| tree.replaced(names, origin);
        let node = match self.node() {
            Node::Name(name) => match names.iter().find(|(own, _)| own == name) {
                Some((_, tree)) => return (*tree).clone(),
                None => Node::Name(name.clone()),
            },
            Node::Negate(a) => Node::Negate(part(a)),
            Node::Not(a) => Node::Not(part(a)),
            Node::Binary(op, a, b) => Node::Binary(*op, part(a), part(b)),
            Node::Choose(a, b, c) => Node::Choose(part(a), part(b), part(c)),
            Node::Call(name, list) => Node::Call(name.clone(), list.iter().map(part).collect()),
            other => other.clone(),
        };
        Self::new(node, origin.clone())
    }

    /// Whether a part of the expression is like this.
    pub fn any(&self, test: &impl Fn(&Node) -> bool) -> bool {
        test(self.node()) || self.parts().into_iter().any(|part| part.any(test))
    }

    /// Whether the value can change during a run.
    pub fn varies(&self) -> bool {
        self.any(&|node| match node {
            Node::Voltage(..) | Node::Current(_) => true,
            Node::Name(name) => name == "time",
            Node::Call(name, _) => name == "ddt",
            _ => false,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Symbol {
    Number(f64),
    Name(String),
    Op(&'static str),
}

struct Parser<'a> {
    statement: &'a Statement,
    dialect: Dialect,
    /// Where the expression ends.
    end: usize,
    /// Where the present symbol begins and what follows it.
    at: usize,
    after: usize,
    symbol: Option<Symbol>,
    brackets: u32,
}

const OPERATORS: [&str; 26] = [
    "**", "&&", "||", "==", "!=", "<>", "<=", ">=", "+", "-", "*", "/", "\\", "%", "^", "<", ">",
    "=", "!", "?", ":", "(", ")", ",", "&", "|",
];

type Parsed<T> = Result<T, Diagnostic>;

/// Reads a part of a statement as one expression.
pub(crate) fn parse(
    statement: &Statement,
    (start, end): (usize, usize),
    dialect: Dialect,
) -> Parsed<Tree> {
    let end = end.min(statement.text.len());
    let mut parser =
        Parser { statement, dialect, end, at: start, after: start, symbol: None, brackets: 0 };
    parser.advance()?;
    let tree = parser.ternary()?;
    if parser.symbol.is_some() {
        return Err(parser.unexpected("an operator or the end of the expression"));
    }
    Ok(tree)
}

impl Parser<'_> {
    fn place(&self) -> Origin {
        self.statement.place(self.at)
    }

    fn unexpected(&self, wanted: &str) -> Diagnostic {
        let found = match &self.symbol {
            None => "the expression ends here".to_owned(),
            Some(Symbol::Op(op)) => format!("found `{op}`"),
            Some(Symbol::Number(value)) => format!("found the number {value}"),
            Some(Symbol::Name(name)) => format!("found `{name}`"),
        };
        Diagnostic::error("unexpected", format!("expected {wanted}")).at(&self.place(), found)
    }

    fn advance(&mut self) -> Parsed<()> {
        let text = &self.statement.text;
        let mut at = self.after;
        while at < self.end && text[at].is_whitespace() {
            at += 1;
        }
        self.at = at;
        self.symbol = None;
        if at >= self.end {
            self.after = at;
            return Ok(());
        }
        let rest = &text[at..self.end];
        if let Some((value, length)) = number(rest, self.dialect) {
            self.after = at + length;
            if rest.get(length).is_some_and(char::is_ascii_digit) {
                let shown: String = rest[..=length].iter().collect();
                let error = Diagnostic::error("invalid-number", format!("`{shown}` is no number"));
                return Err(error
                    .at(&self.place(), "digits follow the unit")
                    .help("only the dialect of LTspice has a scale factor inside a number"));
            }
            // Without this, `1d-3` would be a one with a unit, minus three.
            let is_power = matches!(rest[..length], [.., '0'..='9' | '.', 'd' | 'D'])
                && matches!(rest[length..], ['+' | '-', '0'..='9', ..]);
            if is_power {
                let shown: String = rest[..length + 2].iter().collect();
                let error = Diagnostic::error("invalid-number", format!("`{shown}` is no number"));
                return Err(error
                    .at(&self.place(), "`d` does not begin a power of ten")
                    .help("write `e`, or spaces around the sign"));
            }
            self.symbol = Some(Symbol::Number(value));
            return Ok(());
        }
        let begins = |c: char| c.is_alphabetic() || c == '_' || c == '@' || c == '#';
        if begins(rest[0]) {
            let goes_on = |c: &char| begins(*c) || c.is_ascii_digit() || matches!(c, '.' | '$');
            let length = rest.iter().take_while(|c| goes_on(c)).count();
            let name = rest[..length].iter().map(char::to_ascii_lowercase).collect();
            self.after = at + length;
            self.symbol = Some(Symbol::Name(name));
            return Ok(());
        }
        let matches = |op: &&&str| op.chars().enumerate().all(|(k, c)| rest.get(k) == Some(&c));
        let Some(op) = OPERATORS.iter().find(matches) else {
            let text = format!("`{}` has no meaning in an expression", rest[0]);
            return Err(Diagnostic::error("invalid-character", text).at(&self.place(), "here"));
        };
        self.after = at + op.len();
        self.symbol = Some(Symbol::Op(op));
        Ok(())
    }

    fn accept(&mut self, op: &str) -> Parsed<bool> {
        let found = matches!(&self.symbol, Some(Symbol::Op(own)) if *own == op);
        if found {
            self.advance()?;
        }
        Ok(found)
    }

    fn expect(&mut self, op: &str) -> Parsed<()> {
        if self.accept(op)? { Ok(()) } else { Err(self.unexpected(&format!("`{op}`"))) }
    }

    fn make(node: Node, origin: Origin) -> Parsed<Tree> {
        let tree = Tree::new(node, origin);
        if tree.depth() > DEPTH {
            let text = format!("this expression is nested more than {DEPTH} times");
            return Err(Diagnostic::error("too-deep", text)
                .at(tree.origin(), "here")
                .help("compute parts of it in parameters or functions"));
        }
        Ok(tree)
    }

    fn deeper<T>(&mut self, inner: impl FnOnce(&mut Self) -> Parsed<T>) -> Parsed<T> {
        if self.brackets >= BRACKETS {
            let text = format!("this expression has more than {BRACKETS} brackets in each other");
            return Err(Diagnostic::error("too-deep", text).at(&self.place(), "here"));
        }
        self.brackets += 1;
        let result = inner(self);
        self.brackets -= 1;
        result
    }

    fn ternary(&mut self) -> Parsed<Tree> {
        let condition = self.binary(0)?;
        if !self.accept("?")? {
            return Ok(condition);
        }
        let yes = self.deeper(Self::ternary)?;
        self.expect(":")?;
        let no = self.deeper(Self::ternary)?;
        let origin = condition.origin().clone();
        Self::make(Node::Choose(condition, yes, no), origin)
    }

    /// The operation that comes next, and how strongly it binds.
    fn operation(&self) -> Option<(Binary, u32)> {
        let Some(Symbol::Op(op)) = &self.symbol else { return None };
        Some(match *op {
            "||" | "|" => (Binary::Or, 1),
            "^" if self.dialect == Dialect::Ltspice => (Binary::Either, 2),
            "&&" | "&" => (Binary::And, 3),
            "==" | "=" => (Binary::Equal, 4),
            "!=" | "<>" => (Binary::NotEqual, 4),
            "<" => (Binary::Less, 5),
            "<=" => (Binary::LessEqual, 5),
            ">" => (Binary::Greater, 5),
            ">=" => (Binary::GreaterEqual, 5),
            "+" => (Binary::Add, 6),
            "-" => (Binary::Subtract, 6),
            "*" => (Binary::Multiply, 7),
            "/" => (Binary::Divide, 7),
            "\\" => (Binary::Whole, 7),
            "%" => (Binary::Remainder, 7),
            _ => return None,
        })
    }

    fn binary(&mut self, weakest: u32) -> Parsed<Tree> {
        let mut left = self.unary()?;
        while let Some((op, strength)) = self.operation().filter(|(_, own)| *own > weakest) {
            self.advance()?;
            let right = self.binary(strength)?;
            let origin = left.origin().clone();
            left = Self::make(Node::Binary(op, left, right), origin)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> Parsed<Tree> {
        let place = self.place();
        if self.accept("-")? {
            let value = self.deeper(Self::unary)?;
            return Self::make(Node::Negate(value), place);
        }
        if self.accept("+")? {
            return self.deeper(Self::unary);
        }
        if self.accept("!")? {
            let value = self.deeper(Self::unary)?;
            return Self::make(Node::Not(value), place);
        }
        self.power()
    }

    /// Powers bind from left to right, as in ngspice.
    fn power(&mut self) -> Parsed<Tree> {
        let mut base = self.primary()?;
        while self.accept("**")? || (self.dialect != Dialect::Ltspice && self.accept("^")?) {
            // A sign belongs to the exponent.
            let sign = self.place();
            let exponent = if self.accept("-")? {
                let value = self.primary()?;
                Self::make(Node::Negate(value), sign)?
            } else {
                self.accept("+")?;
                self.primary()?
            };
            let origin = base.origin().clone();
            base = Self::make(Node::Binary(Binary::Power, base, exponent), origin)?;
        }
        Ok(base)
    }

    fn primary(&mut self) -> Parsed<Tree> {
        let place = self.place();
        match self.symbol.clone() {
            Some(Symbol::Number(value)) => {
                self.advance()?;
                Self::make(Node::Number(value), place)
            }
            Some(Symbol::Op("(")) => {
                self.advance()?;
                let inner = self.deeper(Self::ternary)?;
                self.expect(")")?;
                Ok(inner)
            }
            Some(Symbol::Name(name)) => {
                let calls = self.statement.text[self.after..self.end].first() == Some(&'(');
                if calls && (name == "v" || name == "i") {
                    return self.quantity(&name, place);
                }
                self.advance()?;
                if !self.accept("(")? {
                    return Self::make(Node::Name(name), place);
                }
                let mut arguments = Vec::new();
                if !self.accept(")")? {
                    loop {
                        arguments.push(self.deeper(Self::ternary)?);
                        // LTspice separates pairs of numbers in tables this way.
                        if !self.accept(",")? {
                            break;
                        }
                    }
                    self.expect(")")?;
                }
                Self::make(Node::Call(name, arguments), place)
            }
            _ => Err(self.unexpected("a value")),
        }
    }

    /// `v(a)`, `v(a, b)` or `i(element)`, whose names can have any characters.
    fn quantity(&mut self, what: &str, place: Origin) -> Parsed<Tree> {
        let start = self.after + 1;
        let rest = &self.statement.text[start..self.end];
        let Some(length) = rest.iter().position(|c| *c == ')') else {
            let error = Diagnostic::error("unclosed-bracket", "this bracket is never closed");
            return Err(error.at(&self.statement.place(self.after), "opened here"));
        };
        let inside: String = rest[..length].iter().map(char::to_ascii_lowercase).collect();
        let names: Vec<&str> = inside.split(',').map(str::trim).collect();
        self.after = start + length + 1;
        self.advance()?;
        let valid = |name: &&str| !name.is_empty() && !name.contains(char::is_whitespace);
        let node = match (what, names.as_slice()) {
            _ if !names.iter().all(valid) => None,
            ("v", [node]) => Some(Node::Voltage((*node).to_owned(), None)),
            ("v", [node, other]) => {
                Some(Node::Voltage((*node).to_owned(), Some((*other).to_owned())))
            }
            ("i", [element]) => Some(Node::Current((*element).to_owned())),
            _ => None,
        };
        let Some(node) = node else {
            let text = if what == "v" {
                "`v` needs the name of a node, or two"
            } else {
                "`i` needs the name of an element"
            };
            return Err(Diagnostic::error("argument-count", text).at(&place, "here"));
        };
        Self::make(node, place)
    }
}

/// An expression with a value for each of its names. Names without a value stay
/// what they are.
pub(crate) fn formula(text: &str, names: &[(&str, &Tree)], origin: &Origin) -> Parsed<Tree> {
    let statement = Statement::made("formula", text);
    let tree = parse(&statement, (0, statement.text.len()), Dialect::Ngspice)?;
    Ok(tree.replaced(names, origin))
}
