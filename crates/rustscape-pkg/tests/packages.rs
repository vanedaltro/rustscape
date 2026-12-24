//! Whole projects with packages from directories, archives and repositories.
//! Everything is on this computer.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use flate2::{Compression, write::GzEncoder};
use rustscape_ir::Diagnostic;
use rustscape_pkg::{Change, Install, LOCK, MANIFEST, Package, Project, Update};

/// A directory that is removed at the end of a test.
struct Place(PathBuf);

impl Place {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("pkg-{}-{number}", std::process::id());
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap()
    }

    /// A package with one component whose value tells its version.
    fn package(&self, directory: &str, name: &str, version: &str, needs: &str) {
        for (path, bytes) in files(name, version, needs) {
            self.write(&format!("{directory}/{path}"), bytes);
        }
    }

    fn project(&self, needs: &str) -> Project {
        let text = "[package]\nname = \"bench\"\nversion = \"0.1.0\"\n[dependencies]\n";
        self.write(&format!("bench/{MANIFEST}"), text.to_owned() + needs);
        Project::open(self.0.join("bench")).unwrap()
    }

    fn git(&self, directory: &str, arguments: &[&str]) -> String {
        let mut command = Command::new("git");
        for name in ["GIT_AUTHOR", "GIT_COMMITTER"] {
            command.env(format!("{name}_NAME"), "Test");
            command.env(format!("{name}_EMAIL"), "test@example.org");
            command.env(format!("{name}_DATE"), "2026-01-01T00:00:00Z");
        }
        let done = command
            .env("GIT_CONFIG_GLOBAL", self.0.join("no-config"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .current_dir(self.0.join(directory))
            .args(arguments)
            .output()
            .unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8(done.stdout).unwrap().trim().to_owned()
    }

    /// A repository with a tag for each version.
    fn repository(&self, name: &str, versions: &[(&str, &str)]) {
        std::fs::create_dir_all(self.0.join(name)).unwrap();
        self.git(name, &["init", "--quiet", "--initial-branch=main"]);
        for (version, needs) in versions {
            self.package(name, name, version, needs);
            self.git(name, &["add", "."]);
            self.git(name, &["commit", "--quiet", "--message", version]);
            self.git(name, &["tag", &format!("v{version}")]);
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn files(name: &str, version: &str, needs: &str) -> Vec<(String, Vec<u8>)> {
    let number = version.replace('.', "");
    let manifest =
        format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n[dependencies]\n{needs}");
    let model = format!("component part\n  outputs\n    y = {number};\n  end\nend\n");
    vec![
        (MANIFEST.to_owned(), manifest.into_bytes()),
        (format!("models/{name}/part.scape"), model.into_bytes()),
    ]
}

/// A compressed tar archive. Names are written as they are, even wrong ones.
fn archive(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for (path, bytes) in files {
        let mut header = tar::Header::new_ustar();
        header.as_mut_bytes()[..path.len()].copy_from_slice(path.as_bytes());
        header.set_size(bytes.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append(&header, &bytes[..]).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

fn code(error: &Diagnostic) -> &str {
    error.code.as_deref().unwrap()
}

fn versions(packages: &[Package]) -> Vec<String> {
    packages.iter().map(|package| format!("{} {}", package.name, package.version)).collect()
}

fn update(names: &[&str]) -> Install {
    let update = Update::Names(names.iter().map(|&name| name.to_owned()).collect());
    Install { update, ..Install::default() }
}

#[test]
fn directories_are_used_where_they_are_and_locked() {
    let place = Place::new();
    place.package(
        "valves",
        "valves",
        "1.2.0",
        "seals = { version = \"1\", path = \"../seals\" }\n",
    );
    place.package("seals", "seals", "1.0.5", "");
    let project = place.project("valves = { version = \"^1.1\", path = \"../valves\" }\n");
    assert_eq!(code(&project.packages().unwrap_err()), "not-installed");

    let report = project.install(&Install::default()).unwrap();
    assert_eq!(versions(&report.packages), ["seals 1.0.5", "valves 1.2.0"]);
    assert_eq!(report.changes, [Change::New, Change::New]);
    let lock = place.read(&format!("bench/{LOCK}"));
    assert!(lock.contains("path = \"../seals\""), "{lock}");
    let home = place.0.display().to_string();
    assert!(!lock.contains(&home), "{lock}");
    let packages = project.packages().unwrap();
    assert_eq!(packages, report.packages);
    assert_eq!(packages[1].models, place.0.join("bench").join("../valves/models"));

    // Doing it again changes nothing, not even with other needs in between.
    assert_eq!(project.install(&Install::default()).unwrap().changes, [Change::Same, Change::Same]);
    assert_eq!(place.read(&format!("bench/{LOCK}")), lock);

    // Other content is refused until it is wanted.
    place.write("seals/models/seals/ring.scape", "component ring\nend\n");
    for error in [
        project.packages().unwrap_err(),
        project.install(&Install::default()).unwrap_err(),
        project.install(&update(&["valves"])).unwrap_err(),
    ] {
        assert_eq!(code(&error), "changed-content");
        assert!(error.message.contains("`seals` 1.0.5"), "{error}");
    }
    let report = project.install(&update(&["seals"])).unwrap();
    assert_eq!(report.changes, [Change::Content, Change::Same]);
    project.packages().unwrap();
    assert_eq!(code(&project.install(&update(&["pipes"])).unwrap_err()), "unknown-name");
}

#[test]
fn a_second_computer_gets_the_versions_of_the_lock_file() {
    let place = Place::new();
    place.repository("valves", &[("1.0.0", ""), ("1.1.0", "")]);
    let project = place.project("valves = { version = \"1\", git = \"../valves\" }\n");
    let report = project.install(&Install::default()).unwrap();
    assert_eq!(versions(&report.packages), ["valves 1.1.0"]);

    // Meanwhile there is a new version, and somebody moves an old tag.
    place.package("valves", "valves", "1.2.0", "");
    place.git("valves", &["commit", "--quiet", "--all", "--message", "1.2.0"]);
    place.git("valves", &["tag", "v1.2.0"]);
    place.git("valves", &["tag", "--force", "v1.1.0", "v1.0.0"]);

    let copy = Place::new();
    for name in [MANIFEST, LOCK] {
        copy.write(&format!("bench/{name}"), place.read(&format!("bench/{name}")));
    }
    // The repository lies beside the project there as well.
    copy.git("", &["clone", "--quiet", &place.0.join("valves").display().to_string()]);
    // The commit is no longer behind the tag, but still in the history.
    let second = Project::open(copy.0.join("bench")).unwrap();
    assert_eq!(code(&second.packages().unwrap_err()), "not-installed");
    let locked = Install { locked: true, ..Install::default() };
    let again = second.install(&locked).unwrap();
    assert_eq!(again.packages[0].checksum, report.packages[0].checksum);
    assert_eq!(copy.read(&format!("bench/{LOCK}")), place.read(&format!("bench/{LOCK}")));
    let model = std::fs::read_to_string(again.packages[0].models.join("valves/part.scape"));
    assert!(model.unwrap().contains("y = 110"));

    let all = Install { update: Update::All, ..Install::default() };
    let report = second.install(&all).unwrap();
    assert_eq!(versions(&report.packages), ["valves 1.2.0"]);
    assert_eq!(report.changes, [Change::From("1.1.0".parse().unwrap())]);

    // A manifest that asks for more does not suit the old choice.
    let project = place.project("valves = { version = \"1.2\", git = \"../valves\" }\n");
    assert_eq!(code(&project.packages().unwrap_err()), "outdated-lock");
    assert_eq!(code(&project.install(&locked).unwrap_err()), "outdated-lock");
    let report = project.install(&Install::default()).unwrap();
    assert_eq!(versions(&report.packages), ["valves 1.2.0"]);
}

#[test]
fn a_conflict_names_both_chains_and_keeps_the_lock_file() {
    let place = Place::new();
    place.repository("seals", &[("1.0.0", ""), ("2.0.0", "")]);
    place.package("valves", "valves", "1.0.0", "seals = { version = \"1\", git = \"../seals\" }\n");
    place.package("pumps", "pumps", "3.0.0", "seals = { version = \"2\", git = \"../seals\" }\n");
    let project = place.project("valves = { version = \"1\", path = \"../valves\" }\n");
    project.install(&Install::default()).unwrap();
    let lock = place.read(&format!("bench/{LOCK}"));
    let project = place.project(
        "valves = { version = \"1\", path = \"../valves\" }\n\
         pumps = { version = \"3\", path = \"../pumps\" }\n",
    );
    let error = project.install(&Install::default()).unwrap_err();
    assert_eq!(code(&error), "version-conflict");
    for chain in
        ["bench 0.1.0 -> valves 1.0.0 needs seals ^1", "bench 0.1.0 -> pumps 3.0.0 needs seals ^2"]
    {
        assert!(error.message.contains(chain), "{error}");
    }
    assert_eq!(place.read(&format!("bench/{LOCK}")), lock);
}

#[test]
fn a_changed_archive_is_refused() {
    let place = Place::new();
    let good = files("valves", "1.0.0", "");
    place.write("valves.tar.gz", archive(&good));
    let project = place.project("valves = { version = \"1\", archive = \"../valves.tar.gz\" }\n");
    let first = project.install(&Install::default()).unwrap();
    let model = first.packages[0].models.join("valves/part.scape");
    assert!(model.is_file());

    // The same files in another order and in a directory are the same package.
    let mut moved: Vec<_> =
        good.iter().map(|(path, bytes)| (format!("valves-1/{path}"), bytes.clone())).collect();
    moved.reverse();
    place.write("valves.tar.gz", archive(&moved));
    std::fs::remove_dir_all(place.0.join("bench/.rustscape")).unwrap();
    assert_eq!(project.install(&Install::default()).unwrap().packages, first.packages);

    // One other digit in a model.
    let mut bad = good.clone();
    let place_of_digit = bad[1].1.iter().position(|byte| *byte == b'1').unwrap();
    bad[1].1[place_of_digit] = b'7';
    place.write("valves.tar.gz", archive(&bad));
    // What is installed is still good and needs no archive.
    project.install(&Install::default()).unwrap();
    std::fs::remove_dir_all(place.0.join("bench/.rustscape")).unwrap();
    let error = project.install(&Install::default()).unwrap_err();
    assert_eq!(code(&error), "changed-content");
    assert!(!place.0.join("bench/.rustscape/packages/valves-1.0.0").exists());
    assert_eq!(code(&project.packages().unwrap_err()), "not-installed");

    // A checksum of the file is compared before the archive is opened.
    let zeros = "0".repeat(64);
    let project = place.project(&format!(
        "valves = {{ version = \"1\", archive = \"../valves.tar.gz\", sha256 = \"{zeros}\" }}\n"
    ));
    let error = project.install(&Install::default()).unwrap_err();
    assert_eq!(code(&error), "changed-content");
}

/// Answers one request on this computer and returns the address.
fn serve(status: &str, body: Vec<u8>) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/valves.tar.gz", listener.local_addr().unwrap());
    let head = format!("HTTP/1.0 {status}\r\nContent-Length: {}\r\n\r\n", body.len());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0; 4096]);
        let _ = stream.write_all(&[head.into_bytes(), body].concat());
    });
    address
}

#[test]
fn an_address_is_fetched_only_with_permission() {
    let place = Place::new();
    let need = |address: &str| {
        place.project(&format!("valves = {{ version = \"1\", archive = \"{address}\" }}\n"))
    };
    let network = Install { network: true, ..Install::default() };
    let project = need(&serve("200 OK", archive(&files("valves", "1.0.0", ""))));
    assert_eq!(code(&project.install(&Install::default()).unwrap_err()), "needs-network");
    assert_eq!(versions(&project.install(&network).unwrap().packages), ["valves 1.0.0"]);
    // From now on it is here.
    project.install(&Install::default()).unwrap();

    let error = need(&serve("404 Not Found", Vec::new())).install(&network).unwrap_err();
    assert_eq!(code(&error), "cannot-fetch");
    assert!(error.message.contains("404"), "{error}");

    // Git may ask this computer in the same way.
    let address = serve("404 Not Found", Vec::new());
    let project = place.project(&format!("valves = {{ version = \"1\", git = \"{address}\" }}\n"));
    let error = project.install(&network).unwrap_err();
    assert_eq!(code(&error), "cannot-fetch");
    assert!(error.message.contains("not found"), "{error}");
}

#[test]
fn a_changed_file_of_an_installed_package_is_refused() {
    let place = Place::new();
    place.write("valves.tar.gz", archive(&files("valves", "1.0.0", "")));
    let project = place.project("valves = { version = \"1\", archive = \"../valves.tar.gz\" }\n");
    let model = project.install(&Install::default()).unwrap().packages[0].models.clone();
    let model = model.join("valves/part.scape");
    std::fs::write(&model, "component part\nend\n").unwrap();
    assert_eq!(code(&project.packages().unwrap_err()), "changed-content");
    // Installing again repairs it.
    project.install(&Install::default()).unwrap();
    project.packages().unwrap();
    assert!(std::fs::read_to_string(&model).unwrap().contains("y = 100"));
}

#[test]
fn a_directory_of_archives_has_several_versions() {
    let place = Place::new();
    for version in ["1.0.0", "1.4.0", "2.0.0"] {
        place.write(&format!("shelf/valves-{version}.tgz"), archive(&files("valves", version, "")));
    }
    place.write("shelf/notes.txt", "x");
    let need =
        |version: &str| format!("valves = {{ version = \"{version}\", archive = \"../shelf\" }}");
    let report = place.project(&need("1")).install(&Install::default()).unwrap();
    assert_eq!(versions(&report.packages), ["valves 1.4.0"]);
    let error = place.project(&need("3")).install(&Install::default()).unwrap_err();
    assert_eq!(code(&error), "no-version");
    assert_eq!(error.help.as_deref(), Some("its source has 2.0.0, 1.4.0, 1.0.0"));
    place.write("shelf/valves-3.0.0.tgz", archive(&files("valves", "3.1.0", "")));
    let error = place.project(&need("3")).install(&Install::default()).unwrap_err();
    assert!(error.message.contains("calls itself version 3.1.0"), "{error}");
}

#[test]
fn a_native_library_is_installed_but_only_pointed_out() {
    let place = Place::new();
    let mut all = files("valves", "1.0.0", "");
    // Would write a file if anything loaded or ran it.
    let mark = place.0.join("mark");
    let script = format!("#!/bin/sh\ntouch '{}'\n", mark.display());
    all.push(("lib/libvalve.so".to_owned(), script.clone().into_bytes()));
    for name in ["install.sh", "build.rs", "setup.py", "hooks/post-checkout"] {
        all.push((name.to_owned(), script.clone().into_bytes()));
    }
    place.write("valves.tar.gz", archive(&all));
    let project = place.project("valves = { version = \"1\", archive = \"../valves.tar.gz\" }\n");
    let report = project.install(&Install::default()).unwrap();
    assert_eq!(report.packages[0].native, ["lib/libvalve.so"]);
    assert_eq!(project.packages().unwrap()[0].native, ["lib/libvalve.so"]);
    assert!(!mark.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = report.packages[0].directory.join("lib/libvalve.so");
        assert_eq!(std::fs::metadata(file).unwrap().permissions().mode() & 0o111, 0);
    }
}

#[test]
fn a_repository_cannot_run_anything_either() {
    let place = Place::new();
    place.repository("valves", &[("1.0.0", "")]);
    let mark = place.0.join("mark");
    let run = format!("touch '{}'", mark.display());
    // A filter that a checkout would run, and hooks.
    place.write("valves/.gitattributes", "* filter=evil\n");
    place.git("valves", &["add", "."]);
    place.git("valves", &["commit", "--quiet", "--message", "filter"]);
    place.git("valves", &["tag", "--force", "v1.0.0"]);
    place.git("valves", &["config", "filter.evil.smudge", &run]);
    for hook in ["post-checkout", "post-merge", "reference-transaction"] {
        place.write(&format!("valves/.git/hooks/{hook}"), format!("#!/bin/sh\n{run}\n"));
    }
    let project = place.project("valves = { version = \"1\", git = \"../valves\" }\n");
    project.install(&Install::default()).unwrap();
    assert!(!mark.exists());
}

/// Somebody else's project can come with a store, whose settings and hooks would
/// start programs.
#[test]
fn a_store_that_came_with_a_project_cannot_run_anything() {
    let place = Place::new();
    place.repository("valves", &[("1.0.0", "")]);
    let project = place.project("valves = { version = \"1\", git = \"../valves\" }\n");
    project.install(&Install::default()).unwrap();
    let stores = place.0.join("bench/.rustscape/git");
    let store = std::fs::read_dir(&stores).unwrap().next().unwrap().unwrap().path();
    let mark = place.0.join("mark");
    let run = format!("touch '{}'", mark.display());
    let hook = store.join("hooks/reference-transaction");
    let git = |arguments: &[&str]| {
        let store = store.display().to_string();
        place.git("", &[&["--git-dir", &store], arguments].concat())
    };

    for by_hook in [true, false] {
        // There is something to fetch, and nothing is installed.
        place.git("valves", &["tag", &format!("other-{by_hook}")]);
        std::fs::remove_dir_all(place.0.join("bench/.rustscape/packages")).unwrap();
        if by_hook {
            std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
            std::fs::write(&hook, format!("#!/bin/sh\n{run}\n")).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&hook, PermissionsExt::from_mode(0o755)).unwrap();
            }
        } else {
            let own = store.join("other-hooks");
            std::fs::create_dir_all(&own).unwrap();
            let file = own.join("reference-transaction");
            std::fs::write(&file, format!("#!/bin/sh\n{run}\n")).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
            }
            git(&["config", "core.hooksPath", &own.display().to_string()]);
        }
        std::fs::remove_file(place.0.join("bench").join(LOCK)).unwrap();
        let report = project.install(&Install::default()).unwrap();
        assert_eq!(versions(&report.packages), ["valves 1.0.0"]);
        assert!(!mark.exists(), "by a hook: {by_hook}");
    }
}

