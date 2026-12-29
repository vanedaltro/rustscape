# Contributing

## Getting started

You need the current stable Rust, `cargo-deny`, `cargo-public-api`, and OpenSpec (which needs Node.js):

```sh
cargo install --locked cargo-deny
rustup toolchain install nightly-2026-12-06 --profile minimal   # only for `cargo xtask api`
cargo install --locked cargo-public-api@0.53.0
npm install -g @fission-ai/openspec@2.0.0
cargo xtask check
```

`cargo xtask check` runs every check that CI runs. Use `cargo xtask <name>` for one of them; `cargo xtask` lists the names. `generated-code` needs a C compiler; `RUSTSCAPE_CC` can name one.

With [just](https://just.systems) installed, `just setup` installs those tools and `just` lists shortcuts for building, installing, debugging and testing. It is optional.

Work follows the changes in `openspec/changes/`, in the order given by `ROADMAP.md`. Requirements of finished changes are in `openspec/specs/`. If a requirement needs to change, change the specification first.

## Independence rules

rustscape must stay legally independent of the products it is compatible with.

**Do not add:**

- MathWorks source code, documentation text, example models or simulator output. This includes source printed in its manuals.
- Text from the Verilog-AMS manual, or a copy of it. Its standard definition files may be added only when unmodified and listed in `xtask/src/provenance.rs`.
- Code from GPL projects, such as OpenVAF.
- PDF files. Link to them.

**Do:**

- Write equations from textbooks or first principles, and cite the source.
- Learn how a feature behaves from public documentation, then describe it in your own words.
- Say so if you have seen the source of a proprietary equivalent. Someone else should write that part.

Every pull request includes a declaration that the work is not derived from proprietary simulator source. A check fails until the box is ticked.

## The library

A component below `crates/rustscape-lang/library/foundation` explains itself in the comment after its header: a title, a description, a line `% Assumptions:` and a line `% Equations:`. Every port and parameter has a comment too. New files are listed in `crates/rustscape-lang/src/model/foundation.rs`.

At least one model below `library/examples` uses each public component. It says how long it runs and what comes out, and a test checks this. The result must be what is written there when it is rounded to the same number of digits:

```
% Run: 20 ms
% Expect: meter.V = 3.30 V
```

The pages in `docs/library` are made from these files and the introductions in `library/about`. `cargo xtask library update` writes them, and `cargo xtask library` fails if something is missing or out of date.

The tables of fluids below `library/foundation/two_phase_fluid/media` are made from published equations in `xtask/src/fluids`. `cargo xtask fluids update` writes them.

## The packs

Each directory in `packs` is an ordinary package, described in [docs/packages.md](docs/packages.md), with the same demands on comments and examples as the library. Its tests are the program `crates/rustscape/tests/pack_NAME`. `cargo xtask packs` checks all of this for every pack: mistakes, format, reference pages, examples and tests. `cargo xtask packs update` formats the models and writes the reference pages. A package that needs others has a lock file with their checksums, so run it after every change in `packs`.

## The public interface

`cargo xtask api` fails if a program that uses the last release might not compile any more. Undo the change, or declare it in `docs/api/breaking.md` with a reason. [docs/api-stability.md](docs/api-stability.md) has the rules.

Whatever a program can do belongs into `rustscape::session` first, with the same names for all languages; [docs/bindings.md](docs/bindings.md) lists them. The command line and the bindings only translate. `just scenario` and `just scenario-compare` show whether languages compute the same bits. `just python` builds the Python package and tests it in an environment of its own; it needs Python 3.11 or later and installs its tools from PyPI below `target/`. `just notebook` computes the notebook of the tutorial as Jupyter does, and `just notebook --write` saves its outputs after a change.

### The C interface

`cargo xtask header update` writes `rustscape.h` from the source of `rustscape-capi`, with its comments. `cargo xtask header` fails if the file is not current, or if programs that were compiled with the last release would not work any more. Allowed are new functions and constants, and new fields at the end of structs that begin with their size, where zero stands for the old behaviour. `rustscape.hpp` is written by hand; extend it together with the C interface.

`just c-test` installs both below `target/c` and tests them from outside. It needs CMake, a C and a C++ compiler and, except on Windows, `make` and `pkg-config`. It takes about a minute after the library is built, and is not part of `just check`.

## The site

`just site` builds everything into `target/site`: the pages in `site`, the engine for the browser from `crates/rustscape-web`, the documentation from `docs` and `packs`, and the gallery and the mechanisms from the results of the command line. It takes less than a minute after the first build; `just site-serve` also shows them. Both need the target `wasm32-unknown-unknown`, which `rustup target add` installs. Built files are not committed. The build fails if the engine needs a function of the browser or becomes larger than the limit in `xtask/src/site/mod.rs`, or if a link, a heading or a file that a page names does not exist.

- `site/plan/documents.toml` has the order of the documentation. Name each new page of `docs` there; packages follow by themselves.
- `site/plan/machines.toml` has the machines of the gallery and the mechanisms: the command, the picture, the text, and the numbers with the range in which the text remains true. The build fails if a result leaves its range.
- `site/plan/frame.html` is what these pages share. Their styles are in `site/pages.css`, and those of all pages in `site/style.css`.
- A Scape example of the documentation gets a link that runs it if it is a whole model. A block of Mermaid with `graph LR` or `flowchart LR` becomes a drawing if it is simple, and otherwise stays text.
- `licences.txt` has the terms of all crates in the engine and of the fonts. The build collects it, and fails if a crate comes without a file with its licence.
- `site/share.png` is what other sites show for a link. `site/check/share.py` makes it from the front page; run it when that changes.

[The engines of the pages](docs/architecture.md#the-engines-of-the-pages) says how large the engine may be and where new code goes.

A browser has no threads, clock, files, programs or libraries. Code that all targets share asks for them only where it can go on without them, as `crates/rustscape-solve/src/clock.rs` does.

The examples of the page are listed in `site/run/examples.txt`. `just site-compare` runs all of them with the engine for the browser, in Node.js, and with the command line, and names the variable that differs most where it is by more than the tolerance. None should: the engine computes functions such as `exp` with `libm` on every system, because those of the systems differ in their last digits. `node site/check/parts.mjs` tests parts of the page without a browser. `site/check/page.py` uses the page in a real browser; it needs Playwright. `site/check/site.py` opens all other pages in the same way, and fails if one asks another host for anything or does not fit a telephone.

Pages load nothing from another host.

### The model editor

`editor` is a window with the text and the diagram of a model, for a browser and for the desktop. It is a workspace of its own with its own lock file, so its many crates do not become part of the library; run `cargo` for it inside that directory. `just model-editor` opens it on the desktop. [docs/model-editor.md](docs/model-editor.md#on-the-desktop) names the libraries that Linux needs.

The editor is a part of the site, at the path `editor/`. It needs `wasm-bindgen` in the version of `editor/Cargo.lock`; `WASM_BINDGEN` can name the program. Without it, `just site` still builds everything else, puts a page in the place of the editor that says so, and ends with a note that names the command to install it. `cargo xtask site whole`, which publishes the site, fails instead. `wasm-opt` makes the program smaller if it is there; the published site does without it. The build fails if the program becomes larger with gzip than the limit in `xtask/src/site/editor.rs`, 5.25 MB: that is what a visitor waits for, so make room before you raise it.

`just site-editor` builds only the editor and the page that runs models, whose worker it uses, into `target/editor-site`, and prints the size of each file. Any server for files can show that directory. `editor/check/page.py` uses the page in Chromium, Firefox and WebKit, and needs Playwright; with `SITE=target/site` it uses the editor of the whole site.

`src/document` has the one text of the window with its version, and all that follows from it: messages, the diagram and the component that is shown. A panel reads `Document` and hears of `News`; it never keeps a copy. The text is the only source of truth, so a change in a diagram goes through `Document::change`: the engine answers with edits, and they go into the text as one step of its history. `src/engine/helper.rs` asks the engine about the text. It works on one question at a time, the most urgent first. Whoever asks drops the answer when the text has a new version. Other engines run the models, so a long run does not hold up the text. In a browser all of them are workers with the script of the page that runs models; on the desktop they are threads. `src/design` searches the best design. Its engine in a browser is a second build, `run/analyses.wasm`, with the feature `analyses` of `crates/rustscape-web`, so that nobody else has to load it; other analyses belong there too. A search works in steps, between which the engine hears other questions, and `RUSTSCAPE_COMMAND=target/debug/rustscape` lets `editor/check/page.py` compare it with the command line. `src/catalogue.rs` has the whole library. In a browser it is the file `catalogue.json`, which `cargo xtask site editor` makes with the example `catalogue` of `crates/rustscape-web`, since the engine takes seconds for it there; `editor/check/page.py` compares it with what the engine says. The desktop asks the engine when nothing else is asked. The document asks after a short pause in typing, because a large model can take seconds.

A model can have several files, each with one component of the user, and the first one runs. `src/document/files.rs` has them, and the way from the model to the component that is open. The text editor shows one file at a time, and going to another one is a step of the same history, so undo also goes back there. Going waits until no change is on its way. "Make my own copy" asks the engine for the texts of a component and of all parts on the way to it, and uses the copies in the model.

`src/work.rs` is a model with its settings: as it is kept, as a link and as files, for which `src/zip.rs` reads and writes zip files. `src/window/files.rs` has the menus, and asks before changes are left. What needs the whole model, such as a run, a file or a link, first calls `Shell::commit` and then waits with `Wait` until the last change is in the text. `web/page.js` does what only a page can: it keeps the last work of each tab in the storage of the browser, where changes that are in no file make room last, takes files, and puts a model behind the `#` of the address, which browsers never send. `src/page.rs` calls it. No request may have anything of a model in it; `editor/check/page.py` looks at every request that arrives at its server. The examples are those of `site/run/examples.txt`, and `build.rs` puts them into the desktop program.

`src/diagram` draws the diagram and changes it. `view.rs` has what is selected and every change, `hand.rs` what the mouse does, `actions.rs` the keys, `clip.rs` copying, and `picture.rs` the drawing. Who asks for a change gets a number and hears `News::Done` or `News::Refused` with it, so that the reason of a refusal stands where the change was tried. `symbol` has the drawings of the parts, in lines that belong to this project; a part without one has its name. `src/palette.rs` is the list of parts, and `src/parameters.rs` the panel for the selected one.

`src/runner.rs` has an engine that runs models, and says what a run gave with `Gave`. `src/window.rs` has two of them, by `Which`: one for the healthy model and one for the same model with the faults that `src/faults.rs` offers for the selected part. A run without faults uses only the first one, and a healthy run is not repeated while its text and `src/settings.rs` stay the same. Chosen faults belong to the window and never change the text.

Every run is watched while it goes on, with `Plan::watch`. `src/engine/mod.rs` has the events for this: `Opened` with the names, columns and inputs, and then a `Picture` with the places of the bodies and the new end of each curve that is shown. The engine sends the next picture only when the window has drawn the last one, which it says with `Wish::Seen`, and never waits for it. What somebody wants during a run is a `Wish` too: a pause, a pace, an input, other curves. In a browser `site/run/worker.js` does this between two parts of a run, since nothing is shared with the page; on the desktop `src/engine/thread.rs` does. At the end the results take the place of all that was shown. `src/inputs.rs` is the line with the inputs of a run.

`src/results` is the panel below. It asks for one variable at a time with `Asked`, keeps the values of both runs in `kept.rs`, and has a page for the curves, the messages, the accounts of energy and the motion. `plot.rs` has the arithmetic of the curves, `chart.rs` draws them, and `curves.rs` has what the mouse does. `src/motion` shows the bodies of a mechanism: `scene.rs` reads what the engine says about them, and `solid.rs` turns them into a picture without the graphics card, so there is no second library for graphics. The crate `editor/canvas` has what works on each point of that picture, because it is compiled for speed and the rest of the page for its size. `water.rs` draws the sea from the list of its waves, and mooring lines. The page of `run --view`, `crates/rustscape/src/session/view/page.html`, does the same with WebGL; both read what `Simulation::motion` describes. `src/save.rs` gives a file to somebody.

`src/cad` is the view of parts from CAD files. `mod.rs` has its state and what it asks the engine, `answers.rs` what the engine says, and `side.rs` the list beside the picture. It has an engine of its own, so a file that needs too much memory ends only this one. A file that somebody opens is only shown at first; `write`, `accept`, `join` and `update` ask for a new text and give it to `Document::take`, which puts the text and the files into the model as one step. The other side is `crates/rustscape-web/src/cad.rs`. `src/motion/stage.rs` is the picture in space with its camera, for this view and for the motion: whoever implements `Staged` gives the scene, may light parts and draw over it, and hears which face was clicked.

`src/document/shapes.rs` has the CAD files of a model. Their bytes are shared and never copied, and each has an id made from its content. They go with a question or a run beside the text; `Helper` and `Runner` tell their engine only what is different since the last time, with `Engine::file`. If an engine ends while it has such files, the help goes on without them and says so. In a browser `web/shapes.js` keeps them in IndexedDB by their ids, because the storage for texts is small, and removes those that no kept work names. `Work::lost` has the ids that were not found, so that keeping the work again does not forget them.

`src/desk.rs` is a window without a screen for tests, with a mouse and keys. `src/window/tests.rs` uses it for whole runs; its ignored test compares the results with those of the command line that `RUSTSCAPE_COMMAND` names. `cargo test` in `editor` uses the real engine, and places and changes every component of the library, which takes about a minute.

`just check-editor` runs the lints for both targets and the tests, and builds the page. It is a part of `just check`, which leaves out what this computer has no tools or libraries for, and says so; with `RUSTSCAPE_REQUIRE_EDITOR=1`, as on GitHub, that is a failure. The first time takes several minutes and about 4 GB.

`just editor-program` packs the program for this system with its icon and licences into `target/editor-program`, and lets it open a model, run it, save a copy and end: `rustscape-editor --trial MODEL COPY [TIME]` does this in the real window, and ends with 0 if all of it worked. The workflow `editor.yml` does the same on Linux, macOS and Windows; it starts by hand and for each release, and publishes nothing. `editor/assets/icon/make.py` makes the icons from `icon.svg`.

## Files of a release

`cargo xtask release` packs the crates, programs and libraries with their licences and checksums, and `.github/workflows/release.yml` does so for all systems. A tag or a person starts it, and it publishes nothing. [docs/releasing.md](docs/releasing.md) has the steps.

Until 0.1.0 is out, the pages say that there is no release. If you change such a sentence, change it in `xtask/src/release/wording.toml` as well, which also has the words for the day of the release; a test compares them.

## Dependencies

Linked dependencies must use a licence on the allow-list in `deny.toml`. GPL programs may be run as separate tools, never linked.

The minimum supported Rust version is the latest stable release minus two. It is set once, in `Cargo.toml`.

## Reference data

Numerical work needs a conformance case with an independent reference. See `conformance/README.md`.

## Licence

Contributions are licensed under the [MIT licence](LICENSE).
