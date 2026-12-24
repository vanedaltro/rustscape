//! What the elements of a netlist are made of.
//!
//! [`plan`] reads the statement of one element. Its result names a definition
//! from [`crate::devices`] and says what its nodes, parameters and inputs are.

use std::collections::BTreeMap;

use rustscape_ir::{Component, Diagnostic, Origin};

use crate::Dialect;
use crate::deck::{Assignment, Card, Element, Parsed, assignments, node_name, value};
use crate::devices::{Maker, Shape, Supply};
use crate::evaluate::whole;
use crate::expression::{Node, Tree, formula};
use crate::scope::Env;
use crate::token::{Cursor, Kind};
use crate::waveform::{self, Wave};

/// How the values of sources are found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    /// Values for an operating point: the constant one if there is one.
    Rest,
    /// The same, with an input for each small signal.
    Signals,
    /// Values that follow time, with the step and the end of the run, and
    /// whether it begins without an operating point.
    Run { step: f64, stop: f64, given: bool },
    /// Values that follow time in a part of a larger model, whose steps and end
    /// nobody knows.
    Part,
}

/// A decision that depends on a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision {
    /// The value itself is a part of the model.
    Value(u64),
    /// Only whether it is zero matters.
    Zero(bool),
}

/// What an element is.
#[derive(Debug)]
pub(crate) enum Part {
    /// A definition made for it.
    Made(Box<Component>),
    /// A use of a subcircuit, with values for its parameters.
    Sub { scope: usize, given: BTreeMap<String, Tree> },
}

/// A value for a parameter or an input, and the unit of the number.
pub(crate) type Setting = (&'static str, Tree, &'static str);

/// How a variable begins in a run without an operating point.
#[derive(Debug, Clone)]
pub(crate) struct Start {
    pub variable: &'static str,
    /// The value that the element asks for.
    pub own: Option<Tree>,
    /// The nodes between which the variable is the voltage, by position. Without
    /// a value of its own, it begins with what `.ic` gives them.
    pub nodes: Option<(usize, usize)>,
    /// Whether a value that the element does not ask for is only where to begin.
    pub guess: bool,
}

/// An element, ready to become a part of a model.
#[derive(Debug)]
pub(crate) struct Plan {
    pub part: Part,
    /// The nodes of the definition and what they are connected to. For a
    /// subcircuit, the names are in the order of its pins.
    pub nodes: Vec<(&'static str, String)>,
    /// Values of parameters, which cannot depend on the circuit.
    pub sets: Vec<Setting>,
    /// Values of inputs, which can.
    pub supplies: Vec<Setting>,
    /// Values of variables when a run begins with given values.
    pub starts: Vec<Start>,
    /// Size and phase in degrees of the signal in an `.ac` analysis.
    pub signal: Option<(Tree, Tree)>,
    /// Whether it has two states, which depend on what was before. Its
    /// definition is that of [`Maker::switch`].
    pub switches: bool,
}

impl Plan {
    fn new(component: Component, nodes: &[(&'static str, &str)]) -> Self {
        Self {
            part: Part::Made(Box::new(component)),
            nodes: nodes.iter().map(|(own, node)| (*own, (*node).to_owned())).collect(),
            sets: Vec::new(),
            supplies: Vec::new(),
            starts: Vec::new(),
            signal: None,
            switches: false,
        }
    }

    fn set(mut self, name: &'static str, tree: &Tree, unit: &'static str) -> Self {
        self.sets.push((name, tree.clone(), unit));
        self
    }

    fn supply(mut self, name: &'static str, tree: &Tree, unit: &'static str) -> Self {
        self.supplies.push((name, tree.clone(), unit));
        self
    }
}

/// What an inductor is a part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Coupling {
    None,
    /// Other inductors add to its voltage.
    Loose,
    /// All windings share the whole flux.
    Perfect,
}

/// Everything that reading an element needs.
pub(crate) struct Reader<'r, 'a> {
    pub env: &'r Env<'a>,
    pub maker: Maker<'r>,
    pub mode: Mode,
    pub coupling: Coupling,
    /// A parameter that replaces the value of the element.
    pub swept: Option<&'r String>,
    /// Decisions that were made, for other uses of the same subcircuit.
    pub decisions: &'r mut Vec<(Tree, Decision)>,
    pub messages: &'r mut Vec<Diagnostic>,
}

/// Values with names in the statement of an element.
pub(crate) struct Options {
    pub list: Vec<Assignment>,
}

impl Options {
    pub fn get(&self, name: &str) -> Option<Tree> {
        self.list.iter().rev().find(|own| own.name == name).map(|own| own.value.clone())
    }

