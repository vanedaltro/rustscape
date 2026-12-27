//! Fonts and colours. They are those of the pages of the project.

use std::borrow::Cow;
use std::rc::Rc;

use gpui::{App, Hsla};
use gpui_component::{ActiveTheme as _, Theme, ThemeSet};

/// The font of names, buttons and drawings.
pub const FONT: &str = "Archivo";

/// Loads the fonts and both themes. A page has no fonts of its own to offer,
/// so the program brings them.
pub fn prepare(cx: &mut App) {
    let fonts = vec![
        Cow::Borrowed(&include_bytes!("../assets/fonts/Archivo-Regular.ttf")[..]),
        Cow::Borrowed(&include_bytes!("../assets/fonts/Archivo-SemiBold.ttf")[..]),
        Cow::Borrowed(&include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf")[..]),
    ];
    if let Err(problem) = cx.text_system().add_fonts(fonts) {
        eprintln!("the fonts could not be loaded: {problem}");
    }
    match serde_json::from_str::<ThemeSet>(include_str!("../assets/theme.json")) {
        Ok(set) => {
            for theme in set.themes {
                Theme::global_mut(cx).apply_config(&Rc::new(theme));
            }
        }
        Err(problem) => eprintln!("the colours could not be loaded: {problem}"),
    }
}

/// The colour of a curve, by its number.
pub fn series(number: usize, cx: &App) -> Hsla {
    let theme = cx.theme();
    [theme.chart_1, theme.chart_2, theme.chart_3, theme.chart_4, theme.chart_5][number % 5]
}

/// The domains with a colour of their own, by the last part of their names, with
/// their colours on a light ground and on a dark one. These are all domains of the
/// library and the packages. Nobody can keep so many colours apart without help,
/// so the diagram also shows their names, and those that meet in
/// one model differ the most.
const DOMAINS: [(&str, u32, u32); 13] = [
    ("electrical", 0x2f_55cc, 0x8f_a9ff),
    ("rotational", 0xb4_551b, 0xf0_9a5f),
    ("thermal", 0xa3_306b, 0xf0_8cbf),
    ("translational", 0x0a_7a5c, 0x4f_c9a3),
    ("magnetic", 0x7a_2424, 0xe8_8a8a),
    ("gas", 0x7a_5c00, 0xd6_b84a),
    ("isothermal_liquid", 0x1b_7f93, 0x5f_c6da),
    ("mechanism", 0xa0_2bc0, 0xe2_7df8),
    ("thermal_liquid", 0xd4_2a2a, 0xff_6a55),
    ("two_phase_fluid", 0x4d_7a12, 0xa6_d860),
    ("moist_air", 0x1f_7ec2, 0x6f_cfff),
    ("three_phase", 0x6b_4fb3, 0xb9_a2f5),
    ("two_axis", 0x5d_4037, 0xc4_a08a),
];
/// The colours of all others.
const OTHERS: [(u32, u32); 3] =
    [(0x2f_3b45, 0xe0_e4e8), (0x00_5a4a, 0x8c_f0d8), (0x8a_7a00, 0xf2_ec8c)];

/// The colour of a wire, by the full name of its domain. Signals have none.
pub fn domain(name: Option<&str>, cx: &App) -> Hsla {
    let theme = cx.theme();
    let Some(name) = name else { return theme.muted_foreground };
    let (light, dark) = colours(name);
    gpui::rgb(if theme.is_dark() { dark } else { light }).into()
}

/// The colours of a domain on both grounds. The same name always has the same ones.
fn colours(name: &str) -> (u32, u32) {
    let own = name.rsplit('.').next().unwrap_or(name);
    let known = DOMAINS.iter().find(|other| other.0 == own);
    let sum = || own.bytes().fold(0, |sum, byte| (sum * 31 + usize::from(byte)) % 65_521);
    known.map_or_else(|| OTHERS[sum() % OTHERS.len()], |own| (own.1, own.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_domains_look_the_same() {
        assert_eq!(colours("foundation.electrical.electrical"), (0x2f_55cc, 0x8f_a9ff));
        assert_eq!(colours("somebody.elses"), colours("elses"));
        let far = |one: u32, two: u32| {
            let part = |own: u32, by: u32| f64::from(own >> by & 0xff);
            let by = |at: u32| part(one, at) - part(two, at);
            by(0).hypot(by(8)).hypot(by(16))
        };
        for (number, one) in DOMAINS.iter().enumerate() {
            for two in &DOMAINS[..number] {
                let least = far(one.1, two.1).min(far(one.2, two.2));
                assert!(least > 38.0, "{} and {}: {least}", one.0, two.0);
            }
        }
    }

    /// The domains that the library and the packages define.
    #[test]
    fn every_known_domain_has_a_colour_of_its_own() {
        fn look(place: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(place).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    look(&path, found);
                } else if path.extension().is_some_and(|own| own == "scape") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let names = text.lines().filter_map(|own| own.strip_prefix("domain "));
                    found.extend(names.map(|own| own.trim().to_owned()));
                }
            }
        }
        let mut found = Vec::new();
        look("../crates/rustscape-lang/library/foundation".as_ref(), &mut found);
        look("../packs".as_ref(), &mut found);
        assert!(found.len() > 8, "{found:?}");
        for own in found {
            assert!(DOMAINS.iter().any(|other| other.0 == own), "{own}");
        }
    }

    #[test]
    fn both_themes_can_be_read() {
        let set: ThemeSet = serde_json::from_str(include_str!("../assets/theme.json")).unwrap();
        let dark: Vec<bool> = set.themes.iter().map(|own| own.mode.is_dark()).collect();
        assert_eq!(dark, [false, true]);
    }
}
