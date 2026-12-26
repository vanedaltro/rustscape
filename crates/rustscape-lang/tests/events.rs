//! Events, delays and integrals over time, from text to results.

mod support;

use support::models::*;

/// Sections with event variables `a` and `b` and an output `y`.
fn with_events(events: &str) -> String {
    format!(
        "variables (Event = true)
           a = 0;
           b = 0;
         end
         variables
           y = 0;
         end
         events
           {events}
         end
         equations
           y == a;
         end"
    )
}

/// The value of the event variable `a` at a time.
#[track_caller]
fn held(events: &str, time: f64) -> f64 {
    values(&model(&with_events(events)), time, &["a"])[0]
}

#[test]
fn a_sample_is_held_until_the_next_edge() {
    let model = model(
        "variables
           u = {0, 'V'};
           wave = 0;
         end
         variables (Event = true)
           kept = {0, 'V'};
         end
         outputs
           y = {0, 'V'};
         end
         events
           when edge(wave > 0)
             kept = u;
           end
         end
         equations
           u == {2, 'V/s'}*time;
           wave == sin({2*pi, 'rad/s'}*time);
           y == kept;
         end",
    );
    let run = run(&model, 2.5);
    // The wave is zero at the start, so it becomes positive at once.
    let found = changes(&run, "y");
    assert_eq!(found.len(), 3, "{found:?}");
    for ((time, value), second) in found.iter().zip([0.0, 1.0, 2.0]) {
        close(*time, second, 1e-6);
        close(*value, 2.0 * second, 1e-6);
    }
}

#[test]
fn a_condition_that_stays_true_causes_one_event() {
    let events = "when edge(time > {1, 's'} && time < {2, 's'})\n a = a + 1;\n end";
    assert_eq!(held(events, 0.9), 0.0);
    assert_eq!(held(events, 1.5), 1.0);
    assert_eq!(held(events, 3.0), 1.0);
}

#[test]
fn quiet_conditions_are_located_in_events() {
    let model = model(&with_events("when edge(nozc(time > {0.3, 's'}))\n a = 1;\n end"));
    let found = changes(&run(&model, 1.0), "a");
    assert_eq!(found.len(), 1);
    close(found[0].0, 0.3, 1e-8);
}

#[test]
fn the_start_event_sees_initial_values() {
    let model = model(
        "variables
           x = {value = {3, 'm'}, priority = priority.high};
         end
         variables (Event = true)
           first = {0, 'mm'};
         end
         events
           when initialevent
             first = x;
           end
         end
         equations
           der(x) == {1, 'm/s'};
         end",
    );
    close(values(&model, 0.0, &["first"])[0], 3.0, 1e-9);
    close(values(&model, 2.0, &["first"])[0], 3.0, 1e-9);
}

#[test]
fn only_the_first_branch_runs() {
    // Both conditions become true at 1 s.
    let reset_first = "when edge(time > {1, 's'})
         a = -1;
       elsewhen edge(time > {1, 's'})
         a = a + 10;
       elsewhen edge(time > {2, 's'})
         a = a + 100;
       end";
    assert_eq!(held(reset_first, 1.5), -1.0);
    assert_eq!(held(reset_first, 2.5), 99.0);
}

#[test]
fn events_can_be_combined() {
    let one = "edge(time > {1, 's'})";
    let two = "edge(time > {2, 's'})";
    let late = "(time > {1.5, 's'})";
    let cases = [
        (format!("{one} || {two}"), 2.0),
        (format!("{one} && {two}"), 0.0),
        (format!("{one} && {one}"), 1.0),
        (format!("{two} && {late}"), 1.0),
        (format!("{one} && {late}"), 0.0),
        (format!("{one} && ~{late}"), 1.0),
        (format!("({one} || {two}) && ~{two}"), 1.0),
        (format!("({one} || {two}) && ~{two} && ~{late}"), 1.0),
        (format!("({one} || {two}) && ~({two} || {one})"), 0.0),
        (format!("({one} || {two}) && ({late} && ~{one})"), 1.0),
        (format!("initialevent || {one}"), 2.0),
        (format!("initialevent && ~{one}"), 1.0),
        (format!("{one} && b == 0"), 1.0),
        (format!("{one} && (b > 0 || {late})"), 0.0),
    ];
    for (event, count) in cases {
        let found = held(&format!("when {event}\n a = a + 1;\n end"), 3.0);
        assert_eq!(found, count, "{event}");
    }
}

