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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_themes_can_be_read() {
        let set: ThemeSet = serde_json::from_str(include_str!("../assets/theme.json")).unwrap();
        let dark: Vec<bool> = set.themes.iter().map(|own| own.mode.is_dark()).collect();
        assert_eq!(dark, [false, true]);
    }
}
