//! The parts of a CAD file, and the way from them to a mechanism.
//!
//! [`PartsView`] shows a file of the model, or one that somebody has just opened
//! and that belongs to nothing yet. It has an engine of its own, which starts with
//! the first file and ends when the view is closed: reading a file can take long
//! and all of the memory, and nothing else must suffer from that.
//!
//! The view changes nothing by itself. What the engine makes of a text goes into
//! the document as one step for undo, together with the CAD files that the new
//! text names. So the text stays the only source, and the view asks again what it
//! means after each change.

mod answers;
mod side;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AppContext as _, Bounds, Context, Entity, EventEmitter, Hsla, Pixels, Point, RenderImage, Rgba,
    SharedString, Subscription, Task, Window, px,
};
use gpui_component::ActiveTheme as _;
use gpui_component::input::{InputEvent, InputState};
use serde_json::{Value, json};

use crate::document::{Document, News, Shapes, density, end};
use crate::engine::{Helper, Question, read_answer};
use crate::motion::{Camera, Eye, Lit, Scene, Stage, Staged, Vector, dot, plus};
use crate::paint;
use crate::work::Work;
use answers::{Answer, Joint, Joints, Side, Spot, meant, reason};

/// The numbers of questions begin here, so that they differ from those about texts.
const FIRST: u64 = 1 << 32;
/// How long nobody may have typed before a density counts.
const PAUSE: Duration = Duration::from_millis(400);
/// How far from something small a click still means it, in points of the window.
const REACH: f32 = 8.0;
/// How long the axes of a frame are, in points of the window.
const ARM: f32 = 44.0;
/// The units of files with triangles, which do not say theirs, in m.
const UNITS: [(&str, f64); 4] = [("mm", 1e-3), ("cm", 1e-2), ("m", 1.0), ("in", 0.0254)];
/// The kinds of joints between two places that somebody chooses.
const KINDS: [&str; 4] = ["revolute", "prismatic", "cylindrical", "fixed"];

/// What the window has to do for the view.
pub enum Wish {
    Say(SharedString),
    Open(Box<Work>),
}

/// A place that somebody has chosen on a body.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    body: usize,
    /// The triangles of its face.
    face: (u32, u32),
    /// Everything that is there, and which of it is meant.
    spots: Vec<Spot>,
    spot: usize,
}

impl Place {
    fn spot(&self) -> Option<&Spot> {
        self.spots.get(self.spot)
    }
}

/// A newer file with what it changes in the text, before somebody takes it.
struct Newer {
    /// The path that the text has for the file.
    path: String,
    shapes: Shapes,
    /// The number of the file with the text, and that text.
    number: usize,
    old: String,
    new: String,
    changes: Vec<String>,
}

/// The view.
pub struct PartsView {
    document: Entity<Document>,
    helper: Entity<Helper>,
    /// The file that is shown, among these.
    path: String,
    shapes: Shapes,
    /// Whether it is one of the model, and the number of the text that names it.
    is_own: bool,
    naming: Option<usize>,
    /// The parts and bodies of the file.
    answer: Option<Rc<Answer>>,
    scene: Option<Rc<Scene>>,
    /// Why nothing can be shown, and what else there is to say.
    trouble: Option<SharedString>,
    notes: Vec<String>,
    /// What is wrong with a density or a mass.
    wrong: Option<SharedString>,
    density: Entity<InputState>,
    masses: BTreeMap<String, Entity<InputState>>,
    unit: usize,
    /// The text for which the open joints are known, and their numbers.
    open: Option<(String, Vec<usize>)>,
    refused: BTreeSet<usize>,
    /// Other kinds than those that are proposed.
    kinds: BTreeMap<usize, String>,
    /// The body that stands still, if somebody has chosen one.
    base: Option<String>,
    /// The joint that is shown on the stage.
    looked: Option<usize>,
    place: Option<Place>,
    /// The other side of a joint between two chosen places.
    first: Option<Place>,
    kind: usize,
    newer: Option<Newer>,
    stage: Stage,
    /// What is on its way: the parts, the picture, open joints, a place, a text.
    loading: Task<()>,
    drawing: Task<()>,
    opening: Task<()>,
    asking: Task<()>,
    doing: Option<Task<()>>,
    pausing: Task<()>,
    heard: Vec<Subscription>,
}

