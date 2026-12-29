//! Open multi-domain physical simulation engine.
//!
//! Models are written in Scape and read by [`language`], in Verilog-A and read
//! by [`verilog`], or described with builders. They are expanded into equations,
//! prepared with [`compiler`], run with [`solver`] and examined with
//! [`analysis`]. [`realtime`] runs them with steps of a fixed cost, and
//! [`codegen_c`] writes C source for these steps. With the feature `jit`, the
//! module `jit` makes both kinds of runs faster.
//! [`results`] records runs, converts and exports them, and keeps energy
//! accounts. [`digital`] runs designs in digital Verilog. What comes next is described in `ROADMAP.md`.
//!
//! Most programs need only [`session`], which has all of this with few types.
//! The example below shows the layers under it.
//!
//! # An RC circuit
//!
//! A domain says what connected nodes share: here one voltage, and currents
//! that sum to zero.
//!
//! ```
//! use rustscape::{ComponentBuilder, DomainBuilder, Expr, Library, Priority, Shape};
//!
//! let mut library = Library::new();
//! let mut domain = DomainBuilder::new(&library, "electrical");
//! domain.across("v", "V", Shape::SCALAR)?;
//! domain.through("i", "A", Shape::SCALAR)?;
//! domain.require_reference("connect a ground");
//! let domain = domain.finish()?;
//! let electrical = library.add_domain(domain);
//!
//! let mut c = ComponentBuilder::new(&library, "Resistor");
//! let resistance = c.parameter("R", 1.0, "kOhm")?;
//! let (p, n) = (c.node("p", electrical)?, c.node("n", electrical)?);
//! let i = c.branch("i", "i", p, Some(n))?;
//! c.equation(c.across(p, "v")? - c.across(n, "v")?, resistance * i)?;
//! let resistor = c.finish()?;
//! let resistor = library.add(resistor);
//!
//! let mut c = ComponentBuilder::new(&library, "Capacitor");
//! let capacitance = c.parameter("C", 1.0, "uF")?;
//! let (p, n) = (c.node("p", electrical)?, c.node("n", electrical)?);
//! let i = c.branch("i", "i", p, Some(n))?;
//! let v = c.variable("v", "V")?;
//! c.initial(&v, Expr::quantity(0.0, "V"), Priority::High)?;
//! c.equation(&v, c.across(p, "v")? - c.across(n, "v")?)?;
//! c.equation(i, capacitance * v.der())?;
//! let capacitor = c.finish()?;
//! let capacitor = library.add(capacitor);
//!
//! // A supply with one side grounded: its current returns to the reference.
//! let mut c = ComponentBuilder::new(&library, "Supply");
//! let voltage = c.parameter("V", 5.0, "V")?;
//! let (p, n) = (c.node("p", electrical)?, c.node("n", electrical)?);
//! c.branch("i", "i", p, None)?;
//! c.branch("i_ground", "i", n, None)?;
//! c.equation(c.across(p, "v")?, voltage)?;
//! c.equation(c.across(n, "v")?, Expr::quantity(0.0, "V"))?;
//! let supply = c.finish()?;
//! let supply = library.add(supply);
//!
//! let mut c = ComponentBuilder::new(&library, "RC");
//! let (s, r, k) = (c.child("s", supply)?, c.child("r", resistor)?, c.child("c", capacitor)?);
//! c.set(r, "R", Expr::quantity(2.2, "kOhm"))?;
//! c.connect(c.port(s, "p")?, c.port(r, "p")?)?;
//! c.connect(c.port(r, "n")?, c.port(k, "p")?)?;
//! c.connect(c.port(k, "n")?, c.port(s, "n")?)?;
//! let circuit = c.finish()?;
//! let circuit = library.add(circuit);
//!
//! let model = library.flatten(circuit).map_err(|mut errors| errors.remove(0))?;
//! assert_eq!(model.balance(), 0);
//! assert!(model.dump().contains("c: c.i = c.C * der(c.v)"));
//!
//! // Charge the capacitor for one time constant.
//! use rustscape::compiler::{Options, compile};
//! use rustscape::solver::{Settings, Simulator};
//!
//! let compiled = compile(&model, &Options::default()).map_err(|mut e| e.remove(0))?;
//! let mut run = Simulator::new(compiled.into(), Settings::default()).map_err(|mut e| e.remove(0))?;
//! run.advance(2.2e-3).map_err(|mut e| e.remove(0))?;
//! let voltage = run.value("c.v").unwrap();
//! assert!((voltage - 5.0 * (1.0 - (-1.0_f64).exp())).abs() < 1e-4);
//! # Ok::<(), rustscape::Diagnostic>(())
//! ```
//!
//! Units are checked as the model is built, and errors point at the lines
//! involved:
//!
//! ```
//! use rustscape::{ComponentBuilder, Expr, Library};
//!
//! let library = Library::new();
//! let mut c = ComponentBuilder::new(&library, "Wrong");
//! let v = c.variable("v", "V")?;
//! let error = c.equation(v, Expr::quantity(1.0, "A")).unwrap_err();
//! assert!(error.to_string().contains("cannot equate `V` and `A`"));
//! # Ok::<(), rustscape::Diagnostic>(())
//! ```

pub mod session;

pub use rustscape_analysis as analysis;
pub use rustscape_codegen_c as codegen_c;
pub use rustscape_compile as compiler;
pub use rustscape_diagram as diagram;
pub use rustscape_digital as digital;
pub use rustscape_docs as documentation;
pub use rustscape_fmi as fmi;
pub use rustscape_ir::*;
#[cfg(feature = "jit")]
pub use rustscape_jit as jit;
pub use rustscape_lang as language;
pub use rustscape_multibody as multibody;
pub use rustscape_osdi as osdi;
#[cfg(feature = "periodic")]
pub use rustscape_periodic as periodic;
pub use rustscape_pkg as packages;
pub use rustscape_realtime as realtime;
pub use rustscape_results as results;
#[cfg(feature = "rf")]
pub use rustscape_rf as rf;
pub use rustscape_solve as solver;
pub use rustscape_spice as spice;
pub use rustscape_step as step;
pub use rustscape_units as units;
pub use rustscape_vams as verilog;
pub use rustscape_waves as waves;

/// Tests the examples of the guide.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/multibody.md")]
struct Mechanisms;

/// Tests the example that crates.io shows.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

/// Tests the example of the page about looking at a run.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/live-view.md")]
struct LiveView;

/// Tests the example of the page about bodies in water.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/water.md")]
struct Water;

/// Tests the example of the page about radio circuits.
#[cfg(all(doctest, feature = "rf"))]
#[doc = include_str!("../../../docs/radio.md")]
struct Radio;
