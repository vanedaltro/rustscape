//! What the names in a use of a subcircuit stand for.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustscape_ir::{Diagnostic, Origin};

use crate::Dialect;
use crate::deck::{Assignment, Card, Deck, Function, Parsed, Scope};
use crate::evaluate::{Effort, Names, Value, along, evaluate};
use crate::expression::{Node, Tree};

/// Numbers that every netlist knows, unless it defines the name itself.
pub(crate) fn constant(name: &str) -> Option<f64> {
    Some(match name {
        "pi" => std::f64::consts::PI,
        "e" => std::f64::consts::E,
        // SI 2019, exact.
        "echarge" => 1.602_176_634e-19,
        "boltz" => 1.380_649e-23,
        "planck" => 6.626_070_15e-34,
        "c" => 299_792_458.0,
        "kelvin" => -273.15,
        _ => return None,
    })
}

/// What is known about a name.
#[derive(Clone)]
enum Known {
    /// Its value is being computed.
    Pending,
    Value(f64),
    Mistake(Diagnostic),
}

/// One use of a subcircuit, or the circuit itself.
///
/// A name that a subcircuit does not define means what it means for whoever
/// uses the subcircuit, as in ngspice.
pub(crate) struct Env<'a> {
    pub deck: &'a Deck,
    pub scope: usize,
    pub caller: Option<&'a Env<'a>>,
    /// Values for the parameters of the subcircuit, which belong to the caller.
    pub given: BTreeMap<String, Tree>,
    /// The parameters that the definition itself has.
    own: HashMap<&'a str, &'a Assignment>,
    known: RefCell<HashMap<String, Known>>,
    /// Names whose value decides how the model is built.
    pub structural: RefCell<BTreeSet<String>>,
    /// What was spent for the whole netlist.
    pub effort: &'a Effort,
}

impl<'a> Env<'a> {
    pub fn new(
        deck: &'a Deck,
        scope: usize,
        caller: Option<&'a Env<'a>>,
        given: BTreeMap<String, Tree>,
        effort: &'a Effort,
    ) -> Self {
        let (known, structural) = (RefCell::default(), RefCell::default());
        // Of several values, the last one counts.
        let own = deck.scopes[scope].formals.iter().chain(&deck.scopes[scope].parameters);
        let own = own.map(|own| (own.name.as_str(), own)).collect();
        let env = Self { deck, scope, caller, given, own, known, structural, effort };
        // In the usual order, no value has to wait for a later one. Mistakes
        // are reported where a value is used.
        let scope = env.scope();
        for own in scope.formals.iter().chain(&scope.parameters) {
            let _ = env.lookup(&own.name, &own.origin);
        }
        env
    }