#[test]
fn what_is_no_event_is_explained() {
    let cases = [
        ("true", "holds for some time"),
        ("time > {1, 's'}", "holds for some time"),
        ("~initialevent", "whenever the event does not happen"),
        ("initialevent || y > 0", "is no event"),
        ("initialevent > 1", "is no event"),
        ("edge(initialevent)", "happens only for a moment"),
        ("edge()", "`edge` takes 1 argument"),
        ("edge([1, 2] > y)", "use `all` or `any`"),
        ("initialevent && edge([1, 2] > y)", "use `all` or `any`"),
    ];
    for (event, part) in cases {
        let text = component(&with_events(&format!("when {event}\n a = 1;\n end")));
        let errors = project(&[("m.scape", &text)]).model("m", &[]).unwrap_err();
        assert_eq!(errors.len(), 1, "{event}: {}", support::models::text(&errors));
        let message = errors[0].to_string();
        assert!(message.contains(part) && message.contains("m.scape:10:"), "{event}: {message}");
    }
    for name in ["edge(time > {1, 's'})", "initialevent"] {
        let message = error(
            "misplaced",
            &format!("variables\n x = 0;\n end\n equations\n x == {name};\n end"),
        );
        assert!(message.contains("`when`"), "{message}");
    }
}

#[test]
fn an_event_exchanges_values() {
    let events = "when initialevent
           a = 1;
           b = 2;
         elsewhen edge(time > {1, 's'})
           a = b;
           b = a;
         end";
    assert_eq!(values(&model(&with_events(events)), 0.5, &["a", "b"]), [1.0, 2.0]);
    assert_eq!(values(&model(&with_events(events)), 1.5, &["a", "b"]), [2.0, 1.0]);
}

#[test]
fn endless_events_stop_with_both_conditions() {
    let endless = model(&with_events(
        "when edge(time > {1, 's'} && b < 0.5)
           a = 1;
         elsewhen edge(b > 0.5)
           a = 0;
         end
         when edge(a > 0.5)
           b = 1;
         elsewhen edge(a < 0.5)
           b = 0;
         end",
    ));
    let message = failure(&endless, 2.0);
    assert!(message.contains("m.scape:10:") && message.contains("m.scape:15:"), "{message}");
    assert!(message.contains("1 s") || message.contains("1.0"), "{message}");
}

#[test]
fn two_writers_are_refused_with_both_places() {
    let events = "when initialevent
           a = 1;
         end
         when edge(time > {1, 's'})
           b = 1;
           a = 2;
         end";
    let message = error("conflicting-events", &with_events(events));
    assert!(message.contains("m.scape:11:") && message.contains("m.scape:15:"), "{message}");
    let twice = "when initialevent\n a = 1;\n a = 2;\n end";
    let message = error("assigned-twice", &with_events(twice));
    assert!(message.contains("m.scape:11:") && message.contains("m.scape:12:"), "{message}");
}

#[test]
fn only_event_variables_can_be_assigned() {
    for (target, code) in [("y", "not-discrete"), ("ab", "unknown-name"), ("a.b", "invalid-target")]
    {
        let events = format!("when initialevent\n {target} = 1;\n end");
        error(code, &with_events(&events));
    }
}

#[test]
fn arrays_and_lists_can_be_assigned() {
    let model = model(
        "parameters
           data = [4, 9, 2];
         end
         variables (Event = true)
           v = {[0, 0, 0], 'V'};
           w = {[0, 0, 0], 'V'};
           z = {[0, 0, 0], 'V'};
           largest = 0;
           place = 0;
         end
         events
           when initialevent
             v = {[1, 2, 3], 'mV'};
             w(2) = {5, 'V'};
             z = {7, 'V'};
             [largest, place] = max(data);
           end
         end",
    );
    let names = ["v(3)", "w(1)", "w(2)", "z(1)", "z(3)", "largest", "place"];
    let found = values(&model, 0.0, &names);
    assert_eq!(found, [0.003, 0.0, 5.0, 7.0, 7.0, 9.0, 2.0]);

    let sized = |value: &str| {
        format!(
            "variables (Event = true)\n v = {{[0, 0], 'V'}};\n end\n events\n when initialevent\n v = {value};\n end\n end"
        )
    };
    let message = error("size-mismatch", &sized("{[1, 2, 3], 'V'}"));
    assert!(message.contains("1x2") && message.contains("1x3"), "{message}");
    error("unit-mismatch", &sized("{1, 'A'}"));
}