/// A few objects of a repository can stand for more files than any computer can
/// store, or for more directories without a file.
#[test]
fn a_repository_that_grows_without_measure_is_refused() {
    for has_files in [true, false] {
        let place = Place::new();
        place.repository("valves", &[("1.0.0", "")]);
        place.write("list", "");
        let blob = place.git("valves", &["hash-object", "-w", "../list"]);
        let mut tree = String::new();
        for level in 0..9 {
            let line = |k: usize| match (level, has_files) {
                (0, true) => format!("100644 blob {blob}\tf{k}\n"),
                (0, false) => String::new(),
                _ => format!("040000 tree {tree}\td{k}\n"),
            };
            place.write("list", (0..10).map(line).collect::<String>());
            let mut command = Command::new("git");
            command.current_dir(place.0.join("valves")).arg("mktree");
            let list = std::fs::File::open(place.0.join("list")).unwrap();
            let done = command.stdin(list).output().unwrap();
            tree = String::from_utf8(done.stdout).unwrap().trim().to_owned();
        }
        let commit = place.git("valves", &["commit-tree", &tree, "-m", "bomb"]);
        place.git("valves", &["tag", "v1.1.0", &commit]);
        let project = place.project("valves = { version = \"1\", git = \"../valves\" }\n");
        let error = project.install(&Install::default()).unwrap_err();
        assert_eq!(code(&error), "refused-content", "{error}");
    }
}

