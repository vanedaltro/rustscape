//! The view of radio circuits as elements: the question, the pictures and the marker.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, FontWeight, Hsla, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, Render, SharedString, Window, canvas, div, prelude::*, px,
    uniform_list,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::Input;
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit_assets::IconName;

use super::chart::{self, Axis, Chart, Curve, Lines};
use super::question::{Element, MOST_WAVES, Network, Page, decibels, hertz};
use super::{Cells, Field, RadioView, Wish, smith};
use crate::results::number;
use crate::theme::series;

/// The side of the Smith chart, and the least width of what is beside it.
const SIDE: f32 = 310.0;
/// The heights of a chart and of a spectrum.
const CHART: f32 = 150.0;
const SPECTRUM: f32 = 240.0;
/// How far from a curve on the Smith chart a press still means it.
const REACH: f32 = 24.0;
/// The most inputs in a menu.
const MOST_INPUTS: usize = 24;

/// What a press in a picture moves the marker to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Picture {
    Chart(usize),
    Smith,
    Lines,
}

/// An angle with two digits after the point.
fn degrees(angle: f64) -> String {
    let text = format!("{angle:.2}");
    if text == "-0.00" { "0.00".to_owned() } else { text }
}

/// A number with three digits after the point, if there is one.
fn three(value: f64) -> String {
    if value.is_nan() {
        return "none".to_owned();
    }
    let text = format!("{value:.3}");
    if text == "-0.000" { "0.000".to_owned() } else { text }
}

/// An impedance in ohms.
pub(super) fn ohms((r, x): (f64, f64)) -> String {
    // Of the four digits, what is so much smaller than the rest changes none.
    let small = 1e-6 * r.hypot(x);
    let (r, x) = (if r.abs() < small { 0.0 } else { r }, if x.abs() < small { 0.0 } else { x });
    if x == 0.0 {
        return format!("{} Ohm", number(r));
    }
    let sign = if x < 0.0 { "-" } else { "+" };
    format!("{} {sign} {}j Ohm", number(r), number(x.abs()))
}

/// What the marker says about an element: its size and phase, and for a reflection
/// the impedance and the standing wave.
pub(super) fn said(own: &Element, network: &Network, row: usize) -> Vec<String> {
    let at = own.at(row);
    let size = decibels(at.0.hypot(at.1));
    let mut all =
        vec![format!("{} dB, {} deg", three(size), degrees(at.1.atan2(at.0).to_degrees()))];
    if own.is_reflection() {
        let reference = network.references.get(own.to - 1).copied().unwrap_or((50.0, 0.0));
        let z = smith::impedance(at, reference).map_or("open".to_owned(), ohms);
        let ratio = smith::standing(at).map_or("none".to_owned(), three);
        all.push(format!("{z}, VSWR {ratio}"));
    }
    all
}

impl RadioView {
    fn note(text: impl Into<SharedString>, cx: &Context<Self>) -> AnyElement {
        let soft = cx.theme().muted_foreground;
        div().text_xs().text_color(soft).child(text.into()).into_any_element()
    }

    /// A field with its title before it.
    fn field_of(own: &Field, title: &'static str, wide: f32) -> gpui::Div {
        let input = Input::new(&own.input).small().aria_label(title);
        h_flex().gap_1().child(div().flex_none().child(title)).child(div().w(px(wide)).child(input))
    }

