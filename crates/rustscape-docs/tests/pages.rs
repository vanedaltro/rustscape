//! Pages of a small package of heaters.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use rustscape_docs::{Package, Pages};
use rustscape_ir::{Diagnostic, Origin, Severity};

/// A package in a directory that is removed at the end of a test.
struct Place(PathBuf);

impl Place {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("docs-{}-{number}", std::process::id());
        let place = Self(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name));
        for (path, text) in FILES {
            place.write(path, text);
        }
        place
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn replace(&self, path: &str, from: &str, to: &str) {
        let text = std::fs::read_to_string(self.0.join(path)).unwrap();
        assert!(text.contains(from), "{path} has no {from}");
        self.write(path, &text.replace(from, to));
    }

    fn package(&self) -> Package {
        Package {
            name: "heaters".into(),
            version: "1.2.0".into(),
            description: Some("Things that get warm".into()),
            license: Some("MIT".into()),
            models: self.0.join("models"),
            examples: Some(self.0.join("examples")),
            guides: Some(self.0.join("docs")),
            ..Package::default()
        }
    }

    fn pages(&self) -> Pages {
        self.package().pages().unwrap_or_else(|errors| panic!("{errors:?}"))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const FILES: [(&str, &str); 6] = [
    (
        "models/heaters/plate.scape",
        "component plate < heaters.base(C = {200, 'J/K'})
% Heating plate
% Warms up with a constant power, unlike a [wire](heaters.wires.wire).
%
% Assumptions: one temperature everywhere, see [the guide](start.md#how-it-works).
  parameters
    P = {50, 'W'};   % Electrical power
  end
  parameters (Access = private)
    secret = 3;
  end
  equations
    C*der(T) == P - {0.5, 'W/K'}*T;   % Heat that stays
  end
end
",
    ),
    (
        "models/heaters/base.scape",
        "component (Hidden = true) base
% Something that stores heat
  outputs
    level = {0, 'K'};   % Temperature above the room
  end
  parameters
    C = {1, 'J/K'};     % Heat capacity
  end
  variables
    T = {value = {0, 'K'}, priority = priority.high};   % Excess temperature
  end
  equations
    level == T;
  end
end
",
    ),
    (
        "models/heaters/wires/wire.scape",
        "component wire
% Heating wire
  nodes
    p = foundation.electrical.electrical;   % +:left
    n = foundation.electrical.electrical;   % -:right
  end
  parameters
    R = {10, 'Ohm'};   % Resistance
  end
  components
    metal = foundation.electrical.elements.resistor(R = R);
  end
  connections
    connect(p, metal.p);
    connect(n, metal.n);
  end
end
",
    ),
    // After 400 s, which is one time constant, 100 K (1 - 1/e) = 63.2 K.
    (
        "examples/kettle.scape",
        "component kettle
% A plate alone
% Run: 400 s
% Expect: plate.T = 63.2 K
  components
    plate = heaters.plate;
  end
end
",
    ),
    (
        "docs/start.md",
        "# First steps\n\nUse [a plate](heaters.plate), or read [more](more/theory.md#one).\n\
         See [this](https://example.org/heat) and [below](#how-it-works).\n\n\
         ## How it works\n\nLike a [resistor](foundation.electrical.elements.resistor).\n",
    ),
    ("docs/more/theory.md", "# Theory\n\n## One\n\nBack to [the start](../start.md).\n"),
];

fn code(message: &Diagnostic) -> &str {
    message.code.as_deref().unwrap()
}

fn place_of(message: &Diagnostic) -> (String, u32) {
    let Some((Origin::Source { file, line, .. }, _)) = message.labels.first() else {
        panic!("{message} has no place")
    };
    let file = Path::new(&**file).file_name().unwrap().to_string_lossy().into_owned();
    (file, *line)
}

fn text(pages: &Pages, path: &str) -> String {
    String::from_utf8(pages.files[path].clone()).unwrap()
}

#[test]
fn pages_have_everything_that_users_need() {
    let place = Place::new();
    let pages = place.pages();
    assert_eq!(pages.messages, []);
    assert!(pages.addresses.iter().eq(["https://example.org/heat"]));
    let names: Vec<&str> = pages.files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "README.md",
            "diagrams/examples.kettle.svg",
            "diagrams/heaters.wires.wire.svg",
            "examples.md",
            "guides/more/theory.md",
            "guides/start.md",
            "heaters.md",
            "heaters.wires.md",
        ]
    );
    let page = text(&pages, "heaters.md");
    for part in [
        "## `plate`",
        "Heating plate\nWarms up with a constant power, unlike a \
         [wire](heaters.wires.md#wire).",
        "**Assumptions:** one temperature everywhere, see \
         [the guide](guides/start.md#how-it-works).",
        "| `level` | `K` | Temperature above the room |",
        // The base has 1 J/K, which the plate changes.
        "| `C` | `200` | `J/K` | Heat capacity |",
        "| `P` | `50` | `W` | Electrical power |",
        "| `T` | `0` | `K` | Excess temperature |",
        "Equations from `heaters.base`:\n\n```scape\nequations\n  level == T;\nend\n```",
        "  C*der(T) == P - {0.5, 'W/K'}*T;   % Heat that stays\n",
    ] {
        assert!(page.contains(part), "no {part}\nin\n{page}");
    }
    assert!(!page.contains("secret") && !page.contains("## `base`"), "{page}");

    let page = text(&pages, "heaters.wires.md");
    for part in [
        "![Parts and connections of `wire`](diagrams/heaters.wires.wire.svg)",
        "| `p` | `foundation.electrical.electrical` | + |",
        "| `R` | `10` | `Ohm` | Resistance |",
        "| `metal` | `foundation.electrical.elements.resistor` |  |",
        "  connect(p, metal.p);",
    ] {
        assert!(page.contains(part), "no {part}\nin\n{page}");
    }
    let page = text(&pages, "README.md");
    for part in [
        "# heaters 1.2.0",
        "Things that get warm",
        "Licence: MIT",
        "- [First steps](guides/start.md)",
        "- [Theory](guides/more/theory.md)",
        "| [`plate`](heaters.md#plate) | Heating plate |",
        "- [A plate alone](examples.md#a-plate-alone)",
    ] {
        assert!(page.contains(part), "no {part}\nin\n{page}");
    }
    let page = text(&pages, "examples.md");
    assert!(page.contains("After 400 s, `plate.T` is 63.2 K."), "{page}");
    assert!(!page.contains("% Expect"), "{page}");
    let page = text(&pages, "guides/start.md");
    assert!(page.contains("[a plate](../heaters.md#plate)"), "{page}");
}

