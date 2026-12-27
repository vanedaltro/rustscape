# Model editor

The model editor shows a model as text and as a block diagram, beside each other. A change in one appears in the other. It runs the model and draws its curves, in a browser or as a program for the desktop.

**[Open the editor in your browser](https://vanedaltro.github.io/rustscape/editor/)**. Nothing is installed, and the model is sent nowhere.

The editor is young. [What it cannot do yet](#limits) is at the end of this page.

## A first circuit

1. Choose **New**. The model is empty, and **Undo** brings the old one back.
2. Find a part in the list between the text and the diagram, such as `voltage source`, and drag it into the diagram. Bring a resistor and a reference in the same way.
3. Drag from a port of one part to a port of another one. While you drag, the ports that fit are marked. Every circuit needs one reference.
4. Select the resistor, and change its value in the panel at the right. The unit has a field of its own, for example for `kOhm`.
5. Choose **Run**. Below, choose the variables whose curves you want to see.

The text has all of this too: each part has its line below `components`, and each wire its line below `connections`. You can change either side at any time.

## What it does

- **Text:** colours, mistakes at their place while you type, proposals for names, documentation for the word below the mouse, search and replace.
- **Diagram:** parts can be placed, moved, turned, copied, renamed and removed, and wires drawn. A wire between ports that do not fit is refused, with the reason.
- **Parts:** the whole library and all [packages](packages.md) of the project, found by name, field and description, with their documentation.
- **Parameters:** a field for each parameter of the selected part, with its unit and what it means.
- **Runs:** curves, the last value of each variable, and messages with their places. A long run does not stop you from editing, and can be ended.

The text is the model. It is an ordinary [Scape](language/reference.md) file, and the command line, the libraries and [other editors](editors.md) read it. The place of a block is kept in the comment of its line, as in `% Load at(2, 1) turn(90)`; no other file belongs to it. A diagram also shows some things that can only be changed in the text, such as loops, parts under conditions and what a mechanism consists of.

## Keys

On a Mac, use Cmd where the table says Ctrl, except for proposals.

| Where | Keys | What they do |
|---|---|---|
| Everywhere | Ctrl+Enter | Run the model |
| Text | Ctrl+Space | Propose names. On a Mac also Alt+Escape |
| Text | Ctrl+K, then Ctrl+I | Show the documentation at the cursor |
| Text | Ctrl+F | Search |
| Text | Ctrl+H, on a Mac Cmd+Shift+F | Search and replace |
| Text and diagram | Ctrl+Z, Ctrl+Y, on a Mac Cmd+Z, Cmd+Shift+Z | Undo, redo. Both share one history |
| Text and diagram | Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+A | Copy, cut, paste, select all |
| Diagram | R, Shift+R | Turn the selected parts |
| Diagram | F2 or Enter | Give the selected part a new name |
| Diagram | Arrows | Move the selected parts |
| Diagram | Delete or Backspace | Remove what is selected |
| Diagram | + and -, 0 | Larger, smaller, show everything |
| Diagram | Escape | End what the mouse does, or select nothing |

In the diagram, the wheel moves the view, and with Ctrl it zooms. Dragging with the right or the middle button moves the view too. Dragging from an empty place selects what is inside the frame, and Shift adds to a selection.

## Files

The editor does not open or save files yet, and it keeps nothing when you leave it. **Copy the text into a file before you close it:** click into the text, select all, and copy. To open a model, paste its text in the same way.

## Privacy

The page and its engine run on your computer. The page asks only its own site for files, which are the program, its fonts and the packages; its rules for the browser forbid every other host. Your model is in none of these requests. There are no accounts and no statistics. As with any page, the server that hosts it sees that somebody loaded it.

The program for the desktop contains the engine and all packages, and needs no network.

## Browsers, phones and screen readers

The page needs WebGPU or WebGL 2, which current versions of Chrome, Firefox and Safari have. It loads about 5 MB for the editor and 3 MB for the engine, and only when you open it; no other page of the site loads any of it.

It is made for a computer with a mouse or a touchpad. On a phone, and in a window narrower than 700 pixels, it loads nothing large at first: it says that it needs more room, and offers the page with the text editor. You can still open it there. Touch was not tried.

The editor draws everything itself, so screen readers find little in it. The page that [runs a model](https://vanedaltro.github.io/rustscape/run/) as text works with them, on phones, and without WebGL.

## On the desktop

There is no release yet. In a copy of the repository, with [Rust](https://rustup.rs), this opens the editor:

```sh
just model-editor
```

This builds it with optimisations, its icon and the licences of its parts into `target/editor-program`:

```sh
cargo xtask editor program
```

The program is not signed. If you copy it to another Mac, macOS refuses to open it until you allow it in the settings for privacy and security, and Windows may warn you.

**macOS** needs only the command line tools of Xcode to build it. **Windows** needs the C++ build tools of Visual Studio with the Windows SDK.

**Linux** needs some libraries. To build the program on Debian or Ubuntu:

```sh
sudo apt-get install pkg-config libfontconfig-dev libfreetype-dev \
  libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev
```

To run it, these are enough: `libfontconfig1`, `libfreetype6`, `libxcb1`, `libxkbcommon0`, `libxkbcommon-x11-0`, `libvulkan1`, and a driver for Vulkan, such as `mesa-vulkan-drivers`. It uses Wayland, with `libwayland-client0`, or X11. For an entry in your menu, copy `rustscape-editor.desktop` to `~/.local/share/applications`, `rustscape-editor.svg` to `~/.local/share/icons`, and the program to a folder in your `PATH`.

Only macOS was tried by hand so far. A workflow of the project can build the program for Linux, macOS and Windows, and lets each one open a model, run it and save a copy.

## Limits

- Files, examples and links to share a model are missing.
- Energy accounts, faults and the motion of mechanisms are not shown yet. The page that [runs a model](https://vanedaltro.github.io/rustscape/run/) shows accounts and motion, and the [command line](command-line.md) everything.
- In a browser, a run ends early when it has used the memory that it may have, 512 MB with the engine.
- A text with a mistake has no new diagram. The last good one stays visible, and cannot be changed until the text is right again.
- Block diagrams of other products cannot be read or written.
