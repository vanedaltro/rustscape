//! C source for steps with a fixed cost.
//!
//! [`generate`] turns a [`StepPlan`] of `rustscape-realtime` into one header and
//! one source file in C99. They need nothing but the mathematics library of C:
//! no operating system, no allocation and no part of rustscape.
//!
//! ```
//! use std::sync::Arc;
//! use rustscape_codegen_c::{Options, generate_model};
//! use rustscape_compile::compile;
//! use rustscape_lang::model::Project;
//! use rustscape_realtime::{Initial, Settings};
//!
//! let text = "component decay
//!   variables
//!     x = {value = 1, priority = priority.high};
//!   end
//!   equations
//!     der(x)*{1, 's'} == -x;
//!   end
//! end";
//! let model = Project::new().source("decay.scape", text).model("decay", &[]).unwrap();
//! let model = Arc::new(compile(&model, &Default::default()).unwrap());
//! let settings = Settings::new(1e-3);
//! let code =
//!     generate_model(&model, &settings, &Initial::default(), &Options::default()).unwrap();
//! assert!(code.header.contains("unsigned int decay_step(decay_model *m);"));
//! ```
//!
//! # Use of the code
//!
//! A program keeps the model in a variable of the type `<name>_model`, sets it up
//! with `<name>_init`, and then calls `<name>_step` once for each step. Several such
//! variables are independent of each other. `<name>_value` reads any variable of
//! the model, and `<name>_set_input` and `<name>_set_parameter` change what may
//! change. The step returns the same flags as the engine; the header has a name for
//! each of them. Parameters can be changed only if the model was compiled with them
//! as adjustable; all others have become numbers.
//!
//! # Accuracy
//!
//! With [`Number::Double`], the code does the same operations in the same order as
//! the engine. The results agree within 1e-9 of the largest size that a value has
//! had, and exactly as long as both use the same functions such as `sin`. This
//! needs a compiler that keeps to the rules of IEEE 754: the code refuses to be
//! compiled with `-ffast-math`, and with GCC it needs `-std=c99` or
//! `-ffp-contract=off`, so that products and sums are not merged.
//!
//! [`Number::Single`] is for processors that calculate only with 32-bit numbers in
//! hardware, such as the ESP32. Nothing in the code then has the type `double`. The
//! results differ from those of the engine as follows, relative to the largest size
//! of a value plus its typical size:
//!
//! - Variables that are integrated or set by events are about 1e-6 off as long as
//!   all events happen in the same step as in the engine.
//! - An event can come one step earlier or later, if rounding decides whether its
//!   condition holds already. What follows is then as far off as such a shift makes
//!   it, and no limit holds for all models. It was up to 2e-3 for the examples of
//!   the library with a thousandth of their duration as the step. A filter behind
//!   a source with sharp pulses was up to 5 % off with other steps, and 16 % with
//!   steps that end exactly at the edges of the pulses. Shorter steps make it
//!   smaller. Such edges should not fall on the ends of steps.
//! - Values that follow from the others are usually within 1e-3. In the step of an
//!   event they can be off by up to a tenth if they depend on how fast something
//!   changes, as the voltage of a coil does. Such rates follow from the difference of
//!   nearly equal numbers over a very short time.
//! - A value that is a small difference of large ones has the error of the large
//!   ones.
//!
//! The tests compare all examples of the library that can run. Slow variables do not stand
//! still when a step adds less than their last digit, because the code keeps what
//! rounding took away. The tolerance for the flag `NOT_CONVERGED` is at least 1e-4.
//! The time is the number of the step times its length. As a `float` it cannot tell
//! steps apart after about 8 million of them (2^23), and inputs that are a function
//! of time become coarse long before. Models that need more digits, such as random
//! numbers, are refused with `not-representable`.
//!
//! # What is refused
//!
//! Tables, events, charts with modes, and impacts work. Everything that has no
//! fixed cost is refused with `no-fixed-cost`, and all such parts are listed:
//! functions of the host, delays, integrals over a window, signals with ramps, and
//! tables of scattered points.

mod code;
mod header;
mod layout;
mod limits;
mod linear;
mod number;
mod options;
mod programs;
mod simplify;
mod source;
mod steps;
mod tables;

use std::sync::Arc;

use rustscape_compile::CompiledModel;
use rustscape_ir::Diagnostic;
use rustscape_realtime::{Initial, Settings, StepPlan, prepare};

use code::Names;
use options::identifiers;
pub use options::{Number, Options};
use programs::Context;
use tables::Grid;

/// The generated files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// The name of both files without their endings, and the start of all public
    /// names in them.
    pub name: String,
    /// The contents of the header file, `<name>.h`.
    pub header: String,
    /// The contents of the source file, `<name>.c`.
    pub source: String,
    /// The C names of the values, in the order of [`StepPlan::symbols`].
    pub values: Vec<String>,
    /// The C names of the inputs, in the order of [`StepPlan::inputs`].
    pub inputs: Vec<String>,
    /// The C names of the adjustable parameters, in the order of
    /// [`StepPlan::parameters`].
    pub parameters: Vec<String>,
}

/// Generates C source for the steps of a plan.
///
/// # Errors
///
/// Lists everything that cannot be generated: a name that C does not allow,
/// tables of scattered points, and numbers that the chosen type cannot hold.
///
/// # Panics
///
/// Plans from [`prepare`] are consistent. If a plan was changed so that
/// positions in it lead nowhere, this panics.
pub fn generate(plan: &StepPlan, options: &Options) -> Result<Code, Vec<Diagnostic>> {
    let plan = &simplify::simplify(plan);
    let mut errors = Vec::new();
    let prefix = options.prefix(&plan.model).unwrap_or_else(|error| {
        errors.push(error);
        "model".to_owned()
    });
    let names = Names {
        symbols: identifiers(&format!("{prefix}_v_"), plan.symbols.iter().map(|s| &*s.name)),
        inputs: identifiers(&format!("{prefix}_u_"), plan.inputs.iter().map(|i| &*i.name)),
        parameters: identifiers(&format!("{prefix}_p_"), plan.parameters.iter().map(|p| &*p.0)),
        prefix,
    };
    let context = Context {
        plan,
        names,
        number: options.number,
        straight: linear::operations(&plan.elimination) <= options.straight_line_limit,
        root: options.root.as_deref(),
    };
    let grids: Vec<Grid> = plan.tables.iter().filter_map(Grid::new).collect();
    if grids.len() < plan.tables.len() {
        let text = format!("`{}` has a table of scattered points", plan.model);
        errors.push(Diagnostic::error("no-fixed-cost", text).help("use values on a grid"));
    }
    errors.extend(limits::unfit(&context, &grids));
    if !errors.is_empty() {
        return Err(errors);
    }
    let (header, source) = (header::write(&context), source::write(&context, &grids));
    let Names { prefix: name, symbols: values, inputs, parameters } = context.names;
    Ok(Code { name, header, source, values, inputs, parameters })
}

/// Prepares steps for a model and generates C source for them.
///
/// # Errors
///
/// Fails as [`prepare`] and [`generate`] do. The parts that cannot run at a
/// fixed cost, such as functions of the host, are all listed.
pub fn generate_model(
    model: &Arc<CompiledModel>,
    settings: &Settings,
    initial: &Initial,
    options: &Options,
) -> Result<Code, Vec<Diagnostic>> {
    let named = options.prefix(&model.model().name).err();
    match prepare(model, settings, initial) {
        Ok(plan) => generate(&plan, options),
        Err(errors) => Err(named.into_iter().chain(errors).collect()),
    }
}
