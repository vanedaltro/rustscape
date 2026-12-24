# Design

## Context

Depends on `add-simulation-kernel` and, for useful examples, `add-foundation-library`. All bindings expose the same four concepts: model, compiled model, simulation and results.

## Goals / Non-Goals

**Goals:**

- The same model and options give identical numbers from each language on one platform.

**Non-Goals:**

- Exposing compiler internals. JavaScript and Julia bindings.

## Decisions

- **Opaque handles, status codes and size-prefixed option structs in C.** Options can grow without breaking the ABI. Exposing Rust layouts was rejected as unstable.
- **Panics are caught at the boundary** and become an error status that poisons only that handle.
- **C++ is a header-only C++17 wrapper over the C ABI,** so there is no C++ ABI to maintain.
- **Python uses PyO3 with the stable ABI** (one wheel per platform) and releases the GIL while simulating.
- **Lua uses `mlua` in module mode over the Rust API.** A pure LuaJIT FFI binding would exclude standard Lua.
- **Host callbacks are sampled, not batched.** An input function is asked at fixed times, by default a hundred during a run, so a Python call per solver evaluation is avoided. Only functions declared continuous, and functions in equations, are called at every evaluation.

## Risks / Trade-offs

- [Callbacks break solver smoothness] → callbacks are sampled inputs by default; continuous use must be declared.
- [Wheel matrix cost] → stable ABI keeps the number of builds small.
