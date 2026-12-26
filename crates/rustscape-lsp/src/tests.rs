//! Tests with many files and all places in them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rustscape::language::model::Workspace;
use rustscape::language::syntax::SyntaxKind;
use rustscape::{Diagnostic, Severity};

use crate::names::Target;
use crate::snapshot::{JOINED, Snapshot, is_file};
use crate::text::Text;
use crate::verilog::Verilog;
use crate::{complete, format, hover, rename};

/// Words of the language and of its options, which are no names.
const WORDS: [&str; 67] = [
    "Access",
    "Action",
    "Balancing",
    "Conversion",
    "Event",
    "ExternalAccess",
    "Hidden",
    "History",
    "Initial",
    "MaximumDelay",
    "Unit",
    "any",
    "assert",
    "branches",
    "component",
    "components",
    "connect",
    "connections",
    "definitions",
    "domain",
    "elsewhen",
    "entry",
    "enumeration",
    "equations",
    "events",
    "extrapolation",
    "false",
    "high",
    "in",
    "inputs",
    "faults",
    "fault",
    "changes",
    "intermediates",
    "interpolation",
    "linear",
    "low",
    "modecharts",
    "modechart",
    "mode",
    "modes",
    "nearest",
    "nodes",
    "nominal",
    "none",
    "observe",
    "outputs",
    "parameters",
    "priority",
    "private",
    "propagates",
    "protected",
    "public",
    "rate",
    "relative",
    "smooth",
    "transitions",
    "true",
    "value",
    "variables",
    "when",
    "blocks",
    "Energy",
    "stored",
    "lost",
    "imin",
    "imax",
];

#[test]
fn every_name_in_the_library_has_a_meaning() {
    let files = Snapshot::default();
    let mut names = files.names();
    let mut unknown: BTreeSet<String> = BTreeSet::new();
    let mut count = 0;
    for file in files.files.files() {
        let found = names.occurrences(file);
        let found: BTreeSet<usize> = found.iter().map(|found| found.span.start).collect();
        for token in file.parse().tree().root().tokens() {
            if token.kind() != SyntaxKind::Ident {
                continue;
            }
            count += 1;
            if !found.contains(&token.span().start) && !WORDS.contains(&token.text()) {
                let line = file.parse().line(token.span()).trim();
                unknown.insert(format!("{}: `{}` in `{line}`", file.path(), token.text()));
            }
        }
    }
    assert!(count > 5_000, "{count}");
    assert_eq!(unknown, BTreeSet::new());
}

const AXLE: &str = "domain axle
% A turning shaft
  parameters
    stiffness = {10, 'N*m/rad'};
  end
  variables
    speed = {0, 'rad/s'};
  end
  variables (Balancing = true)
    torque = {0, 'N*m'};
  end
end
";

const BASE: &str = "component (Hidden = true) base
  nodes
    shaft = parts.axle;
  end
  parameters (Access = private)
    hidden = 1;
  end
  parameters
    drag = {1, 'N*m*s/rad'}; % Drag
  end
  variables
    load = {0, 'N*m'};
    slip = {0, 'rad/s'};
  end
  branches
    load : shaft.torque -> *;
  end
  equations
    slip == hidden*shaft.speed;
  end
end
";

const BRAKE: &str = "import parts.base as start;
import tools.*;

component brake < start(drag = {2, 'N*m*s/rad'}, slip.value = {1, 'rad/s'})
% A brake with three states
  parameters
    state = grip.loose; % State
    count = 3;
  end
  parameters (Access = private)
    [low, high] = limits(twice(count));
    hidden = high - low;
  end
  outputs
    heat = {0, 'W'};
  end
  modecharts (ExternalAccess = observe)
    pad = modechart
      modes
        mode open
          equations
            load == {0, 'N*m'};
          end
        end
        mode closed
          equations
            let
              slip = -shaft.speed;
              factor = if state == grip.firm, 2 else 1 end;
            in
              load == factor*drag*slip + 0*hidden*slip*drag;
            end
          end
        end
      end
      transitions
        open -> closed : time > {1, 's'};
        closed -> open : slip > {9, 'rad/s'};
      end
    end
  end
  equations
    heat == load*slip*(if pad == 1, 1 else 0 end);
  end
  annotations
    [count, drag] : ExternalAccess = observe;
    UILayout = [UIGroup('All', count, state)];
  end
end

function y = twice(x)
  definitions
    half = x;
    y = 2*half;
  end
end

enumeration grip
  loose = 0 % Loose
  firm = 1
end
";

