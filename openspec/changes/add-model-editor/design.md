# Design

## Context

GPUI 0.3 draws in a browser with WebGPU, or WebGL 2 where that is missing. Without its threads it builds with stable Rust and needs no special headers, so GitHub Pages can serve it. Its component library has a code editor. Both have the licence Apache-2.0.

## Goals / Non-Goals

**Goals:**

- Every part of the library, of the packages and of mechanisms can be found, placed, connected and run.
- A model made in the diagram is an ordinary file that every other tool reads.

**Non-Goals:**

- Accounts, storage on a server, or work of several people on one model.
- Reading or writing the block diagrams of other products.
- A phone. The page says so there and offers the page with the text editor.

## Decisions

- **The text is the model.** The diagram is made from the text, and a change in the diagram is a small change of the text. Comments and layout of the text stay. There is no second file that could differ.
- **Places of blocks are hints in the text,** in the form that `rustscape diagram` reads already: `at(COLUMN, ROW)` and `turn(90|180|270)` at the end of the comment. A block without one is placed automatically.
- **Some things are only shown:** inherited parts, loops, parts under conditions, single elements of arrays, and what a mechanism consists of. A change of them is refused with a reason, and the text remains the way to do it.
- **Changes of diagrams are a crate without a window.** It takes a text and an action and returns changes of the text, so it is tested without a browser, and other editors can use it.
- **The engine runs in its own worker,** as on the page with the text editor and with the same file. A long run cannot stop the editor, and can be ended.
- **The editor has its own workspace and lock file.** GPUI brings about 400 crates, and nobody who builds the engine has to load or compile them.
- **Desktop and browser are one program.** The parts that differ are opening and saving files, and how the engine is reached.
- **Symbols are our own.** They follow public standards for schematics where there is one, and no drawing of another product is used.

## Risks / Trade-offs

- The page is several megabytes. The engine loads when the editor opens, because messages and completion need it, and a second one loads at the first run, so that a long run does not block editing. The page of the editor itself loads only on request, shows its progress, and the build fails above 5.25 MB with gzip. The engine adds about 2.8 MB.
- GPUI is young and changes. Its version is fixed exactly.
- Text drawn on a canvas is hard for screen readers. The page with the text editor stays, and the editor links to it.
- A text with a mistake has no complete diagram. The last good diagram stays visible and cannot be changed until the text is right again.
- Three licences are new to the project: 0BSD, CC0-1.0 and BSL-1.0. All permit use under MIT, and are allowed only for the editor. Programs for the desktop also need three libraries under MPL-2.0, which asks only to keep changes of those libraries open. The page has none of them.
