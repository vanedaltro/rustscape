//! Mode charts, from text to results.

mod support;

use std::f64::consts::PI;

use rustscape_solve::Settings;
use support::models::*;

/// A chart with two modes that sets the output `y`.
fn two_modes(rest: &str) -> String {
    format!(
        "parameters
           start_high = false;
         end
         variables
           y = 0;
           w = 0;
         end
         variables (Event = true)
           entries = 0;
           seen = 0;
         end
         modecharts (ExternalAccess = observe)
           level = modechart
             modes
               mode LOW
                 equations
                   y == 1;
                 end
               end
               mode HIGH
                 entry
                   entries = entries + 1;
                   seen = w;
                 end
                 equations
                   y == 2;
                 end
               end
             end
             {rest}
           end
         end
         equations
           w == sin(time*{{2*pi, 'rad/s'}});
         end"
    )
}

#[test]
fn a_switch_replaces_its_equations_at_once() {
    let model = model(
        "parameters
           R = {2, 'Ohm'};
         end
         variables
           v = {0, 'V'};
           i = {0, 'A'};
         end
         modecharts
           contact = modechart
             modes
               mode CLOSED
                 equations
                   v == {0, 'V'};
                 end
               end
               mode OPEN
                 equations
                   i == {0, 'A'};
                 end
               end
             end
             transitions
               CLOSED -> OPEN : time > {0.25, 's'};
             end
           end
         end
         equations
           {10, 'V'} == v + i*R;
         end",
    );
    assert_eq!(values(&model, 0.2, &["v", "i", "contact"]), [0.0, 5.0, 0.0]);
    assert_eq!(values(&model, 0.3, &["v", "i", "contact"]), [10.0, 0.0, 1.0]);
    let run = run(&model, 0.3);
    let list = &run.trace().changes;
    let change = &list[list.len() - 1];
    assert_eq!((change.from.as_deref(), change.to.as_str()), (Some("CLOSED"), "OPEN"));
    close(change.time, 0.25, 1e-9);
}

#[test]
fn initial_conditions_choose_the_first_mode() {
    let chart = two_modes("initial\n HIGH : start_high;\n LOW : true;\n end");
    let text = component(&chart);
    for (value, mode) in [("false", 1.0), ("true", 2.0)] {
        let model = model_of(&[("m.scape", &text)], "m", &[("start_high", value)]);
        // An entry action runs when a mode is entered, not at the start.
        assert_eq!(values(&model, 0.0, &["y", "entries"]), [mode, 0.0]);
    }
    let model = model(&two_modes(""));
    assert_eq!(values(&model, 1.0, &["y", "level"]), [1.0, 0.0]);
}

#[test]
fn a_transition_that_is_true_at_the_start_is_taken() {
    let model = model(&two_modes("transitions\n LOW -> HIGH : time < {1, 's'};\n end"));
    assert_eq!(values(&model, 0.0, &["y", "level"]), [2.0, 1.0]);
}

#[test]
fn an_initial_condition_uses_only_parameters() {
    let message = error("not-fixed", &two_modes("initial\n HIGH : w > 0;\n end"));
    assert!(message.contains("`w`"), "{message}");
}

#[test]
fn entry_actions_count_and_read_values_from_before() {
    let model = model(&two_modes(
        "transitions
           LOW -> HIGH : w > 0.5;
           HIGH -> LOW : w < -0.5;
         end",
    ));
    let found = values(&model, 2.9, &["entries", "seen"]);
    assert_eq!(found[0], 3.0);
    close(found[1], 0.5, 1e-6);
}

#[test]
fn the_first_declared_transition_is_taken() {
    let sections = |first: &str, second: &str| {
        format!(
            "variables
               y = 0;
             end
             modecharts
               chart = modechart
                 modes
                   mode a
                     equations
                       y == 1;
                     end
                   end
                   mode b
                     equations
                       y == 2;
                     end
                   end
                   mode c
                     equations
                       y == 3;
                     end
                   end
                 end
                 transitions
                   {first}
                   {second}
                 end
               end
             end"
        )
    };
    let (b, c) = ("a -> b : time > {1, 's'};", "a -> c : time > {1, 's'};");
    assert_eq!(values(&model(&sections(b, c)), 2.0, &["y"]), [2.0]);
    assert_eq!(values(&model(&sections(c, b)), 2.0, &["y"]), [3.0]);
}

