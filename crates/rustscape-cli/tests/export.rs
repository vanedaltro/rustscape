//! `rustscape export`.

mod common;

use common::{Directory, Done, RC};

/// The header of a library for Linux with the mark of the runtime. The export
/// does not load it.
fn runtime() -> Vec<u8> {
    let mut library = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\x3e\0".to_vec();
    library.extend(b"rustscape-fmu-runtime-format-1;");
    library
}

const DRIVEN: &str = "component driven
  inputs
    u = {0, 'm'};
  end
  outputs
    v = {0, 'm/s'};
  end
  equations
    v == der(u);
  end
end
";

#[test]
fn a_unit_is_written() {
    let here = Directory::with(&[("rc.scape", RC)]);
    here.write("fmu.so", runtime());
    let base = ["export", "rc.scape", "--runtime", "fmu.so"];
    let shown = here.run(&base).with(0).output;
    let text = "rc.fmu\n  for: Co-Simulation and Model Exchange\n  runs on: x86_64-linux\n  \
                states: v\n";
    assert_eq!(shown, text);
    assert!(std::fs::read(here.0.join("rc.fmu")).unwrap().starts_with(b"PK"));
    let more = ["--kind", "cs", "--name", "low", "--tunable", "R", "--with-output", "i"];
    let shown = here.run(&[&base[..], &more, &["-o", "x.fmu"]].concat()).with(0).output;
    assert_eq!(shown, "x.fmu\n  for: Co-Simulation\n  runs on: x86_64-linux\n");
}

#[test]
fn inputs_can_have_rates() {
    let here = Directory::with(&[("driven.scape", DRIVEN)]);
    here.write("fmu.so", runtime());
    let base = ["export", "driven.scape", "--runtime", "fmu.so"];
    let refused = here.run(&base).with(1);
    assert!(refused.errors.contains("no-derivative"), "{}", refused.errors);
    here.run(&[&base[..], &["--input-rate", "u=supplied"]].concat()).with(0);
    here.run(&[&base[..], &["--input-rate", "u=fast"]].concat()).with(2);
    here.run(&[&base[..], &["--input-rate", "u"]].concat()).with(2);
}

#[test]
fn mistakes_have_exit_codes() {
    let here = Directory::with(&[("rc.scape", RC)]);
    here.write("fmu.so", runtime());
    here.write("text.so", "not a library");
    // Nothing is beside this copy, while a build of the whole project puts a
    // runtime beside the original.
    let program = here.0.join(format!("alone{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_rustscape"), &program).unwrap();
    let mut alone = std::process::Command::new(&program);
    let alone = alone.current_dir(&here.0).args(["export", "rc.scape"]);
    let absent = Done::from(alone.output().unwrap()).with(2);
    assert!(absent.errors.contains("is not installed"), "{}", absent.errors);
    let missing = here.run(&["export", "rc.scape", "--runtime", "absent.so"]).with(2);
    assert!(missing.errors.contains("absent.so"), "{}", missing.errors);
    let wrong = here.run(&["export", "rc.scape", "--runtime", "text.so"]).with(1);
    assert!(wrong.errors.contains("unsuitable-runtime"), "{}", wrong.errors);
    let base = ["export", "rc.scape", "--runtime", "fmu.so"];
    here.run(&[&base[..], &["--kind", "all"]].concat()).with(2);
    here.run(&[&base[..], &["--tunable", "Q"]].concat()).with(1);
    here.run(&[&base[..], &["-o", "absent/x.fmu"]].concat()).with(2);
}

const NETWORK: &str = "component network
  outputs
    current = {0, 'A'};
    lost = {0, 'W'};
  end
  components
    s = foundation.electrical.sources.ac_voltage(amp = {100, 'V'}, frequency = {60, 'Hz'});
    r = foundation.electrical.elements.resistor(R = {5, 'Ohm'});
  end
  equations
    current == r.i;
    lost == r.i*r.v;
  end
  connections
    connect(s.p, r.p);
    connect(s.n, r.n, *);
  end
end
";

#[test]
fn a_unit_can_compute_amplitudes() {
    let here = Directory::with(&[("network.scape", NETWORK)]);
    here.write("fmu.so", runtime());
    let base = ["export", "network.scape", "--runtime", "fmu.so"];
    here.run(&[&base[..], &["--phasor", "60 Hz"]].concat()).with(0);
    let refused = here.run(&[&base[..], &["--phasor", "50 Hz"]].concat()).with(1);
    assert!(refused.errors.contains("phasor-frequency"), "{}", refused.errors);
}
