# Shortcuts for everyday work. Run `just` to list them.

set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

# Crate used by install, uninstall, run and debug. It provides the command
# `rustscape`; the names of the other crates and their binaries are the same.
default_bin := "rustscape-cli"

# The Python that tests the Python package: 3.11 or later
python_command := env("PYTHON", if os() == "windows" { "python" } else { "python3" })

# List the recipes
default:
    @just --list --unsorted

# Install the tools the checks need
[group('setup')]
setup:
    rustup component add clippy rustfmt
    cargo install --locked cargo-deny
    rustup toolchain install nightly-2026-12-06 --profile minimal
    cargo install --locked cargo-public-api@0.53.0
    npm install -g @fission-ai/openspec@2.0.0

# Compile everything in debug mode
[group('build')]
build:
    cargo build --workspace --locked

# Compile everything with optimisations
[group('build')]
release:
    cargo build --workspace --locked --release

# Install an optimised binary into Cargo's bin directory; by default `rustscape`
[group('build')]
install bin=default_bin:
    cargo install --locked --path crates/{{ bin }}

# Install an unoptimised binary with debug information
[group('build')]
install-debug bin=default_bin:
    cargo install --locked --debug --path crates/{{ bin }}

# Install the C and C++ interface below a directory
[group('build')]
c-install prefix:
    cargo xtask c install "{{ prefix }}"

# Remove an installed binary
[group('build')]
uninstall bin=default_bin:
    cargo uninstall {{ bin }}

# Delete build output
[group('build')]
clean:
    cargo clean

# Run a binary in debug mode, for example `just run rustscape-cli check docs/tutorial/circuit`
[group('run')]
run bin=default_bin *args:
    cargo run --locked --package {{ bin }} -- {{ args }}

# Measure how compile time grows with model size
[group('run')]
bench:
    cargo bench --locked --package rustscape-compile --bench ladder

# Open a binary in the debugger
[group('run')]
[unix]
debug bin=default_bin *args:
    cargo build --locked --package {{ bin }}
    {{ if os() == "macos" { "rust-lldb --" } else { "rust-gdb --args" } }} target/debug/{{ if bin == "rustscape-cli" { "rustscape" } else { bin } }} {{ args }}

# Run every check that CI runs
[group('check')]
check:
    cargo xtask check

# Run tests, optionally only those matching a name
[group('check')]
test *filter:
    cargo test --workspace --locked {{ filter }}

# Format the source
[group('check')]
fmt:
    cargo fmt --all
    cargo fmt --manifest-path editor/Cargo.toml

# Run the lints
[group('check')]
lint:
    cargo xtask clippy

# Run the lints and tests of the model editor, and build its page
[group('check')]
check-editor:
    cargo xtask editor

# Run the reference cases and write the compatibility report
[group('check')]
conformance:
    cargo xtask conformance

# Compare generated C code with the engine on all cases; needs a C compiler
[group('check')]
generated-code:
    cargo xtask generated-code

# Write the models that boards run to measure steps; `number` is single or double
[group('run')]
board-cases number="single":
    cargo run --locked --package rustscape-codegen-c --example boards -- boards/cases/{{ number }} {{ number }}

# Write the table of clauses in the page about Verilog-A again
[group('check')]
coverage:
    cargo run --locked --package rustscape-conformance -- --table conformance docs/language/verilog-a.md
    cargo run --locked --package rustscape-conformance -- --table conformance docs/language/verilog.md
    cargo run --locked --package rustscape-conformance -- --table conformance docs/language/mixed-signal.md

# The first run fetches ngspice, OpenVAF and the models, under their own
# licences, into a directory outside the repository, such as `~/models`.
#
# Compare compact models with ngspice and limit their size
[group('check')]
[unix]
validate directory *filter:
    #!/bin/sh
    set -eu
    sh crates/rustscape-vams/tests/ngspice/fetch.sh "{{ directory }}"
    place=$(cd "{{ directory }}" && pwd -P)
    # The licence of the BSIM4 text has to be accepted first.
    [ -f "$place/models/bsim4/bsim4.va" ] && skip= || skip="--skip bsim4"
    NGSPICE="$place/ngspice/bin/ngspice" OPENVAF="$place/tools/openvaf" COMPACT_MODELS="$place/models" \
        cargo test --locked --package rustscape-vams --test ngspice -- \
        --include-ignored --nocapture --test-threads 1 $skip {{ filter }}
    # The same compiler makes libraries with the interface OSDI.
    OPENVAF="$place/tools/openvaf" COMPACT_MODELS="$place/models" \
        cargo test --locked --package rustscape-osdi --test openvaf -- \
        --include-ignored --nocapture --test-threads 1 {{ filter }}

