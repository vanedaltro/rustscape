//! `rustscape run`.

mod common;

use std::io::Read;
use std::process::Stdio;

use common::{Directory, RC};

const R: &str = "component r
  parameters
    R = {1, 'kOhm'};
    gain = {[1, 2], 'V'};
  end
  variables
    seen = {0, 'Ohm'};
    out = {[0, 0], 'V'};
  end
  equations
    seen == R;
    out == gain*(1 + time/{1, 's'});
  end
end
";

/// Stops at 0.5 s.
const LIMITED: &str = "component limited
  variables
    x = {value = {0, 'm'}, priority = priority.high};
  end
  equations
    der(x) == {1, 'm/s'};
    assert(x < {0.7, 'm'}, 'nearly full', Warn = true);
    assert(x < {1, 'm'}, 'the tank is full');
  end
end
";

fn close(found: f64, expected: f64) {
    assert!((found - expected).abs() < 1e-5 * expected.abs(), "{found}, not {expected}");
}

#[test]
fn an_override_with_a_unit_is_converted() {
    let here = Directory::with(&[("r.scape", R)]);
    let base = ["run", "r.scape", "--stop", "1 ms", "--record", "seen"];
    let run = |more: &[&str]| here.run(&[&base[..], more].concat()).with(0).last("seen [Ohm]");
    close(run(&[]), 1000.0);
    close(run(&["--set", "R=4.7 kOhm"]), 4700.0);
    close(run(&["--set=R = 4.7 kOhm"]), 4700.0);
    close(run(&["--set", "R={47e2, 'Ohm'}"]), 4700.0);
}

#[test]
fn members_of_parts_and_starts_can_be_set() {
    let top = "component top
  components
    a = rc(R = {2, 'kOhm'});
    b = rc;
  end
end
";
    let here = Directory::with(&[("rc.scape", RC), ("top.scape", top)]);
    let base = ["run", ".", "top", "--stop", "1 ms"];
    let run =
        |more: &[&str], title: &str| here.run(&[&base[..], more].concat()).with(0).last(title);
    close(run(&[], "a.v [V]"), (-0.5_f64).exp());
    close(run(&["--set", "a.R=4 kOhm"], "a.v [V]"), (-0.25_f64).exp());
    close(run(&["--set", "a.R=4 kOhm"], "b.v [V]"), (-1.0_f64).exp());
    close(
        run(&["--set", "b.v=200 mV", "--set", "b.v.priority=high"], "b.v [V]"),
        0.2 / 1_f64.exp(),
    );
}

#[test]
fn a_wrong_override_is_a_mistake_in_the_model() {
    let here = Directory::with(&[("rc.scape", RC)]);
    for (value, part) in [
        ("R=5 V", "error[unit-mismatch]"),
        ("Q=5", "error[unknown-name]"),
        ("R=5 +", "| 5 +"),
        ("R=5 mA", "    | 5 mA\n    | ^\n"),
    ] {
        let done = here.run(&["run", "rc.scape", "--set", value]).with(1);
        assert!(done.output.is_empty() && done.errors.contains(part), "{done:?}");
    }
}

#[test]
fn a_component_is_needed_only_if_there_are_several() {
    let here =
        Directory::with(&[("one/rc.scape", RC), ("two/rc.scape", RC), ("two/sub/r.scape", R)]);
    here.run(&["run", "one", "--stop", "1 ms"]).with(0);
    let done = here.run(&["run", "two"]).with(2);
    assert!(done.errors.contains("\n  rc\n  sub.r\n"), "{done:?}");
    here.run(&["run", "two", "sub.r", "--stop", "1 ms"]).with(0);
    here.run(&["run", "two/sub/r.scape", "--stop", "1 ms"]).with(0);
    let done = here.run(&["run", "one", "rd"]).with(1);
    assert!(done.errors.contains("no component `rd`"), "{done:?}");
    here.write("three/ohm.scape", "domain ohm\nend\n");
    assert!(here.run(&["run", "three"]).with(2).errors.contains("no component"));
    assert!(here.run(&["run", "three/ohm.scape"]).with(1).errors.contains("a domain"));
}

