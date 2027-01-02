//! The window without a screen and with the real engine, for tests.

use std::time::{Duration, Instant};

use gpui::{
    AppContext as _, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext,
    VisualTestContext,
};
use gpui_component::Root;
use gpui_component::input::EditorState;
use serde_json::Value;

use crate::diagram::DiagramView;
use crate::document::Document;
use crate::engine::Entry;
use crate::palette::Palette;
use crate::parameters::Parameters;
use crate::window::Shell;

/// A window with what it needs.
pub struct Desk<'c> {
    pub document: Entity<Document>,
    pub shell: Entity<Shell>,
    pub cx: &'c mut VisualTestContext,
}

/// Opens the window with its first model.
pub fn open(cx: &mut TestAppContext) -> Desk<'_> {
    // The engine is in a thread that the test does not control.
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::bind_keys(cx);
    });
    let mut opened = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let shell = cx.new(|cx| Shell::new(window, cx));
        opened = Some(shell.clone());
        Root::new(shell, window, cx)
    });
    let shell = opened.unwrap();
    let document = cx.update(|_, cx| shell.read(cx).document().clone());
    // Only the fields of an active window hear that they were left.
    cx.update(|window, _| window.activate_window());
    let mut desk = Desk { document, shell, cx };
    desk.until(|own, _| own.is_checked() && own.is_current());
    let text = desk.text();
    desk.cx.update(|window, cx| text.update(cx, |text, cx| text.focus(window, cx)));
    desk
}

impl Drop for Desk<'_> {
    fn drop(&mut self) {
        crate::engine::end_all();
    }
}

