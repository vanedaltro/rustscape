//! Parameters that make no sense are refused with their names.

use crate::PACKS;
use crate::bench::refuses;

/// A part, its nodes, and parameters with what the message says about them.
type Refused = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const PARTS: &[Refused] = &[
    (
        "bodies.round_float",
        "R",
        &[
            ("mass = {0, 'kg'}", "mass must be"),
            ("added = {-1, 'kg'}", "added not less"),
            ("stiffness = {0, 'N/m'}", "stiffness must be"),
            ("size = {0, 'm'}", "size must be"),
            ("width = {0, '1/s'}", "width must be"),
            ("heights = {[1, 1], 'm'}", "the same number of values"),
            ("frequencies = {-1, 'rad/s'}", "frequencies must be"),
            ("soft_start = {-1, 's'}", "soft_start must be"),
            ("rho = {0, 'kg/m^3'}", "rho and gravity must be"),
        ],
    ),
    (
        "brakes.latch",
        "R C",
        &[
            ("hold_time = {0, 's'}", "hold_time must be"),
            ("release_force = {0, 'N'}", "release_force must be"),
            ("v_least = {0, 'm/s'}", "v_least must be"),
            ("F_max = {0, 'N'}", "F_max must be"),
        ],
    ),
    (
        "control.damping_and_stiffness",
        "",
        &[("F_max = {0, 'N'}", "F_max must be"), ("damping = {-1, 'N*s/m'}", "damping must be")],
    ),
    (
        "converters.force_converter",
        "p n N",
        &[
            ("K = {0, 'N/A'}", "K and L must be"),
            ("i_max = {0, 'A'}", "i_max must be"),
            ("bandwidth = {0, '1/s'}", "bandwidth must be"),
            ("V_drop = {-1, 'V'}", "V_drop and R_on must be"),
        ],
    ),
    (
        "generators.linear_generator",
        "R C p n",
        &[
            ("K = {0, 'V*s/m'}", "K must be"),
            ("L = {0, 'H'}", "l must be"),
            ("travel = {0, 'm'}", "travel must be"),
            ("x_start = {3, 'm'}", "x_start must lie"),
        ],
    ),
    (
        "generators.rotary_generator",
        "R C p n",
        &[("travel = {0, 'rad'}", "travel must be"), ("x_start = {80, 'deg'}", "x_start must lie")],
    ),
    (
        "hydraulics.take_off",
        "R C p n",
        &[
            ("p_high_start = {40, 'bar'}", "p_high_start must be"),
            ("p_low_start = {4, 'bar'}", "p_low_start must be"),
            ("p_low_start = {90, 'bar'}", "p_high_start must not be"),
            ("friction = {-1, 'N'}", "F_sliding must be"),
            ("x_start = {2.5, 'm'}", "x_start must be"),
            ("rod = {300, 'mm'}", "rod must be"),
        ],
    ),
    ("sensors.power_meter", "p n M", &[("window = {0, 's'}", "window must be")]),
];

#[test]
fn parts_refuse_impossible_parameters() {
    for (part, nodes, pairs) in PARTS {
        for (parameter, message) in *pairs {
            refuses(PACKS, &format!("marine.{part}({parameter})"), nodes, message);
        }
    }
}

/// Numbers for which no answer exists.
#[test]
fn functions_refuse_what_has_no_answer() {
    for (call, message) in [
        (
            "load_resistance({10, 'N*s/m'}, {1000, 'V*s/m'}, {1, 'Ohm'}, {50, 'Ohm'})/{1, 'Ohm'}",
            "iron alone",
        ),
        (
            "load_resistance({2e6, 'N*s/m'}, {1000, 'V*s/m'}, {1, 'Ohm'}, {50, 'Ohm'})/{1, 'Ohm'}",
            "winding alone",
        ),
        ("hold_time({2, 'rad/s'}, {1, 'kg'}, {1, 'N/m'})/{1, 's'}", "longer period"),
        ("most_power({1, 'N'}, {0, 'N*s/m'})/{1, 'W'}", "radiated must be"),
        (
            "passive_damping({0, 'rad/s'}, {1, 'kg'}, {1, 'N/m'}, {1, 'N*s/m'})/{1, 'N*s/m'}",
            "w must be",
        ),
    ] {
        let text = format!(
            "parameters\n a = marine.tuning.{call};\nend\nvariables\n x = 0;\nend\nequations\n x == a;\nend"
        );
        let error = crate::bench::try_compile(PACKS, &text).expect_err(call);
        assert!(error.contains(message), "{call}: {error}");
    }
}

/// Every public part appears in the table above or is a system of others.
#[test]
fn no_part_is_forgotten() {
    let models = crate::root().join("packs/marine/models/marine");
    let mut found = 0;
    for folder in std::fs::read_dir(&models).unwrap().map(Result::unwrap) {
        for file in std::fs::read_dir(folder.path()).unwrap().map(Result::unwrap) {
            let text = std::fs::read_to_string(file.path()).unwrap();
            if !text.starts_with("component ") {
                continue;
            }
            let group = folder.file_name().into_string().unwrap();
            let stem = file.path().file_stem().unwrap().to_str().unwrap().to_owned();
            let name = format!("{group}.{stem}");
            let known = PARTS.iter().any(|(part, ..)| *part == name);
            assert!(known || name == "systems.driven_generator", "{name}");
            found += 1;
        }
    }
    assert_eq!(found, PARTS.len() + 1);
}
