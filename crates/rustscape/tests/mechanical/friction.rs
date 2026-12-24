//! Dry friction in both models and in all mechanical domains.

use crate::bench::{Bench, account};

const SMOOTH: &str = "foundation.enum.friction_model.smooth";
const STICKS: &str = "foundation.enum.friction_model.modechart";

/// Something that moves over a surface and is pushed by `effort`.
struct Case {
    name: &'static str,
    sections: &'static str,
    /// The speed and the friction.
    speed: &'static str,
    friction: &'static str,
    /// The sign of the friction for a positive speed.
    sign: f64,
}

const CASES: [Case; 4] = [
    Case {
        name: "translational",
        sections: "inputs
            effort = {0, 'N'};
          end
          components
            body = foundation.mechanical.translational.mass(mass = {2, 'kg'}, v.value = {SPEED, 'm/s'});
            surface = foundation.mechanical.translational.friction(brkwy_frc = {BREAK, 'N'},
              Col_frc = {10, 'N'}, visc_coef = {VISCOUS, 'N*s/m'}, model = MODEL);
            push = foundation.mechanical.sources.force;
            frame = foundation.mechanical.translational.reference;
          end
          connections
            connect(effort, push.S);
            connect(push.R, body.M, surface.R);
            connect(push.C, surface.C, frame.V);
          end",
        speed: "body.v",
        friction: "surface.f",
        sign: 1.0,
    },
    Case {
        name: "rotational",
        sections: "inputs
            effort = {0, 'N*m'};
          end
          components
            body = foundation.mechanical.rotational.inertia(inertia = {2, 'kg*m^2'},
              w.value = {SPEED, 'rad/s'});
            surface = foundation.mechanical.rotational.friction(brkwy_trq = {BREAK, 'N*m'},
              Col_trq = {10, 'N*m'}, visc_coef = {VISCOUS, 'N*m*s/rad'}, model = MODEL);
            push = foundation.mechanical.sources.torque;
            frame = foundation.mechanical.rotational.reference;
          end
          connections
            connect(effort, push.S);
            connect(push.R, body.I, surface.R);
            connect(push.C, surface.C, frame.W);
          end",
        speed: "body.w",
        friction: "surface.t",
        sign: 1.0,
    },
    Case {
        name: "with positions",
        sections: "inputs
            effort = {0, 'N'};
          end
          components
            body = foundation.translational.mass(mass = {2, 'kg'}, v.value = {SPEED, 'm/s'});
            surface = foundation.translational.friction(brkwy_frc = {BREAK, 'N'},
              Col_frc = {10, 'N'}, visc_coef = {VISCOUS, 'N*s/m'}, model = MODEL);
            push = foundation.translational.sources.force;
            frame = foundation.translational.world;
          end
          connections
            connect(effort, push.S);
            connect(push.R, body.R, surface.F);
            connect(surface.B, frame.R);
          end",
        speed: "body.v",
        friction: "surface.f",
        sign: -1.0,
    },
    Case {
        name: "with angles",
        sections: "inputs
            effort = {0, 'N*m'};
          end
          components
            body = foundation.rotational.inertia(inertia = {2, 'kg*m^2'}, w.value = {SPEED, 'rad/s'});
            surface = foundation.rotational.friction(brkwy_trq = {BREAK, 'N*m'},
              Col_trq = {10, 'N*m'}, visc_coef = {VISCOUS, 'N*m*s/rad'}, model = MODEL);
            push = foundation.rotational.sources.torque;
            frame = foundation.rotational.world;
          end
          connections
            connect(effort, push.S);
            connect(push.R, body.F, surface.F);
            connect(surface.B, frame.R);
          end",
        speed: "body.w",
        friction: "surface.t",
        sign: -1.0,
    },
];

impl Case {
    fn bench(&self, model: &str, speed: f64, breakaway: f64, viscous: f64) -> Bench {
        let sections = self
            .sections
            .replace("MODEL", model)
            .replace("SPEED", &speed.to_string())
            .replace("BREAK", &breakaway.to_string())
            .replace("VISCOUS", &viscous.to_string());
        Bench::new(&[], &sections)
    }
}

#[test]
fn a_sliding_body_stops_and_really_rests() {
    for case in &CASES {
        // 10 N stop 2 kg with 3 m/s after 0.6 s.
        let mut bench = case.bench(STICKS, 3.0, 10.0, 0.0);
        bench.to(0.3).is(case.speed, 1.5, 1e-7).is(case.friction, case.sign * 10.0, 1e-9);
        for time in [0.601, 1.0, 100.0] {
            bench.to(time).is(case.speed, 0.0, 0.0).is("surface.surface", 1.0, 0.0);
        }
        let report = bench.audit(&["push"]);
        account(&report, "body", -9.0, 0.0);
        account(&report, "surface", 0.0, 9.0);
    }
}