#[test]
fn faults_are_shown_with_their_parameters() {
    let place = Place::new();
    let faults = "  faults
    fault scaled % Lime covers the plate
      parameters
        share = {60, '%'}; % What still gets through
        odd = 1;
      end
      changes
        P = P*(1 - (1 - share)*odd*severity);
      end
    end
  end
end
";
    let path = "models/heaters/plate.scape";
    let before = std::fs::read_to_string(place.0.join(path)).unwrap();
    assert!(!text(&place.pages(), "heaters.md").contains("| Fault"));
    place.write(path, &(before.strip_suffix("end\n").unwrap().to_owned() + faults));
    let pages = place.pages();
    let page = text(&pages, "heaters.md");
    for wanted in ["| Fault", "scaled", "Lime covers the plate", "| `scaled.share` | `60` | `%` |"]
    {
        assert!(page.contains(wanted), "{wanted} is missing:\n{page}");
    }
    let messages: Vec<String> = pages.messages.iter().map(ToString::to_string).collect();
    assert!(messages.iter().any(|message| message.contains("scaled.odd")), "{messages:?}");
}

#[test]
fn a_changed_default_changes_the_page() {
    let place = Place::new();
    place.replace("models/heaters/plate.scape", "P = {50, 'W'}", "P = {0.05, 'kW'}");
    let page = text(&place.pages(), "heaters.md");
    assert!(page.contains("| `P` | `0.05` | `kW` | Electrical power |"), "{page}");
    assert!(!page.contains("| `P` | `50` | `W` |"), "{page}");
}

