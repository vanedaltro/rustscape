//! How the panel with the tests looks.

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, KeyDownEvent, Render, ScrollStrategy, Window,
    div, prelude::*, px, uniform_list,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, WindowExt as _, h_flex,
    v_flex,
};
use gpui_kit_assets::IconName;

use super::answer::{Spot, Status, Test};
use super::{Chosen, Key, TestsView, Which, Wish, key};
use crate::engine::Place;
use crate::form::note;

/// The height of a line of the list.
const ROW: f32 = 26.0;
/// The most lines of a report in the window. All of them are in the file.
const MOST: usize = 400;

const HELP: &str = "A test says what must hold for a model: a limit, a curve that must stay as it \
     was, or an error that has to happen. Tests are in a file such as motor.test.toml beside the \
     model, and rustscape test runs the same files.";
const LINK: &str = "A link with the model leaves out the tests and their stored curves. A saved \
     file has them.";

type Act = fn(&mut TestsView, &mut Context<TestsView>);

impl TestsView {
    /// What the lines of the list are about.
    fn rows(&self) -> Vec<Chosen> {
        let mut rows = Vec::with_capacity(self.tests.len() + self.listed.len());
        for own in &self.listed {
            rows.push(Chosen::File(own.path.clone()));
            rows.extend(own.tests.iter().map(|own| Chosen::Test(key(own))));
        }
        rows
    }

