//! The view of fits as elements: the question, and the curves and the answer beside it.

use gpui::{
    AnyElement, AppContext as _, Context, FontWeight, IntoElement, Render, SharedString, Window,
    div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Textarea, TextareaState};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;

use super::chart::{Kind, chart};
use super::{Fit, FitView, Wish, pressed};
use crate::design::quantity;
use crate::form::note;
use crate::theme::FONT;

/// The least width of each of the two halves, as in the view of the best design.
const HALF: f32 = 340.0;
/// The most charts at once.
const CHARTS: usize = 12;

impl FitView {
    /// The title and what can be done.
    fn top(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_empty = self.vary.is_empty() && self.trials.is_empty();
        let busy = self.is_fitting() || self.wants.is_some();
        let ending = self.fit.as_ref().is_some_and(|own| own.ending || !own.finds);
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Fit to measurements"))
            .child(
                Button::new("fit-open")
                    .small()
                    .icon(IconName::File)
                    .label("Open a table")
                    .tooltip("A text such as CSV, or a file with a question. You can also drop it.")
                    .on_click(pressed(cx, Box::new(|_, _, cx| cx.emit(Wish::Choose)))),
            )
            .child(
                Button::new("fit-paste")
                    .small()
                    .icon(IconName::ClipboardPaste)
                    .label("Paste")
                    .tooltip("Paste cells of a spreadsheet, or a text")
                    .on_click(pressed(cx, Box::new(FitView::show_paste))),
            )
            .child(
                Button::new("fit-begin")
                    .primary()
                    .small()
                    .label("Fit")
                    .tooltip("Finds the uncertain parameters")
                    .disabled(busy)
                    .on_click(pressed(cx, Box::new(|_, _, cx| cx.emit(Wish::Begin(true))))),
            )
            .child(
                Button::new("fit-compare")
                    .small()
                    .label("Compare")
                    .tooltip("Shows the curves of the model as it is with the measurement")
                    .disabled(busy)
                    .on_click(pressed(cx, Box::new(|_, _, cx| cx.emit(Wish::Begin(false))))),
            )
            .child(
                Button::new("fit-end")
                    .small()
                    .icon(IconName::Square)
                    .label(if busy && ending { "Give up" } else { "End the fit" })
                    .tooltip(if busy && ending {
                        "Ends the run that goes on. There is no answer then."
                    } else {
                        "Keeps the best parameters so far"
                    })
                    .disabled(!self.is_fitting())
                    .on_click(pressed(cx, Box::new(|own, _, cx| own.halt(cx)))),
            )
            .child(div().flex_1())
            .child(
                Button::new("fit-save")
                    .small()
                    .icon(IconName::Download)
                    .label("Save the question")
                    .tooltip("As a file that the command reads: rustscape fit MODEL --problem FILE")
                    .disabled(is_empty)
                    .on_click(pressed(
                        cx,
                        Box::new(|own, _, cx| cx.emit(Wish::Save(own.file(cx)))),
                    )),
            )
            .child(
                Button::new("fit-close")
                    .small()
                    .label("Close")
                    .tooltip("Back to the diagram. A fit goes on.")
                    .on_click(pressed(cx, Box::new(|own, _, cx| own.show(false, cx)))),
            )
    }

