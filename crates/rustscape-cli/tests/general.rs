//! Help, versions and wrong arguments.

mod common;

use common::{Directory, RC, repository};

#[test]
fn help_and_version_exist_for_every_command() {
    let here = Directory::new();
    let version = format!("rustscape {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(here.run(&["--version"]).with(0).output, version);
    let overview = here.run(&["--help"]).with(0).output;
    assert!(overview.contains("exit codes"));
    for name in ["check", "run", "fmt"] {
        assert!(overview.contains(&format!("\n  {name} ")), "{overview}");
        assert_eq!(here.run(&[name, "--version"]).with(0).output, version);
        let help = here.run(&[name, "--help"]).with(0);
        assert!(help.output.contains(&format!("usage: rustscape {name} ")), "{help:?}");
        assert!(help.output.contains("--help") && help.errors.is_empty(), "{help:?}");
        assert_eq!(here.run(&["help", name]).with(0).output, help.output);
        // Even if something else is wrong.
        here.run(&[name, "nowhere", "-h"]).with(0);
        assert!(help.output.lines().all(|line| line.chars().count() <= 100));
    }
}

#[test]
fn wrong_arguments_are_explained() {
    let here = Directory::with(&[("rc.scape", RC)]);
    for (arguments, part) in [
        (&[][..], "say what to do"),
        (&["simulate"], "no command `simulate`"),
        (&["--verbose"], "no option `--verbose`"),
        (&["help", "me"], "no command `me`"),
        (&["--version", "2"], "too many"),
        (&["check", "--fromat", "json"], "--format"),
        (&["check", "--format", "xml"], "`text` or `json`"),
        (&["check", "--format"], "needs a value"),
        (&["check", "--format=text", "--format=json"], "twice"),
        (&["check", "nowhere"], "cannot open `nowhere`"),
        (&["check", "rc.scape", "--library", "nowhere"], "cannot open `nowhere`"),
        (&["fmt", "--check=yes"], "takes no value"),
        (&["fmt", "nowhere.scape"], "cannot open"),
        (&["run"], "name a model file"),
        (&["run", "nowhere.scape"], "cannot open"),
        (&["run", "rc.scape", "rc", "more"], "too many"),
        (&["run", "rc.scape", "--set", "R"], "NAME=VALUE"),
        (&["run", "rc.scape", "--set", "=5"], "NAME=VALUE"),
        (&["run", "rc.scape", "--set", "R= "], "NAME=VALUE"),
        (&["run", "rc.scape", "--stop", "5 V"], "`5 V`"),
        (&["run", "rc.scape", "--stop", "-1"], "positive time"),
        (&["run", "rc.scape", "--stop", "inf"], "positive time"),
        (&["run", "rc.scape", "--stop", "soon"], "positive time"),
        (&["run", "rc.scape", "--interval", "0 s"], "positive time"),
        (&["run", "rc.scape", "--events"], "--interval"),
        (&["run", "rc.scape", "--rtol", "0"], "positive number"),
        (&["run", "rc.scape", "--atol", "nan"], "positive number"),
        (&["run", "rc.scape", "--method", "euler"], "backward-euler"),
        (&["run", "rc.scape", "-o", "run.xls"], ".parquet"),
        (&["run", "rc.scape", "-o", "nowhere/run.csv"], "cannot write"),
    ] {
        let done = here.run(arguments).with(2);
        assert!(done.output.is_empty(), "{arguments:?}: {done:?}");
        assert!(done.errors.starts_with("error: "), "{arguments:?}: {done:?}");
        assert!(done.errors.contains(part), "{arguments:?}: {done:?}");
    }
}

#[test]
fn two_dashes_end_the_options() {
    let here = Directory::with(&[("--check.scape", "component x\nend\n")]);
    assert_eq!(here.run(&["fmt", "--check", "--", "--check.scape"]).errors, "");
    here.run(&["check", "--", "--check.scape"]).with(1);
}

#[cfg(unix)]
#[test]
fn arguments_need_not_be_text() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let here = Directory::with(&[("rc.scape", RC)]);
    let odd = OsStr::from_bytes(b"\xff.scape");
    here.run(&[OsStr::new("check"), odd]).with(2);
    here.run(&[OsStr::new("run"), OsStr::new("rc.scape"), odd]).with(1);
    here.run(&[OsStr::new("run"), OsStr::new("rc.scape"), OsStr::new("--set"), odd]).with(2);
    here.run(&[OsStr::from_bytes(b"--\xff=1")]).with(2);
    here.run(&[OsStr::new("run"), OsStr::from_bytes(b"--set=\xff")]).with(2);
}

