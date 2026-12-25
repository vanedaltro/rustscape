//! Compares models from a real compiler with the same models in Verilog-A.
//!
//! The tests need `OPENVAF`, the path of a compiler, and `COMPACT_MODELS`, a
//! directory with models. They do not run without being asked for. A compiler
//! that writes version 0.3 of the interface is enough: `wrap.c` gives its code
//! the form of the later versions.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::agree::Bench;
use common::{compiled, source};
use rustscape_osdi::Devices;

fn wanted(name: &str) -> PathBuf {
    std::env::var_os(name).unwrap_or_else(|| panic!("`{name}` is not set")).into()
}

/// The output of the compiler for a model.
fn translated(name: &str, file: &Path) -> PathBuf {
    let output =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}.inner", std::process::id()));
    let mut run = Command::new(wanted("OPENVAF"));
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        run.args(["--target", "aarch64-apple-darwin"]);
    }
    let done = run.args(["-O", "1", "-o"]).arg(&output).arg(file).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    output
}

/// The largest errors that are allowed: in the sweep, for small signals, of the
/// noise and in time.
fn agrees(name: &str, file: &Path, flicker: &str, bench: &Bench, most: [f64; 4]) {
    let inner = translated(name, file);
    let old = Devices::load(&inner).unwrap_err().to_string();
    assert!(old.contains("0.3") && old.contains("0.4 and 0.5"), "{old}");
    let native = bench.native(file);
    for minor in [4, 5] {
        let arguments = [
            format!("-DMINOR={minor}"),
            format!("-DINNER=\"{}\"", inner.display()),
            format!("-DFALLING=\"{flicker}\""),
        ];
        let path = compiled(&format!("{name}-{minor}"), "wrap.c", &arguments);
        let library = Devices::load(&path).unwrap();
        let devices =
            Devices::with_simulator_values(vec![library], vec![("gmin".to_owned(), 1e-12)]);
        let errors = bench.compare(&devices, &native);
        println!("{name} in version 0.{minor}: {errors:?}");
        let found = [errors.sweep, errors.response, errors.noise, errors.time];
        assert!(found.iter().zip(most).all(|(found, most)| *found < most), "{errors:?}");
    }
}

#[test]
#[ignore = "needs OPENVAF"]
fn a_diode_agrees() {
    let parameters = "is = 2e-14, n = 1.05, rs = 5, cj0 = 2e-12, vj = 0.8, m = 0.4, tt = 5e-9";
    let bench = Bench {
        devices: [format!("junction({parameters})"), format!("junction({parameters})")],
        sources: vec![("a", -4.0, 0.9, 40), ("c", 0.0, 0.4, 2)],
        // 4 V are known to 9e-16 V, which is 2e-16 A in 5 Ohm.
        least: 1e-9,
        ground: None,
        grounded: &[],
        input: "a",
        output: "c",
        supply: 0.0,
        levels: [1.5, -2.0],
        resistance: [1e3, 1e3],
        load: 1e-12,
        span: 400e-9,
        frequencies: [1e3, 1e10],
    };
    // The compiler has other values of the constants of physics behind `$vt`,
    // which differ by 1e-7 and change the current by 2e-6. Here, the text of
    // the model gives the same ones to both.
    let text = source("../../../rustscape-vams/tests/ngspice/diode.va");
    let text = std::fs::read_to_string(text).unwrap();
    let text = text.replace("$vt;", "1.380649e-23 * $temperature / 1.602176634e-19;");
    assert!(!text.contains("$vt"));
    let file =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("junction-{}.va", std::process::id()));
    std::fs::write(&file, text).unwrap();
    agrees("junction", &file, "", &bench, [1e-6; 4]);
}

/// A transistor between sources without resistance and in an amplifier.
fn transistor(device: &str) -> Bench {
    Bench {
        devices: [device.to_owned(), device.to_owned()],
        sources: vec![("d", 0.0, 1.2, 8), ("g", 0.0, 1.2, 4), ("b", -0.2, 0.0, 0)],
        least: 1e-12,
        ground: Some("s"),
        grounded: &["s", "b"],
        input: "g",
        output: "d",
        supply: 1.2,
        levels: [0.5, 1.2],
        resistance: [1e3, 2e3],
        load: 1e-14,
        span: 2e-9,
        frequencies: [1e6, 1e11],
    }
}

#[test]
#[ignore = "needs OPENVAF and COMPACT_MODELS"]
fn psp_agrees() {
    let file = wanted("COMPACT_MODELS").join("psp/vacode/psp104.va");
    let bench = transistor("PSP104VA(L = 1e-7, W = 2e-6)");
    agrees("psp", &file, "flicker", &bench, [1e-6; 4]);
}
