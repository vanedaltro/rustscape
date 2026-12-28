//! Parameters outside their range, wrong starts, and loose tolerances.

use crate::bench::{Bench, fails_to_start, refuses};
use crate::{PACKS, sections};
use rustscape::solver::Settings;

/// A part with the nodes to connect, and pairs of a parameter and a part of the message.
type Case = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const CASES: &[Case] = &[
    (
        "springs.coil_spring",
        "C",
        &[
            ("wire = {0, 'mm'}", "wire must be"),
            ("diameter = {5, 'mm'}", "diameter must be"),
            ("turns = 0", "turns must be"),
            ("end_turns = -1", "end_turns must be"),
            ("shear_modulus = {0, 'GPa'}", "shear_modulus must be"),
            ("strength = {0, 'MPa'}", "strength must be"),
            ("friction = 1", "friction must be"),
            ("slow = {0, 'm/s'}", "slow must be"),
            ("block_stiffness = {0, 'N/m'}", "block_stiffness must be"),
            ("block_damping = {-1, 'N*s/m'}", "block_damping must be"),
        ],
    ),
    (
        "springs.disc_spring",
        "C",
        &[
            ("inner = {60, 'mm'}", "outer must be greater"),
            ("thickness = {0, 'mm'}", "thickness must be"),
            ("cone = {0, 'mm'}", "cone must be"),
            ("parallel = 1.5", "parallel must be"),
            ("series = 0", "series must be"),
            ("poisson = 0.5", "poisson must be"),
            ("friction = 0.6, parallel = 3", "friction must be less than"),
        ],
    ),
    (
        "springs.leaf_spring",
        "C",
        &[
            ("len = {0, 'm'}", "len must be"),
            ("width = {0, 'mm'}", "width must be"),
            ("thickness = {0, 'mm'}", "thickness must be"),
            ("full = 0, short = 0", "there must be a leaf"),
            ("travel = {0, 'mm'}", "travel must be"),
        ],
    ),
    (
        "springs.curve_spring",
        "C",
        &[("travel = {20, 'mm'}", "travel must not be less"), ("ways = {[0, 2, 1, 3], 'mm'}", "")],
    ),
    (
        "springs.constant_force_spring",
        "C",
        &[
            ("width = {0, 'mm'}", "width must be"),
            ("radius = {0.1, 'mm'}", "radius must be"),
            ("run_in = {0, 'mm'}", "run_in must be"),
            ("len = {50, 'mm'}", "len must be"),
        ],
    ),
    (
        "springs.preloaded_spring",
        "C",
        &[
            ("preload = {-1, 'N'}", "preload must be"),
            ("rate = {-1, 'N/m'}", "rate must be"),
            ("damping = {-1, 'N*s/m'}", "damping must be"),
            ("travel = {0, 'mm'}", "travel must be"),
            (
                "stops = simscape.enum.hardstop.smooth, stop_stiffness = {0, 'N/m'}",
                "stop_stiffness must be",
            ),
        ],
    ),
    (
        "springs.gas_spring",
        "C",
        &[
            ("force = {0, 'N'}", "force must be"),
            ("gas_len = {150, 'mm'}", "gas_len must be"),
            ("rod = {0, 'mm'}", "rod must be"),
            ("exponent = 0.9", "exponent must be"),
            ("temperature = {100, 'K'}", "temperature must be"),
            ("friction = {-1, 'N'}", "friction must be"),
            ("damping_out = {-1, 'N*s/m'}", "damping_out must be"),
        ],
    ),
    (
        "dampers.shock_absorber",
        "C",
        &[
            ("fast = {0.05, 'm/s'}", "fast must be"),
            ("press_fast = {100, 'N'}", "press_fast must not"),
            ("draw_slow = {0, 'N'}", "draw_slow must be"),
        ],
    ),
    (
        "mounts.rubber_mount",
        "C",
        &[
            ("stiffness = {0, 'N/m'}", "stiffness must be"),
            ("extra = {-1, 'N/m'}", "extra must be"),
            ("relax_time = {0, 's'}", "relax_time must be"),
            ("way_limit = {0, 'mm'}", "way_limit must be"),
        ],
    ),
    (
        "mounts.tuned_damper",
        "",
        &[
            ("mass = {0, 'kg'}", "mass must be"),
            ("frequency = {0, 'Hz'}", "frequency must be"),
            ("damping = -0.1", "damping must be"),
        ],
    ),
    (
        "linkages.slider_crank",
        "P G",
        &[
            ("crank = {0, 'mm'}", "crank must be"),
            ("rod = {50, 'mm'}", "rod must be"),
            ("offset = {160, 'mm'}", "rod must be"),
        ],
    ),
    ("linkages.scotch_yoke", "P G", &[("crank = {-1, 'mm'}", "crank must be")]),
    ("linkages.toggle", "G", &[("first = {0, 'mm'}", "first and second must be")]),
    (
        "linkages.four_bar",
        "O",
        &[
            ("coupler = {0, 'mm'}", "coupler must be"),
            ("crank = {100, 'mm'}", "crank and frame must"),
            ("coupler = {500, 'mm'}", "the longest link must be"),
        ],
    ),
    ("linkages.geneva", "O", &[("slots = 2", "slots must be"), ("slots = 4.5", "slots must be")]),
    (
        "linkages.cam",
        "G",
        &[
            ("lift = {0, 'mm'}", "lift must be"),
            ("rise = {0, 'deg'}", "rise and fall must be"),
            ("dwell = {-1, 'deg'}", "dwell must be"),
            ("dwell = {200, 'deg'}", "must not be more than 360 deg"),
            ("soft = {0, 'mm'}", "soft must be"),
        ],
    ),
    (
        "linkages.ratchet",
        "C",
        &[
            ("teeth = 1", "teeth must be"),
            ("click = {-1, 'J'}", "click must be"),
            ("stiffness = {0, 'N*m/rad'}", "stiffness must be"),
        ],
    ),
    (
        "ropes.rope",
        "C",
        &[
            ("stiffness = {0, 'N'}", "stiffness must be"),
            ("len = {0, 'm'}", "len must be"),
            ("damping_time = {-1, 's'}", "damping_time must be"),
        ],
    ),
    (
        "ropes.pulley_block",
        "P",
        &[
            ("falls = 0", "falls must be"),
            ("leads = -1", "leads must be"),
            ("efficiency = 1.1", "efficiency must be"),
            ("slow = {0, 'm/s'}", "slow must be"),
        ],
    ),
    (
        "ropes.capstan",
        "S",
        &[
            ("radius = {0, 'm'}", "radius must be"),
            ("wrap = {0, 'deg'}", "wrap must be"),
            ("static_friction = 0.1", "static_friction must be"),
            ("rope_mass = {0, 'kg'}", "must be greater than 0 kg"),
        ],
    ),
    (
        "ropes.counterweight",
        "",
        &[("mass = {0, 'kg'}", "mass must be"), ("len = {0, 'm'}", "len must be")],
    ),
    (
        "guides.linear_guide",
        "C",
        &[
            ("friction = -1", "friction must be"),
            ("static_friction = 0.001", "static_friction must be"),
            ("preload = {-1, 'N'}", "preload must be"),
            ("seal = {-1, 'N'}", "seal must be"),
        ],
    ),
    (
        "guides.damped_stop",
        "C",
        &[
            ("stroke = {0, 'mm'}", "stroke must be"),
            ("damping = {-1, 'N*s^2/m^2'}", "damping must be"),
            ("return_preload = {0, 'N'}", "return_preload must be"),
            ("return_damping = {0, 'N*s/m'}", "return_damping must be"),
            ("bottom_stiffness = {0, 'N/m'}", "bottom_stiffness must be"),
        ],
    ),
    (
        "systems.press",
        "",
        &[("speed = {0, 'rpm'}", "speed must be"), ("pressing = {40, 'mm'}", "pressing must be")],
    ),
];