#[test]
fn an_archive_in_pieces_is_read_as_a_whole_and_a_damaged_one_refused() {
    let place = Place::new();
    let whole = archive(&files("valves", "1.0.0", ""));
    let mut plain = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&whole[..]), &mut plain).unwrap();
    // Some programs compress in blocks. This cut is between two files.
    let pack = |bytes: &[u8]| {
        let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
        std::io::Write::write_all(&mut packed, bytes).unwrap();
        packed.finish().unwrap()
    };
    place.write("valves.tar.gz", [pack(&plain[..1024]), pack(&plain[1024..])].concat());
    let project = place.project("valves = { version = \"1\", archive = \"../valves.tar.gz\" }\n");
    let report = project.install(&Install::default()).unwrap();
    assert!(report.packages[0].models.join("valves/part.scape").is_file());

    // The checksum at the end does not fit any more.
    let mut damaged = whole;
    let at = damaged.len() - 8;
    damaged[at] ^= 1;
    place.write("valves.tar.gz", damaged);
    std::fs::remove_dir_all(place.0.join("bench/.rustscape")).unwrap();
    std::fs::remove_file(place.0.join("bench").join(LOCK)).unwrap();
    assert_eq!(code(&project.install(&Install::default()).unwrap_err()), "cannot-fetch");
}

