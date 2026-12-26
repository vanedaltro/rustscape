# Spec Delta

## Purpose

Makes libraries for other circuit simulators from models in Verilog-A.

## ADDED Requirements

### Requirement: Libraries from Verilog-A
The system SHALL compile a module of Verilog-A into a library with the interface OSDI, whose parameters, temperature and connected ports are given by the simulator that loads it.

#### Scenario: Same results in ngspice
- **WHEN** a diode, a bipolar transistor and PSP are compiled and loaded by ngspice, with several sets of parameters and temperatures
- **THEN** operating point, sweep, small signals, noise and transient agree with a run in rustscape within 0.1 percent

#### Scenario: Own library
- **WHEN** rustscape loads a library that it compiled
- **THEN** the results agree with those of the source text

### Requirement: Nothing left out silently
The system SHALL refuse a module with a construct that the chosen version of the interface cannot express.

#### Scenario: Delay
- **WHEN** a module with `absdelay` is compiled for a version that has none
- **THEN** an error names the construct and its place in the text, and no library is written
