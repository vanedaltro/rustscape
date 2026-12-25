//! Ways to write equations that must lead to the same amplitudes.

use std::f64::consts::PI;

use rustscape::session::{CompileOptions, Options};

use crate::bench::{Both, build, close, compiled, phasor, run};

/// A resistor and an inductor at a source of one phase.
fn fed(source: &str, control: &str, link: &str) -> String {
    format!(
        "components
           s = {source};
           r = resistor(R = {{2, 'Ohm'}});
           l = inductor(l = {{10, 'mH'}}, r = {{0, 'Ohm'}}, g = {{0, '1/Ohm'}});
           {control}
         end
         connections
           connect(s.p, r.p);
           connect(r.n, l.p);
           connect(l.n, s.n, *);
           {link}
         end"
    )
}

/// A source whose text has more variables and other equations.
fn source(variables: &str, equations: &str) -> String {
    format!(
        "component own < foundation.electrical.branch
           parameters
             f = {{50, 'Hz'}};
           end
           variables
             {variables}
           end
           equations
             {equations}
           end
         end"
    )
}

#[test]
fn an_angle_can_be_written_in_many_ways() {
    let forms = [
        ("th = 0;", "th == 2*pi*f*time; v == {20, 'V'}*sin(th);"),
        ("th = 0;", "th == 2*pi*f*time + 1; v == {20, 'V'}*cos(mod(th, 2*pi));"),
        ("th = 0;", "th == -2*pi*f*time; v == {20, 'V'}*(sin(th + 0.3) - 0.5*cos(0.2 - th));"),
        (
            "th = {value = 0.4, priority = priority.high};",
            "der(th) == 2*pi*f; v == {20, 'V'}*sin(th);",
        ),
        ("a = 0; b = 0;", "a == pi*f*time; b == a + 0.1; v == {20, 'V'}*sin(a + b);"),
        ("a = 0;", "a == sin(2*pi*f*time)^2; v == {10, 'V'}*sin(2*pi*f*time)*(1 + 0*a);"),
    ];
    for (variables, equations) in forms {
        let own = source(variables, equations);
        let model = build(&fed("own", "", ""), &[("own", &own)]);
        let both = Both::new(&model, 50.0, &[], 0.05);
        both.same_waves(&["s.v", "l.i", "l.v"], 0.0, 1e-4);
    }
}

#[test]
fn a_frequency_near_the_nominal_one_is_a_phase_that_drifts() {
    let model = build(&fed("ac_voltage(frequency = {50.5, 'Hz'})", "", ""), &[]);
    let both = Both::new(&model, 50.0, &[], 0.3);
    both.same_waves(&["l.i"], 0.0, 1e-4);
    let results = both.phasor.results();
    let phase = |time: f64| {
        let row = results.times().unwrap().partition_point(|own| *own < time);
        (results.times().unwrap()[row], results.phase("s.v").unwrap()[row])
    };
    let (a, b) = (phase(0.1), phase(0.2));
    close(b.1 - a.1, PI * (b.0 - a.0), 1e-6);
}

#[test]
fn an_angle_that_a_control_determines_is_named() {
    // The frequency falls with a signal, as in an inverter with a droop.
    let own = "component own < foundation.electrical.branch
           inputs
             u = {0, 'V'};
           end
           variables
             th = {value = 0, priority = priority.high};
             w = {0, 'rad/s'};
           end
           equations
             w == {100*pi, 'rad/s'} - u*{4, 'rad/(s*V)'};
             der(th) == w/3;
             v == {20, 'V'}*(1 - 0.1*u/{1, 'V'})*sin(3*th);
           end
         end";
    let text = fed("own", "k = step(at = {33, 'ms'});", "connect(k.y, s.u);");
    let both = Both::new(&build(&text, &[("own", own)]), 50.0, &["s.th"], 0.1);
    both.same_waves(&["s.v", "l.i", "s.th"], 0.0, 1e-4);
}

#[test]
fn a_resistance_that_a_signal_changes_carries_an_amplitude() {
    let text = "components
           s = ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
           r = variable_resistor;
           k = ramp_of_resistance;
         end
         connections
           connect(s.p, r.p);
           connect(r.n, s.n, *);
           connect(k.y, r.R);
         end";
    let ramp = "component ramp_of_resistance
           outputs
             y = {0, 'Ohm'};
           end
           equations
             y == {5, 'Ohm'} + time*{50, 'Ohm/s'};
           end
         end";
    let both = Both::new(&build(text, &[("ramp_of_resistance", ramp)]), 50.0, &[], 0.1);
    both.same_waves(&["r.i"], 0.0, 1e-4);
    close(*both.phasor.results().amplitude("r.i", None).unwrap().last().unwrap(), 10.0, 1e-6);
}

