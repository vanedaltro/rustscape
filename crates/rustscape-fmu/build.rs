//! Gives the library a name of its own on macOS. Otherwise it would contain the
//! path at which it was built.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple") {
        println!("cargo::rustc-cdylib-link-arg=-Wl,-install_name,@rpath/librustscape_fmu.dylib");
    }
}
