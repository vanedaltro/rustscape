//! Periodic steady states through the interface with few types.
#![allow(clippy::unwrap_used)]

use rustscape::periodic::{Drive, Request};
use rustscape::session::{
    CompileOptions, MixedOptions, Netlist, NetlistOptions, Options, Project, SteadyDrive,
    SteadyRequest,
};

fn rectifier() -> rustscape::session::Simulation {
    let text = "rectifier
v1 in 0 sin(0 5 1k)
d1 in out dio
r1 out 0 1k
c1 out 0 1u
.model dio d(is=1e-14 rs=1)
.tran 1u 1m
.end";
    let netlist = Netlist::from_text("rectifier.cir", text, &NetlistOptions::default()).unwrap();
    let model = netlist.model(&netlist.analyses()[0]).unwrap();
    let model = model.compile(&CompileOptions::default()).unwrap();
    model.simulate(&Options::until(1e-3)).unwrap()
}

#[test]
fn a_rectifier_has_a_ripple_that_stays() {
    let run = rectifier();
    // The diode conducts for a short time only, which takes many harmonics.
    let few = run.periodic_state(&Request::one_tone(1e3).with_harmonics(60)).unwrap();
    assert!(few.warnings.iter().any(|own| own.code.as_deref() == Some("few-harmonics")), "{few}");
    let state = run.periodic_state(&Request::one_tone(1e3).with_harmonics(240)).unwrap();
    assert!(state.warnings.is_empty(), "{state}");
    let ripple = state.amplitude("out.v", [1, 0]).unwrap().abs();
    assert!(state.mean("out.v").unwrap() > 3.0 && ripple > 0.1 && ripple < 1.5, "{state}");
    assert_eq!(state.unit("out.v").unwrap().to_string(), "V");
    let followed = run.follow_periodic(&state, 3).unwrap();
    assert!(followed.last.value < 1e-3, "{followed:?}");
}

#[test]
fn an_input_gets_a_wave() {
    let text = "component low
  inputs
    u = {0, 'V'};
  end
  variables
    v = {0, 'V'};
  end
  equations
    der(v) == (u - v)/{1, 's'};
  end
end";
    let project = Project::from_text("low.scape", text);
    let model = project.model(Some("low"), &[]).unwrap();
    let model = model.compile(&CompileOptions::default()).unwrap();
    let run = model.simulate(&Options::until(1.0)).unwrap();
    let wave = Drive { input: "u".into(), mean: 1.0, amplitude: 1.0, frequency: 1.0, phase: 0.0 };
    let state = run.periodic_state(&Request::one_tone(1.0).with_drive(wave)).unwrap();
    let size = 1.0 / (1.0 + std::f64::consts::TAU.powi(2)).sqrt();
    assert!((state.amplitude("v", [1, 0]).unwrap().abs() - size).abs() < 1e-9);
    // A run over time gets the wave too, although the input has a constant.
    let moved = run.follow_periodic(&state, 3).unwrap();
    assert!(moved.last.value < 1e-3, "{moved:?}");
    let error = run.periodic_state(&Request::one_tone(1.0)).unwrap_err();
    assert_eq!(error.code(), "no-periodic-form");
    // Volts times volts are no watts.
    let drive =
        SteadyDrive { input: "u".into(), amplitude: 1.0, frequency: 1.0, phase: 0.0, mean: 0.0 };
    let request = SteadyRequest { drives: vec![drive], ..SteadyRequest::new(&[1.0]) };
    let state = run.steady_state(&request).unwrap();
    assert_eq!(state.power("u", "v").unwrap_err().code(), "unit-mismatch");
}

/// The message with which the module `top` of a text is refused.
fn refusal(name: &str, text: &str) -> String {
    let here = std::env::temp_dir().join(format!("rustscape-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&here).unwrap();
    let path = here.join("top.vams");
    std::fs::write(&path, text).unwrap();
    let model = Project::open(&path).unwrap().mixed(Some("top"), &[], &MixedOptions::default());
    std::fs::remove_dir_all(&here).unwrap();
    let error =
        model.unwrap().periodic_state(&Options::until(1e-3), &Request::one_tone(1e3)).unwrap_err();
    assert_eq!(error.code(), "no-periodic-form");
    error.message().to_owned()
}

#[test]
fn a_digital_part_is_refused_with_its_name() {
    let text = "`include \"disciplines.vams\"
module top;
  electrical a, g; ground g;
  reg clock;
  initial clock = 0;
  always #500 clock = ~clock;
  analog begin
    I(a, g) <+ V(a, g)/1000 - 1m*sin(6.283185307179586*1000*$abstime);
    I(a, g) <+ clock ? 1m : 0;
  end
endmodule";
    let said = refusal("clock", text);
    assert!(said.contains("digital part") && said.contains("clock`"), "{said}");
    // A counter whose clock is a voltage.
    let text = "`include \"connect.vams\"
`include \"connect_modules.vams\"
`timescale 1ns/1ps
module counter(input clk, output reg [3:0] q);
  initial q = 0;
  always @(posedge clk) q = q + 1;
endmodule
module top;
  electrical a, g; ground g;
  wire [3:0] q;
  counter ticks(.clk(a), .q(q));
  analog I(a, g) <+ V(a, g)/1000 - 3m*sin(6.283185307179586*1000*$abstime);
endmodule";
    let said = refusal("counter", text);
    assert!(said.contains("ticks.clk"), "{said}");
}
