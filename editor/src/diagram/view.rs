//! The canvas with the diagram.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, BorderStyle, Bounds, ContentMask, Context, CursorStyle, Entity, FocusHandle, Hsla,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder,
    PinchEvent, Pixels, Point, Render, ScrollDelta, ScrollEvent, Subscription, Window, canvas, div,
    fill, point, prelude::*, px, quad, size,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;

use super::camera::Camera;
use super::{Area, Block, Diagram, Face, Item, Side, Spot, grid, short, symbol};
use crate::document::{Document, News};
use crate::paint::{Place, label};
use crate::theme;

/// How near to a wire the mouse has to be, in pixels.
const NEAR: f32 = 6.0;
/// Pixels for a notch of a wheel that has no finer steps.
const NOTCH: f32 = 40.0;

/// The diagram of a document with what is selected and which part of it is
/// shown. It can only be looked at: it changes when the text does.
pub struct DiagramView {
    document: Entity<Document>,
    diagram: Rc<Diagram>,
    /// The component whose diagram this is, as in [`Document::shown`].
    shown: Option<String>,
    camera: Camera,
    selected: BTreeSet<Item>,
    below: Option<Item>,
    /// The last place of the mouse in pixels while it moves the picture.
    drag: Option<Spot>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Whether the picture follows the size of the canvas, until somebody moves it.
    fitted: bool,
    focus: FocusHandle,
    _heard: Subscription,
}

impl DiagramView {
    /// Shows the diagram of a document in the middle of the canvas.
    pub fn new(document: Entity<Document>, cx: &mut Context<Self>) -> Self {
        let heard = cx.subscribe(&document, |own, _, news, cx| match news {
            News::Diagram => own.follow(cx),
            News::Refused(_) | News::Messages => {}
        });
        let mut own = Self {
            document,
            diagram: Rc::default(),
            shown: None,
            camera: Camera::default(),
            selected: BTreeSet::new(),
            below: None,
            drag: None,
            bounds: Rc::default(),
            fitted: true,
            focus: cx.focus_handle(),
            _heard: heard,
        };
        own.follow(cx);
        own
    }

    /// Takes the last diagram of the document. What is selected stays so if it
    /// is still there.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let document = self.document.read(cx);
        let new = document.sheet().map_or_else(Diagram::default, |own| grid::diagram(own));
        let shown = document.shown().map(str::to_owned);
        if self.shown == shown {
            self.selected =
                self.selected.iter().filter_map(|own| self.diagram.same(*own, &new)).collect();
        } else {
            self.selected.clear();
            self.shown = shown;
            self.fitted = true;
        }
        self.below = None;
        self.diagram = Rc::new(new);
        if self.fitted {
            self.fit(cx);
        }
        cx.notify();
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
        self.drag = Some(at);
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
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let at = self.pixels(event.position);
        // The button may have been let go outside of the window.
        if event.pressed_button.is_none() {
            self.drag = None;
        }
        if let Some(from) = self.drag {
            self.fitted = false;
            self.camera.pan_by((at.0 - from.0, at.1 - from.1));
            self.drag = Some(at);
        } else {
            let below = self.hit(at);
            if below == self.below {
                return;
            }
            self.below = below;
        }
        cx.notify();
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.drag = None;
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            self.selected.clear();
            cx.notify();
            cx.stop_propagation();
        }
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

    /// What is selected or below the mouse, in words.
    fn about(&self) -> String {
        let mut selected = self.selected.iter();
        match (selected.next(), selected.len()) {
            (Some(_), more @ 1..) => format!("{} selected", more + 1),
            (own, _) => own
                .copied()
                .or(self.below)
                .and_then(|own| self.diagram.about(own))
                .unwrap_or_default(),
        }
    }

    /// What somebody has to know about the diagram, with the reason.
    fn note(&self, cx: &App) -> Option<(&'static str, Option<String>)> {
        let document = self.document.read(cx);
        let why = document.undrawn().map(ToString::to_string);
        match (document.sheet(), why) {
            (Some(_), Some(_)) if document.shown().is_none() => {
                Some(("The text has mistakes. This is its last good diagram.", None))
            }
            (Some(_), Some(why)) => Some(("This diagram is an older one.", Some(why))),
            (None, Some(why)) => Some(("There is no diagram.", Some(why))),
            (Some(sheet), None) if sheet.blocks.is_empty() => {
                Some(("This component has no parts.", None))
            }
            (Some(_), None) if document.shown().is_some() => Some(("Only to look at", None)),
            (Some(_), None) => None,
            (None, None) => Some(("The diagram is on its way.", None)),
        }
    }

    /// The choice of the component whose diagram is shown.
    fn choice(&self, cx: &App) -> impl IntoElement + use<> {
        let document = self.document.read(cx);
        let (own, others) = (document.name().to_owned(), document.others());
        let shown = document.shown().map(str::to_owned);
        let label = shown.as_deref().map_or(&*own, short).to_owned();
        let document = self.document.clone();
        Button::new("component")
            .small()
            .label(label)
            .dropdown_caret(true)
            .tooltip("The component that is shown")
            .dropdown_menu(move |menu, _, _| {
                let item = |label: String, component: Option<String>| {
                    let document = document.clone();
                    PopupMenuItem::new(label).checked(shown == component).on_click(
                        move |_, _, cx| {
                            document.update(cx, |own, cx| own.show(component.clone(), cx));
                        },
                    )
                };
                let menu = menu.scrollable(true).max_h(px(360.0)).item(item(own.clone(), None));
                if others.is_empty() {
                    return menu;
                }
                let menu = menu.separator().label("Components of its parts, to look at");
                others
                    .iter()
                    .fold(menu, |menu, own| menu.item(item(own.clone(), Some(own.clone()))))
            })
    }

    /// The colours of the domains in the diagram, with their names.
    fn legend(&self, cx: &App) -> impl IntoElement + use<> {
        let ports = self.diagram.blocks().iter().flat_map(|own| &own.ports);
        let domains: BTreeSet<Option<&str>> = ports.map(|own| own.domain.as_deref()).collect();
        let entry = |own: Option<&str>| {
            h_flex()
                .gap_1()
                .child(div().w(px(14.0)).h(px(3.0)).bg(theme::domain(own, cx)))
                .child(own.map_or("signal", short).to_owned())
        };
        h_flex()
            .flex_wrap()
            .gap_x_3()
            .text_color(cx.theme().muted_foreground)
            .children(domains.into_iter().map(entry).collect::<Vec<_>>())
    }

    /// The buttons for the part that is shown.
    fn tools(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tool = |id: &'static str, icon, about: &'static str| {
            Button::new(id).ghost().small().icon(icon).tooltip(about)
        };
        h_flex()
            .flex_none()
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
            )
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
        let tools = Self::tools(cx);
        let theme = cx.theme();
        let below = v_flex()
            .absolute()
            .left_3()
            .right_3()
            .bottom_2()
            .gap_1()
            .text_xs()
            .child(self.about())
            .child(self.legend(cx));
        let note = self.note(cx).map(|(text, why)| {
            let why = why.map_or_default(|own| format!(" {own}"));
            div().flex_1().min_w_0().truncate().child(format!("{text}{why}"))
        });
        let old = self.document.read(cx).undrawn().is_some();
        let head = h_flex()
            .flex_none()
            .h(px(36.0))
            .px_2()
            .gap_3()
            .border_b_1()
            .border_color(theme.border)
            .text_sm()
            .child(self.choice(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .when(old, |own| own.text_color(theme.danger))
                    .children(note),
            )
            .child(tools);
        let canvas = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            // An old diagram is paler.
            .child(stage.when(old, |own| own.opacity(0.55)))
            .child(below);
        v_flex().size_full().bg(theme.background).child(head).child(canvas)
    }
}

