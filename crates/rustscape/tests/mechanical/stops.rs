//! Hard stops: impacts, rest, release and penetration.

use std::sync::Arc;

use rustscape::solver::{Settings, Simulator};

use crate::bench::{Bench, account, text, tight, try_compile};

const G: f64 = 9.81;

/// A ball above the ground, first with velocities only and then with positions.
/// `MODEL` stands for the parameters of the stop.
const BALLS: [(&str, &str); 2] = [
    (
        "ball.x",
        "inputs
            lift = {0, 'N'};
          end
          components
            ball = foundation.mechanical.translational.weighted_mass(mass = {0.5, 'kg'}, x.value = {1, 'm'});
            ground = foundation.mechanical.translational.hard_stop(lower_bnd = {0, 'm'}, upper_bnd = {9, 'm'},
              x.value = {1, 'm'}, MODEL);
            hand = foundation.mechanical.sources.force;
            frame = foundation.mechanical.translational.reference;
          end
          connections
            connect(lift, hand.S);
            connect(ball.M, ground.R, hand.R);
            connect(ground.C, hand.C, frame.V);
          end",
    ),
    (
        "ground.length",
        "inputs
            lift = {0, 'N'};
          end
          components
            ball = foundation.translational.mass(mass = {0.5, 'kg'});
            radius = foundation.translational.spacer(length.value = {0.1, 'm'});
            ground = foundation.translational.hard_stop(MODEL);
            height = foundation.translational.initial_length(length.value = {1.1, 'm'});
            hand = foundation.translational.sources.force;
            slope = foundation.translational.properties(beta = {90, 'deg'});
            frame = foundation.translational.world;
          end
          connections
            connect(lift, hand.S);
            connect(ball.R, radius.F, hand.R, slope.R, height.F);
            connect(radius.B, ground.F);
            connect(ground.B, height.B, frame.R);
          end",
    ),
];

fn ball(sections: &str, model: &str) -> Bench {
    Bench::new(&[], &sections.replace("MODEL", model))
}

const RIGID: [&str; 2] = [
    "model = simscape.enum.hardstop.modechart, rest_low = 0.6",
    "model = simscape.enum.hardstop.modechart, rest = 0.6",
];

#[test]
fn a_ball_bounces_and_comes_to_rest() {
    for ((height, sections), model) in BALLS.iter().zip(RIGID) {
        let mut bench = ball(sections, model);
        let fall = f64::sqrt(2.0 / G);
        // In the middle of the first two flights it is highest.
        let first = fall * 1.6;
        bench.to(first).is("ball.v", 0.0, 1e-7).is(height, 0.36, 1e-7);
        bench.to(fall * (1.0 + 1.2 + 0.36)).is(height, 0.6_f64.powi(4), 1e-7);
        // Between two impacts nothing but motion and height changes.
        let before = bench.audit(&["hand"]);
        account(&before, "ground", 0.0, 0.5 * G * (1.0 - 0.36 * 0.36));
        // Without a limit, infinitely many bounces would end at this time.
        let end = fall * (1.0 + 0.6) / (1.0 - 0.6);
        bench.to(end).is("ball.v", 0.0, 0.0);
        bench.to(1000.0).is("ball.v", 0.0, 0.0).is(height, 0.0, 1e-9);
        // All its energy was lost in the stop.
        let report = bench.audit(&["hand"]);
        account(&report, "ball", -0.5 * G, 0.0);
        account(&report, "ground", 0.0, 0.5 * G);
    }
}

#[test]
fn a_resting_ball_leaves_when_it_is_lifted() {
    for ((height, sections), model) in BALLS.iter().zip(RIGID) {
        let mut bench = ball(sections, model);
        bench.to(5.0);
        // The weight is reached after one second.
        bench.run.set_input_ramp("lift", 0.0, 0.5 * G).unwrap();
        bench.to(5.99).is("ball.v", 0.0, 0.0);
        bench.to(7.0);
        bench.is("ball.v", G / 2.0, 1e-6).is(height, G / 6.0, 1e-6).is("ground.contact", 0.0, 0.0);
        bench.audit(&["hand"]);
    }
}