    /// The title, both pages, and the buttons that begin and end the work.
    fn top(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = |own: Page, id: &'static str, title: &'static str, cx: &mut Context<Self>| {
            Button::new(id)
                .ghost()
                .small()
                .label(title)
                .selected(self.chosen.page == own)
                .on_click(cx.listener(move |view, _, _, cx| view.turn(own, cx)))
        };
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Radio circuit"))
            .child(page(Page::Ports, "radio-ports", "S-parameters", cx))
            .child(page(Page::Spectrum, "radio-spectrum", "Spectrum", cx))
            .child(
                Button::new("radio-compute")
                    .primary()
                    .small()
                    .label("Compute")
                    .disabled(self.is_busy())
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Compute))),
            )
            .child(
                Button::new("radio-end")
                    .small()
                    .icon(IconName::Square)
                    .label("Give up")
                    .disabled(!self.is_busy())
                    .on_click(cx.listener(|own, _, _, cx| own.end(cx))),
            )
            .child(div().flex_1())
            .child(
                Button::new("radio-close")
                    .small()
                    .label("Close")
                    .tooltip("Back to the diagram")
                    .on_click(cx.listener(|own, _, _, cx| own.show(false, cx))),
            )
    }

    /// The question about S-parameters.
    fn sweep(&self, cx: &mut Context<Self>) -> AnyElement {
        let own = &self.fields;
        let view = cx.weak_entity();
        let decade = self.chosen.decade;
        let steps = ["with equal steps", "in each decade"];
        let kind = Button::new("radio-steps")
            .small()
            .label(steps[usize::from(decade)])
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                [false, true].into_iter().fold(menu, |menu, own| {
                    let view = view.clone();
                    let item = PopupMenuItem::new(steps[usize::from(own)]).checked(own == decade);
                    menu.item(item.on_click(move |_, _, cx| {
                        let _ = view.update(cx, |view, cx| {
                            view.chosen.decade = own;
                            Self::changed(cx);
                        });
                    }))
                })
            });
        h_flex()
            .gap_3()
            .gap_y_1()
            .flex_wrap()
            .child(Self::field_of(&own.from, "From", 84.0))
            .child(Self::field_of(&own.to, "to", 84.0))
            .child(Self::field_of(&own.points, "Points", 56.0))
            .child(kind)
            .child(
                Checkbox::new("radio-noise")
                    .small()
                    .label("Noise figure")
                    .checked(self.chosen.noise)
                    .on_click(cx.listener(|own, wanted: &bool, _, cx| {
                        own.chosen.noise = *wanted;
                        Self::changed(cx);
                    })),
            )
            .into_any_element()
    }

    /// What the button of the menu with the inputs says when this one is chosen.
    pub(super) fn label(&self, input: &str) -> String {
        match input {
            "" if self.asking.is_some() => "Loading the inputs",
            "" if self.inputs.is_empty() => "No inputs in the model",
            "" => "Choose an input",
            own => own,
        }
        .to_owned()
    }

    /// The menu with the inputs of the model.
    fn input(&self, number: usize, cx: &mut Context<Self>) -> AnyElement {
        let now = self.fields.waves[number].input.clone();
        let label = self.label(&now);
        let (view, inputs) = (cx.weak_entity(), self.inputs.clone());
        Button::new(("radio-input", number))
            .small()
            .label(label)
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                // Those of the model itself come first.
                let (own, inner): (Vec<_>, Vec<_>) =
                    inputs.iter().partition(|own| !own.name.contains('.'));
                own.into_iter().chain(inner).take(MOST_INPUTS).fold(menu, |menu, own| {
                    let (view, name) = (view.clone(), own.name.clone());
                    let title = match &*own.unit {
                        "1" => name.clone(),
                        unit => format!("{name} in {unit}"),
                    };
                    let item = PopupMenuItem::new(title).checked(name == now);
                    menu.item(item.on_click(move |_, _, cx| {
                        let _ = view.update(cx, |view, cx| {
                            if let Some(own) = view.fields.waves.get_mut(number) {
                                own.input.clone_from(&name);
                            }
                            Self::changed(cx);
                        });
                    }))
                })
            })
            .into_any_element()
    }

    /// The question about a state that repeats.
    fn repeat(&self, cx: &mut Context<Self>) -> AnyElement {
        let own = &self.fields;
        let first = h_flex()
            .gap_3()
            .gap_y_1()
            .flex_wrap()
            .child(Self::field_of(&own.tones[0], "Repeats with", 84.0))
            .child(Self::field_of(&own.tones[1], "and", 84.0))
            .child(Self::field_of(&own.harmonics, "Harmonics", 74.0))
            .child(Self::field_of(&own.order, "Order", 74.0))
            .child(
                Button::new("radio-wave")
                    .small()
                    .icon(IconName::Plus)
                    .label("Wave for an input")
                    .tooltip("Sources inside of the model need none")
                    .disabled(own.waves.len() >= MOST_WAVES)
                    .on_click(cx.listener(|own, _, window, cx| own.add_wave(window, cx))),
            );
        let waves = own.waves.iter().enumerate().map(|(number, own)| {
            h_flex()
                .gap_3()
                .gap_y_1()
                .flex_wrap()
                .child(self.input(number, cx))
                .child(Self::field_of(&own.peak, "Peak", 74.0))
                .child(Self::field_of(&own.frequency, "at", 84.0))
                .child(Self::field_of(&own.phase, "Phase", 56.0))
                .child(Self::field_of(&own.mean, "Mean", 56.0))
                .child(
                    Button::new(("radio-remove", number))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .tooltip("Leave this wave out")
                        .accessibility_label("Leave this wave out")
                        .on_click(cx.listener(move |own, _, _, cx| {
                            if number < own.fields.waves.len() {
                                own.fields.waves.remove(number);
                            }
                            Self::changed(cx);
                        })),
                )
        });
        let waves: Vec<_> = waves.collect();
        v_flex().gap_1().child(first).children(waves).into_any_element()
    }

    /// What somebody has to know about the numbers below.
    fn notes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let page = self.chosen.page;
        let mut all = Vec::new();
        if self.busy == Some(page) {
            all.push(Self::note("Loading the engine for radio circuits and computing", cx));
        }
        if let Some(why) = &self.trouble[page as usize] {
            let danger = cx.theme().danger;
            all.push(div().text_color(danger).child(why.clone()).into_any_element());
        }
        let (about, messages) = match page {
            Page::Ports => {
                let own = self.network.as_ref();
                (own.map(|own| (&own.model, &own.question)), own.map(|own| &own.answer.messages))
            }
            Page::Spectrum => {
                let own = self.state.as_ref();
                (own.map(|own| (&own.model, &own.question)), own.map(|own| &own.answer.messages))
            }
        };
        if let Some((model, question)) = about {
            // The colour of the theme for warnings is for letters on an area of that kind.
            let ink = cx.theme().foreground;
            let changed = if *model != self.document.read(cx).model() {
                Some("The text was changed. These numbers are for the earlier text.")
            } else if !question.is_same(&self.question(cx), page) {
                Some("The question was changed. These numbers are for the earlier one.")
            } else {
                None
            };
            all.extend(changed.map(|own| div().text_color(ink).child(own).into_any_element()));
        }
        let ports = self.network.as_ref().filter(|_| page == Page::Ports);
        let why = ports.and_then(|own| own.answer.lacks_noise(own.question.noise));
        all.extend(why.map(|own| Self::note(own, cx)));
        for own in messages.into_iter().flatten() {
            let help = own.help.as_ref().map_or_default(|own| format!(" ({own})"));
            all.push(Self::note(format!("{}{help}", own.text), cx));
        }
        all
    }

    fn inks(cx: &Context<Self>) -> chart::Inks {
        let theme = cx.theme();
        chart::Inks {
            grid: theme.border,
            soft: theme.muted_foreground,
            line: theme.foreground,
            ground: theme.background,
        }
    }

    /// Moves the marker to a place in a picture.
    fn press(&mut self, picture: Picture, at: Point<Pixels>, cx: &mut Context<Self>) {
        match picture {
            Picture::Chart(number) => {
                let Some(network) = &self.network else { return };
                let own = &network.answer.frequencies;
                let bounds = self.places.charts[number].get();
                let row = Axis::new(own, network.question.decade).row(own, bounds, at.x);
                self.row = row.unwrap_or(self.row);
            }
            Picture::Smith => {
                let Some(network) = &self.network else { return };
                let traces = self.traces(&network.answer, cx);
                let bounds = self.places.smith.get();
                let all = traces.iter().flat_map(|own| &own.points);
                let scale = smith::Scale::new(bounds, all);
                let all = traces.iter().filter_map(|own| scale.near(&own.points, at));
                let near = all.min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, row)) = near.filter(|own| own.0 <= REACH) {
                    self.row = row;
                }
            }
            Picture::Lines => {
                let Some((lines, axis)) = self.lines(cx) else { return };
                let near = lines.near(axis, self.places.lines.get(), at.x);
                self.line = near.unwrap_or(self.line);
            }
        }
        cx.notify();
    }

    /// A picture that hears the mouse.
    fn picture(
        own: Picture,
        id: (&'static str, usize),
        high: f32,
        drawing: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .w_full()
            .h(px(high))
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    window.focus(&view.focus, cx);
                    view.press(own, event.position, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |view, event: &MouseMoveEvent, _, cx| {
                if event.dragging() {
                    view.press(own, event.position, cx);
                }
            }))
            .child(drawing)
    }

    fn drawing<F: FnOnce(gpui::Bounds<Pixels>, &mut Window, &mut gpui::App) + 'static>(
        cell: &Cells,
        paint: F,
    ) -> impl IntoElement + use<F> {
        let cell = cell.clone();
        canvas(
            move |own, _, _| cell.set(own),
            move |bounds, (), window, cx| {
                paint(bounds, window, cx);
            },
        )
        .size_full()
    }

    /// The elements with a curve, each with its colour.
    fn curves<'n>(&self, network: &'n Network, cx: &gpui::App) -> Vec<(&'n Element, Hsla)> {
        let mut shown = self.shown.clone();
        shown.sort_unstable();
        // Among so few curves, no two have the same colour.
        let all = shown.iter().filter_map(|own| network.elements.get(*own)).enumerate();
        all.map(|(number, own)| (own, series(number, cx))).collect()
    }

    /// The reflections with a curve.
    fn traces(&self, network: &Network, cx: &gpui::App) -> Vec<smith::Trace> {
        let all = self.curves(network, cx).into_iter().filter(|own| own.0.is_reflection());
        let points =
            |own: &Element| (0..network.frequencies.len()).map(|row| own.at(row)).collect();
        all.map(|(own, ink)| smith::Trace { points: points(own), ink }).collect()
    }

    /// The charts that there are numbers for.
    fn charts(&self, network: &Network, cx: &gpui::App) -> Vec<Chart> {
        let curves = self.curves(network, cx);
        let ports = network.ports.len();
        let curve = |values: fn(&Element) -> Vec<f64>| {
            let all = curves.iter();
            all.map(|(own, ink)| Curve { name: own.name(ports), values: values(own), ink: *ink })
                .collect()
        };
        let mut all = Vec::new();
        if !curves.is_empty() {
            let own = Chart {
                title: "dB",
                curves: curve(Element::decibels),
                turns: false,
                most: None,
                depth: Some(120.0),
            };
            all.push(own);
            let own = Chart {
                title: "deg",
                curves: curve(Element::phases),
                turns: true,
                most: None,
                depth: None,
            };
            all.push(own);
        }
        let two = |names: [&str; 2], values: [&Vec<f64>; 2]| {
            let all = names.into_iter().zip(values).enumerate();
            all.map(|(number, (name, values))| Curve {
                name: name.to_owned(),
                values: values.clone(),
                ink: series(number, cx),
            })
            .collect()
        };
        if let Some(own) = &network.stability {
            // Far above 1, it only matters that it is.
            let curves = two(["K", "mu"], [&own.k, &own.mu]);
            all.push(Chart {
                title: "Stability",
                curves,
                turns: false,
                most: Some(10.0),
                depth: None,
            });
        }
        if let Some(own) = &network.noise {
            let curves = two(["NF", "NFmin"], [&own.figure, &own.least]);
            all.push(Chart { title: "Noise in dB", curves, turns: false, most: None, depth: None });
        }
        all
    }

    /// The buttons that choose the curves.
    fn elements(&self, network: &Network, cx: &mut Context<Self>) -> AnyElement {
        let ports = network.ports.len();
        let all = network.elements.iter().enumerate().map(|(number, own)| {
            Button::new(("radio-element", number))
                .ghost()
                .xsmall()
                .label(own.name(ports))
                .selected(self.shown.contains(&number))
                .on_click(cx.listener(move |own, _, _, cx| own.choose(number, cx)))
        });
        let all: Vec<_> = all.collect();
        h_flex()
            .gap_1()
            .flex_wrap()
            .child(Self::note("Curves", cx))
            .children(all)
            .into_any_element()
    }

    /// The buttons that move the marker, for those who have no keys, with a title.
    fn steps(title: String, cx: &mut Context<Self>) -> AnyElement {
        let step = |id: &'static str, icon, said: &'static str, key: &'static str| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(icon)
                .tooltip(said)
                .accessibility_label(said)
                .on_click(cx.listener(move |own, _, _, cx| {
                    own.key(key, false, cx);
                }))
        };
        h_flex()
            .gap_1()
            .child(step("radio-before", IconName::ChevronLeft, "The marker to the left", "left"))
            .child(step("radio-after", IconName::ChevronRight, "The marker to the right", "right"))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .into_any_element()
    }

    /// Everything at the frequency of the marker.
    fn marker(&self, network: &Network, cx: &mut Context<Self>) -> AnyElement {
        let row = self.row;
        let at = network.frequencies.get(row).copied().unwrap_or(0.0);
        let ports = network.ports.len();
        let mut rows = Vec::new();
        let line = |name: String, ink: Option<Hsla>, said: String| {
            h_flex()
                .gap_2()
                .items_start()
                .child(
                    div()
                        .flex_none()
                        .w(px(48.0))
                        .when_some(ink, gpui::Styled::text_color)
                        .child(name),
                )
                .child(div().flex_1().min_w_0().child(said))
                .into_any_element()
        };
        for (own, ink) in self.curves(network, cx) {
            for (number, text) in said(own, network, row).into_iter().enumerate() {
                let name = if number == 0 { own.name(ports) } else { String::new() };
                rows.push(line(name, Some(ink), text));
            }
        }
        let value = |own: &Vec<f64>| three(own.get(row).copied().unwrap_or(f64::NAN));
        if let Some(own) = &network.stability {
            rows.push(line("K, mu".into(), None, format!("{}, {}", value(&own.k), value(&own.mu))));
            let decibels = |own: &Vec<f64>| match &*value(own) {
                "none" => "none".to_owned(),
                own => format!("{own} dB"),
            };
            let text = format!("MAG {}, MSG {}", decibels(&own.available), decibels(&own.stable));
            rows.push(line("Gain".into(), None, text));
        }
        if let Some(own) = &network.noise {
            let text = format!("NF {} dB, NFmin {} dB", value(&own.figure), value(&own.least));
            rows.push(line("Noise".into(), None, text));
        }
        // Small letters, so that the chart below it is in the window too.
        v_flex()
            .child(Self::steps(hertz(at), cx))
            .child(v_flex().text_xs().line_height(px(16.0)).children(rows))
            .into_any_element()
    }

    /// The answer about S-parameters.
    fn network(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let found = self.network.as_ref()?;
        let network = &found.answer;
        let inks = Self::inks(cx);
        let axis = Axis::new(&network.frequencies, found.question.decade);
        let frequencies: Rc<[f64]> = network.frequencies.clone().into();
        let row = self.row;
        let charts = self.charts(network, cx).into_iter().zip(&self.places.charts).enumerate();
        let charts = charts.map(|(number, (own, cell))| {
            let frequencies = frequencies.clone();
            let drawing = Self::drawing(cell, move |bounds, window, cx| {
                own.paint(bounds, (axis, &frequencies, row), inks, window, cx);
            });
            Self::picture(Picture::Chart(number), ("radio-chart", number), CHART, drawing, cx)
        });
        let charts: Vec<_> = charts.collect();
        let traces = self.traces(network, cx);
        let chart = if traces.is_empty() {
            Self::note("Choose S11 or another reflection to see it on the Smith chart.", cx)
        } else {
            let own = smith::Inks {
                grid: inks.grid,
                soft: inks.soft,
                line: inks.line,
                ground: inks.ground,
            };
            let drawing = Self::drawing(&self.places.smith, move |bounds, window, cx| {
                smith::paint(bounds, &traces, row, own, window, cx);
            });
            Self::picture(Picture::Smith, ("radio-smith", 0), SIDE, drawing, cx).into_any_element()
        };
        let names = network.ports.iter().zip(&network.references).enumerate();
        let names =
            names.map(|(number, (name, own))| format!("{} {name}, {}", number + 1, ohms(*own)));
        let names = names.collect::<Vec<_>>().join("; ");
        let left = v_flex()
            .flex_1()
            .min_w(px(SIDE))
            .max_w(px(SIDE + 90.0))
            .gap_1()
            .child(self.marker(network, cx))
            .child(chart)
            .child(Self::note(
                format!("Ports: {names}. Each has its reference in the middle."),
                cx,
            ));
        let right = v_flex()
            .flex_1()
            .flex_basis(px(SIDE))
            .min_w(px(SIDE))
            .gap_1()
            .child(self.elements(network, cx))
            .children(charts);
        Some(Self::both(left, right))
    }

    /// Two parts beside each other, or below where there is no room.
    fn both(left: gpui::Div, right: gpui::Div) -> AnyElement {
        h_flex()
            .w_full()
            .items_start()
            .flex_wrap()
            .gap_x_4()
            .gap_y_3()
            .child(left)
            .child(right)
            .into_any_element()
    }

    /// The frequencies that are shown of a spectrum.
    fn span(&self) -> Option<Axis> {
        let lines = &self.spectrum.as_ref()?.lines;
        let tones = &self.state.as_ref()?.answer.tones;
        if let ([one, two], true) = (&tones[..], self.chosen.near) {
            let by = 4.5 * (one - two).abs();
            let axis = [(one.min(*two) - by).max(0.0), one.max(*two) + by];
            return Some(Axis::new(&axis, false));
        }
        let high = lines.iter().map(|own| own.2).fold(0.0, f64::max);
        let high = if high > 0.0 { high } else { tones.first().copied().unwrap_or(1.0) };
        Some(Axis::new(&[0.0, high], false))
    }

    /// The picture of a spectrum.
    fn lines(&self, cx: &gpui::App) -> Option<(Lines, Axis)> {
        let own = self.spectrum.as_ref()?;
        let unit = if own.unit == "1" { "1".to_owned() } else { format!("1 {}", own.unit) };
        let title = format!("{}, peak in dB over {unit}", own.name);
        let all = own.lines.iter().map(|own| (own.2, decibels(own.peak()))).collect();
        Some((Lines { title, all, ink: series(0, cx) }, self.span()?))
    }

    /// The variables that can be chosen.
    fn names(&self, cx: &mut Context<Self>) -> AnyElement {
        let all = Rc::new(self.variables(cx));
        let (hover, chosen) = (cx.theme().list_hover, cx.theme().secondary_active);
        let (view, now) = (cx.weak_entity(), self.chosen.variable.clone());
        let list = uniform_list("radio-variables", all.len(), move |range, _, _| {
            let row = |number: usize| {
                let (view, name) = (view.clone(), all[number].name.clone());
                div()
                    .id(("radio-variable", number))
                    .w_full()
                    .h(px(22.0))
                    .px_2()
                    .truncate()
                    .cursor_pointer()
                    .when(name == now, |own| own.bg(chosen))
                    .hover(|own| own.bg(hover))
                    .child(name.clone())
                    .on_click(move |_, _, cx| {
                        let _ = view.update(cx, |own, cx| own.read(&name, cx));
                    })
            };
            range.map(row).collect()
        })
        .track_scroll(&self.lists.0);
        v_flex()
            .gap_1()
            .child(Input::new(&self.search).small().aria_label("Search variables"))
            .child(
                div()
                    .h(px(SPECTRUM - 30.0))
                    .w_full()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(list.size_full()),
            )
            .into_any_element()
    }

    /// The lines of a spectrum as numbers.
    fn table(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let own = self.spectrum.clone()?;
        let tones = self.state.as_ref()?.answer.tones.len();
        let (line, chosen, hover) =
            (cx.theme().border, cx.theme().secondary_active, cx.theme().list_hover);
        let row = |cells: [String; 5]| {
            let wide = [60.0, 100.0, 100.0, 70.0, 70.0];
            let all = cells.into_iter().zip(wide);
            h_flex()
                .gap_2()
                .px_1()
                .children(all.map(|(own, wide)| div().w(px(wide)).flex_none().child(own)))
        };
        let peak =
            if own.unit == "1" { "peak".to_owned() } else { format!("peak in {}", own.unit) };
        let head = ["product", "frequency", &peak, "dB", "deg"].map(str::to_owned);
        let head = row(head).pb_1().border_b_1().border_color(line);
        let count = own.lines.len();
        let (view, now) = (cx.weak_entity(), self.line);
        let list = uniform_list("radio-lines", count, move |range, _, _| {
            let one = |number: usize| {
                let (own, view) = (own.lines[number], view.clone());
                let phase = own.phase().map_or(String::new(), degrees);
                let cells = [
                    own.product(tones),
                    hertz(own.2),
                    format!("{:.6e}", own.peak()),
                    format!("{:.2}", decibels(own.peak())),
                    phase,
                ];
                row(cells)
                    .id(("radio-line", number))
                    .h(px(20.0))
                    .cursor_pointer()
                    .when(number == now, |own| own.bg(chosen))
                    .hover(|own| own.bg(hover))
                    .on_click(move |_, _, cx| {
                        let _ = view.update(cx, |own, cx| own.mark(|_, _| number, cx));
                    })
            };
            range.map(one).collect()
        })
        .track_scroll(&self.lists.1);
        #[expect(clippy::cast_precision_loss, reason = "a small count")]
        let high = 20.0 * count.min(9) as f32;
        let list = list.w_full().h(px(high));
        Some(v_flex().w_full().text_xs().child(head).child(list).into_any_element())
    }

    /// The answer about a state that repeats.
    fn state(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = &self.state.as_ref()?.answer;
        let mut parts = Vec::new();
        if let Some((lines, axis)) = self.lines(cx) {
            let own = self.spectrum.as_ref()?;
            let title = own.lines.get(self.line).map_or("It is zero".to_owned(), |line| {
                let unit = if own.unit == "1" { "" } else { &own.unit };
                format!("{}: {} {unit}", hertz(line.2), number(line.peak()))
            });
            let near = Button::new("radio-near")
                .ghost()
                .xsmall()
                .label("Only near the tones")
                .selected(self.chosen.near)
                .on_click(cx.listener(|own, _, _, cx| {
                    own.chosen.near = !own.chosen.near;
                    Self::changed(cx);
                }));
            let top = h_flex()
                .gap_3()
                .flex_wrap()
                .child(Self::steps(title, cx))
                .when(state.tones.len() > 1, |own| own.child(near));
            parts.push(top.into_any_element());
            let (inks, line) = (Self::inks(cx), self.line);
            let drawing = Self::drawing(&self.places.lines, move |bounds, window, cx| {
                lines.paint(bounds, (axis, line), inks, window, cx);
            });
            let own = Self::picture(Picture::Lines, ("radio-lines", 0), SPECTRUM, drawing, cx);
            parts.push(own.into_any_element());
        }
        parts.extend(self.table(cx));
        let tones = state.tones.iter().map(|own| hertz(*own)).collect::<Vec<_>>().join(" and ");
        let highest = state.highest.map_or_default(|own| {
            format!(", and the highest ones have {own:.1e} of the largest amplitude")
        });
        let text = format!("Repeats with {tones}. {} frequencies are kept{highest}", state.kept);
        parts.push(Self::note(format!("{text}."), cx));
        // The picture comes first, also where the names have no room beside it.
        let left = v_flex().flex_1().flex_basis(px(430.0)).min_w(px(SIDE)).gap_1().children(parts);
        let right = v_flex().flex_1().flex_basis(px(200.0)).min_w(px(180.0)).max_w(px(260.0));
        Some(Self::both(left, right.child(self.names(cx))))
    }
}

