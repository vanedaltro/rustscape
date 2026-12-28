//! Models with a digital and an analog part in one run.
//!
//! Such a model comes from a program in Verilog-AMS, whose file ends in
//! `.vams`, with [`Project::mixed`]. Or [`Model::coupled`] connects any other
//! model, such as one in Scape, with a design in digital Verilog and with pins
//! that a program in Rust drives and reads.

mod digital_part;
mod links;
mod run;

use std::sync::Arc;

pub use links::{End, Link};
pub use run::{Edge, MixedSimulation, MixedSnapshot, Written};

use self::links::Wiring;
use super::project::Source;
use super::{CompileOptions, CompiledModel, DigitalModel, Error, Model, Options, Outcome, Project};
use crate::compiler::InputDerivative;
use crate::verilog::{self, InsertedConverter, Plane};
use crate::{Diagnostic, digital};

/// How to build a program in Verilog-AMS.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MixedOptions {
    /// The name of the `connectrules` to use. A program with only one of them
    /// needs none.
    pub rules: Option<String>,
    /// Resolves disciplines in the detailed way instead of the basic one: nets
    /// below an analog one are analog too, as far as no digital discipline
    /// was declared.
    pub detailed: bool,
    /// Further connections, such as pins.
    pub links: Vec<Link>,
    /// How to compile the analog part.
    pub compile: CompileOptions,
}

/// Where the analog part gets a value from.
#[derive(Debug, Clone, PartialEq)]
enum Giver {
    /// Bits of a digital value.
    Bits { item: u32, element: Option<u32>, offset: u32, width: u32, signed: bool, plane: Plane },
    /// A bit that stands for one of three values.
    Level { item: u32, low: f64, high: f64, unknown: f64 },
    /// The same for a pin.
    Pin { pin: usize, low: f64, high: f64 },
    /// The number of a digital value, all bits of which must be known.
    Number { item: u32 },
}

/// An input of the analog part that someone else gives.
#[derive(Debug, Clone, PartialEq)]
struct Feed {
    input: String,
    giver: Giver,
    /// Whether it counts events, of which there are none before the start.
    counts: bool,
}

/// A value of the analog part that the digital one reads.
#[derive(Debug, Clone, PartialEq)]
struct Sample {
    variable: String,
    item: u32,
}

/// Who learns about a crossing or a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taker {
    /// A digital net or variable that becomes one or zero.
    Item(u32),
    /// An event, which happens.
    Event(u32),
    Pin(usize),
}

/// A variable of the analog part that counts crossings.
#[derive(Debug, Clone, PartialEq)]
struct Counter {
    variable: String,
    taker: Taker,
    /// The level afterwards.
    level: bool,
}

/// An analog value that is a level for someone.
#[derive(Debug, Clone, PartialEq)]
struct Threshold {
    variable: String,
    rising: f64,
    falling: f64,
    taker: Taker,
}

/// A digital value that a pin shows, or a pin that sets one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wire {
    pin: usize,
    item: u32,
}

/// Everything that goes from one part to another.
#[derive(Debug, Clone, Default, PartialEq)]
struct Coupling {
    feeds: Vec<Feed>,
    samples: Vec<Sample>,
    counters: Vec<Counter>,
    thresholds: Vec<Threshold>,
    /// From the digital part to pins, and from pins to it.
    shown: Vec<Wire>,
    driven: Vec<Wire>,
    pins: Vec<String>,
}

impl Coupling {
    /// Whether the model drives a pin, so that nobody else can.
    fn is_output(&self, pin: usize) -> bool {
        self.shown.iter().any(|wire| wire.pin == pin)
            || self.thresholds.iter().any(|own| own.taker == Taker::Pin(pin))
    }

    /// Whether the program that uses the model gives the levels of a pin.
    fn is_input(&self, pin: usize) -> bool {
        self.driven.iter().any(|wire| wire.pin == pin)
            || self
                .feeds
                .iter()
                .any(|feed| matches!(feed.giver, Giver::Pin { pin: own, .. } if own == pin))
    }

    /// Whether a link already gives a digital net or variable its value.
    fn is_given(&self, item: u32) -> bool {
        self.samples.iter().any(|own| own.item == item)
            || self.driven.iter().any(|wire| wire.item == item)
            || self.thresholds.iter().any(|own| own.taker == Taker::Item(item))
    }
}

