//! The terms that explain a value add up to it, for the parts of the library and
//! of the packages.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape::Diagnostic;
use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::solver::{
    Determination, ExplainedValue, MomentRecorder, Settings, Simulator, SpanRecorder,
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn text(messages: &[Diagnostic]) -> String {
    messages.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// The model files below a folder, sorted.
fn files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|end| end == "scape") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The duration that an example gives, as in `% Run: 5 ms`, or a second.
fn duration(text: &str) -> f64 {
    let line = text.lines().find_map(|line| line.trim().strip_prefix("% Run:"));
    let Some((number, unit)) = line.and_then(|line| line.trim().split_once(' ')) else {
        return 1.0;
    };
    let factor = match unit {
        "s" => 1.0,
        "ms" => 1e-3,
        "us" => 1e-6,
        "ns" => 1e-9,
        "min" => 60.0,
        "h" | "hr" => 3600.0,
        other => panic!("unknown unit {other}"),
    };
    number.parse::<f64>().unwrap() * factor
}

/// What was explained so far.
#[derive(Default)]
struct Seen {
    values: usize,
    terms: usize,
    groups: usize,
    unsolved: usize,
    failures: Vec<String>,
}

impl Seen {
    /// Checks an answer. `accurate` is the size of what the solver leaves open.
    fn check(&mut self, model: &str, own: &ExplainedValue) {
        self.values += 1;
        self.terms += own.terms.len();
        let largest = own.terms.iter().fold(own.value.abs(), |size, own| size.max(own.value.abs()));
        let accurate = 1e-5 * largest + 1e-6 * own.quantity.size;
        let mut wrong = |what: &str| {
            self.failures.push(format!("{model}: {what}\n{own}  remainder {:e}", own.remainder));
        };
        let determined =
            matches!(own.determination, Determination::Equation | Determination::Group);
        if determined && own.equation.is_none() {
            wrong("no equation");
        }
        if own.remainder.is_nan() || own.remainder.abs() > accurate {
            wrong("the terms do not add up");
        }
        if own.equation.as_ref().is_some_and(|equation| equation.component.is_empty()) {
            wrong("no component");
        }
        if let Some(group) = &own.group {
            self.groups += 1;
            let sum: f64 = group.shares.iter().map(|own| own.1).sum();
            let size = group.shares.iter().fold(0.0_f64, |size, own| size.max(own.1.abs()));
            if !group.shares.is_empty()
                && (sum.is_nan()
                    || (sum - own.value).abs() > 1e-6 * size + 1e-7 * own.quantity.size)
            {
                wrong("the shares of the group do not add up");
            }
        }
        self.unsolved += usize::from(determined && !own.solved);
        if let Some(rate) = &own.rate {
            self.check(model, rate);
        }
    }

    /// Runs a model and explains all its variables at the end.
    fn run(&mut self, name: &str, project: &Project, part: &str, time: f64) -> Result<(), String> {
        let model = project.model(part, &[]).map_err(|errors| text(&errors))?;
        let compiled = compile(&model, &Options::default()).map_err(|errors| text(&errors))?;
        let settings = Settings { max_step: Some(time / 50.0), ..Settings::default() };
        let mut run =
            Simulator::new(Arc::new(compiled), settings).map_err(|errors| text(&errors))?;
        let recorder = MomentRecorder::new(&mut run, "", time);
        run.set_watcher(Some(recorder.watcher()));
        run.advance(time).map_err(|errors| text(&errors))?;
        let count = run.model().symbol_count();
        let names: Vec<String> =
            (0..count).map(|k| run.model().name(run.model().symbol_at(k))).collect();
        for variable in names.iter().filter(|own| !own.contains('#')) {
            match run.explain_value(variable, &recorder) {
                Ok(own) => self.check(name, &own),
                Err(errors) => self.failures.push(format!("{name} {variable}: {}", text(&errors))),
            }
        }
        Ok(())
    }

    #[track_caller]
    fn finish(&self) {
        println!(
            "{} values, {} terms, {} groups, {} equations not solved for the variable",
            self.values, self.terms, self.groups, self.unsolved
        );
        let first: Vec<&str> = self.failures.iter().take(30).map(String::as_str).collect();
        assert!(first.is_empty(), "{} failures\n{}", self.failures.len(), first.join("\n"));
    }
}

fn library() -> PathBuf {
    root().join("crates/rustscape-lang/library")
}

fn example(project: Project, path: &Path, seen: &mut Seen) {
    let name = path.file_stem().unwrap().to_str().unwrap();
    let source = std::fs::read_to_string(path).unwrap();
    let time = duration(&source);
    let project = project.source(format!("{name}.scape"), source);
    seen.run(name, &project, name, time).unwrap_or_else(|errors| panic!("{name}: {errors}"));
}

#[test]
fn every_value_in_the_examples_of_the_library_is_explained() {
    let mut seen = Seen::default();
    for path in files(&library().join("examples")) {
        example(Project::new(), &path, &mut seen);
    }
    seen.finish();
}

/// Changes in an example of which too much is not explained. `project` has what the
/// example needs.
fn unexplained(project: Project, path: &Path, count: &mut usize) -> Vec<String> {
    let name = path.file_stem().unwrap().to_str().unwrap();
    let source = std::fs::read_to_string(path).unwrap();
    let time = duration(&source);
    let model = project.source(format!("{name}.scape"), source).model(name, &[]).unwrap();
    let compiled = Arc::new(compile(&model, &Options::default()).unwrap());
    let names: Vec<String> = (0..compiled.symbol_count())
        .filter(|k| compiled.is_unknown(compiled.symbol_at(*k)))
        .map(|k| compiled.name(compiled.symbol_at(k)))
        .filter(|own| !own.contains('#') && !own.starts_with("der("))
        .collect();
    let mut doubtful = Vec::new();
    for variable in names.iter().step_by(names.len().div_ceil(2)) {
        let mut run = Simulator::new(Arc::clone(&compiled), Settings::default()).unwrap();
        let recorder = SpanRecorder::new(&mut run, variable, 0.3 * time, time).unwrap();
        run.set_watcher(Some(recorder.watcher()));
        run.advance(time).unwrap();
        let own = run.explain_change(&recorder).unwrap_or_else(|e| panic!("{name}: {}", text(&e)));
        let change = own.after - own.before;
        let sum: f64 = own.causes.iter().map(|cause| cause.contribution).sum();
        let sizes = own.causes.iter().map(|cause| cause.contribution.abs());
        let size = sizes.fold(change.abs(), f64::max);
        assert!((sum + own.remainder - change).abs() <= 1e-9 * size, "{name}\n{own}");
        *count += 1;
        // An answer may only be doubtful where large causes cancel each other, or the
        // change is far below the size of the variable.
        if own.doubtful && own.remainder.abs() > (1e-2 * size).max(1e-4 * own.quantity.size) {
            doubtful.push(format!("{name}: {own}"));
        }
    }
    doubtful
}

#[test]
fn changes_in_the_examples_are_explained() {
    let mut count = 0;
    let list: Vec<String> = files(&library().join("examples"))
        .iter()
        .flat_map(|path| unexplained(Project::new(), path, &mut count))
        .collect();
    assert!(list.is_empty(), "{} of {count}:\n{}", list.len(), list.join("\n"));
    assert!(count > 100, "{count}");
}

/// The examples of the packages, each with a project that has all packages.
fn package_examples() -> Vec<(Project, PathBuf)> {
    let packs = root().join("packs");
    let mut names: Vec<PathBuf> =
        std::fs::read_dir(&packs).unwrap().map(|entry| entry.unwrap().path()).collect();
    names.retain(|path| path.join("models").is_dir());
    names.sort();
    let project = || names.iter().fold(Project::new(), |all, path| all.root(path.join("models")));
    let paths = names.iter().flat_map(|path| files(&path.join("examples")));
    paths.map(|path| (project(), path)).collect()
}

#[test]
fn every_value_in_the_examples_of_the_packages_is_explained() {
    let mut seen = Seen::default();
    for (project, path) in package_examples() {
        example(project, &path, &mut seen);
    }
    seen.finish();
}

#[test]
fn changes_in_the_examples_of_the_packages_are_explained() {
    let mut count = 0;
    let list: Vec<String> = package_examples()
        .into_iter()
        .flat_map(|(project, path)| unexplained(project, &path, &mut count))
        .collect();
    assert!(list.is_empty(), "{} of {count}:\n{}", list.len(), list.join("\n"));
    assert!(count > 50, "{count}");
}

/// Something at a port that is neither stiff nor weak: the across variable, what
/// flows, what is there without a flow, and how much a flow changes it.
const ENDS: [(&str, &str, &str, &str, &str); 8] = [
    ("electrical.electrical", "v", "i", "{1, 'V'}", "{1, 'Ohm'}"),
    ("electrical.three_phase", "V", "I", "{[1, 2, -3], 'V'}", "{1, 'Ohm'}"),
    ("thermal.thermal", "T", "Q", "{10, 'K'}", "{0.1, 'K/W'}"),
    ("magnetic.magnetic", "mmf", "phi", "{1, 'A'}", "{1e6, 'A/Wb'}"),
    ("mechanical.rotational.rotational", "w", "t", "{1, 'rad/s'}", "{1, 'rad/(s*N*m)'}"),
    ("mechanical.translational.translational", "v", "f", "{0.01, 'm/s'}", "{1e-3, 'm/(s*N)'}"),
    ("rotational.rotational", "w", "t", "{1, 'rad/s'}", "{1, 'rad/(s*N*m)'}"),
    ("translational.translational", "v", "f", "{0.01, 'm/s'}", "{1e-3, 'm/(s*N)'}"),
];

/// Fluids end in a reservoir.
const FLUIDS: [&str; 5] =
    ["gas", "isothermal_liquid", "moist_air", "thermal_liquid", "two_phase_fluid"];

/// The nodes that a component and what it extends declare, with their domains.
fn nodes(sources: &BTreeMap<String, String>, name: &str) -> Vec<(String, String)> {
    let Some(text) = sources.get(name) else { return Vec::new() };
    let line = text.lines().find(|line| line.trim_start().starts_with("component")).unwrap_or("");
    let base = line.split_once('<').map_or("", |(_, base)| base.trim());
    let base = base.split(['%', ' ', '(']).next().unwrap_or("");
    // An imported name can be written without its package.
    let imports = text.lines().filter_map(|line| line.trim().strip_prefix("import "));
    let mut full = imports.filter_map(|own| {
        let own = own.split(';').next()?.trim();
        let name = own.strip_suffix('*').map(|package| format!("{package}{base}"));
        name.or_else(|| own.ends_with(&format!(".{base}")).then(|| own.to_owned()))
    });
    let full = full.find(|own| sources.contains_key(own));
    let mut found = nodes(sources, full.as_deref().unwrap_or(base));
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        match line {
            "nodes" => inside = true,
            "end" => inside = false,
            _ if inside => {
                let own = line.split(';').next().unwrap_or("");
                if let Some((node, domain)) = own.split_once(" = ") {
                    found.push((node.trim().to_owned(), domain.trim().to_owned()));
                }
            }
            _ => {}
        }
    }
    found
}

