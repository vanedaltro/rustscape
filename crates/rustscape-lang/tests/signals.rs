//! Units of signals: connections without units, parameters that take any unit,
//! and loops of components that leave their units open.

mod support;

use rustscape_ir::{Model, Severity};
use support::models::{close, error_of, errors_of, model_of, project, started, text};

const PLAIN: &str = "component plain
  inputs
    u = 0;
  end
  outputs
    y = 0;
  end
  equations
    y == u;
  end
end";

const PAIR: &str = "component pair
  inputs
    u = [0, 0];
  end
  outputs
    y = [0, 0];
  end
  equations
    y == u;
  end
end";

const LEVEL: &str = "component level
  parameters (Unit = any)
    c = 1;
  end
  outputs
    y;
  end
  equations
    y == c;
  end
end";

const GAIN: &str = "component gain
  parameters (Unit = any)
    K = 1;
  end
  inputs
    u;
  end
  outputs
    y;
  end
  equations
    y == K*u;
  end
end";

const SUBTRACT: &str = "component subtract
  inputs
    a; b;
  end
  outputs
    y;
  end
  equations
    y == a - b;
  end
end";

const LAG: &str = "component lag
  parameters
    T = {1, 's'};
    start = 0*unit(u);
  end
  inputs
    u;
  end
  outputs
    y;
  end
  variables
    x = {value = start, priority = priority.high};
  end
  equations
    T*der(x) == u - x;
    y == x;
  end
end";

/// A component `top` with these sections, and all parts of this file.
fn files(sections: &str) -> Vec<(String, String)> {
    let parts = [
        ("plain.scape", PLAIN),
        ("pair.scape", PAIR),
        ("level.scape", LEVEL),
        ("gain.scape", GAIN),
        ("subtract.scape", SUBTRACT),
        ("lag.scape", LAG),
    ];
    let mut files: Vec<_> = parts.map(|(path, text)| (path.to_owned(), text.to_owned())).into();
    files.push(("top.scape".to_owned(), format!("component top\n{sections}\nend\n")));
    files
}

fn borrowed(files: &[(String, String)]) -> Vec<(&str, &str)> {
    files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect()
}

#[track_caller]
fn top(sections: &str) -> Model {
    let files = files(sections);
    let messages = project(&borrowed(&files)).check();
    let errors: Vec<_> = messages.into_iter().filter(|m| m.severity == Severity::Error).collect();
    assert!(errors.is_empty(), "{}", text(&errors));
    model_of(&borrowed(&files), "top", &[])
}

#[track_caller]
fn error(code: &str, sections: &str) -> String {
    error_of(code, &borrowed(&files(sections)), "top", &[])
}

fn unit(model: &Model, name: &str) -> String {
    let id = model.variable(name).unwrap_or_else(|| panic!("no `{name}`"));
    model.variables[id.index()].unit.to_string()
}

#[track_caller]
fn value(model: &Model, name: &str) -> f64 {
    started(model).value(name).unwrap()
}

#[test]
fn a_plain_input_takes_numbers_without_conversion() {
    for (given, received) in [
        ("{3, 'V'}", 3.0),
        ("{3, 'km'}", 3.0),
        ("{3, 'mA'}", 3.0),
        ("{20, 'degC'}", 20.0),
        // Angles and percentages are numbers, so they are converted.
        ("{180, 'deg'}", std::f64::consts::PI),
    ] {
        let model = top(&format!(
            "components
               a = level(c = {given}); b = plain;
             end
             connections
               connect(a.y, b.u);
             end"
        ));
        close(value(&model, "b.y"), received, 1e-12);
        assert!(model.warnings.is_empty(), "{}", text(&model.warnings));
    }
}

