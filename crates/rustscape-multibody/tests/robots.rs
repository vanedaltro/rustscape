//! Robots from descriptions in URDF.

mod common;

use std::fmt::Write;

use common::{all_near, assembled, near, text};
use rustscape_multibody::{Contact, Frame, Import, Robot, State};

fn read(body: &str) -> Robot {
    let text = format!("<?xml version=\"1.0\"?>\n<robot name=\"my-robot\">\n{body}\n</robot>");
    let robot = Robot::from_urdf("robot.urdf", &text, &Import::default());
    robot.unwrap_or_else(|errors| panic!("{}", self::text(&errors)))
}

fn refused(text: &str) -> String {
    self::text(&Robot::from_urdf("robot.urdf", text, &Import::default()).unwrap_err())
}

const LINK: &str = r#"<inertial><origin xyz="0 0 0.1" rpy="0 0 1.5707963267948966"/>
    <mass value="2"/><inertia ixx="0.02" ixy="0" ixz="0" iyy="0.03" iyz="0" izz="0.01"/></inertial>"#;

#[test]
fn links_and_joints_keep_their_meaning() {
    let robot = read(&format!(
        r#"<link name="base"/><link name="arm">{LINK}</link><link name="slide-1">{LINK}</link>
        <link name="finger">{LINK}</link>
        <joint name="arm" type="revolute"><origin xyz="1 2 3" rpy="0.1 0.2 0.3"/>
          <parent link="base"/><child link="arm"/><axis xyz="0 0 1"/>
          <dynamics damping="0.5" friction="0.25"/>
          <limit lower="0.5" upper="1.5" effort="80" velocity="2"/></joint>
        <joint name="lift" type="prismatic"><parent link="arm"/><child link="slide-1"/>
          <limit lower="-1" upper="1" effort="5" velocity="1"/></joint>
        <joint name="grip" type="continuous"><parent link="slide-1"/><child link="finger"/>
          <axis xyz="0 1 0"/><mimic joint="lift" multiplier="2" offset="0.1"/></joint>"#
    ));
    assert!(robot.mechanism.warnings().is_empty(), "{:?}", robot.mechanism.warnings());
    assert_eq!(robot.mechanism.name(), "my_robot");
    // The joint has the name of a link, which mechanisms do not allow.
    let names: Vec<&str> = robot.mechanism.joints().map(|(_, name)| name).collect();
    assert_eq!(names, ["to_ground", "arm_joint", "lift", "grip"]);
    let drives: Vec<_> =
        robot.drives.iter().map(|d| (d.name.as_str(), d.effort, d.velocity)).collect();
    assert_eq!(drives, [("arm", Some(80.0), Some(2.0)), ("lift", Some(5.0), Some(1.0))]);
    let arm = robot.link("arm").unwrap();
    let mass = robot.mechanism.bodies().find(|(body, ..)| *body == arm).unwrap().2;
    // Turned by a right angle, the moments about x and y are exchanged.
    all_near(
        &[mass.inertia[0][0], mass.inertia[1][1], mass.inertia[2][2]],
        &[0.03, 0.02, 0.01],
        1e-15,
    );
    all_near(&mass.centre, &[0.0, 0.0, 0.1], 0.0);

    let own = assembled(&robot.mechanism);
    assert_eq!(own.degrees_of_freedom(), 2);
    let start = own.start();
    // Zero is outside the range, and the finger follows the lift.
    all_near(&start.positions, &[0.5, 0.0, 0.1], 1e-12);
    let pose = own.pose(&start, arm).unwrap();
    // Rz(0.3) Ry(0.2) Rx(0.1) Rz(0.5), calculated with Pinocchio.
    let expected = [
        [0.689_786_753_926_847_2, -0.690_302_268_582_842_8, 0.218_350_663_146_334_47],
        [0.712_708_390_891_409_8, 0.700_486_208_789_522_3, -0.036_957_013_524_625_104],
        [-0.127_440_117_937_958_4, 0.181_112_808_175_078_02, 0.975_170_327_201_815_8],
    ];
    all_near(&pose.position, &[1.0, 2.0, 3.0], 1e-14);
    all_near(&pose.rotation.concat(), &expected.concat(), 1e-14);
    // Damping and friction act against the motion.
    let moving = State { velocities: vec![1.0, 0.0, 0.0], ..start.clone() };
    let slow = own.forward_dynamics(&moving, &[0.0; 3]).unwrap();
    let fast = own.forward_dynamics(&moving, &[0.75, 0.0, 0.0]).unwrap();
    let still =
        own.forward_dynamics(&State { velocities: vec![0.0; 3], ..start }, &[0.0; 3]).unwrap();
    assert!(slow[0] < fast[0]);
    near(fast[0], still[0], 1e-5);
}

#[test]
fn unsupported_elements_are_named_and_the_rest_is_kept() {
    let robot = read(&format!(
        r#"<link name="base"/><link name="arm">{LINK}
          <visual><geometry><mesh filename="a.stl"/></geometry></visual>
          <visual><geometry><box size="1 2 3"/></geometry></visual>
          <collision><geometry><mesh filename="a.stl"/></geometry></collision></link>
        <joint name="hinge" type="continuous"><parent link="base"/><child link="arm"/></joint>
        <transmission name="t"><type>simple</type></transmission>
        <gazebo/>"#
    ));
    let message = text(robot.mechanism.warnings());
    for part in ["2 elements `mesh`", "the element `transmission`", "the element `gazebo`"] {
        assert!(message.contains(part), "{message}");
    }
    assert!(message.contains("robot.urdf:10:9"), "{message}");
    assert_eq!(assembled(&robot.mechanism).degrees_of_freedom(), 1);
}