#[derive(Clone, Copy)]
struct Inks {
    line: Hsla,
    soft: Hsla,
    body: Hsla,
    grid: Hsla,
    chosen: Hsla,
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
        }
    }
}

/// All that a drawing needs, since it happens after the view has been left.
struct Picture {
    diagram: Rc<Diagram>,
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
        for (number, (wire, ways)) in self.diagram.wires().enumerate() {
            let item = Item::Wire(number);
            let ink = theme::domain(wire.domain.as_deref(), cx);
            let at = |own: &Spot| self.at(bounds, *own);
            let lines: Vec<Vec<_>> = ways.iter().map(|way| way.iter().map(at).collect()).collect();
            if self.selected.contains(&item) {
                for own in &lines {
                    stroke(own, 9.0, self.inks.chosen, window);
                }
            }
            for own in &lines {
                stroke(own, if self.below == Some(item) { 3.0 } else { 2.0 }, ink, window);
            }
        }
        for (number, block) in self.diagram.blocks().iter().enumerate() {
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
        let round = px(if block.round { 1.0 } else { 0.4 } * zoom);
        if chosen {
            let around = place.dilate(px(4.0));
            window.paint_quad(fill(around, self.inks.chosen).corner_radii(round + px(4.0)));
        }
        window.paint_quad(quad(place, round, self.inks.body, wide, edge, BorderStyle::Solid));
        let middle = (f32::midpoint(area.left, area.right), f32::midpoint(area.top, area.bottom));
        match &block.face {
            Face::Symbol(own, quarters) => {
                for own in symbol::strokes(*own) {
                    let on = |(x, y): Spot| self.at(bounds, (middle.0 + x, middle.1 + y));
                    let own = symbol::turned(own, *quarters);
                    let corners: Vec<_> = own.into_iter().map(on).collect();
                    stroke(&corners, (0.13 * zoom).clamp(1.0, 3.0), self.inks.line, window);
                }
            }
            Face::Words(own) if zoom >= 5.0 => {
                let (at, letters) = (self.at(bounds, middle), (0.95 * zoom).min(14.0));
                label(own, at, Place::Middle, letters, self.inks.line, window, cx);
            }
            Face::Words(_) => {}
        }
        for port in &block.ports {
            let at = self.at(bounds, block.spot(port));
            let half = px((0.32 * zoom).max(2.0));
            let mark = Bounds::new(at - point(half, half), size(half * 2.0, half * 2.0));
            let ink = theme::domain(port.domain.as_deref(), cx);
            window.paint_quad(fill(mark, ink).corner_radii(px(1.0)));
            // Names of ports would be noise in a small picture.
            if zoom >= 10.0 && !port.label.is_empty() {
                let out = port.side.out();
                let far = 0.9 * zoom;
                let aside = match port.side {
                    Side::Left => (-far, -0.8 * zoom, Place::Right),
                    Side::Right => (far, -0.8 * zoom, Place::Left),
                    Side::Top | Side::Bottom => (0.7 * zoom, out.1 * far, Place::Left),
                };
                let at = at + point(px(aside.0), px(aside.1));
                label(
                    &port.label,
                    at,
                    aside.2,
                    (0.85 * zoom).min(13.0),
                    self.inks.soft,
                    window,
                    cx,
                );
            }
        }
        if zoom >= 5.0 && block.named {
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
