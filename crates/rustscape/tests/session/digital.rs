//! Designs in digital Verilog.

use rustscape::session::{DigitalModel, DigitalOptions, Project};
use rustscape::solver::Progress;

use crate::{Directory, close, fails};

/// The design of the shared scenario. The clock rises at 2.5 ns, 7.5 ns, ...
fn counter() -> DigitalModel {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bindings/scenario/counter.v");
    Project::open(path).unwrap().digital(None, &[("LAST", "6")]).unwrap()
}

fn design(here: &Directory, text: &str) -> DigitalModel {
    here.write("top.v", text);
    Project::open(here.0.join("top.v")).unwrap().digital(None, &[]).unwrap()
}

fn recording(patterns: &[&str]) -> DigitalOptions {
    DigitalOptions {
        record: patterns.iter().map(ToString::to_string).collect(),
        ..DigitalOptions::default()
    }
}

#[test]
fn signals_have_names_kinds_and_values() {
    let mut run = counter().simulate(&DigitalOptions::default()).unwrap();
    close(run.precision(), 1e-10, 0.0);
    let signals = run.signals();
    let find = |name: &str| signals.iter().find(|own| own.name == name).unwrap();
    let count = find("counter.count");
    assert_eq!((count.kind, count.width, count.signed), ("reg", 4, false));
    assert_eq!((count.range, count.elements), (Some((3, 0)), None));
    let store = find("counter.store");
    assert_eq!((store.width, store.elements), (8, Some((0, 3))));
    assert_eq!((find("counter.bus").kind, find("counter.share").kind), ("wire", "real"));
    assert_eq!((find("counter.full").kind, find("counter.full").width), ("event", 0));
    assert!(find("counter.level").signed);

    // An input that nothing drives is `z`.
    run.advance_to(0.0).unwrap();
    assert_eq!(run.bits("counter.enable").unwrap(), "z");
    fails(run.value("counter.enable"), "unknown-value", "`counter.enable`");
    assert_eq!(run.bits("counter.store[2]").unwrap(), "xxxxxxxx");
    close(run.value("counter.level").unwrap(), -3.0, 0.0);
    assert_eq!(run.bits("counter.level").unwrap(), "11111101");

    run.set("counter.enable", 1.0).unwrap();
    // Three edges, at 2.5, 7.5 and 12.5 ns.
    assert_eq!(run.advance_to(12.5e-9).unwrap(), Progress::Reached);
    close(run.time(), 12.5e-9, 0.0);
    close(run.next_time().unwrap(), 15e-9, 0.0);
    for (name, expected) in [
        ("counter.count", 3.0),
        ("counter.bus", 3.0),
        ("counter.level", -6.0),
        ("counter.share", 0.375),
        ("counter.store[2]", 6.0),
    ] {
        close(run.value(name).unwrap(), expected, 0.0);
    }
    fails(run.value("counter.store"), "invalid-value", "is an array");
    fails(run.value("counter.store[4]"), "unknown-name", "elements from 0 to 3");
    fails(run.value("counter.full"), "invalid-value", "is an event");
    fails(run.value("count"), "unknown-name", "no net or variable");
    fails(run.bits("counter.share"), "invalid-value", "without bits");
}

#[test]
fn values_can_be_given() {
    let mut run = counter().simulate(&recording(&["counter.**"])).unwrap();
    run.set("counter.enable", 0.0).unwrap();
    run.set_bits("counter.bus", "01xz").unwrap();
    run.advance_by(0.0).unwrap();
    assert_eq!(run.bits("counter.bus").unwrap(), "01xz");
    // Both drive the net: where they differ, it is unknown.
    run.set("counter.enable", 1.0).unwrap();
    run.advance_by(0.0).unwrap();
    assert_eq!(run.bits("counter.bus").unwrap(), "0xx0");
    run.undrive("counter.bus").unwrap();
    run.advance_by(0.0).unwrap();
    assert_eq!(run.bits("counter.bus").unwrap(), "0000");

    run.set("counter.level", -128.0).unwrap();
    close(run.value("counter.level").unwrap(), -128.0, 0.0);
    run.set("counter.level", 255.0).unwrap();
    close(run.value("counter.level").unwrap(), -1.0, 0.0);
    run.set("counter.share", 0.5).unwrap();
    close(run.value("counter.share").unwrap(), 0.5, 0.0);

    for value in [256.0, -129.0, 0.5, f64::NAN, f64::INFINITY] {
        fails(run.set("counter.level", value), "invalid-value", "8 bits");
    }
    fails(run.set("counter.share", f64::NAN), "invalid-value", "finite");
    fails(run.set("counter.full", 1.0), "invalid-value", "cannot be set");
    fails(run.set("counter.store[1]", 1.0), "invalid-value", "cannot be set");
    fails(run.set("counter.none", 1.0), "unknown-name", "`counter.none`");
    for bits in ["", "011", "01101", "012x", "\u{e9}\u{e9}\u{e9}\u{e9}"] {
        fails(run.set_bits("counter.bus", bits), "invalid-value", "4 bits");
    }
    fails(run.set_bits("counter.share", "0"), "invalid-value", "without bits");
    fails(run.undrive("counter.count"), "invalid-value", "not a net");
}