#[test]
fn a_robot_can_stand_on_the_ground() {
    let body = format!(
        r#"<robot name="box"><link name="base">{LINK}
          <collision><geometry><sphere radius="0.1"/></geometry></collision></link></robot>"#
    );
    let import = Import {
        floating: true,
        place: Frame::at([0.0, 0.0, 0.3]),
        ground: Some(Contact::default()),
        ..Import::default()
    };
    let robot = Robot::from_urdf("box.urdf", &body, &import).unwrap();
    let own = assembled(&robot.mechanism);
    assert_eq!(own.degrees_of_freedom(), 6);
    let mut run = common::simulator(&own, common::precise(1e-6));
    common::advance(&mut run, 1.0);
    // It has fallen on its sphere, with the centre of mass above it.
    let place = common::value(&run, "to_ground.q3") + 0.3;
    assert!((0.09..0.1).contains(&place), "{place}");
}

#[test]
fn mistakes_have_their_places() {
    let robot = |body: &str| format!("<robot name=\"r\">\n{body}</robot>");
    let link = r#"<link name="a"/><link name="b"/>"#;
    let joint = |kind: &str, a: &str, b: &str| {
        format!(
            r#"<joint name="{a}{b}" type="{kind}"><parent link="{a}"/><child link="{b}"/></joint>"#
        )
    };
    let cases = [
        ("<robot>".into(), "no valid XML"),
        (String::new(), "no valid XML"),
        ("<sdf/>".into(), "`sdf`, not `robot`"),
        (robot(""), "no links"),
        (robot(link), "`a` and `b` are not connected"),
        (robot(&format!("{link}{}", joint("fixed", "a", "c"))), "no link `c`"),
        (robot(&format!("{link}{}{}", joint("fixed", "a", "b"), joint("fixed", "b", "a"))), "ring"),
        (
            robot(&format!("{link}{}{}", joint("fixed", "a", "b"), joint("fixed", "a", "b"))),
            "two parents",
        ),
        (robot(&format!("{link}{}", joint("screw", "a", "b"))), "no known type: `screw`"),
        (robot(r#"<link name="a"/><link name="a"/>"#), "two links have the name `a`"),
        (
            robot(r#"<link name="a"><inertial><mass value="x"/></inertial></link>"#),
            "`value` of `mass`",
        ),
        (
            robot(r#"<link name="a"><inertial><mass value="1e999"/></inertial></link>"#),
            "`value` of `mass`",
        ),
        (robot(r#"<link name="a"><inertial><mass value="-1"/></inertial></link>"#), "impossible"),
        (robot("<link/>"), "needs the attribute `name`"),
        (
            r#"<robot xmlns:xacro="http://www.ros.org/wiki/xacro" name="r"><xacro:arm/></robot>"#
                .into(),
            "xacro",
        ),
    ];
    for (body, expected) in cases {
        let message = refused(&body);
        assert!(message.contains(expected), "{body}: {message}");
    }
}

/// Texts that were made to cause trouble.
#[test]
fn hostile_texts_are_survived() {
    let deep =
        format!("<robot name=\"r\">{}{}</robot>", "<a>".repeat(100_000), "</a>".repeat(100_000));
    let _ = Robot::from_urdf("deep.urdf", &deep, &Import::default());
    let bomb = r#"<!DOCTYPE r [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;">]>
        <robot name="&b;"/>"#;
    assert!(Robot::from_urdf("bomb.urdf", bomb, &Import::default()).is_err());
    // Many shapes whose contacts would have the same name.
    let shape = r#"<collision><geometry><sphere radius="1"/></geometry></collision>"#;
    let same =
        format!("<robot name=\"r\"><link name=\"a\">{}</link></robot>", shape.repeat(30_000));
    let ground = Import { ground: Some(Contact::default()), ..Import::default() };
    let begin = std::time::Instant::now();
    Robot::from_urdf("same.urdf", &same, &ground).unwrap();
    // It took minutes when each name was looked for from the beginning.
    assert!(begin.elapsed().as_secs() < 20, "{:?}", begin.elapsed());
    // A chain with many links.
    let count = 20_000;
    let mut long = String::from("<robot name=\"long\"><link name=\"l0\"/>");
    for k in 1..=count {
        let before = k - 1;
        let _ = write!(
            long,
            r#"<link name="l{k}">{LINK}</link><joint name="j{k}" type="continuous">
            <parent link="l{before}"/><child link="l{k}"/></joint>"#
        );
    }
    long += "</robot>";
    let robot = Robot::from_urdf("long.urdf", &long, &Import::default()).unwrap();
    assert_eq!(assembled(&robot.mechanism).degrees_of_freedom(), count);
}

/// Such a file would otherwise take all memory.
#[cfg(unix)]
#[test]
fn a_file_without_end_is_an_error() {
    let messages = Robot::open("/dev/zero", &Import::default()).unwrap_err();
    assert_eq!(messages[0].code.as_deref(), Some("unreadable-file"));
    assert!(messages[0].message.contains("64 MiB"), "{}", messages[0].message);
}
