//! The panel with the parts of the library.

use gpui::{Context, Entity, Render, Subscription, Window, div, prelude::*};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;

/// A group of parts, each with its name and what it is.
type Group = (&'static str, &'static [(&'static str, &'static str)]);

/// Some parts of the library. The change `add-model-editor` will take all of
/// them from the engine.
const GROUPS: &[Group] = &[
    (
        "Electrical",
        &[
            ("resistor", "Resistor"),
            ("capacitor", "Capacitor"),
            ("inductor", "Inductor"),
            ("diode", "Diode, piecewise linear"),
            ("controlled_switch", "Switch controlled by a signal"),
            ("dc_voltage", "Constant voltage source"),
            ("ac_voltage", "Sinusoidal voltage source"),
            ("rotational_converter", "Rotational electromechanical converter"),
            ("reference", "Electrical reference"),
        ],
    ),
    (
        "Rotation",
        &[
            ("inertia", "Inertia"),
            ("damper", "Rotational damper"),
            ("spring", "Rotational spring"),
            ("friction", "Rotational friction"),
            ("hard_stop", "Rotational hard stop"),
            ("reference", "Rotational reference"),
        ],
    ),
    (
        "Translation",
        &[
            ("mass", "Mass"),
            ("damper", "Translational damper"),
            ("spring", "Translational spring"),
            ("hard_stop", "Translational hard stop"),
        ],
    ),
    (
        "Heat",
        &[
            ("mass", "Thermal mass"),
            ("conduction", "Conduction"),
            ("convection", "Convection"),
            ("radiation", "Radiation"),
        ],
    ),
    (
        "Signals",
        &[
            ("integrator", "Integrator"),
            ("pid_controller", "PID controller"),
            ("transfer_function", "Transfer function"),
            ("saturation", "Saturation"),
        ],
    ),
];

/// Whether a part belongs to a search. Each word has to be in the group, the
/// name or the description.
fn fits(search: &str, group: &str, (name, about): (&str, &str)) -> bool {
    let all = format!("{group} {name} {about}").to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| all.contains(word))
}

/// A list of parts with a field to search in it.
pub struct Palette {
    search: Entity<InputState>,
    _changed: Subscription,
}

impl Palette {
    /// The palette with all parts.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find a part"));
        let changed = cx.subscribe(&search, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self { search, _changed: changed }
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let search = self.search.read(cx).value();
        let groups: Vec<_> = GROUPS
            .iter()
            .filter_map(|(group, parts)| {
                let parts: Vec<_> =
                    parts.iter().copied().filter(|own| fits(&search, group, *own)).collect();
                (!parts.is_empty()).then_some((*group, parts))
            })
            .collect();
        let nothing = groups.is_empty();
        let list = groups.into_iter().map(|(group, parts)| {
            let parts = parts.into_iter().map(|(name, about)| {
                v_flex().px_3().py_1().hover(|own| own.bg(theme.list_hover)).child(about).child(
                    div()
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(name),
                )
            });
            v_flex()
                .pb_2()
                .child(div().px_3().py_1().font_weight(gpui::FontWeight::SEMIBOLD).child(group))
                .children(parts)
        });
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .child(
                h_flex().p_2().child(Input::new(&self.search).small().cleanable(true).prefix(
                    Icon::new(IconName::Search).small().text_color(theme.muted_foreground),
                )),
            )
            .child(
                div()
                    .px_3()
                    .pb_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("Some parts of the library, to look at. They cannot be placed yet."),
            )
            .child(div().flex_1().min_h_0().child(
                v_flex().size_full().text_sm().overflow_y_scrollbar().children(list).when(
                    nothing,
                    |own| {
                        own.child(
                            div()
                                .px_3()
                                .text_color(theme.muted_foreground)
                                .child("None of these parts has this name or description."),
                        )
                    },
                ),
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_found_by_name_group_and_description() {
        let part = ("dc_voltage", "Constant voltage source");
        for search in ["", "volt", "SOURCE electrical", "dc_"] {
            assert!(fits(search, "Electrical", part), "{search}");
        }
        assert!(!fits("electrical spring", "Electrical", part));
    }
}
