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
//! memory, so nine small functions are enough. A generator such as `wasm-bindgen` would add a tool
//! whose version must match, and a second file to load. It pays when a page
//! calls many functions with objects, and here it calls one.
//!
//! The compiled engine asks its surroundings for nothing at all: its list of
//! imports is empty. So it can reach neither the network nor the page, which
//! `cargo xtask site` checks.
//!
//! # What a browser does not have
//!
//! There are no threads, disk, programs, compiled libraries or clock. The
//! engine then reads models only from texts, and STEP files and meshes only from
//! bytes that the page hands over. It compiles on the only thread,
//! keeps all results in memory, and leaves the time to the page.

mod cad;
mod editor;
mod engine;
mod memory;
mod reply;

pub use engine::Engine;
