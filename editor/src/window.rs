//! The window with its panels, and what connects them.

use gpui::{
    AnyElement, Context, Entity, Render, SharedString, Subscription, Window, actions, div,
    prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Editor, Input};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, Theme, ThemeMode, h_flex,
    h_resizable, resizable_panel, v_flex, v_resizable,
};
use gpui_kit_assets::IconName;

use crate::catalogue::Catalogue;
use crate::diagram::{Chosen, DiagramView};
use crate::document::{Document, News};
use crate::engine::{Message, Plan};
use crate::faults::{Faults, part};
use crate::palette::{Palette, Picked};
use crate::parameters::{Parameters, Wanted};
use crate::results::{Asked, ResultsView};
use crate::runner::{Gave, Runner, Which};
use crate::save::{Saved, save};
use crate::settings::Settings;

actions!(
    rustscape,
    [
        /// Runs the model.
        Run
    ]
);

/// The model that a visitor sees first, how long it runs and what it shows.
pub const FIRST: &str = include_str!("../../docs/examples/motor.scape");
pub const STOP: &str = "0.5 s";
pub const SHOWN: [&str; 2] = ["rotor.w", "winding.i"];

/// A run with what the document has to know of it.
struct Side {
    runner: Entity<Runner>,
    /// What it said last.
    messages: Vec<Message>,
}

/// All of the window.
pub struct Shell {
    document: Entity<Document>,
    settings: Entity<Settings>,
    /// Whether the line with all settings is there.
    open: bool,
    diagram: Entity<DiagramView>,
    palette: Entity<Palette>,
    faults: Entity<Faults>,
    parameters: Entity<Parameters>,
    results: Entity<ResultsView>,
    /// The engines that run models, by [`Which`]. The document has another one
    /// for its questions.
    sides: [Side; 2],
    /// Whether the last run had faults.
    compares: bool,
    /// Whether to run as soon as the text has the last change.
    waits: bool,
    /// What is said instead of how the run goes.
    said: Option<SharedString>,
    /// The text of the last run, which its messages belong to.
    ran: String,
    _heard: Vec<Subscription>,
}

impl Shell {
    /// The model that is open.
    #[cfg(test)]
    pub fn document(&self) -> &Entity<Document> {
        &self.document
    }

    /// The panels that change the model.
    #[cfg(test)]
    pub fn panels(&self) -> (&Entity<DiagramView>, &Entity<Palette>, &Entity<Parameters>) {
        (&self.diagram, &self.palette, &self.parameters)
    }

    /// The text of the last run.
    #[cfg(test)]
    pub fn ran(&self) -> &str {
        &self.ran
    }