#[test]
fn a_choice_is_shown_with_its_enumeration_and_values() {
    let place = Place::new();
    place.write(
        "models/heaters/pace.scape",
        "enumeration pace
% How fast it warms up
  slow = 1    % With half the power
  quick = 2   % With all of it
end
",
    );
    place.replace(
        "models/heaters/plate.scape",
        "    P = {50, 'W'};   % Electrical power",
        "    P = {50, 'W'};   % Electrical power
    mode = heaters.pace.quick;   % How it is used
    lit = true;   % Has it a lamp?",
    );
    let page = text(&place.pages(), "heaters.md");
    for part in [
        "| `mode` | `heaters.pace.quick` | [`heaters.pace`](heaters.md#pace): `slow`, `quick` | \
         How it is used |",
        "| `lit` | `true` | `true or false` | Has it a lamp? |",
    ] {
        assert!(page.contains(part), "no {part}\nin\n{page}");
    }
}

#[test]
fn broken_links_are_errors() {
    for (file, from, to, line) in [
        ("models/heaters/plate.scape", "heaters.wires.wire", "heaters.wire", 3),
        ("models/heaters/plate.scape", "#how-it-works", "#how", 5),
        ("docs/start.md", "more/theory.md#one", "more/theory.md#two", 3),
        ("docs/start.md", "(heaters.plate)", "(heaters.plates)", 3),
        ("docs/start.md", "(#how-it-works)", "(#nowhere)", 4),
        ("docs/more/theory.md", "../start.md", "../../secret.md", 5),
    ] {
        let copy = Place::new();
        copy.replace(file, from, to);
        let pages = copy.pages();
        assert!(pages.has_errors());
        let [message] = pages.messages.as_slice() else { panic!("{:?}", pages.messages) };
        assert_eq!((code(message), message.severity), ("broken-link", Severity::Error));
        let name = file.rsplit('/').next().unwrap().to_owned();
        assert_eq!(place_of(message), (name, line), "{message}");
    }
    // A public component that disappears breaks the links to it.
    let copy = Place::new();
    copy.replace(
        "models/heaters/plate.scape",
        "component plate",
        "component (Hidden = true) plate",
    );
    assert!(copy.pages().messages.iter().any(|message| code(message) == "broken-link"));
}

#[test]
fn examples_with_other_results_are_errors() {
    for (from, to, wanted, line) in [
        ("63.2 K", "63.3 K", "is 63.21", 4),
        ("63.2 K", "63.2 J", "is in K, not in J", 4),
        ("plate.T", "plate.x", "has no variable `plate.x`", 4),
        ("63.2 K", "warm", "`warm` is not a number", 4),
        ("400 s", "400 m", "must be a time", 3),
        ("% Run: 400 s\n", "", "does not say how long it runs", 1),
        ("heaters.plate", "heaters.plat", "does not run", 1),
    ] {
        let copy = Place::new();
        copy.replace("examples/kettle.scape", from, to);
        let pages = copy.pages();
        assert!(pages.has_errors(), "{to}");
        let message = &pages.messages[0];
        assert_eq!(code(message), "failed-example");
        assert!(message.message.contains(wanted), "{message}");
        assert_eq!(place_of(message), ("kettle.scape".to_owned(), line), "{message}");
    }
    // A change of a component shows in the examples that use it.
    let copy = Place::new();
    copy.replace("models/heaters/plate.scape", "{50, 'W'}", "{60, 'W'}");
    assert!(copy.pages().has_errors());
}

#[test]
fn examples_with_one_title_have_links_of_their_own() {
    let place = Place::new();
    let kettle = FILES.iter().find(|(name, _)| *name == "examples/kettle.scape").unwrap().1;
    place.write("examples/pot.scape", &kettle.replace("component kettle", "component pot"));
    let pages = place.pages();
    assert!(!pages.has_errors(), "{:?}", pages.messages);
    let page = text(&pages, "README.md");
    // The second heading with one text has a number, as on GitHub.
    for link in ["(examples.md#a-plate-alone)", "(examples.md#a-plate-alone-1)"] {
        assert_eq!(page.matches(link).count(), 1, "{page}");
    }
}

#[test]
fn missing_descriptions_are_warnings() {
    let place = Place::new();
    place.replace("models/heaters/plate.scape", "   % Electrical power", "");
    let pages = place.pages();
    assert!(!pages.has_errors());
    let [message] = pages.messages.as_slice() else { panic!("{:?}", pages.messages) };
    assert_eq!((code(message), message.severity), ("undocumented", Severity::Warning));
    assert_eq!(place_of(message), ("plate.scape".to_owned(), 7));
}