# Write the reference pages of the library again
[group('check')]
library:
    cargo xtask library update

# Format the packages in `packs` and write their reference pages again
[group('check')]
packs:
    cargo xtask packs update

# Compare the public interface with that of the last release
[group('check')]
api:
    cargo xtask api

# Compute the scenario that all languages share, into target/scenario
[group('check')]
scenario:
    cargo run --quiet --locked --package rustscape --example scenario -- target/scenario/rust.txt

# Compare the scenario files of all languages bit for bit
[group('check')]
scenario-compare *files:
    cargo xtask scenario {{ files }}

# Build the Python package and test it in an environment of its own
[group('bindings')]
python *options: scenario
    {{ python_command }} crates/rustscape-python/check.py {{ options }}

# Write the header of the C interface again
[group('check')]
header:
    cargo xtask header update

# Test the C and C++ interface with CMake, pkg-config and sanitizers, below target/c
[group('check')]
c-test:
    cargo xtask c test

# Test the Lua module with Lua 5.4 or LuaJIT, for example `just lua luajit`, and compare its numbers with Rust
[group('check')]
lua interpreter="lua" $LUA_CPATH=("target/lua/" + file_name(interpreter) + "/?." + if os() == "windows" { "dll" } else { "so" }): scenario
    {{ interpreter }} crates/rustscape-lua/build.lua target/lua/{{ file_name(interpreter) }} test
    {{ interpreter }} crates/rustscape-lua/tests/run.lua
    {{ interpreter }} crates/rustscape-lua/examples/scenario.lua target/scenario/{{ file_name(interpreter) }}.txt
    cargo xtask scenario target/scenario/rust.txt target/scenario/{{ file_name(interpreter) }}.txt

# Run the lints on the Lua module, which the other recipes leave empty
[group('check')]
lua-lint:
    cargo clippy --package rustscape-lua --all-targets --features lua54 --locked -- -D warnings
    cargo clippy --package rustscape-lua --all-targets --features luajit --locked -- -D warnings

# Build the pages, the documentation, the gallery and, with wasm-bindgen, the model editor into target/site
[group('build')]
site:
    cargo xtask site

# Build only the page of the model editor into target/editor-site; needs wasm-bindgen
[group('build')]
site-editor:
    cargo xtask site editor

# Build the model editor for this system into target/editor-program, and let it run a model
[group('build')]
editor-program:
    cargo xtask editor program
    cargo xtask editor try

# Open the model editor on the desktop
[group('run')]
[working-directory('editor')]
model-editor:
    cargo run --locked

# Build the pages and compare their engine with the command line; needs Node.js
[group('check')]
site-compare:
    cargo xtask site compare

# Build the pages and show them at http://localhost:8000
[group('run')]
site-serve: site
    {{ python_command }} -m http.server --bind 127.0.0.1 --directory target/site 8000

# Build the documentation and open it
[group('check')]
doc:
    cargo doc --workspace --no-deps --open

# Package the extension for Visual Studio Code with the language server, into `file`
[group('build')]
[unix]
editor file="target/rustscape.vsix":
    #!/bin/sh
    set -eu
    # Messages of the program should not name directories of this computer.
    CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~" cargo build --locked --release --package rustscape-lsp
    mkdir -p editors/vscode/bin
    cp target/release/rustscape-lsp editors/vscode/bin/
    out=$(pwd)/{{ file }}
    cd editors/vscode
    npm ci --ignore-scripts --no-audit --no-fund
    npm run package -- --target "$(node -p 'process.platform + "-" + process.arch')" --out "$out"