/// A bench with something at each port of a part. Some ports are only there with
/// certain parameters.
fn bench(sources: &BTreeMap<String, String>, name: &str, without: &[String]) -> (Project, String) {
    let mut project = Project::new();
    let mut parts = format!("  part = {name};\n");
    let mut wires = String::new();
    for (k, (node, domain)) in nodes(sources, name).iter().enumerate() {
        let short = domain.trim_start_matches("foundation.");
        if without.contains(node) {
            continue;
        }
        let own = ENDS.iter().find(|end| end.0 == short);
        if let Some((_, across, through, rest, slope)) = own {
            let base = if short == "thermal.thermal" { "{293.15, 'K'} + " } else { "" };
            let text = format!(
                "component end_{k}
  nodes
    A = {domain};
  end
  variables
    flow = {rest}/({slope})*0;
  end
  branches
    flow : A.{through} -> *;
  end
  equations
    A.{across} == {base}{rest}*{k} + {slope}*flow;
  end
end"
            );
            project = project.source(format!("end_{k}.scape"), text);
            writeln!(parts, "  stop_{k} = end_{k};").unwrap();
        } else if let Some(fluid) = FLUIDS.iter().find(|own| short.starts_with(**own)) {
            let pressure = 101_325 + 1000 * k;
            let part = format!("foundation.{fluid}.elements.reservoir");
            writeln!(parts, "  stop_{k} = {part}(p0 = {{{pressure}, 'Pa'}});").unwrap();
        } else {
            continue;
        }
        writeln!(wires, "  connect(part.{node}, stop_{k}.A);").unwrap();
    }
    let text =
        format!("component bench\n components\n{parts} end\n connections\n{wires} end\nend\n");
    (project, text)
}

