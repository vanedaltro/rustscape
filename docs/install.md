# Install

rustscape runs on Linux, macOS and Windows, as a command, as a library for five languages, and as an editor.

> **Version 0.1.0 is not released yet.** Its files are built and tested, but no page offers them, and nothing is on crates.io, PyPI, LuaRocks or the marketplace of Visual Studio Code. Until then, [build rustscape from its source](#from-the-source), or use it [in your browser](https://vanedaltro.github.io/rustscape/run/) without installing anything.

What a release will have, for Linux and macOS on x86-64 and Arm, and for Windows on x86-64:

| For | What | Needs a compiler |
|---|---|---|
| The command line and editors | A folder with `rustscape` and `rustscape-lsp` | no |
| Drawing models | The [model editor](model-editor.md) for the desktop, on macOS only for Arm | no |
| Python 3.11 or later | A wheel | no |
| C and C++ | A folder with the library, headers, a CMake package and a file for `pkg-config` | only your own |
| Lua 5.4 and LuaJIT | A folder with the module, or a package of LuaRocks that builds it | no; the package needs Rust |
| Rust | Crates | Rust |
| Visual Studio Code | An extension with the language server | no |

## Try it

This works after each way to install the command line. In the folder that you unpacked, or in a copy of the repository with `docs/examples/motor.scape`:

```console
$ rustscape run examples/motor.scape --stop "0.5 s" --interval "0.1 s" --record rotor.w
time [s],rotor.w [rad/s]
0.0,9.248569864543793e-44
0.1,218.39785267009572
0.2,234.14978179440791
0.30000000000000004,235.2166137071637
0.4,235.2888677694539
0.5,235.29376182027463
```

It is a motor that drives a fan, and the first speed is zero but for rounding. The theory agrees: the speed settles at 235.294 rad/s. On another system the last digits can differ. The [tutorial](tutorial/README.md) goes on from here.

## From the source

You need [Rust](https://rustup.rs) 1.98 or later, and on Linux a C compiler as linker, such as that of the package `gcc`. In a copy of the [repository](https://github.com/vanedaltro/rustscape):

```sh
cargo install --locked --path crates/rustscape-cli
```

This builds the command `rustscape`. For the other parts:

| For | See |
|---|---|
| Rust programs | `rustscape = { git = "https://github.com/vanedaltro/rustscape" }` in your dependencies |
| Python | [Build a wheel](bindings/python.md#build-it) |
| C and C++ | [Build the library](bindings/c.md#install) |
| Lua | [Build the module](bindings/lua.md#install) |
| Editors | [The language server and the extension](editors.md) |
| The model editor | [On the desktop](model-editor.md#on-the-desktop) |

A command that Cargo installed cannot write [FMI units](fmi.md) by itself, because the library that goes into them is not there. `cargo xtask fmu install DIRECTORY` builds it, and `--runtime` names it.

## What it needs

| System | Programs, libraries and wheels | Model editor for the desktop |
|---|---|---|
| Linux | glibc 2.28 or later, such as Debian 10, Ubuntu 20.04 or RHEL 8. Systems with musl, such as Alpine, have to build from the source | glibc 2.39 or later, such as Ubuntu 24.04, and [some libraries](model-editor.md#on-the-desktop) |
| macOS | 11 or later | 11 or later, Arm |
| Windows | 10 or later, 64 bits | the same |

Nothing asks for the rights of an administrator, and nothing uses the network, except for `rustscape package install` and `update` when you call them.
