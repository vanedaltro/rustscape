//! Names the shared library after the first number of the binary interface, so
//! that programs find it wherever it was installed, and never another one.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // The same as `RUSTSCAPE_ABI_MAJOR`; a test compares both.
    let major = 1;
    println!("cargo::rustc-env=RUSTSCAPE_SONAME_MAJOR={major}");
    let system = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let vendor = std::env::var("CARGO_CFG_TARGET_VENDOR").unwrap_or_default();
    let family = std::env::var("CARGO_CFG_TARGET_FAMILY").unwrap_or_default();
    if vendor == "apple" {
        let name = format!("@rpath/librustscape_c.{major}.dylib");
        println!("cargo::rustc-cdylib-link-arg=-Wl,-install_name,{name}");
    } else if family == "unix" && system != "emscripten" {
        println!("cargo::rustc-cdylib-link-arg=-Wl,-soname,librustscape_c.so.{major}");
    }
}
