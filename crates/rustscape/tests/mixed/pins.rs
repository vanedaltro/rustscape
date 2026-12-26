//! A program in Rust that hands over edges and gets crossings back.

use rustscape::digital::{Bits, Value};
use rustscape::session::{
    CompileOptions, Edge, End, Link, MixedModel, MixedOptions, Options, Project,
};

use crate::common::{Directory, build_with, close};

/// A pin that charges a capacitor through a resistor: 1 ms.
const LAG: &str = "
component lag
  inputs
    u = {0, 'V'};
  end
  variables
    v = {value = {0, 'V'}, priority = priority.high};
  end
  equations
    der(v) == (u - v)/{1, 'ms'};
  end
end";

fn lag() -> MixedModel {
    let model = Project::from_text("lag.scape", LAG).model(None, &[]).unwrap();
    let links = [
        Link::new(End::pin("out"), End::levels("u", 0.0, 3.3)),
        Link::new(End::hysteresis("v", 2.0, 1.0), End::pin("in")),
    ];
    model.coupled(None, &links, &CompileOptions::default()).unwrap()
}

fn edge(time: u64, pin: usize, level: bool) -> Edge {
    Edge { time, pin, level }
}

fn seconds(edge: Edge) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "small numbers")]
    let time = edge.time as f64;
    time * 1e-12
}

#[test]
fn edges_go_in_and_crossings_come_out_at_their_times() {
    let model = lag();
    assert_eq!(model.pins(), ["out", "in"]);
    let mut options = Options::until(1.0);
    (options.rtol, options.atol) = (1e-10, 1e-10);
    let mut run = model.simulate(&options).unwrap();
    // Up after 0.123456789 ms, and down 4 ms later.
    let (rise, fall) = (123_456_789, 4_123_456_789);
    let first = run.exchange(&[edge(rise, 0, true)], 2_000_000_000).unwrap();
    let second = run.exchange(&[edge(fall, 0, false)], 9_000_000_000).unwrap();
    let [up] = first[..] else { panic!("{first:?}") };
    let [down] = second[..] else { panic!("{second:?}") };
    assert_eq!((up.pin, up.level, down.pin, down.level), (1, true, 1, false));
    let begin = 123_456_789e-12;
    close(seconds(up), begin + 1e-3 * (3.3_f64 / 1.3).ln(), 5e-12);
    let peak = 3.3 * (1.0 - (-4.0_f64).exp());
    close(seconds(down), begin + 4e-3 + 1e-3 * peak.ln(), 5e-12);
    assert_eq!(run.level(1), Some(false));
}

#[test]
fn many_short_advances_give_the_same_as_a_long_one() {
    let model = lag();
    let edges: Vec<Edge> = (0..20).map(|k| edge(k * 250_000_001, 0, k % 2 == 0)).collect();
    let end = 6_000_000_000;
    let mut options = Options::until(1.0);
    (options.rtol, options.atol) = (1e-10, 1e-10);
    let mut whole = model.simulate(&options).unwrap();
    let expected = whole.exchange(&edges, end).unwrap();
    let mut parts = model.simulate(&options).unwrap();
    let mut found = Vec::new();
    for k in 0..60 {
        let (from, to) = (k * end / 60, (k + 1) * end / 60);
        let own: Vec<Edge> =
            edges.iter().copied().filter(|own| own.time >= from && own.time < to).collect();
        found.extend(parts.exchange(&own, to).unwrap());
    }
    assert_eq!(found.len(), expected.len());
    for (one, other) in found.iter().zip(&expected) {
        assert_eq!((one.pin, one.level), (other.pin, other.level));
        close(seconds(*one), seconds(*other), 2e-12);
    }
}

#[test]
fn wrong_edges_and_links_are_errors() {
    let mut run = lag().simulate(&Options::until(1.0)).unwrap();
    run.exchange(&[], 1_000_000).unwrap();
    for wrong in [edge(1_500_000, 7, true), edge(999_999, 0, true), edge(3_000_000, 0, true)] {
        let error = run.exchange(&[wrong], 2_000_000).unwrap_err();
        assert_eq!(error.code(), "invalid-request", "{wrong:?}");
    }
    // Nothing of this has changed the run.
    assert_eq!(run.exchange(&[], 2_000_000).unwrap(), []);
    let model = Project::from_text("lag.scape", LAG).model(None, &[]).unwrap();
    let code = |link: Link| {
        let made = model.coupled(None, &[link], &CompileOptions::default());
        made.err().map(|error| error.code().to_owned())
    };
    let pin = || End::pin("p");
    assert_eq!(code(Link::new(pin(), End::levels("w", 0.0, 1.0))).unwrap(), "unknown-name");
    assert_eq!(code(Link::new(pin(), End::levels("v", 0.0, 1.0))).unwrap(), "unknown-name");
    assert_eq!(code(Link::new(End::threshold("w", 0.0), pin())).unwrap(), "unknown-name");
    for wrong in [
        Link::new(pin(), End::number("u")),
        Link::new(End::threshold("v", 1.0), End::levels("u", 0.0, 1.0)),
        Link::new(End::net("top.x"), pin()),
        Link::new(End::hysteresis("v", 1.0, 2.0), pin()),
        Link::new(End::threshold("v", f64::NAN), pin()),
        Link::new(pin(), End::levels("u", 0.0, f64::INFINITY)),
    ] {
        assert_eq!(code(wrong.clone()).unwrap(), "invalid-request", "{wrong:?}");
    }
}

