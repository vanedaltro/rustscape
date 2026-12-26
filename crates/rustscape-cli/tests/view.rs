//! `run --view`.

mod common;

use common::Directory;

const SWING: &str = "mechanism swing
  bodies
    rod = block({1, 'kg'}, {[0.5 0.05 0.05], 'm'}, at = {[0.25 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, rod, [0 -1 0], start = {0.3, 'rad'});
  end
end";

const PLAIN: &str = "component plain
  variables
    x = 1;
  end
  equations
    der(x) == -x/{1, 's'};
  end
end";

#[test]
fn a_page_shows_the_run() {
    let here = Directory::with(&[("swing.scape", SWING), ("plain.scape", PLAIN)]);
    let run = |more: &[&str]| here.run(&[&["run", "swing.scape", "--stop", "0.5"], more].concat());
    run(&["--view", "a.html", "--plot", "nothing"]).with(1);
    let done = run(&["--view", "a.html", "--plot", "hinge.*", "--summary"]).with(0);
    // The page takes the place of the table.
    assert!(done.output.contains("steps") && !done.output.contains("hinge"), "{done:?}");
    let page = here.read("a.html");
    assert!(page.contains("\"name\":\"hinge.q\"") && !page.contains("{{"));
    // A choice of variables does not take the positions away.
    let done = run(&["--view", "b.html", "--record", "hinge.w", "-o", "-"]).with(0);
    assert!(done.output.contains("hinge.w"), "{done:?}");
    let done = run(&["--view", "c.html", "--without", "hinge.q"]).with(1);
    assert!(done.errors.contains("the view needs `hinge.q`"), "{done:?}");

    run(&["--plot", "hinge.*"]).with(2);
    let done = here.run(&["run", "plain.scape", "--view", "d.html"]).with(2);
    assert!(done.errors.contains("no mechanism"), "{done:?}");
}
