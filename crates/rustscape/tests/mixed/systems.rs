//! Complete systems with both parts.

use rustscape::digital::Value;
use rustscape::session::{
    CompileOptions, End, Link, MixedOptions, MixedSimulation, Options, Project,
};

use crate::common::{Directory, build_with, close, numbers, run, start};

fn bits(run: &MixedSimulation, path: &str) -> u64 {
    let engine = run.digital().unwrap();
    match engine.value(engine.find(path).unwrap_or_else(|| panic!("no {path}"))) {
        Some(Value::Bits(bits)) => bits.to_u64().unwrap_or_else(|| panic!("{path} is unknown")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_converter_with_successive_approximation_finds_the_code() {
    // The converter holds a sine and compares it with its own output, which
    // goes through 1 kilohm and 1 pF.
    let text = "
        module hold(inout in, inout out, input sample);
            electrical in, out; logic sample; real held;
            analog begin
                @(initial_step or posedge sample) held = V(in);
                V(out) <+ held;
            end
        endmodule
        module dac(input [7:0] code, inout out);
            electrical out; logic [7:0] code;
            analog I(out) <+ (V(out) - 0.01 * code + 0.005) / 1k + 1p * ddt(V(out));
        endmodule
        module comparator(inout p, inout n, output high);
            electrical p, n, high;
            analog V(high) <+ transition(V(p) > V(n) ? 5 : 0, 1n, 1n, 1n);
        endmodule
        module control(input clock, input high, output reg sample, output reg [7:0] code);
            reg [7:0] mask;
            initial begin sample = 0; code = 0; mask = 0; end
            always @(posedge clock) begin
                if (mask == 0) begin
                    if (!sample) begin sample = 1; code = 0; end
                    else begin sample = 0; mask = 8'h80; code = 8'h80; end
                end else begin
                    if (!high) code = code & ~mask;
                    mask = mask >> 1;
                    if (mask == 0) $display(\"%0d\", code);
                    code = code | mask;
                end
            end
        endmodule
        module top;
            electrical in, held, level, gnd; ground gnd;
            wire high, sample; wire [7:0] code; reg clock;
            initial clock = 0;
            always #50 clock = ~clock;
            analog V(in, gnd) <+ 1.28 + 1.2 * sin(2e5 * $abstime);
            hold h(in, held, sample);
            dac d(code, level);
            comparator c(held, level, high);
            control k(clock, high, sample, code);
        endmodule";
    let mut run = run(text, 2.95e-5);
    let codes = numbers(&mut run);
    assert_eq!(codes.len(), 29);
    for (k, code) in (0..).zip(codes) {
        // One conversion takes ten periods of 100 ns, and begins with a sample.
        let time = 50e-9 + f64::from(k) * 1e-6;
        let input = 1.28 + 1.2 * (2e5 * time).sin();
        // The steps are at (n - 1/2) LSB, so that the code is rounded.
        let exact = input / 0.01;
        assert!(((exact - 0.5) - (exact - 0.5).round()).abs() > 1e-3, "too near for a check");
        close(code, exact.round(), 0.0);
    }
}

#[test]
fn a_buck_converter_with_a_digital_controller_holds_its_voltage() {
    // 12 V, 100 uH with 0.1 ohm, 100 uF, 100 kHz. The load goes from 5 to 2.5
    // ohms. The controller samples once in each period and integrates.
    let text = "
        module power(input on, inout out);
            logic on; electrical out, inner;
            analog begin
                V(inner) <+ on ? 12 : 0;
                V(inner, out) <+ 0.1 * I(inner, out) + 100u * ddt(I(inner, out));
                I(out) <+ 100u * ddt(V(out));
            end
        endmodule
        module control(inout sense, output reg on);
            electrical sense; real width;
            initial begin on = 0; width = 4000; end
            always begin
                width = width + 6 * (5.0 - V(sense));
                if (width < 100) width = 100;
                if (width > 9000) width = 9000;
                on = 1; #(width) on = 0; #(10000 - width);
            end
        endmodule
        module load(inout out);
            electrical out; reg heavy;
            initial begin heavy = 0; #8000000 heavy = 1; end
            analog I(out) <+ V(out) * (heavy ? 0.4 : 0.2);
        endmodule
        module top;
            electrical out; wire on; real light, both;
            power p(on, out); control c(out, on); load l(out);
            initial begin #7999000 light = c.width; #8000000 both = c.width; end
        endmodule";
    let run = run(text, 1.6e-2);
    // At rest, the mean over the coil is zero: 12 D = 5 + 0.1 I. The controller
    // sees the voltage at the beginning of a period, which is nearly the mean.
    for (name, current) in [("top.light", 1.0), ("top.both", 2.0)] {
        let width = crate::common::real(&run, name);
        close(width / 1e4, (5.0 + 0.1 * current) / 12.0, 5e-4);
    }
    // The ripple is (12 - 5) D / (8 L C f^2), about 4 mV between its ends.
    close(run.analog().value("out.V", None).unwrap(), 5.0, 5e-3);
}

#[test]
fn a_modulator_has_the_mean_of_its_input() {
    let text = "
        module modulator(inout in, input clock, output reg out);
            electrical in, sum, gnd; ground gnd; logic clock;
            analog V(sum, gnd) <+ 1e6 * idt(V(in) - (out ? 1 : -1), 0);
            initial out = 0;
            always @(posedge clock) out <= V(sum) > 0;
        endmodule
        module top;
            electrical in; parameter real level = 0; reg clock;
            analog V(in) <+ level;
            wire out;
            modulator m(in, clock, out);
            integer ones, all;
            initial begin clock = 0; ones = 0; all = 0; end
            always #500 clock = ~clock;
            always @(negedge clock) if ($time > 0) begin ones = ones + out; all = all + 1; end
        endmodule";
    for level in [-0.7, 0.0, 0.3, 0.5123] {
        let own = text.replace("level = 0", &format!("level = {level}"));
        let run = run(&own, 2e-3);
        let (ones, all) = (bits(&run, "top.ones"), bits(&run, "top.all"));
        #[expect(clippy::cast_precision_loss, reason = "small numbers")]
        let mean = 2.0 * ones as f64 / all as f64 - 1.0;
        assert_eq!(all, 2000);
        // The integrator stays within two steps, which bounds the error.
        close(mean, level, 4.0 / 2000.0);
    }
}

const MOTOR: &str = "
import foundation.electrical.elements.*;
import foundation.electrical.sources.controlled_voltage;
import foundation.mechanical.rotational.*;
import foundation.mechanical.sensors.rotational_motion;

component drive
  inputs
    u = {0, 'V'};
  end
  outputs
    speed = {0, 'rad/s'};
    track = 0;
  end
  components
    bridge = controlled_voltage;
    winding = resistor(R = {0.5, 'Ohm'});
    coil = inductor(l = {1, 'mH'});
    machine = rotational_converter(K = {0.05, 'V*s/rad'});
    rotor = inertia(inertia = {2e-4, 'kg*m^2'});
    fan = damper(D = {1e-4, 'N*m*s/rad'});
    sensor = rotational_motion;
    ground = foundation.electrical.elements.reference;
    frame = foundation.mechanical.rotational.reference;
  end
  connections
    connect(u, bridge.vT);
    connect(bridge.p, winding.p);
    connect(winding.n, coil.p);
    connect(coil.n, machine.p);
    connect(machine.n, bridge.n, ground.V);
    connect(machine.R, rotor.I, sensor.R);
    connect(rotor.J, fan.R);
    connect(machine.C, fan.C, sensor.C, frame.W);
  end
  equations
    speed == sensor.W;
    % A disk with 20 marks.
    track == sin(20*sensor.A);
  end
end";

#[test]
fn digital_verilog_controls_a_motor_in_scape() {
    // The controller counts marks for 10 ms and changes the pulses of 2 kHz.
    let directory = Directory::new();
    let text = "`timescale 1us/1ns
        module control(input mark, output reg pwm);
            integer marks, total; real width;
            initial begin pwm = 0; marks = 0; total = 0; width = 10; end
            always @(posedge mark) begin marks = marks + 1; total = total + 1; end
            always begin pwm = 1; #(10 * width) pwm = 0; #(500 - 10 * width); end
            // 100 rad/s give 3.183 marks in 10 ms.
            always #10000 begin
                width = width + 0.5 * (3.183098862 - marks);
                if (width < 1) width = 1;
                if (width > 49) width = 49;
                marks = 0;
            end
        endmodule";
    let digital = Project::open(directory.write("control.v", text)).unwrap();
    let digital = digital.digital(None, &[]).unwrap();
    let model = Project::from_text("drive.scape", MOTOR).model(None, &[]).unwrap();
    let links = [
        Link::new(End::net("control.pwm"), End::levels("u", 0.0, 12.0)),
        Link::new(End::hysteresis("track", 0.2, -0.2), End::net("control.mark")),
    ];
    let model = model.coupled(Some(&digital), &links, &CompileOptions::default()).unwrap();
    let mut run = model.simulate(&Options::until(3.0)).unwrap();
    run.advance_to(1.0).unwrap();
    let marks = bits(&run, "control.total");
    run.advance_to(3.0).unwrap();
    // In two seconds with 100 rad/s, 200 rad with 20 marks each turn of 2 pi.
    let marks = bits(&run, "control.total") - marks;
    let expected = 2.0 * 100.0 * 20.0 / std::f64::consts::TAU;
    #[expect(clippy::cast_precision_loss, reason = "small numbers")]
    let marks = marks as f64;
    close(marks, expected, 0.01 * expected);
}

#[test]
fn a_motor_follows_the_mean_of_fixed_pulses() {
    let directory = Directory::new();
    let text = "`timescale 1us/1ns
        module pulses(output reg pwm);
            initial pwm = 0;
            always begin pwm = 1; #20 pwm = 0; #30; end
        endmodule";
    let digital = Project::open(directory.write("pulses.v", text)).unwrap();
    let digital = digital.digital(None, &[]).unwrap();
    let model = Project::from_text("drive.scape", MOTOR).model(None, &[]).unwrap();
    let links = [Link::new(End::net("pulses.pwm"), End::levels("u", 0.0, 12.0))];
    let model = model.coupled(Some(&digital), &links, &CompileOptions::default()).unwrap();
    let mut run = model.simulate(&Options::until(1.0)).unwrap();
    run.run().unwrap();
    // The mean is 4.8 V. At rest, K i = D w and u = R i + K w.
    let speed = 4.8 / (0.05 + 0.5 * 1e-4 / 0.05);
    close(run.analog().value("speed", None).unwrap(), speed, 1e-3 * speed);
}

/// Primitives get other values from outside and from `defparam`.
#[test]
fn primitives_get_new_values() {
    let text = "module top;
        electrical a, b, c, gnd; ground gnd; wire go; reg on = 1; assign go = on;
        vsine #(.dc(2)) s(a, gnd);
        vcvs #(.gain(1)) copy(b, gnd, a, gnd);
        isine #(.dc(1m)) i1(gnd, c);
        resistor #(.r(500)) load(c, gnd);
        defparam i1.dc = 2m;
        endmodule";
    let model = build_with(text, &[("copy.gain", "3")], &MixedOptions::default());
    let mut run = model.unwrap_or_else(|e| panic!("{e}")).simulate(&Options::until(1e-9)).unwrap();
    run.start().unwrap();
    close(run.analog().value("b.V", None).unwrap(), 6.0, 1e-9);
    close(run.analog().value("c.V", None).unwrap(), 1.0, 1e-9);
}

/// A counter of 1 ns whose highest bit charges 1 pF through 1 kilohm.
const COUNTER: &str = "module top;
    electrical e, gnd; ground gnd;
    wire top; wire enable; reg [3:0] n = 0; real half;
    assign top = n[3];
    pullup(enable);
    resistor #(.r(900)) r1(top, e); capacitor #(.c(1p)) c1(e, gnd);
    always #1 if (enable) begin n = n + 1; half = n / 2.0; end
    endmodule";

#[test]
fn programs_read_set_and_record_the_digital_part() {
    let mut run = start(COUNTER, 40e-9);
    run.record_digital(&["top.n".into()], &[]).unwrap();
    run.advance_to(9.5e-9).unwrap();
    // Nine steps. The converter with 100 ohms has begun to rise 1.5 ns ago, for
    // 1 ns.
    close(run.digital_value("top.n").unwrap(), 9.0, 0.0);
    close(run.digital_value("top.half").unwrap(), 4.5, 0.0);
    assert_eq!(run.digital_bits("top.n").unwrap(), "1001");
    close(
        run.analog().value("e.V", None).unwrap(),
        5.0 * (1.0 - (-0.5_f64).exp() + (-1.5_f64).exp()),
        1e-3,
    );
    let snapshot = run.snapshot();

    // Without `enable` nothing counts.
    run.set_digital_bits("top.enable", "0").unwrap();
    run.advance_by(5e-9).unwrap();
    close(run.digital_value("top.n").unwrap(), 9.0, 0.0);
    run.undrive_digital("top.enable").unwrap();
    run.set_digital_value("top.n", 14.0).unwrap();
    run.advance_by(3e-9).unwrap();
    close(run.digital_value("top.n").unwrap(), 1.0, 0.0);
    let trace = run.trace("top.n").unwrap();
    let last = trace.bits.iter().rev().take(4).map(String::as_str);
    assert_eq!(last.collect::<Vec<_>>(), ["0001", "0000", "1111", "1110"]);

    // The earlier state has the earlier record.
    run.restore(&snapshot).unwrap();
    let trace = run.trace("top.n").unwrap();
    let expected: Vec<f64> = (0..=9).map(|k| f64::from(k) * 1e-9).collect();
    assert_eq!(trace.times.len(), expected.len(), "{:?}", trace.times);
    trace.times.iter().zip(&expected).for_each(|(own, time)| close(*own, *time, 1e-18));
    run.advance_by(1e-9).unwrap();
    assert_eq!(run.trace("top.n").unwrap().bits.last().unwrap(), "1010");

    let directory = Directory::new();
    let path = directory.write("waves.vcd", "");
    run.save_digital(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("b1010 ") || text.contains("b1010\t"), "{text}");
    assert!(run.signals().iter().any(|signal| signal.name == "top.n"));
}

#[test]
fn mistakes_with_the_digital_part_are_errors() {
    let mut run = start(COUNTER, 40e-9);
    let code = |error: rustscape::session::Error| error.to_string();
    assert!(code(run.trace("top.n").unwrap_err()).contains("invalid-request"));
    assert!(code(run.save_digital("x.vcd").unwrap_err()).contains("invalid-request"));
    assert!(code(run.digital_value("top.none").unwrap_err()).contains("unknown-name"));
    assert!(code(run.record_digital(&["none".into()], &[]).unwrap_err()).contains("unknown"));
    assert!(code(run.set_digital_bits("top.n", "2").unwrap_err()).contains("invalid"));
    assert!(code(End::of_kind("port", "a", 0.0, 1.0).unwrap_err()).contains("invalid-setting"));
    assert_eq!(End::of_kind("threshold", "a", 1.0, 2.0).unwrap(), End::hysteresis("a", 2.0, 1.0));
}