    /// Shows the field for a pasted table, or no longer.
    pub(super) fn show_paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.paste.take().is_none() {
            let own = cx.new(|cx| TextareaState::new(window, cx));
            own.update(cx, |own, cx| own.focus(window, cx));
            self.paste = Some(own);
        }
        cx.notify();
    }

    fn pasting(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let own = self.paste.as_ref()?;
        let field = Textarea::new(own).h(px(110.0)).aria_label("Text of a table");
        let read = Button::new("fit-read")
            .small()
            .label("Read it")
            .on_click(pressed(cx, Box::new(FitView::take_pasted)));
        let text = "Paste the cells with their names above them.";
        let line = h_flex().gap_2().child(read).child(note(text, cx));
        Some(v_flex().gap_1().child(field).child(line).into_any_element())
    }

    /// What somebody has to know before a fit.
    fn notes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let danger = cx.theme().danger;
        let wrong = [&self.trouble, &self.refused].into_iter().flatten();
        let mut all: Vec<AnyElement> = wrong
            .map(|own| div().text_color(danger).child(own.clone()).into_any_element())
            .collect();
        if self.wants.is_some() {
            all.push(note("Reading the model and the tables", cx).into_any_element());
        }
        if self.gone {
            let text = "The earlier answer is gone, because the text, the question or a table is \
                        another one now.";
            all.push(note(text, cx).into_any_element());
        }
        all
    }

    /// How far a fit is, or why it has no answer.
    fn progress(own: &Fit, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut all = Vec::new();
        if let Some(why) = &own.trouble {
            let text = format!("There is no answer. {why}");
            all.push(div().text_color(cx.theme().danger).child(text).into_any_element());
        }
        if own.task.is_none() {
            return all;
        }
        let progress = &own.progress;
        let text = match (own.ending, progress.evaluations) {
            (true, _) => "Ending after the present runs".to_owned(),
            (false, 0) if own.series.is_empty() => "Loading the engine and compiling".to_owned(),
            (false, 0) => "Computing the first runs".to_owned(),
            (false, 1) => "1 computation of all runs up to now".to_owned(),
            (false, count) => format!("{count} computations of all runs up to now"),
        };
        all.push(div().child(text).into_any_element());
        let vary = &own.asked.vary;
        for ((text, value), unit) in vary.iter().zip(&progress.now).zip(&own.units) {
            let name = text.split(['=', ' ']).next().unwrap_or_default();
            let text = format!("{name} = {}", quantity(*value, unit));
            all.push(div().child(text).into_any_element());
        }
        if let Some(sum) = progress.sum {
            let text = format!("sum of squares: {}", quantity(Some(sum), ""));
            all.push(note(text, cx).into_any_element());
        }
        all
    }

    /// The curves of all variables that were measured.
    fn curves(own: &Fit, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut all = Vec::new();
        if let Some(why) = &own.failed {
            let text = format!("The model as it is has no curves. {why}");
            all.push(div().text_color(cx.theme().danger).child(text).into_any_element());
        }
        let is_one = own.asked.trials < 2;
        let mut last = None;
        for (number, series) in own.series.iter().enumerate().take(CHARTS) {
            if !is_one && last != Some(&series.trial) {
                let name = SharedString::from(series.trial.clone());
                all.push(
                    div().pt_1().font_weight(FontWeight::MEDIUM).child(name).into_any_element(),
                );
                last = Some(&series.trial);
            }
            let about = (own.series.clone(), number);
            all.push(chart(Kind::Values, about.clone(), own.done.clone(), cx).into_any_element());
            let left = own.done.as_ref().and_then(|own| own.patterns.get(number));
            if left == Some(&true) {
                all.push(chart(Kind::Rest, about, own.done.clone(), cx).into_any_element());
            }
        }
        if own.series.len() > CHARTS {
            let text = format!("And {} more, which the answer names.", own.series.len() - CHARTS);
            all.push(note(text, cx).into_any_element());
        }
        all
    }

    /// A part of the answer of the command line.
    fn lines(text: &str) -> AnyElement {
        let lines = text.trim_end().lines().map(|own| {
            let is_head = !own.starts_with(' ') && !own.is_empty();
            // Spaces at the begin show what belongs together.
            let deep = own.len() - own.trim_start().len();
            #[expect(clippy::cast_precision_loss, reason = "a small count")]
            let left = px(7.0 * deep as f32);
            div()
                .min_h(px(8.0))
                .pl(left)
                .when(is_head, |own| own.font_weight(FontWeight::SEMIBOLD))
                .child(own.trim_start().to_owned())
        });
        v_flex().font_family(FONT).children(lines.collect::<Vec<_>>()).into_any_element()
    }

    /// The answer with what somebody can do with it. What was found comes before the
    /// curves, and how well it fits after them.
    fn found(&self, curves: Vec<AnyElement>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(answer) = self.answer() else { return curves };
        let mut all = Vec::new();
        let cut = answer.text.find("\nMeasurements:").map_or(answer.text.len(), |own| own + 1);
        let (found, rest) = answer.text.split_at(cut);
        for own in &answer.messages {
            let help = own.help.as_ref().map_or_default(|own| format!("; {own}"));
            let text = format!("{}{help}", own.text);
            let is_warning = own.severity != "note";
            let line = if is_warning { cx.theme().warning } else { cx.theme().border };
            all.push(div().pl_2().border_l_2().border_color(line).child(text).into_any_element());
        }
        all.insert(0, Self::lines(found));
        let about = "As one step that undo takes back. The answer then is about the earlier text, \
                     and goes.";
        let take = Button::new("fit-take")
            .small()
            .label("Take the values into the text")
            .tooltip(about)
            .disabled(self.taking.is_busy())
            .on_click(pressed(cx, Box::new(|own, _, cx| own.write(cx))));
        all.push(h_flex().py_1().child(take).into_any_element());
        all.extend(curves);
        all.push(Self::lines(rest));
        all
    }
}

impl Render for FitView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.verify(cx);
        let is_empty = self.trials.is_empty() && self.vary.is_empty();
        let question = v_flex()
            .flex_1()
            .min_w(px(HALF))
            .gap_2()
            .children(self.pasting(cx))
            .when(is_empty, |own| {
                let text = "Finds the values of parameters with which the model follows a \
                            measurement, and says how certain they are. Open a table, say what \
                            its columns are, and which parameters are uncertain. The table stays \
                            in this window: nothing is sent anywhere.";
                own.child(note(text, cx))
            })
            .children(self.question(cx));
        let mut answer = Vec::new();
        if let Some(own) = &self.fit {
            answer.extend(Self::progress(own, cx));
            let curves = Self::curves(own, cx);
            answer.extend(self.found(curves, cx));
        }
        let answer = v_flex().flex_1().min_w(px(HALF)).gap_1().children(answer);
        // Where only one of them has room, the answer comes first.
        let all = h_flex()
            .w_full()
            .items_end()
            .flex_wrap_reverse()
            .gap_x_6()
            .gap_y_4()
            .p_3()
            .pt_0()
            .pr(px(20.0))
            .child(question)
            .when(self.fit.is_some(), |own| own.child(answer));
        let top = v_flex()
            .flex_none()
            .gap_1()
            .px_3()
            .pt_3()
            .pb_1()
            .pr(px(20.0))
            .child(self.top(cx))
            .children(self.notes(cx));
        v_flex()
            .size_full()
            .border_l_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .text_sm()
            .child(top)
            .child(div().flex_1().min_h_0().w_full().overflow_y_scrollbar().child(all))
    }
}
