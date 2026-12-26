# Compile Verilog-A into libraries for other simulators

## Why

rustscape runs Verilog-A itself and loads libraries with the interface OSDI, but it cannot make one. Whoever develops a model in rustscape and wants to use it in ngspice needs a second compiler. Libraries in version 0.3 of the interface, which ngspice since version 43 and older compilers use, are refused, and no library that a compiler wrote in 0.4 or 0.5 has been tried.

## What Changes

- A command turns a Verilog-A module into a library with the interface OSDI, and the same is offered in Rust.
- Libraries in version 0.3 are loaded too.
- Noise from tables counts in an analysis of noise.
- Unmodified libraries of real compilers in 0.3, 0.4 and 0.5 are part of the comparison.

## Capabilities

### New Capabilities

- `osdi-compiler`: makes libraries for other simulators from Verilog-A
- `osdi-loading`: uses libraries that a compiler made

### Modified Capabilities

None.

## Impact

- Affected code: `rustscape-vams`, `rustscape-osdi`, `rustscape-codegen-c`, the command line
- Making a library needs a C compiler on the computer. Loading one does not
- Task 3.1 of `add-interoperability` is finished by this change
