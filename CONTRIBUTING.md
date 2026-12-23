# Contributing

## Getting started

You need the current stable Rust, `cargo-deny`, and OpenSpec (which needs Node.js):

```sh
cargo install --locked cargo-deny
npm install -g @fission-ai/openspec@2.0.0
cargo xtask check
```

`cargo xtask check` runs every check that CI runs. Use `cargo xtask <name>` for one of them; `cargo xtask` lists the names.

With [just](https://just.systems) installed, `just setup` installs those tools and `just` lists shortcuts for building, installing, debugging and testing. It is optional.

Work follows the changes in `openspec/changes/`, in the order given by `ROADMAP.md`. If a requirement needs to change, change the specification first.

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

## Dependencies

Linked dependencies must use a licence on the allow-list in `deny.toml`. GPL programs may be run as separate tools, never linked.

The minimum supported Rust version is the latest stable release minus two. It is set once, in `Cargo.toml`.

## Reference data

Numerical work needs a conformance case with an independent reference. See `conformance/README.md`.

## Licence

Contributions are licensed under the [MIT licence](LICENSE).