#[test]
fn events_can_depend_on_parameters() {
    let text = component(
        "parameters
           sampled = true;
         end
         variables (Event = true)
           n = 0;
         end
         if sampled
           events
             when edge(time > {1, 's'})
               n = n + 1;
             end
           end
         end",
    );
    for (sampled, count) in [("true", 1.0), ("false", 0.0)] {
        let model = model_of(&[("m.scape", &text)], "m", &[("sampled", sampled)]);
        assert_eq!(values(&model, 2.0, &["n"]), [count]);
    }
}

// --- Delays

#[test]
fn a_delay_returns_its_history_first() {
    let sections = "variables
           u = {0, 'V'};
           y = {0, 'V'};
           z = {0, 'V'};
         end
         equations
           u == {3, 'V/s'}*time + {1, 'V'};
           y == delay(u, {0.5, 's'}, History = {200, 'mV'});
           z == delay(u, {500, 'ms'});
         end";
    let model = model(sections);
    assert_eq!(values(&model, 0.3, &["y", "z"]), [0.2, 0.0]);
    let found = values(&model, 2.0, &["y", "z"]);
    close(found[0], 5.5, 1e-6);
    close(found[1], 5.5, 1e-6);
}

#[test]
fn a_delay_equation_matches_the_method_of_steps() {
    let model = model(
        "variables
           x = {value = 1, priority = priority.high};
         end
         parameters
           lag = {1, 's'};
         end
         equations
           der(x) == -delay(x, lag, History = 1)/{1, 's'};
         end",
    );
    // Between 1 s and 2 s: 1 - t + (t - 1)^2/2.
    close(values(&model, 1.6, &["x"])[0], 1.0 - 1.6 + 0.18, 1e-6);
}

#[test]
fn a_delay_can_vary_up_to_its_maximum() {
    let sections = "variables
           lag = {0.1, 's'};
           y = 0;
         end
         equations
           lag == {0.1, 's'} + 0.2*time;
           y == delay(time/{1, 's'}, lag, MaximumDelay = {0.3, 's'}, History = -1);
         end";
    let model = model(sections);
    close(values(&model, 0.8, &["y"])[0], 0.8 - 0.26, 1e-6);
    let message = failure(&model, 2.0);
    assert!(message.contains("0.3") && message.contains("m.scape:8:"), "{message}");
}

#[test]
fn mistakes_in_delays_are_explained() {
    let cases = [
        ("delay(x, x*{1, 's'})", "not-fixed", "MaximumDelay"),
        ("delay(x, {0, 's'})", "invalid-time", "greater than zero"),
        ("delay(x, 1)", "unit-mismatch", "must be a time"),
        ("delay(x)", "argument-count", "2 arguments"),
        ("delay(x, {1, 's'}, 3)", "argument-count", "3"),
        ("delay(x, {1, 's'}, Histroy = 3)", "unknown-name", "`History`"),
        ("delay(x, {1, 's'}, History = {3, 'V'})", "unit-mismatch", "history"),
        ("delay(x, {1, 's'}, History = [1, 2])", "size-mismatch", "1x2"),
        ("delay(x, x*{1, 's'}, MaximumDelay = x*{1, 's'})", "not-fixed", "before the run"),
        ("integ(x, x*{1, 's'})", "not-fixed", "before the run"),
        ("integ(x, {-1, 's'})", "invalid-time", "not negative"),
        ("integ(x, {1, 'V'})", "unit-mismatch", "time"),
        ("integ()", "argument-count", "1 or 2"),
        ("integ(x, window = {1, 's'})", "unknown-name", "window"),
    ];
    for (value, code, part) in cases {
        let sections = format!(
            "variables\n x = 0;\n y = 0;\n end\n equations\n x == sin(time/{{1, 's'}});\n y*0 == 0*value({value}, '1');\n end"
        );
        let text = component(&sections);
        let errors = project(&[("m.scape", &text)]).model("m", &[]).unwrap_err();
        let first = &errors[0];
        assert_eq!(first.code.as_deref(), Some(code), "{value}: {first}");
        let message = first.to_string();
        assert!(message.contains(part) && message.contains("m.scape:8:"), "{value}: {message}");
    }
}

