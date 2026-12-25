//! What has no amplitudes is refused with its reason.

use rustscape::session::CompileOptions;

use crate::bench::{build, phasor, refused};

/// A circuit with one part between a source and the ground.
fn around(part: &str, more: &str) -> String {
    format!(
        "components
           s = ac_voltage(amp = {{100, 'V'}}, frequency = {{50, 'Hz'}});
           z = resistor(R = {{1, 'Ohm'}});
           x = {part};
           {more}
         end
         connections
           connect(s.p, z.p);
           connect(z.n, x.p);
           connect(x.n, s.n, *);"
    ) + "\n end"
}

#[track_caller]
fn has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "no `{part}` in:\n{text}");
    }
}

#[test]
fn two_frequencies_are_listed_with_their_sources() {
    let text = around("ac_voltage(amp = {50, 'V'}, frequency = {60, 'Hz'})", "");
    let error = refused(&text, &[], 50.0);
    has(&error, &["phasor-frequency", "`s` has 50 Hz", "`x` has 60 Hz"]);
}

#[test]
fn another_nominal_frequency_is_refused() {
    let error = refused(&around("resistor", ""), &[], 60.0);
    has(&error, &["phasor-frequency", "here 60 Hz", "`s` has 50 Hz"]);
    for frequency in [0.0, -50.0, f64::NAN, f64::INFINITY, 1e308] {
        has(&refused(&around("resistor", ""), &[], frequency), &["invalid-setting"]);
    }
}

#[test]
fn a_network_without_oscillation_is_refused() {
    let text = "components
           s = dc_voltage;
           r = resistor;
         end
         connections
           connect(s.p, r.p);
           connect(s.n, r.n, *);
         end";
    has(&refused(text, &[], 50.0), &["phasor-frequency", "nothing", "angles that turn"]);
}

#[test]
fn a_diode_is_refused_as_a_switch() {
    let error = refused(&around("diode", ""), &[], 50.0);
    has(&error, &["phasor-switching", "`x`", "averaged"]);
}

#[test]
fn an_exponential_is_refused_as_nonlinear() {
    let error = refused(&around("exponential_diode", ""), &[], 50.0);
    has(&error, &["phasor-", "`x`"]);
}

/// A bridge whose voltage follows a comparison with a triangle.
const BRIDGE: &str = "component bridge < foundation.electrical.branch
   parameters
     Vdc = {200, 'V'};
     f_c = {5, 'kHz'};
   end
   variables
     u = 0;
     carrier = 0;
   end
   equations
     let
       turn = mod(time*f_c, 1);
     in
       carrier == (if turn < 0.5, 4*turn - 1 else 3 - 4*turn end);
     end
     u == 0.8*sin(2*pi*{50, 'Hz'}*time);
     if u > carrier
       v == Vdc/2;
     else
       v == -Vdc/2;
     end
   end
 end";

#[test]
fn a_converter_that_switches_is_named() {
    let error = refused(&around("bridge", ""), &[("bridge", BRIDGE)], 50.0);
    has(&error, &["phasor-switching", "`x`", "averaged model"]);
}

#[test]
fn a_switch_with_pulses_of_an_event_is_named() {
    // Its control is a signal of another part.
    let gate = "component gate
           parameters
             T = {0.1, 'ms'};
           end
           outputs
             y = {0, 'V'};
           end
           variables (Event = true)
             on = 0;
             next = {0, 's'};
           end
           events
             when edge(time >= next)
               on = 1 - on;
               next = next + T/2;
             end
           end
           equations
             y == on*{1, 'V'};
           end
         end";
    let text = around("controlled_switch", "g = gate;")
        .replace("connect(z.n, x.p);", "connect(z.n, x.p); connect(g.y, x.vT);");
    let error = refused(&text, &[("gate", gate)], 50.0);
    has(&error, &["phasor-switching", "`x`", "averaged model"]);
}

#[test]
fn a_pulse_source_is_named() {
    let error = refused(&around("pulse_voltage", ""), &[], 50.0);
    has(&error, &["phasor-switching", "`x`"]);
}

#[test]
fn a_pulse_train_that_drives_a_source_is_named() {
    let train = "g = foundation.signal.sources.pulse_train(t_period = {1, 'ms'},
             t_width = {0.4, 'ms'}, high = {10, 'V'}, low = {0, 'V'});";
    let sections = around("controlled_voltage", train);
    let sections = sections.replace("connect(s.p, z.p);", "connect(s.p, z.p); connect(g.y, x.vT);");
    has(&refused(&sections, &[], 50.0), &["phasor-switching", "`x`"]);
}

