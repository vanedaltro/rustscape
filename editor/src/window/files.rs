//! Opening, saving and keeping models, and the menus for this.

use gpui::{App, Context, IntoElement, SharedString, Window, px};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{Sizable as _, WindowExt as _};
use gpui_kit_assets::IconName;

use super::{Kept, Runner, Shell, Wait};
use crate::document::{File, Shapes, named};
use crate::save::{Given, Saved, choose, save};
use crate::work::{Group, Ids, Opened, Work};

/// What is said about CAD files that the storage of a browser had no longer.
pub(super) fn missing(lost: &Ids) -> String {
    let names: Vec<&str> = lost.keys().map(String::as_str).collect();
    format!("The browser has {} no longer. Open the file once more", names.join(", "))
}

/// Work that is kept, with its CAD files.
#[cfg(target_family = "wasm")]
async fn found(work: &str) -> Option<Work> {
    let mut all = std::collections::BTreeMap::new();
    for id in Work::ids(work) {
        if let Some(own) = crate::page::stored(&id).await {
            all.insert(id, own);
        }
    }
    Work::read(work, |id| all.get(id).cloned())
}

impl Shell {
    /// The model as it is now, with its settings.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn work(&self, cx: &Context<Self>) -> Work {
        let document = self.document.read(cx);
        let mut settings = self.settings.read(cx).given(cx);
        let question = Some(self.design.read(cx).file(cx)).filter(|own| !own.is_empty());
        settings.extend(question.map(|own| (crate::design::KEY.to_owned(), own)));
        let question = Some(self.radio.read(cx).text(cx)).filter(|own| !own.is_empty());
        settings.extend(question.map(|own| (crate::radio::KEY.to_owned(), own)));
        let question = Some(self.fit.read(cx).file(cx)).filter(|own| !own.is_empty());
        settings.extend(question.map(|own| (crate::fit::KEY.to_owned(), own)));
        Work {
            files: document.files(),
            settings,
            show: self.results.read(cx).shown().to_vec(),
            saved: !self.is_changed(cx),
            shapes: document.shapes().clone(),
            lost: self.lost.clone(),
            tables: Given::new(),
        }
    }

    /// Whether something of the model is in no file.
    pub(super) fn is_changed(&self, cx: &App) -> bool {
        self.document.read(cx).is_changed()
            || self.asked != self.design.read(cx).mark(cx)
            || self.measured != self.fit.read(cx).mark()
    }

    /// Opens another model. If the present one has changes that are in no file,
    /// somebody is asked first.
    pub fn propose(&mut self, work: Work, window: &mut Window, cx: &mut Context<Self>) {
        // A value whose field was not left yet belongs to the model too.
        self.commit(cx);
        if !self.is_changed(cx) && !self.document.read(cx).is_changing() {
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

    /// Opens another model without a question.
    pub fn replace(&mut self, work: Work, cx: &mut Context<Self>) {
        let (files, shapes, saved) = (work.files.clone(), work.shapes.clone(), work.saved);
        self.opening = Some(work);
        self.document.update(cx, |own, cx| own.load(files, shapes, saved, cx));
    }

    /// Takes what belongs to the model that is opened now.
    pub(super) fn opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(work) = self.opening.take() else { return };
        // What was kept up to now stays as it is.
        #[cfg(target_family = "wasm")]
        crate::page::fresh();
        self.settings.update(cx, |own, cx| own.take(&work.settings, window, cx));
        let question = work.settings.get(crate::design::KEY).map_or("", String::as_str);
        let wrong = self.design.update(cx, |own, cx| {
            own.forget(cx);
            own.take(question, window, cx).or_else(|why| own.take("", window, cx).and(Err(why)))
        });
        self.asked = self.design.read(cx).mark(cx);
        let question = work.settings.get(crate::radio::KEY).map_or("", String::as_str);
        self.radio.update(cx, |own, cx| own.take(question, window, cx));
        let question = work.settings.get(crate::fit::KEY).map_or("", String::as_str);
        let fit = self.fit.update(cx, |own, cx| {
            own.forget(cx);
            let taken = own.take(question, window, cx);
            let taken = taken.or_else(|why| own.take("", window, cx).and(Err(why)));
            taken.and(own.take_tables(work.tables, window, cx))
        });
        let wrong = wrong.and(fit);
        self.measured = self.fit.read(cx).mark();
        self.tries = None;
        self.results.update(cx, |own, cx| own.begin(work.show, cx));
        self.faults.update(cx, crate::faults::Faults::clear);
        self.parts.update(cx, |own, cx| own.opened(&work.shapes, cx));
        // A run that still goes on would show its curves as those of this model.
        for own in &mut self.sides {
            own.messages.clear();
            own.runner.update(cx, Runner::abandon);
        }
        self.emptied = true;
        self.lost = work.lost;
        let said = match work.settings.get(crate::work::SET) {
            _ if !self.lost.is_empty() => missing(&self.lost),
            None if let Err(why) = wrong => why,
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
            Ok(Some(Opened::Work(work))) => self.propose(work, window, cx),
            Ok(Some(Opened::Shapes(shapes))) => self.take_shapes(&shapes, window, cx),
            Ok(Some(Opened::Tests(files))) => self.propose_tests(files, window, cx),
            Ok(Some(Opened::Question(text))) => self.propose_question(text, window, cx),
            Ok(Some(Opened::Fit(question, tables))) => {
                self.propose_fit(question.as_deref(), tables, window, cx);
            }
            Ok(None) => {}
            Err(why) => self.tell_somebody(why, cx),
        }
    }

    /// Adds tests to the model that is open. If one of its files would get another content,
    /// somebody is asked first.
    fn propose_tests(&mut self, files: Vec<File>, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.document.read(cx);
        let is_other = |own: &&File| document.text_of(&own.path).is_some_and(|old| old != own.text);
        let others: Vec<&str> = files.iter().filter(is_other).map(|own| &*own.path).collect();
        if others.is_empty() {
            self.take_tests(files, cx);
            return;
        }
        let said = format!(
            "The project has {} already, with another content. Undo brings it back.",
            others.join(", ")
        );
        let shell = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (shell, files) = (shell.clone(), files.clone());
            dialog
                .confirm()
                .title("Replace your tests?")
                .description(said.clone())
                .ok_text("Replace them")
                .cancel_text("Go back")
                .on_ok(move |_, _, cx| {
                    let _ = shell.update(cx, |own, cx| own.take_tests(files.clone(), cx));
                    true
                })
        });
    }

    fn take_tests(&mut self, files: Vec<File>, cx: &mut Context<Self>) {
        self.document.update(cx, |own, cx| own.add_tests(files, cx));
        self.look_at_tests(true, cx);
        self.tell_somebody("The tests are a part of your model now", cx);
    }

    /// Opens a question about the best design of the model. If the present one is in no
    /// file, somebody is asked first, since undo is only for the text.
    fn propose_question(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.design.read(cx).file(cx);
        if now.is_empty() || now == text || !self.is_changed(cx) {
            self.take_question(&text, window, cx);
            return;
        }
        let shell = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (shell, text) = (shell.clone(), text.clone());
            dialog
                .confirm()
                .title("Replace your question?")
                .description(
                    "The question for the best design is not saved as a file. Undo does not \
                     bring it back.",
                )
                .ok_text("Replace it")
                .cancel_text("Go back")
                .on_ok(move |_, window, cx| {
                    let _ = shell.update(cx, |own, cx| own.take_question(&text, window, cx));
                    true
                })
        });
    }

    /// Takes a question about the best design of the model.
    fn take_question(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.look_for_design(true, cx);
        let taken = self.design.update(cx, |own, cx| own.take(text, window, cx));
        let said = match taken {
            Ok(()) => "The question for the best design is open".to_owned(),
            Err(why) => why,
        };
        self.tell_somebody(said, cx);
    }

    /// Opens a question about measurements, or only tables. If the present question is in
    /// no file, somebody is asked before another one takes its place.
    fn propose_fit(
        &mut self,
        question: Option<&str>,
        tables: Given,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fit = self.fit.read(cx);
        let now = fit.file(cx);
        let is_saved = now.is_empty() || self.measured == fit.mark();
        let Some(text) = question.filter(|own| !is_saved && *own != now) else {
            self.take_fit(question, tables, window, cx);
            return;
        };
        let (shell, text) = (cx.weak_entity(), text.to_owned());
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (shell, text, tables) = (shell.clone(), text.clone(), tables.clone());
            dialog
                .confirm()
                .title("Replace your question?")
                .description(
                    "The question about measurements is not saved as a file. Undo does not \
                     bring it back.",
                )
                .ok_text("Replace it")
                .cancel_text("Go back")
                .on_ok(move |_, window, cx| {
                    let tables = tables.clone();
                    let _ = shell.update(cx, |own, cx| {
                        own.take_fit(Some(&text), tables, window, cx);
                    });
                    true
                })
        });
    }

    fn take_fit(
        &mut self,
        question: Option<&str>,
        tables: Given,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.look_at_fit(true, cx);
        let count = tables.len();
        let taken = self.fit.update(cx, |own, cx| {
            question.map_or(Ok(()), |text| own.take(text, window, cx))?;
            own.take_tables(tables, window, cx)
        });
        let said = match (taken, question, count) {
            (Err(why), ..) => why,
            (Ok(()), Some(_), _) => "The question about measurements is open".to_owned(),
            (Ok(()), None, 1) => "The table is open".to_owned(),
            (Ok(()), None, _) => format!("{count} tables are open"),
        };
        self.tell_somebody(said, cx);
    }

    /// Takes CAD files. The model gets those at once that its texts name and that
    /// it has not. Others are shown, and somebody decides what becomes of them.
    fn take_shapes(&mut self, shapes: &Shapes, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.document.read(cx);
        let own = document.shapes();
        let mut wanted: Vec<String> =
            document.files().iter().flat_map(|own| named(&own.text)).collect();
        // The data of a file of glTF are named by that file and by no text.
        wanted.extend(self.lost.keys().cloned());
        wanted.retain(|path| own.get(path).is_none());
        let (mut all, mut added, mut rest) = (own.clone(), Shapes::default(), Shapes::default());
        for (name, shape) in shapes.iter() {
            let is_it = |path: &&String| path.rsplit('/').next() == Some(name);
            match wanted.iter().find(is_it) {
                Some(path) => added.insert(path.clone(), shape.clone()),
                None => rest.insert(name.to_owned(), shape.clone()),
            }
        }
        // What belongs to an added file comes along.
        if !added.is_empty() && rest.parts().next().is_none() {
            if let Some(path) = own.differs(&rest) {
                let text = format!("Not added, since the model has another file {path}");
                self.tell_somebody(text, cx);
                return;
            }
            added = added.with(&rest);
            rest = Shapes::default();
        }
        if !added.is_empty() {
            all = all.with(&added);
            if all.size() > crate::document::LARGEST {
                self.tell_somebody(crate::work::too_large(&all), cx);
                return;
            }
            self.lost.retain(|own, _| added.get(own).is_none());
            self.document.update(cx, |own, cx| own.set_shapes(all, cx));
            self.tell_somebody(format!("The model has {} now", added.names()), cx);
        }
        if rest.parts().next().is_some() {
            self.parts.update(cx, |own, cx| own.take(rest, window, cx));
        } else if !rest.is_empty() {
            let text = format!("{} belongs to a file of glTF. Open both together", rest.names());
            self.tell_somebody(text, cx);
        }
    }

    pub(super) fn choose_files(window: &mut Window, cx: &mut Context<Self>) {
        let chosen = choose(cx);
        cx.spawn_in(window, async move |own, cx| {
            let given = chosen.await;
            let _ = own.update_in(cx, |own, window, cx| own.take_files(given, window, cx));
        })
        .detach();
    }

    /// Gives somebody the model as a file, after the last change.
    pub(super) fn save_model(&mut self, cx: &mut Context<Self>) {
        self.commit(cx);
        let files: Vec<File> = self.document.read(cx).files();
        let shapes = self.document.read(cx).shapes().clone();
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
        let design = self.design.read(cx);
        let (question, asked) = (design.file(cx), design.mark(cx));
        let fit = self.fit.read(cx);
        let (measured, fit) = (fit.mark(), fit.file(cx));
        let Some((name, kind, bytes)) = Work::packed(&files, &shapes, [&question, &fit]) else {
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
                        own.document.update(cx, |own, _| own.set_clean(files, shapes));
                        (own.asked, own.measured) = (asked, measured);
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
        // The texts first: they are small, and only they were typed by somebody.
        if crate::page::keep(&work.files[0].name(), &text) {
            self.kept = Kept::Text(text);
            self.store(&work.shapes, cx);
        } else if self.kept != Kept::Refused {
            self.kept = Kept::Refused;
            let text = "This browser cannot keep the model. Save it as a file before you leave";
            self.tell_somebody(text, cx);
        }
    }

    /// Keeps the CAD files that the storage of the browser has not yet.
    #[cfg(target_family = "wasm")]
    fn store(&mut self, shapes: &Shapes, cx: &mut Context<Self>) {
        let new: Vec<_> = shapes.iter().map(|own| own.1.clone()).collect();
        let new: Vec<_> =
            new.into_iter().filter(|own| self.stored.insert(own.id().to_owned())).collect();
        // One that is no longer used can leave the storage, and is new after undo.
        self.stored.retain(|id| shapes.iter().any(|own| own.1.id() == id));
        if new.is_empty() {
            return;
        }
        cx.spawn(async move |own, cx| {
            let mut is_kept = true;
            for own in new {
                is_kept &= crate::page::store(own.id(), own.bytes()).await;
            }
            if !is_kept {
                let text = "This browser cannot keep the CAD files. Save the model as a file \
                            before you leave";
                let _ = own.update(cx, |own, cx| own.tell_somebody(text, cx));
            }
        })
        .detach();
    }

    /// The desktop asks when the window is closed.
    #[cfg(not(target_family = "wasm"))]
    #[expect(clippy::unused_self, clippy::needless_pass_by_ref_mut, reason = "browsers need it")]
    pub(super) fn keep(&mut self, _: &mut Context<Self>) {}

    /// Puts the model into the address of the page.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn share(&mut self, cx: &mut Context<Self>) {
        self.commit(cx);
        if self.document.read(cx).is_changing() {
            self.waits = Some(Wait::Share);
            self.tell_somebody("Waiting for the last change", cx);
            return;
        }
        self.waits = None;
        let work = self.work(cx);
        if !work.shapes.is_empty() {
            let names = work.shapes.names();
            let text = format!("A link cannot carry CAD files ({names}). Save as a file instead");
            self.tell_somebody(text, cx);
            return;
        }
        let rest = if work.models().count() < work.files.len() {
            ". It leaves out the tests, which a saved file has"
        } else {
            ""
        };
        let plan = work.plan();
        // A test has no address and reads what would be there.
        #[cfg(not(target_family = "wasm"))]
        self.tell_somebody(format!("{plan}{rest}"), cx);
        #[cfg(target_family = "wasm")]
        cx.spawn(async move |own, cx| {
            let said = match crate::page::share(&plan).await {
                Ok(true) => format!("The link with the model is copied{rest}"),
                Ok(false) => {
                    format!("The link with the model is the address of this page now{rest}")
                }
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
                // Tests are in no link, and those that are here stay.
                if work.models().eq(self.work(cx).models())
                    && work.settings == self.work(cx).settings => {}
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
                let work = crate::page::take(&own.id);
                let _ = view.update(cx, |_, cx| {
                    cx.spawn_in(window, async move |shell, cx| {
                        let work = match work {
                            Some(own) => found(&own).await,
                            None => None,
                        };
                        let _ = shell.update_in(cx, |shell, window, cx| match work {
                            Some(work) => shell.propose(work, window, cx),
                            None => shell.tell_somebody("This work is not there any more", cx),
                        });
                    })
                    .detach();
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
                                let _ = view.update(cx, |own, cx| match example.work() {
                                    Ok(work) => own.propose(work, window, cx),
                                    Err(why) => own.tell_somebody(why, cx),
                                });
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
                own.commit(cx);
                own.is_changed(cx) || own.document.read(cx).is_changing()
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