    /// An option that would be ignored could change the circuit.
    pub fn only(&self, known: &[&str], element: &Element) -> Parsed<()> {
        let Some(own) = self.list.iter().find(|own| !known.contains(&own.name.as_str())) else {
            return Ok(());
        };
        let text = format!("the option `{}` of `{}` is not supported", own.name, element.name);
        Err(Diagnostic::error("unsupported", text).at(&own.origin, "here"))
    }
}

/// Reads an element.
pub(crate) fn plan(reader: &mut Reader, element: &Element) -> Parsed<Plan> {
    match element.letter() {
        'r' => reader.resistor(element),
        'c' => reader.capacitor(element),
        'l' => reader.inductor(element),
        'v' => reader.source(element, Supply::Voltage),
        'i' => reader.source(element, Supply::Current),
        'e' => reader.controlled(element, Supply::Voltage, Supply::Voltage),
        'g' => reader.controlled(element, Supply::Current, Supply::Voltage),
        'h' => reader.controlled(element, Supply::Voltage, Supply::Current),
        'f' => reader.controlled(element, Supply::Current, Supply::Current),
        'b' => reader.behavioural(element),
        's' => reader.switch(element, Supply::Voltage),
        'w' => reader.switch(element, Supply::Current),
        't' => reader.line(element),
        'x' => reader.subcircuit(element),
        'd' => reader.diode(element),
        'q' => reader.bipolar(element),
        'j' => reader.junction_transistor(element),
        'm' => reader.transistor(element),
        letter => {
            let what = match letter {
                'z' => "MESFET and IGBT devices",
                'o' => "lines with losses",
                'u' => "distributed RC lines and digital devices",
                'a' => "code models",
                'n' => "compiled Verilog-A models",
                'y' | 'p' => "coupled lines",
                _ => "elements of this kind",
            };
            let text = format!("`{}`: {what} are not supported yet", element.name);
            Err(Diagnostic::error("unsupported-element", text).at(&element.origin(), "here"))
        }
    }
}

/// Whether a value can come next, and not a name with `=`.
pub(crate) fn at_value(cursor: &Cursor) -> bool {
    let is_value = |kind| matches!(kind, Kind::Word | Kind::Expression);
    cursor.peek().is_some_and(|token| is_value(token.kind)) && !cursor.at_assignment()
}

/// Two names of nodes.
fn pair(cursor: &mut Cursor) -> Parsed<(String, String)> {
    Ok((node_name(cursor.name("a node")?), node_name(cursor.name("a node")?)))
}

impl Reader<'_, '_> {
    pub fn dialect(&self) -> Dialect {
        self.env.deck.dialect
    }

    /// The value of an expression that is a part of the model.
    pub fn fixed(&mut self, tree: &Tree) -> Parsed<f64> {
        let value = self.env.number(tree)?;
        self.env.fix(tree);
        self.decisions.push((tree.clone(), Decision::Value(value.to_bits())));
        Ok(value)
    }

    fn replacement(&self, at: &Origin) -> Option<Tree> {
        self.swept.map(|name| Tree::new(Node::Name(name.clone()), at.clone()))
    }

    pub fn is_zero(&mut self, tree: &Tree) -> Parsed<bool> {
        let zero = self.env.number(tree)? == 0.0;
        if zero {
            self.env.fix(tree);
        }
        self.decisions.push((tree.clone(), Decision::Zero(zero)));
        Ok(zero)
    }

    /// The first word, and a model card if it names one of these types.
    pub fn card(&self, name: &str, kinds: &[&str]) -> Option<Card> {
        self.env.model(name).filter(|card| kinds.contains(&card.kind.as_str()))
    }

    /// A model card that must exist.
    pub fn needed_card(&self, cursor: &mut Cursor, kinds: &[&str]) -> Parsed<Card> {
        let token = cursor.name("the name of a model")?;
        let at = cursor.statement.place(token.start);
        let Some(card) = self.env.model(&token.text) else {
            let text = format!("there is no model `{}`", token.text);
            return Err(Diagnostic::error("unknown-name", text).at(&at, "used here"));
        };
        if kinds.contains(&card.kind.as_str()) {
            return Ok(card);
        }
        let text = format!("the model `{}` has the type `{}`", card.name, card.kind);
        Err(Diagnostic::error("wrong-model", text)
            .at(&at, format!("needs `{}`", kinds.join("` or `")))
            .at(&card.origin, "defined here"))
    }