    pub fn scope(&self) -> &'a Scope {
        &self.deck.scopes[self.scope]
    }

    /// This use and those around it, the innermost first.
    pub fn chain(&self) -> impl Iterator<Item = &Env<'a>> {
        std::iter::successors(Some(self), |env| env.caller.map(|caller| caller as &Env<'a>))
    }

    /// The parameter that this use itself defines.
    pub fn own(&self, name: &str) -> Option<&'a Assignment> {
        self.own.get(name).copied()
    }

    /// The name that is meant, and whether the netlist defines it.
    pub fn meaning<'n>(&self, name: &'n str) -> (&'n str, bool) {
        let defined = |name: &str| {
            self.chain().any(|env| env.own(name).is_some() || env.given.contains_key(name))
        };
        // Only ngspice has another word for the temperature.
        if name == "temp" && self.deck.dialect != Dialect::Ngspice && !defined(name) {
            return ("temper", defined("temper"));
        }
        (name, defined(name))
    }

    /// Looks for a definition here and in the definitions around this one.
    fn around<T>(&self, find: impl Fn(&'a Scope) -> Option<T>) -> Option<(usize, T)> {
        let mut next = Some(self.scope);
        while let Some(index) = next {
            let scope = &self.deck.scopes[index];
            if let Some(found) = find(scope) {
                return Some((index, found));
            }
            next = scope.parent;
        }
        None
    }

    /// The use of a definition that this one is in.
    pub fn at(&self, scope: Option<usize>) -> &Env<'a> {
        let found = scope.and_then(|scope| self.chain().find(|env| env.scope == scope));
        found.unwrap_or(self)
    }

    /// Finds a model card. Its parameters have their meaning in the definition
    /// that it stands in.
    pub fn model(&self, name: &str) -> Option<Card> {
        let (scope, card) = self.around(|scope| scope.models.get(name))?;
        let mut card = card.clone();
        if scope != self.scope {
            for own in &mut card.parameters {
                let origin = own.value.origin().clone();
                own.value = Tree::new(Node::In(scope, own.value.clone()), origin);
            }
        }
        Some(card)
    }

    pub fn subcircuit(&self, name: &str) -> Option<usize> {
        self.around(|scope| scope.inner.get(name).copied()).map(|(_, index)| index)
    }

    pub fn find_function(&self, name: &str) -> Option<Function> {
        self.around(|scope| scope.functions.get(name)).map(|(_, function)| function.clone())
    }

    /// The value of a name.
    pub fn lookup(&self, name: &str, at: &Origin) -> Parsed<f64> {
        let (name, _) = self.meaning(name);
        let known = self.known.borrow().get(name).cloned();
        match known {
            Some(Known::Value(value)) => return Ok(value),
            Some(Known::Mistake(error)) => return Err(error),
            Some(Known::Pending) => {
                let text = format!("the value of `{name}` depends on itself");
                return Err(Diagnostic::error("cyclic-value", text).at(at, "used here"));
            }
            None => {}
        }
        self.known.borrow_mut().insert(name.to_owned(), Known::Pending);
        let result = self.compute(name, at);
        let mut known = self.known.borrow_mut();
        match &result {
            Ok(value) => {
                known.insert(name.to_owned(), Known::Value(*value));
            }
            // How deep it is depends on where it began, and others can say more
            // about the place of a name that nobody defines.
            Err(error) if self.own(name).is_some() && error.code.as_deref() != Some("too-deep") => {
                known.insert(name.to_owned(), Known::Mistake(error.clone()));
            }
            Err(_) => {
                known.remove(name);
            }
        }
        result
    }

    fn compute(&self, name: &str, at: &Origin) -> Parsed<f64> {
        if let (Some(tree), Some(caller)) = (self.given.get(name), self.caller) {
            return caller.number(tree);
        }
        if let Some(own) = self.own(name) {
            return self.number(&own.value);
        }
        if let Some(caller) = self.caller {
            return caller.lookup(name, at);
        }
        constant(name).ok_or_else(|| {
            let text = format!("there is no parameter `{name}`");
            Diagnostic::error("unknown-name", text).at(at, "used here")
        })
    }

    /// The value of an expression of parameters.
    pub fn number(&self, tree: &Tree) -> Parsed<f64> {
        match evaluate(tree, &mut Numbers { env: self, scope: None })? {
            Value::Number(value) if value.is_finite() => Ok(value),
            _ => {
                let error = Diagnostic::error("invalid-value", "this has no finite value");
                Err(error.at(tree.origin(), "computed here"))
            }
        }
    }

    /// Notes that the names in an expression cannot change later.
    pub fn fix(&self, tree: &Tree) {
        // Functions can use parameters too, and call each other.
        let mut seen = BTreeSet::new();
        let mut pending = vec![tree.clone()];
        while let Some(tree) = pending.pop() {
            match tree.node() {
                Node::Name(name) => pending.extend(self.fix_one(name)),
                Node::In(scope, inner) => {
                    self.at(Some(*scope)).fix(inner);
                    continue;
                }
                Node::Call(name, _) if seen.insert(name.clone()) => {
                    pending.extend(self.find_function(name).map(|function| function.body));
                }
                _ => {}
            }
            pending.extend(tree.parts().into_iter().cloned());
        }
    }

    fn fix_name(&self, name: &str) {
        if let Some(tree) = self.fix_one(name) {
            self.fix(&tree);
        }
    }

    /// Notes one name, and returns what its value is made of.
    fn fix_one(&self, name: &str) -> Option<Tree> {
        if !self.structural.borrow_mut().insert(name.to_owned()) {
            return None;
        }
        if let (Some(tree), Some(caller)) = (self.given.get(name), self.caller) {
            caller.fix(tree);
            return None;
        }
        if let Some(own) = self.own(name) {
            return Some(own.value.clone());
        }
        self.caller?.fix_name(name);
        None
    }
}

/// Computes with the numbers of a use.
struct Numbers<'e, 'a> {
    env: &'e Env<'a>,
    scope: Option<usize>,
}

fn varying(at: &Origin) -> Diagnostic {
    Diagnostic::error("not-fixed", "a parameter cannot depend on voltages, currents or time")
        .at(at, "changes during a run")
}

impl Names for Numbers<'_, '_> {
    fn behaves(&self) -> bool {
        false
    }

    fn name(&mut self, name: &str, at: &Origin) -> Parsed<Value> {
        self.env.at(self.scope).lookup(name, at).map(Value::Number)
    }

    fn function(&self, name: &str) -> Option<Function> {
        self.env.at(self.scope).find_function(name)
    }

    fn voltage(&mut self, _: &str, _: Option<&str>, at: &Origin) -> Parsed<Value> {
        Err(varying(at))
    }

    fn current(&mut self, _: &str, at: &Origin) -> Parsed<Value> {
        Err(varying(at))
    }

    fn derivative(&mut self, _: Value, at: &Origin) -> Parsed<Value> {
        Err(varying(at))
    }

    fn curve(&mut self, x: Value, points: &[f64], open: bool, at: &Origin) -> Parsed<Value> {
        match x {
            Value::Number(x) => Ok(Value::Number(along(points, open, x))),
            _ => Err(varying(at)),
        }
    }

    fn fixed(&mut self, tree: &Tree) -> Parsed<f64> {
        self.env.at(self.scope).number(tree)
    }

    fn effort(&self) -> &Effort {
        self.env.effort
    }

    fn within(&mut self, scope: Option<usize>) -> Option<usize> {
        std::mem::replace(&mut self.scope, scope)
    }
}