/// A model with an analog part, a digital one or none, and their connections.
///
/// ```
/// # let directory = std::env::temp_dir().join(format!("mixed-{}", std::process::id()));
/// # std::fs::create_dir_all(&directory).unwrap();
/// # let path = directory.join("charge.vams");
/// # std::fs::write(&path, r#"
/// # `include "connect.vams"
/// # `timescale 1us/1ns
/// # module charge;
/// #     electrical gnd; ground gnd;
/// #     reg on;
/// #     wire x;
/// #     electrical y;
/// #     assign x = on;
/// #     resistor #(.r(900)) r1(x, y);
/// #     capacitor #(.c(1u)) c1(y, gnd);
/// #     initial begin on = 0; #1000 on = 1; end
/// # endmodule
/// # module resistor(inout p, inout n);
/// #     electrical p, n; parameter real r = 1; analog V(p, n) <+ r * I(p, n);
/// # endmodule
/// # module capacitor(inout p, inout n);
/// #     electrical p, n; parameter real c = 1; analog I(p, n) <+ c * ddt(V(p, n));
/// # endmodule
/// # "#).unwrap();
/// use rustscape::session::{MixedOptions, Options, Project};
///
/// // `on` is a `reg` that becomes one at 1 ms. It drives 900 ohms and 1 uF
/// // through a converter with 100 ohms. The port is an `inout`, so the
/// // converter works in both directions.
/// let model = Project::open(&path)?.mixed(None, &[], &MixedOptions::default())?;
/// assert_eq!(model.converters()[0].module, "electrical_and_logic");
/// let mut run = model.simulate(&Options::until(2e-3))?;
/// run.run()?;
/// let voltage = run.analog().value("y.V", None)?;
/// assert!((voltage - 5.0 * (1.0 - (-1.0_f64).exp())).abs() < 1e-2);
/// # std::fs::remove_dir_all(&directory).unwrap();
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct MixedModel {
    analog: CompiledModel,
    digital: Option<DigitalModel>,
    coupling: Arc<Coupling>,
    converters: Arc<Vec<InsertedConverter>>,
    warnings: Arc<Vec<Diagnostic>>,
}

/// Compiles the analog part with everything that the links add to it.
fn assemble(
    mut model: crate::Model,
    source: Arc<Source>,
    digital: Option<DigitalModel>,
    mut coupling: Coupling,
    links: &[Link],
    options: &CompileOptions,
) -> Outcome<MixedModel> {
    let program = digital.as_ref().map(DigitalModel::program);
    Wiring { model: &mut model, program, coupling: &mut coupling }.add(links)?;
    let mut options = options.clone();
    for feed in &coupling.feeds {
        // Between two events, the value stays.
        if !options.input_derivatives.iter().any(|(name, _)| *name == feed.input) {
            options.input_derivatives.push((feed.input.clone(), InputDerivative::Zero));
        }
    }
    let warnings = model.warnings.iter().map(|own| source.with_line(own.clone())).collect();
    let analog = Model::from_parts(model, source).compile(&options)?;
    Ok(MixedModel {
        analog,
        digital,
        coupling: Arc::new(coupling),
        converters: Arc::default(),
        warnings: Arc::new(warnings),
    })
}

