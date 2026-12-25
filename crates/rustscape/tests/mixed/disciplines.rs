//! Both ways to resolve disciplines, and the converters that follow.

use rustscape::session::MixedOptions;

use crate::common::{build, build_with, close, fails, run};

/// The net `x` has no discipline in the two upper modules. Below are one
/// electrical part and two digital ones, one of them a level deeper.
const LEVELS: &str = "
module leaf(input d); logic d; reg seen; always @(d) seen = d; endmodule
module middle(inout m); wire m; leaf a(m); leaf b(m); endmodule
module top;
    electrical gnd; ground gnd;
    electrical e;
    supply #(.dc(4)) s(e, gnd);
    middle u(e);
endmodule";

fn converters(text: &str, detailed: bool) -> Vec<(String, Vec<String>)> {
    let options = MixedOptions { detailed, ..MixedOptions::default() };
    let model = build_with(text, &[], &options).unwrap_or_else(|error| panic!("{error}"));
    let all = model.converters().iter();
    all.map(|own| (own.above.clone(), own.below.clone())).collect()
}

#[test]
fn the_basic_way_converts_at_the_highest_place() {
    // The net in the middle takes the discipline of what is below it.
    assert_eq!(converters(LEVELS, false), [("top.e".into(), vec!["top.u.m".into()])]);
}

#[test]
fn the_detailed_way_converts_at_the_lowest_place() {
    // The net in the middle is electrical, since it touches such a net.
    let found = converters(LEVELS, true);
    let below: Vec<String> = found.iter().flat_map(|(_, below)| below.clone()).collect();
    assert_eq!(below, ["top.u.a.d", "top.u.b.d"]);
    assert!(found.iter().all(|(above, _)| above == "top.u.m"), "{found:?}");
}

#[test]
fn both_ways_give_the_same_values() {
    for detailed in [false, true] {
        let options = MixedOptions { detailed, ..MixedOptions::default() };
        let model = build_with(LEVELS, &[], &options).unwrap();
        let mut run = model.simulate(&rustscape::session::Options::until(1e-7)).unwrap();
        run.run().unwrap();
        for leaf in ["top.u.a.seen", "top.u.b.seen"] {
            let engine = run.digital().unwrap();
            let value = engine.value(engine.find(leaf).unwrap());
            let one = rustscape::digital::Bits::from_u64(1, 1);
            assert_eq!(value, Some(rustscape::digital::Value::Bits(one)), "{leaf}");
        }
    }
}

/// A program with a rule that says how many converters a net gets.
fn sharing(word: &str) -> String {
    format!(
        "connectrules own; connect electrical_to_logic {word}; endconnectrules
        module leaf(input d); logic d; endmodule
        module top; electrical e, gnd; ground gnd;
            supply s(e, gnd); leaf a(e); leaf b(e);
        endmodule"
    )
}

#[test]
fn ports_share_a_converter_or_have_their_own() {
    let shared = converters(&sharing("merged"), false);
    assert_eq!(shared, [("top.e".into(), vec!["top.a.d".into(), "top.b.d".into()])]);
    assert_eq!(converters(&sharing("split"), false).len(), 2);
}

#[test]
fn the_load_of_each_converter_counts() {
    // Behind 1 kilohm, two converters of 1 kilohm each leave a third.
    let text = sharing("split").replace(
        "connect electrical_to_logic split;",
        "connect electrical_to_logic split #(.rin(1k));",
    );
    let text = text.replace(
        "supply s(e, gnd);",
        "electrical v; supply #(.dc(3)) s(v, gnd); resistor r(v, e);",
    );
    close(run(&text, 1e-9).analog().value("e.V", None).unwrap(), 1.0, 1e-9);
    let text = text.replace("split", "merged");
    close(run(&text, 1e-9).analog().value("e.V", None).unwrap(), 1.5, 1e-9);
}

#[test]
fn a_net_without_a_driver_leaves_the_voltage_alone() {
    let run = run(
        "module bus(inout d, input on); logic d, on; assign d = on ? 1'b0 : 1'bz; endmodule
        module top;
            electrical e, v, gnd; ground gnd;
            reg on;
            supply #(.dc(4)) s(v, gnd);
            resistor #(.r(900)) r(v, e);
            bus b(e, on);
            wire heard; reg [1:0] last;
            initial begin on = 0; #100 last[1] = heard; on = 1; #100 last[0] = heard; #10 on = 0; end
            assign heard = b.d;
        endmodule",
        2.05e-7,
    );
    // 100 ohms towards zero from 4 V behind 900 ohms.
    close(run.analog().value("e.V", None).unwrap(), 0.4, 1e-5);
    let engine = run.digital().unwrap();
    let last = engine.value(engine.find("top.last").unwrap());
    let expected = rustscape::digital::Bits::from_u64(2, 0b10);
    assert_eq!(last, Some(rustscape::digital::Value::Bits(expected)));
}

#[test]
fn a_rule_can_resolve_two_digital_disciplines() {
    let text = "
        discipline fast; domain discrete; enddiscipline
        connectrules own; connect logic, fast resolveto logic; endconnectrules
        module a(output x); logic x; assign x = 1; endmodule
        module b(input x); fast x; endmodule
        module top; wire w; a u(w); b v(w); endmodule";
    assert_eq!(build(text).converters(), []);
}

#[test]
fn analog_disciplines_that_do_not_fit_are_an_error() {
    let (code, text) = fails(
        "module top; electrical e, gnd; ground gnd; supply s(e, gnd); warm w(e); endmodule
        module warm(inout t); thermal t; analog Pwr(t) <+ Temp(t); endmodule",
        1e-9,
    );
    assert_eq!(code, "incompatible-disciplines", "{text}");
}

#[test]
fn a_report_names_what_is_connected_even_if_it_is_no_net() {
    let text = |wiring: &str| {
        format!(
            "module load(input d); electrical d; analog I(d) <+ V(d) / 1k; endmodule
            module pair(input [1:0] d); electrical [1:0] d; endmodule
            module top; reg c, b; reg [1:0] v; {wiring} endmodule"
        )
    };
    let above = |wiring: &str| -> Vec<String> {
        converters(&text(wiring), false).into_iter().map(|(above, _)| above).collect()
    };
    assert_eq!(above("load u(c);"), ["top.c"]);
    assert_eq!(above("load u(c & b);"), ["c & b in top"]);
    assert_eq!(above("pair u(v);"), ["bit 0 of top.v", "bit 1 of top.v"]);
    assert_eq!(above("load u[1:0](v);"), ["bit 0 of top.v", "bit 1 of top.v"]);
    // Without a rule, the error names it too.
    let bare = format!("connectrules none; endconnectrules {}", text("load u(c);"));
    let (code, message) = fails(&bare, 1e-9);
    assert_eq!(code, "no-connect-rule");
    assert!(message.contains("`top.c`") && message.contains("`top.u.d`"), "{message}");
}