#[test]
fn a_soft_stop_yields_as_much_as_its_stiffness_allows() {
    let models = [
        "stiff_low = {1e4, 'N/m'}, D_low = {60, 'N*s/m'}",
        "stiffness = {1e4, 'N/m'}, D = {60, 'N*s/m'}",
    ];
    for ((height, sections), model) in BALLS.iter().zip(models) {
        let mut bench = ball(sections, model);
        // The fastest impact without damping would go this deep.
        let deepest = f64::sqrt(G / 1e4) + 1e-4;
        let mut least = 0.0_f64;
        for step in 1..=400_u32 {
            bench.to(0.44 + 1e-4 * f64::from(step));
            least = least.min(bench.value(height));
        }
        assert!(least < -0.005 && least > -deepest, "{least}");
        // At rest it carries the weight. That is deeper than the transition.
        let depth = 0.5 * G / 1e4;
        bench.to(20.0).is(height, -depth, 1e-7).is("ball.v", 0.0, 1e-6);
        let report = bench.audit(&["hand"]);
        account(&report, "ball", -0.5 * G * (1.0 + depth), 0.0);
        let lost = report.account("ground").unwrap().dissipated;
        assert!((lost - 0.5 * G).abs() < 1e-2, "{lost}");
    }
}

/// Two bodies with a stop between them, which limits their distance.
#[test]
fn an_impact_between_two_bodies_keeps_their_momentum() {
    let sections = "components
        a = mass(mass = {2, 'kg'}, v.value = {1, 'm/s'});
        b = mass(mass = {3, 'kg'});
        rope = hard_stop(model = simscape.enum.hardstop.modechart, rest_up = 0.5);
      end
      connections
        connect(a.N, rope.R);
        connect(rope.C, b.M);
      end";
    let used = ["foundation.mechanical.translational.*"];
    let settings = Settings { conserve_impulses: true, ..tight() };
    let mut bench = Bench::with_settings(&used, sections, settings);
    // The speed of the centre is 0.4 m/s; the relative speed halves and turns.
    bench.to(0.2).is("a.v", 0.4 - 0.5 * 0.6, 1e-9).is("b.v", 0.4 + 0.5 * 0.4, 1e-9);
    let report = bench.audit(&[]);
    account(&report, "a", 0.1 * 0.1 - 1.0, 0.0);
    account(&report, "b", 1.5 * 0.36, 0.0);
    account(&report, "rope", 0.0, 1.0 - 0.01 - 0.54);
}

/// Rotating stops, first with speeds only and then with angles.
const ROTORS: [&str; 2] = [
    "components
        rotor = foundation.mechanical.rotational.inertia(inertia = {0.5, 'kg*m^2'}, w.value = {2, 'rad/s'});
        stop = foundation.mechanical.rotational.hard_stop(upper_bnd = {0.3, 'rad'}, lower_bnd = {-0.2, 'rad'},
          MODEL);
        frame = foundation.mechanical.rotational.reference;
      end
      connections
        connect(rotor.I, stop.R);
        connect(stop.C, frame.W);
      end",
    "components
        rotor = foundation.rotational.inertia(inertia = {0.5, 'kg*m^2'}, w.value = {2, 'rad/s'});
        stop = foundation.rotational.hard_stop(upper_bnd = {0.3, 'rad'}, lower_bnd = {-0.2, 'rad'},
          MODEL);
        frame = foundation.rotational.world;
      end
      connections
        connect(rotor.B, stop.F);
        connect(stop.B, frame.R);
      end",
];

#[test]
fn a_rotor_bounces_between_two_stops() {
    let model = "model = simscape.enum.hardstop.modechart, rest_up = 0.8, rest_low = 0.5";
    for sections in ROTORS {
        let mut bench = Bench::new(&[], &sections.replace("MODEL", model));
        bench.to(0.2).is("rotor.w", -1.6, 1e-9);
        // It reaches the other side after 0.5 rad at 1.6 rad/s.
        bench.to(0.15 + 0.5 / 1.6 + 0.01).is("rotor.w", 0.8, 1e-9);
        let report = bench.audit(&[]);
        account(&report, "rotor", 0.25 * (0.64 - 4.0), 0.0);
        account(&report, "stop", 0.0, 0.25 * (4.0 - 0.64));
    }
}