impl Project {
    /// Builds a program in Verilog-AMS with its digital and its analog part.
    ///
    /// Without a name, all modules that no other one uses are its uppermost
    /// ones. `overrides` changes parameters, with paths from the first of them.
    /// Between nets of different disciplines, it inserts converters as the
    /// `connectrules` of the program say; [`MixedModel::converters`] lists them.
    ///
    /// # Errors
    ///
    /// Fails if there is no such module, it has mistakes, two nets need a
    /// converter for which there is no rule, or a value does not fit, and if the
    /// project is not a file that ends in `.vams`.
    pub fn mixed(
        &self,
        module: Option<&str>,
        overrides: &[(&str, &str)],
        options: &MixedOptions,
    ) -> Outcome<MixedModel> {
        let Some(program) = self.program().filter(|_| self.is_mixed()) else {
            let text = "the project is not in Verilog-AMS, whose files end in `.vams`";
            return Err(Diagnostic::error("invalid-request", text).into());
        };
        let tops: Vec<&str> = module.into_iter().collect();
        let chosen = verilog::MixedOptions {
            rules: options.rules.clone(),
            detailed: options.detailed,
            ..verilog::MixedOptions::default()
        };
        let design = program.mixed(&tops, overrides, &chosen).map_err(Error::from)?;
        let mut coupling = Coupling::default();
        for own in design.inputs {
            let counts = own.input.starts_with("#count");
            let (width, signed) = (own.width, own.signed);
            let (item, element, offset) = (own.item, Some(own.element), own.offset);
            let giver = Giver::Bits { item, element, offset, width, signed, plane: own.plane };
            coupling.feeds.push(Feed { input: own.input, giver, counts });
        }
        for own in design.outputs {
            if own.event {
                let taker = Taker::Event(own.item);
                coupling.counters.push(Counter { variable: own.variable, taker, level: true });
            } else {
                coupling.samples.push(Sample { variable: own.variable, item: own.item });
            }
        }
        let digital = verilog::DigitalDesign { program: design.program, warnings: Vec::new() };
        let digital = DigitalModel::from_parts(digital, Arc::clone(program), self.directories());
        let source = Self::source_of(program, overrides)?;
        let made = assemble(
            design.model,
            Arc::new(source),
            Some(digital),
            coupling,
            &options.links,
            &options.compile,
        )?;
        Ok(MixedModel { converters: Arc::new(design.converters), ..made })
    }
}

impl Model {
    /// Connects the model with a design in digital Verilog, with pins of a
    /// program, or with both.
    ///
    /// ```
    /// use rustscape::session::{CompileOptions, Edge, End, Link, Options, Project};
    ///
    /// let text = "
    /// component lag
    ///   inputs
    ///     u = {0, 'V'};
    ///   end
    ///   variables
    ///     v = {value = {0, 'V'}, priority = priority.high};
    ///   end
    ///   equations
    ///     der(v) == (u - v)/{1, 'ms'};
    ///   end
    /// end";
    /// let model = Project::from_text("lag.scape", text).model(None, &[])?;
    /// let links = [
    ///     Link::new(End::pin("drive"), End::levels("u", 0.0, 1.0)),
    ///     Link::new(End::threshold("v", 0.5), End::pin("sense")),
    /// ];
    /// let model = model.coupled(None, &links, &CompileOptions::default())?;
    /// let mut run = model.simulate(&Options::until(0.01))?;
    /// // Times are in picoseconds. The pin rises after 1 ms.
    /// let rise = Edge { time: 1_000_000_000, pin: 0, level: true };
    /// let seen = run.exchange(&[rise], 5_000_000_000)?;
    /// // The voltage reaches one half ln 2 ms later.
    /// assert_eq!((seen.len(), seen[0].pin, seen[0].level), (1, 1, true));
    /// let expected = 1e9 * (1.0 + 2.0_f64.ln());
    /// assert!((seen[0].time as f64 - expected).abs() < 1e5);
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if a link names something that does not exist or cannot be
    /// connected in this way.
    pub fn coupled(
        &self,
        digital: Option<&DigitalModel>,
        links: &[Link],
        options: &CompileOptions,
    ) -> Outcome<MixedModel> {
        let (model, source) = self.parts();
        assemble(model.clone(), source, digital.cloned(), Coupling::default(), links, options)
    }
}

impl MixedModel {
    /// The analog part.
    #[must_use]
    pub fn analog(&self) -> &CompiledModel {
        &self.analog
    }

    /// The digital part, if there is one.
    #[must_use]
    pub fn digital(&self) -> Option<&DigitalModel> {
        self.digital.as_ref()
    }

    /// The converters that were inserted between analog and digital nets, each
    /// with its nets, its parameters and the rule that chose it.
    #[must_use]
    pub fn converters(&self) -> &[InsertedConverter] {
        &self.converters
    }

    /// The names of the pins, in the order in which the links name them.
    /// [`Edge::pin`] is a position here.
    #[must_use]
    pub fn pins(&self) -> &[String] {
        &self.coupling.pins
    }

    /// What is probably wrong but does not prevent using the model.
    #[must_use]
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    /// Prepares a run. Nothing is computed until it starts.
    ///
    /// # Errors
    ///
    /// Fails if an option makes no sense or a pattern matches nothing.
    pub fn simulate(&self, options: &Options) -> Outcome<MixedSimulation> {
        MixedSimulation::new(self, options)
    }

    fn program(&self) -> Option<&digital::Program> {
        self.digital.as_ref().map(DigitalModel::program)
    }
}
