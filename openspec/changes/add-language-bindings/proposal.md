# Proposal

## Why

The engine is meant to be embedded in notebooks, control software, games, test rigs and design tools. Each audience expects an interface that feels native in its own language.

## What Changes

- Stabilise the Rust facade.
- Add a C ABI with a generated header and a C++ RAII wrapper.
- Add Python wheels with NumPy access.
- Add a Lua module for PUC Lua and LuaJIT.
- Let hosts supply signals and functions to models.

## Capabilities

### New Capabilities

- `rust-api`: the public Rust interface and its stability rules
- `c-api`: the stable binary interface
- `cpp-api`: the C++ wrapper
- `python-api`: the Python package
- `lua-api`: the Lua module

### Modified Capabilities

None.

## Impact

New crates `rustscape-capi`, `rustscape-python` and `rustscape-lua`; package publishing jobs; first ABI commitment.
