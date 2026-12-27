//! The page with the account of energy of each part.

use gpui::{AnyElement, Context, Div, FontWeight, SharedString, div, prelude::*, px};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{ActiveTheme as _, h_flex, v_flex};

use super::{Asked, ResultsView, plot};
use crate::engine::{Account, Energy};

/// The kinds of energy in an account, with their names.
type Kind = (&'static str, fn(&Account) -> Option<f64>);

const KINDS: [Kind; 5] = [
    ("Supplied", |own| Some(own.supplied)),
    ("Stored", |own| Some(own.stored)),
    ("Lost", |own| Some(own.dissipated)),
    ("Not known", |own| Some(own.unresolved)),
    ("Heat passed on", |own| own.heat),
];

/// The kinds that have a value anywhere. The first three are always there.
fn kinds(energy: &Energy) -> Vec<Kind> {
    let is_used = |(place, own): &(usize, &Kind)| {
        *place < 3 || energy.accounts.iter().any(|all| own.1(all).is_some_and(|own| own != 0.0))
    };
    KINDS.iter().enumerate().filter(is_used).map(|(_, own)| *own).collect()
}

/// A value in joules. One that is only a rounding error beside the largest is 0.
fn joules(value: Option<f64>, largest: f64) -> String {
    match value {
        None => String::new(),
        Some(own) if own.abs() < largest * 1e-9 => "0".to_owned(),
        Some(own) => plot::number(own),
    }
}

impl ResultsView {
    pub(super) fn energy(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(energy) = &self.main().results().energy else { return div().into_any_element() };
        let theme = cx.theme();
        let (soft, line, hover) = (theme.muted_foreground, theme.border, theme.list_hover);
        let kinds = kinds(energy);
        let values = energy.accounts.iter().flat_map(|own| kinds.iter().map(|kind| kind.1(own)));
        let largest = values.flatten().fold(0.0, |most: f64, own| most.max(own.abs()));
        let cell = |text: SharedString| div().w(px(120.0)).flex_none().text_right().child(text);
        let name = |text: SharedString| div().w(px(220.0)).flex_none().truncate().child(text);
        let row = || h_flex().flex_none().px_2().h(px(24.0)).border_b_1().border_color(line);
        let head = row()
            .text_color(soft)
            .child(name("Energy in J".into()))
            .children(kinds.iter().map(|own| cell(own.0.into())));
        let last = energy.accounts.len().saturating_sub(1);
        let accounts = energy.accounts.iter().enumerate().map(|(number, own)| {
            let cells: Vec<Div> =
                kinds.iter().map(|kind| cell(joules(kind.1(own), largest).into())).collect();
            let row = row().id(number).child(name(own.name.clone().into())).children(cells);
            if number == last {
                return row.font_weight(FontWeight::SEMIBOLD);
            }
            let part = own.name.split('.').next().unwrap_or_default().to_owned();
            row.cursor_pointer().hover(|own| own.bg(hover)).on_click(cx.listener(
                move |_, _, _, cx| {
                    cx.emit(Asked::Show { place: None, file: None, part: Some(part.clone()) });
                },
            ))
        });
        let left_out = energy.left_out.iter().map(|own| format!("Left out: {own}"));
        v_flex()
            .size_full()
            .p_3()
            .text_sm()
            .overflow_y_scrollbar()
            .child(head)
            .children(accounts)
            .child(
                div()
                    .pt_2()
                    .text_xs()
                    .text_color(soft)
                    .children(left_out.map(|own| div().child(own))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_kinds_with_values_have_a_column() {
        let own = Account { name: "a".into(), stored: 2.0, ..Account::default() };
        let names = |own: &Account| {
            let energy = Energy { accounts: vec![own.clone()], left_out: Vec::new() };
            kinds(&energy).iter().map(|own| own.0).collect::<Vec<_>>()
        };
        assert_eq!(names(&own), ["Supplied", "Stored", "Lost"]);
        let own = Account { heat: Some(1.0), ..own };
        assert_eq!(names(&own), ["Supplied", "Stored", "Lost", "Heat passed on"]);
        assert_eq!([Some(1e-12), Some(0.25), None].map(|own| joules(own, 2.0)), ["0", "0.25", ""]);
    }
}
