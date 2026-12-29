//! What the method cannot take is refused with the name of the part, and what looks
//! similar but fits has the same answer as a run over time.

mod common;

use std::sync::Arc;

use common::{close, found, netlist, refusal, scape, settled, verilog};
use rustscape_analysis::Experiment;
use rustscape_periodic::{Drive, Request, periodic_state};
use rustscape_solve::InputFunction;

/// A resistor and a capacitor behind a part that is given with its connections.
fn behind(part: &str, connections: &str) -> Experiment {
    scape(&[&format!(
        "component whole
            components
                w = foundation.electrical.sources.ac_voltage(amp = {{2, 'V'}}, frequency = {{1, 'kHz'}});
                r = foundation.electrical.elements.resistor(R = {{1, 'kOhm'}});
                c = foundation.electrical.elements.capacitor(c = {{0.1, 'uF'}});
                g = foundation.electrical.elements.reference;
                {part}
            end
            connections
                connect(w.n, r.n, c.n, g.V);
                connect(r.p, c.p);
                {connections}
            end
        end"
    )])
}

/// A signal `u` of 1 kHz through a part that is given into a first-order lag.
fn signal(part: &str, connections: &str) -> Experiment {
    scape(&[&format!(
        "component whole
            components
                s = foundation.signal.sources.sine(amp = 1, frequency = {{1, 'kHz'}});
                lag = foundation.signal.continuous.first_order(T = {{0.1, 'ms'}});
                {part}
            end
            connections
                {connections}
            end
        end"
    )])
}

#[track_caller]
fn refuses(model: &Experiment, words: &[&str]) {
    let (code, text) = refusal(periodic_state(model, &Request::one_tone(1e3)));
    assert_eq!(code, "no-periodic-form", "{text}");
    for word in words {
        assert!(text.contains(word), "`{word}` is missing in: {text}");
    }
}

#[test]
fn switches_with_events_are_refused() {
    let diode = "d = foundation.electrical.elements.diode;";
    refuses(&behind(diode, "connect(w.p, d.p); connect(d.n, r.p);"), &["event", "d"]);
    let switch = "k = foundation.electrical.elements.controlled_switch;
        s = foundation.signal.sources.sine(amp = {1, 'V'}, frequency = {1, 'kHz'});";
    let ends = "connect(w.p, k.p); connect(k.n, r.p); connect(s.y, k.vT);";
    refuses(&behind(switch, ends), &["event"]);
}

#[test]
fn parts_that_remember_are_refused() {
    let through = "connect(s.y, x.u); connect(x.y, lag.u);";
    let cases = [
        ("delays.transport_delay(t_delay = {0.1, 'ms'})", "a delay"),
        ("nonlinear.relay(on_level = 0.5, off_level = -0.5)", "x.on"),
        ("discrete.sample_and_hold(T = {0.1, 'ms'})", "x.held"),
    ];
    for (part, word) in cases {
        let model = signal(&format!("x = foundation.signal.{part};"), through);
        refuses(&model, &[word]);
    }
}

#[test]
fn random_numbers_and_ramps_are_refused() {
    let add = "connect(s.y, a.u1); connect(x.y, a.u2); connect(a.y, lag.u);";
    let noise = "a = foundation.signal.arithmetic.add;
        x = foundation.signal.sources.normal_noise(T = {0.1, 'ms'});";
    refuses(&signal(noise, add), &["x."]);
    let ramp = "a = foundation.signal.arithmetic.add;
        x = foundation.signal.sources.ramp(slope = {1, '1/s'});";
    refuses(&signal(ramp, add), &["never repeats", "of `x`"]);
}