#[test]
fn variables_are_chosen_by_pattern() {
    let here = Directory::with(&[("r.scape", R)]);
    let titles = |more: &[&str]| {
        let done = here.run(&[&["run", "r.scape", "--stop", "1 ms"][..], more].concat()).with(0);
        done.output.lines().next().unwrap().to_owned()
    };
    assert_eq!(titles(&[]), "time [s],seen [Ohm],out(1) [V],out(2) [V]");
    assert_eq!(titles(&["--record", "out"]), "time [s],out(1) [V],out(2) [V]");
    assert_eq!(titles(&["--record", "out(2)", "--record", "s*"]), "time [s],seen [Ohm],out(2) [V]");
    assert_eq!(titles(&["--without", "out"]), "time [s],seen [Ohm]");
    let done = here.run(&["run", "r.scape", "--record", "sene"]).with(1);
    assert!(done.errors.contains("error[unknown-name]: no variable matches `sene`"), "{done:?}");
    let done = here.run(&["run", "r.scape", "--record", "out", "--without", "out"]).with(1);
    assert!(done.errors.contains("error[nothing-to-record]"), "{done:?}");
}

#[test]
fn methods_and_tolerances_have_an_effect() {
    let here = Directory::with(&[("rc.scape", RC)]);
    let base = ["run", "rc.scape", "--stop", "1 ms", "--record", "v"];
    let mut rows = Vec::new();
    for more in [
        &[][..],
        &["--rtol", "1e-9", "--atol", "1e-12"],
        &["--max-step", "1 us"],
        &["--method", "bdf2"],
        &["--method", "trapezoidal"],
        &["--method", "backward-euler"],
        &["--method", "bdf2", "--fixed-step", "10 us"],
    ] {
        let done = here.run(&[&base[..], more].concat()).with(0);
        let error = (done.last("v [V]") - (-1.0_f64).exp()).abs();
        assert!(error < 2e-3, "{more:?}: {error}");
        rows.push(done.output.lines().count());
    }
    assert!(rows[1] > rows[0] && rows[2] > 1000 && rows[3] > rows[0], "{rows:?}");
    // The title, the start and a hundred steps.
    assert_eq!(rows[6], 102);
}

#[test]
fn rows_come_at_an_interval() {
    let here = Directory::with(&[("rc.scape", RC)]);
    let base = ["run", "rc.scape", "--stop", "1 ms", "--interval", "250 us", "--record", "v"];
    let done = here.run(&base).with(0);
    let times: Vec<&str> =
        done.output.lines().skip(1).map(|line| line.split(',').next().unwrap()).collect();
    assert_eq!(times, ["0.0", "0.00025", "0.0005", "0.00075", "0.001"]);
    // Three times 0.1 is a little more than 0.3, but the row is wanted.
    let base = ["run", "rc.scape", "--stop", "0.3", "--interval", "0.1", "--record", "v"];
    let done = here.run(&base).with(0);
    let times: Vec<&str> =
        done.output.lines().skip(1).map(|line| line.split(',').next().unwrap()).collect();
    assert_eq!(times, ["0.0", "0.1", "0.2", "0.3"]);
}

#[test]
fn the_ending_chooses_the_format() {
    let here = Directory::with(&[("rc.scape", RC)]);
    let base = ["run", "rc.scape", "--stop", "1 ms", "-o"];
    for name in ["run.csv", "run.parquet", "run.arrow", "RUN2.CSV"] {
        let done = here.run(&[&base[..], &[name]].concat()).with(0);
        assert!(done.output.is_empty() && done.errors.is_empty(), "{done:?}");
        let bytes = std::fs::read(here.0.join(name)).unwrap();
        let start: &[u8] = match name {
            "run.parquet" => b"PAR1",
            "run.arrow" => b"ARROW1",
            _ => b"time [s],v [V],i [mA]\n",
        };
        assert!(bytes.starts_with(start), "{name}");
    }
    let printed = here.run(&["run", "rc.scape", "--stop", "1 ms", "-o", "-"]).with(0);
    assert_eq!(printed.output, here.read("run.csv"));
    let si = here.run(&["run", "rc.scape", "--stop", "1 ms", "--si"]).with(0);
    close(si.last("i [A]"), printed.last("i [mA]") / 1000.0);
}

#[test]
fn a_failed_run_keeps_what_it_recorded() {
    let here = Directory::with(&[("limited.scape", LIMITED)]);
    let done = here.run(&["run", "limited.scape", "--stop", "2 s"]).with(1);
    assert!(done.last("x [m]") > 0.99, "{done:?}");
    assert!(done.errors.contains("warning[assertion]") && done.errors.contains("nearly full"));
    assert!(done.errors.contains("error[assertion]") && done.errors.contains("tank is full"));
    assert!(done.errors.contains("    |     assert(x < {1, 'm'}"), "{done:?}");
    here.run(&["run", "limited.scape", "--stop", "2 s", "-o", "run.csv"]).with(1);
    assert_eq!(here.read("run.csv"), done.output);
    // Warnings alone are no failure.
    let done = here.run(&["run", "limited.scape", "--stop", "0.8 s"]).with(0);
    assert!(done.errors.contains("warning[assertion]") && !done.output.contains("warning"));
}

