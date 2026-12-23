# Proposal

## Why

Modern systems combine converters, power stages and digital control. Simulating the analog and digital parts together finds faults at their boundary that separate simulations miss.

## What Changes

- Add an event-driven digital engine with four-state logic.
- Add behavioural digital constructs and real-valued nets.
- Add discipline resolution and automatic connect-module insertion.
- Synchronise analog and digital engines.

## Capabilities

### New Capabilities

- `digital-simulation`: event-driven logic and behavioural digital modelling
- `mixed-signal`: interaction between continuous and discrete behaviour

### Modified Capabilities

None.

## Impact

New crate `rustscape-digital`; extends the Verilog front end and the solver's stepping control.