#[test]
fn a_soft_rotating_stop_returns_what_its_spring_stored() {
    let model = "stiff_up = {500, 'N*m/rad'}, D_up = {0, 'N*m*s/rad'}, transition = {1, 'mrad'}";
    for sections in ROTORS {
        let mut bench = Bench::new(&[], &sections.replace("MODEL", model));
        bench.to(0.15 + 0.01);
        assert!(bench.value("rotor.w") < 2.0);
        let deep = bench.audit(&[]);
        assert!(deep.account("stop").unwrap().stored > 0.05);
        // Half a period of an oscillator with sqrt(1000) rad/s is 0.1 s.
        bench.to(0.3).is("rotor.w", -2.0, 1e-6);
        let report = bench.audit(&[]);
        account(&report, "stop", 0.0, 0.0);
    }
}

/// A stop that takes the whole energy at once, and one that is met slowly.
#[test]
fn without_restitution_contact_begins_at_once() {
    let sections = "components
        body = mass(v.value = {SPEED, 'm/s'});
        stop = hard_stop(model = simscape.enum.hardstop.modechart, rest_up = REST, contact_vel = {0.1, 'm/s'});
        push = foundation.mechanical.sources.constant_force(f0 = {1, 'mN'});
        frame = reference;
      end
      connections
        connect(body.M, stop.R, push.R);
        connect(stop.C, push.C, frame.V);
      end";
    for (speed, rest) in [("1", "0"), ("0.05", "0.9")] {
        let sections = sections.replace("SPEED", speed).replace("REST", rest);
        let mut bench = Bench::new(&["foundation.mechanical.translational.*"], &sections);
        bench
            .to(10.0)
            .is("stop.contact", 3.0, 0.0)
            .is("stop.x", 0.1, 1e-9)
            .is("stop.f", 1e-3, 1e-12);
        let speed: f64 = speed.parse().unwrap();
        let report = bench.audit(&["push"]);
        account(&report, "stop", 0.0, speed * speed / 2.0 + 1e-4);
    }
}

/// Something that rubs on a surface and hits a stop after 0.1 m or rad, in all
/// domains, with the name of its speed and the direction it starts in.
const RUBBING: [(&str, &str, f64); 4] = [
    (
        "components
            body = foundation.mechanical.translational.mass(mass = {2, 'kg'}, v.value = {2, 'm/s'});
            stop = foundation.mechanical.translational.hard_stop(rest_up = 0.5,
              model = simscape.enum.hardstop.modechart);
            surface = foundation.mechanical.translational.friction(brkwy_frc = {1, 'N'}, Col_frc = {1, 'N'},
              visc_coef = {0, 'N*s/m'}, model = foundation.enum.friction_model.modechart);
            frame = foundation.mechanical.translational.reference;
          end
          connections
            connect(body.M, stop.R, surface.R);
            connect(stop.C, surface.C, frame.V);
          end",
        "body.v",
        1.0,
    ),
    (
        "components
            body = foundation.mechanical.rotational.inertia(inertia = {2, 'kg*m^2'}, w.value = {2, 'rad/s'});
            stop = foundation.mechanical.rotational.hard_stop(rest_up = 0.5,
              model = simscape.enum.hardstop.modechart);
            surface = foundation.mechanical.rotational.friction(brkwy_trq = {1, 'N*m'}, Col_trq = {1, 'N*m'},
              visc_coef = {0, 'N*m*s/rad'}, model = foundation.enum.friction_model.modechart);
            frame = foundation.mechanical.rotational.reference;
          end
          connections
            connect(body.I, stop.R, surface.R);
            connect(stop.C, surface.C, frame.W);
          end",
        "body.w",
        1.0,
    ),
    (
        "components
            body = foundation.translational.mass(mass = {2, 'kg'}, v.value = {-2, 'm/s'});
            stop = foundation.translational.hard_stop(rest = 0.5, length = {value = {0.1, 'm'},
              priority = priority.high}, model = simscape.enum.hardstop.modechart);
            surface = foundation.translational.friction(brkwy_frc = {1, 'N'}, Col_frc = {1, 'N'},
              visc_coef = {0, 'N*s/m'}, model = foundation.enum.friction_model.modechart);
            frame = foundation.translational.world;
          end
          connections
            connect(body.R, stop.F, surface.F);
            connect(stop.B, surface.B, frame.R);
          end",
        "body.v",
        -1.0,
    ),
    (
        "components
            body = foundation.rotational.inertia(inertia = {2, 'kg*m^2'}, w.value = {-2, 'rad/s'});
            stop = foundation.rotational.hard_stop(rest_low = 0.5,
              model = simscape.enum.hardstop.modechart);
            surface = foundation.rotational.friction(brkwy_trq = {1, 'N*m'}, Col_trq = {1, 'N*m'},
              visc_coef = {0, 'N*m*s/rad'}, model = foundation.enum.friction_model.modechart);
            frame = foundation.rotational.world;
          end
          connections
            connect(body.F, stop.F, surface.F);
            connect(stop.B, surface.B, frame.R);
          end",
        "body.w",
        -1.0,
    ),
];

