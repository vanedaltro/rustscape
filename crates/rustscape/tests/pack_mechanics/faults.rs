//! Faults of the parts against closed forms.

use std::f64::consts::PI;

use crate::faulty::{Case, case, check_package};

const IMPORTS: &str = "import foundation.mechanical.rotational.*;
import foundation.mechanical.sources.*;
import foundation.signal.sources.*;";

/// A part that is pressed with 10 mm/s from its start on.
fn pressed(part: &str, name: &str, choice: &str, stop: f64) -> Case {
    case(
        &format!("mechanics.{name}"),
        &format!(
            "hand = constant_velocity(v0 = {{10, 'mm/s'}}); x = mechanics.{part}; \
             still = foundation.mechanical.translational.reference;"
        ),
        "hand.R x.R; still.V hand.C x.C",
        choice,
        stop,
    )
}

/// Two shafts or a shaft and a slide that a broken pin separates.
fn loose(part: &str, name: &str) -> Case {
    let slide = part.contains("crank");
    let (load, nets) = if slide {
        (
            "foundation.mechanical.translational.mass(mass = {2, 'kg'}, v.priority = priority.low)",
            "x.P load.M; x.G still.V",
        )
    } else {
        ("inertia(inertia = {0.1, 'kg*m^2'}, w.priority = priority.low)", "x.O load.I")
    };
    case(
        &format!("mechanics.{name}"),
        &format!(
            "drive = constant_angular_velocity(w0 = {{5, 'rad/s'}}); x = mechanics.{part}; load = {load}; \
             still = foundation.mechanical.translational.reference; frame = reference;"
        ),
        &format!("drive.R x.S; drive.C frame.W; {nets}"),
        "x.broken(from = 1 s)",
        2.0,
    )
}

fn cases() -> Vec<Case> {
    let air = 101_325.0 * PI * 0.008_f64.powi(2) / 4.0;
    // Speeds that the slide and the rocker have when the pin breaks, at 5 rad
    let slide = {
        let (across, along) = (0.05 * f64::sin(5.0), 0.05 * f64::cos(5.0));
        -5.0 * across * (1.0 + along / (0.04 - across * across).sqrt())
    };
    let rocker = {
        let output = |angle: f64| {
            let (ax, ay) = (0.04 * angle.cos() - 0.1, 0.04 * angle.sin());
            let far = ax.hypot(ay);
            let corner = ((0.0064 + far * far - 0.0144) / (0.16 * far)).acos();
            ay.atan2(ax).rem_euclid(2.0 * PI) - corner
        };
        5.0 * (output(5.0 + 1e-6) - output(5.0 - 1e-6)) / 2e-6
    };
    vec![
        pressed("springs.coil_spring", "springs.elastic.broken", "x.broken(from = 1 s)", 2.0)
            .is("x.f", 1e-8, 1e-15)
            .stores("x", 0.0, 1e-9),
        pressed("springs.gas_spring(slow = {1, 'um/s'})", "springs.gas_spring.leaking", "x.leaking(from = 1 s)", 5.0)
            .is("x.f", (200.0 + air) * (1.0 - 0.05_f64 / 0.7).powf(-1.1) - air + 15.5, 1e-6),
        pressed("dampers.shock_absorber", "dampers.shock_absorber.leaking", "x.leaking(from = 1 s)", 2.0)
            .is("x.f", 0.2 * 30.0, 1e-9),
        pressed("mounts.rubber_mount(way_limit = {50, 'mm'})", "mounts.rubber_mount.torn", "x.torn(from = 1 s)", 2.0)
            .is("x.f", 1e-8, 1e-15)
            .stores("x", 0.0, 1e-9),
        pressed("ropes.rope", "ropes.rope.torn", "x.torn(from = 1 s)", 2.0)
            .is("x.f", 1e-8, 1e-15)
            .stores("x", 0.0, 1e-9),
        pressed("guides.linear_guide", "guides.linear_guide.worn", "x.worn(from = 1 s)", 2.0)
            .is("x.f", 5.0 * 0.004 * 500.0 + 5.0 + 0.1, 1e-9),
        loose("linkages.slider_crank", "linkages.turned_slide.broken").is("load.v", slide, 1e-5),
        loose("linkages.four_bar", "linkages.turned_shaft.broken").is("load.w", rocker, 2e-4),
        // The knee goes on alone: 100 N on 2 kg.
        case(
            "mechanics.linkages.toggle.broken",
            "push = constant_force(f0 = {100, 'N'}); knee = foundation.mechanical.translational.mass(mass = {2, 'kg'}); \
             x = mechanics.linkages.toggle; slide = foundation.mechanical.translational.mass; \
             still = foundation.mechanical.translational.reference;",
            "push.R knee.M x.K; x.P slide.M; push.C x.G still.V",
            "x.broken(from = 0 s)",
            0.03,
        )
        .is("knee.v", 1.5, 1e-6)
        .is("slide.v", 0.0, 1e-6),
        // Nothing holds the wheel that is pushed back.
        case(
            "mechanics.linkages.ratchet.lifted",
            "push = constant_torque(t0 = {-2, 'N*m'}); wheel = inertia(inertia = {0.5, 'kg*m^2'}); \
             x = mechanics.linkages.ratchet; frame = reference;",
            "push.R wheel.I x.R; push.C x.C frame.W",
            "x.lifted(from = 0 s)",
            1.0,
        )
        .is("wheel.w", -4.0, 1e-5),
    ]
}

#[test]
fn faults_of_mechanical_parts_do_what_they_say() {
    check_package("mechanics", "driveline", IMPORTS, &cases());
}
