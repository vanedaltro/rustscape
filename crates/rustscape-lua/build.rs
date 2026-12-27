//! Lets macOS find the functions of Lua in the program that loads the module, and
//! keeps the directory of the build out of the module.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let is_set = |name: &str| std::env::var_os(name).is_some();
    let has_runtime = is_set("CARGO_FEATURE_LUA54") || is_set("CARGO_FEATURE_LUAJIT");
    let system = std::env::var("CARGO_CFG_TARGET_VENDOR").unwrap_or_default();
    if has_runtime && system == "apple" {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-undefined,dynamic_lookup");
        println!("cargo:rustc-cdylib-link-arg=-Wl,-install_name,@rpath/rustscape.so");
    }
}