    fn options(&self, cursor: &mut Cursor) -> Parsed<Options> {
        Ok(Options { list: assignments(cursor, self.dialect(), &[])? })
    }

    /// The value and the model of a passive element, in any order, and its
    /// options.
    fn passive(
        &mut self,
        cursor: &mut Cursor,
        kinds: &[&str],
        own: &str,
    ) -> Parsed<(Option<Tree>, Option<Card>, Options)> {
        let (mut given, mut card) = (None, None);
        while at_value(cursor) {
            let name = cursor.peek().filter(|token| token.kind == Kind::Word);
            let found = name.and_then(|token| self.card(&token.text, kinds));
            if found.is_some() && card.is_none() {
                cursor.next += 1;
                card = found;
            } else if given.is_none() {
                given = Some(value(cursor, self.dialect())?);
            } else {
                return Err(cursor.error("unexpected", "expected a name with `=`"));
            }
        }
        let options = self.options(cursor)?;
        let given = options.get(own).or(given);
        Ok((given, card, options))
    }

    /// A value with everything that changes it: temperature, scale and number
    /// of parallel elements.
    fn adjusted(
        base: &Tree,
        (card, options): (Option<&Card>, &Options),
        parallel: &str,
        at: &Origin,
    ) -> Parsed<Tree> {
        let of_card = |name: &str| card.and_then(|card| card.get(name)).cloned();
        let either = |name: &str| options.get(name).or_else(|| of_card(name));
        let none = Tree::number(0.0, at);
        let mut result = base.clone();
        let (tc1, tc2) = (either("tc1"), either("tc2"));
        if tc1.is_some() || tc2.is_some() {
            let temperature = if let Some(own) = options.get("temp") {
                own
            } else {
                let above = options.get("dtemp").unwrap_or_else(|| none.clone());
                formula("temper + above", &[("above", &above)], at)?
            };
            let nominal = match of_card("tnom").or_else(|| of_card("tref")) {
                Some(own) => own,
                None => formula("tnom", &[], at)?,
            };
            let above = formula("a - b", &[("a", &temperature), ("b", &nominal)], at)?;
            let (tc1, tc2) = (tc1.unwrap_or_else(|| none.clone()), tc2.unwrap_or(none));
            let names = [("x", base), ("a", &tc1), ("b", &tc2), ("t", &above)];
            result = formula("x*(1 + a*t + b*t*t)", &names, at)?;
        }
        if let Some(scale) = options.get("scale") {
            result = formula("x*s", &[("x", &result), ("s", &scale)], at)?;
        }
        if let Some(count) = options.get("m") {
            result = formula(parallel, &[("x", &result), ("m", &count)], at)?;
        }
        Ok(result)
    }

    fn missing(element: &Element, what: &str) -> Diagnostic {
        let text = format!("`{}` has no {what}", element.name);
        Diagnostic::error("missing-value", text).at(&element.origin(), "here")
    }

    fn resistor(&mut self, element: &Element) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let at = element.origin();
        let (p, n) = pair(&mut cursor)?;
        let (given, card, options) = self.passive(&mut cursor, &["r", "res"], "r")?;
        options.only(&["r", "l", "w", "tc1", "tc2", "m", "scale", "temp", "dtemp"], element)?;
        let given = self.replacement(&at).or(given);
        let base = match (given, &card) {
            (Some(given), _) => given,
            (None, None) => return Err(Self::missing(element, "resistance")),
            (None, Some(card)) => sheet_resistance(card, &options, &at)?
                .ok_or_else(|| Self::missing(element, "resistance"))?,
        };
        self.warn_unused(
            card.as_ref(),
            &[
                "r", "rsh", "l", "w", "defl", "defw", "narrow", "short", "tc1", "tc2", "tnom",
                "tref",
            ],
        );
        let resistance = Self::adjusted(&base, (card.as_ref(), &options), "x/m", &at)?;
        let nodes = [("p", p.as_str()), ("n", n.as_str())];
        if resistance.varies() {
            let plan = Plan::new(self.maker.varying_resistor()?, &nodes);
            return Ok(plan.supply("r", &resistance, "Ohm"));
        }
        Ok(Plan::new(self.maker.resistor()?, &nodes).set("r", &resistance, "Ohm"))
    }

