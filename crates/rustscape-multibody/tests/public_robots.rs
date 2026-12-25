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
        20.993_9,
        6,
        &[
            3.148_920_914_08,
            -54.012_921_016_9,
            -13.294_814_322_1,
            0.153_161_915_807,
            -0.447_985_862_095,
            -0.003_462_625_272_72,
        ],
    ),
    (
        "solo12",
        2.500_002_79,
        12,
        &[
            0.145_414_771_315,
            -0.021_155_378_239_7,
            -0.011_421_852_798_3,
            -0.054_972_395_104_9,
            0.037_856_411_764,
            -0.000_429_341_229_877,
            0.048_888_605_175_8,
            0.062_469_904_914_8,
            0.015_494_296_342_1,
            -0.140_294_182_721,
            -0.001_028_673_496_8,
            0.008_319_121_301_1,
        ],
    ),
    // One finger follows the other, whose drive moves both.
    (
        "panda",
        17.451_901,
        8,
        &[
            -0.007_327_353_323_74,
            6.018_485_360_41,
            -0.093_004_499_888_6,
            -8.922_462_035_36,
            -0.211_949_007_774,
            2.333_791_434_9,
            -0.023_528_274_159_2,
            0.002_726_226_378_25,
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
