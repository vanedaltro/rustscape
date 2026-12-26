//! What only the page needs: keys of a Mac and a word to the page around it.

use gpui::{App, KeyBinding, NoAction};
use gpui_component::input;
use js_sys::{Function, Reflect};
use wasm_bindgen::{JsCast as _, JsValue};

/// Adds keys. The page is one program for all systems, so those of a Mac are
/// chosen while it runs. What a browser uses itself, such as Cmd+R, stays with it.
pub fn bind_keys(cx: &mut App) {
    const INPUT: Option<&str> = Some("Input");
    // Without an action the browser pastes, which needs no permission.
    cx.bind_keys(["ctrl-v", "cmd-v"].map(|keys| KeyBinding::new(keys, NoAction, INPUT)));
    if !cx.platform_info().is_mac() {
        return;
    }
    cx.bind_keys([
        KeyBinding::new("cmd-c", input::Copy, INPUT),
        KeyBinding::new("cmd-x", input::Cut, INPUT),
        KeyBinding::new("cmd-a", input::SelectAll, INPUT),
        KeyBinding::new("cmd-z", input::Undo, INPUT),
        KeyBinding::new("cmd-shift-z", input::Redo, INPUT),
        KeyBinding::new("cmd-f", input::Search, INPUT),
        KeyBinding::new("cmd-shift-f", input::Replace, INPUT),
        KeyBinding::new("cmd-left", input::MoveHome, INPUT),
        KeyBinding::new("cmd-right", input::MoveEnd, INPUT),
        KeyBinding::new("cmd-up", input::MoveToStart, INPUT),
        KeyBinding::new("cmd-down", input::MoveToEnd, INPUT),
        KeyBinding::new("shift-cmd-left", input::SelectToStartOfLine, INPUT),
        KeyBinding::new("shift-cmd-right", input::SelectToEndOfLine, INPUT),
        KeyBinding::new("cmd-shift-up", input::SelectToStart, INPUT),
        KeyBinding::new("cmd-shift-down", input::SelectToEnd, INPUT),
        KeyBinding::new("alt-left", input::MoveToPreviousWord, INPUT),
        KeyBinding::new("alt-right", input::MoveToNextWord, INPUT),
        KeyBinding::new("alt-shift-left", input::SelectToPreviousWordStart, INPUT),
        KeyBinding::new("alt-shift-right", input::SelectToNextWordEnd, INPUT),
        KeyBinding::new("alt-backspace", input::DeleteToPreviousWordStart, INPUT),
        KeyBinding::new("alt-delete", input::DeleteToNextWordEnd, INPUT),
        KeyBinding::new("cmd-backspace", input::DeleteToBeginningOfLine, INPUT),
    ]);
}

/// Tells the page that the window is drawn, or why there is none. See `web/start.js`.
pub fn opened(trouble: Option<&str>) {
    let told = Reflect::get(&js_sys::global(), &"editorOpened".into());
    if let Some(told) = told.ok().and_then(|own| own.dyn_into::<Function>().ok()) {
        let _ = told.call1(&JsValue::NULL, &trouble.map_or(JsValue::NULL, JsValue::from));
    }
}
