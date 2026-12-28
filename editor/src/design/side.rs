//! The view of the best design as elements: the question, and the answer beside it.

use gpui::{AnyElement, Context, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;

use super::answer::{Answer, Design, quantity, short, title};
use super::{DesignView, Search, Wish};

/// The least width of each of the two halves. They are below each other where the
/// window has no room for both.
const HALF: f32 = 340.0;

impl DesignView {
    /// The title and what can be done with the question.
    fn top(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_empty = self.problem.is_empty();
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("Best design"))
            .child(self.buttons(cx))
            .child(div().flex_1())
            .child(
                Button::new("design-save")
                    .small()
                    .icon(IconName::Download)
                    .label("Save the question")
                    .tooltip("As a file that the command line reads, after --problem")
                    .disabled(is_empty)
                    .on_click(cx.listener(|own, _, _, cx| {
                        cx.emit(Wish::Save(own.file(cx)));
                    })),
            )
            .child(
                Button::new("design-close")
                    .small()
                    .label("Close")
                    .tooltip("Back to the diagram. A search goes on.")
                    .on_click(cx.listener(|own, _, _, cx| own.show(false, cx))),
            )
    }

    /// The buttons that begin and end a search.
    fn buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let searching = self.is_searching();
        let ending = self.search.as_ref().is_some_and(|own| own.ending);
        h_flex()
            .gap_2()
            .child(
                Button::new("search")
                    .primary()
                    .small()
                    .icon(IconName::Search)
                    .label("Search")
                    .disabled(searching)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Search))),
            )
            .child(
                Button::new("search-end")
                    .small()
                    .icon(IconName::Square)
                    .label(if searching && ending { "Give up" } else { "End the search" })
                    .tooltip(if searching && ending {
                        "Ends the run that goes on. There is no answer then."
                    } else {
                        "Keeps the best design so far"
                    })
                    .disabled(!searching)
                    .on_click(cx.listener(|own, _, _, cx| own.halt(cx))),
            )
    }

    /// What somebody has to know before or after the search.
    fn notes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut all = Vec::new();
        let danger = cx.theme().danger;
        let wrong = |text: SharedString| div().text_color(danger).child(text).into_any_element();
        if let Some(why) = &self.trouble {
            all.push(wrong(
                format!("The text has a mistake, so a search cannot begin. {why}").into(),
            ));
        }
        all.extend(self.refused.clone().map(wrong));
        if !self.checks.is_good() {
            all.push(Self::soft("Some lines do not fit the model.", cx));
        }
        if !self.faults.read(cx).chosen().is_empty() {
            all.push(Self::soft("The chosen faults are not a part of the search.", cx));
        }
        all
    }

    /// How far the search is, or why it has no answer.
    fn progress(&self, own: &Search, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut all = Vec::new();
        if own.model != self.document.read(cx).model() {
            let text = if own.task.is_some() {
                "The text was changed. The search goes on with the text that it began with."
            } else {
                "The text was changed after the search began. These designs are for the earlier text."
            };
            all.push(
                div().text_color(cx.theme().warning_foreground).child(text).into_any_element(),
            );
        } else if own.question != self.written(cx) {
            all.push(Self::soft("The question was changed after the search began.", cx));
        }
        if let Some(why) = &own.trouble {
            let text = format!("There is no answer. {why}");
            all.push(div().text_color(cx.theme().danger).child(text).into_any_element());
        }
        if own.answer.is_some() {
            return all;
        }
        let progress = &own.progress;
        if own.task.is_some() {
            let text = match (own.ending, progress.runs) {
                (true, _) => "Ending after the present run".to_owned(),
                (false, 0) => "Loading the engine and compiling".to_owned(),
                (false, 1) => "1 run up to now".to_owned(),
                (false, runs) => format!("{runs} runs up to now"),
            };
            let failed = progress.failed;
            let text = if failed > 0 { format!("{text}, {failed} of them failed") } else { text };
            all.push(div().child(text).into_any_element());
        }
        if !progress.design.is_empty() {
            all.push(Self::head("Best design so far").into_any_element());
            let names = Self::chosen_names(own);
            for (number, value) in progress.design.iter().enumerate() {
                let name = names.get(number).cloned().unwrap_or_default();
                let unit = own.units.parameters.get(number).map_or("", String::as_str);
                // The value of a choice of parts is the number of the part.
                let parts = own.question.vary.get(number).map(super::problem::parts);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a place"
                )]
                let part = parts.and_then(|(_, own)| own.get(*value as usize).cloned());
                let value = part.unwrap_or_else(|| quantity(Some(*value), unit));
                all.push(div().child(format!("{name} = {value}")).into_any_element());
            }
            let goal = own.question.goals.first().cloned().unwrap_or_default();
            let unit = own.units.goals.first().map_or("", String::as_str);
            if progress.goal.is_some() {
                let text = format!("{goal}: {}", quantity(progress.goal, unit));
                all.push(div().child(text).into_any_element());
            }
            if !progress.kept {
                all.push(Self::soft("It does not keep all limits yet.", cx));
            }
        }
        all
    }

    /// The names of what the search changes.
    fn chosen_names(own: &Search) -> Vec<String> {
        let name = |own: &serde_json::Value| match own.as_str() {
            Some(text) => text.split('=').next().unwrap_or_default().trim().to_owned(),
            None => super::problem::parts(own).0,
        };
        own.question.vary.iter().map(name).collect()
    }

    /// A line for each design of a curve.
    fn table(&self, answer: &Answer, cx: &mut Context<Self>) -> Option<AnyElement> {
        let first = answer.designs.first().filter(|_| answer.designs.len() > 1)?;
        let (line, chosen, hover) =
            (cx.theme().border, cx.theme().secondary_active, cx.theme().list_hover);
        let cell = |text: String| div().flex_1().min_w(px(84.0)).child(text);
        let titles = first.goals.iter().map(|own| title(&own.goal, &own.unit));
        let titles = titles.chain(first.parameters.iter().map(|own| title(&own.name, &own.unit)));
        let head = h_flex()
            .items_end()
            .gap_2()
            .px_1()
            .pb_1()
            .border_b_1()
            .border_color(line)
            .children(titles.map(cell))
            .child(cell("limits that decide".to_owned()));
        let rows = answer.designs.iter().enumerate().map(|(number, own)| {
            let goals = own.goals.iter().map(|own| own.value.map_or("never".to_owned(), short));
            let values = own
                .parameters
                .iter()
                .map(|own| own.part.clone().unwrap_or_else(|| short(own.value)));
            let deciding = own.deciding();
            h_flex()
                .id(("design", number))
                .items_start()
                .gap_2()
                .px_1()
                .cursor_pointer()
                .when(number == self.design, |own| own.bg(chosen))
                .hover(|own| own.bg(hover))
                .children(goals.chain(values).map(cell))
                .child(cell(if deciding.is_empty() { "-".to_owned() } else { deciding }))
                .on_click(cx.listener(move |own, _, _, cx| {
                    own.design = number;
                    cx.notify();
                }))
        });
        let rows: Vec<_> = rows.collect();
        Some(v_flex().w_full().text_xs().child(head).children(rows).into_any_element())
    }

    /// What can be done with a design.
    fn uses(&self, answer: &Answer, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let cases: Vec<String> =
            answer.cases.iter().filter(|own| !own.is_empty()).cloned().collect();
        let curves = Button::new("design-curves")
            .small()
            .label("Show its curves")
            .tooltip("Runs the model with these values. The text stays as it is.");
        let curves = if cases.is_empty() {
            curves.on_click(cx.listener(|own, _, _, cx| own.curves(None, cx))).into_any_element()
        } else {
            let view = cx.weak_entity();
            curves
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    cases.iter().enumerate().fold(menu, |menu, (number, own)| {
                        let view = view.clone();
                        menu.item(PopupMenuItem::new(format!("In {own}")).on_click(
                            move |_, _, cx| {
                                let _ = view.update(cx, |own, cx| own.curves(Some(number), cx));
                            },
                        ))
                    })
                })
                .into_any_element()
        };
        h_flex().gap_2().pt_1().flex_wrap().child(curves).child(
            Button::new("design-take")
                .small()
                .label("Take it into the text")
                .tooltip("Writes the values into the model, as one step that undo takes back")
                .disabled(self.taking.is_some())
                .on_click(cx.listener(|own, _, _, cx| own.write(cx))),
        )
    }

    /// All about one design.
    fn design(answer: &Answer, own: &Design, cx: &Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme();
        let danger = theme.danger;
        let row = |name: &str, value: String| {
            h_flex()
                .items_start()
                .gap_2()
                .child(div().flex_1().min_w_0().child(name.to_owned()))
                .child(div().flex_1().min_w_0().child(value))
        };
        let mut all = Vec::new();
        for own in &own.parameters {
            let end = match own.at.as_deref() {
                Some("lowest") => ", the lowest value allowed",
                Some("highest") => ", the highest value allowed",
                _ => "",
            };
            all.push(row(&own.name, format!("{}{end}", own.chosen())).into_any_element());
        }
        all.push(
            Self::head(if own.goals.len() == 1 { "Goal" } else { "Goals" }).into_any_element(),
        );
        for own in &own.goals {
            let value = quantity(own.value, &own.unit) + &answer.in_case(own.case);
            all.push(row(&own.goal, value).into_any_element());
        }
        if !own.limits.is_empty() {
            all.push(Self::head("Limits").into_any_element());
        }
        for own in &own.limits {
            let state = match (own.kept, own.decides) {
                (false, _) => ", not kept",
                (true, true) => ", decides",
                (true, false) => "",
            };
            let value = own.readings.get(own.case).and_then(|own| own.value);
            let value = quantity(value, &own.unit) + &answer.in_case(Some(own.case)) + state;
            let row = row(&own.limit, value).when(!own.kept, |own| own.text_color(danger));
            all.push(row.into_any_element());
        }
        let reactions = own.reactions();
        if !reactions.is_empty() {
            all.push(Self::head("If something changes").into_any_element());
            all.extend(reactions.into_iter().map(|own| div().child(own).into_any_element()));
        }
        all
    }

    /// The answer of a search that has ended.
    fn found(&self, answer: &Answer, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let danger = cx.theme().danger;
        let mut all = vec![Self::head(answer.title()).into_any_element()];
        if answer.designs.len() > 1 {
            all.extend(self.compromises(answer, cx));
            all.extend(self.table(answer, cx));
            all.push(Self::head(format!("Design {}", self.design + 1)).into_any_element());
        }
        if let Some(own) = answer.designs.get(self.design) {
            all.extend(Self::design(answer, own, cx));
            all.push(self.uses(answer, cx).into_any_element());
        }
        if !answer.conflict.is_empty() {
            let title = match answer.conflict.len() {
                1 => "This limit cannot be kept",
                _ => "These limits cannot be kept together",
            };
            all.push(Self::head(title).into_any_element());
            let limits = answer.designs.first().map(|own| &own.limits);
            let name = |number: &usize| limits?.get(*number).map(|own| own.limit.clone());
            let names = answer.conflict.iter().filter_map(name);
            all.extend(names.map(|own| div().text_color(danger).child(own).into_any_element()));
        }
        all.push(Self::head("How it was found").into_any_element());
        all.extend(answer.history().into_iter().map(|own| div().child(own).into_any_element()));
        all.extend(
            answer.notes.iter().map(|own| div().child(own.message.clone()).into_any_element()),
        );
        if !answer.failures.is_empty() {
            all.push(Self::head("Designs that failed").into_any_element());
        }
        let first = answer.designs.first().map_or(&[][..], |own| &own.parameters);
        for own in answer.failures.iter().take(5) {
            let values = own
                .values
                .iter()
                .zip(first)
                .map(|(value, own)| format!("{} = {}", own.name, quantity(*value, &own.unit)));
            let values = values.collect::<Vec<_>>().join(", ");
            let why = own.errors.first().map_or("", |own| &own.message);
            let text = format!("{values}{}: {why}", answer.in_case(Some(own.case)));
            all.push(Self::soft(text, cx));
        }
        all
    }
}

impl Render for DesignView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let question = v_flex()
            .flex_1()
            .min_w(px(HALF))
            .gap_2()
            .when(self.problem.is_empty(), |own| {
                let text = "Searches the values of parameters that make something as small or as \
                            large as possible, while limits hold. The run ends as above, at Stop after.";
                own.child(Self::soft(text, cx))
            })
            .children(self.question(cx));
        let mut answer = Vec::new();
        if let Some(own) = &self.search {
            answer.extend(self.progress(own, cx));
        }
        if let Some(own) = self.answer() {
            answer.extend(self.found(&own, cx));
        }
        let answer = v_flex().flex_1().min_w(px(HALF)).gap_1().children(answer);
        let line = cx.theme().border;
        // Where only one of them has room, the answer comes first. So what is at the
        // end of the lines is above.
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
            .when(self.search.is_some(), |own| own.child(answer));
        // The buttons stay where they are, however long the question is.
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
            .border_color(line)
            .bg(cx.theme().background)
            .text_sm()
            .child(top)
            .child(div().flex_1().min_h_0().w_full().overflow_y_scrollbar().child(all))
    }
}
