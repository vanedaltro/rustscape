//! How a run is done: its end, tolerances, method and steps.
//!
//! They belong to the window and not to the text. A field that is empty means
//! what the command line does without the option.

use gpui::{App, Context, Entity, Render, Subscription, Window, div, prelude::*, px};
use gpui_component::button::Button;
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex};

use crate::engine::{Model, Plan};
use crate::results::number;
use crate::work::Settings as Given;

/// The methods, by their names on the command line and in words.
const METHODS: [(&str, &str); 7] = [
    ("bdf", "BDF, order 1 to 5"),
    ("bdf4", "BDF, order 1 to 4"),
    ("bdf3", "BDF, order 1 to 3"),
    ("bdf2", "BDF, order 1 and 2"),
    ("bdf1", "BDF, order 1"),
    ("trapezoidal", "Trapezoidal rule"),
    ("backward-euler", "Backward Euler"),
];

/// The offered paces: seconds of the model in one of the clock.
const PACES: [f64; 11] = [1e-3, 0.01, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 100.0, 1e3];

/// The settings with their fields.
pub struct Settings {
    stop: Entity<InputState>,
    rtol: Entity<InputState>,
    atol: Entity<InputState>,
    max_step: Entity<InputState>,
    fixed_step: Entity<InputState>,
    interval: Entity<InputState>,
    /// The number of the method in the list.
    method: usize,
    energy: bool,
    /// Seconds of the model in a second of the clock, if the run waits for it.
    pace: Option<f64>,
    _heard: Vec<Subscription>,
}

/// Reads a tolerance. An empty field has none.
fn tolerance(text: &str, name: &str) -> Result<Option<f64>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    let value = text.parse::<f64>().ok().filter(|own| *own > 0.0 && own.is_finite());
    value.map(Some).ok_or_else(|| format!("The {name} must be a number such as 1e-6"))
}

impl Settings {
    /// Settings with this end, and otherwise as on the command line.
    pub fn new(stop: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut field =
            |hint: &'static str| cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let (rtol, atol) = (field("1e-6"), field("1e-9"));
        let (max_step, fixed_step) = (field("1/50 of the end"), field("chosen by error"));
        let interval = field("each step");
        let stop = cx.new(|cx| InputState::new(window, cx).default_value(stop.to_owned()));
        let all = [&stop, &rtol, &atol, &max_step, &fixed_step, &interval];
        let heard = all.map(|own| cx.observe(own, |_, _, cx| cx.notify())).into();
        Self {
            stop,
            rtol,
            atol,
            max_step,
            fixed_step,
            interval,
            method: 0,
            energy: true,
            pace: None,
            _heard: heard,
        }
    }

    /// The field for the end of the run.
    pub fn stop(&self) -> &Entity<InputState> {
        &self.stop
    }

    /// How a model is run, or what is wrong with the settings.
    pub fn plan(&self, model: Model, cx: &App) -> Result<Plan, String> {
        let read = |own: &Entity<InputState>| own.read(cx).value().trim().to_owned();
        let time = |own| Some(read(own)).filter(|own| !own.is_empty());
        Ok(Plan {
            model,
            stop: read(&self.stop),
            rtol: tolerance(&read(&self.rtol), "relative tolerance")?,
            atol: tolerance(&read(&self.atol), "absolute tolerance")?,
            method: (self.method > 0).then(|| METHODS[self.method].0.to_owned()),
            max_step: time(&self.max_step),
            fixed_step: time(&self.fixed_step),
            interval: time(&self.interval),
            energy: self.energy,
            faults: Vec::new(),
            parameters: Vec::new(),
            inputs: Vec::new(),
            watch: true,
            pace: self.pace,
        })
    }

    /// Whether a run would differ from that of the command line.
    pub fn is_usual(&self, cx: &App) -> bool {
        let fields = [&self.rtol, &self.atol, &self.max_step, &self.fixed_step, &self.interval];
        self.method == 0 && fields.iter().all(|own| own.read(cx).value().trim().is_empty())
    }

    /// The pace of runs, also of one that goes on.
    pub fn pace(&self) -> Option<f64> {
        self.pace
    }

    /// The choice of a pace. It has no influence on the results, so it is beside
    /// the end of the run and not among the other settings.
    pub fn paces(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (view, now) = (cx.weak_entity(), self.pace);
        let title =
            |own: Option<f64>| own.map_or("full".to_owned(), |own| format!("{} x", number(own)));
        Button::new("pace")
            .small()
            .label(format!("Speed: {}", title(now)))
            .dropdown_caret(true)
            .tooltip("How fast a run goes beside the clock. The results stay the same.")
            .dropdown_menu(move |menu, _, _| {
                let all = std::iter::once(None).chain(PACES.map(Some));
                all.fold(menu, |menu, pace| {
                    let view = view.clone();
                    let name = match pace {
                        None => "As fast as possible".to_owned(),
                        own => title(own),
                    };
                    menu.item(PopupMenuItem::new(name).checked(pace == now).on_click(
                        move |_, _, cx| {
                            let _ = view.update(cx, |own, cx| {
                                own.pace = pace;
                                cx.notify();
                            });
                        },
                    ))
                })
            })
    }