const LIMITS: &str = "function [least, most] = limits(x)
  definitions
    least = min(x, 0);
    most = max(x, 0);
  end
end
";

const TRAIN: &str = "component train
  parameters
    size = 2;
  end
  for k = 1:size
    components
      wheel(k) = parts.brake(count = k, drag = {k, 'N*m*s/rad'});
    end
  end
  for k = 1:size-1
    connections
      connect(wheel(k).shaft, wheel(k+1).shaft);
    end
  end
  components
    rest = parts.rest;
  end
  variables
    sum = {0, 'W'};
  end
  equations
    sum == wheel(1).heat + wheel(size).heat;
  end
  connections
    connect(wheel(1).shaft, rest.shaft);
  end
end
";

const REST: &str = "component rest
  nodes
    shaft = parts.axle;
  end
  variables
    torque = {0, 'N*m'};
  end
  branches
    torque : shaft.torque -> *;
  end
  equations
    shaft.speed == {0, 'rad/s'};
  end
end
";

const VALVE: &str = "component valve
  components
    source = foundation.electrical.sources.dc_voltage;
    drain = leak(g = {2, 'S'});
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(source.p, drain.a);
    connect(source.n, drain.c, ground.V);
  end
end
";

const LEAK: &str = "`include \"disciplines.vams\"
`define FLOW(x) (g*(x))
module leak(a, c);
    inout a, c;
    electrical a, c;
    electrical [0:1] inner;
    (* units = \"S\" *) parameter real g = 1 from (0:inf);
    parameter integer n = 2;
    aliasparam conductance = g;
    localparam real part = g/n;
    branch (a, c) path;
    genvar k;
    analog function real same;
        input x; real x;
        same = x;
    endfunction
    tiny #(.r(part)) one(.p(a), .q(inner[0]));
    \\foundation.electrical.elements.resistor #(.R(n)) two(.p(inner[1]), .n(c));
    analog begin : main
        real v;
        v = V(path);
        I(path) <+ `FLOW(same(v))*0 + one.r*0;
        I(inner[0]) <+ 0;
        I(inner[1]) <+ 0;
    end
endmodule
module tiny(p, q);
    inout electrical p, q;
    parameter real r = 1;
    analog I(p, q) <+ V(p, q)/r;
endmodule
";

const FILES: [(&str, &str); 8] = [
    ("parts/axle.scape", AXLE),
    ("parts/base.scape", BASE),
    ("parts/brake.scape", BRAKE),
    ("parts/rest.scape", REST),
    ("tools/limits.scape", LIMITS),
    ("train.scape", TRAIN),
    ("valve.scape", VALVE),
    ("leak.va", LEAK),
];

fn path(name: &str) -> String {
    if cfg!(windows) {
        format!("C:\\project\\{}", name.replace('/', "\\"))
    } else {
        format!("/project/{name}")
    }
}

/// The files above without any on a disk.
fn project() -> Snapshot {
    let root = path("").trim_end_matches(['/', '\\']).into();
    let mut files = Snapshot { files: Workspace::open(&[root]), ..Snapshot::default() };
    for (name, text) in FILES {
        if name.ends_with("scape") {
            assert!(files.files.set(&path(name), text));
        } else {
            files.unsaved.insert(path(name), Text::new(text));
        }
    }
    let program = files.project(&[path("leak.va")]).parse();
    files.programs.insert(JOINED.to_owned(), Arc::new(Verilog::new(&program)));
    let modules = files.modules(&[path("leak.va")]);
    files.files.set_foreign(vec![Arc::new(modules)]);
    files
}

fn mistakes(files: &Snapshot) -> Vec<Diagnostic> {
    let mut files = files.files.clone();
    for path in files.pending() {
        let found = files.check(&path).unwrap().run();
        files.accept(found);
    }
    // The directory does not exist.
    let is_error = |message: &Diagnostic| {
        message.severity == Severity::Error && message.code.as_deref() != Some("unreadable")
    };
    files.messages().into_iter().filter(is_error).collect()
}

fn texts(files: &Snapshot) -> BTreeMap<String, String> {
    let own = files.files.files().filter(|f| !f.is_builtin() && f.interface().is_none());
    let scape = own.map(|f| (f.path().to_owned(), f.parse().tree().source().to_owned()));
    let others = files.unsaved.iter().map(|(path, text)| (path.clone(), text.source().to_owned()));
    scape.chain(others).collect()
}

