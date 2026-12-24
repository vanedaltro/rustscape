//! Lets the linker leave open what Python supplies when it loads the library.

fn main() {
    pyo3_build_config::add_extension_module_link_args();
}
