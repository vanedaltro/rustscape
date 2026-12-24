//! `rustscape explain` and `rustscape run --profile`.
#![allow(clippy::unwrap_used)]

mod common;

use common::{Directory, RC};

const LEVER: &str = "component lever
  variables
    a = {value = {1, 'm'}, priority = priority.high};
    b = {value = {2, 'm'}, priority = priority.high};
    c = {value = {5, 'm'}, priority = priority.high};
  end
  equations
    c == a + b;
    der(a) == {0, 'm/s'};
    der(b) == {0, 'm/s'};
  end
end
";

#[test]
fn a_start_is_explained() {
    let place = Directory::with(&[("lever.scape", LEVER), ("rc.scape", RC)]);
    let done = place.run(&["explain", "lever.scape"]).with(1);
    let text = "the initial values of `a`, `b` and `c` cannot all hold";
    assert!(done.output.contains(text) && done.output.contains("c = a + b"), "{done:?}");
    // The values can come from the command line.
    let done = place.run(&["explain", "lever.scape", "--set", "c=3 m"]).with(0);
    assert_eq!(done.output, "`lever` starts from the wanted values\n");
    place.run(&["explain", "rc.scape"]).with(0);
    place.run(&["explain", "missing.scape"]).with(2);
    let broken = Directory::with(&[("lever.scape", &LEVER.replace("a + b", "a + q"))]);
    let done = broken.run(&["explain", "lever.scape"]).with(1);
    assert!(done.output.is_empty() && done.errors.contains("`q`"), "{done:?}");
}

#[test]
fn a_profile_is_a_table() {
    let place = Directory::with(&[("rc.scape", RC)]);
    let done = place.run(&["run", "rc.scape", "--stop", "5 ms", "--profile"]).with(0);
    let mut lines = done.errors.lines();
    let titles: Vec<&str> = lines.next().unwrap().split_whitespace().collect();
    assert_eq!(titles, ["steps", "rejected", "iterations", "events", "component"]);
    assert!(lines.next().unwrap().ends_with("`rc`"), "{done:?}");
    // With a file for the results, tables go to standard output.
    let done =
        place.run(&["run", "rc.scape", "--stop", "5 ms", "--profile", "-o", "rc.csv"]).with(0);
    assert!(done.output.contains("component"), "{done:?}");
}