/// A ball that falls from 1 m onto a floor which returns 0.6 of its speed.
fn ball(hit: &str) -> String {
    format!(
        "variables
           x = {{value = {{1, 'm'}}, priority = priority.high}};
           v = {{value = {{0, 'm/s'}}, priority = priority.high}};
         end
         variables (Event = true)
           leaving = {{0, 'm/s'}};
         end
         modecharts
           contact = modechart
             modes
               mode flight
                 equations
                   der(v) == {{-9.81, 'm/s^2'}};
                 end
               end
               mode impact
                 entry
                   leaving = -0.6*v;
                 end
                 equations
                   v == leaving;
                 end
               end
             end
             transitions
               flight -> impact -> flight : {hit};
             end
           end
         end
         equations
           der(x) == v;
         end"
    )
}

#[test]
fn a_ball_leaves_with_a_part_of_its_speed() {
    let run = run(&model(&ball("x < {0, 'm'} && v < {0, 'm/s'}")), 0.7);
    let speed = (2.0 * 9.81_f64).sqrt();
    let hit = speed / 9.81;
    let list = &run.trace().changes;
    assert_eq!(list.len(), 3, "{list:?}");
    assert_eq!((list[1].to.as_str(), list[2].to.as_str()), ("impact", "flight"));
    close(list[1].time, hit, 1e-7);
    close(run.value("v").unwrap(), 0.6 * speed - 9.81 * (0.7 - hit), 1e-6);
}

#[test]
fn a_reset_that_triggers_itself_is_named() {
    let message = failure(&model(&ball("x < {0, 'm'}")), 1.0);
    assert!(message.contains("flight -> impact -> flight"), "{message}");
    assert!(message.contains("m.scape:27:"), "{message}");
}

#[test]
fn stick_slip_matches_its_closed_form() {
    let model = model(
        "parameters
           mass = {0.5, 'kg'};
           stiffness = {200, 'N/m'};
           pull = {0.1, 'm/s'};
           still = {6, 'N'};
           sliding = {4, 'N'};
         end
         variables
           x = {value = {0, 'm'}, priority = priority.high};
           v = {0, 'm/s'};
           f = {0, 'N'};
         end
         modecharts
           friction = modechart
             modes
               mode stick
                 equations
                   v == {0, 'm/s'};
                 end
               end
               mode slip
                 equations
                   f == sliding;
                 end
               end
             end
             transitions
               stick -> slip : f > still;
               slip -> stick : v < {0, 'm/s'};
             end
           end
         end
         equations
           der(x) == v;
           mass*der(v) == stiffness*(pull*time - x) - f;
         end",
    );
    let (mass, stiffness, pull, still, sliding) = (0.5, 200.0, 0.1, 6.0, 4.0);
    let omega = f64::sqrt(stiffness / mass);
    let amplitude = (still - sliding) / stiffness;
    let length = 2.0 * (PI - (amplitude * omega / pull).atan()) / omega;
    let (sin, cos) = (omega * length).sin_cos();
    let left = sliding / stiffness + amplitude * cos + pull / omega * sin;
    let mut time = still / stiffness / pull;
    let run = run(&model, 2.0);
    let list = &run.trace().changes[1..];
    assert!(list.len() >= 8, "{list:?}");
    for change in list {
        close(change.time, time, 1e-6);
        time += if change.to == "slip" { length } else { (still / stiffness - left) / pull };
    }
}

#[test]
fn a_clutch_keeps_the_momentum_when_it_locks() {
    let model = model(
        "variables
           a = {value = {100, 'rad/s'}, priority = priority.high};
           b = {value = {-20, 'rad/s'}, priority = priority.high};
           torque = {0, 'N*m'};
         end
         modecharts
           clutch = modechart
             modes
               mode slip
                 equations
                   torque == {1, 'N*m'};
                 end
               end
               mode lock
                 equations
                   a == b;
                 end
               end
             end
             transitions
               slip -> lock : time > {0.5, 's'};
             end
           end
         end
         equations
           {2, 'kg*m^2'}*der(a) == -torque;
           {3, 'kg*m^2'}*der(b) == torque;
         end",
    );
    let mut run = simulator(&model, Settings { conserve_impulses: true, ..precise() });
    run.advance(1.0).unwrap();
    let (a, b) = (run.value("a").unwrap(), run.value("b").unwrap());
    let total = 2.0 * 100.0 - 3.0 * 20.0;
    assert_eq!(a, b);
    close((5.0 * a - total) / total, 0.0, 1e-9);
}

