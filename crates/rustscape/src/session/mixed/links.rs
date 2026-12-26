//! Connections that are not part of a model.

use super::{Counter, Coupling, Feed, Giver, Sample, Taker, Threshold, Wire};
use crate::digital::{Declared, Item, Program};
use crate::units::Unit;
use crate::{
    BinaryOp, Crossing, Diagnostic, Event, Initial, Origin, Priority, Shape, Trigger, Variable,
    VariableId, VariableKind,
};

/// One end of a [`Link`].
#[derive(Debug, Clone, PartialEq)]
pub struct End(Kind);

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Pin(String),
    Net(String),
    Levels { input: String, low: f64, high: f64, unknown: f64 },
    Threshold { variable: String, rising: f64, falling: f64 },
    Number(String),
}

impl End {
    /// A pin, which the program drives or reads with
    /// [`MixedSimulation::exchange`](super::MixedSimulation::exchange).
    pub fn pin(name: impl Into<String>) -> Self {
        Self(Kind::Pin(name.into()))
    }

    /// A net or a variable of the digital part, by its path, such as
    /// `top.pwm`.
    pub fn net(path: impl Into<String>) -> Self {
        Self(Kind::Net(path.into()))
    }

    /// An input of the analog part that has one of two values, in SI units. An
    /// unknown level gives their mean, as does one that nothing drives.
    pub fn levels(input: impl Into<String>, low: f64, high: f64) -> Self {
        let unknown = f64::midpoint(low, high);
        Self(Kind::Levels { input: input.into(), low, high, unknown })
    }

    /// A variable of the analog part that is a level: one above a value in SI
    /// units, and zero below.
    pub fn threshold(variable: impl Into<String>, value: f64) -> Self {
        Self::hysteresis(variable, value, value)
    }

    /// The same with two values: the level becomes one above `rising`, and zero
    /// below `falling`.
    pub fn hysteresis(variable: impl Into<String>, rising: f64, falling: f64) -> Self {
        Self(Kind::Threshold { variable: variable.into(), rising, falling })
    }

    /// Finds an end by the name of its kind, for bindings: `pin`, `net`, `levels`,
    /// `threshold` or `number`.
    ///
    /// `levels` uses both numbers as the values for zero and one. `threshold`
    /// uses them as the values below which the level becomes zero and above
    /// which it becomes one. For the others they have no meaning.
    ///
    /// # Errors
    ///
    /// Fails for another name.
    pub fn of_kind(kind: &str, name: &str, low: f64, high: f64) -> super::Outcome<Self> {
        Ok(match kind {
            "pin" => Self::pin(name),
            "net" => Self::net(name),
            "levels" => Self::levels(name, low, high),
            "threshold" => Self::hysteresis(name, high, low),
            "number" => Self::number(name),
            _ => {
                let text = format!("a link has no end of the kind `{kind}`");
                let help = "there are `pin`, `net`, `levels`, `threshold` and `number`";
                return Err(Diagnostic::error("invalid-setting", text).help(help).into());
            }
        })
    }

    /// A number in SI units: an input of the analog part that gets the value of
    /// a digital vector or real number, or a variable that a real net or
    /// variable of the digital part reads.
    pub fn number(name: impl Into<String>) -> Self {
        Self(Kind::Number(name.into()))
    }
}

/// A connection from one end to another.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    from: End,
    to: End,
}

impl Link {
    /// A connection through which `to` gets what `from` has.
    #[must_use]
    pub const fn new(from: End, to: End) -> Self {
        Self { from, to }
    }
}

/// How late a crossing may be found, in seconds.
const TOLERANCE: f64 = 1e-12;

/// Adds links to the parts of a model.
pub(super) struct Wiring<'a> {
    pub model: &'a mut crate::Model,
    pub program: Option<&'a Program>,
    pub coupling: &'a mut Coupling,
}

type Outcome<T = ()> = Result<T, Diagnostic>;

fn unknown(what: &str, name: &str) -> Diagnostic {
    Diagnostic::error("unknown-name", format!("there is no {what} `{name}`"))
}

fn impossible(text: String) -> Diagnostic {
    Diagnostic::error("invalid-request", text)
}