impl EventEmitter<Wish> for PartsView {}

/// A place in the numbers of a picture.
#[expect(clippy::cast_possible_truncation, reason = "a place in a picture")]
fn single(own: [f64; 3]) -> Vector {
    own.map(|x| x as f32)
}

/// Whether a file has solids and not only triangles.
fn is_step(path: &str) -> bool {
    ["step", "stp"].contains(&&*end(path))
}

impl PartsView {
    pub fn new(document: Entity<Document>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let density = cx.new(|cx| InputState::new(window, cx).placeholder("such as 2700 kg/m^3"));
        let heard = vec![
            cx.subscribe(&density, |own, _, event, cx| own.typed(event, cx)),
            cx.subscribe_in(&document, window, |own, _, news, window, cx| {
                if matches!(news, News::Messages) && own.is_open() {
                    own.follow(window, cx);
                }
            }),
        ];
        Self {
            document,
            helper: cx.new(|_| Helper::from(FIRST)),
            path: String::new(),
            shapes: Shapes::default(),
            is_own: false,
            naming: None,
            answer: None,
            scene: None,
            trouble: None,
            notes: Vec::new(),
            wrong: None,
            density,
            masses: BTreeMap::new(),
            unit: 0,
            open: None,
            refused: BTreeSet::new(),
            kinds: BTreeMap::new(),
            base: None,
            looked: None,
            place: None,
            first: None,
            kind: 0,
            newer: None,
            stage: Stage::default(),
            loading: Task::ready(()),
            drawing: Task::ready(()),
            opening: Task::ready(()),
            asking: Task::ready(()),
            doing: None,
            pausing: Task::ready(()),
            heard,
        }
    }

    /// Shows files that somebody has opened and that belong to no model yet.
    pub fn take(&mut self, shapes: Shapes, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = shapes.parts().next().map(str::to_owned) else { return };
        self.shapes = shapes;
        self.show(path, window, cx);
    }

    /// Shows a file of the model.
    pub fn open(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.shapes = self.document.read(cx).shapes().clone();
        if self.shapes.get(path).is_some() {
            self.show(path.to_owned(), window, cx);
        }
    }

    /// Whether there is a file to see.
    pub fn is_open(&self) -> bool {
        !self.path.is_empty()
    }

    /// Another model is opened, which has these files. The view stays if it shows
    /// one of them.
    pub fn opened(&mut self, shapes: &Shapes, cx: &mut Context<Self>) {
        if self.is_open() && shapes.get(&self.path) != self.shapes.get(&self.path) {
            self.close(cx);
        }
    }

