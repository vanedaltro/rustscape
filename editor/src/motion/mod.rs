//! Mechanisms in motion.
//!
//! [`Scene`] is what the engine says: triangles of bodies, and their places at
//! up to 3000 moments. [`solid`] makes a picture of it with light and depth.
//! [`MotionView`] shows that picture with the buttons for the time. It has the
//! time of the bodies; the curves beside it show the same one.

mod scene;
mod solid;

pub use scene::Scene;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, Corners, CursorStyle, Entity, EventEmitter, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, Render, RenderImage, Rgba, ScrollDelta,
    ScrollEvent, SharedString, Subscription, Window, canvas, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::slider::{Slider, SliderEvent, SliderState};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;

use crate::results::number;
use solid::{Camera, Canvas};

/// The time of the bodies is another one.
pub struct Moved;

/// How many times faster than the clock the bodies can move.
const SPEEDS: [f64; 13] = [1e-4, 1e-3, 0.01, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 100.0, 1e3, 1e4];
/// The most points that a picture is computed from.
const POINTS: usize = 2_500_000;
/// How far the mouse goes for a turn by one radian.
const TURN: f32 = 150.0;
/// The steps of the slider. Its numbers are too coarse for the time itself.
const STEPS: f32 = 10_000.0;

/// What a picture depends on.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    time: f64,
    camera: Camera,
    follow: Option<usize>,
    width: usize,
    height: usize,
    ground: [f32; 3],
}

