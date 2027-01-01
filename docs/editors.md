# Editors

`rustscape-lsp` gives editors what the engine knows about a project in Scape, Verilog-A and Verilog-AMS. It speaks the language server protocol through its standard input and output, never uses the network, and changes no files itself.

| Feature | Scape | Verilog-A and Verilog-AMS |
|---|---|---|
| Mistakes in syntax, names and units while you type | yes | yes |
| Mistakes in structure, such as a missing equation or reference | yes, without a simulation | not for a module alone |
| Completion | names, parts, parameters, sections, units | names, ports, parameters, macros |
| Units and descriptions over a name | yes | yes, from `units` and `desc` |
| Definition and references | yes | yes, also of macros |
| New names in all files | yes, with the file of a component | yes, except macros |
| Tests of models | [mistakes, runs and failures](#tests-of-models) | their modules in models that are tested |
| Formatting | the style of `rustscape fmt` | only indentation and blanks at line ends |

Names are followed across both languages: if a parameter of a module gets a new name, the components that set it change as well.

## Tests of models

In files such as `motor.test.toml`, [tests of models](model-tests.md) have this:

- **Mistakes** while you type, with the codes and messages of `rustscape test`: in the form of the file, in the names and units of limits, curves and values, and models that are missing or wrong. A mistake of the model itself stands once, at the first test that it stops. What only a run finds, such as a stored curve that is missing, comes after a run.
- **Commands above lines** that run all tests of the file, one test or one of its cases, and then say how it ended. They are a *code lens* of the protocol.
- **Failures** as messages at the line of the limit or curve, with the value and the time. They go as soon as the file, a model or a stored curve changes, whether in the editor or outside.
- **Completion** of names of variables, inputs and parameters with their units, of measures such as `max`, of keys and of methods. While a model has a mistake, the names of before are proposed.

Tests run only when you ask for them. They run one after the other beside everything else that the server does, so that answers do not wait for them. The editor shows how many have ended and can cancel them. A change ends a run too, because its results would be about something else.

The server writes no files, so `rustscape test --update` is the way to store curves. It has no documentation over names and no new names in files with tests.

In Visual Studio Code, there are also the commands `Rustscape: Run all tests of models` and `Rustscape: Run the tests of this file`. The numbers are those of `rustscape test` to the last digit.

## Visual Studio Code

The [release](install.md) has a file that ends in `.vsix` for each system, with the server inside. `code --install-extension FILE` installs it.

This makes such a package for your computer from a copy of the repository:

```sh
just editor
code --install-extension target/release-files/rustscape-*.vsix
```

This needs Node.js with `npm`, which fetches the packages that the extension uses. The workflow of a release tests the packed extension on Linux, macOS and Windows.

## Other editors

Any editor with support for language servers can use the program. It is in the folder of the [command line](install.md). Let the editor start `rustscape-lsp` for files that end in `.scape`, `.ssc`, `.va` and `.vams`, and in `.test.toml` for tests.

Editors that show a code lens can run tests with it. Others can send the request `workspace/executeCommand` with the command `rustscape.runTests`. Its arguments are the URI of a file, the name of a test and the name of a case; each can be left out from the end, and without any, all tests in the project run. The answer comes at the end: the report of [`rustscape test --format json`](command-line.md#json), with the lines for people in `text`. `$/cancelRequest` and `window/workDoneProgress/cancel` end a run, whose request then has the error -32800. The error -32801 says that a change ended it. Failures are ordinary messages, which every editor shows.

## Settings

Without settings, every folder that is open is the root of the names in it, as with `rustscape check`. In Visual Studio Code the names begin with `rustscape.`. Other editors send them as `initializationOptions`, or later in the section `rustscape`.

| Setting | Means | Option of `rustscape` |
|---|---|---|
| `roots` | Directories of the project, instead of the open folders | first argument |
| `libraries` | Directories with more definitions, and with files to include; [netlists](spice.md#parts-in-verilog) whose parts modules in Verilog use, by their files | `--library` |
| `verilog` | Files in Verilog-A whose modules components use | `--verilog` |
| `disciplines` | A domain for each discipline without its own | `--discipline` |
| `robots` | Robots in URDF that components use by the name of the robot | `--robot` |
| `meshes` | The folder with the files of their meshes, which are left out without it. No file outside it is read | `--meshes` |
| `units` | Simulation units that components use, as `FILE` or `NAME=FILE` | `--unit` |
| `osdiLibraries` | Libraries of compiled compact models, only in your own settings; see below | `--osdi` |

Paths begin at the first folder:

```json
{
  "rustscape.roots": ["models"],
  "rustscape.verilog": ["verilog/leak.va"],
  "rustscape.robots": ["robots/arm.urdf"],
  "rustscape.meshes": "robots",
  "rustscape.units": ["engine=units/engine.fmu"]
}
```

Of a unit, only the description is read, and no code in it runs. Its component can be read as a text in Scape through the definition of its name, but not changed.

### Compiled models

A library of compiled models (`.osdi`) is native code. It can do anything that you can do, as soon as it is loaded, so **opening a folder never loads one**: neither a library in the folder nor a setting that comes with it.

In Visual Studio Code, name the libraries that you trust with complete paths in your own settings. The editor ignores this setting in the settings of a folder:

```json
{
  "rustscape.osdiLibraries": ["/opt/models/diode.osdi"]
}
```

For other editors, start the server with `rustscape-lsp --osdi /opt/models/diode.osdi`, once with `--osdi` for each library. The server ignores libraries in the settings that an editor sends, because it cannot know whether they come from a project, and refuses paths that are not complete. If your editor takes the command of a server from files in a project, allow that only for projects that you trust.

## New names

A new name is tried before anything changes. The server refuses it with a reason if

- the name is invalid, or something else already has it where it would be used
- a use would then mean something else, or the project would have a new mistake
- the name belongs to the library, a directory or a macro
- a mistake in the syntax hides what a use of the old name means

If the main definition of a file gets a new name, its file does too, because the name of a file is part of the name of a component. Editors that cannot rename files get a refusal in this case.

## Limits

- A file that ends in `.vams` is checked as a program of its own unless another program of the project includes it. Then, like files that end in `.vh`, it shows mistakes only as a part of that program.
- Netlists are read for modules in Verilog, in the dialect of ngspice. Their subcircuits are unknown as components in Scape; `rustscape check` knows them.
- Files in purely digital Verilog (`.v`) are not looked at. `rustscape check` finds their mistakes.
- Models with simulation units or compiled models are not solved for their start, because that would run native code. Mistakes that show only there are found by `rustscape check --model`.
- Names of robots, compiled models and their ports have no description and no definition to go to.
- A change of a robot is noticed if its file ends in `.urdf` and is in an open folder, and one of a unit if it is in an open folder. For other places, for the files of meshes, and for libraries of compiled models, use the command `Rustscape: Restart the language server`.
- The search for mistakes that need the whole equation system, such as equations that contradict each other, leaves out models with more than 5,000 unknowns, and models so large that building them takes seconds. `rustscape check --model` has much wider limits.
- To look for mistakes in open tests, the server builds their models. For a very large model, this takes seconds, but holds up nothing else.
- Unsaved texts of models in Scape, tests and stored curves count for tests. Those of Verilog-A and netlists do not, until you save them.
- Files outside of the project show mistakes only while they are open.
- A new name in Verilog-A does not reach text that `` `ifdef `` and similar directives leave out.

## Speed

After a change, only the file itself and those that can notice the change are looked at again. In a generated project of 1,000 files, the messages for a changed file arrived after 2.5 ms (median of 61 changes, longest 10 ms), on a computer with an Apple processor that was busy with other work. Repeat it with

```sh
cargo test --release -p rustscape-lsp --test latency -- --nocapture
```

The requirement is 100 ms, and the same test checks it.
