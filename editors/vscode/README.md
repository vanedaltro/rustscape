# Rustscape for Visual Studio Code

Support for physical models in Scape (`.scape`, `.ssc`), Verilog-A (`.va`) and Verilog-AMS (`.vams`):

- mistakes in syntax, units and structure while you type, without a simulation
- completion of names, parameters and units
- units and descriptions when the pointer is over a name
- definitions, references and new names, across files and both languages
- formatting
- [tests of models](https://github.com/vanedaltro/rustscape/blob/main/docs/model-tests.md) in files such as `motor.test.toml`: mistakes while you type, commands above each test that run it, and failures at their lines

The extension starts the program `rustscape-lsp`, which works without a network. The packages of a release contain it, as does one that was made with `just editor`. Otherwise, install it with `just install rustscape-lsp`, or set `rustscape.server.path`.

[The page about editors](https://github.com/vanedaltro/rustscape/blob/main/docs/editors.md) describes the settings and the limits.

Opening a folder never runs code in it. Tests run only when you ask for them. Libraries of compiled models are loaded only if you name them in `rustscape.osdiLibraries` in your own settings.