#[test]
fn the_mode_is_a_result_at_every_change() {
    let model = model(&two_modes(
        "transitions
           LOW -> HIGH : w > 0.5;
           HIGH -> LOW : w < -0.5;
         end",
    ));
    let run = run(&model, 1.9);
    let found = changes(&run, "level");
    let numbers: Vec<f64> = found.iter().map(|(_, mode)| *mode).collect();
    assert_eq!(numbers, [1.0, 0.0, 1.0, 0.0]);
    for ((time, _), expected) in found.iter().zip([1.0, 7.0, 13.0, 19.0]) {
        close(*time, expected / 12.0, 1e-6);
    }
}

#[test]
fn mistakes_in_charts_are_explained() {
    let modes = |rest: &str| two_modes(rest);
    let cases = [
        (modes("transitions\n LOW -> HIHG : w > 0;\n end"), "unknown-name", "`HIGH`"),
        (
            modes("transitions\n LOW -> HIGH : w;\n end")
                .replace("HIGH : w;", "HIGH : [1, 2] > w;"),
            "size-mismatch",
            "`all`",
        ),
        (modes("").replace("y == 2;", "y == 2;\n w == 1;"), "equation-count", "LOW"),
        (modes("").replace("mode HIGH", "mode LOW"), "duplicate-name", "LOW"),
        (modes("").replace("seen = w;", "y = w;"), "not-discrete", "y"),
        (modes("").replace("level =", "w ="), "duplicate-name", "`w`"),
        (modes("").replace("seen = w;", "entries = 1;"), "assigned-twice", "entries"),
        (
            modes("").replace(
                "equations\n           w ==",
                "events\n when initialevent\n seen = 1;\n end\n end\n equations\n w ==",
            ),
            "conflicting-events",
            "`seen`",
        ),
        (modes("").replace("ExternalAccess", "Hidden"), "unknown-attribute", "Hidden"),
    ];
    for (sections, code, part) in cases {
        let message = error(code, &sections);
        assert!(message.contains(part) && message.contains("m.scape:"), "{message}");
    }
}

#[test]
fn a_check_in_a_mode_counts_while_it_is_active() {
    let chart = two_modes("transitions\n LOW -> HIGH : time > {1, 's'};\n end");
    let model = model(&chart.replace("y == 2;", "y == 2;\n assert(time < {2, 's'}, 'too long');"));
    let message = failure(&model, 3.0);
    assert!(message.contains("too long") && message.contains("at 2"), "{message}");
    let model = support::models::model(
        &chart.replace("y == 1;", "y == 1;\n assert(time < {2, 's'}, 'too long');"),
    );
    assert_eq!(values(&model, 3.0, &["y"]), [2.0]);
}

#[test]
fn a_part_with_a_chart_reports_its_mode() {
    let part = component(&two_modes("transitions\n LOW -> HIGH : time > {1, 's'};\n end"));
    let main = "component whole\ncomponents\n one = m;\n two = m(start_high = true);\nend\nend";
    let model = model_of(&[("m.scape", &part), ("whole.scape", main)], "whole", &[]);
    assert_eq!(values(&model, 2.0, &["one.level", "two.y"]), [1.0, 2.0]);
    // The parent can use the mode but not set it.
    let main = "component whole
      components
        one = m;
      end
      variables
        z = 0;
      end
      equations
        z == if one.level == 1, 5 else 6 end;
      end
    end";
    let files = [("m.scape", part.as_str()), ("whole.scape", main)];
    assert_eq!(values(&model_of(&files, "whole", &[]), 0.5, &["z"]), [6.0]);
    assert_eq!(values(&model_of(&files, "whole", &[]), 2.0, &["z"]), [5.0]);
    let set = main.replace("one = m;", "one = m(level = 1);");
    error_of("access", &[("m.scape", &part), ("whole.scape", &set)], "whole", &[]);
}