#[test]
fn a_resting_body_moves_when_the_breakaway_friction_is_exceeded() {
    for case in &CASES {
        for direction in [1.0, -1.0] {
            let mut bench = case.bench(STICKS, 0.0, 15.0, 0.0);
            bench.run.set_input_ramp("effort", 0.0, direction * 5.0).unwrap();
            // The surface takes what pushes the body.
            bench.to(2.99).is(case.speed, 0.0, 0.0);
            bench.is(case.friction, case.sign * direction * 14.95, 1e-9);
            bench.to(3.1);
            assert!(direction * bench.value(case.speed) > 0.0, "{}", case.name);
            // Far above the speed of the drop, only 10 N are left.
            bench.to(5.0).is(case.friction, case.sign * direction * 10.0, 1e-6);
            let report = bench.audit(&["push"]);
            assert!(report.account("surface").unwrap().dissipated > 1.0);
        }
    }
}

#[test]
fn the_smooth_law_has_its_peak_at_the_breakaway_speed() {
    for case in &CASES {
        for (speed, dry) in [(0.1, 15.0), (-0.1, -15.0), (2.0, 10.0)] {
            let mut bench = case.bench(SMOOTH, speed, 15.0, 3.0);
            bench.to(0.0);
            // tanh(10) is one except for 4e-9.
            bench.is(case.friction, case.sign * (dry + 3.0 * speed), 1e-7);
        }
        let mut bench = case.bench(SMOOTH, 0.0, 15.0, 0.0);
        bench.run.set_input("effort", 9.0).unwrap();
        // It creeps where tanh gives nine tenths of the Coulomb friction.
        bench.to(3.0);
        let creep = bench.value(case.speed);
        assert!(creep > 0.0 && creep < 0.02, "{}: {creep}", case.name);
        bench.is(case.friction, case.sign * 9.0, 1e-5);
        bench.audit(&["push"]);
    }
}

#[test]
fn both_models_brake_alike_at_speed() {
    for case in &CASES {
        for model in [SMOOTH, STICKS] {
            // 2 v' = -10 - 4 v
            let mut bench = case.bench(model, 5.0, 10.0, 4.0);
            let speed = 7.5 * f64::exp(-2.0 * 0.4) - 2.5;
            bench.to(0.4).is(case.speed, speed, 1e-6);
            let report = bench.audit(&["push"]);
            account(&report, "surface", 0.0, 25.0 - speed * speed);
        }
    }
}

/// A block on a slowly moving belt, held by a spring, alternates between
/// sticking and slipping.
#[test]
fn stick_and_slip_repeat() {
    let mut bench = Bench::new(
        &["foundation.mechanical.translational.*"],
        "components
            body = mass(v.value = {0.01, 'm/s'});
            surface = friction(brkwy_frc = {12, 'N'}, Col_frc = {8, 'N'}, brkwy_vel = {1, 'mm/s'},
              visc_coef = {0, 'N*s/m'}, model = foundation.enum.friction_model.modechart);
            pull = spring(spr_rate = {400, 'N/m'});
            belt = foundation.mechanical.sources.constant_velocity(v0 = {0.01, 'm/s'});
            frame = reference;
          end
          connections
            connect(body.M, surface.R, pull.R);
            connect(surface.C, belt.R);
            connect(pull.C, belt.C, frame.V);
          end",
    );
    // The belt takes the block along until the spring pulls with 12 N.
    bench.to(2.9).is("pull.x", 0.029, 1e-9).is("surface.v", 0.0, 0.0);
    let mut slips = 0;
    let mut stuck = true;
    for step in 0..1700_u32 {
        bench.to(2.9 + 0.01 * f64::from(step));
        let now = (bench.value("surface.surface") - 1.0).abs() < 0.5;
        slips += usize::from(stuck && !now);
        stuck = now;
    }
    // After a slip the spring is shorter by about twice (12 - 8) / 400 m, for
    // which the belt needs 2 s.
    assert!((7..=9).contains(&slips), "{slips}");
    bench.audit(&["belt"]);
}

/// The friction is overcome from the beginning. Rounding errors of the speed at
/// the start once made the surfaces stick and slip without end.
#[test]
fn a_heavy_block_slides_down_at_once() {
    for (mass, angle) in [(5.0, 90.0), (5.0, -90.0), (5.1, 89.0), (0.02, 90.0), (1000.0, 20.0)] {
        let sections = format!(
            "components
                block = weighted_mass(mass = {{{mass}, 'kg'}}, incline = {{{angle}, 'deg'}});
                surface = friction(brkwy_frc = {{0.05, 'N'}}, Col_frc = {{0.05, 'N'}},
                  visc_coef = {{1, 'N*s/m'}}, model = foundation.enum.friction_model.modechart);
                frame = reference;
              end
              connections
                connect(block.M, surface.R);
                connect(surface.C, frame.V);
              end"
        );
        let mut bench = Bench::new(&["foundation.mechanical.translational.*"], &sections);
        // m v' = m g sin(angle) - 0.05 N - 1 N s/m * v, downwards.
        let pull = mass * 9.81 * f64::to_radians(angle).sin();
        let end = pull - 0.05 * pull.signum();
        bench.to(0.5).is("block.v", -end * (1.0 - f64::exp(-0.5 / mass)), 1e-6);
        bench.audit(&[]);
    }
}
