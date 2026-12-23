//! Hard stops: impacts, rest, release and penetration.

use rustscape::solver::Settings;

use crate::bench::{Bench, account, tight};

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
