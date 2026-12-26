//! Sets the memory of the engine in a browser.

/// Bytes for local variables. Models can be nested deeply, and there is no
/// second thread with a larger stack.
const STACK: u32 = 16 << 20;

/// The most that the engine can ever use. `cargo xtask site`
/// writes it into the page.
const MOST: u32 = 512 << 20;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_FAMILY").as_deref() == Ok("wasm") {
        println!("cargo::rustc-link-arg-cdylib=-zstack-size={STACK}");
        println!("cargo::rustc-link-arg-cdylib=--max-memory={MOST}");
    }
}