#[test]
fn bad_parameters_are_refused_with_a_reason() {
    for (part, nodes, cases) in CASES {
        for (value, message) in *cases {
            refuses(PACKS, &format!("mechanics.{part}({value})"), nodes, message);
        }
    }
}

#[test]
fn a_captive_spring_starts_between_its_stops() {
    let parts = "load = T.mass; spring = M.springs.preloaded_spring(x.value = {60, 'mm'});";
    let errors = fails_to_start(PACKS, &sections(parts, "load.M spring.R; spring.C *"));
    assert!(errors.contains("must start with x between"), "{errors}");
}

#[test]
fn links_must_reach_each_other_at_the_start() {
    let parts =
        "load = T.mass; link = M.linkages.toggle(height.value = {149.9, 'mm'}); end_mass = T.mass;";
    let errors =
        fails_to_start(PACKS, &sections(parts, "load.M link.K; link.P end_mass.M; link.G *"));
    assert!(errors.contains("stands across the line"), "{errors}");
    let parts = "wheel = inertia; link = M.linkages.four_bar(crank = {200, 'mm'}, angle.value = {180, 'deg'}); end_wheel = inertia;";
    let errors = fails_to_start(PACKS, &sections(parts, "wheel.I link.S; link.O end_wheel.I"));
    assert!(errors.contains("do not reach each other"), "{errors}");
}

