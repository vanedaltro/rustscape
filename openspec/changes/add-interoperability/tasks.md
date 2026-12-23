# Tasks

## 1. FMI

- [ ] 1.1 Implement FMI 3.0 Co-Simulation export and verify with the FMI checker and at least two importing tools
- [ ] 1.2 Implement FMI 3.0 Model Exchange export and verify a high-index model gives correct results in an external solver
- [ ] 1.3 Implement FMI 2.0 and 3.0 import and verify against the Modelica Association reference units
- [ ] 1.4 Implement out-of-process hosting and verify a crashing unit leaves the host running

## 2. SPICE

- [ ] 2.1 Implement the netlist parser, subcircuits and parameters and verify against an original corpus
- [ ] 2.2 Implement passive, source, diode, BJT, JFET and MOSFET level 1 to 3 devices and verify against ngspice within 0.1 percent
- [ ] 2.3 Implement netlist inclusion from Scape and Verilog and verify a SPICE op-amp in a Scape control loop

## 3. OSDI

- [ ] 3.1 Implement OSDI 0.4 and 0.5 loading and verify a compiled diode and MOSFET against the native Verilog-A path
- [ ] 3.2 Document safe use of third-party binaries and verify that loading requires an explicit path