    fn button(
        id: impl Into<gpui::ElementId>,
        label: impl Into<gpui::SharedString>,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Button {
        let act = cx.listener(move |own, _, window, cx| {
            // A button that goes away would take the keyboard with it.
            window.focus(&own.focus, cx);
            act(own, window, cx);
        });
        Button::new(id).ghost().xsmall().label(label).on_click(act)
    }

    fn row(&self, number: usize, own: &Chosen, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (hover, active) = (theme.list_hover, theme.list_active);
        let (soft, wrong) = (theme.muted_foreground, theme.danger);
        let line = h_flex()
            .id(("test", number))
            .h(px(ROW))
            .w_full()
            .px_3()
            .gap_2()
            .cursor_pointer()
            .hover(|own| own.bg(hover))
            .when(self.chosen.as_ref() == Some(own), |own| own.bg(active));
        let which = match own {
            Chosen::File(path) => Which::File(path.clone()),
            Chosen::Test(key) => Which::One(key.clone()),
        };
        let run = Self::button(("run-test", number), "Run", cx, move |own, _, cx| {
            own.want(which.clone(), cx);
        });
        let line = match own {
            Chosen::File(path) => {
                let is_damaged =
                    self.listed.iter().any(|own| own.path == *path && !own.messages.is_empty());
                line.font_weight(FontWeight::SEMIBOLD)
                    .child(div().flex_1().min_w_0().truncate().child(path.clone()))
                    .when(is_damaged, |own| {
                        own.child(div().text_color(wrong).child("could not be read"))
                    })
                    .when(!is_damaged, |own| own.child(run))
            }
            Chosen::Test(key) => {
                let (said, is_wrong) = self.state(key);
                let ink = if is_wrong { wrong } else { soft };
                line.pl(px(24.0))
                    .child(div().flex_1().min_w_0().truncate().child(key.1.clone()))
                    .child(div().flex_none().text_color(ink).child(said))
                    .child(run)
            }
        };
        let chosen = own.clone();
        line.on_click(cx.listener(move |own, _, window, cx| {
            window.focus(&own.focus, cx);
            own.select(Some(chosen.clone()), cx);
        }))
        .into_any_element()
    }

    /// How a test is, in words, and whether that is bad.
    pub(super) fn state(&self, key: &Key) -> (String, bool) {
        if self.runs.is_some_and(|own| super::key(&self.tests[own]) == *key) {
            return ("running".to_owned(), false);
        }
        let Some(own) = self.ended.get(key) else { return ("not run".to_owned(), false) };
        let said = own.answer.status.said();
        let said = if own.old { format!("{said} (old)") } else { said.to_owned() };
        (said, own.answer.status != Status::Passed && !own.old)
    }

    fn top(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (runs, nothing) = (self.is_running(), self.tests.is_empty());
        let [_, failed, broken, rest] = self.counts();
        let some = failed + broken + rest > 0 && rest < self.tests.len();
        let act = |id, label, act: Act, cx: &mut Context<Self>| {
            Self::button(id, label, cx, move |own, _, cx| act(own, cx)).small()
        };
        let main = if runs || self.busy {
            act(
                "tests-stop",
                "Stop",
                |own, cx| {
                    own.halt(cx);
                    own.trouble = Some("The tests were stopped, and some did not run.".into());
                    cx.notify();
                },
                cx,
            )
            .icon(IconName::Square)
        } else {
            act("tests-all", "Run all", |own, cx| own.want(Which::All, cx), cx)
                .icon(IconName::Play)
                .primary()
                .disabled(nothing)
        };
        h_flex()
            .flex_wrap()
            .gap_1()
            .child(div().mr_2().font_weight(FontWeight::SEMIBOLD).child("Tests"))
            .child(main)
            .when(some && !runs, |own| {
                own.child(act(
                    "tests-open",
                    "Run what did not pass",
                    |own, cx| {
                        own.want(Which::Open, cx);
                    },
                    cx,
                ))
            })
            .when(self.chosen.is_some(), |own| {
                own.child(act("tests-report", "Whole report", |own, cx| own.select(None, cx), cx))
            })
            .when(!self.ended.is_empty(), |own| {
                own.child(act(
                    "tests-save",
                    "Save the report",
                    |own, cx| {
                        cx.emit(Wish::Save(own.report()));
                    },
                    cx,
                ))
            })
    }

    /// The button that leads to a place in an own file.
    fn place(id: (&'static str, usize), place: Place, cx: &mut Context<Self>) -> Button {
        let label = format!("{} line {}", place.file, place.line);
        Self::button(id, label, cx, move |own, _, cx| own.go(&place, cx))
    }

    /// The lines of a report, where a long one wraps below its beginning.
    fn lines(text: &str, cx: &Context<Self>) -> AnyElement {
        let count = text.lines().count();
        let mono = cx.theme().mono_font_family.clone();
        let line = |own: &str| {
            let blank = own.len() - own.trim_start().len();
            #[expect(clippy::cast_precision_loss, reason = "a small count")]
            div().pl(px(7.0 * blank as f32)).min_h(px(18.0)).child(own.trim_start().to_owned())
        };
        v_flex()
            .font_family(mono)
            .text_xs()
            .line_height(px(18.0))
            .children(text.lines().take(MOST).map(line))
            .when(count > MOST, |own| {
                let more = format!("And {} more lines, which a saved report has.", count - MOST);
                own.child(note(more, cx))
            })
            .into_any_element()
    }

    /// Everything about the test that is chosen.
    fn about(&self, test: &Test, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let own = key(test);
        let (path, (line, column)) = (test.path.clone(), test.spot);
        let place =
            |(line, column): Spot| Place { file: path.clone(), line, column, text: String::new() };
        let Some(ended) = self.ended.get(&own) else {
            let said =
                if self.state(&own).0 == "running" { "It runs." } else { "It did not run yet." };
            let ways = h_flex().child(Self::place(("test-place", 0), place((line, column)), cx));
            return vec![div().child(said).into_any_element(), ways.into_any_element()];
        };
        let mut all = Vec::new();
        if ended.old {
            let said = "This result is old, since a model, the test or its stored curve is \
                        another one now.";
            all.push(note(said, cx).into_any_element());
        }
        all.push(Self::lines(&ended.answer.text, cx));
        let answer = &ended.answer;
        let mut places = vec![place((line, column))];
        places.extend(answer.checks.iter().filter(|own| !own.is_good).map(|own| place(own.spot)));
        let is_own = |own: &&Place| self.basis.files.iter().any(|file| file.path == own.file);
        places.extend(answer.messages.iter().flat_map(|own| &own.places).filter(is_own).cloned());
        let mut known: Vec<Place> = Vec::new();
        for own in places {
            if !known.iter().any(|old| (&old.file, old.line) == (&own.file, own.line)) {
                known.push(own);
            }
        }
        let ways = known.into_iter().enumerate();
        let ways: Vec<Button> =
            ways.map(|(at, own)| Self::place(("test-place", at), own, cx)).collect();
        if ended.old {
            all.push(h_flex().flex_wrap().children(ways).into_any_element());
            return all;
        }
        let curves = answer.checks.iter().filter(|own| own.has_curve).enumerate();
        let curves: Vec<Button> = curves
            .map(|(at, check)| {
                let (own, spot) = (own.clone(), check.spot);
                let is_seen = self.seen.as_ref().is_some_and(|seen| seen.spot == spot);
                let label = format!("Curve of line {}", spot.0);
                Self::button(("test-curve", at), label, cx, move |view, _, cx| {
                    view.see(own.clone(), spot);
                    view.go_on(cx);
                })
                .selected(is_seen)
            })
            .collect();
        all.push(h_flex().flex_wrap().children(ways).children(curves).into_any_element());
        all.extend(self.stored_curves(test, cx));
        match self.seen.as_ref().map(|own| &own.curve) {
            Some(Some(Ok(own))) => {
                all.push(super::chart::chart(own.clone(), cx).into_any_element());
                if own.stored.is_some() {
                    let (value, time) = own.near;
                    let unit = if own.unit == "1" { "" } else { &*own.unit };
                    let mut said = format!("The tolerance is {value} {unit}");
                    if time > 0.0 {
                        said = format!("{} and {time} s to both sides", said.trim_end());
                    }
                    all.push(note(said, cx).into_any_element());
                }
            }
            Some(Some(Err(why))) => all.push(note(why.clone(), cx).into_any_element()),
            Some(None) => {
                all.push(note("The test runs once more for its curve.", cx).into_any_element());
            }
            None => {}
        }
        all
    }

    /// The ways to change the stored curves of a test, and back.
    fn stored_curves(&self, test: &Test, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (path, ended) = (test.stored.clone()?, self.ended.get(&key(test))?);
        let own = key(test);
        let is_there = self.basis.files.iter().any(|own| own.path == path);
        let is_other = ended.answer.checks.iter().any(|own| own.is_stored && !own.is_good);
        let missing = ended.answer.status != Status::Passed;
        let mut ways = Vec::new();
        if !is_there && missing {
            let key = own.clone();
            ways.push(Self::button("test-store", "Store the curves", cx, move |view, _, cx| {
                view.update(&key, cx);
            }));
        } else if is_other || is_there && missing {
            let (key, path) = (own.clone(), path.clone());
            ways.push(Self::button(
                "test-replace",
                "Replace the stored curves",
                cx,
                move |view, window, cx| view.ask_to_replace(&key, &path, window, cx),
            ));
        }
        if let Some((old, _)) = self.replaced.get(&path) {
            let label = match old {
                Some(_) => "Put the old curves back",
                None => "Take the stored curves away",
            };
            ways.push(Self::button("test-back", label, cx, move |view, _, cx| {
                view.put_back(&path, own.clone(), cx);
            }));
        }
        let ways = ways.into_iter().map(|own| own.disabled(self.task.is_some()));
        Some(h_flex().flex_wrap().children(ways).into_any_element())
    }

    fn ask_to_replace(&self, key: &Key, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let checks = self.ended.get(key).map_or(&[][..], |own| &own.answer.checks);
        let was = checks.iter().find(|own| own.is_stored && !own.is_good);
        let was = was.map_or_else(String::new, |own| format!(" Now the run {}.", own.message));
        let said = format!(
            "All curves in {path} become those that the model has now.{was} The button \
             \"Put the old curves back\" brings the present ones back, until you open another \
             model or close the editor. Undo does not, since no text changes."
        );
        let (view, key) = (cx.weak_entity(), key.clone());
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (view, key) = (view.clone(), key.clone());
            dialog
                .confirm()
                .title("Replace the stored curves?")
                .description(said.clone())
                .ok_text("Replace them")
                .cancel_text("Go back")
                .on_ok(move |_, _, cx| {
                    let _ = view.update(cx, |own, cx| own.update(&key, cx));
                    true
                })
        });
    }