#[test]
fn a_run_pauses_ends_and_goes_back() {
    let options = DigitalOptions { stop: Some(60e-9), ..recording(&["counter.*"]) };
    let mut run = counter().simulate(&options).unwrap();
    run.set("counter.enable", 1.0).unwrap();
    run.advance_to(10e-9).unwrap();
    let snapshot = run.snapshot();
    // The seventh edge finds the count 6.
    assert_eq!(run.run().unwrap(), Progress::Paused);
    close(run.time(), 32.5e-9, 0.0);
    let messages = run.take_messages();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].text, "full at 6\n");
    close(messages[0].time, 32.5e-9, 0.0);
    assert_eq!(run.run().unwrap(), Progress::Reached);
    close(run.time(), 60e-9, 0.0);

    let trace = run.trace("counter.count").unwrap();
    // Edges at 2.5 ns + 5 ns k. The first value is there from the start.
    let times: Vec<f64> =
        std::iter::once(0.0).chain((0..12).map(|k| f64::from(25 + 50 * k) / 1e10)).collect();
    assert_eq!(trace.times, times);
    assert!((0..).zip(&trace.values).all(|(k, own)| *own == f64::from(k)));
    assert_eq!(trace.bits[12], "1100");
    assert_eq!(run.trace("counter.full").unwrap().times, [32.5e-9]);
    let share = run.trace("counter.share").unwrap();
    assert_eq!((share.values.len(), share.bits.len()), (13, 0));

    // The same again from the snapshot, whose records were not changed.
    let first = (run.trace("counter.bus").unwrap(), run.value("counter.level").unwrap());
    run.restore(&snapshot).unwrap();
    assert_eq!(run.trace("counter.count").unwrap().times.len(), 3);
    run.run().unwrap();
    run.run().unwrap();
    assert_eq!((run.trace("counter.bus").unwrap(), run.value("counter.level").unwrap()), first);
    // Another run of the same design can go on from there.
    let mut other = run.model().simulate(&DigitalOptions::default()).unwrap();
    other.restore(&snapshot).unwrap();
    close(other.time(), 10e-9, 0.0);
    assert_eq!(other.trace("counter.count").unwrap().times.len(), 3);
    // One that records something else does so from there on: the bus at 10 ns,
    // and after the edges at 12.5 and 17.5 ns.
    let mut own = run.model().simulate(&recording(&["counter.bus"])).unwrap();
    own.restore(&snapshot).unwrap();
    own.advance_to(20e-9).unwrap();
    let trace = own.trace("counter.bus").unwrap();
    assert_eq!((trace.times, trace.values), (vec![10e-9, 12.5e-9, 17.5e-9], vec![2.0, 3.0, 4.0]));
    fails(own.trace("counter.count"), "unknown-name", "was not recorded");
    let mut foreign = counter().simulate(&options).unwrap();
    fails(foreign.restore(&snapshot), "wrong-snapshot", "another design");

    // `$finish` ends it at 100 ns.
    assert_eq!(other.run().unwrap(), Progress::Paused);
    assert_eq!(other.run().unwrap(), Progress::Finished);
    close(other.time(), 100e-9, 0.0);
    assert_eq!(other.next_time(), None);
    assert_eq!(other.run().unwrap(), Progress::Finished);
    assert_eq!(other.advance_to(1.0).unwrap(), Progress::Finished);
    close(other.time(), 100e-9, 0.0);
}

#[test]
fn records_become_files() {
    let here = Directory::new("waves");
    let text = "`timescale 1us/1us
module top; reg a = 0; integer n = 0; reg m [1:0];
  initial begin $dumpvars(1, a); #3 a = 1; #2 a = 0; end
endmodule";
    let model = design(&here, text);
    let mut run = model.simulate(&DigitalOptions::default()).unwrap();
    fails(run.save(here.0.join("a.vcd")), "invalid-request", "records nothing");
    // Nothing happens after 5 us, so the run ends.
    assert_eq!(run.run().unwrap(), Progress::Reached);
    close(run.time(), 5e-6, 0.0);
    // The design has chosen what to record.
    assert_eq!(run.trace("top.a").unwrap().times, [0.0, 3e-6, 5e-6]);
    fails(run.trace("top.n"), "unknown-name", "was not recorded");
    run.save(here.0.join("a.vcd")).unwrap();
    run.save(here.0.join("a.fst")).unwrap();
    let vcd = std::fs::read_to_string(here.0.join("a.vcd")).unwrap();
    assert!(vcd.contains("$var reg 1 ! a $end") && vcd.contains("#3\n1!"), "{vcd}");
    fails(run.save(here.0.join("a.csv")), "invalid-request", ".fst");
    fails(run.save(here.0.join("none/a.vcd")), "unwritable", "cannot write");

    // The program has the last word.
    let without = DigitalOptions { without: vec!["**".into()], ..DigitalOptions::default() };
    let mut run = model.simulate(&without).unwrap();
    run.run().unwrap();
    fails(run.trace("top.a"), "unknown-name", "was not recorded");
    fails(run.save(here.0.join("b.vcd")), "invalid-request", "records nothing");
    let without = DigitalOptions { without: vec!["*.a".into()], ..DigitalOptions::default() };
    let run = model.simulate(&without).unwrap();
    assert!(run.trace("top.n").is_ok() && run.trace("top.a").is_err());
    fails(run.trace("top.m"), "unknown-name", "was not recorded");
    assert!(model.simulate(&recording(&["top.nothing"])).is_err());
}

