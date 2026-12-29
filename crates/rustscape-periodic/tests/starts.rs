//! What a model does only at the start or the end of a run belongs to its periodic state
//! too, and what the state cannot know of is said.

mod common;

use common::{close, found, good, netlist, scape, settled, show, verilog};
use rustscape_analysis::Experiment;
use rustscape_periodic::Request;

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
fn what_is_set_at_the_start_is_that_of_a_run_over_time() {
    let starts = [
        // An operating point of its own would set 5.
        "@(initial_step) if (analysis(\"dc\")) k = 5; else k = 1;",
        "@(initial_step(\"tran\")) k = 5;",
        "@(initial_step(\"dc\")) k = 5;",
        "@(initial_step) k = 5 + V(s, g);",
    ];
    for start in starts {
        let model = part("real k;", &format!("{start} I(a, g) <+ 1m*k*V(a, g);"));
        let state = found(&model, &Request::one_tone(1e3));
        let run = settled(&model, &["a.V"], 1e3, 20.0, &[1]);
        let own = state.amplitude("a.V", [1, 0]).unwrap();
        close((own - run[0][0]).abs(), 0.0, 1e-7);
        // The run that begins in the state has to know the value as well.
        let followed = good(state.follow(&model, 3));
        assert!(followed.last.value < 1e-6, "{start}: {followed:?}");
    }
}

#[test]
fn a_model_that_ends_the_run_is_reported() {
    for end in ["@(cross(V(a, g) - 0.05, 1)) $finish;", "if (V(a, g) > 0.05) $fatal(1, \"high\");"]
    {
        let model = part("", end);
        let state = found(&model, &Request::one_tone(1e3));
        let is_said = state.warnings.iter().any(|own| own.message.contains("can end a run"));
        assert!(is_said, "{end}: {state}");
        let errors = state.follow(&model, 3).unwrap_err();
        assert_eq!(errors[0].code.as_deref(), Some("stopped-by-model"), "{}", show(&errors));
    }
    // What happens only at the start is over.
    let model = part("", "@(initial_step) if (V(a, g) > 5) $fatal(1, \"high\");");
    let state = found(&model, &Request::one_tone(1e3));
    assert!(state.warnings.is_empty(), "{state}");
}

#[test]
fn a_rate_of_a_rate_has_a_size_that_fits() {
    // The tolerances of Verilog-A say nothing about the size of what `ddt` gives.
    for part_of in ["1e-10*ddt(ddt(V(a, g)))", "1e-10*ddt(ddt(V(a, g))) + 1m*V(a, g)*V(a, g)"] {
        let model = part("", &format!("I(a, g) <+ {part_of};"));
        let state = found(&model, &Request::one_tone(1e3).with_harmonics(20));
        let run = settled(&model, &["a.V"], 1e3, 30.0, &[0, 1, 2]);
        for (k, own) in (0..).zip(&run[0]) {
            close((state.amplitude("a.V", [k, 0]).unwrap() - *own).abs(), 0.0, 1e-7);
        }
    }
}

#[test]
fn a_distance_from_a_moment_grows_only_after_it() {
    let model = scape(&["component late
        variables
            x = {0, 'V'};
        end
        equations
            {1, 's'}*der(x) == {1, 'V'}*cos(2*pi*abs(time/{1, 's'} - 5.2)) - x;
        end
    end"]);
    let state = found(&model, &Request::one_tone(1.0).with_harmonics(3));
    let run = settled(&model, &["x"], 1.0, 30.0, &[1]);
    close((state.amplitude("x", [1, 0]).unwrap() - run[0][0]).abs(), 0.0, 1e-7);
    assert!(state.follow(&model, 1).is_err());
}

#[test]
fn harmonics_at_the_edge_of_one_of_two_tones_are_judged() {
    // Four harmonics of the pulses are few, although their order is far from the highest.
    let circuit = netlist(
        "pulses\nv1 a 0 sin(0 1 10k)\nv2 s a pulse(0 1 0 0.2m 0.2m 0.3m 1m)\nr1 s b 1k\n\
         d1 b 0 dio\nc1 b 0 10n\n.model dio d(is=1e-13 rs=1 cjo=10p)\n.tran 1u 1m\n.end",
    );
    let mut request = Request::two_tones(10e3, 1e3);
    request.tones[0].harmonics = 12;
    request.tones[1].harmonics = 4;
    request.order = 16;
    let state = found(&circuit.experiment, &request);
    assert!(state.accuracy.highest.value > 0.01, "{state}");
    assert!(state.warnings.iter().any(|own| own.message.contains("highest")), "{state}");
}
