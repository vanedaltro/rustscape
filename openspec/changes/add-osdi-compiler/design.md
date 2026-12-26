# Design

## Context

The front end builds a model with the values of its parameters already known: it chooses the sides of conditions, joins nodes and repeats loops with them. A library must do this later, when a simulator gives the values. This is the largest part of the work and its main risk.

ngspice 47 loads 0.3, and each later version whose descriptors begin like those of 0.3. It uses only what 0.3 has.

## Goals / Non-Goals

**Goals:**

- A model gives the same results in ngspice as in rustscape.
- What a library cannot express is an error with its place in the text.

**Non-Goals:**

- Replacing a compiler that optimises with LLVM, or its speed.
- Digital parts and mixed signals in a library.
- Harmonic balance.

## Decisions

- **Loading comes first.** It is small, and version 0.3 from an unmodified compiler gives the reference for our own libraries.
- **The way through C.** The library is C source that the C compiler of the computer translates. It optimises well, it works on each platform that has one, and the source can be kept and compiled elsewhere. Generating machine code ourselves would still need a linker for each system.
- **Parameters stay symbols.** A mode of the front end keeps parameters, temperature and connected ports as symbols, and turns conditions on them into conditions of the setup. What decides the size of an array or the number of loops, nodes or instances must have a value that is known when compiling; everything else is an error that names the parameter.
- **A study comes before the compiler.** It shows with the diode, the bipolar transistor and PSP that this mode works and how large the code becomes. Its result decides whether the rest goes on as planned.
- **Version 0.4 is written first,** then 0.3 and 0.5 from the same description.
- **Nothing is copied.** No source of OpenVAF is read. Facts about the interface come from ngspice, and the declarations are our own. OpenVAF is only started as a program in the comparison.

## Risks / Trade-offs

- PSP and BSIM4 have thousands of conditions on parameters. Without values the expressions may grow beyond use. The study measures this.
- `transition`, `slew`, `absdelay`, `laplace_*`, `zi_*`, events and random numbers do not exist in 0.3 and 0.4 as ngspice uses them. They are errors at first.
- A library is native code, so a user of one trusts whoever compiled it.
