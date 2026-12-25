//! Pages that show motions.

use rustscape::session::{CompileOptions, Options, Project, Simulation, ViewOptions};

const CELL: &str = "component cell
  components
    left = swing;
    right = swing(start = {1, 'rad'});
  end
end";

const SWING: &str = "mechanism swing
  parameters
    start = {0.3, 'rad'};
  end
  bodies
    rod = block({1, 'kg'}, {[0.5 0.05 0.05], 'm'}, at = {[0.25 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, rod, [0 -1 0], start = start);
  end
  contacts
    floor = touch(ground, rod, first_shape = plane(at = {[0 0 -5], 'm'}));
  end
end";

fn run(options: &Options) -> Simulation {
    let mut project = Project::from_text("cell.scape", CELL);
    project.add_text("swing.scape", SWING);
    let model = project.model(Some("cell"), &[]).unwrap();
    let mut run = model.compile(&CompileOptions::default()).unwrap().simulate(options).unwrap();
    run.run().unwrap();
    run
}

#[test]
fn a_page_has_all_parts_and_nothing_from_outside() {
    let run = run(&Options::until(0.2));
    let mut options = ViewOptions::plotting(&["*.hinge.w"]);
    options.title = Some("</title><script>alert(1)</script> {{data}} & \"more\"".into());
    let page = run.view(&options).unwrap();
    for part in ["left.rod", "right.rod", "left.ground", "left.hinge.w", "right.hinge.w"] {
        assert!(page.contains(&format!("\"name\":\"{part}\"")), "{part}");
    }
    assert!(page.contains("&lt;script&gt;alert(1)&lt;/script&gt; {{data}} &amp; &quot;more&quot;"));
    assert!(!page.contains("<script>alert"));
    for address in ["http://", "https://", "src=", "href=", "@import", "url("] {
        // The name of SVG is an address, but nothing opens it.
        let page = page.replace("http://www.w3.org/2000/svg", "");
        assert!(!page.contains(address), "{address}");
    }
    assert_eq!(page.matches("</script>").count(), 2);
}

#[test]
fn what_a_page_cannot_show_is_named() {
    let options = Options { record: vec!["left.**".into()], ..Options::until(0.1) };
    let error = run(&options).view(&ViewOptions::default()).unwrap_err().to_string();
    assert!(error.contains("`right.hinge.q`"), "{error}");

    let own = run(&Options::until(0.1));
    assert!(own.check_view(&ViewOptions::plotting(&["*.hinge.q"])).is_ok());
    assert!(own.check_view(&ViewOptions::plotting(&["nothing"])).is_err());
    assert!(own.view(&ViewOptions::plotting(&["nothing"])).is_err());
    let error = own.save_view("/", &ViewOptions::default()).unwrap_err().to_string();
    assert!(error.contains("cannot write"), "{error}");
}

/// A long run should not end with a page that is refused.
#[test]
fn too_many_triangles_are_found_before_the_run() {
    use rustscape::multibody::{BodyId, Joint, MassProperties, Mechanism, Mesh, Shape};
    // A sheet of 100 000 triangles, shown several times.
    let row = 251;
    let place = |k: usize| f64::from(u32::try_from(k).unwrap());
    let corners = (0..row * 201).map(|k| [place(k % row), place(k / row), 0.0]).collect();
    let squares = (0..200 * row).filter(|k| k % row + 1 < row);
    let triangles = squares.flat_map(|k| [[k, k + 1, k + row], [k + 1, k + row + 1, k + row]]);
    let mesh = Mesh::new("sheet", corners, triangles.collect()).unwrap();
    let check = |count: usize| {
        let mut own = Mechanism::new("sheets");
        let body = own.body("b", MassProperties::sphere(1.0, 1.0));
        own.joint("j", BodyId::GROUND, body, Joint::prismatic([0.0, 0.0, 1.0]));
        for _ in 0..count {
            own.show(body, Shape::Mesh(mesh.clone()), [1.0; 4]);
        }
        let mut project = Project::new();
        project.add_mechanism(own);
        let model = project.model(Some("sheets"), &[]).unwrap();
        let model = model.compile(&CompileOptions::default()).unwrap();
        model.simulate(&Options::until(1.0)).unwrap().check_view(&ViewOptions::default())
    };
    assert!(check(10).is_ok());
    let error = check(11).unwrap_err().to_string();
    assert!(error.contains("1100000 triangles"), "{error}");
}

/// Old values move to a file if the memory has a limit.
#[test]
fn a_page_needs_no_values_in_memory() {
    let options = Options { memory_limit: Some(1), ..Options::until(0.2) };
    let whole = run(&Options::until(0.2)).view(&ViewOptions::default()).unwrap();
    let spilled = run(&options).view(&ViewOptions::default()).unwrap();
    // A failure should not print a whole page.
    assert!(spilled.as_bytes().iter().eq(whole.as_bytes()));
}

/// Run with `RUSTSCAPE_BROWSER`, the path of a browser of the Chromium family.
/// `RUSTSCAPE_PICTURE` can name a file for a picture of the page.
#[test]
#[ignore = "needs Node and a browser"]
fn a_browser_shows_the_page() {
    let text = "mechanism slider
      bodies
        ball = sphere({1, 'kg'}, {0.1, 'm'}, color = [0.9 0 0]);
      end
      joints
        rail = prismatic(ground, ball, [1 0 0], speed = {1, 'm/s'});
      end
    end";
    let model = Project::from_text("slider.scape", text).model(None, &[]).unwrap();
    let model = model.compile(&CompileOptions::default()).unwrap();
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    for (time, name) in [(1.5, "slider-short.html"), (2.0, "slider.html")] {
        let mut run = model.simulate(&Options::until(time)).unwrap();
        run.run().unwrap();
        run.save_view(folder.join(name), &ViewOptions::plotting(&["rail.q", "rail.v"])).unwrap();
    }
    let page = folder.join("slider.html");
    let browser = std::env::var_os("RUSTSCAPE_BROWSER").expect("RUSTSCAPE_BROWSER is not set");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/session/browser.mjs");
    let done = std::process::Command::new("node")
        .args([script.as_ref(), browser.as_os_str(), page.as_os_str()])
        .args(std::env::var_os("RUSTSCAPE_PICTURE"))
        .status()
        .unwrap();
    assert!(done.success());
}
