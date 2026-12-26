//! The page with what is wrong with the text and what the runs said.

use gpui::{AnyElement, Context, div, prelude::*, px};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{ActiveTheme as _, v_flex};

use super::{Asked, ResultsView};
use crate::engine::Message;

/// The most messages in the list. A text can have a mistake in every line.
const MOST: usize = 100;

/// The part of the diagram that a message is about. Messages about files of the
/// library name it in the words for a place, as in "`load` requires", and those
/// about faults in the name of the place.
pub fn part_of<'p>(message: &Message, parts: &'p [String]) -> Option<&'p String> {
    let places = message.places.iter().flat_map(|own| [&own.text, &own.file]);
    let words = places.chain([&message.text]).chain(&message.help);
    // Every second piece between the marks is a name.
    let mut names = words.flat_map(|own| own.split('`').skip(1).step_by(2));
    names.find_map(|name| {
        let first = name.split(['.', '(', ' ']).next()?;
        parts.iter().find(|own| *own == first)
    })
}

impl ResultsView {
    pub(super) fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let messages = self.messages.iter().take(MOST).enumerate().map(|(number, own)| {
            let ink = if own.is_error() { theme.danger } else { theme.ring };
            let place = own.range().map(|own| own.start);
            let file = own.elsewhere.clone();
            // The place in the text says it better, if there is one.
            let is_part = place.is_none() && file.is_none();
            let part = part_of(own, &self.parts).filter(|_| is_part).cloned();
            let title = own.title();
            // A place inside of the library helps nobody who has a part of it.
            let title = match (&part, own.places.first()) {
                (Some(part), _) => format!("{title} at {part}"),
                (None, Some(place)) => format!("{title} in {}, line {}", place.file, place.line),
                (None, None) => title.to_owned(),
            };
            let title = if own.faulty { format!("{title}, with the faults") } else { title };
            let leads = place.is_some() || file.is_some() || part.is_some();
            v_flex()
                .id(number)
                .px_3()
                .py_1()
                .border_l_2()
                .border_color(ink)
                .child(div().text_color(ink).child(title))
                .child(own.text.clone())
                .children(
                    own.help.clone().map(|own| div().text_color(theme.muted_foreground).child(own)),
                )
                .children(part.clone().map(|own| {
                    let text = format!("Show {own} in the diagram and in the text");
                    div().text_xs().text_color(theme.link).child(text)
                }))
                .when(leads, |own| {
                    own.cursor_pointer().hover(|own| own.bg(theme.list_hover)).on_click(
                        cx.listener(move |_, _, _, cx| {
                            let (file, part) = (file.clone(), part.clone());
                            cx.emit(Asked::Show { place, file, part });
                        }),
                    )
                })
        });
        let nothing = self.messages.is_empty();
        let more = self.messages.len().saturating_sub(MOST);
        v_flex()
            .size_full()
            .p_3()
            .gap(px(8.0))
            .text_sm()
            .overflow_y_scrollbar()
            .children(messages)
            .when(more > 0, |own| own.child(format!("There are {more} more messages.")))
            .when(nothing, |own| {
                own.child(div().text_color(theme.muted_foreground).child("There are no messages."))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Place;

    #[test]
    fn messages_name_the_part_that_they_are_about() {
        let parts = ["load".to_owned(), "unit".to_owned()];
        let place = |file: &str, text: &str| Place {
            file: file.to_owned(),
            line: 1,
            column: 1,
            text: text.to_owned(),
        };
        let found = |places: Vec<Place>, text: &str| {
            let message = Message { places, text: text.to_owned(), ..Message::default() };
            part_of(&message, &parts).cloned()
        };
        let library = place("foundation/a.scape", "`unit.pump.B` requires `load.x`");
        assert_eq!(found(vec![library], "too hot").as_deref(), Some("unit"));
        let fault = place("fault `load.open`", "this fault is active since 1 s");
        assert_eq!(found(vec![fault], "too hot").as_deref(), Some("load"));
        assert_eq!(found(Vec::new(), "`other.x` is not `load`").as_deref(), Some("load"));
        assert_eq!(found(Vec::new(), "load is not a name here"), None);
    }
}
