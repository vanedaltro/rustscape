# rustscape-lsp

A language server for models in Scape, Verilog-A and Verilog-AMS. It shows editors mistakes in syntax, units and structure while somebody types, completes and renames names, and formats.

The page about [installing](https://github.com/vanedaltro/rustscape/blob/main/docs/install.md) has programs that need no compiler. With Rust 1.98 or later, `cargo install --locked rustscape-lsp` builds the server from this crate.

It speaks the language server protocol through its standard input and output, never uses the network, and changes no files itself. The page about [editors](https://github.com/vanedaltro/rustscape/blob/main/docs/editors.md) has the settings. The extension for Visual Studio Code contains the server.

The crate is made for this program. Its interface as a library can change in every release.

Each version has its [release notes](https://github.com/vanedaltro/rustscape/blob/main/docs/release-notes.md).