/// Femtoseconds of the digital part cannot count so far, so nothing happens.
#[test]
fn edges_of_an_exchange_that_fails_do_not_wait() {
    let directory = Directory::new();
    let text = "`timescale 1fs/1fs\nmodule wires(input a, output b); assign b = a; endmodule";
    let digital = Project::open(directory.write("wires.v", text)).unwrap();
    let digital = digital.digital(None, &[]).unwrap();
    let model = Project::from_text("lag.scape", LAG).model(None, &[]).unwrap();
    let links = [
        Link::new(End::pin("in"), End::net("wires.a")),
        Link::new(End::net("wires.b"), End::pin("out")),
    ];
    let model = model.coupled(Some(&digital), &links, &CompileOptions::default()).unwrap();
    let mut run = model.simulate(&Options::until(1.0)).unwrap();
    let error = run.exchange(&[edge(1000, 0, true)], u64::MAX).unwrap_err();
    assert_eq!(error.code(), "too-large");
    assert_eq!(run.exchange(&[], 2000).unwrap(), []);
    assert_eq!(run.level(0), Some(false));
}

#[test]
fn pins_reach_digital_nets_too() {
    let directory = Directory::new();
    let text = "`timescale 1ns/1ns
        module count(input clock, output reg [3:0] n, output carry);
            initial n = 0;
            always @(posedge clock) n <= #2 n + 1;
            assign carry = &n;
        endmodule";
    let digital = Project::open(directory.write("count.v", text)).unwrap();
    let digital = digital.digital(None, &[]).unwrap();
    let model = Project::from_text("lag.scape", LAG).model(None, &[]).unwrap();
    let links = [
        Link::new(End::pin("clock"), End::net("count.clock")),
        Link::new(End::net("count.carry"), End::pin("carry")),
        Link::new(End::net("count.n"), End::number("u")),
    ];
    let model = model.coupled(Some(&digital), &links, &CompileOptions::default()).unwrap();
    let mut run = model.simulate(&Options::until(1.0)).unwrap();
    let edges: Vec<Edge> = (0..32).map(|k| edge(10_000 * (k + 1), 0, k % 2 == 0)).collect();
    // The fifteenth rising edge is at 290 ns, and the next at 310 ns.
    let found = run.exchange(&edges, 1_000_000).unwrap();
    assert_eq!(found, [edge(292_000, 1, true), edge(312_000, 1, false)]);
    let engine = run.digital().unwrap();
    assert_eq!(engine.value(engine.find("count.n").unwrap()), Some(Value::Bits(Bits::zero(4))));
}

#[test]
fn a_program_in_verilog_ams_can_have_pins() {
    let options = MixedOptions {
        links: vec![
            Link::new(End::pin("enable"), End::net("top.enable")),
            Link::new(End::threshold("x.V", 2.0), End::pin("sense")),
        ],
        ..MixedOptions::default()
    };
    let text = "module driver(input enable, output reg d);
            always @(posedge enable) #5 d = 1;
            initial d = 0;
        endmodule
        module top;
            electrical x, gnd; ground gnd; wire enable;
            driver u(enable, x);
            capacitor #(.c(1n)) c1(x, gnd);
        endmodule";
    let model = build_with(text, &[], &options).unwrap_or_else(|error| panic!("{error}"));
    let mut run = model.simulate(&Options::until(1e-5)).unwrap();
    let found = run.exchange(&[edge(100_000, 0, true)], 5_000_000).unwrap();
    let [found] = found[..] else { panic!("{found:?}") };
    // 5 V behind 100 ohms, 1 nF, and half of the transition of 1 ns.
    close(seconds(found), 105e-9 + 0.5e-9 + 1e-7 * (5.0_f64 / 3.0).ln(), 1e-11);
}