    /// The window with its first model.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let document = cx.new(|cx| Document::new(FIRST, window, cx));
        let settings = cx.new(|cx| Settings::new(STOP, window, cx));
        let results = cx.new(|cx| ResultsView::new(&SHOWN, window, cx));
        let catalogue = cx.new(|cx| Catalogue::new(document.read(cx).helper().clone(), cx));
        let diagram = cx.new(|cx| DiagramView::new(document.clone(), window, cx));
        let palette = cx.new(|cx| Palette::new(catalogue.clone(), window, cx));
        let faults = cx.new(|cx| Faults::new(document.clone(), diagram.clone(), cx));
        let parameters = cx.new(|cx| {
            let (document, diagram) = (document.clone(), diagram.clone());
            Parameters::new(document, diagram, catalogue, faults.clone(), window, cx)
        });
        let sides = Which::BOTH
            .map(|_| Side { runner: cx.new(|_| Runner::default()), messages: Vec::new() });
        let mut heard = vec![
            cx.subscribe(&document, |own, _, news, cx| own.follow(news, cx)),
            cx.subscribe(&diagram, |own, _, _: &Chosen, cx| own.selected(cx)),
            cx.subscribe(&palette, |own, _, picked, cx| match picked {
                Picked::Look(name) => {
                    own.parameters.update(cx, |own, cx| own.show(name.clone(), cx));
                }
                Picked::Add(name) => own.diagram.update(cx, |own, cx| own.add(name, cx)),
            }),
            cx.subscribe(&parameters, |own, _, Wanted(name), cx| {
                own.diagram.update(cx, |own, cx| own.add(name, cx));
            }),
            cx.subscribe_in(&results, window, |own, _, asked, window, cx| {
                own.asked(asked, window, cx);
            }),
            cx.observe(&faults, |_, _, cx| cx.notify()),
            cx.observe(&settings, |_, _, cx| cx.notify()),
        ];
        for which in Which::BOTH {
            let runner = &sides[which as usize].runner;
            heard.push(cx.subscribe(runner, move |own, _, gave, cx| own.gave(which, gave, cx)));
            heard.push(cx.observe(runner, |_, _, cx| cx.notify()));
        }
        Self {
            diagram,
            document,
            settings,
            open: false,
            palette,
            faults,
            parameters,
            results,
            sides,
            compares: false,
            waits: false,
            said: None,
            ran: String::new(),
            _heard: heard,
        }
    }

    fn follow(&mut self, news: &News, cx: &mut Context<Self>) {
        match news {
            News::Messages => {
                let messages = self.document.read(cx).messages();
                self.results.update(cx, |own, cx| own.set_messages(messages, cx));
                cx.notify();
            }
            News::Done { .. } if self.waits && !self.document.read(cx).is_changing() => {
                self.start(cx);
            }
            News::Refused { .. } if self.waits => {
                self.waits = false;
                self.said = Some("Not run, since the last change was refused".into());
                cx.notify();
            }
            // The panels hear these themselves.
            News::Diagram | News::Done { .. } | News::Refused { .. } => {}
        }
    }

    /// The results offer what belongs to the selection of the diagram.
    fn selected(&mut self, cx: &mut Context<Self>) {
        let document = self.document.read(cx);
        // The parts of another component have other names in the results.
        let is_own = document.shown().is_none();
        let sheet = document.sheet().filter(|_| is_own);
        let parts =
            sheet.map_or_default(|own| own.blocks.iter().map(|own| own.name.clone()).collect());
        let about = if is_own { self.diagram.read(cx).names() } else { Vec::new() };
        self.results.update(cx, |own, cx| {
            if is_own {
                own.set_parts(parts, cx);
            }
            own.follow(about, cx);
        });
    }

    fn asked(&mut self, asked: &Asked, window: &mut Window, cx: &mut Context<Self>) {
        match asked {
            Asked::Column(which, number) => {
                self.sides[*which as usize].runner.update(cx, |own, _| own.column(*number));
            }
            Asked::Scene(which) => {
                self.sides[*which as usize].runner.update(cx, |own, _| own.scene());
            }
            Asked::Table(which) => {
                self.sides[*which as usize].runner.update(cx, |own, _| own.table());
            }
            Asked::Show { place, part } => {
                if let Some(at) = place {
                    self.document.update(cx, |own, cx| own.go(*at, window, cx));
                }
                if let Some(part) = part {
                    self.show(part, cx);
                }
            }
        }
    }

    /// Selects a part of the model in the diagram.
    fn show(&mut self, part: &str, cx: &mut Context<Self>) {
        self.document.update(cx, |own, cx| own.show(None, cx));
        self.diagram.update(cx, |own, cx| own.find(part, cx));
    }

    fn gave(&mut self, which: Which, gave: &Gave, cx: &mut Context<Self>) {
        match gave {
            Gave::Failed(messages) => {
                self.tell(which, messages.clone(), cx);
                if self.compares {
                    self.results.update(cx, |own, cx| own.forget(which, cx));
                }
                self.results.update(cx, ResultsView::show_messages);
            }
            Gave::Results(own) => {
                self.tell(which, own.messages.clone(), cx);
                let own = (**own).clone();
                let other = match which {
                    Which::Healthy => Which::Faulty,
                    Which::Faulty => Which::Healthy,
                };
                let is_old = self.compares && !self.sides[other as usize].runner.read(cx).is_idle();
                self.results.update(cx, |results, cx| {
                    // Curves of two models do not belong beside each other.
                    if is_old {
                        results.forget(other, cx);
                    }
                    results.set(which, own, cx);
                });
            }
            Gave::Column(index, values) => {
                let values = values.clone();
                self.results.update(cx, |own, cx| own.arrived(which, *index, values, cx));
            }
            Gave::Scene(scene) => {
                let scene = scene.clone();
                self.results.update(cx, |own, cx| own.arrived_scene(which, scene, cx));
            }
            Gave::Table(table) => self.save(which, table.clone(), cx),
            Gave::Released => self.results.update(cx, |own, cx| own.release(which, cx)),
        }
    }

    /// Gives somebody the results as a file.
    fn save(&mut self, which: Which, table: Vec<u8>, cx: &mut Context<Self>) {
        if table.is_empty() {
            self.said = Some("There are no results to save".into());
            cx.notify();
            return;
        }
        let end = if which == Which::Faulty { "-with-faults" } else { "" };
        let name = format!("{}{end}.csv", self.document.read(cx).name());
        let saved = save(&name, "text/csv", table, cx);
        cx.spawn(async move |own, cx| {
            let said = match saved.await {
                Ok(Saved::Not) => return,
                Ok(Saved::As(name)) => format!("Saved {name}"),
                Err(why) => why,
            };
            let _ = own.update(cx, |own, cx| {
                own.said = Some(said.into());
                cx.notify();
            });
        })
        .detach();
    }

    fn is_idle(&self, cx: &Context<Self>) -> bool {
        self.sides.iter().all(|own| own.runner.read(cx).is_idle())
    }

    fn begin(&mut self, _: &Run, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_idle(cx) {
            return;
        }
        // A value whose field was not left yet belongs to the model too.
        self.parameters.update(cx, Parameters::commit_all);
        if self.document.read(cx).is_changing() {
            self.waits = true;
            self.said = Some("Waiting for the last change".into());
            cx.notify();
            return;
        }
        self.start(cx);
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.waits = false;
        cx.notify();
        let text = self.document.read(cx).now().to_owned();
        let plan = match self.settings.read(cx).plan(text, cx) {
            Ok(plan) => plan,
            Err(why) => {
                self.said = Some(why.into());
                self.open = true;
                return;
            }
        };
        self.said = None;
        let chosen = self.faults.read(cx).texts(cx);
        self.compares = !chosen.is_empty();
        self.ran.clone_from(&plan.text);
        let [healthy, faulty] = &mut self.sides;
        faulty.messages.clear();
        if self.compares {
            let plan = Plan { faults: chosen, ..plan.clone() };
            faulty.runner.update(cx, |own, cx| own.start(plan, cx));
        } else {
            self.results.update(cx, ResultsView::forget_faulty);
        }
        // The same run once more would only take time. Somebody who chooses no
        // fault wants to see that something runs.
        if !self.compares || !healthy.runner.read(cx).has(&plan) {
            healthy.messages.clear();
            healthy.runner.update(cx, |own, cx| own.start(plan, cx));
        }
    }

    fn halt(&mut self, cx: &mut Context<Self>) {
        for own in &self.sides {
            own.runner.update(cx, Runner::halt);
        }
    }

    /// Hands over what the runs said, each message once.
    fn tell(&mut self, which: Which, messages: Vec<Message>, cx: &mut Context<Self>) {
        self.sides[which as usize].messages = messages;
        let [healthy, faulty] = &self.sides;
        let mut all = healthy.messages.clone();
        for own in &faulty.messages {
            if !all.contains(own) {
                all.push(Message { faulty: true, ..own.clone() });
            }
        }
        let ran = &self.ran;
        self.document.update(cx, |own, cx| own.set_run(all, ran, cx));
    }

    /// How the last run goes or went, in words.
    fn said(&self, cx: &Context<Self>) -> SharedString {
        if let Some(own) = &self.said {
            return own.clone();
        }
        let [healthy, faulty] = self.sides.each_ref().map(|own| own.runner.read(cx));
        if !self.compares {
            return healthy.said().clone();
        }
        format!("With faults: {}. Healthy: {}", faulty.said(), healthy.said()).into()
    }

    /// The chosen faults, with a way to their parts and back to none.
    fn chosen(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let all = self.faults.read(cx).chosen();
        let label = match &all[..] {
            [] => return None,
            [one] => one.clone(),
            all => format!("{} faults", all.len()),
        };
        let view = cx.weak_entity();
        let button = Button::new("faults")
            .small()
            .icon(IconName::TriangleAlert)
            .label(label)
            .dropdown_caret(true)
            .tooltip("The next run compares the model with these faults")
            .dropdown_menu(move |menu, _, _| {
                let item = |name: &String| {
                    let (view, part) = (view.clone(), part(name).to_owned());
                    PopupMenuItem::new(name.clone()).on_click(move |_, _, cx| {
                        let _ = view.update(cx, |own, cx| own.show(&part, cx));
                    })
                };
                let menu = all.iter().fold(menu, |menu, own| menu.item(item(own)));
                let view = view.clone();
                menu.separator().item(PopupMenuItem::new("Choose no faults").on_click(
                    move |_, _, cx| {
                        let _ = view.update(cx, |own, cx| own.faults.update(cx, Faults::clear));
                    },
                ))
            });
        Some(button.into_any_element())
    }

    /// How the text is, below it. A click leads to the messages.
    fn state(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (theme, document) = (cx.theme(), self.document.read(cx));
        let ink = if document.has_errors() && document.is_checked() {
            theme.danger
        } else {
            theme.muted_foreground
        };
        div()
            .id("state")
            .flex_none()
            .h(px(24.0))
            .px_3()
            .border_t_1()
            .border_color(theme.border)
            .text_xs()
            .line_height(px(23.0))
            .text_color(ink)
            .truncate()
            .cursor_pointer()
            .hover(|own| own.bg(theme.list_hover))
            .child(document.state())
            .on_click(cx.listener(|own, _, _, cx| {
                own.results.update(cx, ResultsView::show_messages);
            }))
    }

    fn bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let idle = self.is_idle(cx);
        let stopping = self.sides.iter().all(|own| {
            let own = own.runner.read(cx);
            own.is_idle() || own.is_stopping()
        });
        let usual = self.settings.read(cx).is_usual(cx);
        let stop = self.settings.read(cx).stop().clone();
        let dark = theme.is_dark();
        let other = if dark { ThemeMode::Light } else { ThemeMode::Dark };
        h_flex()
            .flex_none()
            .h(px(44.0))
            .px_3()
            .gap_2()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(div().mr_3().font_weight(gpui::FontWeight::SEMIBOLD).child("rustscape"))
            .child(
                Button::new("new")
                    .ghost()
                    .small()
                    .icon(IconName::FilePlus)
                    .label("New")
                    .tooltip("Begin an empty model. Undo brings the old one back.")
                    .on_click(cx.listener(|own, _, window, cx| {
                        own.document.update(cx, |own, cx| own.renew(window, cx));
                        own.faults.update(cx, Faults::clear);
                    })),
            )
            .child(
                Button::new("run")
                    .primary()
                    .small()
                    .icon(IconName::Play)
                    .label("Run")
                    .disabled(!idle)
                    .on_click(cx.listener(|own, _, window, cx| own.begin(&Run, window, cx))),
            )
            .child(
                Button::new("halt")
                    .small()
                    .icon(IconName::Square)
                    .label("Stop")
                    .disabled(stopping)
                    .on_click(cx.listener(|own, _, _, cx| own.halt(cx))),
            )
            .child(div().ml_2().text_sm().text_color(theme.muted_foreground).child("Stop after"))
            .child(div().w(px(90.0)).child(Input::new(&stop).small()))
            .child(
                Button::new("settings")
                    .ghost()
                    .small()
                    .icon(IconName::SlidersHorizontal)
                    .label(if usual { "Settings" } else { "Settings (changed)" })
                    .selected(self.open)
                    .tooltip("Tolerances, method and steps of the run")
                    .on_click(cx.listener(|own, _, _, cx| {
                        own.open = !own.open;
                        cx.notify();
                    })),
            )
            .children(self.chosen(cx))
            .child(div().ml_2().flex_1().min_w_0().truncate().text_sm().child(self.said(cx)))
            .child(
                Button::new("theme")
                    .ghost()
                    .small()
                    .icon(if dark { IconName::Sun } else { IconName::Moon })
                    .tooltip(if dark { "Light colours" } else { "Dark colours" })
                    .on_click(move |_, window, cx| Theme::change(other, Some(window), cx)),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (bar, state) = (self.bar(cx), self.state(cx));
        let theme = cx.theme();
        let running = !self.is_idle(cx);
        // Both have to end.
        let busy = self.sides.iter().map(|own| own.runner.read(cx)).filter(|own| !own.is_idle());
        let done = busy.map(Runner::done).fold(1.0, f32::min);
        let text = Editor::new(self.document.read(cx).text())
            .appearance(false)
            .bordered(false)
            .aria_label("Text of the model")
            .size_full();
        let text = v_flex()
            .size_full()
            .bg(theme.background)
            .child(div().flex_1().min_h_0().child(text))
            .child(state);
        // The text is at the left, since a menu of proposals opens at the right of
        // the cursor and needs room there. Parts go from the palette to the diagram.
        let upper = h_resizable("upper")
            .child(resizable_panel().size(px(420.0)).size_range(px(220.0)..px(4000.0)).child(text))
            .child(
                resizable_panel()
                    .size(px(220.0))
                    .size_range(px(150.0)..px(420.0))
                    .fixed()
                    .child(self.palette.clone()),
            )
            .child(
                resizable_panel()
                    .size(px(560.0))
                    .size_range(px(220.0)..px(4000.0))
                    .child(self.diagram.clone()),
            )
            .child(
                resizable_panel()
                    .size(px(240.0))
                    .size_range(px(170.0)..px(520.0))
                    .fixed()
                    .child(self.parameters.clone()),
            );
        let panels = v_resizable("panels")
            .child(resizable_panel().size(px(520.0)).size_range(px(160.0)..px(4000.0)).child(upper))
            .child(
                resizable_panel()
                    .size(px(300.0))
                    .size_range(px(110.0)..px(4000.0))
                    .child(self.results.clone()),
            );
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(Self::begin))
            .child(bar)
            .when(self.open, |own| own.child(self.settings.clone()))
            .child(
                // It has its height at any time, so that nothing jumps.
                div().flex_none().h(px(2.0)).w_full().when(running, |own| {
                    own.child(div().h_full().w(gpui::relative(done)).bg(theme.ring))
                }),
            )
            .child(div().flex_1().min_h_0().child(panels))
    }
}

#[cfg(test)]
mod tests;