/// The project after a change that the editor makes.
fn applied(files: &Snapshot, renaming: &rename::Renaming, name: &str) -> Snapshot {
    let mut texts = texts(files);
    let mut changes = BTreeMap::new();
    for (path, spans) in &renaming.edits {
        let mut spans = spans.clone();
        spans.sort_by_key(|span| std::cmp::Reverse(span.start));
        let mut text = texts.remove(path).unwrap();
        for span in spans {
            text.replace_range(span.start..span.end, name);
        }
        changes.insert(path.clone(), Some(text));
    }
    if let Some((from, to)) = &renaming.moved {
        let text = changes.insert(from.clone(), None).flatten();
        changes.insert(to.clone(), text);
    }
    let mut new = files.with_changes(&changes);
    let modules = new.modules(&[path("leak.va")]);
    new.files.set_foreign(vec![Arc::new(modules)]);
    new
}

#[test]
fn the_project_has_no_mistakes() {
    // Otherwise the tests below would show little.
    let mistakes = mistakes(&project());
    let shown: Vec<String> = mistakes.iter().map(ToString::to_string).collect();
    assert_eq!(shown, Vec::<String>::new());
}

/// Everything that is declared gets another name and then its old one. Between
/// that the project has no mistakes, and after it all texts are as before.
#[test]
fn renames_everything_and_back() {
    let files = project();
    let before = texts(&files);
    let targets = |files: &Snapshot| -> BTreeSet<Target> {
        let mut names = files.names();
        let own = files.files.files().filter(|f| is_file(f.path()) && f.interface().is_none());
        let mut found: BTreeSet<Target> =
            own.flat_map(|file| names.occurrences(file)).map(|found| found.target).collect();
        found.extend(files.programs.values().flat_map(|program| program.symbols.keys().cloned()));
        found.retain(|target| matches!(target, Target::Declared(path, _) if is_file(path)));
        found
    };
    let all = targets(&files);
    let mut count = 0;
    for target in all {
        let Target::Declared(path, start) = &target else { continue };
        let old = files.name_of(&target).unwrap();
        if old == "FLOW" {
            assert!(rename::prepare(&files, path, *start).is_err());
            continue;
        }
        let renaming = rename::rename(&files, path, *start, "fresh");
        if old == "g" {
            // A macro contains it, in which it has only this meaning.
            assert_eq!(renaming.as_ref().map(|r| r.edits.len()), Ok(2));
        }
        let renaming = renaming.unwrap_or_else(|reason| panic!("{old}: {reason}"));
        let new = applied(&files, &renaming, "fresh");
        let mistakes = mistakes(&new);
        assert!(mistakes.is_empty(), "{old}: {}", mistakes[0]);
        let places = files.references(&target);
        let (place, first) = places.iter().next().unwrap();
        let moved = renaming.moved.as_ref().filter(|(from, _)| from == place);
        let place = moved.map_or(place, |(_, to)| to);
        let first = first.iter().find(|found| found.alias.is_none()).unwrap();
        let back = rename::rename(&new, place, first.span.start, &old);
        let back = back.unwrap_or_else(|reason| panic!("{old} again: {reason}"));
        assert_eq!(texts(&applied(&new, &back, &old)), before, "{old}");
        count += 1;
    }
    assert!(count > 50, "{count}");
}

/// No place in a file makes anything panic, whatever is missing after it.
#[test]
fn answers_at_every_place() {
    let whole = project();
    for (name, text) in FILES {
        let path = path(name);
        for offset in 0..=text.len() {
            drop(hover::hover(&whole, &path, offset));
            drop(complete::complete(&whole, &path, offset, true));
            drop(rename::prepare(&whole, &path, offset));
        }
        for end in (0..text.len()).step_by(5) {
            let change = BTreeMap::from([(path.clone(), Some(text[..end].to_owned()))]);
            let files = whole.with_changes(&change);
            drop(hover::hover(&files, &path, end));
            drop(complete::complete(&files, &path, end, false));
            drop(files.at(&path, end.saturating_sub(1)));
            drop(format::format(&text[..end]));
        }
    }
}

#[test]
fn does_not_follow_circles() {
    let mut files = Snapshot::default();
    files.files.set("a.scape", "component a < b\n parameters\n x = 1;\n end\nend\n");
    files.files.set("b.scape", "component b < a\n equations\n x == y;\n end\nend\n");
    let text = files.text("b.scape").unwrap();
    let place = text.source().find('x').unwrap();
    assert!(hover::hover(&files, "b.scape", place).is_some());
    assert!(files.at("b.scape", text.source().find('y').unwrap()).is_none());
}