/// The view with its buttons.
pub struct MotionView {
    /// What is shown, or why there is nothing. Until it arrives there is neither.
    scene: Option<Result<Rc<Scene>, SharedString>>,
    size: f32,
    time: f64,
    playing: bool,
    speed: f64,
    camera: Camera,
    /// The body that stays in the middle.
    follow: Option<usize>,
    /// Where the mouse holds the picture.
    hand: Option<Point<Pixels>>,
    slider: Entity<SliderState>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The colour behind the bodies.
    ground: [f32; 3],
    /// The last picture. The window is drawn more often than the bodies move.
    drawn: Option<(Look, Arc<RenderImage>)>,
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

/// How many points in each direction are computed for one of the window, and
/// how many of the window are left out.
fn fineness(points: usize) -> (usize, usize) {
    if points * 4 <= POINTS {
        return (2, 1);
    }
    let is_enough = |own: &usize| points / (own * own) <= POINTS;
    (1, (1..16).find(is_enough).unwrap_or(16))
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
            size: 1.0,
            time: 0.0,
            playing: false,
            speed: 1.0,
            camera: Camera::around([0.0; 3], 1.0),
            follow: None,
            hand: None,
            slider,
            bounds: Rc::default(),
            ground: [0.0; 3],
            drawn: None,
            _heard: heard,
        }
    }

    /// Shows the motion of another run. If it has the same bodies, everybody
    /// sees them from where they were.
    pub fn set(&mut self, new: Option<Result<Rc<Scene>, SharedString>>, cx: &mut Context<Self>) {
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
        self.drawn = None;
        if let Some(Ok(own)) = &self.scene {
            let (middle, size) = own.room();
            self.size = size;
            if !is_same {
                self.camera = Camera::around(middle, size);
                self.follow = None;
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
        if self.time != time {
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
            self.camera = Camera::around(middle, size);
            cx.notify();
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(last) = self.hand else { return };
        if event.pressed_button.is_none() {
            self.hand = None;
            return;
        }
        let by = event.position - last;
        let (x, y): (f32, f32) = (by.x.into(), by.y.into());
        if event.modifiers.shift || event.pressed_button != Some(MouseButton::Left) {
            let size = self.bounds.get().size;
            let short: f32 = size.width.min(size.height).max(px(1.0)).into();
            self.camera.shift(x / short, y / short);
        } else {
            self.camera.turn(x / TURN, y / TURN);
        }
        self.hand = Some(event.position);
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let by: f32 = match event.delta {
            ScrollDelta::Pixels(by) => by.y.into(),
            ScrollDelta::Lines(by) => by.y * 20.0,
        };
        self.camera.zoom((-by.clamp(-200.0, 200.0) / 500.0).exp(), self.size);
        cx.stop_propagation();
        cx.notify();
    }

    /// The picture for a place in the window. The old one leaves the memory of
    /// the graphics if there is a new one.
    fn picture(&mut self, bounds: Bounds<Pixels>, window: &mut Window) -> Option<Arc<RenderImage>> {
        let scene = self.there()?.clone();
        let points = |own: Pixels| {
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "positive")]
            let count = (f32::from(own) * window.scale_factor()).round().max(1.0) as usize;
            count
        };
        let (width, height) = (points(bounds.size.width), points(bounds.size.height));
        let (fine, coarse) = fineness(width * height);
        let look = Look {
            time: self.time,
            camera: self.camera,
            follow: self.follow,
            width: (width / coarse).max(1),
            height: (height / coarse).max(1),
            ground: self.ground,
        };
        if let Some((_, image)) = self.drawn.as_ref().filter(|own| own.0 == look) {
            return Some(image.clone());
        }
        let mut canvas = Canvas::new(look.width * fine, look.height * fine, self.ground);
        solid::draw(&scene, self.time, &self.camera, self.follow, self.size, &mut canvas);
        let (wide, high) = (u32::try_from(look.width).ok()?, u32::try_from(look.height).ok()?);
        let picture = image::RgbaImage::from_raw(wide, high, canvas.bytes(fine))?;
        let new = Arc::new(RenderImage::new(vec![image::Frame::new(picture)]));
        if let Some((_, old)) = self.drawn.replace((look, new.clone())) {
            let _ = window.drop_image(old);
        }
        Some(new)
    }

    fn stage(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let bounds = self.bounds.clone();
        let view = cx.entity();
        let holds = self.hand.is_some();
        let drawing = canvas(
            move |own, _, _| bounds.set(own),
            move |own, (), window, cx: &mut App| {
                if let Some(image) = view.update(cx, |view, _| view.picture(own, window)) {
                    let _ = window.paint_image(own, own, Corners::default(), image, 0, false);
                }
            },
        )
        .size_full();
        let hold =
            |own: &mut Self, event: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>| {
                own.hand = Some(event.position);
            };
        div()
            .id("stage")
            .flex_1()
            .min_h_0()
            .w_full()
            .cursor(if holds { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
            .on_mouse_down(MouseButton::Left, cx.listener(hold))
            .on_mouse_down(MouseButton::Middle, cx.listener(hold))
            .on_mouse_down(MouseButton::Right, cx.listener(hold))
            .on_mouse_move(cx.listener(|own, event, _, cx| own.mouse_move(event, cx)))
            .on_scroll(cx.listener(|own, event, _, cx| own.scroll(event, cx)))
            .child(drawing)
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
        h_flex()
            .flex_none()
            .w_full()
            .px_3()
            .py_1()
            .gap_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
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
            .child(
                div()
                    .w(px(84.0))
                    .flex_none()
                    .text_sm()
                    .text_right()
                    .child(format!("{} s", crate::results::clock(self.time, to - from))),
            )
            .child(self.speeds(cx))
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
                self.ground = ground;
                let (from, to) = scene.ends();
                #[expect(clippy::cast_possible_truncation, reason = "a place on the slider")]
                let part = ((self.time - from) / (to - from).max(f64::MIN_POSITIVE)) as f32 * STEPS;
                if (self.slider.read(cx).value().start() - part).abs() >= 1.0 {
                    self.slider.update(cx, |own, cx| own.set_value(part.round(), window, cx));
                }
                v_flex()
                    .size_full()
                    .child(self.stage(cx))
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

    #[test]
    fn large_pictures_have_fewer_points() {
        assert_eq!([400_000, 2_000_000, 9_000_000].map(fineness), [(2, 1), (1, 1), (1, 2)]);
    }
}
