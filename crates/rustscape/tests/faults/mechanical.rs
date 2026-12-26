//! Parts that move, of both kinds of mechanical domains.

use crate::faults::{Case, case, check};

/// Names of one of the four domains.
struct Domain {
    package: &'static str,
    /// Member that is at rest, and its node.
    still: &'static str,
    /// Source with a constant speed.
    drive: &'static str,
    speed: &'static str,
    angle: &'static str,
    push: &'static str,
    /// What of a branch is driven and what is still.
    nodes: [&'static str; 2],
    body: &'static str,
    /// Sign of what a branch reports when its driven end moves forwards.
    sign: f64,
}

const DOMAINS: [Domain; 4] = [
    Domain {
        package: "mechanical.rotational",
        still: "still = foundation.mechanical.rotational.reference; | still.W drive.C",
        drive: "foundation.mechanical.sources.constant_angular_velocity(w0 = {10, 'rad/s'})",
        speed: "rad/s",
        angle: "rad",
        push: "N*m",
        nodes: ["R", "C"],
        body: "inertia(inertia = {0.1, 'kg*m^2'}, w.value = {10, 'rad/s'})|I|w|t",
        sign: 1.0,
    },
    Domain {
        package: "mechanical.translational",
        still: "still = foundation.mechanical.translational.reference; | still.V drive.C",
        drive: "foundation.mechanical.sources.constant_velocity(v0 = {10, 'm/s'})",
        speed: "m/s",
        angle: "m",
        push: "N",
        nodes: ["R", "C"],
        body: "mass(mass = {0.1, 'kg'}, v.value = {10, 'm/s'})|M|v|f",
        sign: 1.0,
    },
    Domain {
        package: "rotational",
        still: "still = foundation.rotational.world; | still.R",
        drive: "foundation.rotational.sources.constant_angular_velocity(w0 = {10, 'rad/s'})",
        speed: "rad/s",
        angle: "rad",
        push: "N*m",
        nodes: ["F", "B"],
        body: "inertia(inertia = {0.1, 'kg*m^2'}, w.value = {10, 'rad/s'})|B|w|t",
        sign: -1.0,
    },
    Domain {
        package: "translational",
        still: "still = foundation.translational.world; | still.R",
        drive: "foundation.translational.sources.constant_velocity(v0 = {10, 'm/s'})",
        speed: "m/s",
        angle: "m",
        push: "N",
        nodes: ["F", "B"],
        body: "mass(mass = {0.1, 'kg'}, v.value = {10, 'm/s'})|R|v|f",
        sign: -1.0,
    },
];

impl Domain {
    /// A part that is driven at a speed of 10.
    fn driven(&self, name: &str, part: &str, choice: &str, expected: f64, tolerance: f64) -> Case {
        let Self { package, still, drive, nodes: [moved, held], .. } = self;
        let (rest, net) = still.split_once('|').unwrap();
        let variable = self.body.split('|').nth(3).unwrap();
        case(
            &format!("{package}.{name}"),
            &format!("{rest} drive = {drive}; x = foundation.{package}.{part};"),
            &format!("{net} x.{held}; drive.R x.{moved}"),
            choice,
            2.0,
        )
        .is(&format!("x.{variable}"), self.sign * expected, tolerance)
    }

    /// A body with a speed of 10 that a part brakes.
    fn coasting(&self, name: &str, part: &str, choice: &str, stop: f64) -> (Case, String) {
        let Self { package, still, nodes: [moved, held], .. } = self;
        let (rest, net) = still.split_once('|').unwrap();
        let net = net.split_whitespace().next().unwrap();
        let mut body = self.body.split('|');
        let (kind, node) = (body.next().unwrap(), body.next().unwrap());
        let made = case(
            &format!("{package}.{name}"),
            &format!("{rest} body = foundation.{package}.{kind}; x = foundation.{package}.{part};"),
            &format!("{net} x.{held}; body.{node} x.{moved}"),
            choice,
            stop,
        );
        (made, format!("body.{}", body.next().unwrap()))
    }

