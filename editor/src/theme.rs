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

/// The domains with a colour of their own, by the last part of their names.
const DOMAINS: [&str; 8] = [
    "electrical",
    "rotational",
    "thermal",
    "translational",
    "magnetic",
    "gas",
    "hydraulic",
    "mechanism",
];
/// Their colours on a light ground and on a dark one. All can be told apart by
/// people with colour blindness, together with the name that the diagram shows.
const LINES: [(u32, u32); 8] = [
    (0x2f_55cc, 0x8f_a9ff),
    (0xb4_551b, 0xf0_9a5f),
    (0xa3_306b, 0xf0_8cbf),
    (0x0a_7a5c, 0x4f_c9a3),
    (0x6b_4fb3, 0xb9_a2f5),
    (0x7a_5c00, 0xd6_b84a),
    (0x1b_7f93, 0x5f_c6da),
    (0x8c_2f2f, 0xe8_8a8a),
];

/// The colour of a wire, by the full name of its domain. Signals have none.
pub fn domain(name: Option<&str>, cx: &App) -> Hsla {
    let theme = cx.theme();
    let Some(name) = name else { return theme.muted_foreground };
    let (light, dark) = LINES[place(name)];
    gpui::rgb(if theme.is_dark() { dark } else { light }).into()
}

/// The number of the colour. The same name always has the same one.
fn place(name: &str) -> usize {
    let own = name.rsplit('.').next().unwrap_or(name);
    let known = DOMAINS.iter().position(|other| *other == own);
    let sum = || own.bytes().fold(0, |sum, byte| (sum * 31 + usize::from(byte)) % 65_521);
    known.unwrap_or_else(|| sum() % LINES.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_domain_has_a_colour() {
        assert_eq!(place("foundation.electrical.electrical"), 0);
        assert_eq!(place("foundation.mechanical.rotational.rotational"), 1);
        assert_eq!(place("somebody.elses"), place("elses"));
    }

    #[test]
    fn both_themes_can_be_read() {
        let set: ThemeSet = serde_json::from_str(include_str!("../assets/theme.json")).unwrap();
        let dark: Vec<bool> = set.themes.iter().map(|own| own.mode.is_dark()).collect();
        assert_eq!(dark, [false, true]);
    }
}
