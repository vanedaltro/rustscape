# Compared with Simscape

What Simscape and its add-ons for electrical, fluids and multibody have that rustscape does not, and the other way round. The Simscape side is from the user guides of R2026b, read for which features exist; it has no text of them. The [compatibility page](compatibility.md) compares the language in detail.

In short: Simscape has far more ready parts, a graphical environment and many years of use. rustscape is open, runs without MATLAB, and is made to be built into other programs.

## What Simscape has and rustscape does not

"Planned" means that it has a task in `openspec/changes/`. "Backlog" means that the [roadmap](../ROADMAP.md) names it without a task.

| Subject | Simscape | rustscape | State |
|---|---|---|---|
| Building models | Block diagrams, beside control and signal blocks of Simulink | Text and block diagram beside each other in the [model editor](model-editor.md), in a browser or on the desktop | Young. Control and signal blocks are parts like the others |
| Faults | Faults of parts that start at a time or on a condition | The [same](faults.md), stated by many parts of the library and the packages, and wires that open or touch at any node | More parts later |
| Real products | Collections of parts with the data of manufacturers, for electrical and fluids | A few typical examples | Not planned: such data may often not be copied |
| Parameters from data sheets | Several ways, also from curves and SPICE models | Functions for motors, solar cells, fuel cells, pumps, propellers and more, and fits to measurements | More parts later |
| Hardware | C code, FPGAs through HDL Coder, ready workflows for test benches | C99 for boards | FPGA: backlog |
| Large networks | Couplers that split a network | [Couplers](large-networks.md) for electrical, thermal, liquid and mechanical networks, with their error, and proposals where to place them. Several threads help few networks | Proposals for capacitors, three phases and rings |
| Harmonics | Functions for distortion and limits | Results can be analysed in Python or another program | Backlog |
| Radio frequency | Separate products, such as RF Blockset and RF Toolbox | [S-parameters, noise figure, Touchstone files, lines and microstrips](radio.md), and [harmonic balance](periodic.md) with one and two tones, on the command line and in five languages; curves, a Smith chart and spectra in the [model editor](model-editor.md#radio-circuits) | No circles of constant gain, noise and stability on the Smith chart, without a task |

### Electrical

| Subject | Simscape Electrical | rustscape | State |
|---|---|---|---|
| Converters | Also resonant, isolated, multilevel, matrix and thyristor converters, with their control | Half bridges, full bridges, two and three levels, each averaged, switched or detailed; step-down, step-up, step-up-down and flyback converters with voltage control; a full bridge with shifted phases, a dual active bridge, an LLC converter, thyristor bridges with six and twelve pulses, and a modular multilevel converter, without their control | Matrix converters, without a task |
| Machines | Also brushless, stepper, reluctance, linear, and with more than three phases | DC, brushless, stepper, induction, synchronous, with permanent magnets | Others: planned |
| Transformers and lines | Taps, saturation, hysteresis, lines with travelling waves | Ideal transformers, three-phase transformers with a fixed tap, short lines, and lines with travelling waves for one phase | Saturation, and lines with travelling waves for three phases: planned |
| Sensors and protection | A wide choice | Relays, fuses, surge protection, breakers, meters, and sensors for motion, light, heat and distance | More later |
| Renewable energy | Solar, fuel cells, wind | Batteries, solar, fuel cells, electrolysers, supercapacitors, wind, generator sets | |

### Fluids

| Subject | Simscape Fluids | rustscape | State |
|---|---|---|---|
| Valves and pumps | Directional, pressure and flow valves of many kinds, also built from spools and poppets | Directional, pressure, flow and check valves for oil and air, variable pumps and motors, accumulators | |
| Heat exchangers | Between all fluids, with several geometries | Liquid to liquid, condenser and evaporator | Planned |
| Heating and cooling | Heat pumps, receivers, compressors from maps, tanks with layers | A refrigeration cycle; boilers, radiators, floor heating, solar collectors and tanks with layers | Heat pumps, receivers and compressors from maps: planned |
| Gas mixtures | A domain for them | Moist air with a trace gas | Planned |

### Mechanics in space

| Subject | Simscape Multibody | rustscape | State |
|---|---|---|---|
| Shapes | STEP and STL files, extrusions, assemblies from CAD programs | Simple shapes, hulls, and meshes from STL, OBJ and glTF. [Parts and assemblies from STEP](cad.md) with their mass, and proposals for joints. [Every language and the command line](cad.md#in-each-language) write and update mechanisms from assemblies | Shapes for contact are chosen in the text, not in the editor |
| Constraints | Gears of many kinds, belts, cables, screws, points on curves | Gears between joints, rods, screws, racks, belts, cables, points on curves | Bevel and worm gears: planned |
| Contact | Between any convex shapes | Between simple shapes and hulls. With almost no braking, bounces between two solids do not keep their energy exactly | Better bounces: later |
| Bodies that bend | Beams, plates, and bodies from finite elements | Beams, also with large bends | Plates and reduced bodies: planned |
| Tyres | Forces from measured coefficients | Contact with friction; a tyre for one direction in the driveline package | Planned |
| Pictures | A window that shows the motion while you work | [During a run](live-view.md), in the model editor or on a page that the command line opens, with pause, pace and changes of inputs. After a run: one HTML page to turn, play and compare with plots, or a film as glTF | Models with a digital part cannot be watched |

## What rustscape has and Simscape does not

| Subject | rustscape |
|---|---|
| Licence | MIT, with the whole source |
| Without MATLAB | A command line and a library for Rust, C, C++, Python and Lua, with the same results in each |
| Circuit languages | Verilog-A, digital Verilog and both together as part of the same model; the netlists of SPICE run as they are |
| Energy accounts | For each part, with the heat, fluids and magnetic fields at its ports, and parts can state in the language what they store and lose |
| Models as text | Each change is visible in version control, and editors complete and rename names |

Simscape can convert a SPICE netlist to its own parts, and it logs power losses. The table names what goes beyond that.
