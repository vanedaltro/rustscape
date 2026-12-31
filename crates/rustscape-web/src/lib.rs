//! The engine for a browser.
//!
//! The page `site/run` hands over a text and gets back messages, results,
//! accounts and pictures. [`Engine`] does all of this and works on any
//! computer, where it is tested. The module `memory` makes it available to the page.
//!
//! # Between the page and the engine
//!
//! There is no generated code between them. A request and its answer are texts
//! in memory, columns of results are numbers in memory, and files are bytes in
//! memory, so ten small functions are enough. A generator such as `wasm-bindgen` would add a tool
//! whose version must match, and a second file to load. It pays when a page
//! calls many functions with objects, and here it calls one.
//!
//! The compiled engine asks its surroundings for nothing at all: its list of
//! imports is empty. So it can reach neither the network nor the page, which
//! `cargo xtask site` checks.
//!
//! # Five builds
//!
//! Everybody who runs a model loads the engine. Analyses that only some need, such
//! as the search for the best design, are in a second build with the feature
//! `analyses`, which a page loads when somebody first asks for one, or when a
//! model has bodies in water: only that build and the next ones have the feature `water`.
//! A third one with the feature `radio` has the analyses of radio circuits, with a
//! solver of its own for states that repeat. Only questions about these load it. The
//! fourth, with the feature `why`, explains what a run did, and a fifth, with the feature
//! `fit`, fits parameters to measurements, also only when asked. The tests that stand
//! beside models are in the fourth one too, behind the feature `tests`.
//!
//! # What a browser does not have
//!
//! There are no threads, disk, programs, compiled libraries or clock. The
//! engine then reads models only from texts, and STEP files and meshes only from
//! bytes that the page hands over. It compiles on the only thread,
//! keeps all results in memory, and leaves the time to the page.

mod cad;
#[cfg(feature = "analyses")]
mod design;
mod editor;
mod engine;
#[cfg(feature = "fit")]
mod fit;
mod memory;
#[cfg(feature = "tests")]
mod model_tests;
#[cfg(any(feature = "analyses", feature = "fit"))]
mod names;
#[cfg(feature = "radio")]
mod radio;
mod reply;
#[cfg(feature = "why")]
mod why;

pub use engine::Engine;