/// Each part with something at its ports, and with nothing at its inputs. Some
/// need more than that to run, as those that others extend.
#[test]
fn every_value_in_single_parts_is_explained() {
    let packs = std::fs::read_dir(root().join("packs")).unwrap();
    let mut roots: Vec<PathBuf> = packs
        .map(|entry| entry.unwrap().path().join("models"))
        .filter(|own| own.is_dir())
        .collect();
    roots.sort();
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    for root in roots.iter().cloned().chain([library()]) {
        for path in files(&root) {
            let own = path.strip_prefix(&root).unwrap().with_extension("");
            let name: Vec<&str> = own.iter().map(|part| part.to_str().unwrap()).collect();
            if name[0] != "examples" {
                sources.insert(name.join("."), std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    let mut seen = Seen::default();
    let mut others: Vec<String> = Vec::new();
    let mut ran = 0;
    for (name, text) in &sources {
        let line = text.lines().find(|line| line.trim_start().starts_with("component"));
        if line.is_none_or(|line| line.contains("Hidden = true")) {
            continue;
        }
        let mut without: Vec<String> = Vec::new();
        // No step is longer than the delay of a line, which is a nanosecond.
        let duration = if name.starts_with("rf.") { 50e-9 } else { 0.01 };
        let result = loop {
            let (project, bench) = bench(&sources, name, &without);
            let project = roots.iter().fold(project, Project::root);
            let result = seen.run(name, &project.source("bench.scape", bench), "bench", duration);
            let missing = result.as_ref().err().and_then(|error| {
                error.lines().next()?.split_once("` has no member `")?.1.split('`').next()
            });
            match missing {
                Some(node) if !without.iter().any(|own| own == node) => {
                    without.push(node.to_owned());
                }
                _ => break result,
            }
        };
        match result {
            Ok(()) => ran += 1,
            Err(error) => others.push(format!("{name}: {}", error.lines().next().unwrap_or(""))),
        }
    }
    println!("{ran} parts ran, {} did not:\n{}", others.len(), others.join("\n"));
    assert!(ran > 500, "{ran}");
    seen.finish();
}
