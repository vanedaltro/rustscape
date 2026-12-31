//! Parts of the views that ask questions about a model: names that are proposed for a
//! field, menus with one choice, and what is known about names.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, IntoElement, SharedString, Window, div,
    prelude::*, px,
};
use gpui_component::button::Button;
use gpui_component::input::InputState;
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};

use crate::design::{Known, quantity};

/// The most names that are proposed at once.
const MOST: usize = 8;

/// How well a name fits to what somebody has written: the least is the best.
fn rank(name: &str, search: &str) -> Option<(bool, usize)> {
    let own = name.to_lowercase();
    let fits = search.to_lowercase().split_whitespace().all(|word| own.contains(word));
    // What is deep inside of parts comes later.
    fits.then(|| (!own.starts_with(&search.to_lowercase()), name.matches('.').count()))
}

/// The names that fit to what a field has. There are none if it has one of them.
pub fn fitting<'k>(all: impl IntoIterator<Item = &'k Known>, search: &str) -> Vec<Known> {
    fitting_of(all.into_iter().collect(), search)
}

/// One function for all kinds of lists.
fn fitting_of(all: Vec<&Known>, search: &str) -> Vec<Known> {
    if all.iter().any(|own| own.name == search) {
        return Vec::new();
    }
    let mut found: Vec<_> =
        all.into_iter().filter_map(|own| Some((rank(&own.name, search)?, own))).collect();
    found.sort_by_key(|own| own.0);
    found.into_iter().map(|own| own.1.clone()).collect()
}

/// A small text beside others.
pub fn note(text: impl Into<SharedString>, cx: &App) -> gpui::Div {
    div().text_xs().text_color(cx.theme().muted_foreground).child(text.into())
}

/// A list of names below a field, which takes the one that is chosen. `after` hears it.
pub fn offers<V: 'static>(
    all: &[Known],
    input: &Entity<InputState>,
    cx: &Context<V>,
    after: fn(&mut V, &mut Context<V>),
) -> AnyElement {
    let more = all.len().saturating_sub(MOST);
    let (hover, soft) = (cx.theme().list_hover, cx.theme().muted_foreground);
    let row = |(number, name): (usize, &Known)| {
        let (input, own) = (input.clone(), name.name.clone());
        let value = match name.value {
            Some(_) => quantity(name.value, &name.unit),
            None if name.unit == "1" => String::new(),
            None => name.unit.clone(),
        };
        h_flex()
            .id(("name", number))
            .debug_selector({
                let own = own.clone();
                move || format!("offer-{own}")
            })
            .px_2()
            .h(px(22.0))
            .gap_2()
            .cursor_pointer()
            .hover(|own| own.bg(hover))
            .child(div().flex_1().min_w_0().truncate().child(name.name.clone()))
            .child(div().flex_none().text_xs().text_color(soft).child(value))
            .on_click(cx.listener(move |view, _, window, cx| {
                input.update(cx, |field, cx| field.set_value(own.clone(), window, cx));
                after(view, cx);
            }))
    };
    let rows: Vec<_> = all.iter().take(MOST).enumerate().map(row).collect();
    let list = v_flex()
        .py_1()
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .children(rows)
        .when(more > 0, |own| {
            own.child(note(format!("And {more} more. Write a part of the name."), cx).px_2())
        });
    list.into_any_element()
}

/// A menu with one choice. `act` gets its number.
pub fn menu<V: 'static>(
    id: ElementId,
    now: impl Into<SharedString>,
    all: Vec<SharedString>,
    cx: &mut Context<V>,
    act: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static,
) -> AnyElement {
    let (view, now, act) = (cx.weak_entity(), now.into(), Rc::new(act));
    Button::new(id)
        .small()
        .label(now.clone())
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, _| {
            all.iter().enumerate().fold(menu, |menu, (number, own)| {
                let (view, act) = (view.clone(), act.clone());
                let item = PopupMenuItem::new(own.clone()).checked(*own == now);
                menu.item(item.on_click(move |_, window, cx| {
                    let _ = view.update(cx, |own, cx| act(own, number, window, cx));
                }))
            })
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::rank;

    #[test]
    fn names_that_begin_like_the_search_come_first() {
        let mut all = ["gear.motor.R", "motor.R", "R", "Roll", "gear.x"];
        all.sort_by_key(|own| rank(own, "r").unwrap_or((true, 9)));
        assert_eq!(all, ["R", "Roll", "motor.R", "gear.x", "gear.motor.R"]);
        assert_eq!((rank("gear.motor.R", "motor gear"), rank("x", "r")), (Some((true, 2)), None));
    }
}
