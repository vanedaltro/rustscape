//! What somebody can ask about the curves: the choice of a moment or a stretch with
//! the mouse, a finger or the keys, and the menu with the questions.

use gpui::{AnyElement, Context, KeyDownEvent, Window, prelude::*};
use gpui_component::Sizable as _;
use gpui_component::button::Button;
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};

use super::kept::Kept;
use super::plot::{self, Span};
use super::{Asked, Page, ResultsView, curves};
use crate::runner::Which;
use crate::why::{Question, WhyView};

/// How many steps of the arrow keys the visible time has.
const PARTS: f64 = 100.0;

impl ResultsView {
    /// The answers to questions about the runs.
    pub fn why(&self) -> &gpui::Entity<WhyView> {
        &self.why
    }

    /// The runs are others now, so that no answer fits.
    pub(super) fn forget_question(&mut self, cx: &mut Context<Self>) {
        self.pick = None;
        self.why.update(cx, WhyView::close);
    }

    /// A time as it is written below the curves. What somebody sees is what is asked.
    fn readable(&self, time: f64) -> f64 {
        let Some((from, to)) = self.span.or_else(|| self.whole()) else { return time };
        let written = plot::precise(time, to - from).parse().unwrap_or(time);
        self.whole().map_or(written, |own| written.clamp(own.0, own.1))
    }

    pub(super) fn pick_moment(&mut self, time: f64) {
        let time = self.readable(time);
        self.pick = Some((time, time));
    }

    /// What is chosen, from left to right, where questions are asked.
    pub(super) fn picked(&self) -> Option<Span> {
        let (from, to) = self.pick.filter(|_| self.page == Page::Curves)?;
        Some((from.min(to), from.max(to)))
    }

    /// The moment or the stretch that a question is about: the chosen one, or all that
    /// can be seen.
    fn about(&self) -> Option<Span> {
        let seen = || {
            let (from, to) = self.span.or_else(|| self.whole())?;
            Some((self.readable(from), self.readable(to)))
        };
        self.picked().or_else(seen)
    }

    /// Everything that can be asked now. A run that goes on has no answers yet.
    pub(super) fn questions(&self) -> Vec<(Which, Question)> {
        let Some(span) = self.about() else { return Vec::new() };
        let is_stretch = span.0 < span.1;
        let is_whole = |own: &(Which, &Kept)| own.1.results().rows > 0 && !own.1.is_live();
        // First the run that the pages show.
        let mut runs: Vec<_> = self.runs().filter(is_whole).collect();
        runs.sort_by_key(|own| own.0 != self.which);
        let mut all = Vec::new();
        for (which, own) in runs {
            // One run can end before the other, and then has no curve there.
            let span = (span.0, span.1.min(own.results().time));
            if span.0 > span.1 || span.0 == span.1 && is_stretch {
                continue;
            }
            let names = self.shown.iter().filter(|name| own.number(name).is_some());
            all.extend(names.map(|name| (which, Question { name: Some(name.clone()), span })));
            if is_stretch {
                all.push((which, Question { name: None, span }));
            }
        }
        all
    }

    pub(super) fn put(&mut self, which: Which, question: Question, cx: &mut Context<Self>) {
        let Some(own) = self.kept(which) else { return };
        let changes = own.results().steered.clone();
        cx.emit(Asked::Why(which, question, changes));
    }

    /// Gives the keys to what is there: to the answer where it takes the place of the
    /// curves, and to the curves after an answer that had them is closed.
    pub(super) fn pass_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        let why = self.why.read(cx);
        let next = if self.page != Page::Curves {
            None
        } else if why.is_open() {
            let is_hidden = curves::is_narrow(window) && self.focus.is_focused(window);
            is_hidden.then(|| why.focus().clone())
        } else {
            why.focus().is_focused(window).then(|| self.focus.clone())
        };
        if let Some(next) = next {
            window.defer(cx, move |window, cx| window.focus(&next, cx));
        }
    }

    /// The menu with the questions.
    pub(super) fn asks(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let all = self.questions();
        if all.is_empty() || self.page != Page::Curves {
            return None;
        }
        let (view, both) = (cx.weak_entity(), self.runs().count() == 2);
        let button = Button::new("why")
            .xsmall()
            .label("Why?")
            .dropdown_caret(true)
            .tooltip("Click the curves to ask about a moment, or drag for a stretch of time")
            .dropdown_menu(move |menu, _, _| {
                all.iter().fold(menu, |menu, (which, question)| {
                    let (view, which, question) = (view.clone(), *which, question.clone());
                    let said = question.said();
                    let said = if both { format!("{}: {said}", which.title()) } else { said };
                    menu.item(PopupMenuItem::new(said).on_click(move |_, _, cx| {
                        let question = question.clone();
                        let _ = view.update(cx, |own, cx| own.put(which, question, cx));
                    }))
                })
            });
        Some(button.into_any_element())
    }

    /// Chooses with the keys: arrows move the moment, and with Shift the end of a
    /// stretch. Enter asks about the first curve, and Escape takes back the last thing.
    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (key, held) = (&*event.keystroke.key, event.keystroke.modifiers);
        if held.control || held.platform || held.alt || self.page != Page::Curves {
            return;
        }
        let Some((from, to)) = self.span.or_else(|| self.whole()) else { return };
        let (first, now) = self.pick.unwrap_or((from, from));
        let step = (to - from) / PARTS;
        let next = match key {
            "left" => now - step,
            "right" => now + step,
            "pageup" => now - 10.0 * step,
            "pagedown" => now + 10.0 * step,
            "home" => from,
            "end" => to,
            // A button in the curves hears this key too, and does something else.
            "enter" if self.focus.is_focused(window) => {
                if let Some((which, question)) = self.questions().into_iter().next() {
                    self.put(which, question, cx);
                }
                return cx.stop_propagation();
            }
            "escape" if self.pick.is_some() => {
                self.pick = None;
                cx.stop_propagation();
                return cx.notify();
            }
            "escape" if self.why.read(cx).is_open() => {
                self.why.update(cx, WhyView::close);
                return cx.stop_propagation();
            }
            _ => return,
        };
        let next = self.readable(next.clamp(from, to));
        self.pick = Some((if held.shift { first } else { next }, next));
        self.moment = None;
        cx.stop_propagation();
        cx.notify();
    }
}