    pub fn warn_unused(&mut self, card: Option<&Card>, known: &[&str]) {
        if let Some(card) = card {
            self.messages.extend(card.unused(known));
        }
    }

    fn constant(value: &Tree, element: &Element) -> Parsed<()> {
        if !value.varies() {
            return Ok(());
        }
        let text = format!("the value of `{}` cannot depend on the circuit", element.name);
        Err(Diagnostic::error("unsupported", text)
            .at(value.origin(), "changes during a run")
            .help("write a source with `ddt()` instead"))
    }

    fn capacitor(&mut self, element: &Element) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let at = element.origin();
        let (p, n) = pair(&mut cursor)?;
        let (given, card, options) = self.passive(&mut cursor, &["c", "cap"], "c")?;
        let known = ["c", "l", "w", "tc1", "tc2", "m", "scale", "temp", "dtemp", "ic"];
        options.only(&known, element)?;
        let base = match (given, &card) {
            (Some(given), _) => given,
            (None, None) => return Err(Self::missing(element, "capacitance")),
            (None, Some(card)) => junction_capacitance(card, &options, &at)?
                .ok_or_else(|| Self::missing(element, "capacitance"))?,
        };
        self.warn_unused(
            card.as_ref(),
            &[
                "cap", "c", "cj", "cjsw", "l", "w", "defl", "defw", "narrow", "short", "tc1",
                "tc2", "tnom", "tref",
            ],
        );
        let capacitance = Self::adjusted(&base, (card.as_ref(), &options), "x*m", &at)?;
        Self::constant(&capacitance, element)?;
        let nodes = [("p", p.as_str()), ("n", n.as_str())];
        if self.is_zero(&capacitance)? {
            return Ok(Plan::new(self.maker.nothing(true)?, &nodes));
        }
        let mut plan = Plan::new(self.maker.capacitor()?, &nodes).set("c", &capacitance, "F");
        plan.starts.push(Start {
            variable: "v",
            own: options.get("ic"),
            nodes: Some((0, 1)),
            guess: false,
        });
        Ok(plan)
    }

    /// The inductance of an element, which couplings need too.
    pub fn inductance(&mut self, element: &Element) -> Parsed<Tree> {
        let mut cursor = element.cursor();
        pair(&mut cursor)?;
        let (given, card, options) = self.passive(&mut cursor, &["l", "ind"], "l")?;
        options.only(&["l", "tc1", "tc2", "m", "scale", "temp", "dtemp", "ic"], element)?;
        let of_card = card.as_ref().and_then(|card| card.get("ind").or_else(|| card.get("l")));
        let base = given.or_else(|| of_card.cloned());
        let base = base.ok_or_else(|| Self::missing(element, "inductance"))?;
        let parts = (card.as_ref(), &options);
        let inductance = Self::adjusted(&base, parts, "x/m", &element.origin())?;
        Self::constant(&inductance, element)?;
        Ok(inductance)
    }

