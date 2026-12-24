# Tasks

## 1. Rust facade

- [x] 1.1 Define the public API and semver policy and verify an API-diff job fails on an undeclared breaking change
- [x] 1.2 Add documentation examples for build, compile, run and sweep and verify they pass as tests

## 2. C and C++

- [x] 2.1 Implement the C ABI and generated header and verify a C11 example compiles with warnings as errors on GCC, Clang and MSVC
- [x] 2.2 Verify the C ABI under address and undefined-behaviour sanitizers, including misuse such as null and repeated free
- [x] 2.3 Implement the C++ wrapper and verify exceptions, moves and iteration in a C++17 test suite
- [x] 2.4 Add CMake and pkg-config files and verify an external sample project finds and links the library

## 3. Python

- [ ] 3.1 Implement the Python package with type stubs and verify tests on each supported Python version
- [ ] 3.2 Implement NumPy access, optional pandas export and threaded sweeps and verify no copy occurs and that threads scale
- [ ] 3.3 Build wheels for Linux, macOS and Windows and verify each installs and simulates in a clean environment

## 4. Lua

- [x] 4.1 Implement the Lua module and verify the shared scenario on Lua 5.4 and LuaJIT
- [ ] 4.2 Publish a LuaRocks package and verify installation in a clean container

## 5. Consistency

- [ ] 5.1 Implement host inputs and callbacks in every language and verify errors raised in callbacks reach the caller
- [ ] 5.2 Verify one shared scenario returns bit-identical results from all five languages on each platform
