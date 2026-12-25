//! `--robot`.

mod common;

use common::Directory;

/// A door with a moment of inertia of 0.1 + 20 0.4^2 = 3.3 about its hinge.
const DOOR: &str = r#"<robot name="door">
<link name="wall"/>
<link name="leaf"><inertial><origin xyz="0.4 0 0"/><mass value="20"/>
<inertia ixx="0.1" ixy="0" ixz="0" iyy="0.1" iyz="0" izz="0.1"/></inertial>
<visual><geometry><mesh filename="leaf.stl"/></geometry></visual></link>
<joint name="hinge" type="continuous"><parent link="wall"/><child link="leaf"/>
<axis xyz="0 0 1"/></joint>
</robot>"#;

const PUSH: &str = "component push
    components
        robot = door;
        source = foundation.mechanical.sources.constant_torque(t0 = {3.3, 'N*m'});
        frame = foundation.mechanical.rotational.reference;
    end
    connections
        connect(source.R, robot.hinge);
        connect(source.C, frame.W);
    end
end
";

#[test]
fn a_robot_is_a_component() {
    let here = Directory::with(&[("push.scape", PUSH), ("door.urdf", DOOR)]);
    let base = ["run", "push.scape", "--robot", "door.urdf", "--stop", "1 s"];
    let done = here.run(&base).with(0);
    let speed = done.last("robot.hinge.w [rad/s]");
    assert!((speed.abs() - 1.0).abs() < 1e-3, "{done:?}");
    // What was left out has a place.
    assert!(done.errors.contains("warning[urdf-unsupported]"), "{done:?}");
    assert!(done.errors.contains("door.urdf:5:"), "{done:?}");

    let checked = here.run(&["check", "push.scape", "--robot", "door.urdf"]).with(0);
    assert!(checked.output.contains("`mesh`"), "{checked:?}");

    here.write("broken.urdf", DOOR.replace("</robot>", ""));
    let done = here.run(&["check", "push.scape", "--robot", "broken.urdf"]).with(2);
    assert!(done.errors.contains("broken.urdf:1: this is no valid XML"), "{done:?}");
    here.run(&["run", "push.scape", "--robot", "missing.urdf"]).with(2);
}