#[test]
fn functions_and_enumerations_have_their_comments() {
    let place = Place::new();
    let function = "function [p, q] = shares(x)
% How a power is shared
% For a [plate](heaters.plate) with x from 0 to 1.
%
% Assumptions: none.
  definitions
    p = x;   % The first
    q = 1 - x;
  end
end
";
    let enumeration = "enumeration metal
% What a wire is made of
% Copper is the usual one.
  copper = 1   % Soft
  nichrome = 2 % Hot
end
";
    let class = "classdef mood < int32
% How a heater feels
  enumeration
    calm (0)
    angry (1)
  end
end
";
    place.write("models/heaters/shares.scape", function);
    place.write("models/heaters/metal.scape", enumeration);
    place.write("models/heaters/mood.m", class);
    let pages = place.pages();
    assert_eq!(pages.messages, []);
    let page = text(&pages, "heaters.md");
    for part in [
        "## `shares`\n\nHow a power is shared\nFor a [plate](heaters.md#plate) with x from 0 to 1.\n\n\
         **Assumptions:** none.\n\n```scape\n[p, q] = shares(x)\n```",
        "## `metal`\n\nWhat a wire is made of\nCopper is the usual one.\n\n| Choice |",
        "| `copper` | `1` | Soft |",
        "## `mood`\n\nHow a heater feels\n",
    ] {
        assert!(page.contains(part), "no {part}\nin\n{page}");
    }
    let page = text(&pages, "README.md");
    assert!(page.contains("| [`metal`](heaters.md#metal) | What a wire is made of |"), "{page}");

    place.replace("models/heaters/shares.scape", "% How a power is shared\n", "");
    place.replace(
        "models/heaters/shares.scape",
        "% For a [plate](heaters.plate) with x from 0 to 1.\n%\n% Assumptions: none.\n",
        "",
    );
    let pages = place.pages();
    let [message] = pages.messages.as_slice() else { panic!("{:?}", pages.messages) };
    assert_eq!((code(message), message.severity), ("undocumented", Severity::Warning));
    assert_eq!(place_of(message), ("shares.scape".to_owned(), 1));
}

#[test]
fn models_with_errors_have_no_pages() {
    let place = Place::new();
    place.replace("models/heaters/plate.scape", "{0.5, 'W/K'}*T", "{0.5, 'W'}*T");
    let errors = place.package().pages().unwrap_err();
    assert_eq!(place_of(&errors[0]).0, "plate.scape");
}

/// Every link in every page leads to a page and a heading that exist.
#[test]
fn links_between_the_pages_work() {
    let place = Place::new();
    let pages = place.pages();
    let headings = |text: &str| -> Vec<String> {
        let titles = text.lines().filter(|line| line.starts_with('#'));
        let name = |line: &str| {
            let line = line.trim_start_matches('#').trim().to_lowercase().replace(' ', "-");
            // Titles that are links have the text of the link.
            let line = line.split("](").next().unwrap().replace(['`', '[', '.'], "");
            line.replace('\\', "")
        };
        titles.map(name).collect()
    };
    let all: BTreeMap<&str, Vec<String>> = pages
        .files
        .iter()
        .map(|(path, bytes)| (path.as_str(), headings(&String::from_utf8_lossy(bytes))))
        .collect();
    let mut count = 0;
    for (path, bytes) in pages.files.iter().filter(|(path, _)| !path.contains(".svg")) {
        for rest in String::from_utf8_lossy(bytes).split("](").skip(1) {
            let target = rest.split(')').next().unwrap();
            if target.starts_with("https://") || target == "#" {
                continue;
            }
            let (file, title) = target.split_once('#').unwrap_or((target, ""));
            let mut parts: Vec<&str> = path.split('/').collect();
            if !file.is_empty() {
                parts.pop();
                for part in file.split('/') {
                    if part == ".." {
                        assert!(parts.pop().is_some(), "{path}: {target}");
                    } else {
                        parts.push(part);
                    }
                }
            }
            let file = parts.join("/");
            let known = all.get(file.as_str()).unwrap_or_else(|| panic!("{path}: {target}"));
            assert!(title.is_empty() || known.iter().any(|own| own == title), "{path}: {target}");
            count += 1;
        }
    }
    assert!(count >= 14, "only {count} links");
}