#[test]
fn a_model_without_a_start_writes_only_titles() {
    let text = "component none
  variables
    x = 1;
  end
  equations
    x^2 == -1 - time/{1, 's'};
  end
end
";
    let here = Directory::with(&[("none.scape", text)]);
    let done = here.run(&["run", "none.scape", "--energy", "--summary"]).with(1);
    assert_eq!(done.output, "time [s],x [1]\n");
    assert!(done.errors.contains("error[no-start]"), "{done:?}");
    here.run(&["run", "none.scape", "-o", "none.parquet"]).with(1);
}

#[test]
fn tables_about_the_run_do_not_mix_with_results() {
    let here = Directory::with(&[("rc.scape", RC)]);
    let base = ["run", "rc.scape", "--stop", "1 ms", "--energy", "--summary"];
    // It has no ports, so a table would have only zeros.
    let none = "No energy was accounted for";
    let done = here.run(&base).with(0);
    assert!(done.output.starts_with("time [s]") && !done.output.contains("steps"), "{done:?}");
    assert!(done.errors.contains("steps: ") && done.errors.contains(none), "{done:?}");
    let done = here.run(&[&base[..], &["-o", "run.csv"]].concat()).with(0);
    assert!(done.output.contains("steps: ") && done.output.contains(none), "{done:?}");
    assert!(done.errors.is_empty(), "{done:?}");
}

#[test]
fn a_wrong_model_does_not_touch_the_output() {
    let here = Directory::with(&[("rc.scape", RC), ("run.csv", "old")]);
    here.run(&["run", "rc.scape", "--set", "R=1 V", "-o", "run.csv"]).with(1);
    here.run(&["run", "rc.scape", "--record", "w", "-o", "run.csv"]).with(1);
    assert_eq!(here.read("run.csv"), "old");
}

