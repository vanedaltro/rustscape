//! Descriptions of real robots, which are fetched only by a command:
//!
//! ```text
//! sh crates/rustscape-multibody/tests/urdf/fetch.sh DIRECTORY
//! RUSTSCAPE_ROBOTS=DIRECTORY cargo test -p rustscape-multibody --test public_robots -- --ignored
//! ```

mod common;

use std::path::PathBuf;

use common::{all_near, assembled, near, text};
use rustscape_multibody::{Import, Law, Robot};

/// Name, mass in kg, freedom of the joints, and torques in N*m or N.
type Expected = (&'static str, f64, usize, &'static [f64]);

/// The masses are the sums of those in the files. The torques come from the
/// program pinocchio 4.1.0, which reads the same files.
const ROBOTS: [Expected; 3] = [
    (
        "ur5",
        20.9939,
        6,
        &[
            3.14892091408,
            -54.0129210169,
            -13.2948143221,
            0.153161915807,
            -0.447985862095,
            -0.00346262527272,
        ],
    ),
    (
        "solo12",
        2.50000279,
        12,
        &[
            0.145414771315,
            -0.0211553782397,
            -0.0114218527983,
            -0.0549723951049,
            0.037856411764,
            -0.000429341229877,
            0.0488886051758,
            0.0624699049148,
            0.0154942963421,
            -0.140294182721,
            -0.0010286734968,
            0.0083191213011,
        ],
    ),
    // One finger follows the other, whose drive moves both.
    (
        "panda",
        17.451901,
        8,
        &[
            -0.00732735332374,
            6.01848536041,
            -0.0930044998886,
            -8.92246203536,
            -0.211949007774,
            2.3337914349,
            -0.0235282741592,
            0.00272622637825,
        ],
    ),
];

#[test]
#[ignore = "needs robots from fetch.sh"]
fn public_robots_have_their_masses_joints_and_torques() {
    let place = std::env::var_os("RUSTSCAPE_ROBOTS").map(PathBuf::from);
    let place = place.expect("RUSTSCAPE_ROBOTS names the directory given to fetch.sh");
    for (name, mass, freedom, torques) in ROBOTS {
        let file = place.join(format!("{name}.urdf"));
        let robot = Robot::open(&file, &Import::default());
        let robot = robot.unwrap_or_else(|errors| panic!("{}", text(&errors)));
        near(robot.mechanism.bodies().map(|(_, _, own)| own.mass).sum(), mass, 1e-12);
        assert_eq!(robot.drives.len(), freedom, "{name}");

        // The other program knows no stops, damping or friction.
        let mut plain = robot.mechanism.clone();
        let joints: Vec<_> = plain.joints().map(|(joint, _)| joint).collect();
        for joint in joints {
            let own = plain.joint_mut(joint).unwrap();
            *own = own.clone().with(0, Law::default());
        }
        let own = assembled(&plain);
        assert_eq!(own.degrees_of_freedom(), freedom, "{name}");
        let mut state = own.start();
        let mut accelerations = vec![0.0; state.velocities.len()];
        for (k, drive) in (1..).zip(&robot.drives) {
            let x = f64::from(k);
            let velocity = own.velocities_of(drive.joint).start;
            state.positions[own.positions_of(drive.joint).start] = 0.3 * (1.7 * x).sin();
            state.velocities[velocity] = (2.3 * x).cos();
            accelerations[velocity] = (0.9 * x).sin();
        }
        if let Some(finger) = plain.find_joint("panda_finger_joint2") {
            let leader = robot.drives[7].joint;
            let (own, leader) = (own.positions_of(finger).start, own.positions_of(leader).start);
            // Joints with one motion have the same numbers for both.
            state.positions[own] = state.positions[leader];
            state.velocities[own] = state.velocities[leader];
        }
        let found = own.inverse_dynamics(&state, &accelerations).unwrap();
        let found: Vec<f64> =
            robot.drives.iter().map(|d| found[own.velocities_of(d.joint).start]).collect();
        all_near(&found, torques, 1e-9);

        // It falls under its weight in the solver.
        let own = assembled(&robot.mechanism);
        let mut run = common::simulator(&own, common::precise(1e-5));
        common::advance(&mut run, 0.2);
    }
}