    fn inductor(&mut self, element: &Element) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let (p, n) = pair(&mut cursor)?;
        let (_, card, options) = self.passive(&mut cursor, &["l", "ind"], "l")?;
        self.warn_unused(card.as_ref(), &["ind", "l", "tc1", "tc2", "tnom", "tref"]);
        let inductance = self.inductance(element)?;
        let nodes = [("p", p.as_str()), ("n", n.as_str())];
        if self.coupling == Coupling::None && self.is_zero(&inductance)? {
            return Ok(Plan::new(self.maker.nothing(false)?, &nodes));
        }
        if self.coupling == Coupling::Perfect {
            if let Some(start) = options.get("ic") {
                let text = "an inductor with perfect coupling cannot have a start value";
                return Err(Diagnostic::error("unsupported", text)
                    .at(start.origin(), "here")
                    .help("use a coupling slightly below 1"));
            }
            return Ok(Plan::new(self.maker.winding()?, &nodes).set("l", &inductance, "H"));
        }
        let component = self.maker.inductor(self.coupling == Coupling::Loose)?;
        let mut plan = Plan::new(component, &nodes).set("l", &inductance, "H");
        plan.starts.push(Start {
            variable: "i",
            own: options.get("ic"),
            nodes: None,
            guess: false,
        });
        Ok(plan)
    }

    fn source(&mut self, element: &Element, supply: Supply) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let (p, n) = pair(&mut cursor)?;
        let at = element.origin();
        let dialect = self.dialect();
        let (mut steady, mut signal, mut wave) = (None, None, None);
        let mut count = None;
        loop {
            cursor.skip();
            let Some(token) = cursor.peek() else { break };
            if cursor.accept_word("dc") {
                cursor.accept(Kind::Equals);
                // LTspice writes `dc 0` as `dc` too.
                let present = at_value(&cursor) && !is_keyword(&cursor);
                let zero = Tree::number(0.0, &at);
                steady = Some(if present { value(&mut cursor, dialect)? } else { zero });
            } else if cursor.accept_word("ac") {
                cursor.accept(Kind::Equals);
                let mut next = |default: f64| {
                    cursor.accept(Kind::Comma);
                    if at_value(&cursor) && !is_keyword(&cursor) {
                        return value(&mut cursor, dialect);
                    }
                    Ok(Tree::number(default, &at))
                };
                signal = Some((next(1.0)?, next(0.0)?));
            } else if let Some(kind) = waveform::kind(&token.text)
                && !cursor.at_assignment()
            {
                cursor.next += 1;
                wave = Some(Wave::read(kind, &mut cursor, dialect)?);
            } else if cursor.at_assignment() && token.text == "m" && supply == Supply::Current {
                cursor.next += 2;
                count = Some(value(&mut cursor, dialect)?);
            } else if at_value(&cursor) && steady.is_none() && wave.is_none() && signal.is_none() {
                steady = Some(value(&mut cursor, dialect)?);
            } else {
                let text = format!("this part of `{}` is not supported", element.name);
                return Err(cursor.error("unsupported", text));
            }
        }
        for tree in [&steady, &count].into_iter().flatten() {
            if tree.varies() {
                let text = "an independent source cannot depend on the circuit";
                return Err(Diagnostic::error("unsupported", text)
                    .at(tree.origin(), "changes during a run")
                    .help("use a `B` source"));
            }
        }
        steady = self.replacement(&at).or(steady);
        let wave = if matches!(self.mode, Mode::Rest | Mode::Signals) && steady.is_some() {
            None
        } else {
            wave
        };
        let (shape, sets) = if let Some(wave) = wave {
            wave.shape(self, supply.unit(), &at)?
        } else {
            let steady = steady.unwrap_or_else(|| Tree::number(0.0, &at));
            (Shape::Constant, vec![("dc", steady, supply.unit())])
        };
        let nodes = [("p", p.as_str()), ("n", n.as_str())];
        signal = signal.filter(|_| self.mode == Mode::Signals);
        let extras = (count.is_some(), signal.is_some());
        let mut plan = Plan::new(self.maker.source(supply, &shape, extras)?, &nodes);
        plan.sets = sets;
        if let Some(count) = &count {
            plan = plan.set("m", count, "1");
        }
        plan.signal = signal;
        Ok(plan)
    }

    /// The elements E, F, G and H.
    fn controlled(&mut self, element: &Element, supply: Supply, by: Supply) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let (p, n) = pair(&mut cursor)?;
        let at = element.origin();
        let mut value = self.control(&mut cursor, by, element)?;
        let options = self.options(&mut cursor)?;
        options.only(if supply == Supply::Current { &["m"] } else { &[] }, element)?;
        if let Some(count) = options.get("m") {
            value = formula("x*m", &[("x", &value), ("m", &count)], &at)?;
        }
        let nodes = [("p", p.as_str()), ("n", n.as_str())];
        Ok(Plan::new(self.maker.controlled(supply)?, &nodes).supply("value", &value, supply.unit()))
    }

    /// What a controlled source supplies.
    fn control(&mut self, cursor: &mut Cursor, by: Supply, element: &Element) -> Parsed<Tree> {
        let dialect = self.dialect();
        let word = cursor.peek().map_or("", |token| token.text.as_str());
        match word {
            "value" | "vol" | "cur" => {
                cursor.next += 1;
                cursor.accept(Kind::Equals);
                return crate::deck::raw(cursor, dialect);
            }
            "table" => {
                cursor.next += 1;
                return Self::table(cursor, dialect);
            }
            "laplace" | "freq" | "chebyshev" => {
                let text = format!("`{word}` in `{}` is not supported", element.name);
                return Err(cursor.error("unsupported", text));
            }
            _ => {}
        }
        let mut count = None;
        if cursor.accept_word("poly") {
            cursor.skip();
            let tree = value(cursor, dialect)?;
            let number = self.fixed(&tree)?;
            if !(number.fract() == 0.0 && (1.0..=20.0).contains(&number)) {
                let text = "a polynomial can have from 1 to 20 variables";
                let error = Diagnostic::error("invalid-value", text);
                return Err(error.at(tree.origin(), format!("is {number}")));
            }
            count = Some(number);
        }
        let mut controls = Vec::new();
        for _ in 0..count.map_or(1, whole) {
            cursor.skip();
            let at = cursor.place();
            let node = match by {
                Supply::Voltage => {
                    let (a, b) = pair(cursor)?;
                    Node::Voltage(a, Some(b))
                }
                Supply::Current => Node::Current(cursor.name("a source")?.text.clone()),
            };
            controls.push(Tree::new(node, at));
        }
        cursor.skip();
        if count.is_none() {
            let gain = fixed_part(value(cursor, dialect)?);
            return formula("k*x", &[("k", &gain), ("x", &controls[0])], &element.origin());
        }
        let mut factors = Vec::new();
        while at_value(cursor) {
            factors.push(fixed_part(value(cursor, dialect)?));
            cursor.skip();
        }
        polynomial(&controls, &factors, &element.origin())
    }

    /// `table {x} = (x1, y1) (x2, y2)`.
    fn table(cursor: &mut Cursor, dialect: Dialect) -> Parsed<Tree> {
        cursor.accept(Kind::Equals);
        let at = cursor.place();
        let mut arguments = vec![value(cursor, dialect)?];
        cursor.accept(Kind::Equals);
        cursor.skip();
        while at_value(cursor) {
            arguments.push(value(cursor, dialect)?);
            cursor.skip();
        }
        Ok(Tree::new(Node::Call("table".to_owned(), arguments), at))
    }

    fn behavioural(&mut self, element: &Element) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let (p, n) = pair(&mut cursor)?;
        let options = self.options(&mut cursor)?;
        options.only(&["v", "i", "tc1", "tc2", "m", "temp", "dtemp"], element)?;
        let (supply, value) = match (options.get("v"), options.get("i")) {
            (Some(value), None) => (Supply::Voltage, value),
            (None, Some(value)) => (Supply::Current, value),
            _ => {
                let text = format!("`{}` needs either `v=` or `i=`", element.name);
                return Err(Diagnostic::error("missing-value", text).at(&element.origin(), "here"));
            }
        };
        let value = Self::adjusted(&value, (None, &options), "x*m", &element.origin())?;
        let nodes = [("p", p.as_str()), ("n", n.as_str())];
        Ok(Plan::new(self.maker.controlled(supply)?, &nodes).supply("value", &value, supply.unit()))
    }

    fn switch(&mut self, element: &Element, by: Supply) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let (p, n) = pair(&mut cursor)?;
        let mut nodes = vec![("p", p), ("n", n)];
        let mut control = None;
        if by == Supply::Voltage {
            let (a, b) = pair(&mut cursor)?;
            nodes.extend([("cp", a), ("cn", b)]);
        } else {
            let at = cursor.place();
            let source = cursor.name("a source")?.text.clone();
            control = Some(Tree::new(Node::Current(source), at));
        }
        let kinds: &[&str] =
            if by == Supply::Voltage { &["sw", "vswitch"] } else { &["csw", "iswitch"] };
        let card = self.needed_card(&mut cursor, kinds)?;
        let at = element.origin();
        let mut closed = Tree::number(0.0, &at);
        while cursor.peek().is_some() {
            if cursor.accept_word("on") {
                closed = Tree::number(1.0, &at);
            } else if !cursor.accept_word("off") {
                return Err(cursor.error("unexpected", "expected `on` or `off`"));
            }
        }
        let names = if by == Supply::Voltage {
            ["vt", "vh", "von", "voff"]
        } else {
            ["it", "ih", "ion", "ioff"]
        };
        let nodes: Vec<(&str, &str)> = nodes.iter().map(|(own, node)| (*own, &**node)).collect();
        let get = |name: &str, default: f64| {
            card.get(name).cloned().unwrap_or_else(|| Tree::number(default, &at))
        };
        let has = |name: &str| card.get(name).is_some();
        // PSpice has gradual switches with two levels.
        let smooth =
            matches!(card.kind.as_str(), "vswitch" | "iswitch") && !has(names[0]) && !has(names[1]);
        let known: &[&str] = if smooth {
            &["ron", "roff", names[2], names[3]]
        } else {
            &["ron", "roff", names[0], names[1]]
        };
        self.warn_unused(Some(&card), known);
        let unit = by.unit();
        let mut plan = if smooth {
            let on = get(names[2], if by == Supply::Voltage { 1.0 } else { 1e-3 });
            let plan = Plan::new(self.maker.smooth_switch(by)?, &nodes);
            let plan = plan.set("on", &on, unit).set("off", &get(names[3], 0.0), unit);
            plan.set("roff", &get("roff", 1e6), "Ohm")
        } else {
            let (middle, half) = (get(names[0], 0.0), get(names[1], 0.0));
            let parts = [("t", &middle), ("h", &half)];
            let plan = Plan::new(self.maker.switch(by)?, &nodes);
            let plan = plan.set("on", &formula("t + h", &parts, &at)?, unit);
            let plan = plan.set("off", &formula("t - h", &parts, &at)?, unit);
            plan.set("closed", &closed, "1").set("roff", &get("roff", 1e12), "Ohm")
        };
        plan.switches = !smooth;
        plan = plan.set("ron", &get("ron", 1.0), "Ohm");
        if let Some(control) = control {
            plan = plan.supply("control", &control, "A");
        }
        Ok(plan)
    }

    fn line(&mut self, element: &Element) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let (p, n) = pair(&mut cursor)?;
        let (far_p, far_n) = pair(&mut cursor)?;
        let options = self.options(&mut cursor)?;
        options.only(&["z0", "zo", "td", "f", "nl"], element)?;
        let at = element.origin();
        let impedance = options.get("z0").or_else(|| options.get("zo"));
        let impedance = impedance.ok_or_else(|| Self::missing(element, "impedance `z0`"))?;
        let delay = match (options.get("td"), options.get("f")) {
            (Some(delay), _) => delay,
            (None, Some(frequency)) => {
                let length = options.get("nl").unwrap_or_else(|| Tree::number(0.25, &at));
                formula("n/f", &[("n", &length), ("f", &frequency)], &at)?
            }
            (None, None) => return Err(Self::missing(element, "delay `td` or frequency `f`")),
        };
        let at_rest = matches!(self.mode, Mode::Run { given: true, .. });
        let nodes = [("p", &*p), ("n", &*n), ("p2", &*far_p), ("n2", &*far_n)];
        let plan = Plan::new(self.maker.line(at_rest)?, &nodes);
        Ok(plan.set("z0", &impedance, "Ohm").set("td", &delay, "s"))
    }

    fn subcircuit(&mut self, element: &Element) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let mut names = Vec::new();
        loop {
            cursor.skip();
            if cursor.peek().is_none() || cursor.at_assignment() || cursor.accept_word("params:") {
                break;
            }
            names.push(cursor.name("a node")?);
        }
        let options = self.options(&mut cursor)?;
        let Some(name) = names.pop() else {
            return Err(Self::missing(element, "subcircuit"));
        };
        let at = element.statement.place(name.start);
        let Some(scope) = self.env.subcircuit(&name.text) else {
            let text = format!("there is no subcircuit `{}`", name.text);
            return Err(Diagnostic::error("unknown-name", text).at(&at, "used here"));
        };
        let inner = &self.env.deck.scopes[scope];
        if names.len() != inner.pins.len() {
            let (has, given) = (inner.pins.len(), names.len());
            let text = format!("`{}` has {has} pins, but {given} nodes are given", inner.name);
            return Err(Diagnostic::error("argument-count", text)
                .at(&element.origin(), "used here")
                .at(&inner.origin, "defined here"));
        }
        for own in &options.list {
            if !inner.formals.iter().any(|formal| formal.name == own.name) {
                let text = format!("`{}` has no parameter `{}`", inner.name, own.name);
                return Err(Diagnostic::error("unknown-name", text)
                    .at(&own.origin, "given here")
                    .at(&inner.origin, "defined here"));
            }
        }
        let given = options.list.into_iter().map(|own| (own.name, own.value)).collect();
        Ok(Plan {
            part: Part::Sub { scope, given },
            nodes: names.into_iter().map(|token| ("", node_name(token))).collect(),
            sets: Vec::new(),
            supplies: Vec::new(),
            starts: Vec::new(),
            signal: None,
            switches: false,
        })
    }
}

