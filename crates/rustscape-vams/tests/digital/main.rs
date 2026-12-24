//! Programs in digital Verilog, from their text to what they write.
//!
//! The expected values follow from the rules of IEEE Std 1364 and were worked
//! out by hand, or come from arithmetic in Rust.

mod common;
mod declarations;
mod designs;
mod expressions;
mod gates;
mod procedures;
mod refused;
mod robust;
mod waves;
