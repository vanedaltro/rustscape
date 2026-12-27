//! The list of variables that somebody can choose curves from.

use std::rc::Rc;

use gpui::{Context, div, prelude::*, px, uniform_list};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::Input;
use gpui_component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};

use super::chart::unit;
use super::curves::written;
use super::{Asked, ResultsView};
use crate::runner::Which;

/// A variable in the list.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Listed {
    pub name: String,
    /// The last value with its unit, of the run with faults if there is one.
    last: String,
    /// Whether its values are here or can still be asked for.
    offered: bool,
}

/// Whether a variable belongs to a part, or to a port such as `motor.p`.
fn belongs(variable: &str, to: &str) -> bool {
    variable.strip_prefix(to).is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '(']))
}

/// Whether a name has all the words that somebody searches for.
fn is_found(name: &str, search: &str) -> bool {
    let name = name.to_lowercase();
    search.to_lowercase().split_whitespace().all(|own| name.contains(own))
}

impl ResultsView {
    /// Adds a curve or takes it away.
    pub fn show(&mut self, name: &str, wanted: bool, cx: &mut Context<Self>) {
        self.shown.retain(|own| own != name);
        if wanted {
            self.shown.push(name.to_owned());
            for (which, own) in self.runs() {
                if let Some(number) = own.number(name)
                    && own.values(number).is_none()
                {
                    cx.emit(Asked::Column(which, number));
                }
            }
        }
        cx.notify();
    }

    /// Whether the list has only what belongs to the selection.
    fn is_narrow(&self) -> bool {
        !self.all && !self.about.is_empty()
    }

    /// The variables of all runs that fit to the selection and the search.
    pub(super) fn listed(&self, search: &str) -> Vec<Listed> {
        let mut all: Vec<Listed> = Vec::new();
        for (which, kept) in self.runs() {
            for (place, own) in kept.columns().iter().enumerate() {
                let here = !self.is_narrow() || self.about.iter().any(|to| belongs(&own.name, to));
                if !here || !is_found(&own.name, search) {
                    continue;
                }
                let new = Listed {
                    name: own.name.clone(),
                    // While a run goes on, only the values of curves come.
                    last: if own.last.is_none() && kept.is_live() {
                        unit(&own.unit).to_owned()
                    } else {
                        written(own.last, &own.unit)
                    },
                    offered: kept.offers(place + 1),
                };
                // The two runs nearly always have the same ones in the same order.
                let known = (which == Which::Faulty)
                    .then(|| {
                        let near = all.get(place).filter(|own| own.name == new.name).map(|_| place);
                        near.or_else(|| all.iter().position(|own| own.name == new.name))
                    })
                    .flatten();
                match known {
                    Some(known) => {
                        let offered = all[known].offered && new.offered;
                        all[known] = Listed { offered, ..new };
                    }
                    None => all.push(new),
                }
            }
        }
        all
    }

    pub(super) fn variables(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let search = self.search.read(cx).value();
        let columns = Rc::new(self.listed(search.trim()));
        let few = columns.iter().any(|own| !own.offered);
        let nothing = columns.is_empty();
        let shown = self.shown.clone();
        let theme = cx.theme();
        let (soft, line) = (theme.muted_foreground, theme.border);
        let list = uniform_list("variables", columns.len(), {
            let columns = columns.clone();
            move |range, _, _| {
                let row = |number: usize| {
                    let own = &columns[number];
                    let (view, name) = (view.clone(), own.name.clone());
                    h_flex()
                        .w_full()
                        .px_3()
                        .h(px(26.0))
                        .gap_2()
                        .justify_between()
                        .child(
                            Checkbox::new(number)
                                .small()
                                .label(own.name.clone())
                                .checked(shown.contains(&own.name))
                                .disabled(!own.offered)
                                .on_click(move |wanted, _, cx| {
                                    let _ = view.update(cx, |own, cx| own.show(&name, *wanted, cx));
                                }),
                        )
                        .child(div().flex_none().text_xs().text_color(soft).child(own.last.clone()))
                };
                range.map(row).collect()
            }
        });
        let note = |text: String| div().px_3().py_1().text_xs().text_color(soft).child(text);
        let about = match &self.about[..] {
            [one] => format!("Variables of {one}"),
            all => format!("Variables of {}", all.join(" and ")),
        };
        v_flex()
            .w(px(270.0))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(line)
            .text_sm()
            .child(div().flex_none().p_1().child(Input::new(&self.search).small().cleanable(true)))
            .when(self.is_narrow(), |own| {
                own.child(
                    h_flex()
                        .flex_none()
                        .px_3()
                        .gap_2()
                        .justify_between()
                        .child(div().min_w_0().truncate().text_xs().child(about))
                        .child(Button::new("all").ghost().xsmall().label("Show all").on_click(
                            cx.listener(|own, _, _, cx| {
                                own.all = true;
                                cx.notify();
                            }),
                        )),
                )
            })
            .when(few, |own| {
                let text = "These are from an earlier run. Run the model to see other curves.";
                own.child(note(text.to_owned()))
            })
            .when(nothing, |own| {
                let text = "There are no such variables in the results.";
                own.child(note(text.to_owned()))
            })
            .child(list.flex_1().min_h_0())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_belong_to_parts_and_ports() {
        for (name, to, expected) in [
            ("coil.i", "coil", true),
            ("coil.p.v", "coil.p", true),
            ("speed", "speed", true),
            ("h(2)", "h", true),
            ("coil_2.i", "coil", false),
            ("a.coil.i", "coil", false),
        ] {
            assert_eq!(belongs(name, to), expected, "{name} of {to}");
        }
    }

    #[test]
    fn a_search_has_words_in_any_order() {
        assert!(is_found("bridge.leg_1.Heat", "heat leg_1") && is_found("x", ""));
        assert!(!is_found("bridge.leg_1.heat", "leg_2"));
    }
}
