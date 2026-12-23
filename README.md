# rustscape

An open, multi-domain physical simulation engine in Rust. Describe systems as connected components and equations, then simulate them from Rust, C, C++, Python, Lua or the command line.

**Status: early. Models can be built and simulated from Rust, with checked units, events and stiff solvers. There is no modelling language, component library or command line yet.**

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
