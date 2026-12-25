//! Machines whose rotor turns with the network.

use std::f64::consts::PI;

use rustscape::session::Options;

use crate::bench::{Both, build, close, compiled, phasor, run};

/// A synchronous machine with a constant field and a rotor frame whose
/// transformation keeps the power. It drives its own inertia.
const SYNCHRONOUS: (&str, &str) = (
    "machine",
    "component machine
       parameters
         R = {0.05, 'Ohm'};
         Ld = {4, 'mH'};
         Lq = {3, 'mH'};
         flux = {1.5, 'Wb'};
         J = {0.5, 'kg*m^2'};
         D = {2, 'N*m*s/rad'};
         w0 = {100*pi, 'rad/s'};
         start = {-pi, 'rad'};
       end
       inputs
         Tm = {0, 'N*m'};
       end
       nodes
         p = foundation.electrical.three_phase;
       end
       variables
         I = {[0, 0, 0], 'A'};
         id = {value = {0, 'A'}, priority = priority.high};
         iq = {value = {0, 'A'}, priority = priority.high};
         theta = {value = start, priority = priority.high};
         w = {value = w0, priority = priority.high};
         torque = {0, 'N*m'};
         vd = {0, 'V'};
         vq = {0, 'V'};
       end
       branches
         I : p.I -> *;
       end
       equations
         let
           a = theta - [0, 2*pi/3, 4*pi/3];
           c = sqrt(2/3)*cos(a);
           s = -sqrt(2/3)*sin(a);
         in
           vd == sum(c.*p.V);
           vq == sum(s.*p.V);
           I == c*id + s*iq;
         end
         vd == R*id + Ld*der(id) - w*Lq*iq;
         vq == R*iq + Lq*der(iq) + w*(Ld*id + flux);
         torque == flux*iq + (Ld - Lq)*id*iq;
         J*der(w) == Tm + torque - D*(w - w0);
         der(theta) == w;
       end
     end",
);

const GRID: &str = "components
    s = three_phase_voltage(amp = {400, 'V'}, frequency = {50, 'Hz'});
    line = line3(R = {0.1, 'Ohm'}, L = {1, 'mH'});
    m = machine;
    torque = torque_step;
    MORE
  end
  connections
    connect(s.n, *);
    connect(s.p, line.a);
    connect(line.b, m.p);
    connect(torque.y, m.Tm);
    LINKS
  end";

const TORQUE: (&str, &str) = (
    "torque_step",
    "component torque_step
       outputs
         y = {0, 'N*m'};
       end
       equations
         if time > {0.1, 's'}
           y == {100, 'N*m'};
         else
           y == {0, 'N*m'};
         end
       end
     end",
);

fn grid(more: &str, links: &str) -> String {
    GRID.replace("MORE", more).replace("LINKS", links)
}

#[test]
fn a_synchronous_machine_swings_in_the_same_way() {
    let model = build(&grid("", ""), &[SYNCHRONOUS, TORQUE]);
    let both = Both::new(&model, 50.0, &["m.theta"], 0.3);
    both.same_waves(&["m.w", "m.torque", "m.id", "m.iq"], 0.0, 1e-3);
    both.same_waves(&["m.I(1)", "line.I(2)", "m.theta"], 0.0, 1e-3);
    // It turns with the network, so its lead stays small.
    let lead = both.phasor.value("m.theta.offset", None).unwrap();
    assert!((lead + PI).abs() < 0.6, "{lead}");
}

#[test]
fn a_fault_near_a_machine_gives_the_same_swing() {
    let more = "fault = fault3(R = {[0.02, 0.02, 0.02], 'Ohm'});
                signal = pulse_signal;";
    let pulse = "component pulse_signal
           outputs
             y = {0, 'V'};
           end
           equations
             if time > {0.15, 's'} && time < {0.2, 's'}
               y == {1, 'V'};
             else
               y == {0, 'V'};
             end
           end
         end";
    let links = "connect(line.b, fault.a); connect(signal.y, fault.u);";
    let parts = [SYNCHRONOUS, TORQUE, ("pulse_signal", pulse)];
    let both = Both::new(&build(&grid(more, links), &parts), 50.0, &["m.theta"], 0.4);
    both.same_waves(&["m.w", "m.torque", "m.I(1)", "fault.I(3)"], 0.0, 1e-3);
    assert!(both.phasor.warnings().is_empty(), "{:?}", both.phasor.warnings());

    // With one phase alone, currents in the frame of the rotor pulsate, which
    // the amplitudes in the stator miss. This must not pass in silence.
    let more = more.replace("[0.02, 0.02, 0.02]", "[0.02, 1e5, 1e5]");
    let model = compiled(&build(&grid(&more, links), &parts), &phasor(50.0, &["m.theta"]));
    let run = run(&model, &Options::until(0.2));
    let text: String = run.warnings().iter().map(ToString::to_string).collect();
    assert!(text.contains("pulsates with twice the frequency"), "{text}");
    assert!(text.contains("in `m`") && text.contains("at 0.15"), "{text}");
}

