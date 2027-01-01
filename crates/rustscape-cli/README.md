# rustscape-cli

The command `rustscape`: checks, runs, explains, formats and exports models of physical systems.

```sh
rustscape run motor.scape --stop "0.5 s" --interval "0.1 s" --record rotor.w
```

The page about [installing](https://github.com/vanedaltro/rustscape/blob/main/docs/install.md) has programs that need no compiler. With Rust 1.98 or later, `cargo install --locked rustscape-cli` builds the command from this crate.

A command that was built this way cannot do one thing that the finished programs can: `rustscape export` needs a library that is not at crates.io, and [asks for its directory](https://github.com/vanedaltro/rustscape/blob/main/docs/fmi.md).

The [page about the command line](https://github.com/vanedaltro/rustscape/blob/main/docs/command-line.md) describes all commands, and the [tutorial](https://github.com/vanedaltro/rustscape/blob/main/docs/tutorial/README.md) introduces them.

Each version has its [release notes](https://github.com/vanedaltro/rustscape/blob/main/docs/release-notes.md).
