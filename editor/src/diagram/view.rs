//! The canvas with the diagram.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, ContentMask, Context, CursorStyle, FocusHandle, Hsla, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, PinchEvent, Pixels,
    Point, Render, ScrollDelta, ScrollEvent, Window, canvas, div, fill, point, prelude::*, px,
    quad, size,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;

use super::camera::Camera;
use super::{Area, Block, Diagram, Field, Item, Side, Spot, symbol};
use crate::paint::{Place, label};
use crate::theme;

/// How near to a wire the mouse has to be, in pixels.
const NEAR: f32 = 6.0;
/// Pixels for a notch of a wheel that has no finer steps.
const NOTCH: f32 = 40.0;

/// What the mouse does while its button is down.
#[derive(Clone, Copy, Debug)]
enum Drag {
    /// Moves the picture; the last place in pixels.
    Pan(Spot),
    /// Moves the selected blocks; the place in the grid that they follow.
    Move(Spot),
}

/// A diagram with what is selected and which part of it is shown.
pub struct DiagramView {
    diagram: Diagram,
    camera: Camera,
    selected: BTreeSet<Item>,
    below: Option<Item>,
    drag: Option<Drag>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Whether the picture follows the size of the canvas, until somebody moves it.
    fitted: bool,
    focus: FocusHandle,
}

impl DiagramView {
    /// Shows a diagram in the middle of the canvas.
    pub fn new(diagram: Diagram, cx: &mut Context<Self>) -> Self {
        Self {
            diagram,
            camera: Camera::default(),
            selected: BTreeSet::new(),
            below: None,
            drag: None,
            bounds: Rc::default(),
            fitted: true,
            focus: cx.focus_handle(),
        }
    }

    /// A place of the window in pixels from the corner of the canvas.
    fn pixels(&self, at: Point<Pixels>) -> Spot {
        let at = at - self.bounds.get().origin;
        (at.x.into(), at.y.into())
    }

    fn size(&self) -> Spot {
        let size = self.bounds.get().size;
        (size.width.into(), size.height.into())
    }

    fn fit(&mut self, cx: &mut Context<Self>) {
        self.fitted = true;
        if let Some(area) = self.diagram.area() {
            self.camera.fit(area, self.size());
        }
        cx.notify();
    }

    fn zoom(&mut self, factor: f32, cx: &mut Context<Self>) {
        let (width, height) = self.size();
        self.fitted = false;
        self.camera.zoom_at((width / 2.0, height / 2.0), factor);
        cx.notify();
    }

    fn hit(&self, at: Spot) -> Option<Item> {
        self.diagram.hit(self.camera.grid(at), NEAR / self.camera.zoom)
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.prevent_default();
        window.focus(&self.focus, cx);
        let at = self.pixels(event.position);
        self.drag = Some(Drag::Pan(at));
        cx.notify();
        if event.button != MouseButton::Left {
            return;
        }
        let more = event.modifiers.shift || event.modifiers.secondary(cx);
        let Some(item) = self.hit(at) else {
            if !more {
                self.selected.clear();
            }
            return;
        };
        if more {
            if !self.selected.remove(&item) {
                self.selected.insert(item);
            }
        } else if !self.selected.contains(&item) {
            self.selected = BTreeSet::from([item]);
        }
        self.drag = matches!(item, Item::Block(_)).then(|| Drag::Move(self.camera.grid(at)));
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let at = self.pixels(event.position);
        // The button may have been let go outside of the window.
        if event.pressed_button.is_none() {
            self.drag = None;
        }
        match self.drag {
            Some(Drag::Pan(from)) => {
                self.fitted = false;
                self.camera.pan_by((at.0 - from.0, at.1 - from.1));
                self.drag = Some(Drag::Pan(at));
            }
            Some(Drag::Move(from)) => {
                let now = self.camera.grid(at);
                let by = ((now.0 - from.0).round(), (now.1 - from.1).round());
                if by == (0.0, 0.0) {
                    return;
                }
                self.fitted = false;
                self.shift(by, cx);
                self.drag = Some(Drag::Move((from.0 + by.0, from.1 + by.1)));
            }
            None => {
                let below = self.hit(at);
                if below == self.below {
                    return;
                }
                self.below = below;
            }
        }
        cx.notify();
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.drag = None;
        cx.notify();
    }

