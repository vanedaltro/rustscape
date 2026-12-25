# Compiled compact models

A compact model describes a transistor or a diode with hundreds of equations, and is usually written in Verilog-A. A compiler such as OpenVAF turns it into a library with the Open Source Device Interface (OSDI), which several circuit simulators can load. rustscape loads such libraries in version 0.4 and 0.5 of the interface. Each model in one is a component with electrical terminals, for use beside parts in Scape and Verilog-A.

rustscape also runs [Verilog-A](language/verilog-a.md) itself. That needs no compiler and no trust in native code, and is the better choice for most models. A compiled library is faster for large ones.

- [Use a library](#use-a-library)
- [**Libraries from others**](#libraries-from-others): what you should know before you load one
- [What a component has](#what-a-component-has)
- [Studies](#studies) and [limits](#limits)

# Use a library

```sh
rustscape osdi parts.osdi                            # loads it and shows its models
rustscape run amplifier.scape --osdi parts.osdi      # `amplifier.scape` uses them
rustscape check amplifier.scape --osdi parts.osdi
```

```text
component amplifier
  components
    supply = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
    load = foundation.electrical.elements.resistor(R = {1, 'kOhm'});
    first = diode(is = {2e-15, 'A'}, temperature = {350, 'K'}, results = 'id');
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(supply.p, load.p);
    connect(load.n, first.a);
    connect(first.c, supply.n, ground.V);
  end
end
```

A component has the name of its model. If a name exists twice in a project, that is an error.

| Where | How |
|---|---|
| Command line | `--osdi FILE` for `run` and `check`, also several times |
| Rust | `Project::add_compiled_models`, or `Project::add_path` with a file that ends in `.osdi` |
| Python, C, C++ and Lua | `add_path` with a file that ends in `.osdi` |
| [Editors](editors.md#compiled-models) | A setting of your own in Visual Studio Code, or `rustscape-lsp --osdi FILE`; never a setting of a project |
| Module in Verilog-A in the same project | An instance with the name of the model, like one of a component in Scape |

**Values of the simulator.** A model can ask for a value such as `gmin` with `$simparam`. `--simulator-value gmin=1e-12`, or `Project::set_simulator_value`, gives it. Otherwise the default in the model counts, and a model without a default ends with an error that names the value.

# Libraries from others

**A compiled library is native code. From the moment it is loaded, it can do everything that your program can: read, change, send and delete your files, and start other programs.** rustscape checks what a library says about itself. That finds mistakes, not bad intentions, and no check can change this.

So a library is loaded only if you name its file. This is what counts as naming:

- `--osdi FILE` and `rustscape osdi FILE`
- `add_compiled_models` and `add_path` with the file itself
- `rustscape-lsp --osdi FILE` with a complete path, which the extension for editors makes from your own settings

A library in a directory of models, in a package or in a directory of `--library` is **never** loaded, and not even opened. `check` says so in a note with the code `not-loaded`, and so does the message about a component that is missing. The note is about files that end in `.osdi`; files with other names are ignored without a word.

Before you load a library from somebody else:

1. Prefer the source text of the model, and run it as [Verilog-A](language/verilog-a.md) or compile it yourself.
2. Otherwise, take the library from its author, and compare its checksum with a published one.
3. If you do not know the author, load it only where nothing can be lost: in a virtual machine or a container without your files and without a network. `rustscape osdi` is no safe look at a file, because it loads it, too.

Do not name a library in a script that others run without telling them. A package cannot make rustscape load one, and a library among the files of `check`, `run` or `fmt`, as from the pattern `*`, is refused.

There is no process of its own for a library, as there is for [simulation units](fmi.md#a-process-of-its-own). If the code of a model crashes, rustscape crashes with it.

## What is checked

These become errors that name the file and the model:

- The version of the interface. For any other than 0.4 and 0.5, the message says which one was found and which are supported.
- Counts, sizes, offsets, null pointers, alignment, names and units in the description of a model.
- Writing behind the memory of a device while it is set up.
- Numbers that are infinite or no numbers in results of the model. The solver then tries a shorter step first.
- Fatal errors that a model reports, with its own message.

# What a component has

`rustscape osdi FILE` shows all of this for a library.

| In the model | In the component |
|---|---|
| Terminal | Port of the domain that fits its units: electrical, thermal, or mechanical |
| Parameter of the model or an instance | Parameter with the default of the model and its unit. An array is a row vector, a text is a text |
| `$mfactor` | Parameter `m`, the number of parallel devices |
| Characters that names cannot have | `_` in their place. A name that is taken gets `_` at its end |

Three parameters are always there:

| Parameter | Meaning |
|---|---|
| `temperature` | Temperature of the device; 300.15 K without a value |
| `terminals` | How many terminals are connected, counted from the first. Others are missing for the model (`$port_connected`), which can calculate them itself |
| `results` | A text with the names of results to show, such as `'gm, vth'`. They are then variables of the component |

**Given parameters.** A model can treat a parameter that you set differently from one that you leave out, even if the value is the default. rustscape tells it which parameters you wrote. A parameter whose value comes from another one in your component counts as given.

**Temperature** is a parameter of the device, not of the circuit. A thermal terminal of a model is where it calculates its own heating; its potential is what the model says, usually the difference from the temperature of the device.

**Nodes inside** a model are variables of the component. Two nodes that a model joins, for example because a resistance is zero, become one. This is decided when the model is built, from the parameters, so they cannot change during a run.

**Limits.** Many models limit how far a voltage moves in one iteration (`pnjlim`, `fetlim`). rustscape uses this to help the solver and evaluates the model always at the voltages of the solution. So limits do not change results. For a limiting function with another name there is a warning.

**Steps** end no later than the model asks with `$bound_step`.

**Messages** of a model appear like those of Verilog-A. `$finish` ends a run, and `$stop` pauses it.

# Studies

- Sweeps, fits and sensitivities can use several threads. Each run has devices of its own.
- Linear models and frequency responses use the derivatives that the library calculates.
- [Noise](language/verilog-a.md) of models counts, white and with a power of the frequency.
- Models with compiled devices cannot be exported, nor run with a fixed cost, because they need the library.

# Limits

These are errors, never silent:

- Noise from a table, in an analysis of noise. Other analyses work.
- A terminal whose units fit no domain.
- A charge that depends on others only at some voltages, or that begins to change only later in a run.

# What was compared

The tests of the crate `rustscape-osdi` compile models and compare them with the same model as Verilog-A in rustscape: the operating point, a sweep, small signals, noise and a transient.

| Libraries | Version | Models |
|---|---|---|
| Written in C for the tests | 0.4 and 0.5 | A diode with a node inside and a charge, a transistor with noise |
| Compiled by OpenVAF 23.5.0 | Its code; it writes version 0.3, which rustscape refuses, so a part of the test gives it the form of 0.4 and 0.5 | A diode and the transistor PSP |

No library that a compiler wrote in version 0.4 or 0.5 was available. Please [report](../CONTRIBUTING.md) what does not work with one.