impl Desk<'_> {
    pub fn text(&mut self) -> Entity<EditorState> {
        self.read(|own, _| own.text().clone())
    }

    pub fn read<R>(&mut self, act: impl FnOnce(&Document, &gpui::App) -> R) -> R {
        let document = self.document.clone();
        self.cx.update(|_, cx| act(document.read(cx), cx))
    }

    /// Lets time pass until something is so.
    pub fn until(&mut self, wanted: impl Fn(&Document, &gpui::App) -> bool) {
        let begin = Instant::now();
        loop {
            self.cx.executor().advance_clock(Duration::from_millis(300));
            self.cx.run_until_parked();
            if self.read(&wanted) {
                return;
            }
            assert!(begin.elapsed().as_secs() < 120, "this did not happen: {}", self.said());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn settle(&mut self) {
        self.until(|own, _| own.is_checked() && (own.is_current() || own.undrawn().is_some()));
    }

    pub fn said(&mut self) -> String {
        self.read(|own, _| format!("{:?}\n{}", own.messages(), own.now()))
    }

    /// What the line of buttons says.
    pub fn told(&mut self) -> String {
        self.cx.update(|_, cx| self.shell.read(cx).told(cx).to_string())
    }

    /// Puts the cursor behind a piece of the text.
    pub fn after(&mut self, piece: &str) {
        let at = self.read(|own, _| own.now().find(piece).unwrap() + piece.len());
        let document = self.document.clone();
        self.cx.update(|window, cx| document.update(cx, |own, cx| own.go(at, window, cx)));
    }

    pub fn change(&mut self, action: Value) {
        let document = self.document.clone();
        self.cx.update(|_, cx| document.update(cx, |own, cx| own.change(vec![action.into()], cx)));
    }

    pub fn undo(&mut self) {
        let document = self.document.clone();
        self.cx.update(|window, cx| Document::undo(&document, window, cx));
        self.cx.run_until_parked();
    }

    pub fn blocks(&mut self) -> Vec<String> {
        self.read(|own, _| own.sheet().unwrap().blocks.iter().map(|own| own.name.clone()).collect())
    }

    /// The pieces of the text that are underlined.
    pub fn marked(&mut self) -> Vec<String> {
        let text = self.text();
        self.cx.update(|_, cx| {
            let text = text.read(cx);
            let marks = text.diagnostics().unwrap().iter();
            marks.map(|own| text.text().slice(own.range.clone()).to_string()).collect()
        })
    }

    pub fn panels(&mut self) -> (Entity<DiagramView>, Entity<Palette>, Entity<Parameters>) {
        let shell = self.shell.clone();
        self.cx.update(|_, cx| {
            let (diagram, palette, parameters) = shell.read(cx).panels();
            (diagram.clone(), palette.clone(), parameters.clone())
        })
    }

    /// Lets time pass until everything that was asked of the diagram has an answer.
    pub fn answered(&mut self) {
        let diagram = self.panels().0;
        self.until(|_, cx| !diagram.read(cx).is_waiting());
    }

    /// Where a port or, without a dot, the middle of a block is in the window.
    pub fn place(&mut self, name: &str) -> Point<Pixels> {
        let diagram = self.panels().0;
        self.cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            let own = diagram.read(cx);
            let (block, port) = name.split_once('.').unwrap_or((name, ""));
            let mut blocks = own.drawn().0.blocks().iter();
            let block = blocks.find(|own| own.name == block).unwrap();
            if port.is_empty() {
                return own.window_place(block.middle());
            }
            own.window_place(block.spot(block.ports.iter().find(|own| own.name == port).unwrap()))
        })
    }

    /// Where the middle of a cell of the diagram is in the window.
    pub fn cell(&mut self, cell: (usize, usize)) -> Point<Pixels> {
        let diagram = self.panels().0;
        self.cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            let own = diagram.read(cx);
            own.window_place(own.drawn().1.middle(cell))
        })
    }

    pub fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        let (left, none) = (MouseButton::Left, Modifiers::default());
        self.cx.simulate_mouse_move(from, None, none);
        self.cx.simulate_mouse_down(from, left, none);
        for part in [0.1, 0.5, 1.0] {
            self.cx.simulate_mouse_move(from + (to - from) * part, left, none);
        }
        self.cx.simulate_mouse_up(to, left, none);
    }

    pub fn now(&mut self) -> String {
        self.read(|own, _| own.now().to_owned())
    }

    /// Drags a component from the palette to a cell of the diagram.
    pub fn bring(&mut self, component: &'static str, cell: (usize, usize)) {
        let palette = self.panels().1;
        self.cx.update(|window, cx| {
            let search = palette.read(cx).search().clone();
            search.update(cx, |own, cx| own.set_value(component, window, cx));
            palette.update(cx, Palette::update);
        });
        self.cx.run_until_parked();
        let to = self.cell(cell);
        let from = self.cx.debug_bounds(component).unwrap().center();
        self.drag(from, to);
        self.answered();
    }

    /// Presses keys, where `mod` is the one of the system for commands.
    pub fn keys(&mut self, keys: &str) {
        let is_mac = self.cx.update(|_, cx| cx.platform_info().is_mac());
        let keys = keys.replace("mod-", if is_mac { "cmd-" } else { "ctrl-" });
        self.cx.simulate_keystrokes(&keys);
        self.answered();
    }

    pub fn click(&mut self, name: &str, modifiers: Modifiers) {
        let at = self.place(name);
        self.cx.simulate_mouse_move(at, None, modifiers);
        self.cx.simulate_click(at, modifiers);
    }

    /// The names of the selected parts.
    pub fn chosen(&mut self) -> Vec<String> {
        let diagram = self.panels().0;
        self.cx
            .update(|_, cx| diagram.read(cx).chosen().0.into_iter().map(|own| own.name).collect())
    }

    pub fn trouble(&mut self) -> Option<String> {
        let diagram = self.panels().0;
        self.cx.update(|_, cx| diagram.read(cx).trouble().map(|own| own.to_string()))
    }

    /// Begins an empty model.
    pub fn renew(&mut self) {
        let document = self.document.clone();
        self.cx.update(|_, cx| document.update(cx, Document::renew));
        self.settle();
    }

    /// Lets time pass until the whole catalogue is there.
    pub fn library(&mut self) -> Vec<std::rc::Rc<Entry>> {
        let palette = self.panels().1;
        self.until(|_, cx| palette.read(cx).catalogue().read(cx).is_whole());
        self.cx.update(|_, cx| palette.read(cx).catalogue().read(cx).entries().cloned().collect())
    }
}
