# rustscape

An open, multi-domain physical simulation engine in Rust. Describe systems as connected components and equations, then simulate them from Rust, C, C++, Python, Lua or the command line.

**Status: early. Models can be written as text or built from Rust, and simulated with checked units, events and stiff solvers. A library covers electrical, magnetic, mechanical, thermal and signal parts.**

```sh
cargo install --locked --path crates/rustscape-cli
rustscape run docs/tutorial/circuit/rc.scape --stop "10 ms" --interval "2 ms" --record store.vc
```

- [Tutorial](docs/tutorial/README.md): from a circuit to a domain of your own
- [Command line](docs/command-line.md), [language](docs/language/reference.md) and [library](docs/library/README.md)
- [C](docs/bindings/c.md), [C++](docs/bindings/cpp.md), [Python](docs/bindings/python.md) and [Lua](docs/bindings/lua.md), [what all languages share](docs/bindings.md) and [stability of the interface](docs/api-stability.md)
- [Simulation against a deadline](docs/realtime.md): steps with a fixed cost, and C source for them
- [Roadmap](ROADMAP.md): releases, order of work and exit criteria
- [Architecture](docs/architecture.md): how the pieces fit and the main decisions
- [Compatibility](docs/compatibility.md): planned Simscape-language and Verilog-AMS coverage
- [References](docs/references.md): sources, and what remains unconfirmed
- [Contributing](CONTRIBUTING.md): setup, checks and independence rules
- [Conformance suite](conformance/README.md): how results are compared with references
- `openspec/changes/`: requirements, design and tasks for each step

## Licence

[MIT](LICENSE).

rustscape is independent of, and not endorsed by, MathWorks or Accellera. Simscape, Simulink and MATLAB are MathWorks trademarks.
