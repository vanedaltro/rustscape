//! Recorded results of a run: finding, converting and exporting them, and
//! checking where the energy went.
//!
//! [`Recording`] says what to record and prepares a simulator; [`Results`]
//! advances it and holds the values in columns with hierarchical names and
//! units. [`summary()`] tells what a run cost. [`EnergyMeter`] keeps an energy
//! account for each component, and [`Audit`] uses it to test components.
//! [`FluidMeter`] accounts for the mass and energy in networks of fluids.
//!
//! # Example
//!
//! A flywheel that is slowed down by friction:
//!
//! ```
//! use rustscape_compile::{Options, compile};
//! use rustscape_ir::{ComponentBuilder, DomainBuilder, Expr, Library, Priority, Shape};
//! use rustscape_results::{EnergyMeter, ExportUnits, Recording, Selection, summary};
//! use rustscape_solve::{Sampling, Settings, Simulator};
//!
//! let mut library = Library::new();
//! let mut domain = DomainBuilder::new(&library, "rotational");
//! domain.across("w", "rad/s", Shape::SCALAR)?;
//! domain.through("t", "N*m", Shape::SCALAR)?;
//! let domain = domain.finish()?;
//! let rotational = library.add_domain(domain);
//!
//! let mut c = ComponentBuilder::new(&library, "Inertia");
//! let shaft = c.node("shaft", rotational)?;
//! let torque = c.branch("t", "t", shaft, None)?;
//! let speed = c.variable("w", "rad/s")?;
//! c.initial(&speed, Expr::quantity(3000.0, "rpm"), Priority::High)?;
//! c.equation(&speed, c.across(shaft, "w")?)?;
//! c.equation(torque, Expr::quantity(0.2, "kg*m^2") * speed.der())?;
//! let inertia = c.finish()?;
//! let inertia = library.add(inertia);
//!
//! let mut c = ComponentBuilder::new(&library, "Bearing");
//! let shaft = c.node("shaft", rotational)?;
//! let torque = c.branch("t", "t", shaft, None)?;
//! c.equation(torque, Expr::quantity(0.1, "N*m*s/rad") * c.across(shaft, "w")?)?;
//! let bearing = c.finish()?;
//! let bearing = library.add(bearing);
//!
//! let mut c = ComponentBuilder::new(&library, "Flywheel");
//! let (disc, bearing) = (c.child("disc", inertia)?, c.child("bearing", bearing)?);
//! c.connect(c.port(disc, "shaft")?, c.port(bearing, "shaft")?)?;
//! let flywheel = c.finish()?;
//! let flywheel = library.add(flywheel);
//!
//! let one = |mut errors: Vec<rustscape_ir::Diagnostic>| errors.remove(0);
//! let model = library.flatten(flywheel).map_err(one)?;
//! let compiled = compile(&model, &Options::default()).map_err(one)?;
//! let mut run = Simulator::new(compiled.into(), Settings::default()).map_err(one)?;
//!
//! // Record the speed every 0.1 s, and measure energy.
//! let recording =
//!     Recording::new(Selection::new(&["disc.*"])).sampling(Sampling::EveryAndEvents(0.1));
//! let mut results = recording.attach(&mut run).map_err(one)?;
//! let meter = EnergyMeter::new(run.model());
//! meter.attach(&mut run)?;
//! results.advance(&mut run, 2.0).map_err(one)?;
//!
//! // The speed falls by a factor e in two seconds.
//! let speed = results.values("disc.w", "rpm")?;
//! assert_eq!(speed.len(), 21);
//! assert!((speed[20] - 3000.0 * (-1.0_f64).exp()).abs() < 0.1);
//!
//! // What the disc gave away was lost in the bearing.
//! let energy = meter.report(&run)?;
//! let (disc, bearing) = (energy.account("disc")?, energy.account("bearing")?);
//! assert!(disc.stored < 0.0 && energy.imbalance().abs() < 1e-6);
//! assert!((disc.stored + bearing.dissipated).abs() < 1e-3);
//!
//! let mut table = Vec::new();
//! results.write_csv(&mut table, ExportUnits::Declared)?;
//! assert!(table.starts_with(b"time [s],disc.t [N*m],disc.w [rad/s]\n0.0,"));
//! assert!(summary(&run).to_string().contains("rejected"));
//! # Ok::<(), rustscape_ir::Diagnostic>(())
//! ```
//!
//! # Files
//!
//! CSV works always. Parquet and Arrow need the feature `arrow`, which is on by
//! default; a program that does not need them compiles much faster without it.
//!
//! The example `export` writes one of each. In Python, `pandas.read_parquet`
//! and `pandas.read_feather` give a table whose columns have the full names of
//! the variables. The units are in the schema:
//!
//! ```python
//! import pyarrow.parquet
//!
//! schema = pyarrow.parquet.read_schema("run.parquet")
//! units = {f.name: f.metadata[b"unit"].decode() for f in schema if f.metadata}
//! ```

mod amplitudes;
#[cfg(feature = "arrow")]
mod columnar;
mod energy;
mod export;
mod fluid;
mod names;
mod recorded;
mod store;
mod summary;

#[cfg(feature = "arrow")]
pub use columnar::{Frame, FrameColumn, FrameValues};
pub use energy::{Audit, EnergyAccount, EnergyMeter, EnergyReport, LeftOut};
pub use export::ExportUnits;
pub use fluid::{FluidAccount, FluidMeter, FluidReport};
pub use names::Selection;
pub use recorded::{Column, Mark, Recording, Results, Series, summary};
pub use summary::Summary;