#[test]
fn an_edge_at_a_pin_that_the_model_drives_changes_nothing() {
    let mut run = lag().simulate(&Options::until(1.0)).unwrap();
    // The pin `in` belongs to the model, which raises it after ln(33/13) ms.
    let edges = [edge(0, 0, true), edge(1_000, 1, true)];
    let found = run.exchange(&edges, 500_000_000).unwrap();
    assert_eq!((found, run.level(1)), (vec![], Some(false)));
    let found = run.exchange(&[], 2_000_000_000).unwrap();
    let [up] = found[..] else { panic!("{found:?}") };
    assert_eq!((up.pin, up.level), (1, true));
    close(seconds(up), 1e-3 * (3.3_f64 / 1.3).ln(), 1e-6);
}

#[test]
fn edges_keep_their_order_after_a_pause() {
    let directory = Directory::new();
    let text = "`timescale 1ns/1ns
        module watch(input a, output reg b);
            initial begin b = 0; #100 $stop; end
            always @(a) b = a;
        endmodule";
    let digital = Project::open(directory.write("watch.v", text)).unwrap();
    let digital = digital.digital(None, &[]).unwrap();
    let model = Project::from_text("lag.scape", LAG).model(None, &[]).unwrap();
    let links = [
        Link::new(End::pin("a"), End::net("watch.a")),
        Link::new(End::net("watch.b"), End::pin("b")),
    ];
    let model = model.coupled(Some(&digital), &links, &CompileOptions::default()).unwrap();
    let mut run = model.simulate(&Options::until(1.0)).unwrap();
    // The run pauses after 100 ns, before the edges have come.
    assert_eq!(run.exchange(&[edge(300_000, 0, true)], 400_000).unwrap(), []);
    close(run.time(), 1e-7, 1e-18);
    let found = run.exchange(&[edge(200_000, 0, true), edge(250_000, 0, false)], 400_000);
    let expected = [(200_000, true), (250_000, false), (300_000, true)];
    assert_eq!(found.unwrap(), expected.map(|(time, level)| edge(time, 1, level)));
    // The design counts whole nanoseconds, and an edge waits for the next one.
    let found = run.exchange(&[edge(500_400, 0, false)], 600_000).unwrap();
    assert_eq!(found, [edge(501_000, 1, false)]);
}

#[test]
fn a_pin_has_one_direction_and_one_source() {
    let model = Project::from_text("lag.scape", LAG).model(None, &[]).unwrap();
    let drives = || Link::new(End::pin("p"), End::levels("u", 0.0, 1.0));
    let shows = |value| Link::new(End::threshold("v", value), End::pin("p"));
    for links in [[drives(), shows(0.5)], [shows(0.5), drives()], [shows(0.5), shows(0.7)]] {
        let error = model.coupled(None, &links, &CompileOptions::default()).unwrap_err();
        assert_eq!(error.code(), "invalid-request");
        assert!(error.to_string().contains("`p`"), "{error}");
    }
}

#[test]
fn a_pin_can_call_a_fault() {
    let slow = LAG.replace(
        "    der(v) == (u - v)/{1, 'ms'};
  end",
        "    law : der(v) == (u - v)/{1, 'ms'};
  end
  faults
    fault slow % It takes twice as long
      equations
        law : der(v) == (u - v)/{2, 'ms'};
      end
    end
  end",
    );
    assert_ne!(slow, LAG);
    let project = Project::from_text("lag.scape", &slow);
    let model = project.model_with_faults(None, &[], &["slow(from = call)"]).unwrap();
    let links = [
        Link::new(End::pin("out"), End::levels("u", 0.0, 3.3)),
        Link::new(End::pin("fail"), End::levels("slow.call", 0.0, 1.0)),
        Link::new(End::hysteresis("v", 2.0, 1.0), End::pin("in")),
    ];
    let model = model.coupled(None, &links, &CompileOptions::default()).unwrap();
    let mut options = Options::until(1.0);
    (options.rtol, options.atol) = (1e-10, 1e-10);
    let mut run = model.simulate(&options).unwrap();
    let edges = [edge(1_000_000_000, 0, true), edge(1_500_000_000, 1, true)];
    let found = run.exchange(&edges, 9_000_000_000).unwrap();
    let [up] = found[..] else { panic!("{found:?}") };
    // Half a time constant at first, then with twice the time.
    let halfway = 3.3 * (1.0 - (-0.5_f64).exp());
    close(seconds(up), 1.5e-3 + 2e-3 * ((3.3 - halfway) / 1.3).ln(), 5e-12);
}
