//! The canvas with the diagram.
//!
//! What somebody does here becomes a change of the text, see
//! [`Document::change`]. Until the text has it, its shadow stands in the
//! diagram. If it is refused, the reason stands where it should have happened.

use std::cell::Cell as Kept;
use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Bounds, ContentMask, Context, DragMoveEvent, Entity, EventEmitter, FocusHandle,
    Focusable as _, KeyDownEvent, MouseButton, Pixels, Point, Render, SharedString, Subscription,
    Window, canvas, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;
use serde_json::json;

use super::actions::{self, PLACE};
use super::camera::Camera;
use super::clip::{Clip, removal};
use super::grid::{self, Cell, Grid};
use super::hand::Hand;
use super::picture::{Ghosts, Inks, Picture};
use super::{Area, Block, Diagram, End, Item, Spot, short};
use crate::document::{Act, Document, News};
use crate::engine::{BlockKind, Sheet, SheetBlock};
use crate::theme;

/// Something else is selected.
pub struct Chosen;

/// A component on its way from the palette to the diagram.
#[derive(Clone, Debug)]
pub struct Dragged {
    pub component: String,
    pub title: String,
    /// Where the mouse took its line, from the corner of that.
    pub at: Point<Pixels>,
}

impl Render for Dragged {
    /// What is at the mouse.
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let own = div()
            .px_2()
            .py_1()
            .rounded_sm()
            .border_1()
            .border_color(theme.ring)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            // It stands outside of the window's elements and has none of their styles.
            .font_family(theme.font_family.clone())
            .text_sm()
            .child(self.title.clone());
        // It would stand where the line began, and not at the mouse.
        div().pl(self.at.x + px(12.0)).pt(self.at.y + px(12.0)).child(own)
    }
}

/// A change that the text does not have yet.
struct Waiting {
    number: u64,
    /// Where it happens.
    at: Spot,
    ghosts: Ghosts,
}

/// A name that is being written.
struct Naming {
    block: String,
    /// Where the name is.
    at: Spot,
    input: Entity<InputState>,
    /// The change with the new name.
    number: Option<u64>,
    _heard: Subscription,
}

/// The diagram of a document with what is selected and which part of it is shown.
pub struct DiagramView {
    document: Entity<Document>,
    pub(super) diagram: Rc<Diagram>,
    pub(super) grid: Grid,
    sheet: Option<Rc<Sheet>>,
    /// The component whose diagram this is, as in [`Document::shown`].
    shown: Vec<String>,
    pub(super) camera: Camera,
    pub(super) selected: BTreeSet<Item>,
    /// The names of the parts here that the answer to a question is about.
    marks: BTreeSet<String>,
    /// What is below the mouse, and a port there.
    pub(super) below: Option<Item>,
    pub(super) over: Option<End>,
    pub(super) hand: Hand,
    /// The cell below a component from the palette.
    drop: Option<(Block, Cell)>,
    waiting: Vec<Waiting>,
    /// Why something was not done, and where.
    pub(super) trouble: Option<(Spot, SharedString)>,
    naming: Option<Naming>,
    clip: Clip,
    /// How often the same parts were pasted.
    pasted: i32,
    bounds: Rc<Kept<Bounds<Pixels>>>,
    /// Whether the picture follows the size of the canvas, until somebody moves it.
    pub(super) fitted: bool,
    pub(super) focus: FocusHandle,
    _heard: Subscription,
}

impl EventEmitter<Chosen> for DiagramView {}

impl DiagramView {
    /// Shows the diagram of a document in the middle of the canvas.
    pub fn new(document: Entity<Document>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let heard = cx.subscribe_in(&document, window, |own, _, news, window, cx| {
            own.hear(news, window, cx);
        });
        let mut own = Self {
            document,
            diagram: Rc::default(),
            grid: Grid::default(),
            sheet: None,
            shown: Vec::new(),
            camera: Camera::default(),
            selected: BTreeSet::new(),
            marks: BTreeSet::new(),
            below: None,
            over: None,
            hand: Hand::Free,
            drop: None,
            waiting: Vec::new(),
            trouble: None,
            naming: None,
            clip: Clip::default(),
            pasted: 0,
            bounds: Rc::default(),
            fitted: true,
            focus: cx.focus_handle(),
            _heard: heard,
        };
        own.follow(cx);
        own
    }