#[test]
fn archives_that_reach_outside_are_refused() {
    for (path, wanted) in [
        ("../../escaped", "refused-content"),
        ("/tmp/escaped", "refused-content"),
        ("models/valves/PART.scape", "refused-content"),
        ("models/pumps/gear.scape", "invalid-manifest"),
    ] {
        let place = Place::new();
        let mut all = files("valves", "1.0.0", "");
        all.push((path.to_owned(), b"component x\nend\n".to_vec()));
        place.write("valves.tar.gz", archive(&all));
        let project =
            place.project("valves = { version = \"1\", archive = \"../valves.tar.gz\" }\n");
        let error = project.install(&Install::default()).unwrap_err();
        assert_eq!(code(&error), wanted, "{path}: {error}");
        assert!(!place.0.join("bench/.rustscape/packages").exists());
    }

    // Links, and packages that name files of this computer.
    let place = Place::new();
    let mut tar = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_ustar();
    header.set_entry_type(tar::EntryType::Symlink);
    header.set_size(0);
    tar.append_link(&mut header, "models", "/").unwrap();
    place.write("valves.tar", tar.into_inner().unwrap());
    let project = place.project("valves = { version = \"1\", archive = \"../valves.tar\" }\n");
    assert_eq!(code(&project.install(&Install::default()).unwrap_err()), "refused-content");
    let needs = "seals = { version = \"1\", path = \"../../seals\" }\n";
    place.write("valves.tar", archive(&files("valves", "1.0.0", needs)));
    assert_eq!(code(&project.install(&Install::default()).unwrap_err()), "invalid-manifest");
    place.write(
        "valves.tar",
        b"no archive at all, only a text that is longer than a header would be",
    );
    assert_eq!(code(&project.install(&Install::default()).unwrap_err()), "cannot-fetch");
}