    fn cases(&self) -> Vec<Case> {
        let Self { speed, angle, push, .. } = self;
        let turning = *angle == "rad";
        let kind = if turning { "trq" } else { "frc" };
        let friction = |rest: f64, slide: f64, viscous: f64| {
            format!(
                "friction(brkwy_{kind} = {{{rest}, '{push}'}}, Col_{kind} = {{{slide}, '{push}'}}, ...
                 visc_coef = {{{viscous}, '{push}*s/{angle}'}}, brkwy_vel = {{0.1, '{speed}'}})"
            )
        };
        let spring = format!("spring(spr_rate = {{5, '{push}/{angle}'}})");
        let seized = format!(
            "x.seized(from = 0.05 s, {} = 20 {push})",
            if turning { "torque" } else { "force" }
        );
        // 20 brake 0.1 with 200 per second, so 10 takes 50 ms. The formula of the
        // friction rounds the end off, but its curve is antisymmetric in time.
        let (brakes, moving) =
            self.coasting("friction.seized", &friction(0.0, 0.0, 0.0), &seized, 0.08);
        let (stopped, resting) =
            self.coasting("friction.seized", &friction(0.0, 0.0, 0.0), &seized, 0.2);
        vec![
            self.driven(
                "friction.worn",
                &friction(3.0, 2.0, 0.5),
                "x.worn(from = 1 s)",
                3.0 * 7.0,
                1e-9,
            ),
            brakes.is(&moving, 10.0 - 200.0 * 0.03, 1e-6),
            stopped.is(&resting, 0.0, 1e-6),
            self.driven(
                "damper.leaking",
                &format!("damper(D = {{2, '{push}*s/{angle}'}})"),
                "x.leaking(from = 1 s, growth = 2 s, share = 0.2)",
                10.0 * 2.0 * 0.6,
                1e-9,
            ),
            self.driven("spring.broken", &spring, "x.broken(from = 1 s)", 1e-5, 1e-12)
                .stores("x", 0.0, 0.0),
            self.driven(
                "spring.weakened",
                &spring,
                "x.weakened(from = 1 s)",
                0.7 * 5.0 * 20.0,
                1e-6,
            )
            .stores("x", 0.7 * 5.0 * 20.0 * 20.0 / 2.0, 1e-5),
        ]
    }
}

fn mechanisms() -> Vec<Case> {
    let turning = "still = foundation.mechanical.rotational.reference;
        drive = foundation.mechanical.sources.constant_angular_velocity(w0 = {10, 'rad/s'});";
    let slip = |package: &str, still: &str, drive: &str, mass: &str, damper: &str, nets: &str| {
        // Before, the rim pushes with 5 N to keep 0.5 m/s. With 1 N the body slows
        // down to 0.1 m/s with a time constant of 0.1 s, once a slip much smaller
        // than its speed has built up the friction.
        case(
            &format!("{package}.mechanisms.wheel_axle.slipping"),
            &format!(
                "{still} drive = {drive}(w0 = {{10, 'rad/s'}}); x = foundation.{package}.mechanisms.wheel_axle;
                 body = {mass}(v.value = {{0.5, 'm/s'}}); drag = {damper}(D = {{10, 'N*s/m'}});"
            ),
            nets,
            "x.slipping(from = 1 s, grip = 1 N, creep = 1e-6 m/s)",
            1.2,
        )
        .is("body.v", 0.1 + 0.4 * (-2.0_f64).exp(), 1e-6)
    };
    vec![
        case(
            "mechanical.mechanisms.gear_box.broken",
            &format!(
                "{turning} x = foundation.mechanical.mechanisms.gear_box;
                 disc = foundation.mechanical.rotational.inertia(w.value = {{2, 'rad/s'}});
                 drag = foundation.mechanical.rotational.damper(D = {{0.05, 'N*m*s/rad'}});"
            ),
            "still.W drive.C drag.C; drive.R x.S; x.O disc.I; disc.J drag.R",
            "x.broken(from = 1 s, drag = 1e-9 N*m*s/rad)",
            1.2,
        )
        .is("disc.w", 2.0 * (-1.0_f64).exp(), 1e-6),
        case(
            "mechanical.mechanisms.rack_pinion.broken",
            &format!(
                "{turning} x = foundation.mechanical.mechanisms.rack_pinion;
                 wall = foundation.mechanical.translational.reference;
                 body = foundation.mechanical.translational.mass(v.value = {{0.5, 'm/s'}});
                 drag = foundation.mechanical.translational.damper(D = {{5, 'N*s/m'}});"
            ),
            "still.W drive.C x.C; drive.R x.R; wall.V x.G drag.C; x.P body.M; body.N drag.R",
            "x.broken(from = 1 s)",
            1.2,
        )
        .is("body.v", 0.5 * (-1.0_f64).exp(), 1e-6),
        slip(
            "mechanical",
            "still = foundation.mechanical.rotational.reference; wall = foundation.mechanical.translational.reference;",
            "foundation.mechanical.sources.constant_angular_velocity",
            "foundation.mechanical.translational.mass",
            "foundation.mechanical.translational.damper",
            "still.W drive.C; drive.R x.A; x.P body.M; body.N drag.R; wall.V drag.C",
        ),
        slip(
            "rotational",
            "still = foundation.translational.world;",
            "foundation.rotational.sources.constant_angular_velocity",
            "foundation.translational.mass",
            "foundation.translational.damper",
            "drive.R x.A; x.P body.R drag.F; still.R drag.B",
        ),
    ]
}

pub fn cases() -> Vec<Case> {
    DOMAINS.iter().flat_map(Domain::cases).chain(mechanisms()).collect()
}

#[test]
fn faults_of_moving_parts_do_what_they_say() {
    check("", "", &cases());
}
