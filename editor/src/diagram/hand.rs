//! What the mouse does in the diagram: selecting, moving and connecting.

use std::collections::BTreeSet;

use gpui::{
    Context, CursorStyle, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent,
    ScrollDelta, ScrollEvent, Window,
};
use serde_json::json;

use super::grid::{self, Cell};
use super::picture::Ghosts;
use super::view::DiagramView;
use super::{Area, Diagram, End, Item, Spot};

/// How near to a wire the mouse has to be, in pixels.
const NEAR: f32 = 6.0;
/// The same for a port, and for one that a new wire goes to.
const PORT: f32 = 7.0;
const GOAL: f32 = 16.0;
/// How far the mouse goes before it is more than a click, in pixels.
const LITTLE: f32 = 4.0;
/// Pixels for a notch of a wheel that has no finer steps.
const NOTCH: f32 = 40.0;

/// Where a new wire can end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Port(End),
    Wire(usize),
}

/// What the mouse does while a button is down. Places are in pixels of the
/// canvas, if nothing else is said.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Hand {
    #[default]
    Free,
    /// It moves the picture.
    Pan { last: Spot },
    /// It is down at a block or a port and has not moved yet.
    Press { from: Spot, item: Item, port: Option<End> },
    /// It moves the selected blocks, of which it has this one, by some columns
    /// and rows.
    Move { from: Spot, block: usize, by: (i32, i32) },
    /// It draws a frame. The corners are places in the diagram. What was selected
    /// before stays so.
    Frame { from: Spot, to: Spot, before: BTreeSet<Item> },
    /// It draws a wire from a port to a place in the diagram.
    Wire { from: End, to: Spot, goal: Option<Goal> },
}

impl Hand {
    /// The same in a newer diagram, where things have other numbers. If what the
    /// mouse holds is gone, it holds nothing.
    pub(super) fn followed(self, old: &Diagram, new: &Diagram) -> Self {
        let block = |own| match old.same(Item::Block(own), new) {
            Some(Item::Block(own)) => Some(own),
            _ => None,
        };
        let followed = match self {
            Self::Free | Self::Pan { .. } => Some(self),
            Self::Press { from, item, port } => old.same(item, new).and_then(|item| {
                let port = port.map(|own| old.same_end(own, new));
                port.is_none_or(|own| own.is_some()).then(|| Self::Press {
                    from,
                    item,
                    port: port.flatten(),
                })
            }),
            Self::Move { from, block: own, by } => {
                block(own).map(|block| Self::Move { from, block, by })
            }
            Self::Frame { from, to, before } => {
                let before = before.into_iter().filter_map(|own| old.same(own, new)).collect();
                Some(Self::Frame { from, to, before })
            }
            Self::Wire { from, to, goal } => old.same_end(from, new).map(|from| {
                let goal = goal.and_then(|own| match own {
                    Goal::Port(own) => old.same_end(own, new).map(Goal::Port),
                    Goal::Wire(own) => match old.same(Item::Wire(own), new) {
                        Some(Item::Wire(own)) => Some(Goal::Wire(own)),
                        _ => None,
                    },
                });
                Self::Wire { from, to, goal }
            }),
        };
        followed.unwrap_or_default()
    }
}

impl DiagramView {
    /// Blocks that the mouse moves do not go where others are by now.
    pub(super) fn keep_free(&mut self) {
        let blocks = self.chosen_blocks();
        let (cells, taken) = (self.cells_of(&blocks), self.taken(&blocks));
        if let Hand::Move { by, .. } = &mut self.hand {
            *by = grid::free(&cells, *by, &taken).unwrap_or((0, 0));
        }
    }

    fn near(&self, pixels: f32) -> f32 {
        pixels / self.camera.zoom
    }

    fn port(&self, at: Spot, pixels: f32) -> Option<End> {
        self.diagram.port_at(self.camera.grid(at), self.near(pixels))
    }

    fn hit(&self, at: Spot) -> Option<Item> {
        self.diagram.hit(self.camera.grid(at), self.near(NEAR))
    }

