# Model editor

The model editor shows a model as text and as a block diagram, beside each other. A change in one appears in the other. It runs the model and draws its curves, in a browser or as a program for the desktop.

**[Open the editor in your browser](https://vanedaltro.github.io/rustscape/editor/)**. Nothing is installed, and the model is sent nowhere.

The editor is young. [What it cannot do yet](#limits) is at the end of this page.

## A first circuit

1. Choose **File**, then **New**. The model is empty. If the old one has changes that are in no file, you are asked first.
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
- **Runs:** curves grouped by unit, the last value of each variable, and messages that lead to their place. The wheel zooms the curves. Tolerances, method, fixed step and recording interval have fields of their own. A long run does not stop you from editing, and can be ended.
- **Energy:** what each part stored, turned into heat and passed on.
- **Motion:** the bodies of a mechanism, to play, turn and follow, joined with the time of the curves.
- **Faults:** for the selected part, [how it fails](faults.md), when, and how strongly. The curve with the fault is drawn beside the healthy one. This belongs to the window and does not change the text.
- **Parts inside parts:** a double click opens a part that consists of others, or a mechanism. Parts of the library are only to look at; **Make my own copy** turns one into a component of yours, which the model then uses.

The text is the model. It is an ordinary [Scape](language/reference.md) file, and the command line, the libraries and [other editors](editors.md) read it. The place of a block is kept in the comment of its line, as in `% Load at(2, 1) turn(90)`; no other file belongs to it. A diagram also shows some things that can only be changed in the text, such as loops and parts under conditions. Bodies and joints of a mechanism can be moved, turned and set in the diagram, but added, removed and connected only in the text.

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
| Diagram | O | Open the selected part, like a double click |
| Diagram | F2 or Enter | Give the selected part a new name |
| Diagram | Arrows | Move the selected parts |
| Diagram | Delete or Backspace | Remove what is selected |
| Diagram | + and -, 0 | Larger, smaller, show everything |
| Diagram | Escape | End what the mouse does, or select nothing |

In the diagram, the wheel moves the view, and with Ctrl it zooms. Dragging with the right or the middle button moves the view too. Dragging from an empty place selects what is inside the frame, and Shift adds to a selection.

## Files

The menu **File** opens and saves models. A model of one component is a file that ends in `.scape`. One with components of your own, such as copies of parts, is a `.zip` with one file for each. You can also drop files on the page. **Examples** has models of each field. Results can be saved as comma-separated values.

A browser keeps the last work of each tab by itself, so it is there again after a reload or a crash; the menu **File** lists earlier work. This is no replacement for a file: when the storage of the browser is full, the oldest work goes first, and deleting the data of the site deletes all of it. The program for the desktop does not keep anything by itself, but asks before it closes.

A **link** contains the whole model with its settings, so whoever has the link has the model. A model with more than 32,000 letters in its link needs a file.

## Privacy

The page and its engine run on your computer. The page asks only its own site for files, which are the program, its fonts and the packages; its rules for the browser forbid every other host. Your model is in none of these requests. A link has the model behind its `#`, a part of the address that browsers do not send. The work that the browser keeps stays in this browser. There are no accounts and no statistics. As with any page, the server that hosts it sees that somebody loaded it.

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

This builds it with optimisations, its icon and the licences of its parts into `target/editor-program`, and packs it into `target/release-files`:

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

A workflow of the project builds the program for Linux, macOS and Windows, and lets each one open a model, run it and save a copy, with the same results. Nobody has used it by hand on Linux or Windows yet.

## Limits

- Faults cannot be written into the text of the model from here.
- Motion is shown after a run, not during it.
- Shapes and assemblies from [CAD files](cad.md) cannot be used in the browser yet.
- In a browser, a run ends early when it has used the memory that it may have, 512 MB with the engine.
- A text with a mistake has no new diagram. The last good one stays visible, and cannot be changed until the text is right again.
- Block diagrams of other products cannot be read or written.
