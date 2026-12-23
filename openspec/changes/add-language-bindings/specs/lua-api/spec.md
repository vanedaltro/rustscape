# Spec Delta

## Purpose

Embeds the engine in Lua-scripted applications, instruments and games.

## ADDED Requirements

### Requirement: Supported runtimes
The module SHALL work with Lua 5.4 and LuaJIT.

#### Scenario: Same script
- **WHEN** one script runs under both runtimes
- **THEN** both return the same results

### Requirement: Idiomatic use
The module SHALL accept options as tables and report failures through standard Lua error handling.

#### Scenario: Protected call
- **WHEN** a model fails to compile inside a protected call
- **THEN** the script receives a message with file and line

### Requirement: Incremental stepping
Lua scripts SHALL be able to advance a simulation step by step and set inputs between steps.

#### Scenario: Frame loop
- **WHEN** a script advances 1/60 s per frame
- **THEN** simulated time increases by that amount each call
