# Install

rustscape runs on Linux, macOS and Windows, as a command, as a library for five languages, and as an editor.

> **Version 0.1.0** was released on 2027-01-01. The [release notes](release-notes.md) say what works and what is known not to work. All files are on the [page of the release](https://github.com/vanedaltro/rustscape/releases/tag/v0.1.0). You can also use rustscape [in your browser](https://vanedaltro.github.io/rustscape/run/) without installing anything.

| For | Files at the release |
|---|---|
| Linux, x86-64 | `rustscape-0.1.0-x86_64-unknown-linux-gnu.tar.gz` |
| Linux, Arm | `rustscape-0.1.0-aarch64-unknown-linux-gnu.tar.gz` |
| macOS, Apple processors | `rustscape-0.1.0-aarch64-apple-darwin.tar.gz` |
| macOS, Intel processors | `rustscape-0.1.0-x86_64-apple-darwin.tar.gz` |
| Windows, x86-64 | `rustscape-0.1.0-x86_64-pc-windows-msvc.zip` |

Other files end in the same names of systems: `rustscape-editor-` is the [model editor](model-editor.md#on-the-desktop), `rustscape-c-` the library for C and C++, and `rustscape-lua5.4-` and `rustscape-luajit-` the module for Lua. The files that end in `.whl` are for Python, and those that end in `.vsix` for Visual Studio Code.

## The command line and the language server

On Linux and macOS, with the name of the file for your system:

```sh
file=rustscape-0.1.0-x86_64-unknown-linux-gnu
curl -LO https://github.com/vanedaltro/rustscape/releases/download/v0.1.0/$file.tar.gz
tar -xzf $file.tar.gz
cd $file
bin/rustscape --version
```

On Windows, in PowerShell:

```text
$file = "rustscape-0.1.0-x86_64-pc-windows-msvc"
curl.exe -LO "https://github.com/vanedaltro/rustscape/releases/download/v0.1.0/$file.zip"
Expand-Archive "$file.zip" .
cd $file
bin\rustscape.exe --version
```

The folder can lie anywhere. Keep `bin` and `lib` beside each other, and add `bin` to your `PATH` to call `rustscape` without its folder.

To see whether a file is the one that was tested, put `SHA256SUMS` from the release beside it:

```sh
sha256sum --check --ignore-missing SHA256SUMS         # Linux
shasum -a 256 --check --ignore-missing SHA256SUMS     # macOS
```

In PowerShell, `Get-FileHash FILE` shows the number to compare.

The programs have no signature of Apple or Microsoft. If a browser loaded the file, macOS refuses to start the programs until you allow it: `xattr -d com.apple.quarantine bin/* lib/*`. Files that `curl` loaded start at once. Windows may show a warning, where "More info" leads to "Run anyway".

## Languages and editors

| For | Install |
|---|---|
| Python | `pip install rustscape`; see [Python](bindings/python.md) |
| Rust | `cargo add rustscape` in your project |
| The command line from crates.io, with Rust | `cargo install --locked rustscape-cli` |
| C and C++ | Unpack the file `rustscape-c-`; see [C](bindings/c.md#install) |
| Lua, without a compiler | Unpack the file for your Lua, and put its folder into `LUA_CPATH`; see [Lua](bindings/lua.md#install) |
| Lua, with Rust | `luarocks install rustscape` |
| Visual Studio Code | `code --install-extension FILE.vsix` with the file for your system; see [editors](editors.md#visual-studio-code) |
| Other editors | `rustscape-lsp` is in `bin` beside `rustscape` |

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