fn is_keyword(cursor: &Cursor) -> bool {
    cursor.peek().is_some_and(|token| {
        matches!(token.text.as_str(), "ac" | "dc") || waveform::kind(&token.text).is_some()
    })
}

/// The resistance of a strip from its size and the resistance of a square.
fn sheet_resistance(card: &Card, options: &Options, at: &Origin) -> Parsed<Option<Tree>> {
    let Some(sheet) = card.get("rsh") else { return Ok(card.get("r").cloned()) };
    let [length, width, narrow, short] = strip(card, options, at, Some(10e-6));
    let (Some(length), Some(width)) = (length, width) else { return Ok(None) };
    let (Some(narrow), Some(short)) = (narrow, short) else { return Ok(None) };
    let names = [("q", sheet), ("l", &length), ("w", &width), ("n", &narrow), ("s", &short)];
    formula("q*(l - 2*s)/(w - 2*n)", &names, at).map(Some)
}

/// Length, width, and how much narrower and shorter a strip is than drawn.
fn strip(card: &Card, options: &Options, at: &Origin, length: Option<f64>) -> [Option<Tree>; 4] {
    let pick = |name: &str, other: &str, default: Option<f64>| {
        let of_card = || card.get(name).or_else(|| card.get(other)).cloned();
        let default = default.map(|value| Tree::number(value, at));
        options.get(name).or_else(of_card).or(default)
    };
    let of_card =
        |name: &str| Some(card.get(name).cloned().unwrap_or_else(|| Tree::number(0.0, at)));
    let width = pick("w", "defw", Some(10e-6));
    [pick("l", "defl", length), width, of_card("narrow"), of_card("short")]
}