impl Render for RadioView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (question, answer, about) = match self.chosen.page {
            Page::Ports => (
                self.sweep(cx),
                self.network(cx),
                "What the ports of the model reflect and let through, for small signals around its \
                 state of rest. The model needs components rf.port.",
            ),
            Page::Spectrum => (
                self.repeat(cx),
                self.state(cx),
                "The state that repeats with one frequency or with two, such as that of an \
                 amplifier or of a mixer, without a run over time. Sources in the model must have \
                 these frequencies or multiples of them, and inputs can get waves.",
            ),
        };
        let ring = cx.theme().ring;
        let answer = match answer {
            Some(own) => div()
                .id("radio-answer")
                .track_focus(&self.focus)
                .w_full()
                .p_1()
                .border_1()
                .border_color(gpui::transparent_black())
                .focus_visible(|own| own.border_color(ring))
                .on_key_down(cx.listener(|own, event: &KeyDownEvent, _, cx| {
                    let keys = &event.keystroke;
                    let plain =
                        !keys.modifiers.control && !keys.modifiers.platform && !keys.modifiers.alt;
                    if plain && own.key(&keys.key, keys.modifiers.shift, cx) {
                        cx.stop_propagation();
                    }
                }))
                .child(own)
                .into_any_element(),
            None => Self::note(about, cx),
        };
        let line = cx.theme().border;
        let top = v_flex()
            .flex_none()
            .gap_1()
            .px_3()
            .pt_3()
            .pb_1()
            .pr(px(20.0))
            .child(self.top(cx))
            .child(question)
            .children(self.notes(cx));
        let below = div().w_full().px_3().pb_3().pr(px(20.0)).child(answer);
        v_flex()
            .size_full()
            .border_l_1()
            .border_color(line)
            .bg(cx.theme().background)
            .text_sm()
            .child(top)
            .child(div().flex_1().min_h_0().w_full().overflow_y_scrollbar().child(below))
    }
}