impl Wiring<'_> {
    pub fn add(&mut self, links: &[Link]) -> Outcome {
        for link in links {
            self.link(link)?;
        }
        Ok(())
    }

    fn link(&mut self, link: &Link) -> Outcome {
        match (&link.from.0, &link.to.0) {
            (Kind::Net(net), Kind::Levels { input, low, high, unknown }) => {
                let item = self.bit(net)?;
                check(&[*low, *high, *unknown])?;
                let (low, high, unknown) = (*low, *high, *unknown);
                self.feed(input, Giver::Level { item, low, high, unknown })
            }
            (Kind::Pin(pin), Kind::Levels { input, low, high, .. }) => {
                check(&[*low, *high])?;
                let pin = self.input(pin)?;
                self.feed(input, Giver::Pin { pin, low: *low, high: *high })
            }
            (Kind::Net(net), Kind::Number(input)) => {
                let item = self.item(net)?;
                if !self.is_real(item) && self.width(item) > 64 {
                    let text = format!("`{net}` has more than 64 bits, too many for a number");
                    return Err(impossible(text));
                }
                self.feed(input, Giver::Number { item })
            }
            (Kind::Number(variable), Kind::Net(net)) => {
                let item = self.item(net)?;
                self.variable(variable)?;
                if !self.is_real(item) {
                    let text = format!("`{net}` is no real number, which `{variable}` needs");
                    return Err(impossible(text));
                }
                self.free(item, net)?;
                self.coupling.samples.push(Sample { variable: variable.clone(), item });
                Ok(())
            }
            (Kind::Threshold { variable, rising, falling }, to) => {
                let taker = match to {
                    Kind::Net(net) => {
                        let item = self.bit(net)?;
                        self.free(item, net)?;
                        Taker::Item(item)
                    }
                    Kind::Pin(pin) => Taker::Pin(self.output(pin)?),
                    _ => return Err(misfit()),
                };
                self.watch(variable, (*rising, *falling), taker)
            }
            (Kind::Net(net), Kind::Pin(pin)) => {
                let wire = Wire { item: self.bit(net)?, pin: self.output(pin)? };
                self.coupling.shown.push(wire);
                Ok(())
            }
            (Kind::Pin(pin), Kind::Net(net)) => {
                let wire = Wire { item: self.bit(net)?, pin: self.input(pin)? };
                self.free(wire.item, net)?;
                self.coupling.driven.push(wire);
                Ok(())
            }
            _ => Err(misfit()),
        }
    }

    fn pin(&mut self, name: &str) -> usize {
        let pins = &mut self.coupling.pins;
        pins.iter().position(|own| own == name).unwrap_or_else(|| {
            pins.push(name.to_owned());
            pins.len() - 1
        })
    }

    /// A pin whose levels come from the program that uses the model.
    fn input(&mut self, name: &str) -> Outcome<usize> {
        let pin = self.pin(name);
        if self.coupling.is_output(pin) {
            let text = format!("the pin `{name}` cannot be both an input and an output");
            return Err(impossible(text));
        }
        Ok(pin)
    }

    /// A pin whose levels come from the model.
    fn output(&mut self, name: &str) -> Outcome<usize> {
        let pin = self.pin(name);
        if self.coupling.is_output(pin) {
            return Err(impossible(format!("the pin `{name}` has two sources")));
        }
        if self.coupling.is_input(pin) {
            let text = format!("the pin `{name}` cannot be both an input and an output");
            return Err(impossible(text));
        }
        Ok(pin)
    }

    /// Fails if another link gives this digital value.
    fn free(&self, item: u32, name: &str) -> Outcome {
        if self.coupling.is_given(item) {
            return Err(impossible(format!("two links give `{name}` its value")));
        }
        Ok(())
    }

    fn declared(&self, item: u32) -> Option<&Item> {
        self.program?.items.get(item as usize)
    }

    fn item(&self, path: &str) -> Outcome<u32> {
        let Some(program) = self.program else {
            let text = format!("there is no digital part, in which `{path}` could be");
            return Err(impossible(text));
        };
        let found = program.items.iter().position(|item| program.path(item) == path);
        let item = found.and_then(|item| u32::try_from(item).ok());
        let item = item.ok_or_else(|| unknown("digital net or variable", path))?;
        match self.declared(item) {
            Some(own) if own.elements.is_none() && !matches!(own.declared, Declared::Event) => {
                Ok(item)
            }
            _ => Err(impossible(format!("`{path}` is no single value"))),
        }
    }

    fn is_real(&self, item: u32) -> bool {
        self.declared(item).is_some_and(|own| {
            matches!(own.declared, Declared::Real | Declared::RealTime | Declared::RealNet)
        })
    }

    fn width(&self, item: u32) -> u32 {
        self.declared(item).map_or(0, Item::width)
    }

    /// An item with a single bit.
    fn bit(&self, path: &str) -> Outcome<u32> {
        let item = self.item(path)?;
        if self.is_real(item) || self.width(item) != 1 {
            return Err(impossible(format!("`{path}` is no single bit")));
        }
        Ok(item)
    }

    fn feed(&mut self, input: &str, giver: Giver) -> Outcome {
        let known = self.model.variables.iter().find(|own| own.name == input);
        if !known.is_some_and(|own| own.kind == VariableKind::Input && own.shape.is_scalar()) {
            return Err(unknown("input", input));
        }
        if self.coupling.feeds.iter().any(|feed| feed.input == input) {
            return Err(impossible(format!("the input `{input}` has two sources")));
        }
        self.coupling.feeds.push(Feed { input: input.to_owned(), giver, counts: false });
        Ok(())
    }

    fn variable(&self, name: &str) -> Outcome<VariableId> {
        let found = self.model.variables.iter().position(|own| own.name == name);
        match found {
            Some(index) if self.model.variables[index].shape.is_scalar() => {
                Ok(VariableId::from_index(u32::try_from(index).unwrap_or(u32::MAX)))
            }
            Some(_) => Err(impossible(format!("`{name}` is an array"))),
            None => Err(unknown("variable", name)),
        }
    }

    /// Lets the model count how often a variable passes two values.
    fn watch(&mut self, name: &str, values: (f64, f64), taker: Taker) -> Outcome {
        let (rising, falling) = values;
        check(&[rising, falling])?;
        if rising < falling {
            let text = format!("a level of `{name}` cannot rise at {rising} and fall at {falling}");
            return Err(impossible(text));
        }
        let variable = self.variable(name)?;
        for (value, level) in [(rising, true), (falling, false)] {
            let counter = format!("#crossings{}", self.coupling.counters.len());
            self.count(variable, value, level, &counter);
            self.coupling.counters.push(Counter { variable: counter, taker, level });
        }
        let variable = name.to_owned();
        self.coupling.thresholds.push(Threshold { variable, rising, falling, taker });
        Ok(())
    }

    fn count(&mut self, variable: VariableId, value: f64, level: bool, counter: &str) {
        let origin =
            Origin::Generated { reason: "a crossing for a link".to_owned(), from: Vec::new() };
        let model = &mut *self.model;
        let graph = &mut model.graph;
        let zero = graph.constant(0.0);
        let one = graph.constant(1.0);
        let id = VariableId::from_index(u32::try_from(model.variables.len()).unwrap_or(u32::MAX));
        model.variables.push(Variable {
            name: counter.to_owned(),
            unit: Unit::one(),
            shape: Shape::SCALAR,
            kind: VariableKind::Discrete,
            nominal: None,
            bounds: None,
            initial: Some(Initial { value: zero, priority: Priority::High }),
            origin: origin.clone(),
        });
        let watched = graph.variable(variable, Shape::SCALAR);
        let limit = graph.constant(value);
        let above = graph.binary(BinaryOp::Greater, watched, limit);
        let below = graph.binary(BinaryOp::Less, watched, limit);
        let count = graph.variable(id, Shape::SCALAR);
        let next = graph.binary(BinaryOp::Add, count, one);
        let tolerance = graph.constant(TOLERANCE);
        let (up, down) = if level { (one, zero) } else { (zero, one) };
        model.events.push(Event {
            trigger: Trigger::Crosses(Box::new(Crossing {
                above,
                below,
                rising: up,
                falling: down,
                size: watched,
                time_tolerance: Some(tolerance),
                value_tolerance: None,
                from_zero: false,
            })),
            otherwise: false,
            then: false,
            stop: None,
            initial: false,
            updates: vec![(id, next)],
            messages: Vec::new(),
            origin,
        });
    }
}

fn misfit() -> Diagnostic {
    let help = "levels, thresholds and pins go with single bits, and numbers with vectors and \
        real values of the digital part";
    impossible("a link cannot connect these two ends".to_owned()).help(help)
}

fn check(values: &[f64]) -> Outcome {
    match values.iter().find(|value| !value.is_finite()) {
        Some(value) => Err(impossible(format!("a level cannot be {value}"))),
        None => Ok(()),
    }
}