#[test]
fn what_a_mode_sets_is_refused() {
    // The state is kept by a chart: it moves only while the wave is high.
    let model = scape(&["component moves
        variables
            x = {value = {0, 'V'}, priority = priority.high};
        end
        intermediates
            u = {1, 'V'}*sin({2*pi*1000, '1/s'}*time);
        end
        modecharts
            chart = modechart
                modes
                    mode RUN
                        equations
                            {0.1, 'ms'}*der(x) == u - x;
                        end
                    end
                    mode HOLD
                        equations
                            der(x) == {0, 'V/s'};
                        end
                    end
                end
                transitions
                    RUN -> HOLD : u < {0, 'V'};
                    HOLD -> RUN : u > {0, 'V'};
                end
            end
        end
    end"]);
    refuses(&model, &["chart", "events"]);
}

#[test]
fn sources_that_do_not_repeat_are_refused() {
    let sources = [
        // Damped, so it is gone in the end.
        "sin(0 1 1k 0 500)",
        "exp(0 1 0 10u 100u 10u)",
        "pwl(0 0 0.2m 1 0.4m 0.5)",
        "pwl(0 0 0.2m 1 1m 0) r=0",
        // A number of pulses is counted by events.
        "pulse(0 1 0 1u 1u 0.2m 1m 3)",
        // Of another frequency, once near and once far away.
        "sin(0 1 1001)",
        "sin(0 1 700)",
        // A carrier with a signal of a frequency that is no harmonic.
        "sffm(0 1 5k 2 130)",
    ];
    for source in sources {
        let circuit = netlist(&format!(
            "source\nv1 in 0 {source}\nv2 x in sin(0 1 1k)\nr1 x out 1k\nc1 out 0 100n\n\
             .tran 1u 1m\n.end"
        ));
        let (code, text) = refusal(periodic_state(&circuit.experiment, &Request::one_tone(1e3)));
        assert_eq!(code, "no-periodic-form", "{source}: {text}");
    }
}

#[test]
fn an_input_that_nobody_describes_is_refused() {
    let model = scape(&["component low
        inputs
            u = {0, 'V'};
        end
        variables
            v = {0, 'V'};
        end
        equations
            der(v) == (u*sin({2*pi*1000, '1/s'}*time) - v)/{1, 'ms'};
        end
    end"]);
    let model =
        model.with_input("u", InputFunction::continuous(Arc::new(|time| Ok((1e4 * time).sin()))));
    refuses(&model, &["`u`", "function of the program"]);
    let wave = |input: &str, frequency| Drive {
        input: input.into(),
        mean: 0.0,
        amplitude: 1.0,
        frequency,
        phase: 0.0,
    };
    let request = Request::one_tone(1e3);
    let (code, _) = refusal(periodic_state(&model, &request.clone().with_drive(wave("w", 1e3))));
    assert_eq!(code, "unknown-name");
    let (code, _) = refusal(periodic_state(&model, &request.clone().with_drive(wave("u", 900.0))));
    assert_eq!(code, "no-periodic-form");
    // A wave that is given takes the place of the function.
    let state = found(&model, &request.with_drive(wave("u", 1e3)));
    // cos sin = sin(2 a)/2, which has no mean.
    close(state.mean("v").unwrap(), 0.0, 1e-9);
    assert!(state.amplitude("v", [2, 0]).unwrap().abs() > 0.01);
}

#[test]
fn sources_that_repeat_agree_with_a_run_over_time() {
    let sources = [
        // The delay is over in the end.
        ("sin(0 1 1k 0.3m)", 5),
        // A pulse train with slopes needs many harmonics.
        ("pulse(0 1 0.1m 0.1m 0.1m 0.3m 1m)", 200),
        ("sffm(0 1 5k 2 1k)", 40),
    ];
    for (source, harmonics) in sources {
        let circuit = netlist(&format!(
            "source\nv1 in 0 {source}\nv2 x in sin(0 1 1k)\nr1 x out 1k\nc1 out 0 100n\n\
             .tran 1u 1m\n.end"
        ));
        let request = Request::one_tone(1e3).with_harmonics(harmonics);
        let state = found(&circuit.experiment, &request);
        let out = circuit.node("out");
        let run = settled(&circuit.experiment, &[out], 1e3, 30.0, &[0, 1, 2, 3]);
        for (k, own) in (0..).zip(&run[0]) {
            let state = state.amplitude(out, [k, 0]).unwrap();
            assert!((state - *own).abs() < 1e-5, "{source}, {k}: {state:?} and {own:?}");
        }
    }
}

#[test]
fn a_source_with_edges_and_few_harmonics_is_reported() {
    // Sampled at the times of 5 harmonics, the width of the pulse is a rough guess.
    let circuit = netlist(
        "pulses\nv1 in 0 pulse(0 1 0 1u 1u 0.2m 1m)\nr1 in out 1k\nc1 out 0 100n\n\
         .tran 1u 1m\n.end",
    );
    let few = found(&circuit.experiment, &Request::one_tone(1e3).with_harmonics(5));
    let codes: Vec<_> = few.warnings.iter().filter_map(|own| own.code.as_deref()).collect();
    assert!(codes.contains(&"few-harmonics"), "{few}");
    assert!((few.mean(circuit.node("out")).unwrap() - 0.201).abs() > 0.01);
}

#[test]
fn a_limit_is_no_obstacle() {
    let limit = "x = foundation.signal.nonlinear.saturation(lower = -0.5, upper = 0.5);";
    let model = signal(limit, "connect(s.y, x.u); connect(x.y, lag.u);");
    let state = found(&model, &Request::one_tone(1e3).with_harmonics(200));
    let run = settled(&model, &["lag.y"], 1e3, 30.0, &[1, 3]);
    for (k, own) in [1, 3].into_iter().zip(&run[0]) {
        let state = state.amplitude("lag.y", [k, 0]).unwrap();
        close((state - *own).abs(), 0.0, 1e-5);
    }
}

/// A source of 1 kHz with 100 Ohm at `a`, and a part between `a` and ground that adds to
/// the current of a resistor of 1 kOhm and a capacitor.
fn part(declarations: &str, body: &str) -> Experiment {
    verilog(&format!(
        "`include \"disciplines.vams\"
        `include \"constants.vams\"
        module top;
            electrical a, s, g; ground g;
            {declarations}
            analog begin
                V(s, g) <+ sin(2*`M_PI*1000*$abstime);
                I(s, a) <+ V(s, a)/100;
                I(a, g) <+ V(a, g)/1000 + ddt(1u*V(a, g));
                {body}
            end
        endmodule"
    ))
}

#[test]
fn verilog_a_that_does_not_fit_is_refused() {
    let cases = [
        ("", "I(a, g) <+ 1m*absdelay(V(a, g), 0.1m);", "a delay"),
        ("", "I(a, g) <+ 1m*slew(V(a, g), 1000, -1000);", "a limited rate"),
        ("", "I(a, g) <+ 1m*transition(V(a, g) > 0 ? 1 : 0, 0, 10u);", ""),
        ("real x;", "@(cross(V(a, g), 1)) x = $abstime; I(a, g) <+ x;", "`x`"),
        ("real x;", "@(timer(0, 0.3m)) x = 1 - x; I(a, g) <+ 1m*x;", "`x`"),
        ("integer k; real x;", "@(timer(0, 0.1m)) x = $random(k); I(a, g) <+ 1e-12*x;", ""),
        // It only grows.
        ("", "I(a, g) <+ 1m*tanh(100*$abstime)*$abstime;", "never repeats"),
        // A chirp and a decay.
        ("", "I(a, g) <+ 1m*sin(1e4*$abstime*$abstime);", "never repeats"),
        ("", "I(a, g) <+ 1m*exp(-$abstime/1m);", "never repeats"),
        // A wave whose frequency depends on a voltage.
        ("", "I(a, g) <+ 1m*sin(2*`M_PI*1000*(1 + V(a, g))*$abstime);", "never repeats"),
        // Two waves whose product has a frequency of its own are fine, but not these.
        ("", "I(a, g) <+ 1m*sin(2*`M_PI*1000.001*$abstime);", "no harmonic"),
    ];
    for (declarations, body, word) in cases {
        refuses(&part(declarations, body), &[word]);
    }
}

#[test]
fn a_phase_that_is_integrated_is_refused() {
    // It grows for ever, or jumps back.
    let model = part("", "I(a, g) <+ 1m*sin(idtmod(2000*`M_PI, 0, 2*`M_PI));");
    refuses(&model, &["`idtmod#1` begins anew"]);
    let model = part("", "I(a, g) <+ 1m*sin(idt(2000*`M_PI, 0));");
    let (code, _) = refusal(periodic_state(&model, &Request::one_tone(1e3)));
    assert_eq!(code, "no-periodic-state");
}

#[test]
fn verilog_a_that_fits_agrees_with_a_run_over_time() {
    let cases = [
        // The time is taken modulo a period.
        "I(a, g) <+ 1m*sin(2*`M_PI*1000*($abstime - floor(1000*$abstime)/1000));",
        // A condition that changes once.
        "if ($abstime > 0.35m) I(a, g) <+ 1m*V(a, g)*V(a, g); else I(a, g) <+ 0;",
        "I(a, g) <+ laplace_nd(V(a, g), '{1m}, '{1, 1e-4});",
        // Noise is no source in a run over time.
        "I(a, g) <+ white_noise(1e-20, \"hot\") + flicker_noise(1e-18, 1);",
        "I(a, g) <+ 1e-9*(limexp(V(a, g)/0.1) - 1);",
    ];
    for body in cases {
        let model = part("", body);
        let state = found(&model, &Request::one_tone(1e3).with_harmonics(40));
        let run = settled(&model, &["a.V"], 1e3, 30.0, &[0, 1, 2]);
        for (k, own) in (0..).zip(&run[0]) {
            let state = state.amplitude("a.V", [k, 0]).unwrap();
            assert!((state - *own).abs() < 1e-6, "{body}, {k}: {state:?} and {own:?}");
        }
    }
}