#[test]
fn a_delayed_signal_has_no_derivative() {
    let sections = |y: &str| {
        format!(
            "variables
               x = 0;
               y = 0;
             end
             intermediates
               late = delay(x, {{1, 's'}});
             end
             equations
               x == sin(time/{{1, 's'}});
               y == {y};
             end"
        )
    };
    let message = error("no-derivative", &sections("der(2*late)*{1, 's'}"));
    assert!(message.contains("m.scape:7:") && message.contains("m.scape:11:"), "{message}");
    assert!(message.contains("delay(der(x), time)"), "{message}");
    let good = model(&sections("delay(der(x), {1, 's'})*{1, 's'}"));
    close(values(&good, 3.0, &["y"])[0], f64::cos(2.0), 1e-5);
    // Behind another variable, only the finished model shows it.
    let hidden = model(
        "variables
           x = 0;
           y = 0;
         end
         equations
           x == delay(time/{1, 's'}, {1, 's'});
           y == der(x)*{1, 's'};
         end",
    );
    let message = failure(&hidden, 1.0);
    assert!(message.contains("delayed") && message.contains("m.scape:7:"), "{message}");
}

// --- Integrals

#[test]
fn a_moving_average_rises_and_stays() {
    let model = model(
        "variables
           u = 2;
           mean = 0;
           area = {0, 's'};
         end
         parameters
           window = {1, 's'};
         end
         equations
           u == 2;
           mean == integ(u, window)/window;
           area == integ(u);
         end",
    );
    for (time, mean) in [(0.0, 0.0), (0.25, 0.5), (0.75, 1.5), (1.0, 2.0), (3.0, 2.0)] {
        let found = values(&model, time, &["mean", "area"]);
        close(found[0], mean, 1e-6);
        close(found[1], 2.0 * time, 1e-6);
    }
}

#[test]
fn integrals_and_delays_work_on_arrays() {
    let model = model(
        "variables
           y = {[0; 0], 'V*s'};
           z = [0, 0];
         end
         equations
           y == integ({[1; 2], 'V'});
           z == delay([1, 2]*time/{1, 's'}, {1, 's'}, History = [-1, -2]);
         end",
    );
    let names = ["y(1)", "y(2)", "z(1)", "z(2)"];
    let early = values(&model, 0.5, &names);
    let late = values(&model, 2.0, &names);
    for (found, expected) in
        early.iter().chain(&late).zip([0.5, 1.0, -1.0, -2.0, 2.0, 4.0, 1.0, 2.0])
    {
        close(*found, expected, 1e-6);
    }
}

#[test]
fn unused_branches_have_no_operators() {
    let sections = "parameters
           late = false;
         end
         variables
           y = 0;
         end
         equations
           if late
             y == delay(time/{1, 's'}, {1, 's'});
           else
             y == 3;
           end
         end";
    let model = model(sections);
    // The parameter can be changed, so both branches are there.
    assert_eq!(values(&model, 1.0, &["y"]), [3.0]);
    let fixed = sections.replace("late\n", "size([1, 2], 2) == 3\n");
    let fixed = support::models::model(&fixed);
    assert!(!fixed.variables.iter().any(|v| v.name.contains("delay")), "{:?}", fixed.variables);
}

#[test]
fn an_integral_over_no_time_is_zero() {
    assert_eq!(
        value_at(
            "variables\n y = {0, 's'};\n end\n equations\n y == integ(3, {0, 's'});\n end",
            1.0
        ),
        0.0
    );
}

