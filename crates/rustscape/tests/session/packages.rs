//! Packages, their pages and diagrams from a program.

use std::path::{Path, PathBuf};

use rustscape::session::{
    Install, Project, find_package, install_packages, installed_packages, is_package, package_pages,
};

/// A directory that disappears.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("rustscape-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let place = Self(path);
        place.write(
            "springs/rustscape.toml",
            "[package]\nname = \"springs\"\nversion = \"2.1.0\"\n",
        );
        place.write(
            "springs/models/springs/soft.scape",
            "component soft\n% Soft spring\n  outputs\n    k = {5, 'N/m'};   % Stiffness\n  end\nend\n",
        );
        place.write(
            "rig/rustscape.toml",
            "[package]\nname = \"rig\"\nversion = \"0.1.0\"\n[dependencies]\n\
             springs = { version = \"2\", path = \"../springs\" }\n",
        );
        let text = "component stand\n% Stand\n  components\n    left = springs.soft;   % Left\n  end\nend\n";
        place.write("rig/models/rig/stand.scape", text);
        place.write("rig/trials/stand.scape", text);
        place
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_project_opens_with_its_packages() {
    let place = Place::new("open-package");
    let rig = place.at("rig");
    let error = Project::open_package(&rig).unwrap_err();
    assert_eq!(error.messages()[0].code.as_deref(), Some("not-installed"));

    let report = install_packages(&rig, &Install::default()).unwrap();
    assert_eq!(report.packages[0].version.to_string(), "2.1.0");
    assert_eq!(installed_packages(&rig).unwrap(), report.packages);
    let project = Project::open_package(&rig).unwrap();
    project.model(Some("rig.stand"), &[]).unwrap();
    // Only the own models are those of the project.
    assert_eq!(project.components(), ["rig.stand"]);

    let diagram = project.diagram(Some("rig.stand"), &[], 1).unwrap();
    assert_eq!(diagram.blocks.len(), 1);
    assert!(diagram.svg().contains(">left<"));
    let error = project.diagram(Some("rig.chair"), &[], 1).unwrap_err();
    assert!(error.to_string().contains("rig.chair"), "{error}");
}

#[test]
fn files_beside_the_models_use_the_package() {
    let place = Place::new("around-package");
    let trial = place.at("rig/trials/stand.scape");
    install_packages(place.at("rig"), &Install::default()).unwrap();
    assert!(is_package(place.at("rig")) && !is_package(place.at("rig/trials")));
    let found = find_package(&trial).unwrap().canonicalize().unwrap();
    assert_eq!(found, place.at("rig").canonicalize().unwrap());

    let mut project = Project::open(&trial).unwrap();
    assert!(project.model(None, &[]).is_err());
    assert!(project.add_packages_around(&trial).unwrap());
    project.model(None, &[]).unwrap();

    let mut alone = Project::from_text("a.scape", "component a\nend\n");
    assert!(!alone.add_packages_around(Path::new(&std::env::temp_dir())).unwrap());
}

#[test]
fn pages_come_from_the_source() {
    let place = Place::new("package-pages");
    let page = || {
        let pages = package_pages(place.at("springs")).unwrap();
        assert!(!pages.has_errors(), "{:?}", pages.messages);
        String::from_utf8(pages.files["springs.md"].clone()).unwrap()
    };
    assert!(page().contains("Stiffness"));
    place.write(
        "springs/models/springs/soft.scape",
        "component soft\n% Soft spring\n  parameters\n    k = {7, 'kN/m'};   % Stiffness\n  end\nend\n",
    );
    let page = page();
    assert!(page.contains("| `k` | `7` | `kN/m` | Stiffness |"), "{page}");
}

#[test]
fn programs_have_no_diagram() {
    let place = Place::new("program-diagram");
    place.write("m.va", "module m(a); inout a; electrical a; endmodule");
    let error = Project::open(place.at("m.va")).unwrap().diagram(None, &[], 1).unwrap_err();
    assert_eq!(error.messages()[0].code.as_deref(), Some("invalid-request"));
}