#[test]
fn a_plain_signal_gets_the_unit_of_its_target() {
    let model = top("components
                       a = level(c = 5);
                     end
                     outputs
                       y = {0, 'mV'}; T = {0, 'degC'};
                     end
                     connections
                       connect(a.y, y, T);
                     end");
    close(value(&model, "y"), 5e-3, 1e-15);
    close(value(&model, "T"), 278.15, 1e-12);
    // Units that are there must fit.
    let message = error(
        "unit-mismatch",
        "components
           a = level(c = {5, 's'});
         end
         outputs
           y = {0, 'mV'};
         end
         connections
           connect(a.y, y);
         end",
    );
    assert!(message.contains("cannot connect a signal in `s` to one in `mV`"), "{message}");
}

#[test]
fn joined_signals_with_different_units_need_a_plain_target() {
    let join = |units: [&str; 2], target: &str| {
        format!(
            "components
               a = level(c = {{1, '{}'}}); b = level(c = {{2, '{}'}}); {target}
             end
             connections
               connect([a.y, b.y], t.u);
             end",
            units[0], units[1]
        )
    };
    let model = top(&join(["m", "s"], "t = pair;"));
    close(value(&model, "t.y(1)"), 1.0, 0.0);
    close(value(&model, "t.y(2)"), 2.0, 0.0);
    assert!(model.warnings.is_empty(), "{}", text(&model.warnings));

    // Here a conversion would have been possible.
    let model = top(&join(["km", "mm"], "t = pair;"));
    close(value(&model, "t.y(1)"), 1.0, 0.0);
    close(value(&model, "t.y(2)"), 2.0, 0.0);
    assert_eq!(model.warnings.len(), 1, "{}", text(&model.warnings));
    let warning = model.warnings[0].to_string();
    assert!(warning.contains("not converted") && warning.contains("`km`, `mm`"), "{warning}");
    assert_eq!(model.warnings[0].severity, Severity::Warning);

    let model = top(&join(["km", "mm"], "t = gain;"));
    close(value(&model, "t.y(2)"), 2e-3, 1e-15);
    let found = errors_of(&borrowed(&files(&join(["m", "s"], "t = gain;"))), "top", &[]);
    assert!(found.iter().any(|error| error.starts_with("unit-mismatch")), "{found:?}");
}

#[test]
fn two_sources_are_named() {
    let parts = "components
                   a = level; b = level; c = plain;
                 end
                 connections";
    let message = error(
        "conflicting-sources",
        &format!("{parts}\n connect(a.y, c.u); connect(b.y, c.u); end"),
    );
    assert!(message.contains("`c.u` has two sources: `a.y` and `b.y`"), "{message}");
    let message = error("conflicting-sources", &format!("{parts}\n connect(a.y, b.y, c.u); end"));
    assert!(message.contains("`c.u` has two sources: `a.y` and `b.y`"), "{message}");
}

#[test]
fn a_parameter_can_take_any_unit() {
    let sections = "components
                      s = level(c = {1, 'V'}); g = gain(K = {2, 'A/V'}); h = gain(K = {3, 'mA/V'});
                    end
                    connections
                      connect(s.y, g.u, h.u);
                    end";
    let model = top(sections);
    assert_eq!(unit(&model, "g.y"), "A");
    close(value(&model, "g.y"), 2.0, 1e-15);
    close(value(&model, "h.y"), 3e-3, 1e-15);
    // From outside, and as a new default.
    let twice = "component twice < gain(K = {2, 'Ohm'})\nend";
    let mut all = files(sections);
    all.push(("twice.scape".to_owned(), twice.to_owned()));
    let model = model_of(&borrowed(&all), "twice", &[("K", "4 kOhm")]);
    assert_eq!(unit(&model, "u"), "1");
}

#[test]
fn only_marked_parameters_take_any_unit() {
    let text = GAIN.replace(" (Unit = any)", "");
    let files = [("gain.scape", text.as_str())];
    let message = error_of("unit-mismatch", &files, "gain", &[("K", "4 kOhm")]);
    assert!(message.contains("cannot set `K`"), "{message}");
    let text = GAIN.replace("= any", "= some");
    let message = error_of("invalid-attribute", &[("gain.scape", text.as_str())], "gain", &[]);
    assert!(message.contains("`any`"), "{message}");
    let message = error_of("scape-only", &[("gain.ssc", GAIN)], "gain", &[]);
    assert!(message.contains("`.ssc`"), "{message}");
    let old = "component old\n parameters\n x = 2*unit({3, 'V'});\n end\nend";
    let message = error_of("scape-only", &[("old.ssc", old)], "old", &[]);
    assert!(message.contains("`unit`"), "{message}");
}

#[test]
fn unit_is_known_before_the_run() {
    let model = top("parameters
                       R = {4, 'kOhm'}; same = 3*unit(R); T = {20, 'degC'};
                     end
                     outputs
                       y = {0, 'Ohm'}; warm = {0, 'K'}; still = {0, 'V'};
                     end
                     components
                       s = level(c = {7, 'V'}); l = lag(start = {2, 'V'}); m = lag;
                     end
                     connections
                       connect(s.y, l.u, m.u);
                     end
                     equations
                       y == same; warm == 5*unit(T); still == m.y;
                     end");
    close(value(&model, "y"), 3000.0, 1e-9);
    close(value(&model, "warm"), 5.0, 1e-12);
    close(value(&model, "l.y"), 2.0, 1e-12);
    close(value(&model, "still"), 0.0, 1e-12);
    assert_eq!(unit(&model, "l.x"), "V");
    let adjustable = model.parameters.iter().any(|parameter| parameter.name == "R");
    assert!(adjustable, "the value of R does not matter to `unit`");
}

/// A controller and a plant that leave their units open, in every order.
#[test]
fn units_go_round_a_loop() {
    let parts = [
        "wanted = level(c = {5, 'V'});",
        "error = subtract;",
        "control = gain(K = {3, 'A/V'});",
        "plant = lag;",
        "sensor = gain(K = {1, 'V/A'});",
    ];
    let connections = "connections
                         connect(wanted.y, error.a); connect(sensor.y, error.b);
                         connect(error.y, control.u); connect(control.y, plant.u);
                         connect(plant.y, sensor.u);
                       end";
    for first in 0..parts.len() {
        for reversed in [false, true] {
            let mut parts = parts;
            parts.rotate_left(first);
            if reversed {
                parts.reverse();
            }
            let model = top(&format!("components\n{}\nend\n{connections}", parts.join("\n")));
            // A product of units is written in base units.
            let volt = "kg*m^2*s^-3*A^-1";
            let units = ["error.b", "error.y", "control.y", "plant.x"].map(|n| unit(&model, n));
            assert_eq!(units, [volt, "V", "A", "A"]);
            let mut run = started(&model);
            run.advance(20.0).unwrap();
            close(run.value("sensor.y").unwrap(), 5.0 * 3.0 / 4.0, 1e-6);
        }
    }
}

#[test]
fn units_go_round_a_loop_through_arrays_and_nested_parts() {
    let sections = "parameters
                      N = 4;
                    end
                    for k = 1:N
                      components
                        stage(k) = lag;
                      end
                    end
                    for k = 1:N-1
                      connections
                        connect(stage(k+1).y, stage(k).u);
                      end
                    end
                    components
                      wanted = level(c = {5, 'N'}); inner = control(K = {2, 'm/N'});
                      back = gain(K = {1, 'N/m'});
                    end
                    connections
                      connect(wanted.y, inner.wanted); connect(back.y, inner.found);
                      connect(inner.y, stage(N).u); connect(stage(1).y, back.u);
                    end";
    let control = "component control
      parameters (Unit = any)
        K = 1;
      end
      inputs
        wanted; found;
      end
      outputs
        y;
      end
      components
        g = gain(K = K); d = subtract;
      end
      connections
        connect(wanted, d.a); connect(found, d.b); connect(d.y, g.u); connect(g.y, y);
      end
    end";
    let mut all = files(sections);
    all.push(("control.scape".to_owned(), control.to_owned()));
    let model = model_of(&borrowed(&all), "top", &[]);
    assert_eq!(unit(&model, "stage(2).x"), "m");
    assert_eq!(unit(&model, "inner.d.y"), "N");
    let mut run = started(&model);
    run.advance(0.5).unwrap();
    assert!(run.value("stage(4).y").unwrap() > 1.0);
}

#[test]
fn loops_that_do_not_fit_are_refused() {
    let loop_of = |gain: &str, first: &str| {
        format!(
            "components
               {first} error = subtract; control = gain(K = {gain}); plant = lag;
             end
             connections
               connect(wanted.y, error.a); connect(plant.y, error.b);
               connect(error.y, control.u); connect(control.y, plant.u);
             end"
        )
    };
    let wrong = loop_of("{3, 'A/V'}", "wanted = level(c = {5, 'V'});");
    let found = errors_of(&borrowed(&files(&wrong)), "top", &[]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("unit-mismatch: "), "{found:?}");
    top(&loop_of("3", "wanted = level(c = {5, 'V'});"));

    // Nothing says what this loop carries: pure numbers fit.
    let alone = "components
                   a = gain(K = 2); b = lag;
                 end
                 connections
                   connect(a.y, b.u); connect(b.y, a.u);
                 end";
    assert_eq!(unit(&top(alone), "b.x"), "1");
    let growing = alone.replace("K = 2", "K = {2, 'm'}");
    let found = errors_of(&borrowed(&files(&growing)), "top", &[]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("cannot connect a signal in"), "{found:?}");
}
