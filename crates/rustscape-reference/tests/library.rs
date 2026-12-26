//! The pages, and the examples in them.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use rustscape_reference::{LIBRARY, check, examples, reference, update};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The domain of a port that gives data to its network goes over many lines.
#[test]
fn tables_keep_to_their_lines() {
    let made = reference(&repository().join(LIBRARY)).unwrap();
    assert!(made.pages["gas.md"].contains("| `A` | node | `foundation.gas.gas` |"));
    for (name, page) in &made.pages {
        for row in page.lines().filter(|line| line.starts_with("| `")) {
            assert!(row.ends_with(" |"), "{name}: {row}");
        }
    }
}

#[test]
fn every_example_builds_runs_and_gives_its_results() {
    let examples = examples(&repository().join(LIBRARY)).unwrap();
    assert!(examples.len() > 15, "{}", examples.len());
    let failures: Vec<String> = examples.iter().filter_map(|example| example.run().err()).collect();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    for example in &examples {
        assert!(example.path.ends_with(&format!("/{}.scape", example.name)), "{}", example.path);
    }
}

/// A small library in a directory of its own, removed at the end.
struct Small(PathBuf);

impl Small {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("rustscape-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Self(root)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(LIBRARY).join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

impl Drop for Small {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const TWICE: &str = "component twice < foundation.toys.base
% Doubles a signal
% Shows how a page is made.
%
% Assumptions: none.
% Equations: y = 2 u + a_b

  parameters
    a_b = {1, 'mV'};   % Offset | shift
    c = 2*a_b/{1, 's'};   % Speed
  end

  parameters (Access = protected)
    hidden = 1;
  end

  equations
    law : y == 2*u + a_b;
  end

  faults
    fault broken
    % It gives
    % nothing | at all
      parameters
        rest = 3*a_b;   % What is left
      end
      equations
        law : y == rest;
      end
    end
  end
end
";

const BASE: &str = "component (Hidden = true) base
% Base

  inputs
    u = {0, 'V'};   % u:left
  end

  outputs
    y;   % y:right
  end

  faults
    fault loose % A contact is loose
    end
  end
end
";

const EXAMPLE: &str = "component doubled
% A doubled value
% Run: 1 s
% Expect: d.y = 0.001 V
  components
    d = foundation.toys.twice;
  end
end
";

#[test]
fn what_is_missing_is_listed_until_it_is_there() {
    let small = Small::new("missing");
    small.write("foundation/toys/base.scape", BASE);
    let bare = "component twice < foundation.toys.base
  parameters
    a = 1;
  end
  outputs
    z = 1;
  end
end
";
    small.write("foundation/toys/twice.scape", bare);
    let problems = check(&small.0).unwrap();
    let wanted = [
        "toys: no introduction in about/toys.md",
        "foundation.toys.twice: no description, parameter `a` has no description, port `z` has no \
         label, no line `Assumptions:`, no line `Equations:`, no example",
        "docs/library/README.md is out of date",
        "docs/library/toys.md is out of date",
    ];
    assert_eq!(problems, wanted);

    small.write("foundation/toys/twice.scape", TWICE);
    small.write("about/toys.md", "# Toys\n\nFor tests.\n");
    small.write("examples/toys/doubled.scape", EXAMPLE);
    assert_eq!(update(&small.0).unwrap(), Vec::<String>::new());
    assert_eq!(check(&small.0).unwrap(), Vec::<String>::new());

    let made = reference(&small.0.join(LIBRARY)).unwrap();
    let page = &made.pages["toys.md"];
    for line in [
        "**Doubles a signal.** Shows how a page is made.",
        "**Equations:** y = 2 u + a\\_b",
        "| `u` | input | `V` |",
        "| `y` | output | any |",
        "| `a_b` | `1` | `mV` | Offset \\| shift |",
        "| `c` | `2*a_b/{1, 's'}` | `mV/s` | Speed |",
        "| `loose` | | | A contact is loose |\n| `broken` | | | It gives nothing \\| at all |\n\
         | `broken.rest` | `3*a_b` | `mV` | What is left |",
        "Example: [A doubled value](#a-doubled-value)",
        "After 1 s, `d.y` is 0.001 V.",
    ] {
        assert!(page.contains(line), "{line} is not in\n{page}");
    }
    assert!(!page.contains("hidden") && !page.contains("% Run"), "{page}");

    // A change of the library, and a page without one.
    small.write("foundation/toys/twice.scape", &TWICE.replace("Doubles", "Repeats"));
    std::fs::write(small.0.join("docs/library/old.md"), "").unwrap();
    let problems = check(&small.0).unwrap();
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems[2].ends_with("old.md belongs to no part of the library"), "{problems:?}");
}

#[test]
fn mistakes_in_files_are_explained() {
    let small = Small::new("mistakes");
    small.write("foundation/toys/base.scape", BASE);
    small.write("foundation/toys/twice.scape", TWICE);
    for (text, wanted) in [
        ("component doubled\n% A\n% Run: 1 s\nend\n", "needs a line `% Expect: name = value`"),
        ("component doubled\n% A\n% Expect: a = 1\nend\n", "needs a line `% Run: 1 s`"),
        ("component doubled\n% A\n% Expect: a\nend\n", "`Expect:` needs `name = value`"),
        ("component", "doubled.scape:1:"),
    ] {
        small.write("examples/toys/doubled.scape", text);
        let message = examples(&small.0.join(LIBRARY)).unwrap_err();
        assert!(message.contains(wanted), "{message}");
    }
}

#[test]
fn a_wrong_result_of_an_example_is_an_error() {
    let example = |expected: &str| {
        let mut example = examples(&repository().join(LIBRARY)).unwrap().remove(0);
        example.name = "small".to_owned();
        example.text = "component small
  outputs
    y = {0, 'V'};
  end
  equations
    y == {2, 'V'};
  end
end"
        .to_owned();
        let (value, unit) = expected.split_once(' ').unwrap();
        example.expected.truncate(1);
        example.expected[0].variable = "y".to_owned();
        example.expected[0].value = value.to_owned();
        example.expected[0].unit = unit.to_owned();
        example.run()
    };
    assert_eq!(example("2.0 V"), Ok(()));
    // Rounded to one digit it is 2, so neither 1 nor 3 will do.
    assert_eq!(example("2 V"), Ok(()));
    assert!(example("1 V").is_err() && example("3 V").is_err());
    assert!(example("2.2 V").unwrap_err().contains("`y` is 2 V, not 2.2"));
    assert!(example("2 A").unwrap_err().contains("`y` is in V, not A"));
}