#[test]
fn an_angle_that_was_not_named_is_pointed_out() {
    let model = build(&grid("", ""), &[SYNCHRONOUS, TORQUE]);
    let compiled = model.compile(&phasor(50.0, &[]));
    let text = match compiled {
        Ok(model) => format!("{:?}", model.inner().model().warnings),
        Err(error) => error.to_string(),
    };
    assert!(text.contains("m.theta") && text.contains("rotating"), "{text}");
}

/// An induction machine with a short-circuited rotor in the frame of the
/// stator, so that no angle occurs.
const INDUCTION: (&str, &str) = (
    "induction",
    "component induction
       parameters
         Rs = {0.5, 'Ohm'};
         Rr = {0.4, 'Ohm'};
         Ls = {72, 'mH'};
         Lr = {72, 'mH'};
         M = {69, 'mH'};
         J = {0.05, 'kg*m^2'};
         load = {10, 'N*m'};
       end
       nodes
         p = foundation.electrical.three_phase;
       end
       variables
         I = {[0, 0, 0], 'A'};
         ia = {value = {0, 'A'}, priority = priority.high};
         ib = {value = {0, 'A'}, priority = priority.high};
         ra = {value = {0, 'A'}, priority = priority.high};
         rb = {value = {0, 'A'}, priority = priority.high};
         w = {value = {300, 'rad/s'}, priority = priority.high};
         torque = {0, 'N*m'};
       end
       branches
         I : p.I -> *;
       end
       equations
         I == sqrt(2/3)*(ia*[1, -0.5, -0.5] + ib*[0, sqrt(3)/2, -sqrt(3)/2]);
         sqrt(2/3)*sum([1, -0.5, -0.5].*p.V) == Rs*ia + Ls*der(ia) + M*der(ra);
         sqrt(2/3)*sum([0, sqrt(3)/2, -sqrt(3)/2].*p.V) == Rs*ib + Ls*der(ib) + M*der(rb);
         {0, 'V'} == Rr*ra + Lr*der(ra) + M*der(ia) + w*(Lr*rb + M*ib);
         {0, 'V'} == Rr*rb + Lr*der(rb) + M*der(ib) - w*(Lr*ra + M*ia);
         torque == M*(ib*ra - ia*rb);
         J*der(w) == torque - load;
       end
     end",
);

#[test]
fn an_induction_machine_needs_no_angle() {
    let text = "components
           s = three_phase_voltage(amp = {325, 'V'}, frequency = {50, 'Hz'});
           m = induction;
         end
         connections
           connect(s.n, *);
           connect(s.p, m.p);
         end";
    let model = build(text, &[INDUCTION]);
    let both = Both::new(&model, 50.0, &[], 0.5);
    both.same_waves(&["m.w", "m.torque", "m.I(1)", "m.ra"], 0.0, 1e-3);

    // The steady torque of the equivalent circuit at the slip that it reached.
    let run = run(&compiled(&model, &phasor(50.0, &[])), &Options::until(3.0));
    let (w, line) = (100.0 * PI, run.value("m.w", None).unwrap());
    let slip = (w - line) / w;
    let rotor = (0.4 / slip, w * 0.003);
    let magnetic = w * 0.069;
    // Stator behind the magnetising branch, as complex numbers.
    let below = rotor.0.powi(2) + (rotor.1 + magnetic).powi(2);
    let parallel = (
        magnetic * magnetic * rotor.0 / below,
        magnetic * (rotor.0.powi(2) + rotor.1 * (rotor.1 + magnetic)) / below,
    );
    let current = 325.0 / f64::hypot(0.5 + parallel.0, w * 0.003 + parallel.1);
    close(1.5 * current * current * parallel.0 / w, 10.0, 0.01);
    close(*run.results().amplitude("m.I(1)", None).unwrap().last().unwrap(), current, 1e-3);
}