#[test]
fn pulses_that_can_skip_periods_are_named() {
    // Events may do for several periods at once, with the fewest named last.
    let part = "component skipping < foundation.electrical.branch
           variables (Event = true)
             start = {0, 's'};
           end
           events
             when edge(time >= start + {1, 'ms'})
               start = start + max(floor((time - start)/{1, 'ms'}), 1)*{1, 'ms'};
             end
           end
           equations
             v == (if time - start < {0.4, 'ms'}, {10, 'V'} else {0, 'V'} end);
           end
         end";
    let error = refused(&around("skipping", ""), &[("skipping", part)], 50.0);
    has(&error, &["phasor-switching", "`x`"]);
}

#[test]
fn a_load_of_constant_power_is_undetermined() {
    let part = "component fixed < foundation.electrical.branch
           parameters
             P = {100, 'W'};
           end
           equations
             v*i == P;
           end
         end";
    let error = refused(&around("fixed", ""), &[("fixed", part)], 50.0);
    has(&error, &["phasor-undetermined", "`x`", "impedance"]);
}

#[test]
fn a_square_law_is_refused_as_nonlinear() {
    let part = "component square < foundation.electrical.branch
           equations
             v == {1, 'V/A^3'}*i^3;
           end
         end";
    let error = refused(&around("square", ""), &[("square", part)], 50.0);
    has(&error, &["phasor-nonlinear", "`x`"]);
}

#[test]
fn an_event_that_reads_a_wave_is_refused() {
    let part = "component peak < foundation.electrical.branch
           variables (Event = true)
             held = {0, 'V'};
           end
           events
             when edge(time >= {33, 'ms'})
               held = v;
             end
           end
           equations
             i == held*{1, '1/Ohm'};
           end
         end";
    let error = refused(&around("peak", ""), &[("peak", part)], 50.0);
    has(&error, &["phasor-switching", "`x`", "effective value"]);
}

#[test]
fn a_wrong_angle_is_refused() {
    let model = build(&around("resistor", ""), &[]);
    let wrong = |name| model.compile(&phasor(50.0, &[name])).unwrap_err().to_string();
    has(&wrong("x.theta"), &["unknown-name", "`x.theta`"]);
    has(&wrong("x.i"), &["phasor-angle", "`x.i`"]);
}

#[test]
fn a_frequency_that_can_be_adjusted_is_refused() {
    let model = build(&around("resistor", ""), &[]);
    let adjustable = vec!["s.frequency".to_owned()];
    let options = CompileOptions { adjustable, ..phasor(50.0, &[]) };
    let error = model.compile(&options).unwrap_err().to_string();
    has(&error, &["phasor-frequency", "`s` has a frequency that changes"]);
}

#[test]
fn a_saturated_inductor_is_refused_as_nonlinear() {
    let part = "component coil < foundation.electrical.branch
           variables
             flux = {value = {0, 'Wb'}, priority = priority.high};
           end
           equations
             v == der(flux);
             flux == {1, 'Wb'}*tanh(i/{2, 'A'});
           end
         end";
    let error = refused(&around("coil", ""), &[("coil", part)], 50.0);
    has(&error, &["phasor-nonlinear", "`x`"]);
}

#[test]
fn a_machine_that_projects_its_currents_is_undetermined() {
    let part = "component machine
           nodes
             p = foundation.electrical.three_phase;
           end
           variables
             I = {[0, 0, 0], 'A'};
             id = {value = {0, 'A'}, priority = priority.high};
             iq = {value = {0, 'A'}, priority = priority.high};
           end
           branches
             I : p.I -> *;
           end
           equations
             let
               a = 2*pi*{50, 'Hz'}*time - [0, 2*pi/3, 4*pi/3];
             in
               id == 2/3*sum(sin(a).*I);
               iq == 2/3*sum(cos(a).*I);
               {0, 'A'} == sum(I);
             end
             {5, 'mH'}*der(id) == {1, 'V'} - {1, 'Ohm'}*id;
             {5, 'mH'}*der(iq) == {1, 'V'} - {1, 'Ohm'}*iq;
           end
         end";
    let text = "components
           s = three_phase_voltage(frequency = {50, 'Hz'});
           l = line3;
           m = machine;
         end
         connections
           connect(s.n, *);
           connect(s.p, l.a);
           connect(l.b, m.p);
         end";
    has(&refused(text, &[("machine", part)], 50.0), &["phasor-undetermined", "follow from those"]);
}