/// The capacitance of a plate from its area and its edge.
fn junction_capacitance(card: &Card, options: &Options, at: &Origin) -> Parsed<Option<Tree>> {
    if let Some(own) = card.get("cap").or_else(|| card.get("c")) {
        return Ok(Some(own.clone()));
    }
    let Some(area) = card.get("cj") else { return Ok(None) };
    let edge = card.get("cjsw").cloned().unwrap_or_else(|| Tree::number(0.0, at));
    let [Some(length), Some(width), Some(narrow), Some(short)] = strip(card, options, at, None)
    else {
        return Ok(None);
    };
    let base = [("l", &length), ("w", &width), ("n", &narrow), ("s", &short)];
    let (length, width) = (formula("l - s", &base, at)?, formula("w - n", &base, at)?);
    let names = [("a", area), ("e", &edge), ("l", &length), ("w", &width)];
    formula("a*l*w + 2*e*(l + w)", &names, at).map(Some)
}

/// A gain, which is a parameter even where it stands beside voltages.
fn fixed_part(tree: Tree) -> Tree {
    let origin = tree.origin().clone();
    Tree::new(Node::Fixed(tree), origin)
}

/// A polynomial of several variables. Its terms are ordered by degree, and
/// within a degree as `x1*x1, x1*x2, ..., x2*x2, x2*x3, ...`.
fn polynomial(controls: &[Tree], factors: &[Tree], at: &Origin) -> Parsed<Tree> {
    if let ([x], [factor]) = (controls, factors) {
        return formula("k*x", &[("k", factor), ("x", x)], at);
    }
    let mut result = Tree::number(0.0, at);
    // The variables of the present term, never falling.
    let mut term: Vec<usize> = Vec::new();
    for factor in factors {
        if term.len() > 20 {
            let error = Diagnostic::error("too-large", "a polynomial has terms of degree 20");
            return Err(error.at(factor.origin(), "stopped here"));
        }
        let mut product = factor.clone();
        for k in &term {
            product = formula("p*x", &[("p", &product), ("x", &controls[*k])], at)?;
        }
        result = formula("r + p", &[("r", &result), ("p", &product)], at)?;
        // The next term.
        let last = term.iter().rposition(|k| k + 1 < controls.len());
        if let Some(position) = last {
            let next = term[position] + 1;
            term[position..].fill(next);
        } else {
            term = vec![0; term.len() + 1];
        }
    }
    Ok(result)
}