    #[expect(clippy::cast_possible_truncation, reason = "places are small")]
    fn shift(&mut self, by: Spot, cx: &mut Context<Self>) {
        self.diagram.shift(self.selected.iter().copied(), (by.0 as i32, by.1 as i32));
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let step = if event.keystroke.modifiers.shift { 5.0 } else { 1.0 };
        match event.keystroke.key.as_str() {
            "left" => self.shift((-step, 0.0), cx),
            "right" => self.shift((step, 0.0), cx),
            "up" => self.shift((0.0, -step), cx),
            "down" => self.shift((0.0, step), cx),
            "escape" => {
                self.selected.clear();
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let at = self.pixels(event.position);
        let (x, y) = match event.delta {
            ScrollDelta::Pixels(by) => (by.x.into(), by.y.into()),
            ScrollDelta::Lines(by) => (by.x * NOTCH, by.y * NOTCH),
        };
        self.fitted = false;
        if event.modifiers.control || event.modifiers.platform {
            self.camera.zoom_at(at, (f32::clamp(y, -60.0, 60.0) * 0.008).exp());
        } else if event.modifiers.shift && x == 0.0 {
            self.camera.pan_by((y, 0.0));
        } else {
            self.camera.pan_by((x, y));
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn pinch(&mut self, event: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.fitted = false;
        self.camera.zoom_at(self.pixels(event.position), 1.0 + event.delta);
        cx.notify();
    }

    /// What is selected, in words.
    fn about(&self) -> String {
        let blocks = &self.diagram.blocks;
        match self.selected.iter().collect::<Vec<_>>()[..] {
            [] => String::new(),
            [Item::Block(own)] => blocks
                .get(*own)
                .map_or_else(String::new, |own| format!("{}: {}", own.name, own.about)),
            [Item::Wire(own)] => {
                let name = |end: super::End| {
                    let block = blocks.get(end.block)?;
                    Some(format!("{}.{}", block.name, block.ports.get(end.port)?.name))
                };
                let wire = self.diagram.wires.get(*own);
                wire.and_then(|own| Some(format!("{} to {}", name(own.from)?, name(own.to)?)))
                    .unwrap_or_default()
            }
            ref own => format!("{} selected", own.len()),
        }
    }
}

impl Render for DiagramView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picture = Picture {
            diagram: self.diagram.clone(),
            selected: self.selected.clone(),
            below: self.below,
            camera: self.camera,
            inks: Inks::of(cx),
        };
        let (bounds, fitted, weak) = (self.bounds.clone(), self.fitted, cx.weak_entity());
        let drawing = canvas(
            move |own, window, _| {
                if bounds.replace(own).size != own.size && fitted {
                    window.on_next_frame(move |_, cx| {
                        let _ = weak.update(cx, Self::fit);
                    });
                }
            },
            move |own, (), window, cx| {
                window.with_content_mask(Some(ContentMask { bounds: own }), |window| {
                    picture.paint(own, window, cx);
                });
            },
        )
        .size_full();
        let cursor = match (self.drag, self.below) {
            (Some(_), _) => CursorStyle::ClosedHand,
            (None, Some(_)) => CursorStyle::PointingHand,
            (None, None) => CursorStyle::Arrow,
        };
        let stage = div()
            .id("diagram")
            .track_focus(&self.focus)
            .size_full()
            .cursor(cursor)
            .on_any_mouse_down(cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_key_down(cx.listener(Self::key_down))
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(Self::pinch))
            .child(drawing);
        let theme = cx.theme();
        let tool = |id: &'static str, icon, about: &'static str| {
            Button::new(id).ghost().small().icon(icon).tooltip(about)
        };
        let tools = h_flex()
            .absolute()
            .top_2()
            .right_2()
            .p_0p5()
            .rounded(theme.radius)
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .child(
                tool("smaller", IconName::Minus, "Smaller")
                    .on_click(cx.listener(|own, _, _, cx| own.zoom(0.8, cx))),
            )
            .child(
                tool("larger", IconName::Plus, "Larger")
                    .on_click(cx.listener(|own, _, _, cx| own.zoom(1.25, cx))),
            )
            .child(
                tool("fit", IconName::Maximize, "Show everything")
                    .on_click(cx.listener(|own, _, _, cx| own.fit(cx))),
            );
        let note = v_flex().absolute().left_3().bottom_2().text_xs().child(self.about()).child(
            div()
                .text_color(theme.muted_foreground)
                .child("This diagram is an example. It does not follow the text yet."),
        );
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme.background)
            .child(stage)
            .child(note)
            .child(tools)
    }
}

#[derive(Clone, Copy)]
struct Inks {
    line: Hsla,
    soft: Hsla,
    body: Hsla,
    grid: Hsla,
    chosen: Hsla,
    electrical: Hsla,
    rotational: Hsla,
}

impl Inks {
    fn of(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            line: theme.foreground,
            soft: theme.muted_foreground,
            body: theme.popover,
            grid: theme.muted_foreground.opacity(0.6),
            chosen: theme.ring.opacity(0.45),
            electrical: theme::series(0, cx),
            rotational: theme::series(1, cx),
        }
    }

    fn field(&self, field: Field) -> Hsla {
        match field {
            Field::Electrical => self.electrical,
            Field::Rotational => self.rotational,
        }
    }
}

/// All that a drawing needs, since it happens after the view has been left.
struct Picture {
    diagram: Diagram,
    selected: BTreeSet<Item>,
    below: Option<Item>,
    camera: Camera,
    inks: Inks,
}

