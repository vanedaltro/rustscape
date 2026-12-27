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

Whatever a program can do belongs into `rustscape::session` first, with the same names for all languages; [docs/bindings.md](docs/bindings.md) lists them. The command line and the bindings only translate. `just scenario` and `just scenario-compare` show whether languages compute the same bits. `just python` builds the Python package and tests it in an environment of its own; it needs Python 3.11 or later and installs its tools from PyPI below `target/`.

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

A browser has no threads, clock, files, programs or libraries. Code that all targets share asks for them only where it can go on without them, as `crates/rustscape-solve/src/clock.rs` does.

The examples of the page are listed in `site/run/examples.txt`. `just site-compare` runs all of them with the engine for the browser, in Node.js, and with the command line, and names the variable that differs most where it is by more than the tolerance. None should: the engine computes functions such as `exp` with `libm` on every system, because those of the systems differ in their last digits. `node site/check/parts.mjs` tests parts of the page without a browser. `site/check/page.py` uses the page in a real browser; it needs Playwright. `site/check/site.py` opens all other pages in the same way, and fails if one asks another host for anything or does not fit a telephone.

Pages load nothing from another host.

### The model editor

`editor` is a window with the text and the diagram of a model, for a browser and for the desktop. It is a workspace of its own with its own lock file, so its many crates do not become part of the library; run `cargo` for it inside that directory. `just model-editor` opens it on the desktop. [docs/model-editor.md](docs/model-editor.md#on-the-desktop) names the libraries that Linux needs.

The editor is a part of the site, at the path `editor/`. It needs `wasm-bindgen` in the version of `editor/Cargo.lock`; `WASM_BINDGEN` can name the program. Without it, `just site` still builds everything else, puts a page in the place of the editor that says so, and ends with a note that names the command to install it. `cargo xtask site whole`, which publishes the site, fails instead. `wasm-opt` makes the program smaller if it is there; the published site does without it. The build fails if the program becomes larger with gzip than the limit in `xtask/src/site/editor.rs`, 5.25 MB: that is what a visitor waits for, so make room before you raise it.

`just site-editor` builds only the editor and the page that runs models, whose worker it uses, into `target/editor-site`, and prints the size of each file. Any server for files can show that directory. `editor/check/page.py` uses the page in Chromium, Firefox and WebKit, and needs Playwright; with `SITE=target/site` it uses the editor of the whole site.

`src/document` has the one text of the window with its version, and all that follows from it: messages, the diagram and the component that is shown. A panel reads `Document` and hears of `News`; it never keeps a copy. The text is the only source of truth, so a change in a diagram goes through `Document::change`: the engine answers with edits, and they go into the text as one step of its history. `src/engine/helper.rs` asks the engine about the text. It works on one question at a time, the most urgent first. Whoever asks drops the answer when the text has a new version. A second engine, `Shell::engine`, runs the models, so a long run does not hold up the text. In a browser both are workers with the script of the page that runs models; on the desktop both are threads. `src/catalogue.rs` asks for the whole library in pages when nothing else is asked. The document asks after a short pause in typing, because a large model can take seconds.

`src/diagram` draws the diagram and changes it. `view.rs` has what is selected and every change, `hand.rs` what the mouse does, `actions.rs` the keys, `clip.rs` copying, and `picture.rs` the drawing. Who asks for a change gets a number and hears `News::Done` or `News::Refused` with it, so that the reason of a refusal stands where the change was tried. `symbol` has the drawings of the parts, in lines that belong to this project; a part without one has its name. `src/palette.rs` is the list of parts, and `src/parameters.rs` the panel for the selected one.

`src/desk.rs` is a window without a screen for tests, with a mouse and keys. `cargo test` in `editor` uses it with the real engine, and places and changes every component of the library, which takes about a minute.

`just check-editor` runs the lints for both targets and the tests, and builds the page. It is a part of `just check`, which leaves out what this computer has no tools or libraries for, and says so; with `RUSTSCAPE_REQUIRE_EDITOR=1`, as on GitHub, that is a failure. The first time takes several minutes and about 4 GB.

`just editor-program` packs the program for this system with its icon and licences into `target/editor-program`, and lets it open a model, run it, save a copy and end: `rustscape-editor --trial MODEL COPY [TIME]` does this in the real window, and ends with 0 if all of it worked. The workflow `editor.yml` does the same on Linux, macOS and Windows; it starts by hand and for tags that begin with `editor-v`, and publishes nothing. `editor/assets/icon/make.py` makes the icons from `icon.svg`.

## Dependencies

Linked dependencies must use a licence on the allow-list in `deny.toml`. GPL programs may be run as separate tools, never linked.

The minimum supported Rust version is the latest stable release minus two. It is set once, in `Cargo.toml`.

## Reference data

Numerical work needs a conformance case with an independent reference. See `conformance/README.md`.

## Licence

Contributions are licensed under the [MIT licence](LICENSE).
