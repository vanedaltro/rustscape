//! What keys do in the diagram.

use gpui::{App, KeyBinding, actions};

/// The name of the diagram for bindings of keys.
pub const PLACE: &str = "Diagram";

actions!(
    diagram,
    [
        /// Removes what is selected.
        Remove,
        /// Turns the selected blocks clockwise.
        Turn,
        /// Turns the selected blocks the other way.
        TurnBack,
        /// Asks for a new name of the selected part.
        Rename,
        /// Shows what is in the selected part.
        Open,
        /// Shows again what the present component is in.
        Up,
        /// Keeps the selected parts for pasting.
        Copy,
        /// Keeps the selected parts for pasting and removes them.
        Cut,
        /// Adds the parts that were copied.
        Paste,
        /// Takes the last step back.
        Undo,
        /// Makes a step again that was taken back.
        Redo,
        /// Selects everything.
        SelectAll,
        /// Ends what the mouse does, or selects nothing.
        Cancel,
        /// Moves the selected blocks to the left.
        MoveLeft,
        /// Moves the selected blocks to the right.
        MoveRight,
        /// Moves the selected blocks up.
        MoveUp,
        /// Moves the selected blocks down.
        MoveDown,
        /// Shows everything larger.
        Larger,
        /// Shows everything smaller.
        Smaller,
        /// Shows the whole diagram.
        Fit
    ]
);

/// The keys of the diagram. A page is one program for all systems, so the key
/// beside the letter is chosen while it runs.
pub fn bind_keys(cx: &mut App) {
    let is_mac = cx.platform_info().is_mac();
    let with = |mac: &'static str, other: &'static str| if is_mac { mac } else { other };
    let on = Some(PLACE);
    cx.bind_keys([
        KeyBinding::new("delete", Remove, on),
        KeyBinding::new("backspace", Remove, on),
        KeyBinding::new("r", Turn, on),
        KeyBinding::new("shift-r", TurnBack, on),
        KeyBinding::new("f2", Rename, on),
        KeyBinding::new("enter", Rename, on),
        KeyBinding::new("o", Open, on),
        KeyBinding::new("u", Up, on),
        KeyBinding::new("escape", Cancel, on),
        KeyBinding::new("left", MoveLeft, on),
        KeyBinding::new("right", MoveRight, on),
        KeyBinding::new("up", MoveUp, on),
        KeyBinding::new("down", MoveDown, on),
        KeyBinding::new("+", Larger, on),
        KeyBinding::new("=", Larger, on),
        KeyBinding::new("-", Smaller, on),
        KeyBinding::new("0", Fit, on),
        KeyBinding::new(with("cmd-c", "ctrl-c"), Copy, on),
        KeyBinding::new(with("cmd-x", "ctrl-x"), Cut, on),
        KeyBinding::new(with("cmd-v", "ctrl-v"), Paste, on),
        KeyBinding::new(with("cmd-a", "ctrl-a"), SelectAll, on),
        KeyBinding::new(with("cmd-z", "ctrl-z"), Undo, on),
        KeyBinding::new(with("cmd-shift-z", "ctrl-shift-z"), Redo, on),
        KeyBinding::new("ctrl-y", Redo, on),
    ]);
}
