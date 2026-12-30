//! Mechanisms in motion.
//!
//! [`Scene`] is what the engine says: triangles of bodies, and their places at
//! up to 3000 moments. [`solid`] makes a picture of it with light and depth, and
//! [`Stage`] is where one sees it and turns it with the mouse.
//! [`MotionView`] shows that picture with the buttons for the time. It has the
//! time of the bodies; the curves beside it show the same one.

mod scene;
mod solid;
mod stage;
mod water;

pub use scene::{Scene, Vector, dot, plus};
pub use solid::{Camera, Eye, Lit};
pub use stage::{Stage, Staged, element};

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, Bounds, Context, Entity, EventEmitter, Pixels, Render, RenderImage, Rgba,
    SharedString, Subscription, Window, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::slider::{Slider, SliderEvent, SliderState};
use gpui_component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;

use crate::results::number;

/// The time of the bodies is another one.
pub struct Moved;

/// How many times faster than the clock the bodies can move.
const SPEEDS: [f64; 13] = [1e-4, 1e-3, 0.01, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 100.0, 1e3, 1e4];
/// The steps of the slider. Its numbers are too coarse for the time itself.
const STEPS: f32 = 10_000.0;

/// The view with its buttons.
pub struct MotionView {
    /// What is shown, or why there is nothing. Until it arrives there is neither.
    scene: Option<Result<Rc<Scene>, SharedString>>,
    time: f64,
    playing: bool,
    speed: f64,
    /// The body that stays in the middle.
    follow: Option<usize>,
    /// The camera as nobody has moved it yet.
    fitted: Camera,
    slider: Entity<SliderState>,
    stage: Stage,
    _heard: Subscription,
}

impl EventEmitter<Moved> for MotionView {}

/// The speed at which a motion takes neither too short nor too long: the real
/// one if possible.
fn good(long: f64) -> f64 {
    let is_good = |own: &f64| (1.5..=90.0).contains(&(long / own));
    if is_good(&1.0) || long <= 0.0 {
        return 1.0;
    }
    let slowest = if long > 90.0 { SPEEDS[SPEEDS.len() - 1] } else { SPEEDS[0] };
    SPEEDS.into_iter().find(is_good).unwrap_or(slowest)
}

