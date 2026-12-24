# Shortcuts for everyday work. Run `just` to list them.

set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

# Crate used by install, uninstall, run and debug. It provides the command
# `rustscape`; the names of the other crates and their binaries are the same.
default_bin := "rustscape-cli"

# List the recipes
default:
    @just --list --unsorted

# Install the tools the checks need
[group('setup')]
setup:
    rustup component add clippy rustfmt
    cargo install --locked cargo-deny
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

# Run the lints
[group('check')]
lint:
    cargo xtask clippy

# Run the reference cases and write the compatibility report
[group('check')]
conformance:
    cargo xtask conformance

# Write the table of clauses in the page about Verilog-A again
[group('check')]
coverage:
    cargo run --locked --package rustscape-conformance -- --table conformance docs/language/verilog-a.md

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

# Write the reference pages of the library again
[group('check')]
library:
    cargo xtask library update

# Build the documentation and open it
[group('check')]
doc:
    cargo doc --workspace --no-deps --open