#[test]
fn windings_couple_amplitudes() {
    let text = "components
           s = ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
           t = mutual_inductor(l1 = {100, 'mH'}, l2 = {25, 'mH'}, k = 0.95);
           u = ideal_transformer;
           a = resistor(R = {1, 'Ohm'});
           b = resistor(R = {4, 'Ohm'});
           c = capacitor(c = {200, 'uF'});
         end
         connections
           connect(s.p, a.p);
           connect(a.n, t.p1);
           connect(t.p2, u.p1);
           connect(u.p2, b.p, c.p);
           connect(s.n, t.n1, t.n2, u.n1, u.n2, b.n, c.n, *);
         end";
    let both = Both::new(&build(text, &[]), 50.0, &[], 0.1);
    both.same_waves(&["a.i", "b.v", "c.i"], 0.001, 1e-3);
}

#[test]
fn a_chart_of_modes_switches_amplitudes() {
    let part = "component contactor < foundation.electrical.branch
           inputs
             u = {0, 'V'};
           end
           modecharts
             main = modechart
               modes
                 mode open
                   equations
                     i == {1e-6, '1/Ohm'}*v;
                   end
                 end
                 mode closed
                   equations
                     v == {0.01, 'Ohm'}*i;
                   end
                 end
               end
               transitions
                 open -> closed : u > {0.5, 'V'};
               end
             end
           end
         end";
    let text = "components
           s = ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
           x = contactor;
           r = resistor(R = {10, 'Ohm'});
           l = inductor(l = {10, 'mH'}, r = {0, 'Ohm'}, g = {1e-3, '1/Ohm'});
           k = step(at = {33, 'ms'});
         end
         connections
           connect(s.p, x.p);
           connect(x.n, r.p);
           connect(r.n, l.p);
           connect(l.n, s.n, *);
           connect(k.y, x.u);
         end";
    let both = Both::new(&build(text, &[("contactor", part)]), 50.0, &[], 0.1);
    both.same_waves(&["l.i", "x.v"], 0.0, 1e-3);
}

#[test]
fn a_loss_heats_with_its_mean() {
    // The resistance grows with the temperature that the current causes.
    let part = "component heater < foundation.electrical.branch
           variables
             T = {value = {300, 'K'}, priority = priority.high};
             P = {0, 'W'};
           end
           equations
             v == i*{10, 'Ohm'}*(1 + (T - {300, 'K'})*{0.004, '1/K'});
             P == v*i;
             {20, 'J/K'}*der(T) == P - (T - {300, 'K'})*{2, 'W/K'};
           end
         end";
    let text = "components
           s = ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
           x = heater;
         end
         connections
           connect(s.p, x.p);
           connect(x.n, s.n, *);
         end";
    let model = build(text, &[("heater", part)]);
    let both = Both::new(&model, 50.0, &[], 1.0);
    // Without the ripple, which is small beside the change.
    both.same_waves(&["x.T"], 0.0, 1e-3);
    both.same_waves(&["x.i"], 0.0, 1e-2);
    // At rest, (T - 300) 2 = 500/(1 + 0.004 (T - 300)).
    let run = run(&compiled(&model, &phasor(50.0, &[])), &Options::until(200.0));
    let warm = run.value("x.T", Some("K")).unwrap() - 300.0;
    close(warm, (-1.0 + f64::sqrt(1.0 + 4.0 * 0.004 * 250.0)) / 0.008, 1e-3);
    let steps = run.summary().work.steps;
    assert!(steps < 1000, "{steps} steps for 10000 periods");
}

#[test]
fn a_pulsating_power_in_a_function_gives_a_warning() {
    let part = "component meter < foundation.electrical.branch
           outputs
             y = 0;
           end
           equations
             i == v*{0.1, '1/Ohm'};
             y == sqrt(1 + v*i/{1, 'W'});
           end
         end";
    let text = fed("ac_voltage", "x = meter;", "connect(s.p, x.p); connect(s.n, x.n);");
    let model = compiled(&build(&text, &[("meter", part)]), &phasor(50.0, &[]));
    let run = run(&model, &Options::until(0.1));
    let text = format!("{:?}", run.warnings());
    assert!(text.contains("pulsates with twice the frequency"), "{text}");
    close(run.value("x.y", None).unwrap(), f64::sqrt(6.0), 1e-9);

    // The same function of the power of balanced phases needs none.
    let part = "component balanced
           nodes
             a = foundation.electrical.three_phase;
           end
           variables
             I = {[0, 0, 0], 'A'};
             y = 0;
           end
           branches
             I : a.I -> *;
           end
           equations
             I == a.V*{0.1, '1/Ohm'};
             y == sqrt(1 + sum(a.V.*I)/{1, 'W'});
           end
         end";
    let text = "components
           s = three_phase_voltage(amp = {10, 'V'}, frequency = {50, 'Hz'});
           x = balanced;
         end
         connections
           connect(s.n, *);
           connect(s.p, x.a);
         end";
    let model = compiled(&build(text, &[("balanced", part)]), &phasor(50.0, &[]));
    let run = crate::bench::run(&model, &Options::until(0.1));
    assert!(run.warnings().is_empty(), "{:?}", run.warnings());
    close(run.value("x.y", None).unwrap(), 4.0, 1e-9);
}