/// Dry friction is far too weak to catch what a stop throws back.
#[test]
fn friction_does_not_swallow_a_rebound() {
    for (sections, speed, sign) in RUBBING {
        for conserve_impulses in [false, true] {
            let settings = Settings { conserve_impulses, ..tight() };
            let mut bench = Bench::with_settings(&[], sections, settings);
            // It slows down by 0.5 m/s in each second, and half of the speed is
            // left after the impact.
            let hit = f64::sqrt(4.0 - 2.0 * 0.5 * 0.1);
            let since = 0.15 - (2.0 - hit) / 0.5;
            let after = 0.5 * hit - 0.5 * since;
            bench.to(0.15).is(speed, -sign * after, 1e-7);
            let report = bench.audit(&[]);
            account(&report, "stop", 0.0, 0.75 * hit * hit);
            account(&report, "body", after * after - 4.0, 0.0);
        }
    }
}

/// A body hits one that rests on a surface.
const PUSHED: &str = "components
        a = mass(v.value = {2, 'm/s'});
        b = mass;
        gap = hard_stop(model = simscape.enum.hardstop.modechart, rest_up = 0.5);
        surface = friction(brkwy_frc = {1, 'N'}, Col_frc = {1, 'N'}, visc_coef = {0, 'N*s/m'},
          model = foundation.enum.friction_model.modechart);
        frame = reference;
      end
      connections
        connect(a.M, gap.R);
        connect(gap.C, b.M, surface.R);
        connect(surface.C, frame.V);
      end";

#[test]
fn an_impact_breaks_a_body_loose() {
    let used = ["foundation.mechanical.translational.*"];
    let settings = Settings { conserve_impulses: true, ..tight() };
    let mut bench = Bench::with_settings(&used, PUSHED, settings);
    // The sum of the speeds stays 2 m/s and the difference becomes 1 m/s. The
    // surface then takes 1 m/s in each second from the second body.
    bench.to(0.1).is("a.v", 0.5, 1e-9).is("b.v", 1.5 - 0.05, 1e-9);
    let report = bench.audit(&[]);
    account(&report, "gap", 0.0, 2.0 - 0.125 - 1.125);
    bench.to(3.0).is("b.v", 0.0, 0.0);
}

/// The same with positions, where the rebound is seen from the other side.
#[test]
fn an_impact_breaks_a_body_loose_in_the_domain_with_positions() {
    let sections = "components
        a = mass(v.value = {2, 'm/s'}, x = {value = {-0.1, 'm'}, priority = priority.high});
        b = mass(x = {value = {0, 'm'}, priority = priority.high});
        gap = hard_stop(model = simscape.enum.hardstop.modechart, rest = 0.5);
        surface = friction(brkwy_frc = {1, 'N'}, Col_frc = {1, 'N'}, visc_coef = {0, 'N*s/m'},
          model = foundation.enum.friction_model.modechart);
        frame = world;
      end
      connections
        connect(a.R, gap.B);
        connect(gap.F, b.R, surface.F);
        connect(surface.B, frame.R);
      end";
    let settings = Settings { conserve_impulses: true, ..tight() };
    let mut bench = Bench::with_settings(&["foundation.translational.*"], sections, settings);
    bench.to(0.1).is("a.v", 0.5, 1e-9).is("b.v", 1.5 - 0.05, 1e-9);
    let report = bench.audit(&[]);
    account(&report, "gap", 0.0, 0.75);
}