/// The reader of the results may stop early, as `head` does.
#[test]
fn a_closed_pipe_is_no_failure() {
    let here = Directory::with(&[("rc.scape", RC)]);
    let arguments = ["run", "rc.scape", "--stop", "1 s", "--max-step", "10 us"];
    let mut child = here
        .command()
        .args(arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut start = [0; 8];
    child.stdout.take().unwrap().read_exact(&mut start).unwrap();
    assert_eq!(&start, b"time [s]");
    let done = common::Done::from(child.wait_with_output().unwrap()).with(0);
    assert!(done.errors.is_empty(), "{done:?}");

    // Nobody listens at all, not even to messages.
    for arguments in [&["--help"][..], &["check"], &["check", "--format", "json"], &["run"]] {
        let mut child = here
            .command()
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop((child.stdout.take(), child.stderr.take()));
        let code = child.wait().unwrap().code();
        assert_eq!(code, Some(if arguments == ["run"] { 2 } else { 0 }), "{arguments:?}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_is_reported() {
    let here = Directory::with(&[("rc.scape", RC)]);
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let done = here.command().args(["run", "rc.scape"]).stdout(full).output().unwrap();
    let done = common::Done::from(done).with(2);
    assert!(done.errors.contains("cannot be written"), "{done:?}");
}

const NETWORK: &str = "component network
  components
    s = foundation.electrical.sources.ac_voltage(amp = {100, 'V'}, frequency = {60, 'Hz'});
    r = foundation.electrical.elements.resistor(R = {5, 'Ohm'});
  end
  connections
    connect(s.p, r.p);
    connect(s.n, r.n, *);
  end
end
";

#[test]
fn amplitudes_are_computed_around_a_frequency() {
    let here = Directory::with(&[("network.scape", NETWORK), ("rc.scape", RC)]);
    let run = |more: &[&str]| here.run(&[&["run", "network.scape", "--stop", "1"], more].concat());
    let shown = run(&["--phasor", "60 Hz", "--record", "r.i"]).with(0);
    close(shown.last("r.i.re [A]"), 20.0);
    assert!(shown.last("r.i.im [A]").abs() < 1e-9);
    run(&["--phasor", "60"]).with(0);
    let wrong = run(&["--phasor", "50 Hz"]).with(1);
    assert!(wrong.errors.contains("`s` has 60 Hz"), "{}", wrong.errors);
    let wrong = run(&["--phasor", "60 Hz", "--rotating", "r.i"]).with(1);
    assert!(wrong.errors.contains("phasor-angle"), "{}", wrong.errors);
    for more in [&["--phasor", "60 V"][..], &["--phasor", "0"], &["--rotating", "r.i"]] {
        run(more).with(2);
    }
}

/// Two networks with something between them.
fn net(line: &str) -> Directory {
    Directory::with(&[("net.scape", &net_text(line))])
}

fn net_text(line: &str) -> String {
    format!(
        "component net
  components
    source = foundation.electrical.sources.ac_voltage(amp = {{100, 'V'}}, frequency = {{50, 'Hz'}});
    r = foundation.electrical.elements.resistor(R = {{1, 'Ohm'}});
    line = {line};
    c = foundation.electrical.elements.capacitor(c = {{20, 'uF'}}, r = {{0.1, 'Ohm'}});
    load = foundation.electrical.elements.resistor(R = {{20, 'Ohm'}});
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(source.p, r.p);
    connect(r.n, line.p);
    connect(line.n, c.p, load.p);
    connect(source.n, c.n, load.n, ground.V);
  end
end
"
    )
}

const COUPLER: &str = "foundation.electrical.couplers.split_inductor(l = {10, 'mH'}, \
                       delay_time = {20, 'us'})";

#[test]
fn a_model_runs_in_pieces_with_any_number_of_threads() {
    let here = net(COUPLER);
    let run = |threads: &str| {
        let words = ["run", "net.scape", "--stop", "0.02", "--interval", "1e-4", "--split"];
        here.run(&[&words[..], &["--threads", threads]].concat()).with(0)
    };
    let one = run("1");
    assert_eq!(one.output.lines().count(), 202);
    assert!(one.errors.contains("2 pieces"), "{}", one.errors);
    assert!(one.errors.contains("  line: "), "{}", one.errors);
    for threads in ["2", "4", "16", "0"] {
        assert_eq!(run(threads).output, one.output, "{threads}");
    }
    let whole = here.run(&["run", "net.scape", "--stop", "0.02", "--interval", "1e-4"]).with(0);
    let sixteen = ["run", "net.scape", "--stop", "0.02", "--interval", "1e-4", "--threads", "16"];
    assert_eq!(here.run(&sixteen).with(0).output, whole.output);
}

#[test]
fn pieces_need_a_coupler_and_an_interval() {
    let here = net(COUPLER);
    let missing = here.run(&["run", "net.scape", "--split"]).with(2);
    assert!(missing.errors.contains("`--interval`"), "{}", missing.errors);
    let whole = net("foundation.electrical.elements.inductor");
    let none = whole.run(&["run", "net.scape", "--split", "--interval", "1e-4"]).with(1);
    assert!(none.errors.contains("error[cannot-split]"), "{}", none.errors);
}

#[test]
fn pieces_are_refused_where_they_would_be_ignored() {
    let coil = "coil\nv1 1 0 dc 1\nr1 1 0 1k\n.tran 1u 10u\n.end\n";
    let counter = "module counter; initial $finish; endmodule\n";
    let text = net_text(COUPLER);
    let here = Directory::with(&[("net.scape", &text), ("coil.cir", coil), ("counter.v", counter)]);
    for name in ["--split", "--places"] {
        for words in [
            &["run", "coil.cir", name][..],
            &["run", "counter.v", name],
            &["run", "net.scape", "--digital", "counter.v", name],
        ] {
            let done = here.run(words).with(2);
            assert!(done.errors.contains(&format!("`{name}`")), "{words:?}: {}", done.errors);
        }
    }
    let both = ["run", "net.scape", "--interval", "1e-4", "--split"];
    for name in ["--summary", "--places"] {
        let done = here.run(&[&both[..], &[name]].concat()).with(2);
        assert!(done.errors.contains(&format!("`{name}`")), "{}", done.errors);
    }
    for name in ["--split", "--places"] {
        for (option, value) in [("--pace", "1"), ("--changes", "changes.csv")] {
            let words = ["run", "net.scape", "--interval", "1e-4", name, option, value];
            let done = here.run(&words).with(2);
            assert!(done.errors.contains(&format!("`{option}`")), "{}", done.errors);
        }
    }
}

#[test]
fn places_to_split_are_only_proposed() {
    let here = net("foundation.electrical.elements.inductor");
    let found = here.run(&["run", "net.scape", "--stop", "0.02", "--places"]).with(0);
    assert!(found.output.contains("gains nothing"), "{}", found.output);
    assert!(found.output.contains("  line: "), "{}", found.output);
    assert!(found.output.contains("couplers.split_inductor"), "{}", found.output);
}
