//! Opening, saving and keeping models, and the menus for this.

use gpui::{Context, IntoElement, SharedString, Window, px};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{Sizable as _, WindowExt as _};
use gpui_kit_assets::IconName;

use super::{Kept, Runner, Shell, Wait};
use crate::document::File;
use crate::parameters::Parameters;
use crate::save::{Given, Saved, choose, save};
use crate::work::{Group, Work};

impl Shell {
    /// The model as it is now, with its settings.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn work(&self, cx: &Context<Self>) -> Work {
        let document = self.document.read(cx);
        Work {
            files: document.files(),
            settings: self.settings.read(cx).given(cx),
            show: self.results.read(cx).shown().to_vec(),
            saved: !document.is_changed(),
        }
    }

    /// Opens another model. If the present one has changes that are in no file,
    /// somebody is asked first.
    pub fn propose(&mut self, work: Work, window: &mut Window, cx: &mut Context<Self>) {
        // A value whose field was not left yet belongs to the model too.
        self.parameters.update(cx, Parameters::commit_all);
        let document = self.document.read(cx);
        if !document.is_changed() && !document.is_changing() {
            self.replace(work, cx);
            return;
        }
        let shell = cx.weak_entity();
        let stays = if cfg!(target_family = "wasm") && matches!(self.kept, Kept::Text(_)) {
            "This browser keeps it: you find it in the menu File, below Earlier work."
        } else {
            "Undo brings it back, but only until the editor is closed."
        };
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (shell, work) = (shell.clone(), work.clone());
            dialog
                .confirm()
                .title("Leave your model?")
                .description(format!("It has changes that you did not save as a file. {stays}"))
                .ok_text("Leave it")
                .cancel_text("Go back")
                .on_ok(move |_, _, cx| {
                    let _ = shell.update(cx, |own, cx| own.replace(work.clone(), cx));
                    true
                })
        });
    }

    pub(super) fn replace(&mut self, work: Work, cx: &mut Context<Self>) {
        let files = work.files.clone();
        self.opening = Some(work);
        self.document.update(cx, |own, cx| own.load(files, cx));
    }

    /// Takes what belongs to the model that is opened now.
    pub(super) fn opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(work) = self.opening.take() else { return };
        // What was kept up to now stays as it is.
        #[cfg(target_family = "wasm")]
        crate::page::fresh();
        self.settings.update(cx, |own, cx| own.take(&work.settings, window, cx));
        self.results.update(cx, |own, cx| own.begin(work.show, cx));
        self.faults.update(cx, crate::faults::Faults::clear);
        // A run that still goes on would show its curves as those of this model.
        for own in &mut self.sides {
            own.messages.clear();
            own.runner.update(cx, Runner::abandon);
        }
        self.emptied = true;
        let said = match work.settings.get(crate::work::SET) {
            Some(set) => format!("The editor left out values of the link: {set}"),
            None => format!("Opened {}", work.files[0].name()),
        };
        self.said = Some(said.into());
        cx.notify();
    }

    /// Begins an empty model.
    pub(super) fn begin_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut work = Work::one(crate::document::EMPTY, "", &[]);
        work.settings = self.settings.read(cx).given(cx);
        self.propose(work, window, cx);
    }

    pub(super) fn tell_somebody(&mut self, said: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.said = Some(said.into());
        cx.notify();
    }

    /// Opens files that somebody has given.
    pub fn take_files(
        &mut self,
        given: Result<Given, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match given
            .and_then(|own| if own.is_empty() { Ok(None) } else { Work::given(own).map(Some) })
        {
            Ok(Some(work)) => self.propose(work, window, cx),
            Ok(None) => {}
            Err(why) => self.tell_somebody(why, cx),
        }
    }

    fn choose_files(window: &mut Window, cx: &mut Context<Self>) {
        let chosen = choose(cx);
        cx.spawn_in(window, async move |own, cx| {
            let given = chosen.await;
            let _ = own.update_in(cx, |own, window, cx| own.take_files(given, window, cx));
        })
        .detach();
    }

    /// Gives somebody the model as a file, after the last change.
    pub(super) fn save_model(&mut self, cx: &mut Context<Self>) {
        self.parameters.update(cx, Parameters::commit_all);
        let files: Vec<File> = self.document.read(cx).files();
        if self.document.read(cx).is_changing() {
            self.waits = Some(Wait::Save);
            self.tell_somebody("Waiting for the last change", cx);
            return;
        }
        self.waits = None;
        if let Some(name) = crate::document::twice(&files) {
            self.tell_somebody(format!("Not saved, since two files define {name}"), cx);
            return;
        }
        let Some((name, kind, bytes)) = Work::packed(&files) else {
            self.tell_somebody("The model is too large for a file", cx);
            return;
        };
        let saved = save(&name, kind, bytes, cx);
        cx.spawn(async move |own, cx| {
            let saved = saved.await;
            let _ = own.update(cx, |own, cx| {
                let said = match saved {
                    Ok(Saved::Not) => return,
                    Ok(Saved::As(name)) => {
                        own.document.update(cx, |own, _| own.set_clean(files));
                        own.keep(cx);
                        format!("Saved {name}")
                    }
                    Err(why) => why,
                };
                own.tell_somebody(said, cx);
            });
        })
        .detach();
    }

    /// Keeps the model where a browser finds it again after a crash.
    #[cfg(target_family = "wasm")]
    pub(super) fn keep(&mut self, cx: &mut Context<Self>) {
        // The settings of a model that is about to be opened belong to that.
        if self.opening.is_some() {
            return;
        }
        let work = self.work(cx);
        // Nobody needs the first model again who did nothing with it.
        if self.kept == Kept::Nothing && work == Work::first() {
            return;
        }
        let text = work.text();
        if matches!(&self.kept, Kept::Text(own) if *own == text) {
            return;
        }
        if crate::page::keep(&work.files[0].name(), &text) {
            self.kept = Kept::Text(text);
        } else if self.kept != Kept::Refused {
            self.kept = Kept::Refused;
            let text = "This browser cannot keep the model. Save it as a file before you leave";
            self.tell_somebody(text, cx);
        }
    }

    /// The desktop asks when the window is closed.
    #[cfg(not(target_family = "wasm"))]
    #[expect(clippy::unused_self, clippy::needless_pass_by_ref_mut, reason = "browsers need it")]
    pub(super) fn keep(&mut self, _: &mut Context<Self>) {}

    /// Puts the model into the address of the page.
    #[cfg(any(test, target_family = "wasm"))]
    pub(super) fn share(&mut self, cx: &mut Context<Self>) {
        self.parameters.update(cx, Parameters::commit_all);
        if self.document.read(cx).is_changing() {
            self.waits = Some(Wait::Share);
            self.tell_somebody("Waiting for the last change", cx);
            return;
        }
        self.waits = None;
        let plan = self.work(cx).plan();
        // A test has no address and reads what would be there.
        #[cfg(not(target_family = "wasm"))]
        self.tell_somebody(plan, cx);
        #[cfg(target_family = "wasm")]
        cx.spawn(async move |own, cx| {
            let said = match crate::page::share(&plan).await {
                Ok(true) => "The link with the model is copied".to_owned(),
                Ok(false) => "The link with the model is the address of this page now".to_owned(),
                Err(why) => why,
            };
            let _ = own.update(cx, |own, cx| own.tell_somebody(said, cx));
        })
        .detach();
    }

    /// Hears what the page is given from outside: files and links.
    #[cfg(target_family = "wasm")]
    pub(super) fn listen(window: &mut Window, cx: &mut Context<Self>) {
        use futures::StreamExt as _;
        let (files, mut given) = futures::channel::mpsc::unbounded();
        let (links, mut linked) = futures::channel::mpsc::unbounded();
        crate::page::dropped(move |own| drop(files.unbounded_send(own)));
        crate::page::linked(move |own| drop(links.unbounded_send(own)));
        cx.spawn_in(window, async move |own, cx| {
            while let Some(given) = given.next().await {
                let _ = own.update_in(cx, |own, window, cx| own.take_files(given, window, cx));
            }
        })
        .detach();
        cx.spawn_in(window, async move |own, cx| {
            while let Some(plan) = linked.next().await {
                let _ = own.update_in(cx, |own, window, cx| own.take_link(plan, window, cx));
            }
        })
        .detach();
    }

    #[cfg(target_family = "wasm")]
    fn take_link(
        &mut self,
        plan: Result<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let work = plan.and_then(|own| {
            Work::linked(&own).ok_or_else(|| "This link has no model that can be read".to_owned())
        });
        match work {
            // The address of this tab can have the model that is open anyway.
            Ok(work)
                if work.files == self.document.read(cx).files()
                    && work.settings == self.settings.read(cx).given(cx) => {}
            Ok(work) => self.propose(work, window, cx),
            Err(why) => self.tell_somebody(why, cx),
        }
    }

    /// Loads the examples.
    pub(super) fn find_examples(cx: &mut Context<Self>) {
        cx.spawn(async move |own, cx| {
            #[cfg(target_family = "wasm")]
            let found = match crate::page::load("../run/examples.json").await {
                Ok(text) => crate::work::examples(&text),
                Err(why) => Err(why),
            };
            #[cfg(not(target_family = "wasm"))]
            let found = Ok::<_, String>(crate::examples::all());
            let _ = own.update(cx, |own, cx| {
                match found {
                    Ok(found) => own.examples = found,
                    Err(why) => eprintln!("{why}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Everything about files, and what a browser still has.
    pub(super) fn file_menu(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        Button::new("file")
            .ghost()
            .small()
            .icon(IconName::File)
            .label("File")
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let item =
                    |label: &'static str, act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                        let view = view.clone();
                        PopupMenuItem::new(label).on_click(move |_, window, cx| {
                            let _ = view.update(cx, |own, cx| act(own, window, cx));
                        })
                    };
                let menu = menu
                    .item(item("New", Self::begin_new))
                    .item(item("Open files", |_, window, cx| Self::choose_files(window, cx)))
                    .item(item("Save as a file", |own, _, cx| own.save_model(cx)));
                #[cfg(target_family = "wasm")]
                let menu = {
                    let menu = menu.item(item("Copy a link with the model", |own, _, cx| {
                        own.share(cx);
                    }));
                    Self::earlier(menu, &view)
                };
                menu
            })
    }

    /// The work that the browser still has.
    #[cfg(target_family = "wasm")]
    fn earlier(
        menu: gpui_component::menu::PopupMenu,
        view: &gpui::WeakEntity<Self>,
    ) -> gpui_component::menu::PopupMenu {
        #[derive(serde::Deserialize)]
        struct Kept {
            id: String,
            title: String,
            time: String,
        }
        let all = crate::page::earlier().unwrap_or_default();
        let all: Vec<Kept> = serde_json::from_str(&all).unwrap_or_default();
        if all.is_empty() {
            return menu;
        }
        let menu = menu.scrollable(true).max_h(px(420.0));
        all.into_iter().fold(menu.separator().label("Earlier work"), |menu, own| {
            let view = view.clone();
            let item = PopupMenuItem::new(format!("{}, {}", own.title, own.time));
            menu.item(item.on_click(move |_, window, cx| {
                let work = crate::page::take(&own.id).and_then(|own| Work::read(&own));
                let _ = view.update(cx, |shell, cx| match work {
                    Some(work) => shell.propose(work, window, cx),
                    None => shell.tell_somebody("This work is not there any more", cx),
                });
            }))
        })
    }

    /// Models to begin with, by their fields.
    pub(super) fn example_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (view, groups) = (cx.weak_entity(), self.examples.clone());
        Button::new("examples")
            .ghost()
            .small()
            .icon(IconName::BookOpen)
            .label("Examples")
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                if groups.is_empty() {
                    return menu.label("The examples are not here yet");
                }
                let menu = menu.scrollable(true).max_h(px(520.0));
                groups.iter().fold(menu, |menu, Group { name, examples }| {
                    let menu = menu.separator().label(name.clone());
                    examples.iter().fold(menu, |menu, own| {
                        let (view, example) = (view.clone(), own.clone());
                        menu.item(PopupMenuItem::new(own.title.clone()).on_click(
                            move |_, window, cx| {
                                let work = Work::one(&example.text, &example.stop, &example.show);
                                let _ = view.update(cx, |own, cx| own.propose(work, window, cx));
                            },
                        ))
                    })
                })
            })
    }

    /// Asks before a window with changes is closed.
    #[cfg(not(target_family = "wasm"))]
    pub(super) fn guard(window: &mut Window, cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let changed = shell.update(cx, |own, cx| {
                own.parameters.update(cx, Parameters::commit_all);
                let document = own.document.read(cx);
                document.is_changed() || document.is_changing()
            });
            if !changed.unwrap_or(false) {
                return true;
            }
            window.open_alert_dialog(cx, |dialog, _, _| {
                dialog
                    .confirm()
                    .title("Close without saving?")
                    .description("The model has changes that are in no file.")
                    .ok_text("Close")
                    .cancel_text("Go back")
                    .on_ok(|_, window, _| {
                        window.remove_window();
                        true
                    })
            });
            false
        });
    }
}
