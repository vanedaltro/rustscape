//! Periodic steady states of compiled models by harmonic balance.
//!
//! An amplifier with a signal, a mixer with two, and an oscillator end in a state that
//! repeats. A run over time reaches it after many periods. Harmonic balance looks for it
//! directly: each variable is a sum of a mean and some harmonics, and the equations must
//! hold for each harmonic. This crate brings the equations of a compiled model into the
//! form `f(x) + dq(x)/dt = 0`, gives them to the solver of
//! [Ohmic](https://github.com/CyberdyneCorp/ohmic), and returns the result with the names
//! and units of the model.
//!
//! ```
//! use rustscape_analysis::Experiment;
//! use rustscape_compile::{Options, compile};
//! use rustscape_ir::{ComponentBuilder, Expr, Library};
//! use rustscape_periodic::{Drive, Request, periodic_state};
//!
//! // A current through a resistance that grows with it: v = 1 Ohm i + 0.1 Ohm/A^2 i^3.
//! let q = Expr::quantity;
//! let mut library = Library::new();
//! let mut c = ComponentBuilder::new(&library, "Bent");
//! let i = c.input("i", "A", q(0.0, "A"))?;
//! let v = c.variable("v", "V")?;
//! c.equation(&v, q(1.0, "Ohm") * &i + q(0.1, "Ohm/A^2") * &i * &i * &i)?;
//! let bent = library.add(c.finish()?);
//! let model = library.flatten(bent).map_err(|mut errors| errors.remove(0))?;
//! let model = compile(&model, &Options::default()).map_err(|mut errors| errors.remove(0))?;
//!
//! let wave =
//!     Drive { input: "i".into(), mean: 0.0, amplitude: 2.0, frequency: 1e3, phase: 0.0 };
//! let request = Request::one_tone(1e3).with_drive(wave);
//! let state = periodic_state(&Experiment::new(model.into()), &request)
//!     .map_err(|mut errors| errors.remove(0))?;
//!
//! // cos^3 = 3/4 cos + 1/4 cos of three times the angle.
//! let harmonic = |k| state.amplitude("v", [k, 0]).unwrap();
//! assert!((harmonic(1).re - (2.0 + 0.1 * 8.0 * 0.75)).abs() < 1e-9);
//! assert!((harmonic(3).re - 0.1 * 8.0 * 0.25).abs() < 1e-9);
//! # Ok::<(), rustscape_ir::Diagnostic>(())
//! ```
//!
//! # What it refuses
//!
//! Events that change equations or states, delays and other operators on the past,
//! digital parts, random numbers, and sources that do not repeat with the given tones
//! cannot be written as sums of a few harmonics. The search then ends with the code
//! `no-periodic-form` and the name of the part, and never with a number.
//!
//! # What it cannot know
//!
//! A state that is found satisfies the equations. There can be others, as in a circuit
//! with hysteresis, and nothing says whether a real system would stay in this one.

mod device;
mod form;
mod matching;
mod opinion;
mod prepare;
mod pulses;
mod request;
mod solve;
mod state;
mod time;

pub use opinion::{Opinion, second_opinion, second_response};
pub use request::{Drive, Request, Tone};
pub use solve::periodic_state;
pub use state::{Accuracy, Followed, Line, PeriodicState, PowerLine, Product, Share};