    /// Lets go of everything. The engine and its memory are given back.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.renew(cx);
        self.path.clear();
        self.shapes = Shapes::default();
        self.forget();
        cx.notify();
    }

    /// Ends the engine, also while it works on something.
    fn renew(&mut self, cx: &mut Context<Self>) {
        let last = self.helper.read(cx).last();
        self.helper = cx.new(|_| Helper::from(last));
        for own in [&mut self.loading, &mut self.drawing, &mut self.opening, &mut self.asking] {
            *own = Task::ready(());
        }
        self.pausing = Task::ready(());
        self.doing = None;
    }

    fn forget(&mut self) {
        (self.answer, self.scene, self.trouble, self.wrong) = (None, None, None, None);
        (self.open, self.base, self.looked) = (None, None, None);
        (self.place, self.first, self.newer) = (None, None, None);
        self.notes.clear();
        self.masses.clear();
        self.refused.clear();
        self.kinds.clear();
        self.stage.forget();
    }

    fn show(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        // What the engine still does for another file is wanted no more.
        if self.answer.is_none() || self.doing.is_some() {
            self.renew(cx);
        }
        self.forget();
        self.path = path;
        self.belong(cx);
        // A text says what its parts are made of.
        let text = self.naming.map(|own| self.document.read(cx).files()[own].text.clone());
        if let Some(own) = text.as_deref().and_then(density) {
            self.density.update(cx, |field, cx| field.set_value(own, window, cx));
        }
        self.load(cx);
        self.draw(cx);
        cx.notify();
    }

    /// Finds out whether the file belongs to the model, and to which text.
    fn belong(&mut self, cx: &Context<Self>) {
        let document = self.document.read(cx);
        let own = document.shapes().get(&self.path);
        self.is_own = own.is_some() && own == self.shapes.get(&self.path);
        self.naming = if self.is_own { document.naming(&self.path) } else { None };
    }

    /// The document has another text or other files.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_own = self.is_own;
        self.belong(cx);
        if was_own && !self.is_own && self.document.read(cx).shapes().get(&self.path).is_some() {
            // Undo has brought another state of the file back.
            let path = self.path.clone();
            self.open(&path, window, cx);
            return;
        }
        if let Some(newer) = &self.newer {
            let files = self.document.read(cx).files();
            if files.get(newer.number).is_none_or(|own| own.text != newer.old) {
                self.newer = None;
            }
        }
        self.look(cx);
        cx.notify();
    }

    /// What the parts are made of, as far as somebody has said it.
    fn matter(&self, cx: &Context<Self>) -> Value {
        let text = |own: &Entity<InputState>| own.read(cx).value().trim().to_owned();
        let masses = self.masses.iter().map(|(name, own)| (name, text(own)));
        let masses: Vec<_> = masses.filter(|own| !own.1.is_empty()).collect();
        let mut own = json!({"masses": masses});
        let density = text(&self.density);
        if !density.is_empty() {
            own["density"] = json!(density);
        }
        if !is_step(&self.path) {
            own["scale"] = json!(UNITS[self.unit].1);
        }
        own
    }

    /// Asks the engine of this view. The task ends when the answer was heard.
    fn ask(
        &self,
        (path, shapes): (String, Shapes),
        step: &str,
        mut action: Value,
        hear: impl FnOnce(&mut Self, Result<Answer, String>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        action["step"] = json!(step);
        let question = Question::Cad { path, action, shapes };
        let wanted = self.helper.update(cx, |own, cx| own.ask(question, cx));
        cx.spawn(async move |own, cx| {
            let answer = wanted.await.ok();
            let _ = own.update(cx, |own, cx| {
                let answer = match answer.as_deref().map(read_answer::<Answer>) {
                    Some(Ok(answer)) if answer.ok => Ok(answer),
                    Some(Ok(answer)) => Err(reason(&answer.messages)),
                    Some(Err(why)) => Err(why),
                    None => {
                        let trouble = own.helper.read(cx).trouble();
                        Err(trouble.unwrap_or("The engine gave no answer").to_owned())
                    }
                };
                hear(own, answer, cx);
                cx.notify();
            });
        })
    }

    fn source(&self) -> (String, Shapes) {
        (self.path.clone(), self.shapes.clone())
    }

    /// Asks for the parts with their masses, and for joints.
    fn load(&mut self, cx: &mut Context<Self>) {
        let action = json!({"matter": self.matter(cx)});
        let hear = |own: &mut Self, answer: Result<Answer, String>, cx: &mut Context<Self>| {
            match answer {
                Ok(answer) => {
                    own.trouble = None;
                    own.wrong = None;
                    own.notes = answer.messages.iter().map(|own| own.text.clone()).collect();
                    own.answer = Some(Rc::new(answer));
                    own.look(cx);
                }
                // A wrong density is no reason to hide what is known.
                Err(why) if own.answer.is_some() => own.wrong = Some(why.into()),
                Err(why) => own.trouble = Some(why.into()),
            }
        };
        self.loading = self.ask(self.source(), "parts", action, hear, cx);
    }

    /// Asks for the picture.
    fn draw(&mut self, cx: &mut Context<Self>) {
        let action = json!({"matter": self.matter(cx)});
        let hear = |own: &mut Self, answer: Result<Answer, String>, _: &mut Context<Self>| {
            let scene = answer.and_then(|answer| {
                own.notes.extend(answer.messages.iter().map(|own| own.text.clone()));
                Scene::read(&answer.picture)
            });
            match scene {
                Ok(scene) => {
                    let (middle, size) = scene.room();
                    own.stage.size = size;
                    own.stage.camera = Camera::around(middle, size);
                    own.stage.forget();
                    own.scene = Some(Rc::new(scene));
                }
                // The parts say the same if the file cannot be read at all.
                Err(why) => own.trouble = Some(why.into()),
            }
        };
        self.drawing = self.ask(self.source(), "picture", action, hear, cx);
    }

    /// Somebody has written a density or a mass.
    fn typed(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        if !matches!(event, InputEvent::Change) || !self.is_open() {
            return;
        }
        self.pausing = cx.spawn(async move |own, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = own.update(cx, Self::load);
        });
    }

    /// Gives a part a field for its mass.
    fn weigh(&mut self, part: &str, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("such as 0.2 kg"));
        field.update(cx, |own, cx| own.focus(window, cx));
        self.heard.push(cx.subscribe(&field, |own, _, event, cx| own.typed(event, cx)));
        self.masses.insert(part.to_owned(), field);
        cx.notify();
    }

    /// The text that names the file.
    fn text(&self, cx: &Context<Self>) -> Option<(usize, String)> {
        let number = self.naming?;
        Some((number, self.document.read(cx).files()[number].text.clone()))
    }

    /// Asks which joints the text can still take, unless this is known.
    fn look(&mut self, cx: &mut Context<Self>) {
        let Some((_, text)) = self.text(cx) else {
            self.open = None;
            return;
        };
        let is_known = self.open.as_ref().is_some_and(|own| own.0 == text);
        if is_known || self.answer.is_none() || !is_step(&self.path) {
            return;
        }
        let action = json!({"text": text});
        let hear = move |own: &mut Self, answer: Result<Answer, String>, _: &mut Context<Self>| {
            // A text with a mistake can take none. The list below it says so.
            let open = match answer.map(|own| own.joints) {
                Ok(Joints::Open(open)) => open,
                _ => Vec::new(),
            };
            own.open = Some((text, open));
        };
        self.opening = self.ask(self.source(), "open", action, hear, cx);
    }

    fn joints(&self) -> &[Joint] {
        match self.answer.as_deref().map(|own| &own.joints) {
            Some(Joints::All(own)) => own,
            _ => &[],
        }
    }

    /// The proposals that nobody has decided about, by their numbers. Without a
    /// text, these are all.
    fn offered(&self) -> Vec<usize> {
        let is_open = |own: &usize| self.open.as_ref().is_none_or(|open| open.1.contains(own));
        let all = 0..self.joints().len();
        all.filter(|own| is_open(own) && !self.refused.contains(own)).collect()
    }

    /// The files that go with the one that is shown: data of glTF.
    fn alone(&self) -> Shapes {
        let mut own = Shapes::default();
        for (path, shape) in self.shapes.iter() {
            if path == self.path || end(&self.path) == "gltf" && end(path) == "bin" {
                own.insert(path.to_owned(), shape.clone());
            }
        }
        own
    }

    /// Writes the mechanism: into a new model, or into a file of the present one.
    fn write(&mut self, adds: bool, cx: &mut Context<Self>) {
        let has = self.document.read(cx).shapes();
        if adds && let Some(path) = has.differs(&self.alone()) {
            let text = format!(
                "The model has another file with the name {path}, which would change with this. \
                 Compare them, or give this one another name"
            );
            self.wrong = Some(text.into());
            cx.notify();
            return;
        }
        let action = json!({"path": self.path, "matter": self.matter(cx)});
        let hear = move |own: &mut Self, answer: Result<Answer, String>, cx: &mut Context<Self>| {
            own.doing = None;
            let answer = match answer {
                Ok(answer) => answer,
                Err(why) => {
                    own.wrong = Some(why.into());
                    return;
                }
            };
            own.wrong = None;
            let shapes = own.alone();
            if adds {
                let all = own.document.read(cx).shapes().with(&shapes);
                own.give(None, String::new(), answer.text, all, cx);
            } else {
                let work = Work { shapes, saved: false, ..Work::one(&answer.text, "", &[]) };
                cx.emit(Wish::Open(Box::new(work)));
            }
        };
        self.doing = Some(self.ask(self.source(), "write", action, hear, cx));
        cx.notify();
    }

    /// Puts a text into the document, if that is not too large.
    fn give(
        &mut self,
        number: Option<usize>,
        old: String,
        new: String,
        shapes: Shapes,
        cx: &mut Context<Self>,
    ) {
        if shapes.size() > crate::document::LARGEST {
            self.wrong = Some(crate::work::too_large(&shapes).into());
            return;
        }
        self.document.update(cx, |own, cx| own.take(number, old, new, shapes, cx));
    }

    /// The body that stands still: the chosen one, or the largest. This is only a
    /// guess, which the list shows, but without one nobody could say of two bodies
    /// which one hangs on the other.
    fn still(&self) -> Option<&str> {
        let size = |own: &&answers::Part| own.volume.unwrap_or_default();
        let parts = self.answer.as_ref().map(|own| own.parts.iter());
        let largest = parts?.max_by(|a, b| size(a).total_cmp(&size(b)))?.bodies.first();
        self.base.as_ref().or(largest).map(String::as_str)
    }

    /// Accepts joints: some of the proposals, all that are clear, or one between
    /// the two chosen places.
    fn accept(&mut self, mut action: Value, cx: &mut Context<Self>) {
        let Some((number, old)) = self.text(cx) else { return };
        action["text"] = json!(old);
        if let Some(base) = self.still() {
            action["base"] = json!(base);
        }
        let hear = move |own: &mut Self, answer: Result<Answer, String>, cx: &mut Context<Self>| {
            own.doing = None;
            match answer {
                Ok(answer) => {
                    if let Some(first) = answer.messages.first() {
                        cx.emit(Wish::Say(first.text.clone().into()));
                    }
                    (own.place, own.first, own.looked) = (None, None, None);
                    let shapes = own.document.read(cx).shapes().clone();
                    own.give(Some(number), old, answer.text, shapes, cx);
                }
                Err(why) => cx.emit(Wish::Say(why.into())),
            }
        };
        self.doing = Some(self.ask(self.source(), "accept", action, hear, cx));
        cx.notify();
    }

    fn accept_one(&mut self, joint: usize, cx: &mut Context<Self>) {
        let mut own = json!({"joint": joint});
        if let Some(kind) = self.kinds.get(&joint) {
            own["kind"] = json!(kind);
        }
        self.accept(json!({"joints": [own]}), cx);
    }

    /// Joins the two chosen places.
    fn join(&mut self, cx: &mut Context<Self>) {
        let side = |own: &Place| {
            let Spot { feature, near, radius, .. } = own.spot()?.clone();
            Some(Side { body: own.body, feature, near, radius })
        };
        let sides = [&self.first, &self.place].map(|own| own.as_ref().and_then(side));
        if let [Some(first), Some(second)] = sides {
            let place = json!({"kind": KINDS[self.kind], "sides": [first, second]});
            self.accept(json!({"places": [place]}), cx);
        }
    }

    /// The files of the model for which the shown one can be a newer state.
    fn older(&self, cx: &Context<Self>) -> Vec<String> {
        if self.is_own {
            return Vec::new();
        }
        let document = self.document.read(cx);
        let is_like = |own: &&str| is_step(own) == is_step(&self.path);
        let all = document.shapes().parts().filter(is_like);
        all.filter(|own| document.naming(own).is_some()).map(str::to_owned).collect()
    }

    /// Asks what the shown file changes if it comes in the place of another one.
    fn compare(&mut self, path: String, cx: &mut Context<Self>) {
        let document = self.document.read(cx);
        let Some(number) = document.naming(&path) else { return };
        let old = document.files()[number].text.clone();
        let mut shapes = document.shapes().with(&self.alone());
        if let Some(new) = self.shapes.get(&self.path) {
            if path != self.path && document.shapes().get(&self.path).is_none() {
                shapes.remove(&self.path);
            }
            shapes.insert(path.clone(), new.clone());
        }
        let action = json!({"text": old, "matter": self.matter(cx)});
        let source = (path.clone(), shapes.clone());
        let hear = move |own: &mut Self, answer: Result<Answer, String>, _: &mut Context<Self>| {
            own.doing = None;
            match answer {
                Ok(answer) => {
                    let mut changes: Vec<String> =
                        answer.changes.into_iter().map(|own| own.text).collect();
                    changes.extend(answer.messages.into_iter().map(|own| own.text));
                    let new = answer.text;
                    own.wrong = None;
                    own.newer = Some(Newer { path, shapes, number, old, new, changes });
                }
                Err(why) => own.wrong = Some(why.into()),
            }
        };
        self.doing = Some(self.ask(source, "update", action, hear, cx));
        cx.notify();
    }

    /// Takes the newer file and the text that belongs to it.
    fn update(&mut self, cx: &mut Context<Self>) {
        let Some(Newer { path, shapes, number, old, new, .. }) = self.newer.take() else { return };
        // The view goes on with it under the name that the text has for it.
        self.path = path;
        self.shapes = shapes.clone();
        self.give(Some(number), old, new, shapes, cx);
        cx.notify();
    }

    /// Takes a file away that no text names.
    fn remove(&mut self, cx: &mut Context<Self>) {
        let gone = self.alone();
        let mut shapes = self.document.read(cx).shapes().clone();
        gone.iter().for_each(|own| shapes.remove(own.0));
        self.document.update(cx, |own, cx| own.set_shapes(shapes, cx));
        cx.emit(Wish::Say(format!("The model has {} no longer", gone.names()).into()));
        self.close(cx);
    }

    /// The bodies of a joint among those that are seen.
    fn bodies_of(&self, joint: &Joint) -> Vec<usize> {
        let Some(answer) = &self.answer else { return Vec::new() };
        let is_one = |own: &answers::Body| joint.bodies.contains(&own.name);
        answer.bodies.iter().enumerate().filter(|own| is_one(own.1)).map(|own| own.0).collect()
    }

    /// Draws a frame: its axes x, y and z in red, green and blue.
    fn frame(&self, eye: &Eye, spot: &Spot, window: &mut Window, cx: &mut Context<Self>) {
        let (_, width, _) = self.stage.room();
        let from = single(spot.position);
        let long = eye.width(from, ARM / width.max(1.0));
        let Some(start) = self.stage.place(eye, from) else { return };
        let inks: [u32; 3] = if cx.theme().is_dark() {
            [0x00ff_6b6b, 0x005f_d068, 0x0074_a9ff]
        } else {
            [0x00c9_2a2a, 0x002b_8a3e, 0x001c_5fd6]
        };
        for ((axis, ink), name) in spot.axes.iter().zip(inks).zip(["x", "y", "z"]) {
            let ink = Hsla::from(gpui::rgb(ink));
            let end = plus(from, single(*axis), long);
            let Some(end) = self.stage.place(eye, end) else { continue };
            paint::line(&[start, end], 2.5, ink, window);
            let way = end - start;
            let (x, y): (f32, f32) = (way.x.into(), way.y.into());
            // A name of an axis that points at the eye would stand on the others.
            if x.hypot(y) > 12.0 {
                paint::label(name, end + way * 0.2, paint::Place::Middle, 12.0, ink, window, cx);
            }
        }
        let ink = cx.theme().foreground;
        paint::dot(start, 3.0, ink, window);
    }
}