    /// What stands below the list.
    fn below(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        match &self.chosen {
            Some(Chosen::Test(key)) => {
                let test = self.number(key).map(|own| self.tests[own].clone());
                test.map_or_default(|own| self.about(&own, cx))
            }
            Some(Chosen::File(path)) => {
                let Some(own) = self.listed.iter().find(|own| own.path == *path) else {
                    return Vec::new();
                };
                let mut places: Vec<Place> =
                    own.messages.iter().flat_map(|own| &own.places).cloned().collect();
                if places.is_empty() {
                    places.push(Place {
                        file: path.clone(),
                        line: 1,
                        column: 1,
                        text: String::new(),
                    });
                }
                let text = self.report_of(own);
                let ways = places.into_iter().take(20).enumerate();
                let ways = ways.map(|(at, own)| Self::place(("test-place", at), own, cx));
                let ways = h_flex().flex_wrap().children(ways).into_any_element();
                vec![Self::lines(&text, cx), ways]
            }
            None if self.ended.is_empty() && self.listed.iter().all(|own| own.text.is_empty()) => {
                vec![note("Run the tests, or choose one of them.", cx).into_any_element()]
            }
            None => vec![Self::lines(&self.report(), cx)],
        }
    }

    /// What a project without tests shows.
    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let add = Self::button("tests-first", "Add a first test", cx, |own, _, cx| {
            own.want(Which::First, cx);
        });
        let add = add.small().primary().disabled(self.busy);
        v_flex()
            .p_3()
            .gap_3()
            .items_start()
            .child(HELP)
            .child(add)
            .child(note(
                "It gets limits a little above what the model reaches now. Change them in the \
                 text to what you want. Open files brings tests that you have.",
                cx,
            ))
            .into_any_element()
    }

    /// Does what a key means in the list.
    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let rows = self.rows();
        let now = self.chosen.as_ref().and_then(|own| rows.iter().position(|row| row == own));
        let last = rows.len().saturating_sub(1);
        let next = match &*event.keystroke.key {
            "down" => now.map_or(0, |own| (own + 1).min(last)),
            "up" => now.map_or(last, |own| own.saturating_sub(1)),
            "home" => 0,
            "end" => last,
            "enter" => {
                match self.chosen.clone() {
                    Some(Chosen::File(own)) => self.want(Which::File(own), cx),
                    Some(Chosen::Test(own)) => self.want(Which::One(own), cx),
                    None => self.want(Which::All, cx),
                }
                return true;
            }
            "escape" if self.chosen.is_some() => {
                self.select(None, cx);
                return true;
            }
            _ => return false,
        };
        if let Some(own) = rows.get(next) {
            self.list.scroll_to_item(next, ScrollStrategy::Center);
            self.select(Some(own.clone()), cx);
        }
        true
    }
}