impl MotionView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let slider = cx.new(|_| SliderState::new().min(0.0).max(STEPS).step(1.0));
        let heard = cx.subscribe(&slider, |own, _, event, cx| {
            if let SliderEvent::Change(value) = event {
                let (from, to) = own.ends();
                own.playing = false;
                own.go(from + f64::from(value.start() / STEPS) * (to - from), cx);
            }
        });
        Self {
            scene: None,
            time: 0.0,
            playing: false,
            speed: 1.0,
            follow: None,
            fitted: Camera::around([0.0; 3], 1.0),
            slider,
            stage: Stage::default(),
            _heard: heard,
        }
    }

    /// Shows the motion of another run. If it has the same bodies, everybody
    /// sees them from where they were.
    pub fn set(&mut self, new: Option<Result<Rc<Scene>, SharedString>>, cx: &mut Context<Self>) {
        let was_live = self.there().is_some_and(|own| own.is_live());
        let is_same = match (&self.scene, &new) {
            (Some(Ok(own)), Some(Ok(new))) => {
                if Rc::ptr_eq(own, new) {
                    return;
                }
                let names = |own: &Scene| own.bodies.iter().map(|own| own.name.clone()).collect();
                let (own, new): (Vec<_>, Vec<_>) = (names(own), names(new));
                own == new
            }
            // The next scene may be another one of these bodies.
            (Some(Ok(_)), None) => {
                self.playing = false;
                return;
            }
            _ => false,
        };
        let ends = self.ends();
        self.scene = new;
        self.stage.forget();
        if let Some(Ok(own)) = &self.scene {
            let (middle, mut size) = own.room();
            if own.len() == 0 {
                // The first places are on their way, and the camera waits for them.
                size = if is_same { self.stage.size } else { 0.0 };
            }
            self.stage.size = size;
            if !is_same {
                self.follow = None;
            }
            // Bodies can go farther than they were when the run began.
            if !is_same || was_live && self.is_fitted() {
                self.fitted = Camera::around(middle, size);
                self.stage.camera = self.fitted;
            }
            let (from, to) = own.ends();
            if !is_same || ends != (from, to) {
                self.speed = good(to - from);
            }
            self.time = if is_same { self.time.clamp(from, to) } else { from };
        }
        cx.emit(Moved);
        cx.notify();
    }

    /// Whether nobody has moved the camera, so that it can go back by itself.
    fn is_fitted(&self) -> bool {
        self.follow.is_none() && self.stage.camera == self.fitted
    }

    /// Goes to the last moment of a run that goes on.
    pub fn follow_run(&mut self, cx: &mut Context<Self>) {
        /// To look at the whole film takes too long for each picture.
        const SELDOM: usize = 16;
        let Some(scene) = self.there().cloned() else { return };
        let count = scene.len();
        if count == 1 || count.is_multiple_of(SELDOM) {
            let (middle, size) = scene.room();
            if size > 1.1 * self.stage.size && (self.is_fitted() || self.stage.size == 0.0) {
                self.stage.size = size;
                self.fitted = Camera::around(middle, size);
                self.stage.camera = self.fitted;
            }
        }
        self.time = scene.ends().1;
        // The same moment can have other places after a change.
        self.stage.forget();
        cx.emit(Moved);
        cx.notify();
    }

    /// The time at which the bodies are shown.
    pub fn time(&self) -> f64 {
        self.time
    }

    fn there(&self) -> Option<&Rc<Scene>> {
        self.scene.as_ref()?.as_ref().ok()
    }

    fn ends(&self) -> (f64, f64) {
        self.there().map_or_default(|own| own.ends())
    }

    /// Shows the bodies at a time.
    pub fn go(&mut self, time: f64, cx: &mut Context<Self>) {
        let (from, to) = self.ends();
        let time = time.clamp(from, to);
        // A run that goes on shows where it is.
        if self.time != time && !self.there().is_some_and(|own| own.is_live()) {
            self.time = time;
            cx.emit(Moved);
            cx.notify();
        }
    }

    pub fn play(&mut self, wanted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (from, to) = self.ends();
        if wanted && self.time >= to {
            self.go(from, cx);
        }
        let begins = wanted && to > from && !self.playing;
        self.playing = wanted && to > from;
        if begins {
            Self::wait(window, cx);
        }
        cx.notify();
    }

    /// Moves the bodies on with the next picture of the window.
    fn wait(window: &mut Window, cx: &mut Context<Self>) {
        let (view, before) = (cx.weak_entity(), cx.background_executor().now());
        window.on_next_frame(move |window, cx| {
            let passed = cx.background_executor().now() - before;
            let _ = view.update(cx, |own, cx| {
                if own.playing {
                    Self::wait(window, cx);
                    own.go(own.time + passed.as_secs_f64() * own.speed, cx);
                    own.playing = own.time < own.ends().1;
                }
            });
        });
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        if let Some(own) = self.there() {
            let (middle, size) = own.room();
            // A body that is followed is itself in the middle.
            let middle = if self.follow.is_some() { [0.0; 3] } else { middle };
            self.stage.camera = Camera::around(middle, size);
            self.stage.size = size;
            self.fitted = self.stage.camera;
            cx.notify();
        }
    }

    fn speeds(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (view, now) = (cx.weak_entity(), self.speed);
        Button::new("speed")
            .small()
            .label(format!("{} x", number(now)))
            .dropdown_caret(true)
            .tooltip("How fast the bodies move, beside the real time")
            .dropdown_menu(move |menu, _, _| {
                SPEEDS.into_iter().fold(menu, |menu, speed| {
                    let view = view.clone();
                    let item = PopupMenuItem::new(format!("{} x", number(speed)));
                    menu.item(item.checked(speed == now).on_click(move |_, _, cx| {
                        let _ = view.update(cx, |own, cx| {
                            own.speed = speed;
                            cx.notify();
                        });
                    }))
                })
            })
    }

    fn follows(&self, scene: &Scene, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let bodies = scene.bodies.iter().enumerate().filter(|(_, own)| own.radius > 0.0);
        let bodies: Vec<_> = bodies.map(|(place, own)| (place, own.name.clone())).collect();
        let (view, now) = (cx.weak_entity(), self.follow);
        let name = now.and_then(|own| scene.bodies.get(own)).map(|own| own.name.clone());
        Button::new("follow")
            .small()
            .label(name.map_or_else(|| "Follow nothing".to_owned(), |own| format!("Follow {own}")))
            .dropdown_caret(true)
            .tooltip("The body that stays in the middle")
            .dropdown_menu(move |menu, _, _| {
                let item = |name: String, body: Option<usize>| {
                    let view = view.clone();
                    PopupMenuItem::new(name).checked(body == now).on_click(move |_, _, cx| {
                        let _ = view.update(cx, |own, cx| {
                            own.follow = body;
                            own.reset(cx);
                        });
                    })
                };
                let menu =
                    menu.scrollable(true).max_h(px(300.0)).item(item("nothing".into(), None));
                bodies
                    .iter()
                    .fold(menu, |menu, (body, name)| menu.item(item(name.clone(), Some(*body))))
            })
    }

    fn buttons(&self, scene: &Scene, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let playing = self.playing;
        let (from, to) = scene.ends();
        let live = scene.is_live();
        h_flex()
            .flex_none()
            .w_full()
            .px_3()
            .py_1()
            .gap_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .when(live, |own| {
                let text = "Where the run is now. You can go back in time when it has ended.";
                let text = div().text_sm().text_color(cx.theme().muted_foreground).child(text);
                own.child(div().flex_1().min_w_0().truncate().child(text))
            })
            .when(!live, |own| {
                own.child(
                    Button::new("play")
                        .small()
                        .icon(if playing { IconName::Pause } else { IconName::Play })
                        .accessibility_label(if playing { "Pause" } else { "Play" })
                        .tooltip(if playing { "Pause" } else { "Play" })
                        .on_click(
                            cx.listener(move |own, _, window, cx| own.play(!playing, window, cx)),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(40.0))
                        .px_2()
                        .child(Slider::new(&self.slider).accessibility_label("Time")),
                )
            })
            .child(
                div()
                    .w(px(84.0))
                    .flex_none()
                    .text_sm()
                    .text_right()
                    .child(format!("{} s", crate::results::clock(self.time, to - from))),
            )
            .when(!live, |own| own.child(self.speeds(cx)))
            .when(scene.sea.is_some(), |own| {
                let shown = self.stage.sea;
                own.child(
                    Button::new("sea")
                        .small()
                        .label("Sea")
                        .selected(shown)
                        .tooltip(if shown { "Hide the water" } else { "Show the water" })
                        .on_click(cx.listener(|own, _, _, cx| {
                            own.stage.sea = !own.stage.sea;
                            cx.notify();
                        })),
                )
            })
            .child(self.follows(scene, cx))
            .child(
                Button::new("reset")
                    .ghost()
                    .small()
                    .icon(IconName::Maximize)
                    .accessibility_label("Reset the view")
                    .tooltip("Show everything from the first side again")
                    .on_click(cx.listener(|own, _, _, cx| own.reset(cx))),
            )
    }
}

