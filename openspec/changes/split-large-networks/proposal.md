# Split large networks across processors

## Why

One network is solved as one system by one thread. A battery of several hundred cells is very slow, although a computer has many processors and the parts of such a network hardly touch each other.

## What Changes

- A large network is solved with several threads, with the same results as with one.
- Parts for the language split a network at a place that the user chooses, such as a long line, and let each side have its own steps.
- The system proposes places to split and says how large the error is.

## Capabilities

### New Capabilities

- `split-networks`: solves large networks in pieces

### Modified Capabilities

None.

## Impact

- Affected code: `rustscape-solve`, `rustscape-compile`, the library, the command line and all bindings
- Uses what `rustscape-realtime` already does to split a model for a fixed cost
