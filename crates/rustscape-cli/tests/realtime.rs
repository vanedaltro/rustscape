//! `rustscape realtime`.

mod common;

use common::{Directory, RC};

/// The value behind a name in the recommendation.
fn value(text: &str, name: &str) -> f64 {
    let (_, text) = text.split_once("recommended:").unwrap();
    let line = text.lines().find(|line| line.trim_start().starts_with(name)).unwrap();
    let rest = line.trim_start().strip_prefix(name).unwrap();
    rest.split_whitespace().next().unwrap().parse().unwrap()
}

#[test]
fn a_step_is_recommended() {
    // For the decay with a time constant T of 1 ms, backward Euler with steps h
    // is wrong by about h/(2 e T): 0.9 % for 0.05 ms and 1.8 % for 0.1 ms.
    let here = Directory::with(&[("rc.scape", RC)]);
    let base = ["realtime", "rc.scape", "--stop", "5 ms"];
    let run = |more: &[&str]| here.run(&[&base[..], more].concat()).with(0).output;
    let text = run(&[]);
    assert!((value(&text, "step ") - 5e-5).abs() < 1e-15, "{text}");
    assert!((0.8..1.0).contains(&value(&text, "error ")), "{text}");
    assert!(text.contains("% for v\n") && text.contains("backward-euler"), "{text}");
    let text = run(&["--accuracy", "0.1 %"]);
    assert!((value(&text, "step ") - 5e-6).abs() < 1e-15, "{text}");
    // Four times the time constant allows four times the step, rounded down.
    let text = run(&["--set", "R=4 kOhm", "--variable", "i"]);
    assert!((value(&text, "step ") - 2e-4).abs() < 1e-15, "{text}");
    let text = run(&["--method", "trapezoidal", "--max-step", "20 us"]);
    assert!((value(&text, "step ") - 2e-5).abs() < 1e-15, "{text}");
}

/// A coil that becomes warm. The resistance follows the temperature, and the heat
/// the square of the current.
#[test]
fn parts_and_their_couplings_are_shown() {
    let coil = "component coil
  variables
    i = {value = {0, 'A'}, priority = priority.high};
    T = {value = {300, 'K'}, priority = priority.high};
  end
  equations
    {10, 'mH'}*der(i) == {10, 'V'} - {1, 'Ohm'}*i*(T/{300, 'K'});
    {5, 'J/K'}*der(T) == {1, 'Ohm'}*i^2 - {1, 'W/K'}*(T - {300, 'K'});
  end
end
";
    let here = Directory::with(&[("rc.scape", RC), ("coil.scape", coil)]);
    let base = ["realtime", "coil.scape", "--stop", "50 ms"];
    let run = |more: &[&str]| here.run(&[&base[..], more].concat());
    let text = run(&["--split"]).with(0).output;
    for part in [
        "\nin parts:\npart 1: 1 unknown, ",
        "part 2: 1 unknown, ",
        "linear with a constant matrix, of `coil`",
        "continued from the step before",
        "without a split",
        "largest change of a result by this: ",
    ] {
        assert!(text.contains(part), "{part} is missing in {text}");
    }
    assert!(text.contains("bytes\n"), "{text}");
    let text = run(&["--split", "--memory", "0"]).with(0).output;
    assert!(text.contains("part 2: ") && !text.contains("bytes\n"), "{text}");
    assert!(!run(&[]).with(0).output.contains("in parts"));
    let text = here.run(&["realtime", "rc.scape", "--stop", "5 ms", "--split"]).with(0).output;
    assert!(text.contains("`rc` stays in one part"), "{text}");
    assert!(run(&["--memory", "9"]).with(2).errors.contains("needs `--split`"));
    assert!(run(&["--split", "--memory", "1 kB"]).with(2).errors.contains("number of bytes"));
}

#[test]
fn what_cannot_be_done_is_explained() {
    let late = "component late
  variables
    u = 0;
    y = 0;
  end
  equations
    u == time*{1, '1/s'};
    y == delay(u, {1, 's'});
  end
end
";
    let here = Directory::with(&[("rc.scape", RC), ("late.scape", late)]);
    let message = here.run(&["realtime", "late.scape"]).with(1).errors;
    for part in ["cannot run at a fixed cost", "late.scape:8", "y == delay(u"] {
        assert!(message.contains(part), "{part} is missing in {message}");
    }
    let base = ["realtime", "rc.scape", "--stop", "5 ms"];
    let fail = |code: i32, more: &[&str]| here.run(&[&base[..], more].concat()).with(code).errors;
    assert!(fail(1, &["--most-steps", "20"]).contains("keeps the error within 1 %"));
    assert!(fail(1, &["--variable", "w"]).contains("no variable `w`"));
    assert!(fail(2, &["--accuracy", "1"]).contains("such as `1%`"));
    assert!(fail(2, &["--most-steps", "0"]).contains("positive whole number"));
    assert!(fail(2, &["--method", "bdf"]).contains("`trapezoidal`"));
}

/// A square wave with a period of 10 ms, behind a filter.
#[test]
fn steps_that_cannot_be_compared_are_marked() {
    let square = "component square
  variables
    x = {value = 0, priority = priority.high};
  end
  variables (Event = true)
    u = 0;
  end
  events
    when edge(sin(2*pi*time*{100, 'Hz'}) > 0)
      u = 1;
    elsewhen edge(sin(2*pi*time*{100, 'Hz'}) < 0)
      u = 0;
    end
  end
  equations
    {20, 'ms'}*der(x) == u - x;
  end
end
";
    let here = Directory::with(&[("square.scape", square)]);
    let run = here.run(&["realtime", "square.scape", "--stop", "0.1 s", "--accuracy", "5%"]);
    let text = run.with(0).output;
    // The first step that is tried is as long as the period.
    let first = text.lines().nth(1).unwrap();
    assert!(first.contains("0.01 ") && first.contains("unknown"), "{text}");
    assert!(value(&text, "step ") < 2e-3 && value(&text, "error ") <= 5.0, "{text}");
}
