/// Compiles the models of the tests as a library that leaves a file when it is
/// loaded.
fn compile_models(version: u32, output: &std::path::Path, trace: &std::path::Path) {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rustscape-osdi/tests/library/models.c");
    let compiler = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    let done = std::process::Command::new(compiler)
        .args(["-std=c11", "-O1", "-shared", "-fPIC", "-w"])
        .arg(format!("-DMINOR={version}"))
        .arg(format!("-DMARK=\"{}\"", trace.display()))
        .arg("-o")
        .arg(output)
        .arg(source)
        .arg("-lm")
        .output()
        .unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
}