#[test]
fn initial_equations_can_set_a_held_value() {
    // Like a fuse that has blown already if the current is too large.
    let fuse = |clause: &str| {
        format!(
            "parameters
           strength = 2;
         end
         variables
           y = 0;
           load = 0;
         end
         variables (Event = true)
           blown = 0;
           other = 1;
         end
         events
           when edge(load > 4)
             blown = 1;
           {clause}
           end
         end
         equations
           load == strength*(1 + time/{{1, 's'}});
           y == blown + 10*other;
         end
         equations (Initial = true)
           blown == (load >= 4);
           strength*2 == other;
         end"
        )
    };
    let text = component(&fuse(""));
    for (strength, start, end) in [("2", 40.0, 41.0), ("5", 101.0, 101.0)] {
        let model = model_of(&[("m.scape", &text)], "m", &[("strength", strength)]);
        close(values(&model, 0.0, &["y"])[0], start, 1e-9);
        close(values(&model, 1.5, &["y"])[0], end, 1e-9);
    }
    let twice = fuse("elsewhen initialevent\n blown = 0;");
    let message = error("conflicting-events", &twice);
    assert!(message.contains("m.scape:14:") && message.contains("m.scape:25:"), "{message}");
}

/// A component with event variables that hold members of enumerations.
fn with_members(sections: &str) -> String {
    format!(
        "component m
         parameters
           first = valve.shut;
         end
         variables (Event = true)
           state = first;
         end
         variables
           y = 0;
         end
         {sections}
         end
         enumeration valve
           shut
           open
         end
         enumeration pump
           idle
           busy
         end"
    )
}

#[test]
fn event_variables_keep_their_enumeration() {
    let compare = with_members("equations\n y == if state == pump.idle, 1 else 2 end;\n end");
    let message = error_of("invalid-value", &[("m.scape", &compare)], "m", &[]);
    assert!(message.contains("m.valve") && message.contains("m.pump"), "{message}");
    for (value, found) in [("1", "a number"), ("pump.busy", "m.pump")] {
        let assign = with_members(&format!(
            "events\n when edge(time > {{1, 's'}})\n state = {value};\n end\n end
             equations\n y == 1;\n end"
        ));
        let message = error_of("type-mismatch", &[("m.scape", &assign)], "m", &[]);
        assert!(message.contains(found) && message.contains("m.valve"), "{message}");
    }
    // Members of its own enumeration, and arithmetic with their numbers.
    let right = with_members(
        "events\n when edge(time > {1, 's'})\n state = valve.open;\n end\n end
         equations\n y == if state == valve.open, 10 + state else 20 + state end;\n end",
    );
    let model = model_of(&[("m.scape", &right)], "m", &[]);
    for (time, expected) in [(0.0, 20.0), (2.0, 11.0)] {
        close(values(&model, time, &["y"])[0], expected, 1e-9);
    }
}

#[test]
fn a_conditional_initial_equation_sets_an_event_variable() {
    let text = component(
        "parameters
           p = 1;
         end
         variables (Event = true)
           n = 0;
         end
         variables
           y = 0;
         end
         equations
           y == n;
         end
         equations (Initial = true)
           if p > 0
             n == 3;
           else
             n == 4;
           end
         end",
    );
    let mut model = model_of(&[("m.scape", &text)], "m", &[]);
    close(values(&model, 0.0, &["y"])[0], 3.0, 1e-9);
    model = model_of(&[("m.scape", &text)], "m", &[("p", "-1")]);
    close(values(&model, 0.0, &["y"])[0], 4.0, 1e-9);
}

#[test]
fn time_to_build_many_start_values_grows_about_linearly() {
    let build = |count: usize| {
        let files = component(&format!(
            "variables (Event = true)
               n = zeros({count}, 1);
             end
             events
               when edge(time > {{1, 's'}})
                 n = n + 1;
               end
             end
             equations (Initial = true)
               n == (1:{count})';
             end"
        ));
        let start = std::time::Instant::now();
        let model = model_of(&[("m.scape", &files)], "m", &[]);
        assert_eq!(model.variables.len(), count);
        start.elapsed().as_secs_f64()
    };
    let fastest = |count| (0..3).map(|_| build(count)).fold(f64::INFINITY, f64::min);
    let (few, many) = (fastest(1000), fastest(8000));
    println!("{few:.4} s and {many:.4} s");
    assert!(many < 20.0 * few.max(1e-3), "{few} s and {many} s");
}