    /// Where a wire from a port would end: at the port below the mouse, or else
    /// at one nearby that fits, at a wire, and at last at any port nearby.
    fn goal(&self, from: End, at: Spot) -> Option<Goal> {
        let (spot, far) = (self.camera.grid(at), self.near(GOAL));
        let port = |far, wanted: &dyn Fn(End) -> bool| {
            self.diagram.port_where(spot, far, |own| own != from && wanted(own)).map(Goal::Port)
        };
        let wire = || match self.hit(at) {
            Some(Item::Wire(own)) => Some(Goal::Wire(own)),
            _ => None,
        };
        port(self.near(PORT), &|_| true)
            .or_else(|| port(far, &|own| self.diagram.fits(from, own)))
            .or_else(wire)
            .or_else(|| port(far, &|_| true))
    }

    pub(super) fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        window.focus(&self.focus, cx);
        self.trouble = None;
        let at = self.pixels(event.position);
        cx.notify();
        if event.button != MouseButton::Left {
            self.hand = Hand::Pan { last: at };
            return;
        }
        let more = event.modifiers.shift || event.modifiers.secondary(cx);
        let port = self.port(at, PORT);
        let item = port.map(|own| Item::Block(own.block)).or_else(|| self.hit(at));
        let Some(item) = item else {
            let from = self.camera.grid(at);
            if !more {
                self.select(BTreeSet::new(), cx);
            }
            self.hand = Hand::Frame { from, to: from, before: self.selected.clone() };
            return;
        };
        let mut chosen = self.selected.clone();
        if more {
            if !chosen.remove(&item) {
                chosen.insert(item);
            }
        } else if !chosen.contains(&item) {
            chosen = BTreeSet::from([item]);
        }
        self.select(chosen, cx);
        if let Item::Block(block) = item
            && event.click_count == 2
            && port.is_none()
        {
            // The name is outside of the block.
            if !self.diagram.blocks()[block].area().contains(self.camera.grid(at)) {
                self.rename_block(block, window, cx);
                return;
            }
            if self.open_block(block, cx) {
                return;
            }
        }
        self.hand = Hand::Press { from: at, item, port };
    }

    pub(super) fn mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.pixels(event.position);
        let spot = self.camera.grid(at);
        // The button may have been let go outside of the window.
        if event.pressed_button.is_none() && self.hand != Hand::Free {
            self.hand = Hand::Free;
        }
        self.hand = match std::mem::take(&mut self.hand) {
            Hand::Free => {
                let port = self.port(at, PORT);
                let below = if port.is_some() { None } else { self.hit(at) };
                if (below, port) == (self.below, self.over) {
                    return;
                }
                (self.below, self.over) = (below, port);
                Hand::Free
            }
            Hand::Pan { last } => {
                self.fitted = false;
                self.camera.pan_by((at.0 - last.0, at.1 - last.1));
                Hand::Pan { last: at }
            }
            Hand::Press { from, item, port } => {
                if (at.0 - from.0).hypot(at.1 - from.1) < LITTLE {
                    Hand::Press { from, item, port }
                } else {
                    (self.below, self.over) = (None, None);
                    match (port, item) {
                        (Some(from), _) => Hand::Wire { from, to: spot, goal: self.goal(from, at) },
                        (None, Item::Block(block)) if self.selected.contains(&item) => {
                            Hand::Move { from, block, by: self.wanted(from, block, at) }
                        }
                        _ => Hand::Free,
                    }
                }
            }
            Hand::Move { from, block, .. } => {
                Hand::Move { from, block, by: self.wanted(from, block, at) }
            }
            Hand::Frame { from, before, .. } => {
                let area = Area::between(from, spot);
                let chosen = before.iter().copied().chain(self.diagram.within(&area)).collect();
                self.select(chosen, cx);
                Hand::Frame { from, to: spot, before }
            }
            Hand::Wire { from, .. } => Hand::Wire { from, to: spot, goal: self.goal(from, at) },
        };
        cx.notify();
    }

    /// By how many columns and rows a block goes with the mouse.
    fn wanted(&self, from: Spot, block: usize, at: Spot) -> (i32, i32) {
        let (from, to) = (self.camera.grid(from), self.camera.grid(at));
        let Some(cell) = self.cell(block) else { return (0, 0) };
        let middle = self.grid.middle(cell);
        let goal = self.grid.nearest((middle.0 + to.0 - from.0, middle.1 + to.1 - from.1));
        let by = |new: usize, old: usize| {
            i32::try_from(new).unwrap_or(0) - i32::try_from(old).unwrap_or(0)
        };
        let wanted = (by(goal.0, cell.0), by(goal.1, cell.1));
        // All of them stay in the grid, and none goes upon another block.
        let cells = self.cells_of(&self.chosen_blocks());
        let least = |pick: fn(&Cell) -> usize| {
            -i32::try_from(cells.iter().map(pick).min().unwrap_or(0)).unwrap_or(0)
        };
        let wanted = (wanted.0.max(least(|own| own.0)), wanted.1.max(least(|own| own.1)));
        grid::free(&cells, wanted, &self.taken(&self.chosen_blocks())).unwrap_or((0, 0))
    }

    pub(super) fn mouse_up(
        &mut self,
        event: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.camera.grid(self.pixels(event.position));
        match std::mem::take(&mut self.hand) {
            Hand::Press { item, .. } if !event.modifiers.modified() => {
                // A click at one of several leaves only this one.
                self.select(BTreeSet::from([item]), cx);
            }
            Hand::Move { by, .. } if by != (0, 0) => self.move_by(by, cx),
            Hand::Wire { from, goal: Some(goal), .. } => self.connect(from, goal, at, cx),
            _ => {}
        }
        cx.notify();
    }

    fn connect(&mut self, from: End, goal: Goal, at: Spot, cx: &mut Context<Self>) {
        let (other, end) = match goal {
            Goal::Port(own) => (self.diagram.end_name(own), Some(own)),
            Goal::Wire(own) => (self.diagram.main_end(own), None),
        };
        let (Some(one), Some(other)) = (self.diagram.end_name(from), other) else { return };
        let way = self.diagram.way(from, at, end);
        let domain = self.diagram.port(from).and_then(|own| own.domain.clone());
        let ghosts = Ghosts { wire: way.map(|own| (own, domain)), ..Ghosts::default() };
        self.ask(vec![json!({"act": "connect", "ends": [one, other]}).into()], at, ghosts, cx);
    }

    /// Ends what the mouse does without doing it.
    pub(super) fn let_go(&mut self) -> bool {
        std::mem::take(&mut self.hand) != Hand::Free
    }

    /// What the mouse is about to do.
    pub(super) fn shadow(&self) -> Ghosts {
        match &self.hand {
            Hand::Move { by, .. } if *by != (0, 0) => self.moved(&self.chosen_blocks(), *by),
            Hand::Wire { from, to, goal } => {
                let end = match goal {
                    Some(Goal::Port(own)) => Some(*own),
                    _ => None,
                };
                let domain = self.diagram.port(*from).and_then(|own| own.domain.clone());
                let way = self.diagram.way(*from, *to, end);
                Ghosts { wire: way.map(|own| (own, domain)), ..Ghosts::default() }
            }
            _ => Ghosts::default(),
        }
    }

    /// The ports that the new wire can go to.
    pub(super) fn offered(&self) -> Vec<End> {
        let Hand::Wire { from, .. } = self.hand else { return Vec::new() };
        let blocks = self.diagram.blocks().iter().enumerate();
        let ends = blocks
            .flat_map(|(block, own)| (0..own.ports.len()).map(move |port| End { block, port }));
        ends.filter(|own| self.diagram.fits(from, *own)).collect()
    }

    pub(super) fn cursor(&self) -> CursorStyle {
        match (&self.hand, self.below, self.over) {
            (Hand::Pan { .. } | Hand::Move { .. }, ..) => CursorStyle::ClosedHand,
            (Hand::Wire { .. }, ..) | (_, _, Some(_)) => CursorStyle::Crosshair,
            (_, Some(_), _) => CursorStyle::PointingHand,
            _ => CursorStyle::Arrow,
        }
    }

    pub(super) fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn pinch(&mut self, event: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.fitted = false;
        self.camera.zoom_at(self.pixels(event.position), 1.0 + event.delta);
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