    fn hear(&mut self, news: &News, window: &mut Window, cx: &mut Context<Self>) {
        match news {
            News::Diagram => self.follow(cx),
            News::Done { number, names } => {
                let Some(place) = self.waiting.iter().position(|own| own.number == *number) else {
                    return;
                };
                self.waiting.remove(place);
                if self.is_naming(*number) {
                    self.end_naming(window, cx);
                }
                // While the mouse holds something, that stays selected.
                if !names.is_empty() && self.hand == Hand::Free {
                    let is_new = |own: &Block| names.contains(&own.name);
                    let blocks = self.diagram.blocks().iter().enumerate();
                    let new = blocks.filter(|(_, own)| is_new(own));
                    self.select(new.map(|(own, _)| Item::Block(own)).collect(), cx);
                    self.reveal();
                }
                cx.notify();
            }
            News::Refused { number, why } => {
                let Some(place) = self.waiting.iter().position(|own| own.number == *number) else {
                    return;
                };
                let own = self.waiting.remove(place);
                if self.is_naming(*number)
                    && let Some(naming) = &mut self.naming
                {
                    naming.number = None;
                    // Somebody who has left the field sees only the reason.
                    if !naming.input.focus_handle(cx).is_focused(window) {
                        self.naming = None;
                    }
                }
                // Of several, the first one says what is wrong.
                self.trouble.get_or_insert((own.at, why.clone()));
                cx.notify();
            }
            News::Find(part) => self.find(part, cx),
            News::Leaving => self.commit_name(cx),
            News::Messages | News::Opened | News::Said(_) => {}
        }
    }