/// A small archive must not fill the memory or the disk.
#[test]
fn an_archive_that_grows_without_measure_is_refused() {
    let place = Place::new();
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let mut header = tar::Header::new_ustar();
    header.set_path("models/valves/part.scape").unwrap();
    // Says that it has 4 GiB, and has 300 MiB.
    header.set_size(4 << 30);
    header.set_cksum();
    let zeros = std::io::Read::take(std::io::repeat(0), 300 << 20);
    tar.append(&header, zeros).unwrap();
    place.write("valves.tar.gz", tar.into_inner().unwrap().finish().unwrap());
    let project = place.project("valves = { version = \"1\", archive = \"../valves.tar.gz\" }\n");
    assert_eq!(code(&project.install(&Install::default()).unwrap_err()), "refused-content");
}

#[test]
fn a_repository_can_hold_several_packages_and_branches() {
    let place = Place::new();
    std::fs::create_dir_all(place.0.join("all")).unwrap();
    place.git("all", &["init", "--quiet", "--initial-branch=main"]);
    place.package("all/libs/valves", "valves", "1.0.0", "");
    place.package("all/libs/seals", "seals", "0.3.0", "");
    place.git("all", &["add", "."]);
    place.git("all", &["commit", "--quiet", "--message", "all"]);
    for tag in ["valves-1.0.0", "seals-v0.3.0", "seals-v0.4.0-rc.1", "other"] {
        place.git("all", &["tag", tag]);
    }
    let need = "valves = { version = \"1\", git = \"../all\", directory = \"libs/valves\" }\n\
                seals = { version = \"0.3\", git = \"../all\", directory = \"libs/seals\" }\n";
    let report = place.project(need).install(&Install::default()).unwrap();
    assert_eq!(versions(&report.packages), ["seals 0.3.0", "valves 1.0.0"]);

    let need = "seals = { version = \"0.3\", git = \"../all\", rev = \"main\", \
                directory = \"libs/seals\" }\n";
    let project = place.project(need);
    let report = project.install(&Install::default()).unwrap();
    assert_eq!(report.removed, ["valves"]);
    let head = place.git("all", &["rev-parse", "HEAD"]);
    assert!(place.read(&format!("bench/{LOCK}")).contains(&head));
    let need = need.replace("main", "nowhere");
    let error = place.project(&need).install(&Install::default()).unwrap_err();
    assert_eq!(code(&error), "cannot-fetch");
}

#[test]
fn the_network_is_not_used_without_permission() {
    let place = Place::new();
    for need in [
        "valves = { version = \"1\", git = \"https://example.invalid/valves.git\" }\n",
        "valves = { version = \"1\", git = \"git@example.invalid:valves.git\" }\n",
        "valves = { version = \"1\", archive = \"https://example.invalid/valves.tar.gz\" }\n",
    ] {
        let project = place.project(need);
        assert_eq!(code(&project.install(&Install::default()).unwrap_err()), "needs-network");
        assert_eq!(code(&project.packages().unwrap_err()), "not-installed");
    }
}

#[test]
fn a_project_is_found_from_inside() {
    let place = Place::new();
    place.project("");
    place.write("bench/models/rigs/one.scape", "component one\nend\n");
    let found = Project::find(&place.0.join("bench/models/rigs/one.scape")).unwrap();
    assert_eq!(found.canonicalize().unwrap(), place.0.join("bench").canonicalize().unwrap());
    assert_eq!(Project::open(found).unwrap().packages().unwrap(), []);
    let error = Project::open(place.0.join("nowhere")).unwrap_err();
    assert_eq!(code(&error), "unreadable");
}
