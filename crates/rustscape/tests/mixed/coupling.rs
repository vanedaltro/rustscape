//! Values and events that go from one part to the other.

use crate::common::{build, close, fails, numbers, real, run, start, written};

/// A digital output through 100 ohms into 1 kilohm and 10 pF.
const STEP: &str = "
connectrules quick;
    connect logic_to_electrical #(.rise(1p), .fall(1p));
endconnectrules
module drive(output d);
    logic d;
    reg d;
    initial begin d = 0; #100 d = 1; end
endmodule
module top;
    electrical gnd; ground gnd;
    wire x;
    drive u1(x);
    resistor r1(x, gnd);
    capacitor #(.c(10p)) c1(x, gnd);
    PLACE
endmodule";

#[test]
fn a_crossing_clocks_a_register_at_its_time() {
    let text = STEP
        .replace("connectrules quick;", "connectrules quick;\n connect electrical_to_logic;")
        .replace(
            "PLACE",
            "reg q; real when;
         initial q = 0;
         always @(cross(V(x) - 1.0, +1)) begin q <= 1; when = $realtime; end
         always @(posedge q) $display(\"%.6f\", when);",
        );
    // The level rises to 5 V behind 100 ohms, with 1 kilohm as load.
    let (last, constant) = (5.0 * 1000.0 / 1100.0, 1e3 / 11.0 * 1e-11);
    let expected = 1e-7 + 0.5e-12 + constant * (last / (last - 1.0_f64)).ln();
    let mut run = run(&text, 2e-7);
    let times = numbers(&mut run);
    assert_eq!(times.len(), 1);
    // Half of the transition is part of the closed form only nearly.
    close(times[0] * 1e-9, expected, 2e-12);
    close(run.analog().value("x.V", None).unwrap(), last, 1e-5);
}

#[test]
fn a_digital_value_is_a_voltage_in_an_analog_block() {
    let mut run = start(
        "module top;
            electrical out, gnd; ground gnd;
            reg [7:0] code; integer signed_one; real factor;
            analog V(out, gnd) <+ code * 0.01 * factor + signed_one;
            initial begin code = 200; signed_one = -3; factor = 2; #10 code = 8'h10; end
        endmodule",
        1e-7,
    );
    run.advance_to(9e-9).unwrap();
    close(run.analog().value("out.V", None).unwrap(), 200.0 * 0.02 - 3.0, 1e-9);
    run.run().unwrap();
    close(run.analog().value("out.V", None).unwrap(), 16.0 * 0.02 - 3.0, 1e-9);
}

#[test]
fn digital_code_reads_voltages_of_its_own_time() {
    let mut run = run(
        "module top;
            electrical out, gnd; ground gnd;
            analog V(out, gnd) <+ sin(1e7 * $abstime);
            initial repeat (5) #33.3 $display(\"%.9f\", V(out));
        endmodule",
        2e-7,
    );
    let values = numbers(&mut run);
    assert_eq!(values.len(), 5);
    for (k, value) in (1..).zip(values) {
        close(value, (1e7 * f64::from(k) * 33.3e-9_f64).sin(), 1e-6);
    }
}

#[test]
fn an_event_within_a_step_takes_the_step_back() {
    // Nothing but the digital part limits the steps here.
    let run = run(
        "module top;
            electrical a, gnd; ground gnd;
            reg d; real unused;
            initial begin d = 0; #123.456 d = 1; end
            always #7 unused = $realtime;
            analog I(a, gnd) <+ 1n * ddt(V(a)) - d * 1m;
            resistor #(.r(1e9)) r1(a, gnd);
        endmodule",
        1e-6,
    );
    assert!(run.steps_taken_back() > 0);
    // A current of 1 mA charges 1 nF from this moment on.
    let expected = (1e-6 - 123.456e-9) * 1e-3 / 1e-9;
    close(run.analog().value("a.V", None).unwrap(), expected, 1e-5 * expected);
}

#[test]
fn a_named_event_reaches_an_analog_block() {
    let run = run(
        "module top;
            electrical a, gnd; ground gnd;
            event kick; real held; integer count;
            analog begin
                @(initial_step) begin held = 0; count = 0; end
                @(kick) begin held = 1e6 * $abstime; count = count + 1; end
                V(a, gnd) <+ held + count;
            end
            initial begin #50 -> kick; #150 -> kick; end
        endmodule",
        1e-6,
    );
    close(run.analog().value("a.V", None).unwrap(), 0.2 + 2.0, 1e-9);
}

#[test]
fn a_clock_edge_samples_in_an_analog_block() {
    let run = run(
        "module top;
            electrical a, gnd; ground gnd;
            reg clock; real held;
            initial clock = 0;
            always #50 clock = ~clock;
            analog begin
                @(initial_step) held = 0;
                @(posedge clock) held = 1e7 * $abstime;
                V(a, gnd) <+ held;
            end
        endmodule",
        4.2e-7,
    );
    // The last rising edge is at 350 ns.
    close(run.analog().value("a.V", None).unwrap(), 3.5, 1e-9);
}

#[test]
fn a_net_with_a_real_number_needs_no_equations() {
    let run = run(
        "module source(output wreal y);
            real value; assign y = value;
            initial begin value = 0.25; #10 value = 1.5; end
        endmodule
        module sink(input wreal u); real twice; always @(u) twice = 2 * u; endmodule
        module top; wreal w; source s(w); sink t(w); endmodule",
        1e-7,
    );
    close(real(&run, "top.t.twice"), 3.0, 0.0);
    close(real(&run, "top.w"), 1.5, 0.0);
}

#[test]
fn a_program_can_have_only_events_of_the_analog_part() {
    let mut run = run(
        "module top;
            integer n; initial n = 0;
            always @(timer(10n, 20n)) begin n = n + 1; $display(\"%0t\", $time); end
        endmodule",
        1e-7,
    );
    assert_eq!(written(&mut run), "10000\n30000\n50000\n70000\n90000\n");
}

#[test]
fn an_unknown_value_in_an_analog_expression_names_net_and_time() {
    let (code, text) = fails(
        "module top;
            electrical a, gnd; ground gnd;
            reg [3:0] d;
            initial begin d = 3; #40 d = 4'b1x00; end
            analog V(a, gnd) <+ d * 0.1;
        endmodule",
        1e-6,
    );
    assert!(text.contains("top.d"), "{code} {text}");
    assert!(text.contains("4e-8") || text.contains("0.00000004"), "{code} {text}");
    assert_eq!(code, "stopped-by-model");
}

#[test]
fn unknown_bits_can_be_asked_for() {
    let run = run(
        "module top;
            electrical a, gnd; ground gnd;
            reg d;
            initial begin #10 d = 1'bz; #10 d = 1; end
            analog begin
                case (d)
                    1'b0: V(a, gnd) <+ 1;
                    1'b1: V(a, gnd) <+ 2;
                    1'bz: V(a, gnd) <+ 3;
                    default: V(a, gnd) <+ (d === 1'bx) ? 4 : 5;
                endcase
            end
        endmodule",
        1e-7,
    );
    close(run.analog().value("a.V", None).unwrap(), 2.0, 1e-12);
}

#[test]
fn a_report_lists_what_was_inserted() {
    let model = build(&STEP.replace("PLACE", ""));
    let [converter] = model.converters() else { panic!("{:?}", model.converters()) };
    assert_eq!(converter.module, "logic_to_electrical");
    assert_eq!(
        (converter.above.as_str(), &converter.below[..]),
        ("top.x", &["top.u1.d".to_owned()][..])
    );
    assert_eq!(converter.disciplines, ("electrical".to_owned(), "logic".to_owned()));
    let rise = converter.parameters.iter().find(|(name, _)| name == "rise");
    assert_eq!(rise.map(|(_, value)| value.as_str()), Some("1e-12"));
    let text = converter.to_string();
    for part in ["top.x", "top.u1.d", "rout = 100", "connect logic_to_electrical", "test.vams:"] {
        assert!(text.contains(part), "{text}");
    }
}

#[test]
fn a_missing_rule_names_disciplines_and_nets() {
    let (code, text) = fails(
        &STEP
            .replace("connect logic_to_electrical #(.rise(1p), .fall(1p));", "")
            .replace("PLACE", ""),
        1e-9,
    );
    assert_eq!(code, "no-connect-rule");
    for part in ["electrical", "logic", "top.x", "top.u1.d"] {
        assert!(text.contains(part), "{text}");
    }
}

#[test]
fn both_parts_write_in_order() {
    let mut run = run(
        "module top;
            electrical a, gnd; ground gnd;
            analog begin V(a, gnd) <+ 1; @(timer(25n)) $display(\"analog\"); end
            initial begin #20 $display(\"first\"); #10 $display(\"last\"); #10 $finish; end
        endmodule",
        1e-6,
    );
    assert_eq!(written(&mut run), "first\nanalog\nlast\n");
    close(run.time(), 4e-8, 1e-18);
}

#[test]
fn nothing_waits_for_an_analog_value_in_silence() {
    for statement in [
        "wait (V(a) > 0.5) $display(1);",
        "assign q = V(a) > 0.5;",
        "force q = V(a) > 0.5;",
        "@(V(a)) $display(1);",
    ] {
        let text = format!(
            "module top; electrical a; reg q; analog V(a) <+ 1e8 * $abstime;
                initial begin {statement} end
            endmodule"
        );
        let (code, message) = fails(&text, 1e-8);
        assert_eq!(code, "misplaced", "{statement}: {message}");
        assert!(message.contains("cross"), "{message}");
    }
    // What only events of an analog block change can be waited for.
    let mut run = run(
        "module top; electrical a; real held;
            analog begin
                V(a) <+ 1e8 * $abstime;
                @(initial_step) held = 0;
                @(timer(3n)) held = 1;
            end
            initial begin wait (held > 0.5) $display(\"%.3f\", $realtime); end
        endmodule",
        1e-8,
    );
    assert_eq!(numbers(&mut run), [3.0]);
}
