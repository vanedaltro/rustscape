//! Nets with real numbers, and a phase-locked loop made of them.

use crate::common::{build_with, close, fails, numbers, real, run};
use rustscape::session::{MixedOptions, Options};

#[test]
fn a_phase_locked_loop_reaches_its_frequency() {
    // The oscillator has 80 MHz and 20 MHz for each volt. Its eighth part must
    // follow a reference of 12.5 MHz, which needs 100 MHz, that is 1 V.
    let run = run(
        "module detector(input a, input b, output wreal current);
            reg up, down;
            initial {up, down} = 0;
            always @(posedge a) up = 1;
            always @(posedge b) down = 1;
            always @(posedge (up & down)) begin #0.1 up = 0; down = 0; end
            assign current = (up ? 1e-4 : 0.0) - (down ? 1e-4 : 0.0);
        endmodule
        module filter(input wreal current, output wreal control);
            // R and C in series: the charge is exact between two changes.
            parameter real r = 5k, c = 1n;
            real charge, last, now; assign control = charge / c + r * now;
            initial begin charge = 0; last = 0; now = 0; end
            always @(current) begin
                charge = charge + now * ($realtime - last) * 1e-9;
                last = $realtime; now = current;
            end
        endmodule
        module oscillator(input wreal control, output reg out);
            initial out = 0;
            always #(0.5 / (0.08 + 0.02 * control)) out = ~out;
        endmodule
        module divider(input in, output reg out);
            reg [1:0] n; initial begin n = 0; out = 0; end
            always @(posedge in) begin n = n + 1; if (n == 0) out = ~out; end
        endmodule
        module top;
            reg reference; wire fast, slow; wreal current, control;
            initial reference = 0;
            always #40 reference = ~reference;
            detector d(reference, slow, current);
            filter f(current, control);
            oscillator o(control, fast);
            divider n(fast, slow);
            integer edges; initial edges = 0;
            always @(posedge fast) if ($realtime > 60000) edges = edges + 1;
        endmodule",
        8e-5,
    );
    // 20 us with 100 MHz.
    let engine = run.digital().unwrap();
    let edges = engine.value(engine.find("top.edges").unwrap());
    let Some(rustscape::digital::Value::Bits(edges)) = edges else { panic!() };
    let edges = edges.to_u64().unwrap();
    assert!(edges.abs_diff(2000) <= 1, "{edges}");
    // The capacitor has nearly this 1 V; the pulses through the resistor add a
    // little on average.
    close(real(&run, "top.f.charge") / 1e-9, 1.0, 0.05);
}

#[test]
fn several_drivers_need_a_resolution() {
    let text =
        "module top; ATTRIBUTE wreal w; real a, b, c; assign w = a; assign w = b; assign w = c;
        initial begin a = 1; b = 2.5; c = -5; #1 $display(\"%.9f\", w); end endmodule";
    for (name, expected) in [("sum", -1.5), ("average", -0.5), ("min", -5.0), ("max", 2.5)] {
        let own = text.replace("ATTRIBUTE", &format!("(* resolution = \"{name}\" *)"));
        assert_eq!(numbers(&mut run(&own, 1e-8)), [expected], "{name}");
    }
    let (_, message) = fails(&text.replace("ATTRIBUTE", ""), 1e-8);
    assert!(message.contains("several") && message.contains("`w`"), "{message}");
}

#[test]
fn a_real_net_drives_a_voltage_and_reads_one() {
    let run = run(
        "module give(output wreal y); real v; assign y = v; initial begin v = 1; #100 v = 3; end endmodule
        module take(input wreal u); real last; always @(u) last = u; endmodule
        module top;
            electrical a, b, gnd; ground gnd;
            give g(a);
            resistor #(.r(1k)) r1(a, b); resistor #(.r(2k)) r2(b, gnd);
            take t(b);
        endmodule",
        2e-7,
    );
    close(run.analog().value("b.V", None).unwrap(), 2.0, 1e-5);
    close(real(&run, "top.t.last"), 2.0, 1e-5);
}

#[test]
fn a_parameter_has_the_same_value_in_both_parts() {
    let text = "module both(inout e);
            electrical e; parameter real level = 1; parameter integer bits = 4;
            reg [bits-1:0] all; initial all = ~0;
            analog V(e) <+ level * (1 << bits) + all;
        endmodule
        module top;
            electrical e; parameter real k = 2;
            both #(.level(k / 4), .bits(3)) b(e);
        endmodule";
    let options = MixedOptions::default();
    for (given, k) in [(&[][..], 2.0), (&[("k", "6")][..], 6.0)] {
        let model = build_with(text, given, &options).unwrap_or_else(|error| panic!("{error}"));
        let mut run = model.simulate(&Options::until(1e-9)).unwrap();
        run.run().unwrap();
        close(run.analog().value("e.V", None).unwrap(), k / 4.0 * 8.0 + 7.0, 1e-9);
    }
}