/// The packages that the command consists of, with their directories.
fn packages() -> Vec<(String, std::path::PathBuf)> {
    let run = |program: &str, arguments: &[&str]| {
        let mut command = std::process::Command::new(program);
        let done = command.args(arguments).current_dir(repository()).output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8(done.stdout).unwrap()
    };
    let compiler = run("rustc", &["-vV"]);
    let host = compiler.lines().find_map(|line| line.strip_prefix("host: ")).unwrap();
    let options = ["metadata", "--offline", "--locked", "--format-version=1", "--filter-platform"];
    let data = run(env!("CARGO"), &[&options[..], &[host]].concat());
    let data: serde_json::Value = serde_json::from_str(&data).unwrap();
    let packages = data["packages"].as_array().unwrap();
    let nodes = data["resolve"]["nodes"].as_array().unwrap();
    let first = packages.iter().find(|package| package["name"] == "rustscape-cli").unwrap();
    let mut open = vec![&first["id"]];
    let mut reached: Vec<&serde_json::Value> = Vec::new();
    while let Some(id) = open.pop() {
        if reached.contains(&id) {
            continue;
        }
        reached.push(id);
        let node = nodes.iter().find(|node| node["id"] == *id).unwrap();
        for dependency in node["deps"].as_array().unwrap() {
            // Those of tests and build scripts are not part of it.
            let kinds = dependency["dep_kinds"].as_array().unwrap();
            if kinds.iter().any(|kind| kind["kind"].is_null()) {
                open.push(&dependency["pkg"]);
            }
        }
    }
    let used = packages.iter().filter(|package| reached.contains(&&package["id"]));
    used.map(|package| {
        let manifest = std::path::Path::new(package["manifest_path"].as_str().unwrap());
        (package["name"].as_str().unwrap().to_owned(), manifest.parent().unwrap().to_owned())
    })
    .collect()
}

/// The command works offline because nothing in it can open a connection. Only
/// `rustscape package` starts other programs that fetch packages, `diff` starts a
/// Git that may use no protocol, and only `run --watch` listens, to nobody but
/// this computer.
#[test]
fn no_dependency_uses_the_network() {
    const SOCKETS: [&str; 6] =
        ["TcpStream", "TcpListener", "UdpSocket", "UnixStream", "UnixListener", "ToSocketAddrs"];
    fn search(directory: &std::path::Path, words: &[&str], found: &mut Vec<String>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                search(&path, words, found);
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
                let code = text.lines().filter(|line| !line.trim_start().starts_with("//"));
                for line in code.filter(|line| words.iter().any(|name| line.contains(name))) {
                    let path = path.display().to_string().replace('\\', "/");
                    found.push(format!("{path}: {line}"));
                }
            }
        }
    }
    let packages = packages();
    let names: Vec<&str> = packages.iter().map(|(name, _)| name.as_str()).collect();
    assert!(names.contains(&"parquet") && names.contains(&"rustscape-solve"), "{names:?}");
    for name in ["socket2", "mio", "tokio", "hyper", "ureq", "curl", "reqwest", "rustls"] {
        assert!(!names.contains(&name), "{name}");
    }
    let mut found = Vec::new();
    for (_, directory) in &packages {
        search(&directory.join("src"), &SOCKETS, &mut found);
    }
    let (watch, other): (Vec<_>, Vec<_>) =
        found.drain(..).partition(|own| own.contains("rustscape-cli/src/watch.rs: "));
    assert!(other.is_empty(), "{}", other.join("\n"));
    let calls: Vec<&String> = watch.iter().filter(|own| own.contains("::bind(")).collect();
    assert!(matches!(&calls[..], [own] if own.contains("bind((Ipv4Addr::LOCALHOST, 0))")));
    assert!(!watch.iter().any(|own| own.contains("connect")), "{}", watch.join("\n"));
    for (name, directory) in packages.iter().filter(|(name, _)| name.starts_with("rustscape")) {
        search(&directory.join("src"), &["Command::new"], &mut found);
        // A `git` and a `curl` for packages, a `git` that reads commits, and on Windows what ends them with all that they
        // started; the process around an isolated simulation unit; and nowhere
        // else anything.
        let expected = match name.as_str() {
            "rustscape-pkg" => 4,
            "rustscape-fmi" => 1,
            _ => 0,
        };
        if name == "rustscape-pkg" {
            let text = std::fs::read_to_string(directory.join("src/revision.rs")).unwrap();
            assert_eq!(text.matches("Command::new").count(), 1);
            assert!(text.contains(".env(\"GIT_ALLOW_PROTOCOL\", \"none\")"));
            assert!(text.contains(".env(\"GIT_NO_LAZY_FETCH\", \"1\")"));
        }
        assert_eq!(found.len(), expected, "{name}: {}", found.join("\n"));
        found.clear();
    }
}