/// The values that belong to initial equations happen before the start, so a
/// condition that they make true was true from the start.
#[test]
fn an_initial_equation_makes_no_edge() {
    let model = model(
        "variables
           y = 0;
         end
         variables (Event = true)
           n = 0;
           rises = 0;
           starts = 0;
         end
         equations (Initial = true)
           n == -6;
         end
         equations
           y == (if n < 0, 1 else 0 end) + (if time > {1, 's'} && time < {2, 's'}, -1 else 0 end);
         end
         events
           when edge(y > 0.5)
             rises = rises + 1;
           elsewhen initialevent
             starts = starts + n;
           end
         end",
    );
    assert_eq!(values(&model, 0.0, &["n", "y", "rises", "starts"]), [-6.0, 1.0, 0.0, -6.0]);
    // The edge at 2 s is a real one.
    assert_eq!(values(&model, 3.0, &["rises", "starts"]), [1.0, -6.0]);
}

/// Everything here is constant or slow, so steps get much longer than the
/// windows, and all conditions are false at the ends of a step.
#[test]
fn windows_shorter_than_a_step_are_found() {
    let model = model(
        "variables
           x = 0;
           z = 0;
           y = 0;
         end
         variables (Event = true)
           n = 0;
           m = 0;
           k = 0;
         end
         events
           when edge(time >= {3.3, 's'} && time < {3.301, 's'})
             n = n + 1;
           end
           when edge(z > 0.5 && z < 0.50001)
             m = m + 1;
           end
           when edge(y > 0.5)
             k = k + 1;
           end
         end
         equations
           y == (if time >= {5.3, 's'} && time < {5.301, 's'}, 1 else 0 end);
           der(x) == (if time >= {3.3, 's'} && time < {3.301, 's'}, {1000, '1/s'} else {0, '1/s'} end);
           der(z) == (1 - z)*{1, '1/s'};
         end",
    );
    let found = values(&model, 10.0, &["n", "m", "k", "x"]);
    assert_eq!(found[..3], [1.0, 1.0, 1.0]);
    close(found[3], 1.0, 1e-6);
}

#[test]
fn an_assertion_that_fails_for_a_moment_is_found() {
    let model = model(
        "variables
           z = 0;
         end
         equations
           der(z) == (1 - z)*{1, '1/s'};
           assert(z < 0.5 || z > 0.50001, 'the forbidden band');
         end",
    );
    let message = failure(&model, 10.0);
    // z = 1 - exp(-t) gets there after ln 2.
    assert!(message.contains("the forbidden band") && message.contains("0.693"), "{message}");
}

/// Time passes between these events, so the message speaks of a fast signal and
/// not only of conditions that depend on themselves.
#[test]
fn events_that_are_hardly_apart_are_told_from_those_that_never_end() {
    let model = model(
        "variables (Event = true)
           next = {1, 'ms'};
         end
         events
           when edge(time > next)
             next = time + {0.8, 'ns'};
           end
         end",
    );
    let message = failure(&model, 1.0);
    assert!(message.contains("too fast"), "{message}");
    assert!(message.contains("e-10 s apart"), "{message}");
    assert!(message.contains("event_tolerance"), "{message}");
}

/// A carrier passes a whole number a hundred thousand times in one step. Looking
/// for each of these moments took minutes. The window of another condition is
/// found although the carrier gets no more attention by then.
#[test]
fn a_fast_carrier_in_a_condition_does_not_stop_the_run() {
    let model = model(
        "variables
           x = 0;
         end
         variables (Event = true)
           n = 0;
           m = 0;
         end
         events
           when edge(mod(time, {1, 'us'}) < {0, 's'})
             m = m + 1;
           end
           when edge(time >= {2.3, 's'} && time < {2.301, 's'})
             n = n + 1;
           end
         end
         equations
           der(x) == (1 - x)*{1, '1/s'};
           assert(x > -1 || mod(time, {1, 'us'}) < {0, 's'}, 'never');
         end",
    );
    let clock = std::time::Instant::now();
    assert_eq!(values(&model, 3.0, &["n", "m"]), [1.0, 0.0]);
    let seconds = clock.elapsed().as_secs_f64();
    assert!(seconds < 20.0, "{seconds} s");
}