impl Staged for MotionView {
    fn stage(&mut self) -> &mut Stage {
        &mut self.stage
    }

    fn picture(&mut self, bounds: Bounds<Pixels>, window: &mut Window) -> Option<Arc<RenderImage>> {
        let scene = self.there()?.clone();
        self.stage.moves = self.playing || scene.is_live();
        self.stage.picture(&scene, (self.time, self.follow), Vec::new(), bounds, window)
    }
}

impl Render for MotionView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let ground = Rgba::from(theme.background);
        let ground = [ground.r, ground.g, ground.b];
        let soft = theme.muted_foreground;
        let content: AnyElement = match self.scene.clone() {
            None => {
                let text = div().p_4().text_color(soft).child("The bodies are on their way.");
                return v_flex().size_full().child(text);
            }
            Some(Err(why)) => div().p_4().text_color(soft).child(why).into_any_element(),
            Some(Ok(scene)) => {
                self.stage.ground = ground;
                let (from, to) = scene.ends();
                #[expect(clippy::cast_possible_truncation, reason = "a place on the slider")]
                let part = ((self.time - from) / (to - from).max(f64::MIN_POSITIVE)) as f32 * STEPS;
                if (self.slider.read(cx).value().start() - part).abs() >= 1.0 {
                    self.slider.update(cx, |own, cx| own.set_value(part.round(), window, cx));
                }
                v_flex()
                    .size_full()
                    .child(stage::element(self, cx))
                    .child(self.buttons(&scene, cx))
                    .into_any_element()
            }
        };
        v_flex().size_full().text_sm().child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_motion_is_shown_in_a_time_that_somebody_can_watch() {
        assert_eq!([5.0, 0.02, 3600.0, 1e9, 0.0].map(good), [1.0, 1e-3, 100.0, 1e4, 1.0]);
    }
}