#[test]
fn wrong_times_are_refused() {
    let mut run = counter().simulate(&DigitalOptions::default()).unwrap();
    run.advance_to(5e-9).unwrap();
    for time in [-1.0, f64::NAN, f64::INFINITY, 1e300] {
        fails(run.advance_to(time), "invalid-setting", "s is");
        fails(run.advance_by(time), "invalid-setting", "s is");
        let options = DigitalOptions { stop: Some(time), ..DigitalOptions::default() };
        fails(counter().simulate(&options), "invalid-setting", "s is");
    }
    fails(run.advance_to(1e-9), "invalid-request", "cannot go back");
    assert_eq!(run.advance_by(0.0).unwrap(), Progress::Reached);
}

#[test]
fn a_run_can_be_stopped_and_breaks_only_itself() {
    let here = Directory::new("endless");
    // The first clock never ends; the second one needs no time from 1 ms on.
    let text = "`timescale 1us/1us
module top; reg a = 0, b = 0; always #1 a = ~a;
  initial begin #1000 while (1) b = ~b; end
endmodule";
    let model = design(&here, text);
    let mut run = model.simulate(&recording(&["top.a"])).unwrap();
    run.canceller().cancel();
    assert_eq!(run.run().unwrap(), Progress::Cancelled);
    close(run.time(), 0.0, 0.0);
    let error = rustscape::session::interruptible(
        || Err(rustscape::HostError::new("enough", 7_u8)),
        || run.run().unwrap_err(),
    );
    assert_eq!((error.code(), error.original().as_deref()), ("interrupted", Some(&7_u8)));

    let snapshot = run.snapshot();
    let error = fails(run.run(), "endless-loop", "");
    assert_eq!(error.time(), Some(1e-3));
    assert_eq!(error.line(), Some(3));
    fails(run.run(), "invalid-request", "cannot go on");
    fails(run.set("top.a", 1.0), "invalid-request", "cannot go on");
    // What was recorded before is still there: a value at 0 and 999 changes.
    assert!(run.trace("top.a").unwrap().times.len() >= 1000);
    run.restore(&snapshot).unwrap();
    assert_eq!(run.advance_to(1e-6).unwrap(), Progress::Reached);
}

#[test]
fn an_event_at_the_start_is_recorded() {
    let here = Directory::new("start");
    let text = "`timescale 1us/1us
module top; event go, never; initial begin -> go; #3 -> go; end endmodule";
    let mut run = design(&here, text).simulate(&recording(&["top.*"])).unwrap();
    run.run().unwrap();
    assert_eq!(run.trace("top.go").unwrap().times, [0.0, 3e-6]);
    assert_eq!(run.trace("top.never").unwrap().times, [] as [f64; 0]);
    run.save(here.0.join("a.vcd")).unwrap();
    let vcd = std::fs::read_to_string(here.0.join("a.vcd")).unwrap();
    assert_eq!(vcd.matches("\n1").count(), 2, "{vcd}");
}

/// The time for a step must not grow with what nobody has taken yet. Before, it
/// went through all messages at each step, which took a minute here.
#[test]
fn many_messages_cost_little() {
    let here = Directory::new("messages");
    let text = "`timescale 1us/1us
module top; integer n = 0; always #1 begin n = n + 1; $display(\"%0d\", n); end endmodule";
    let model = design(&here, text);
    // The time must not grow with what waits to be taken.
    let measure = |parts: u32| {
        let mut run = model.simulate(&DigitalOptions::default()).unwrap();
        let (begin, mut messages) = (std::time::Instant::now(), Vec::new());
        for part in 1..=parts {
            run.advance_to(0.32 * f64::from(part) / f64::from(parts)).unwrap();
            messages.extend(run.take_messages());
        }
        assert_eq!((messages.len(), &*messages[319_999].text), (320_000, "320000\n"));
        begin.elapsed()
    };
    let (often, once) = (measure(320), measure(1));
    assert!(once < 8 * often, "{once:?} instead of {often:?}");
}