    /// Takes the last diagram of the document. What is selected stays so if it
    /// is still there.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let document = self.document.read(cx);
        let sheet = document.sheet().cloned();
        let (new, grid) = sheet.as_deref().map_or_else(Default::default, grid::diagram);
        let shown = document.way();
        let mut selected = BTreeSet::new();
        let mut hand = Hand::Free;
        if self.shown == shown {
            // An answer does not take away what the mouse holds.
            hand = std::mem::take(&mut self.hand).followed(&self.diagram, &new);
            selected =
                self.selected.iter().filter_map(|own| self.diagram.same(*own, &new)).collect();
        } else {
            self.shown = shown;
            self.fitted = true;
            // A part here can have the same name as the one that got another name there.
            self.naming = None;
        }
        let name = |own: &Option<Rc<Sheet>>| own.as_ref().map(|own| own.name.clone());
        if name(&self.sheet) != name(&sheet) || new.blocks().is_empty() {
            // It was about another model.
            self.trouble = None;
        }
        if new.blocks().is_empty() {
            self.camera = Camera::default();
            self.fitted = true;
        }
        self.hand = hand;
        (self.below, self.over) = (None, None);
        self.diagram = Rc::new(new);
        self.grid = grid;
        self.sheet = sheet;
        self.selected = selected;
        self.keep_free();
        cx.emit(Chosen);
        if self.fitted && self.hand == Hand::Free {
            self.fit(cx);
        }
        cx.notify();
    }

    /// Marks the parts with these names, and no others.
    pub fn mark(&mut self, marks: BTreeSet<String>, cx: &mut Context<Self>) {
        if self.marks != marks {
            self.marks = marks;
            cx.notify();
        }
    }

    /// The parts that are marked.
    #[cfg(test)]
    pub fn marks(&self) -> &BTreeSet<String> {
        &self.marks
    }

    /// Selects some things and nothing else.
    pub fn select(&mut self, new: BTreeSet<Item>, cx: &mut Context<Self>) {
        if self.selected != new {
            self.selected = new;
            cx.emit(Chosen);
            cx.notify();
        }
    }

    /// Brings the selected blocks to the middle if none of them can be seen. A
    /// new part can stand far away from where it was dropped.
    fn reveal(&mut self) {
        let (width, height) = self.size();
        let seen = Area::between(self.camera.grid((0.0, 0.0)), self.camera.grid((width, height)));
        let blocks = self.chosen_blocks().into_iter();
        let middles: Vec<_> = blocks.map(|own| self.diagram.blocks()[own].middle()).collect();
        let Some(first) = middles.first() else { return };
        if !middles.iter().any(|own| seen.contains(*own)) {
            let (now, zoom) = (self.middle(), self.camera.zoom);
            self.fitted = false;
            self.camera.pan_by(((now.0 - first.0) * zoom, (now.1 - first.1) * zoom));
        }
    }

    /// The numbers of the selected blocks.
    pub(super) fn chosen_blocks(&self) -> Vec<usize> {
        let block = |own: &Item| match own {
            Item::Block(own) => Some(*own),
            Item::Wire(_) => None,
        };
        self.selected.iter().filter_map(block).collect()
    }

    /// The selected parts and how many other things are selected.
    pub fn chosen(&self) -> (Vec<SheetBlock>, usize) {
        let block = |own: usize| Some(self.sheet.as_ref()?.blocks.get(own)?.clone());
        let all = self.chosen_blocks().into_iter().filter_map(block);
        let parts: Vec<_> = all.filter(|own| own.kind == BlockKind::Part).collect();
        let others = self.selected.len() - parts.len();
        (parts, others)
    }

    /// The names of the selected blocks, and those of the ports that the selected
    /// wires join. Recorded variables begin with them.
    pub fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for own in &self.selected {
            match own {
                Item::Block(own) => names.extend(self.block(*own).map(|own| own.name.clone())),
                Item::Wire(own) => {
                    let wire = self.diagram.wires().nth(*own).map(|(wire, _)| wire);
                    let ends = wire.into_iter().flat_map(|own| &own.ends);
                    names.extend(ends.filter_map(|own| self.diagram.end_name(*own)));
                }
            }
        }
        names
    }

    /// Selects a block by its name and shows it.
    pub fn find(&mut self, name: &str, cx: &mut Context<Self>) {
        let found = self.diagram.blocks().iter().position(|own| own.name == name);
        if let Some(own) = found {
            self.select(BTreeSet::from([Item::Block(own)]), cx);
            self.reveal();
            cx.notify();
        }
    }

    fn block(&self, number: usize) -> Option<&SheetBlock> {
        self.sheet.as_ref()?.blocks.get(number)
    }

    pub(super) fn cell(&self, block: usize) -> Option<Cell> {
        self.block(block).map(|own| (own.cell.column, own.cell.row))
    }

    pub(super) fn cells_of(&self, blocks: &[usize]) -> Vec<Cell> {
        blocks.iter().filter_map(|own| self.cell(*own)).collect()
    }

    /// The cells of all blocks but these.
    pub(super) fn taken(&self, without: &[usize]) -> Vec<Cell> {
        let all = 0..self.diagram.blocks().len();
        all.filter(|own| !without.contains(own)).filter_map(|own| self.cell(own)).collect()
    }

    /// Blocks where they are after moving them.
    pub(super) fn moved(&self, blocks: &[usize], by: (i32, i32)) -> Ghosts {
        let Some(cells) = grid::shifted(&self.cells_of(blocks), by) else {
            return Ghosts::default();
        };
        let block = |(own, cell): (&usize, Cell)| {
            let own = self.diagram.blocks().get(*own)?.clone();
            let place = self.grid.place(cell, own.size);
            Some((own, place))
        };
        Ghosts { blocks: blocks.iter().zip(cells).filter_map(block).collect(), wire: None }
    }

    /// Asks for a change, which has something to do with a place.
    pub(super) fn ask(
        &mut self,
        actions: Vec<Act>,
        at: Spot,
        ghosts: Ghosts,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.trouble = None;
        let number = self.document.update(cx, |own, cx| own.change(actions, cx));
        self.waiting.push(Waiting { number, at, ghosts });
        cx.notify();
        number
    }

    /// Says beside a block why something was not done to it.
    pub fn tell(&mut self, block: &str, why: SharedString, cx: &mut Context<Self>) {
        let own = self.diagram.blocks().iter().find(|own| own.name == block);
        let at = own.map_or_else(|| self.middle(), Block::middle);
        self.trouble.get_or_insert((at, why));
        cx.notify();
    }

    /// The middle of the first thing that is selected.
    fn selected_place(&self) -> Spot {
        let place = match self.selected.first() {
            Some(Item::Block(own)) => self.diagram.blocks().get(*own).map(Block::middle),
            Some(Item::Wire(own)) => {
                let ways = self.diagram.wires().nth(*own).map(|(_, ways)| ways);
                ways.and_then(|own| own.first()?.get(1).copied())
            }
            None => None,
        };
        place.unwrap_or_else(|| self.middle())
    }

    /// What is in the middle of the canvas.
    fn middle(&self) -> Spot {
        let (width, height) = self.size();
        self.camera.grid((width / 2.0, height / 2.0))
    }

    pub(super) fn move_by(&mut self, by: (i32, i32), cx: &mut Context<Self>) {
        let blocks = self.chosen_blocks();
        let Some(cells) = grid::shifted(&self.cells_of(&blocks), by) else { return };
        let names = blocks.iter().filter_map(|own| self.block(*own)).map(|own| own.name.clone());
        let places: Vec<_> = names.zip(&cells).collect();
        let Some(first) = cells.first() else { return };
        let (at, ghosts) = (self.grid.middle(*first), self.moved(&blocks, by));
        self.fitted = false;
        self.ask(vec![json!({"act": "move", "places": places}).into()], at, ghosts, cx);
    }

    /// Moves the selected blocks to the next free cells in a direction.
    fn step(&mut self, by: (i32, i32), cx: &mut Context<Self>) {
        const FAR: i32 = 50;
        let blocks = self.chosen_blocks();
        let (cells, taken) = (self.cells_of(&blocks), self.taken(&blocks));
        let mut ways = (1..FAR).map(|far| (by.0 * far, by.1 * far));
        let is_free = |by: &(i32, i32)| {
            let new = grid::shifted(&cells, *by);
            new.is_some_and(|new| new.iter().all(|own| !taken.contains(own)))
        };
        if let Some(by) = ways.find(is_free).filter(|_| !cells.is_empty()) {
            self.move_by(by, cx);
        }
    }

    fn turn(&mut self, quarters: u16, cx: &mut Context<Self>) {
        let turned = |own: usize| -> Option<Act> {
            let own = self.block(own)?;
            let degrees = (own.cell.turn + 90 * quarters) % 360;
            Some(json!({"act": "turn", "block": own.name, "degrees": degrees}).into())
        };
        let all: Vec<_> = self.chosen_blocks().into_iter().filter_map(turned).collect();
        if !all.is_empty() {
            self.ask(all, self.selected_place(), Ghosts::default(), cx);
        }
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        let mut blocks = Vec::new();
        let mut references = Vec::new();
        for own in self.chosen_blocks() {
            match self.block(own) {
                Some(own) if own.kind != BlockKind::Reference => blocks.push(own.name.clone()),
                Some(_) => {
                    let wires = self.diagram.wires().enumerate();
                    let own = |end: &End| end.block == own;
                    let joined = wires.filter(|(_, (wire, _))| wire.ends.iter().any(own));
                    references.extend(joined.filter_map(|(own, _)| self.diagram.main_end(own)));
                }
                None => {}
            }
        }
        let wire = |own: &Item| match own {
            Item::Wire(own) => self.diagram.main_end(*own),
            Item::Block(_) => None,
        };
        let wires: Vec<_> = self.selected.iter().filter_map(wire).collect();
        let all = removal(&blocks, &references, &wires);
        if !all.is_empty() {
            self.ask(all, self.selected_place(), Ghosts::default(), cx);
        }
    }

    fn copy(&mut self) -> bool {
        let Some(sheet) = &self.sheet else { return false };
        let clip = Clip::new(sheet, &self.chosen_blocks());
        if clip.is_empty() {
            return false;
        }
        self.clip = clip;
        self.pasted = 0;
        true
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(sheet) = self.sheet.clone().filter(|_| !self.clip.is_empty()) else { return };
        self.pasted += 1;
        let (cells, taken) = (self.clip.cells(), self.taken(&[]));
        let Some(by) = grid::room(&cells, (0, self.pasted), &taken) else { return };
        let Some(cells) = grid::shifted(&cells, by) else { return };
        let actions = self.clip.paste(&sheet, self.document.read(cx).now(), &cells);
        let at = cells.first().map_or_else(|| self.middle(), |own| self.grid.middle(*own));
        self.fitted = false;
        self.ask(actions, at, Ghosts::default(), cx);
    }

    /// The block of a new part and the free cell for it that is the nearest to a
    /// place in the diagram.
    fn landing(&self, component: &str, at: Spot) -> Option<(Block, Cell)> {
        let own = SheetBlock { component: component.to_owned(), ..SheetBlock::default() };
        let cell = self.grid.nearest(at);
        let by = grid::room(&[cell], (0, 0), &self.taken(&[]))?;
        let cell = *grid::shifted(&[cell], by)?.first()?;
        Some((grid::block(&own), cell))
    }

    pub(super) fn put(&mut self, component: &str, at: Spot, cx: &mut Context<Self>) {
        let Some((block, cell)) = self.landing(component, at) else { return };
        let place = self.grid.place(cell, block.size);
        let at = self.grid.middle(cell);
        let ghosts = Ghosts { blocks: vec![(block, place)], wire: None };
        self.fitted = false;
        let action = json!({"act": "add", "component": component, "place": cell});
        self.ask(vec![action.into()], at, ghosts, cx);
    }

    /// Adds a part near the middle of what is shown.
    pub fn add(&mut self, component: &str, cx: &mut Context<Self>) {
        self.put(component, self.middle(), cx);
    }

    fn drag_over(&mut self, event: &DragMoveEvent<Dragged>, cx: &mut Context<Self>) {
        let inside = event.bounds.contains(&event.event.position);
        let at = self.camera.grid(self.pixels(event.event.position));
        let component = &event.drag(cx).component;
        let new = if inside { self.landing(component, at) } else { None };
        let cell = |own: &Option<(Block, Cell)>| own.as_ref().map(|(_, cell)| *cell);
        if cell(&new) != cell(&self.drop) {
            self.drop = new;
            cx.notify();
        }
    }

    fn dropped(&mut self, own: &Dragged, window: &mut Window, cx: &mut Context<Self>) {
        self.drop = None;
        window.focus(&self.focus, cx);
        let at = self.camera.grid(self.pixels(window.mouse_position()));
        self.put(&own.component, at, cx);
    }

    /// Shows the parts in a block. Whether it has some.
    pub(super) fn open_block(&mut self, own: usize, cx: &mut Context<Self>) -> bool {
        let Some(block) = self.block(own).filter(|own| own.composite) else { return false };
        let name = block.name.clone();
        self.document.update(cx, |own, cx| own.enter(&name, cx));
        true
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        if let [own] = self.chosen_blocks()[..] {
            self.open_block(own, cx);
        }
    }

    fn up(&mut self, cx: &mut Context<Self>) {
        self.document.update(cx, |own, cx| {
            let levels = own.way().len();
            own.up(levels.saturating_sub(2), cx);
        });
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let [own] = self.chosen_blocks()[..] {
            self.rename_block(own, window, cx);
        }
    }

    /// Opens a field for the name of a block.
    pub(super) fn rename_block(&mut self, own: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(block), Some(drawn)) = (self.block(own), self.diagram.blocks().get(own)) else {
            return;
        };
        if block.kind == BlockKind::Reference || !self.is_changeable(cx) {
            return;
        }
        let (name, area) = (block.name.clone(), drawn.area());
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name.clone()));
        input.update(cx, |own, cx| {
            own.focus(window, cx);
            own.select_all(window, cx);
        });
        let heard = cx.subscribe_in(&input, window, |own, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => own.name(window, cx),
            _ => {}
        });
        let at = (area.left, area.bottom + 0.2);
        self.naming = Some(Naming { block: name, at, input, number: None, _heard: heard });
        cx.notify();
    }

    fn is_naming(&self, number: u64) -> bool {
        self.naming.as_ref().is_some_and(|own| own.number == Some(number))
    }

    /// Closes the field for a name. The keys belong to the diagram again.
    fn end_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let own = self.naming.take();
        if own.is_some_and(|own| own.input.focus_handle(cx).is_focused(window)) {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    fn name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let written = |own: &Naming| own.input.read(cx).value().trim() == own.block;
        if self.naming.as_ref().is_some_and(|own| own.number.is_none() && written(own)) {
            self.end_naming(window, cx);
            return;
        }
        self.commit_name(cx);
    }

    /// Writes a name into the text whose field was not left yet.
    pub fn commit_name(&mut self, cx: &mut Context<Self>) {
        let Some(own) = self.naming.as_ref().filter(|own| own.number.is_none()) else { return };
        let (name, at) = (own.input.read(cx).value().trim().to_owned(), own.at);
        if name == own.block {
            return;
        }
        let action = json!({"act": "rename", "block": own.block, "name": name});
        let number = self.ask(vec![action.into()], at, Ghosts::default(), cx);
        if let Some(own) = &mut self.naming {
            own.number = Some(number);
        }
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_active_drag(window);
        self.drop = None;
        let had = self.naming.take().is_some() | self.trouble.take().is_some() | self.let_go();
        window.focus(&self.focus, cx);
        if !had {
            self.select(BTreeSet::new(), cx);
        }
        cx.notify();
    }

    fn is_changeable(&self, cx: &App) -> bool {
        self.document.read(cx).is_changeable()
    }

    /// A place of the window in pixels from the corner of the canvas.
    pub(super) fn pixels(&self, at: Point<Pixels>) -> Spot {
        let at = at - self.bounds.get().origin;
        (at.x.into(), at.y.into())
    }

    /// The other way round: where in the window something of the diagram is.
    #[cfg(test)]
    pub fn window_place(&self, (x, y): Spot) -> Point<Pixels> {
        let Camera { zoom, pan } = self.camera;
        self.bounds.get().origin + gpui::point(px(x * zoom + pan.0), px(y * zoom + pan.1))
    }

    #[cfg(test)]
    pub fn drawn(&self) -> (&Diagram, &Grid) {
        (&self.diagram, &self.grid)
    }

    #[cfg(test)]
    pub fn trouble(&self) -> Option<SharedString> {
        self.trouble.as_ref().map(|(_, why)| why.clone())
    }

    #[cfg(test)]
    pub fn canvas(&self) -> Bounds<Pixels> {
        self.bounds.get()
    }

    #[cfg(test)]
    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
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

    /// What is selected or below the mouse, in words.
    fn about(&self) -> String {
        let end = |own: End| {
            let port = self.diagram.port(own)?;
            let domain = port.domain.as_deref().map_or("signal", short);
            let name = self.diagram.end_name(own)?;
            let label = &port.label;
            let is_known = label.is_empty() || name.ends_with(&**label);
            let label = if is_known { String::new() } else { format!(" ({label})") };
            Some(format!("{name}{label}, {domain}. Drag it to a port or a wire."))
        };
        if let Some(own) = self.over.and_then(end) {
            return own;
        }
        let mut selected = self.selected.iter();
        let inside = |own: Item| {
            let Item::Block(own) = own else { return "" };
            let is_open = self.block(own).is_some_and(|own| own.composite);
            if is_open { ". A double click shows its parts." } else { "" }
        };
        match (selected.next(), selected.len()) {
            (Some(_), more @ 1..) => format!("{} selected", more + 1),
            (own, _) => own
                .copied()
                .or(self.below)
                .and_then(|own| Some(self.diagram.about(own)? + inside(own)))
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
            (Some(sheet), None) if sheet.blocks.is_empty() => Some(if sheet.editable {
                ("Drag parts from the list at the left to here.", None)
            } else {
                ("This component has no parts.", None)
            }),
            (Some(_), None) if document.shown().is_some() => Some(("Only to look at", None)),
            (Some(_), None) => None,
            (None, None) => Some(("The diagram is on its way.", None)),
        }
    }

    /// The choice of the component whose diagram is shown.
    fn choice(&self, cx: &App) -> impl IntoElement + use<> {
        let document = self.document.read(cx);
        let (model, others) = (document.name(), document.others());
        let (own, tests, way) = (document.own(), document.tests(), document.way());
        let last = way.last().cloned().unwrap_or_default();
        let label = short(&last).to_owned();
        let shown = (way.len() > 1).then_some(last);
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
                let menu = menu.scrollable(true).max_h(px(360.0)).item(item(model.clone(), None));
                let menu = if own.is_empty() {
                    menu
                } else {
                    let menu = menu.separator().label("Your own components");
                    own.iter()
                        .fold(menu, |menu, own| menu.item(item(own.clone(), Some(own.clone()))))
                };
                let menu = if tests.is_empty() {
                    menu
                } else {
                    let menu = menu.separator().label("Files with tests");
                    let label = |own: &String| short(own).to_owned();
                    tests
                        .iter()
                        .fold(menu, |menu, own| menu.item(item(label(own), Some(own.clone()))))
                };
                if others.is_empty() {
                    return menu;
                }
                let menu = menu.separator().label("Components of its parts, to look at");
                others
                    .iter()
                    .fold(menu, |menu, own| menu.item(item(own.clone(), Some(own.clone()))))
            })
    }

    /// The way from the model to the component that is shown, if it is another one.
    fn levels(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let document = self.document.read(cx);
        let way = document.way();
        if way.len() < 2 {
            return None;
        }
        let is_library = document.shown().is_some();
        let last = way.len() - 1;
        let soft = cx.theme().muted_foreground;
        let step = |(count, name): (usize, &String)| {
            let label = short(name).to_owned();
            let own = h_flex().gap_1();
            if count == last {
                return own.child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(label));
            }
            // The button goes away with the diagram, and the keyboard should not.
            let (document, focus) = (self.document.clone(), self.focus.clone());
            let button = Button::new(("level", count)).ghost().xsmall().label(label).on_click(
                move |_, window, cx| {
                    window.focus(&focus, cx);
                    document.update(cx, |own, cx| own.up(count, cx));
                },
            );
            own.child(button).child(div().text_color(soft).child("/"))
        };
        let steps: Vec<_> = way.iter().enumerate().map(step).collect();
        let back = Button::new("up")
            .small()
            .icon(IconName::ArrowLeft)
            .label("Back")
            .tooltip("To the diagram that it is in (U)")
            .on_click(cx.listener(|own, _, window, cx| {
                window.focus(&own.focus, cx);
                own.up(cx);
            }));
        let copy = Button::new("own")
            .small()
            .primary()
            .label("Make my own copy")
            .tooltip("A component of your model that you can change, and that this part uses")
            .on_click(cx.listener(|own, _, window, cx| {
                window.focus(&own.focus, cx);
                own.document.update(cx, Document::copy_own);
            }));
        Some(
            h_flex()
                .flex_none()
                .flex_wrap()
                .min_h(px(36.0))
                .px_2()
                .gap_x_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .text_sm()
                .child(back)
                .child(h_flex().flex_1().min_w_0().flex_wrap().gap_1().children(steps))
                .when(is_library, |own| own.child(copy)),
        )
    }

    /// The colours of the domains in the diagram, with their names.
    fn legend(&self, cx: &App) -> gpui::Div {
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

    /// The buttons for changes and for the part that is shown.
    fn tools(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let with = if cx.platform_info().is_mac() { "Cmd" } else { "Ctrl" };
        let open = self.is_changeable(cx);
        let blocks = open && !self.chosen_blocks().is_empty();
        let any = open && !self.selected.is_empty();
        let tool = |id: &'static str, icon, about: String, enabled: bool| {
            Button::new(id).ghost().small().icon(icon).tooltip(about).disabled(!enabled)
        };
        let keys = |about: &str, key: &str| format!("{about} ({with}+{key})");
        h_flex()
            .flex_none()
            .child(
                tool("undo", IconName::Undo, keys("Undo", "Z"), true)
                    .on_click(cx.listener(|own, _, window, cx| own.undo(window, cx))),
            )
            .child(
                tool("redo", IconName::Redo, keys("Redo", "Shift+Z"), true)
                    .on_click(cx.listener(|own, _, window, cx| own.redo(window, cx))),
            )
            .child(
                tool("turn", IconName::RotateCw, "Turn (R)".to_owned(), blocks)
                    .on_click(cx.listener(|own, _, _, cx| own.turn(1, cx))),
            )
            .child(
                tool("rename", IconName::Pencil, "Rename (F2)".to_owned(), blocks)
                    .on_click(cx.listener(|own, _, window, cx| own.rename(window, cx))),
            )
            .child(tool("copy", IconName::Copy, keys("Copy", "C"), blocks).on_click(cx.listener(
                |own, _, _, cx| {
                    own.copy();
                    cx.notify();
                },
            )))
            .child(
                tool(
                    "paste",
                    IconName::ClipboardPaste,
                    keys("Paste", "V"),
                    open && !self.clip.is_empty(),
                )
                .on_click(cx.listener(|own, _, _, cx| own.paste(cx))),
            )
            .child(
                tool("remove", IconName::Trash, "Remove (Delete)".to_owned(), any)
                    .on_click(cx.listener(|own, _, _, cx| own.remove(cx))),
            )
            .child(div().w(px(1.0)).h(px(16.0)).mx_1().bg(cx.theme().border))
            .child(
                tool("smaller", IconName::Minus, "Smaller (-)".to_owned(), true)
                    .on_click(cx.listener(|own, _, _, cx| own.zoom(0.8, cx))),
            )
            .child(
                tool("larger", IconName::Plus, "Larger (+)".to_owned(), true)
                    .on_click(cx.listener(|own, _, _, cx| own.zoom(1.25, cx))),
            )
            .child(
                tool("fit", IconName::Maximize, "Show everything (0)".to_owned(), true)
                    .on_click(cx.listener(|own, _, _, cx| own.fit(cx))),
            )
    }

    fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.trouble = None;
        Document::undo(&self.document, window, cx);
    }

    fn redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.trouble = None;
        Document::redo(&self.document, window, cx);
    }

    /// Where in the canvas something with a size stands that belongs to a place
    /// of the diagram, so that all of it can be seen.
    fn beside(&self, at: Spot, size: Spot) -> (Pixels, Pixels) {
        let Camera { zoom, pan } = self.camera;
        let (width, height) = self.size();
        let left = (at.0 * zoom + pan.0).min(width - size.0 - 8.0).max(8.0);
        let top = (at.1 * zoom + pan.1).min(height - size.1 - 8.0).max(8.0);
        (px(left), px(top))
    }

    /// Why something was not done, near the place where it was tried.
    fn bubble(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        const WIDE: f32 = 320.0;
        let (at, why) = self.trouble.as_ref()?;
        let (left, top) = self.beside((at.0 + 0.6, at.1 + 1.2), (WIDE, 110.0));
        let theme = cx.theme();
        Some(
            div()
                .id("trouble")
                .occlude()
                .absolute()
                .left(left)
                .top(top)
                .max_w(px(WIDE))
                .px_3()
                .py_2()
                .rounded_md()
                .border_1()
                .border_color(theme.danger)
                .bg(theme.popover)
                .text_color(theme.popover_foreground)
                .text_sm()
                .shadow_md()
                .child(why.clone())
                .on_click(cx.listener(|own, _, _, cx| {
                    own.trouble = None;
                    cx.notify();
                })),
        )
    }

    fn field(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        const WIDE: f32 = 150.0;
        let own = self.naming.as_ref()?;
        let (left, top) = self.beside(own.at, (WIDE, 28.0));
        let input = Input::new(&own.input).small();
        // The field has a use of its own for this key.
        let close = cx.listener(|own, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                own.cancel(window, cx);
                cx.stop_propagation();
            }
        });
        let own = div().occlude().absolute().left(left).top(top).w(px(WIDE));
        Some(own.capture_key_down(close).child(input))
    }

    fn picture(&self, cx: &App) -> Picture {
        let mut ghosts: Vec<Ghosts> = self.waiting.iter().map(|own| own.ghosts.clone()).collect();
        ghosts.push(self.shadow());
        if let Some((block, cell)) = &self.drop {
            let place = self.grid.place(*cell, block.size);
            ghosts.push(Ghosts { blocks: vec![(block.clone(), place)], wire: None });
        }
        Picture {
            diagram: self.diagram.clone(),
            selected: self.selected.clone(),
            marks: self.marks.clone(),
            below: self.below,
            camera: self.camera,
            inks: Inks::of(cx),
            ghosts,
            offered: self.offered(),
            port: match self.hand {
                Hand::Wire { goal: Some(super::hand::Goal::Port(own)), .. } => Some(own),
                Hand::Wire { from, .. } => Some(from),
                _ => self.over,
            },
            frame: match self.hand {
                Hand::Frame { from, to, .. } if from != to => Some(Area::between(from, to)),
                _ => None,
            },
        }
    }

    /// The canvas with everything that the mouse does.
    fn stage(&self, cx: &mut Context<Self>) -> impl IntoElement + Styled + use<> {
        let picture = self.picture(cx);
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
        div()
            .id("diagram")
            .size_full()
            .cursor(self.cursor())
            .on_any_mouse_down(cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::mouse_up))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|own, _, _, cx| {
                    own.let_go();
                    own.drop = None;
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(Self::pinch))
            .on_drag_move(cx.listener(|own, event, _, cx| own.drag_over(event, cx)))
            .on_drop(cx.listener(Self::dropped))
            .child(drawing)
    }

    /// Everything that keys do here.
    fn with_keys<E: InteractiveElement>(own: E, cx: &mut Context<Self>) -> E {
        use actions as a;
        own.key_context(PLACE)
            .on_action(cx.listener(|own, _: &a::Remove, _, cx| own.remove(cx)))
            .on_action(cx.listener(|own, _: &a::Turn, _, cx| own.turn(1, cx)))
            .on_action(cx.listener(|own, _: &a::TurnBack, _, cx| own.turn(3, cx)))
            .on_action(cx.listener(|own, _: &a::Rename, window, cx| own.rename(window, cx)))
            .on_action(cx.listener(|own, _: &a::Open, _, cx| own.open(cx)))
            .on_action(cx.listener(|own, _: &a::Up, _, cx| own.up(cx)))
            .on_action(cx.listener(|own, _: &a::Copy, _, cx| {
                own.copy();
                cx.notify();
            }))
            .on_action(cx.listener(|own, _: &a::Cut, _, cx| {
                if own.copy() {
                    own.remove(cx);
                }
            }))
            .on_action(cx.listener(|own, _: &a::Paste, _, cx| own.paste(cx)))
            .on_action(cx.listener(|own, _: &a::Undo, window, cx| own.undo(window, cx)))
            .on_action(cx.listener(|own, _: &a::Redo, window, cx| own.redo(window, cx)))
            .on_action(cx.listener(|own, _: &a::SelectAll, _, cx| {
                let blocks = (0..own.diagram.blocks().len()).map(Item::Block);
                let wires = (0..own.diagram.wires().count()).map(Item::Wire);
                own.select(blocks.chain(wires).collect(), cx);
            }))
            .on_action(cx.listener(|own, _: &a::Cancel, window, cx| own.cancel(window, cx)))
            .on_action(cx.listener(|own, _: &a::MoveLeft, _, cx| own.step((-1, 0), cx)))
            .on_action(cx.listener(|own, _: &a::MoveRight, _, cx| own.step((1, 0), cx)))
            .on_action(cx.listener(|own, _: &a::MoveUp, _, cx| own.step((0, -1), cx)))
            .on_action(cx.listener(|own, _: &a::MoveDown, _, cx| own.step((0, 1), cx)))
            .on_action(cx.listener(|own, _: &a::Larger, _, cx| own.zoom(1.25, cx)))
            .on_action(cx.listener(|own, _: &a::Smaller, _, cx| own.zoom(0.8, cx)))
            .on_action(cx.listener(|own, _: &a::Fit, _, cx| own.fit(cx)))
    }
}

