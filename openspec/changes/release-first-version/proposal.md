# Release version 0.1

## Why

rustscape does far more than its first release needs, but nobody can install it: there is no version, no package and no program to download. Users have to build it from source.

## What Changes

- Version 0.1.0 with notes that say what works, what is new and what is known not to work.
- Programs for Linux, macOS and Windows to download, with checksums.
- Packages for Rust, Python and Lua, the library for C and C++, and the extension for Visual Studio Code.
- A tag starts the workflow that builds and tests everything. Publishing is a step of its own that a person confirms.

## Capabilities

### New Capabilities

- `first-release`: installs rustscape without building it

### Modified Capabilities

None.

## Impact

- Affected code: manifests of all crates, workflows, documentation, the website
- Uses tasks 3.3, 4.2 and 5.2 of `add-language-bindings` and 1.3 of `add-developer-tooling`, which stay where they are
- Publishing needs accounts at crates.io, PyPI, LuaRocks and the marketplace for extensions, which only the owner has