/// The warnings about pulsations in a component with a wave `e` of size two.
fn pulsations(variables: &str, equations: &str) -> Vec<String> {
    let text = format!(
        "variables
           e = 0;
           p = 0;
           {variables}
         end
         equations
           e == 2*sin(2*pi*{{50, 'Hz'}}*time);
           p == e^2;
           {equations}
         end"
    );
    let run = run(&compiled(&build(&text, &[]), &phasor(50.0, &[])), &Options::until(0.1));
    run.warnings().iter().map(ToString::to_string).collect()
}

#[test]
fn a_variable_that_pulsates_gives_a_warning_where_it_matters() {
    // By hand: e^2 = 2 - 2 cos(2 w t), so e^3 has the amplitude 6 and not the
    // 4 that follows from the mean, and p > 3 holds in a third of the time.
    let state = "w = {value = 2, priority = priority.high}; z = 0;";
    let cases = [
        ("z = 0;", "z == p*e;"),
        ("z = 0;", "z == sqrt(1 + p);"),
        ("z = 0;", "z == if p > 3, 1 else 0 end;"),
        ("q = 0; z = 0;", "-2*q == 1 - p; z == q*e;"),
        ("a = 0; b = 0; z = 0;", "a + b == p; a - 2*b == 1; z == a*e;"),
        ("u = 0; r = 0; z = 0;", "u == 3 + sin(time/{1, 's'}); r*u == p; z == r*e;"),
        // The filter leaves w = 2 - 2 cos(2 w t - b)/1.18.
        (state, "{1, 'ms'}*der(w) == p - w; z == w*e;"),
        (state, "{10, 's'}*der(w) == p - w; z == if der(w) > {0.1, '1/s'}, 1 else 0 end;"),
    ];
    for (variables, equations) in cases {
        let found = pulsations(variables, equations);
        assert_eq!(found.len(), 1, "{equations}: {found:?}");
        assert!(found[0].contains("pulsates with twice the frequency"), "{}", found[0]);
        assert!(!found[0].contains("quiet"), "{}", found[0]);
    }
}

#[test]
fn a_pulsation_that_does_not_matter_gives_no_warning() {
    let state = "w = {value = 2, priority = priority.high}; z = 0;";
    let cases = [
        // Only added up.
        ("z = 0;", "z == 3*p + 1;"),
        // Smoothed by a large inertia.
        (state, "{10, 's'}*der(w) == p - w; z == w*e;"),
        // The sine and the cosine complete each other.
        (
            "c = 0; q = 0; s = 0; z = 0;",
            "c == 2*cos(2*pi*{50, 'Hz'}*time); q == c^2; s == p + q; z == s*e + sqrt(s);",
        ),
    ];
    for (variables, equations) in cases {
        let found = pulsations(variables, equations);
        assert!(found.is_empty(), "{equations}: {found:?}");
    }
}

#[test]
fn a_pulsation_of_unknown_size_gives_a_warning() {
    let found =
        pulsations("a = 0; b = 0; z = 0;", "a + b == p; a - b*(1 + time/{1, 's'}) == 1; z == a*e;");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("may pulsate with twice"), "{}", found[0]);
}

#[test]
fn a_check_of_a_wave_is_left_out_with_a_warning() {
    let own = source("", "assert(v < {5, 'V'}, 'too high'); v == {20, 'V'}*sin(2*pi*f*time);");
    let model = build(&fed("own", "", ""), &[("own", &own)]);
    assert!(run_result(&model, &CompileOptions::default()).is_err());
    let warnings = run_result(&model, &phasor(50.0, &[])).unwrap();
    assert!(warnings.contains("phasor-unchecked") && warnings.contains("`s`"), "{warnings}");
}

fn run_result(
    model: &rustscape::session::Model,
    options: &CompileOptions,
) -> Result<String, String> {
    let compiled = compiled(model, options);
    let mut run = compiled.simulate(&Options::until(0.05)).unwrap();
    run.run().map_err(|error| error.to_string())?;
    Ok(format!("{:?}", run.warnings()))
}

#[test]
fn a_start_value_is_that_of_the_wave() {
    let own = "component coil < foundation.electrical.branch
           variables
             i_L = {value = {3, 'A'}, priority = priority.high};
           end
           equations
             i == i_L;
             v == {10, 'mH'}*der(i_L);
           end
         end";
    let text = fed("ac_voltage", "x = coil;", "")
        .replace("connect(l.n, s.n, *);", "connect(l.n, x.p); connect(x.n, s.n, *);")
        .replace(
            "l = inductor(l = {10, 'mH'}, r = {0, 'Ohm'}, g = {0, '1/Ohm'});",
            "l = resistor;",
        );
    let both = Both::new(&build(&text, &[("coil", own)]), 50.0, &[], 0.05);
    both.same_waves(&["x.i"], 0.0, 1e-4);
}

#[test]
fn the_operating_point_is_the_steady_state() {
    let model = build(&fed("ac_voltage(amp = {20, 'V'})", "", ""), &[]);
    let run = compiled(&model, &phasor(50.0, &[])).simulate(&Options::until(1.0)).unwrap();
    let point = run.operating_point().unwrap();
    let value = |name: &str| point.simulation.value(name, None).unwrap();
    let size = f64::hypot(value("l.i.re"), value("l.i.im"));
    close(size, 20.0 / f64::hypot(2.0, PI), 1e-6);
}
