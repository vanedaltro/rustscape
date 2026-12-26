# Tasks

## 1. Loading

- [ ] 1.1 Load version 0.3 and verify with unmodified libraries of OpenVAF
- [ ] 1.2 Support noise from tables and verify against the native path
- [ ] 1.3 Verify unmodified libraries that compilers wrote in 0.4 and 0.5

## 2. Compiling

- [ ] 2.1 Study models whose parameters stay symbols, with the diode, the bipolar transistor and PSP, and decide about the way
- [ ] 2.2 Keep parameters, temperature and connected ports as symbols in the front end and verify against the native path with many values
- [ ] 2.3 Write the library for the diode and the bipolar transistor in 0.4, with joined nodes, limits, noise and values of the operating point, and verify in ngspice
- [ ] 2.4 Refuse what the interface cannot express and verify that each case names its place
- [ ] 2.5 Compile PSP and verify in ngspice against rustscape and OpenVAF, with several sets of parameters and temperatures
- [ ] 2.6 Write 0.3 and 0.5 and verify that rustscape loads what it wrote

## 3. Use

- [ ] 3.1 Offer the command and the interface in Rust, document them, and verify on Linux, macOS and Windows
- [ ] 3.2 Measure time to compile and to evaluate PSP against OpenVAF and publish it