/// A crank at its dead point has no force against a guide that holds. The smooth guide lets it start.
#[test]
fn a_crank_starts_at_its_dead_point_with_a_smooth_guide() {
    let parts = "wheel = inertia(w.value = {10, 'rad/s'}); link = M.linkages.slider_crank; load = T.mass; \
         guide = M.guides.linear_guide(model = foundation.enum.friction_model.smooth);";
    let nets = "wheel.I link.S; link.P load.M guide.R; link.G guide.C *";
    let mut bench = Bench::new(PACKS, &sections(parts, nets));
    bench.to(0.1);
    assert!(bench.value("link.angle") > 0.5, "it did not start");
    bench.audit(&[]);
}

/// Values of a few circuits, once with small and once with large tolerances.
#[test]
fn loose_tolerances_change_little() {
    let circuits = [
        (
            "drive = constant_angular_velocity(w0 = {20, 'rad/s'}); cam = M.linkages.cam; \
             tappet = T.mass(mass = {0.5, 'kg'}); spring = M.springs.coil_spring(x.value = {10, 'mm'});",
            "drive.R cam.S; drive.C *; cam.P tappet.M spring.R; cam.G spring.C *",
            "cam.x",
            1e-5,
        ),
        (
            "wheel = inertia(inertia = {0.05, 'kg*m^2'}, w.value = {10, 'rad/s'}); \
             link = M.linkages.slider_crank(angle.value = {-90, 'deg'}); \
             load = T.mass(mass = {4, 'kg'}, v.priority = priority.low); guide = M.guides.linear_guide;",
            "wheel.I link.S; link.P load.M guide.R; link.G guide.C *",
            "link.angle",
            2e-2,
        ),
        (
            "load = T.mass(mass = {20, 'kg'}, v.value = {1, 'm/s'}); stop = M.guides.damped_stop(x.value = {-100, 'mm'});",
            "load.M stop.R; stop.C *",
            "stop.x",
            1e-3,
        ),
    ];
    for (parts, nets, name, allowed) in circuits {
        let values = [1e-9, 1e-6, 1e-3].map(|rtol| {
            let settings = Settings {
                relative_tolerance: rtol,
                absolute_tolerance: rtol * 1e-3,
                ..Settings::default()
            };
            let mut bench = Bench::with(PACKS, &sections(parts, nets), settings, &[]);
            bench.to(1.0).value(name)
        });
        assert!((values[1] - values[0]).abs() <= allowed / 10.0, "{name}: {values:?}");
        assert!((values[2] - values[0]).abs() <= allowed * 3.0, "{name}: {values:?}");
    }
}