impl Render for DiagramView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let old = self.document.read(cx).undrawn().is_some();
        // An old diagram is paler.
        let stage = div().size_full().child(self.stage(cx)).when(old, |own| own.opacity(0.55));
        let stage = Self::with_keys(stage.track_focus(&self.focus), cx);
        let (tools, bubble, field) = (self.tools(cx), self.bubble(cx), self.field(cx));
        let levels = self.levels(cx);
        let theme = cx.theme();
        let below = v_flex()
            .absolute()
            .left_3()
            .right_3()
            .bottom_2()
            .gap_1()
            .text_xs()
            .items_start()
            // Blocks can be behind these words.
            .children(
                Some(self.about())
                    .filter(|own| !own.is_empty())
                    .map(|own| div().rounded_sm().bg(theme.background.opacity(0.85)).child(own)),
            )
            .child(self.legend(cx).bg(theme.background.opacity(0.85)));
        let note = self.note(cx).map(|(text, why)| {
            let why = why.map_or_default(|own| format!(" {own}"));
            div()
                .absolute()
                .top_2()
                .left_3()
                .right_3()
                .text_sm()
                .text_color(if old { theme.danger } else { theme.muted_foreground })
                .child(format!("{text}{why}"))
        });
        let head = h_flex()
            .flex_none()
            // A narrow panel has the buttons in a second line.
            .flex_wrap()
            .min_h(px(36.0))
            .px_2()
            .gap_x_2()
            .justify_between()
            .border_b_1()
            .border_color(theme.border)
            .text_sm()
            .child(self.choice(cx))
            .child(tools);
        let canvas = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(stage)
            .children(note)
            .child(below)
            .children(field)
            .children(bubble);
        v_flex().size_full().bg(theme.background).child(head).children(levels).child(canvas)
    }
}