impl Staged for PartsView {
    fn stage(&mut self) -> &mut Stage {
        &mut self.stage
    }

    fn picture(&mut self, bounds: Bounds<Pixels>, window: &mut Window) -> Option<Arc<RenderImage>> {
        let scene = self.scene.clone()?;
        let mut lit = Vec::new();
        for own in [&self.place, &self.first].into_iter().flatten() {
            let is_face = own.spot().is_some_and(|own| ["face", "axis"].contains(&&*own.feature));
            if is_face {
                lit.push(Lit { body: own.body, triangles: own.face, color: [1.0, 0.62, 0.1] });
            }
        }
        if let Some(joint) = self.looked.and_then(|own| self.joints().get(own)) {
            let colors = [[0.35, 0.6, 0.95], [0.95, 0.68, 0.3]];
            let bodies = self.bodies_of(joint).into_iter().zip(colors);
            lit.extend(bodies.map(|(body, color)| Lit { body, triangles: (0, u32::MAX), color }));
        }
        self.stage.picture(&scene, (0.0, None), lit, bounds, window)
    }

    fn over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let eye = self.stage.eye([0.0; 3]);
        if let Some(joint) = self.looked.and_then(|own| self.joints().get(own)) {
            let (at, axis) = (single(joint.position), single(joint.axis));
            let far = 0.3 * self.stage.size;
            let ends = [plus(at, axis, -far), plus(at, axis, far)];
            if let [Some(from), Some(to)] = ends.map(|own| self.stage.place(&eye, own)) {
                let ink = cx.theme().foreground;
                paint::line(&[from, to], 2.0, ink, window);
            }
        }
        for own in [self.first.clone(), self.place.clone()].into_iter().flatten() {
            if let Some(spot) = own.spot() {
                self.frame(&eye, spot, window, cx);
            }
        }
    }

    fn clicked(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(scene) = self.scene.clone() else { return };
        let eye = self.stage.eye([0.0; 3]);
        let (from, to) = eye.look(self.stage.at(at));
        self.place = None;
        cx.notify();
        let Some(hit) = scene.hit(0.0, from, to) else {
            self.asking = Task::ready(());
            return;
        };
        let (_, width, _) = self.stage.room();
        // On a surface that is seen from its side, something near is farther away.
        let long = dot(to, to).sqrt();
        let within = f64::from(eye.width(hit.place, REACH / width.max(1.0)) * long);
        let face = scene.bodies[hit.body].face(hit.triangle);
        let near = hit.place.map(f64::from);
        let action = json!({"body": hit.body, "near": near, "within": within});
        let hear = move |own: &mut Self, answer: Result<Answer, String>, cx: &mut Context<Self>| {
            match answer {
                Ok(Answer { spots, .. }) if spots.is_empty() => {
                    cx.emit(Wish::Say("Nothing there gives a frame. Try a place beside it".into()));
                }
                Ok(Answer { spots, .. }) => {
                    let spot = meant(&spots, within);
                    own.place = Some(Place { body: hit.body, face, spots, spot });
                }
                Err(why) => cx.emit(Wish::Say(why.into())),
            }
        };
        self.asking = self.ask(self.source(), "spots", action, hear, cx);
    }
}

/// The colour behind the bodies, as the stage wants it.
fn ground(cx: &Context<PartsView>) -> [f32; 3] {
    let own = Rgba::from(cx.theme().background);
    [own.r, own.g, own.b]
}

/// The width of the list beside the stage.
const SIDE: Pixels = px(330.0);

#[cfg(test)]
mod tests;
