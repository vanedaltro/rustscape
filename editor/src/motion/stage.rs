//! The place in the window where bodies are seen: its camera, what the mouse
//! does with it, and its last picture.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, Context, Corners, CursorStyle, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Render, RenderImage, ScrollDelta, ScrollEvent, Window, canvas,
    div, prelude::*, px,
};
use rustscape_canvas::Canvas;

use super::scene::{Scene, Vector};
use super::solid::{self, Camera, Eye, Lit};
use super::water;

/// The most points that a picture is computed from.
const POINTS: usize = 2_500_000;
/// How far the mouse goes for a turn by one radian.
const TURN: f32 = 150.0;
/// How far the mouse may go between press and release for a click.
const STILL: f32 = 3.0;

/// What a picture depends on, beside the bodies.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    time: f64,
    camera: Camera,
    follow: Option<usize>,
    lit: Vec<Lit>,
    width: usize,
    height: usize,
    ground: [f32; 3],
    fine: usize,
    sea: bool,
}

/// The camera with the last picture.
pub struct Stage {
    pub camera: Camera,
    /// The size of everything that can be seen.
    pub size: f32,
    /// The colour behind the bodies.
    pub ground: [f32; 3],
    /// Whether the water can be seen, if there is any.
    pub sea: bool,
    /// Whether pictures follow each other. Those with water, which fills most of them, are
    /// then computed without the points between those of the window, so that the bodies
    /// move as smoothly as without water.
    pub moves: bool,
    /// Where the mouse holds the picture, and how far it has gone with it.
    hand: Option<(Point<Pixels>, f32)>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The last picture. The window is drawn more often than anything changes.
    drawn: Option<(Look, Arc<RenderImage>)>,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            camera: Camera::around([0.0; 3], 1.0),
            size: 1.0,
            ground: [0.0; 3],
            sea: true,
            moves: false,
            hand: None,
            bounds: Rc::default(),
            drawn: None,
        }
    }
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

impl Stage {
    /// Forgets the last picture, since the bodies are other ones.
    pub fn forget(&mut self) {
        self.drawn = None;
    }

    /// The middle of the stage and its width and height, in points of the window.
    pub fn room(&self) -> (Point<Pixels>, f32, f32) {
        let own = self.bounds.get();
        (own.center(), own.size.width.into(), own.size.height.into())
    }

    /// How the stage is seen now. `centre` is what the camera looks around, if
    /// that is no place of its own.
    pub fn eye(&self, centre: Vector) -> Eye {
        let (_, width, height) = self.room();
        Eye::new(&self.camera, centre, width.max(1.0), height.max(1.0))
    }

    /// Where a place in space is in the window, if it is in front of the eye.
    pub fn place(&self, eye: &Eye, place: Vector) -> Option<Point<Pixels>> {
        let [x, y] = eye.point(place)?;
        let (middle, width, height) = self.room();
        Some(middle + gpui::point(px(x * width / 2.0), px(-y * height / 2.0)))
    }

    /// Where a place of the window is in the picture: from -1 to 1 to the right
    /// and upwards.
    pub fn at(&self, place: Point<Pixels>) -> [f32; 2] {
        let (middle, width, height) = self.room();
        let by = place - middle;
        let (x, y): (f32, f32) = (by.x.into(), by.y.into());
        [2.0 * x / width.max(1.0), -2.0 * y / height.max(1.0)]
    }

    fn press(&mut self, event: &MouseDownEvent) {
        self.hand = Some((event.position, 0.0));
    }

    /// Whether the picture is another one now.
    fn move_to(&mut self, event: &MouseMoveEvent) -> bool {
        let Some((last, far)) = self.hand else { return false };
        if event.pressed_button.is_none() {
            self.hand = None;
            return false;
        }
        let by = event.position - last;
        let (x, y): (f32, f32) = (by.x.into(), by.y.into());
        if event.modifiers.shift || event.pressed_button != Some(MouseButton::Left) {
            let (_, width, height) = self.room();
            let short = width.min(height).max(1.0);
            self.camera.shift(x / short, y / short);
        } else {
            self.camera.turn(x / TURN, y / TURN);
        }
        self.hand = Some((event.position, far + x.abs() + y.abs()));
        true
    }

    /// Lets the picture go. The result is where somebody has clicked, if the
    /// mouse stayed at its place.
    fn release(&mut self, event: &MouseUpEvent) -> Option<Point<Pixels>> {
        let (_, far) = self.hand.take()?;
        (far <= STILL && event.button == MouseButton::Left).then_some(event.position)
    }