/// A body that is held in contact is torn off by a rope.
#[test]
fn an_impact_ends_a_contact() {
    let sections = "components
            a = mass(v.value = {-2, 'm/s'});
            b = mass;
            wall = hard_stop(model = simscape.enum.hardstop.modechart, x.value = {0.1, 'm'});
            rope = hard_stop(model = simscape.enum.hardstop.modechart, rest_low = 0.5);
            push = foundation.mechanical.sources.constant_force(f0 = {1, 'mN'});
            frame = reference;
          end
          connections
            connect(a.M, rope.R);
            connect(rope.C, b.M, wall.R, push.R);
            connect(wall.C, push.C, frame.V);
          end";
    let used = ["foundation.mechanical.translational.*"];
    let settings = Settings { conserve_impulses: true, ..tight() };
    let mut bench = Bench::with_settings(&used, sections, settings);
    bench.to(0.04).is("wall.contact", 3.0, 0.0);
    bench.to(0.06).is("wall.contact", 0.0, 0.0);
    bench.is("a.v", -0.5, 1e-9).is("b.v", -1.5 + 1e-5, 1e-9);
    bench.audit(&["push"]);
}

/// Without the setting for impulses the speeds are a guess. This must not go
/// unnoticed, whether energy is measured or not.
#[test]
fn guessed_speeds_after_an_impact_give_a_warning() {
    let model = try_compile(&["foundation.mechanical.translational.*"], PUSHED).unwrap();
    let mut run = Simulator::new(Arc::new(model), tight()).unwrap();
    run.advance(0.1).unwrap();
    let message = text(run.warnings());
    assert!(message.contains("impulses are not balanced in the jump at 0.05"), "{message}");
    assert!(message.contains("`conserve_impulses`"), "{message}");
}

#[test]
fn an_impact_at_the_start_counts() {
    let sections = "components
            body = mass(v.value = {1, 'm/s'});
            stop = hard_stop(model = simscape.enum.hardstop.modechart, rest_up = 0.5, x.value = {0.1, 'm'});
            frame = reference;
          end
          connections
            connect(body.M, stop.R);
            connect(stop.C, frame.V);
          end";
    let mut bench = Bench::new(&["foundation.mechanical.translational.*"], sections);
    bench.to(0.1).is("body.v", -0.5, 1e-12).is("stop.x", 0.05, 1e-9);
    let report = bench.audit(&[]);
    account(&report, "body", 0.125 - 0.5, 0.0);
    account(&report, "stop", 0.0, 0.375);
}

/// The heights are given such that the gap is zero apart from rounding.
#[test]
fn a_ball_can_start_at_rest_on_the_stop() {
    for height in ["0", "0.1", "0.3", "0.7", "123.4"] {
        let sections = format!(
            "components
                ball = mass(mass = {{0.5, 'kg'}});
                radius = spacer(length.value = {{0.1, 'm'}});
                table = spacer(length.value = {{{height}, 'm'}});
                place = initial_length(length.value = {{{height} + 0.1, 'm'}});
                ground = hard_stop(model = simscape.enum.hardstop.modechart);
                slope = properties(beta = {{90, 'deg'}});
                frame = world;
              end
              connections
                connect(frame.R, table.B, place.B);
                connect(table.F, ground.B);
                connect(ground.F, radius.B);
                connect(radius.F, ball.R, slope.R, place.F);
              end"
        );
        let mut bench = Bench::new(&["foundation.translational.*"], &sections);
        bench.to(1.0).is("ball.v", 0.0, 0.0).is("ground.f", 0.5 * G, 1e-9);
    }
}