impl Picture {
    fn at(&self, bounds: Bounds<Pixels>, (x, y): Spot) -> Point<Pixels> {
        let (zoom, pan) = (self.camera.zoom, self.camera.pan);
        bounds.origin + point(px(x * zoom + pan.0), px(y * zoom + pan.1))
    }

    fn area(&self, bounds: Bounds<Pixels>, area: Area) -> Bounds<Pixels> {
        let corners = [(area.left, area.top), (area.right, area.bottom)];
        let [a, b] = corners.map(|own| self.at(bounds, own));
        Bounds::from_corners(a, b)
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        self.grid(bounds, window);
        for (number, wire) in self.diagram.wires.iter().enumerate() {
            let Some((corners, field)) = self.diagram.route(wire) else { continue };
            let item = Item::Wire(number);
            let ink = self.inks.field(field);
            let corners: Vec<_> = corners.into_iter().map(|own| self.at(bounds, own)).collect();
            if self.selected.contains(&item) {
                stroke(&corners, 9.0, self.inks.chosen, window);
            }
            stroke(&corners, if self.below == Some(item) { 3.0 } else { 2.0 }, ink, window);
        }
        for (number, block) in self.diagram.blocks.iter().enumerate() {
            self.block(bounds, block, Item::Block(number), window, cx);
        }
    }

    /// A dot at every second step, or fewer when they would be crowded.
    fn grid(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let mut step = 2.0;
        while step * self.camera.zoom < 18.0 {
            step *= 2.0;
        }
        let size_of = (bounds.size.width.into(), bounds.size.height.into());
        let (from, to) = (self.camera.grid((0.0, 0.0)), self.camera.grid(size_of));
        let mut y = (from.1 / step).ceil() * step;
        while y < to.1 {
            let mut x = (from.0 / step).ceil() * step;
            while x < to.0 {
                // On whole pixels all dots look the same.
                let at = self.at(bounds, (x, y));
                let dot = Bounds::new(point(at.x.round(), at.y.round()), size(px(1.0), px(1.0)));
                window.paint_quad(fill(dot, self.inks.grid));
                x += step;
            }
            y += step;
        }
    }

    fn block(
        &self,
        bounds: Bounds<Pixels>,
        block: &Block,
        item: Item,
        window: &mut Window,
        cx: &mut App,
    ) {
        let zoom = self.camera.zoom;
        let chosen = self.selected.contains(&item);
        let edge = if chosen || self.below == Some(item) { self.inks.line } else { self.inks.soft };
        let area = block.area();
        let place = self.area(bounds, area);
        let wide = px(if chosen { 2.0 } else { 1.0 });
        let round = px(0.4 * zoom);
        if chosen {
            let around = place.dilate(px(4.0));
            window.paint_quad(fill(around, self.inks.chosen).corner_radii(round + px(4.0)));
        }
        window.paint_quad(quad(place, round, self.inks.body, wide, edge, BorderStyle::Solid));
        let half = (area.right - area.left).min(area.bottom - area.top) / 2.0;
        let middle = (f32::midpoint(area.left, area.right), f32::midpoint(area.top, area.bottom));
        for own in symbol::strokes(block.symbol) {
            let on = |(x, y): Spot| self.at(bounds, (middle.0 + x * half, middle.1 + y * half));
            let corners: Vec<_> = own.into_iter().map(on).collect();
            stroke(&corners, (0.13 * zoom).clamp(1.0, 3.0), self.inks.line, window);
        }
        for port in &block.ports {
            let at = self.at(bounds, block.spot(port));
            let half = px((0.32 * zoom).max(2.0));
            let mark = Bounds::new(at - point(half, half), size(half * 2.0, half * 2.0));
            window.paint_quad(fill(mark, self.inks.field(port.field)).corner_radii(px(1.0)));
            // Names of ports would be noise in a small picture.
            if zoom >= 10.0 {
                let out = port.side.out();
                let far = 0.9 * zoom;
                let aside = match port.side {
                    Side::Left => (-far, -0.8 * zoom, Place::Right),
                    Side::Right => (far, -0.8 * zoom, Place::Left),
                    Side::Top | Side::Bottom => (0.7 * zoom, out.1 * far, Place::Left),
                };
                let at = at + point(px(aside.0), px(aside.1));
                label(&port.name, at, aside.2, (0.85 * zoom).min(13.0), self.inks.soft, window, cx);
            }
        }
        if zoom >= 5.0 {
            let (at, side) = if block.is_named_below() {
                ((middle.0, area.bottom + 1.1), Place::Middle)
            } else {
                ((area.left - 0.7, middle.1), Place::Right)
            };
            let letters = (1.05 * zoom).min(16.0);
            label(&block.name, self.at(bounds, at), side, letters, self.inks.line, window, cx);
        }
    }
}

fn stroke(corners: &[Point<Pixels>], wide: f32, ink: Hsla, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(wide));
    for (number, corner) in corners.iter().enumerate() {
        if number == 0 { path.move_to(*corner) } else { path.line_to(*corner) }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}