    fn scroll(&mut self, event: &ScrollEvent) {
        let by: f32 = match event.delta {
            ScrollDelta::Pixels(by) => by.y.into(),
            ScrollDelta::Lines(by) => by.y * 20.0,
        };
        self.camera.zoom((-by.clamp(-200.0, 200.0) / 500.0).exp(), self.size);
    }

    /// The picture for a place in the window. The old one leaves the memory of
    /// the graphics if there is a new one.
    pub fn picture(
        &mut self,
        scene: &Scene,
        (time, follow): (f64, Option<usize>),
        lit: Vec<Lit>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) -> Option<Arc<RenderImage>> {
        let points = |own: Pixels| {
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "positive")]
            let count = (f32::from(own) * window.scale_factor()).round().max(1.0) as usize;
            count
        };
        let (width, height) = (points(bounds.size.width), points(bounds.size.height));
        let (fine, coarse) = fineness(width * height);
        let sea = self.sea && scene.sea.is_some();
        let fine = if sea && self.moves { 1 } else { fine };
        let look = Look {
            time,
            camera: self.camera,
            follow,
            lit,
            width: (width / coarse).max(1),
            height: (height / coarse).max(1),
            ground: self.ground,
            fine,
            sea,
        };
        if let Some((_, image)) = self.drawn.as_ref().filter(|own| own.0 == look) {
            return Some(image.clone());
        }
        let mut canvas = Canvas::new(look.width * fine, look.height * fine, self.ground);
        let eye = solid::draw(scene, time, &self.camera, follow, self.size, &look.lit, &mut canvas);
        if sea {
            water::draw(scene, time, &eye, &self.camera, &mut canvas);
        }
        let (wide, high) = (u32::try_from(look.width).ok()?, u32::try_from(look.height).ok()?);
        let picture = image::RgbaImage::from_raw(wide, high, canvas.bytes(fine))?;
        let new = Arc::new(RenderImage::new(vec![image::Frame::new(picture)]));
        if let Some((_, old)) = self.drawn.replace((look, new.clone())) {
            let _ = window.drop_image(old);
        }
        Some(new)
    }
}

/// A view with a stage.
pub trait Staged: Render + Sized {
    fn stage(&mut self) -> &mut Stage;

    /// The picture as it is now, if there is something to see.
    fn picture(&mut self, bounds: Bounds<Pixels>, window: &mut Window) -> Option<Arc<RenderImage>>;

    /// Draws what lies over the picture.
    fn over(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    /// Somebody has clicked here.
    fn clicked(&mut self, _: Point<Pixels>, _: &mut Context<Self>) {}
}

/// The stage of a view as an element of its window.
pub fn element<V: Staged>(own: &mut V, cx: &mut Context<V>) -> impl IntoElement + use<V> {
    let view = cx.entity();
    let (bounds, holds) = (own.stage().bounds.clone(), own.stage().hand.is_some());
    let drawing = canvas(
        move |own, _, _| bounds.set(own),
        move |own, (), window, cx: &mut App| {
            if let Some(image) = view.update(cx, |view, _| view.picture(own, window)) {
                let _ = window.paint_image(own, own, Corners::default(), image, 0, false);
                view.update(cx, |view, cx| view.over(window, cx));
            }
        },
    )
    .size_full();
    let hold = |own: &mut V, event: &MouseDownEvent, _: &mut Window, _: &mut Context<V>| {
        own.stage().press(event);
    };
    div()
        .id("stage")
        .debug_selector(|| "stage".to_owned())
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_hidden()
        .cursor(if holds { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
        .on_mouse_down(MouseButton::Left, cx.listener(hold))
        .on_mouse_down(MouseButton::Middle, cx.listener(hold))
        .on_mouse_down(MouseButton::Right, cx.listener(hold))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|own, event, _, cx| {
                if let Some(at) = own.stage().release(event) {
                    own.clicked(at, cx);
                }
            }),
        )
        .on_mouse_move(cx.listener(|own, event, _, cx| {
            if own.stage().move_to(event) {
                cx.notify();
            }
        }))
        .on_scroll(cx.listener(|own, event, _, cx| {
            own.stage().scroll(event);
            cx.stop_propagation();
            cx.notify();
        }))
        .child(drawing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_pictures_have_fewer_points() {
        assert_eq!([400_000, 2_000_000, 9_000_000].map(fineness), [(2, 1), (1, 1), (1, 2)]);
    }
}
