//! The designs for two goals as points of a picture.

use gpui::{
    Bounds, Context, IntoElement, MouseButton, Pixels, Point, canvas, div, point, prelude::*, px,
};
use gpui_component::ActiveTheme as _;

use super::DesignView;
use super::answer::{Answer, title};
use crate::paint::{self, Place, label};
use crate::results::{clock as precise, range, ticks};

/// How far from a point a click still means it.
const REACH: f32 = 14.0;

/// Where the points are, as parts of the width and the height from the lower left.
struct Scales {
    x: (f64, f64),
    y: (f64, f64),
}

impl Scales {
    fn new(points: &[(f64, f64)]) -> Option<Self> {
        let of = |own: fn(&(f64, f64)) -> f64| range(&points.iter().map(own).collect::<Vec<_>>());
        Some(Self { x: of(|own| own.0)?, y: of(|own| own.1)? })
    }

    #[expect(clippy::cast_possible_truncation, reason = "pixels")]
    fn place(&self, (x, y): (f64, f64), area: Bounds<Pixels>) -> Point<Pixels> {
        let part = |value: f64, (low, high): (f64, f64)| ((value - low) / (high - low)) as f32;
        point(
            area.left() + area.size.width * part(x, self.x),
            area.bottom() - area.size.height * part(y, self.y),
        )
    }
}

/// The room of the points, without the numbers at the left and below.
fn inner(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let upper = bounds.origin + point(px(58.0), px(22.0));
    let lower = bounds.bottom_right() - point(px(16.0), px(36.0));
    Bounds::from_corners(
        upper,
        point(lower.x.max(upper.x + px(1.0)), lower.y.max(upper.y + px(1.0))),
    )
}

/// The designs that have both goals, by their numbers.
fn points(answer: &Answer) -> Vec<(usize, (f64, f64))> {
    let all = answer.designs.iter().enumerate().filter_map(|(number, own)| match &own.goals[..] {
        [x, y] => Some((number, (x.value?, y.value?))),
        _ => None,
    });
    all.collect()
}

impl DesignView {
    /// The curve of compromises. A click on a point shows that design.
    pub(super) fn compromises(
        &self,
        answer: &Answer,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let all = points(answer);
        let scales = Scales::new(&all.iter().map(|own| own.1).collect::<Vec<_>>())?;
        let goals = &answer.designs.first()?.goals;
        let titles = [title(&goals[0].goal, &goals[0].unit), title(&goals[1].goal, &goals[1].unit)];
        let theme = cx.theme();
        let (grid, soft, ink) = (theme.border, theme.muted_foreground, crate::theme::series(0, cx));
        let (line, ground) = (theme.foreground, theme.background);
        let (chosen, bounds) = (self.design, self.bounds.clone());
        let drawing = canvas(
            move |own, _, _| bounds.set(own),
            move |bounds, (), window, cx| {
                let area = inner(bounds);
                let (x, y) = (scales.x, scales.y);
                for own in ticks(x.0, x.1, f64::from(area.size.width) / 90.0) {
                    let at = scales.place((own, y.0), area);
                    paint::line(&[at, point(at.x, area.top())], 1.0, grid, window);
                    let place = at + point(px(0.0), px(10.0));
                    let text = precise(own, x.1 - x.0);
                    label(&text, place, Place::Middle, 11.0, soft, window, cx);
                }
                for own in ticks(y.0, y.1, f64::from(area.size.height) / 32.0) {
                    let at = scales.place((x.0, own), area);
                    paint::line(&[at, point(area.right(), at.y)], 1.0, grid, window);
                    let text = precise(own, y.1 - y.0);
                    label(
                        &text,
                        at - point(px(6.0), px(0.0)),
                        Place::Right,
                        11.0,
                        soft,
                        window,
                        cx,
                    );
                }
                let [below, above] = &titles;
                let place = bounds.origin + point(px(4.0), px(9.0));
                label(above, place, Place::Left, 11.0, line, window, cx);
                let place = point(area.right(), bounds.bottom() - px(8.0));
                label(below, place, Place::Right, 11.0, line, window, cx);
                // Between two designs nothing was computed, so there is no line.
                for (number, own) in &all {
                    let at = scales.place(*own, area);
                    if *number == chosen {
                        paint::dot(at, 8.0, line, window);
                        paint::dot(at, 6.0, ground, window);
                    }
                    paint::dot(at, 4.0, ink, window);
                }
            },
        )
        .size_full();
        let own = div()
            .id("compromises")
            .w_full()
            .h(px(220.0))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|own, event: &gpui::MouseDownEvent, _, cx| {
                    if let Some(found) = own.near(event.position) {
                        own.design = found;
                        cx.notify();
                    }
                }),
            )
            .child(drawing);
        Some(own.into_any_element())
    }

    /// The design whose point is at a place.
    fn near(&self, at: Point<Pixels>) -> Option<usize> {
        let answer = self.answer()?;
        let all = points(&answer);
        let scales = Scales::new(&all.iter().map(|own| own.1).collect::<Vec<_>>())?;
        let area = inner(self.bounds.get());
        let far = |own: (f64, f64)| {
            let own = scales.place(own, area) - at;
            f32::from(own.x).hypot(f32::from(own.y))
        };
        let all = all.into_iter().map(|(number, own)| (far(own), number));
        all.filter(|own| own.0 <= REACH).min_by(|a, b| a.0.total_cmp(&b.0)).map(|own| own.1)
    }

    /// Where the point of a design is in the window.
    #[cfg(test)]
    pub fn spot(&self, number: usize) -> Point<Pixels> {
        let all = points(&self.answer().unwrap());
        let scales = Scales::new(&all.iter().map(|own| own.1).collect::<Vec<_>>()).unwrap();
        let own = all.iter().find(|own| own.0 == number).unwrap().1;
        scales.place(own, inner(self.bounds.get()))
    }
}