impl Render for TestsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_empty = self.document.read(cx).tests().is_empty();
        let mut said: Vec<AnyElement> = Vec::new();
        if let Some(why) = &self.trouble {
            said.push(div().text_color(cx.theme().danger).child(why.clone()).into_any_element());
        }
        let (all, done) = self.count;
        if self.is_running() {
            said.push(div().child(format!("{done} of {all} tests are done")).into_any_element());
        } else if self.busy && self.listed.is_empty() {
            said.push(note("Loading the engine for the tests", cx).into_any_element());
        } else if self.busy && is_empty {
            said.push(note("The model runs for its first test", cx).into_any_element());
        } else if !is_empty && !self.listed.is_empty() {
            said.push(div().child(self.summary()).into_any_element());
        }
        let theme = cx.theme();
        let (line, ring, ground) = (theme.border, theme.ring, theme.background);
        #[expect(clippy::cast_precision_loss, reason = "a small count")]
        let share = if all > 0 { done as f32 / all as f32 } else { 0.0 };
        let top = v_flex().flex_none().w_full().px_3().py_2().gap_1();
        let top = top.child(self.top(cx)).children(said).child(
            div().h(px(2.0)).w_full().child(div().h_full().w(gpui::relative(share)).bg(ring)),
        );
        let rows = std::rc::Rc::new(self.rows());
        let (view, count) = (cx.weak_entity(), rows.len());
        let list = uniform_list("tests-list", count, move |range, _, cx| {
            let rows = rows.clone();
            view.update(cx, |own, cx| {
                range.filter_map(|at| Some(own.row(at, rows.get(at)?, cx))).collect()
            })
            .unwrap_or_default()
        });
        // The curve needs more room than the other tests.
        let part = if self.seen.is_some() { 0.3 } else { 0.45 };
        let below = if is_empty { vec![self.empty(cx)] } else { self.below(cx) };
        #[expect(clippy::cast_precision_loss, reason = "a small count")]
        let high = (count.min(12) as f32 * ROW).max(ROW);
        v_flex()
            .size_full()
            .bg(ground)
            .text_sm()
            .child(top)
            .when(!is_empty, |own| {
                own.child(
                    div()
                        .id("tests")
                        .track_focus(&self.focus)
                        .flex_shrink_1()
                        .min_h(px(3.0 * ROW))
                        .h(px(high + 2.0))
                        .max_h(gpui::relative(part))
                        .w_full()
                        .border_1()
                        .border_color(line)
                        .focus_visible(|own| own.border_color(ring))
                        .on_key_down(cx.listener(|own, event: &KeyDownEvent, _, cx| {
                            if own.key(event, cx) {
                                cx.stop_propagation();
                            }
                        }))
                        .child(list.track_scroll(&self.list).size_full()),
                )
            })
            .child(
                div().flex_1().min_h_0().w_full().overflow_y_scrollbar().child(
                    v_flex()
                        .w_full()
                        .px_3()
                        .py_2()
                        .pr(px(20.0))
                        .gap(px(6.0))
                        .children(below)
                        .when(!is_empty, |own| own.child(note(LINK, cx))),
                ),
            )
    }
}