    /// The fields by their names on the command line.
    fn fields(&self) -> [(&'static str, &Entity<InputState>); 6] {
        [
            ("stop", &self.stop),
            ("rtol", &self.rtol),
            ("atol", &self.atol),
            ("max-step", &self.max_step),
            ("fixed-step", &self.fixed_step),
            ("interval", &self.interval),
        ]
    }

    /// Everything that is not as usual, by its name on the command line.
    pub fn given(&self, cx: &App) -> Given {
        let read = |own: &Entity<InputState>| own.read(cx).value().trim().to_owned();
        let fields = self.fields().map(|(name, own)| (name, read(own)));
        let method = if self.method > 0 { METHODS[self.method].0 } else { "" };
        let energy = if self.energy { "" } else { "no" };
        let pace = self.pace.map_or_default(|own| own.to_string());
        let others = [("method", method.to_owned()), ("energy", energy.to_owned()), ("pace", pace)];
        let all = fields.into_iter().chain(others).filter(|own| !own.1.is_empty());
        all.map(|(name, own)| (name.to_owned(), own)).collect()
    }

    /// Takes such settings. What is not among them is as usual.
    pub fn take(&mut self, all: &Given, window: &mut Window, cx: &mut Context<Self>) {
        let value = |name: &str| all.get(name).cloned().unwrap_or_default();
        for (name, field) in self.fields() {
            field.update(cx, |own, cx| own.set_value(value(name), window, cx));
        }
        let method = value("method");
        self.method = METHODS.iter().position(|own| own.0 == method).unwrap_or(0);
        self.energy = value("energy") != "no";
        self.pace = value("pace").parse().ok().filter(|own| PACES.contains(own));
        cx.notify();
    }

    /// Changes some of them.
    #[cfg(test)]
    pub fn write(&mut self, some: &[(&str, &str)], window: &mut Window, cx: &mut Context<Self>) {
        let mut all = self.given(cx);
        all.extend(some.iter().map(|(name, own)| ((*name).to_owned(), (*own).to_owned())));
        self.take(&all, window, cx);
    }

    fn methods(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (view, now) = (cx.weak_entity(), self.method);
        Button::new("method").small().label(METHODS[now].1).dropdown_caret(true).dropdown_menu(
            move |menu, _, _| {
                METHODS.iter().enumerate().fold(menu, |menu, (number, own)| {
                    let view = view.clone();
                    let item = PopupMenuItem::new(own.1).checked(number == now);
                    menu.item(item.on_click(move |_, _, cx| {
                        let _ = view.update(cx, |own, cx| {
                            own.method = number;
                            cx.notify();
                        });
                    }))
                })
            },
        )
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let methods = self.methods(cx);
        let theme = cx.theme();
        let soft = theme.muted_foreground;
        let field = |name: &'static str, own: &Entity<InputState>, wide: f32| {
            h_flex()
                .gap_2()
                .child(div().text_color(soft).child(name))
                .child(div().w(px(wide)).child(Input::new(own).small().aria_label(name)))
        };
        h_flex()
            .flex_none()
            .w_full()
            .flex_wrap()
            .px_3()
            .py_1()
            .gap_x_4()
            .gap_y_1()
            .text_sm()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(field("Relative tolerance", &self.rtol, 72.0))
            .child(field("Absolute", &self.atol, 72.0))
            .child(h_flex().gap_2().child(div().text_color(soft).child("Method")).child(methods))
            .child(field("Longest step", &self.max_step, 116.0))
            .child(field("Fixed step", &self.fixed_step, 116.0))
            .child(field("Record every", &self.interval, 84.0))
            .child(
                Checkbox::new("energy")
                    .small()
                    .label("Accounts of energy")
                    .checked(self.energy)
                    .on_click(cx.listener(|own, wanted, _, cx| {
                        own.energy = *wanted;
                        cx.notify();
                    })),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerances_are_numbers_above_zero() {
        assert_eq!(tolerance("", "x"), Ok(None));
        assert_eq!(tolerance("1e-8", "x"), Ok(Some(1e-8)));
        for own in ["0", "-1", "1 V", "inf", "NaN"] {
            assert!(tolerance(own, "x").unwrap_err().contains("The x"), "{own}");
        }
    }
}
