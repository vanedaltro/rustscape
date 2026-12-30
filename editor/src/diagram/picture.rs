//! How a diagram looks.

use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, Hsla, PathBuilder, Pixels, Point, Window, fill, point, px, quad, size,
};
use gpui_component::ActiveTheme as _;

use super::camera::Camera;
use super::{Area, Block, Diagram, End, Face, Item, Side, Spot, Stroke, Way, steps};
use crate::paint::{Place, label};
use crate::theme;

#[derive(Clone, Copy)]
pub struct Inks {
    line: Hsla,
    soft: Hsla,
    body: Hsla,
    grid: Hsla,
    chosen: Hsla,
    mark: Hsla,
}

impl Inks {
    pub fn of(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            line: theme.foreground,
            soft: theme.muted_foreground,
            body: theme.popover,
            grid: theme.muted_foreground.opacity(0.6),
            chosen: theme.ring.opacity(0.45),
            mark: theme.foreground,
        }
    }
}

/// The letters of a word beside a port that has room there.
const SHORT: usize = 8;

/// What is on its way: it stands over the diagram until the text has it.
#[derive(Clone, Debug, Default)]
pub struct Ghosts {
    /// Blocks with the places where they go.
    pub blocks: Vec<(Block, (i32, i32))>,
    /// The way of a new wire with its domain.
    pub wire: Option<(Way, Option<String>)>,
}

/// All that a drawing needs, since it happens after the view has been left.
pub struct Picture {
    pub diagram: Rc<Diagram>,
    pub selected: BTreeSet<Item>,
    /// The names of the parts that the answer to a question is about.
    pub marks: BTreeSet<String>,
    pub below: Option<Item>,
    pub camera: Camera,
    pub inks: Inks,
    pub ghosts: Vec<Ghosts>,
    /// The ports that a new wire can go to.
    pub offered: Vec<End>,
    /// The port that the mouse is at.
    pub port: Option<End>,
    /// What is being selected with the mouse.
    pub frame: Option<Area>,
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

    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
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
        for ((wire, _), joints) in self.diagram.wires().zip(self.diagram.joints()) {
            let ink = theme::domain(wire.domain.as_deref(), cx);
            for own in joints {
                dot(self.at(bounds, *own), (0.28 * self.camera.zoom).max(2.5), ink, window);
            }
        }
        for (number, block) in self.diagram.blocks().iter().enumerate() {
            self.block(bounds, block, Item::Block(number), window, cx);
        }
        self.offers(bounds, window, cx);
        for own in &self.ghosts {
            self.ghosts(bounds, own, window, cx);
        }
        if let Some(own) = self.frame {
            let own = self.area(bounds, own);
            let (body, edge) = (self.inks.chosen.opacity(0.15), self.inks.chosen);
            window.paint_quad(quad(own, px(0.0), body, px(1.0), edge, BorderStyle::Solid));
        }
    }

    /// Rings around ports that a wire can go to, and one around that at the mouse.
    fn offers(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let rings = self.offered.iter().map(|own| (*own, 0.75, 0.25));
        for (end, far, inside) in rings.chain(self.port.map(|own| (own, 1.0, 0.45))) {
            let Some(block) = self.diagram.blocks().get(end.block) else { continue };
            let Some(port) = block.ports.get(end.port) else { continue };
            let at = self.at(bounds, block.spot(port));
            let ink = theme::domain(port.domain.as_deref(), cx);
            let half = px((far * self.camera.zoom).max(5.0));
            let area = Bounds::new(at - point(half, half), size(half * 2.0, half * 2.0));
            let body = ink.opacity(inside);
            window.paint_quad(quad(area, half, body, px(1.5), ink, BorderStyle::Solid));
        }
    }

    fn ghosts(&self, bounds: Bounds<Pixels>, own: &Ghosts, window: &mut Window, cx: &App) {
        if let Some((way, domain)) = &own.wire {
            let ink = theme::domain(domain.as_deref(), cx);
            let corners: Vec<_> = way.iter().map(|own| self.at(bounds, *own)).collect();
            stroke(&corners, 2.0, ink.opacity(0.7), window);
        }
        for (block, place) in &own.blocks {
            let (left, top) = (steps(place.0), steps(place.1));
            let (wide, high) = (steps(block.size.0), steps(block.size.1));
            let area = Area { left, top, right: left + wide, bottom: top + high };
            let round = px(0.4 * self.camera.zoom);
            let (body, edge) = (self.inks.chosen.opacity(0.2), self.inks.line.opacity(0.6));
            let place = self.area(bounds, area);
            window.paint_quad(quad(place, round, body, px(1.5), edge, BorderStyle::Dashed));
            if let Face::Drawing(strokes) = &block.face {
                let middle = (left + wide / 2.0, top + high / 2.0);
                self.strokes(bounds, strokes, middle, edge, window);
            }
        }
    }

    fn strokes(
        &self,
        bounds: Bounds<Pixels>,
        strokes: &[Stroke],
        middle: Spot,
        ink: Hsla,
        window: &mut Window,
    ) {
        for own in strokes {
            let on = |(x, y): &Spot| self.at(bounds, (middle.0 + x, middle.1 + y));
            let corners: Vec<_> = own.iter().map(on).collect();
            stroke(&corners, (0.13 * self.camera.zoom).clamp(1.0, 3.0), ink, window);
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
        if self.marks.contains(&block.name) {
            // Both can be seen if the part is selected too.
            let (around, none) = (place.dilate(px(5.0)), gpui::transparent_black());
            let round = round + px(5.0);
            let ring = quad(around, round, none, px(2.0), self.inks.mark, BorderStyle::Dashed);
            window.paint_quad(ring);
        }
        let middle = (f32::midpoint(area.left, area.right), f32::midpoint(area.top, area.bottom));
        match &block.face {
            Face::Drawing(own) => self.strokes(bounds, own, middle, self.inks.line, window),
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
                // Long words would lie upon the next block.
                let is_short = port.label.chars().count() <= SHORT;
                label(
                    if is_short { &port.label } else { &port.name },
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

fn dot(at: Point<Pixels>, radius: f32, ink: Hsla, window: &mut Window) {
    let half = px(radius);
    let area = Bounds::new(at - point(half, half), size(half * 2.0, half * 2.0));
    window.paint_quad(fill(area, ink).corner_radii(half));
}

/// Draws a line around corners.
pub fn stroke(corners: &[Point<Pixels>], wide: f32, ink: Hsla, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(wide));
    for (number, corner) in corners.iter().enumerate() {
        if number == 0 { path.move_to(*corner) } else { path.line_to(*corner) }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}
