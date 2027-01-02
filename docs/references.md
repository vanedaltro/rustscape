# References

Consulted December 2026. Facts were noted in our own words; no text, example code or files from these sources belong in this repository.

## Simscape

Main sources, both R2026b, read from copies supplied by a project member and kept outside the repository:

- *Simscape Language Guide*: fundamentals, equations, events, mode charts, state resets, functions, arrays, domains and the language reference, in part
- *Simscape User's Guide*: solvers, scaling, linearisation, logging, energy accounting, run-time parameters, units and fluid modelling, in part

The language guide prints MathWorks source code for its domains and examples. That code must not be copied into `library/` or the conformance suite; write components from textbook physics.

Public pages also used:

- [How simulation works](https://www.mathworks.com/help/simscape/ug/how-simscape-simulation-works.html), [network principles](https://www.mathworks.com/help/simscape/ug/basic-principles-of-modeling-physical-networks.html), [solver settings](https://www.mathworks.com/help/simscape/ref/solverconfiguration.html), [variable initialisation](https://www.mathworks.com/help/simscape/ug/block-level-variable-initialization.html)
- [File types](https://www.mathworks.com/help/simscape/lang/about-simscape-files.html), [equations](https://www.mathworks.com/help/simscape/lang/equations.html), [events](https://www.mathworks.com/help/simscape/lang/discrete-event-modeling.html), [mode charts](https://www.mathworks.com/help/simscape/lang/mode-chart-modeling.html), [arrays](https://www.mathworks.com/help/simscape/lang/arrays-of-components.html)
- [Domains](https://www.mathworks.com/help/simscape/lang/foundation-domain-types-and-directory-structure.html), [block categories](https://www.mathworks.com/help/simscape/foundation-block-libraries.html)
- [Troubleshooting](https://www.mathworks.com/help/simscape/ug/troubleshooting-simulation-errors.html), [limitations](https://www.mathworks.com/help/simscape/ug/limitations.html)

### Still to confirm

- Component lists for mechanical, magnetic, thermal and fluid libraries; they are in the separate *Simscape Reference*, which we do not have
- Event iteration limits, and impulse results for redundant topologies
- Add-on product scope; the application packs reflect our own judgement

## Verilog-AMS

[Verilog-AMS Language Reference Manual 2023](https://www.accellera.org/images/downloads/standards/v-ams/VAMS-LRM-2023.pdf), Accellera. Read in part: contents, analog subset annex, and discipline definitions. The manual may not be redistributed. The standard definition files may be, verbatim. The manual warns that implementing it may involve patents; no review has been done.

## Digital Verilog

IEEE Std 1364-2005 is the reference for the numbers of clauses and the rules of the language. It is sold, not free, so no text or example of it was read for this project; the rules come from general knowledge of the language and are written in our own words. VCD is described there, too. FST has no standard: files were compared with [libfst](https://github.com/gtkwave/libfst) (MIT), the reader of GTKWave.

## Related projects

| Project | Licence | Use here |
|---|---|---|
| [diffsol](https://github.com/martinjrobins/diffsol) | MIT | Not used. Considered as a test oracle |
| [faer](https://codeberg.org/sarah-quinones/faer) | MIT | Not used. The own sparse solver was measured against it, see [architecture](architecture.md#choice-of-sparse-solver) |
| [rumoca](https://github.com/CogniPilot/rumoca) | Apache-2.0 | Closest Rust relative (Modelica); worth studying, possible collaboration |
| [OpenVAF-Reloaded](https://github.com/OpenVAF/OpenVAF-Reloaded) | GPL-3.0 | Optional external program; never linked or copied |
| [Ohmic](https://github.com/CyberdyneCorp/ohmic) | MIT or Apache-2.0 | Solver for [states that repeat](periodic.md), with the feature `periodic`, and a second engine for circuits in tests |
| [ngspice](https://ngspice.sourceforge.io/) | BSD, parts under others | Test oracle for Verilog-A; fetched and built by `just validate` |
| [PSP](https://www.cea.fr/cea-tech/leti/pspsupport) | Own licence: free use, copies and changes with acknowledgement of NXP and CEA-Leti | Compact model for tests; fetched, never stored here |
| [BSIM4 in Verilog-A](https://github.com/dwarning/VA-Models) | CC BY-NC 4.0 | Compact model for tests, only for those who accept its licence; never stored here |
| [ModelingToolkit](https://github.com/SciML/ModelingToolkit.jl) | MIT | Ideas on symbolic simplification |
| [OpenModelica](https://github.com/OpenModelica/OpenModelica) | OSMC-PL | Not used. Considered as a test oracle |
| [FMI 3.0.2](https://fmi-standard.org/) | Open standard | Exchange format |
| [OSDI in ngspice](https://github.com/ngspice/ngspice/tree/8d5146c3bafbe6c07e8e108a08111247a070b4e3/src/osdi) | MPL-2.0 | Facts about the interface of compiled models: order and types of the fields in 0.3, 0.4 and 0.5, and when a simulator calls what. The declarations in `rustscape-osdi` are our own; no code was copied, and no source of a compiler was read |

## Vehicles and drives

Used by the package `packs/driveline`:

- Tyres: E. Bakker, L. Nyborg and H. B. Pacejka, *Tyre modelling for use in vehicle dynamics studies*, SAE paper 870421 (1987). Only the formula is used; the default coefficients are common textbook values for a dry road.
- Belts and band brakes: the rope formula of L. Euler and J. A. Eytelwein. Planetary gears: the equation of R. Willis for the speeds, and the efficiency with a resting carrier for the losses. All of them are in textbooks of machine elements.
- Fuel: the straight line of Willans between fuel and torque, as in L. Guzzella and C. H. Onder, *Introduction to Modeling and Control of Internal Combustion Engine Systems*, Springer (2010).
- Worm gears, power screws, cone and centrifugal clutches, and the stress of flywheels: the formulas with an angle of friction, uniform pressure and thick rotating rings that all textbooks of machine elements have, such as R. G. Budynas and J. K. Nisbett, *Shigley's Mechanical Engineering Design*, McGraw-Hill (2015).
- Harmonic drives with a cubic spring and an error of twice the frequency of the wave generator: T. D. Tuttle and W. P. Seering, *A nonlinear model of a harmonic drive gear transmission*, IEEE Transactions on Robotics and Automation 12, 368 (1996).
- Universal joints: the geometry of the cross, known since G. Cardano and R. Hooke. Damping of flexible couplings: the definitions of DIN 740-2.
- Torque converters with a K factor and a torque ratio: T. D. Gillespie, *Fundamentals of Vehicle Dynamics*, SAE (1992).
- Friction of rolling bearings: A. Palmgren, *Ball and Roller Bearing Engineering*, SKF (1959), and T. A. Harris, *Rolling Bearing Analysis*, Wiley (2001). The constant below 2000 mm^2/s rpm is chosen so that the torque has no jump. Viscosity over the temperature: the formula of C. Walther as in ASTM D341.
- Fans and pumps: the laws of similarity of turbomachines. The straight line between power and flow of a pump is a simplification of our own.
- Propellers with coefficients of thrust and power over the advance ratio: as measured by J. B. Brandt and M. S. Selig, *Propeller Performance Data at Low Reynolds Numbers*, AIAA paper 2011-1255 (2011). The default curves are round numbers of our own. The least power for a thrust: the theory of a disk by W. J. M. Rankine and R. E. Froude.
- Conveyors: main resistance and slope as in DIN 22101, with one factor for all other resistances. Material that spreads evenly on the belt is a simplification of our own, and so is a rope that climbs to the next layer during half a turn.

The works from worm gears on describe the methods and were not read for this. The default values of these parts are round numbers of our own, typical of such parts, and belong to no product.

Used by the package `packs/mechanics`:

- Coil springs with the factor of M. Bergsträsser, torsion springs with that of A. M. Wahl, and leaf springs as beams: textbooks of machine elements, such as the one by Budynas and Nisbett above. The rate of one spring is compared with its example 10-1.
- Disc springs: J. O. Almen and A. Laszlo, *The Uniform-Section Disk Spring*, Transactions of the ASME 58, 305 (1936). Two forces are compared with the tables of DIN 2093.
- Tuned dampers: J. P. Den Hartog, *Mechanical Vibrations*, McGraw-Hill (1956).
- Four-bar and slider-crank linkages, cam motions and Geneva drives: geometry, as in R. L. Norton, *Design of Machinery*, McGraw-Hill (2012). The angles and the speed of one four-bar linkage are compared with its examples 4-1 and 6-7. The condition for a crank that turns all around is that of F. Grashof.
- Ropes on drums: the formula of L. Euler and J. A. Eytelwein. Pulley blocks with one efficiency for each sheave are in all textbooks of hoists.
- Rubber mounts as a spring beside a spring and a damper in series, gas springs with a polytropic curve, and stops with holes that close along the way: general knowledge in our own words.

These works describe the methods and were not read for this. The published numbers in the tests were written down from memory, and agree with the parts. The default values are round numbers of our own, typical of such parts, and belong to no product.

Used by the package `packs/vehicle`:

- Urban Dynamometer Driving Schedule (UDDS): [uddscol.txt](https://www.epa.gov/sites/default/files/2015-10/uddscol.txt) from the [US Environmental Protection Agency](https://www.epa.gov/vehicle-and-fuel-emissions-testing/dynamometer-drive-schedules). It is a work of the government of the United States, which has no copyright there ([17 U.S.C. 105](https://www.law.cornell.edu/uscode/text/17/105)). All 1370 speeds agree with the regulation, [40 CFR part 86, appendix I (a)](https://www.law.cornell.edu/cfr/text/40/appendix-I_to_part_86), whose copy at this address prints second 1218 as 1318. `cargo xtask drive-cycle DIRECTORY` fetches the file and writes the component `vehicle.cycles.urban`.
- Permitted deviation of the speed: [40 CFR 1066.425 (b)](https://www.law.cornell.edu/cfr/text/40/1066.425).
- Smallest currents for a torque and weakening of the field: general knowledge of permanent-magnet machines, in our own words. The default values are round numbers of our own, typical of a small electric car.

Used by the package `packs/propulsion`:

- Atmosphere: *U.S. Standard Atmosphere, 1976*, NOAA-S/T 76-1562, [NASA-TM-X-74335](https://ntrs.nasa.gov/citations/19770009539), by NOAA, NASA and the United States Air Force. It is a work of the government of the United States, which has no copyright there ([17 U.S.C. 105](https://www.law.cornell.edu/uscode/text/17/105)). The package has its equations up to 20 km, and the tests compare them with some rows of its tables.
- Six steps, the change from one winding to the next, and thrust and power of propellers as coefficients: general knowledge, in our own words and with derivations of our own. The default values are round numbers of our own, typical of small electric aircraft, and belong to no product.
- Measured discharges of a lithium polymer cell: S. Clark, J. C. Guldahl and J. R. Tolchard, SINTEF (2025), version 1.1.2, [data](https://doi.org/10.5281/zenodo.15553919) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Changes: only the five discharges and one rest, only some rows and columns, times from the start of each discharge, and currents out of the cell as positive numbers. The copy is `packs/propulsion/data/polymer_cell.csv`.
- Measured propeller over the advance ratio: A. Zanotti, L. Menini, A. Savino, D. Grassi and L. Riccobene, Aerosp. Sci. Technol. 152, 109348 (2024), with the [data](https://doi.org/10.5281/zenodo.13939685), and A. Zanotti, A. Velo, C. Pepe, A. Savino, D. Grassi and L. Riccobene, Aerosp. Sci. Technol. 147, 109017 (2024), with the [data](https://doi.org/10.5281/zenodo.13968751), both under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Changes: only the rows of the propeller alone and along the flow, rounded to six digits behind the point. The copy is `packs/propulsion/data/propeller_advance.csv`.
- Measured propellers in still air: A. P. C. Bresciani, A. Vardanyan, J. Christophe and C. Schram, von Karman Institute for Fluid Dynamics (2026), [data](https://doi.org/10.5281/zenodo.24371147) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Changes: two files were joined. The copy is `packs/propulsion/data/propeller_hover.csv`.

`cargo xtask propulsion-data DIRECTORY` fetches these measurements and writes the shortened copies.

- Simple motor and battery, and a flight to compare: [rustaerial](https://github.com/vanedaltro/rustaerial), a flight simulator, at commit `332f89c5a871d6ccdeffb77892f16765d38d504d`, under the MIT licence. `propulsion.simple` has its equations in our own words. `packs/propulsion/data/rustaerial/flight.csv` is what its crates computed for three sets of numbers, with the program `main.rs` beside it. No code of it is in this repository.

## Batteries

Used by the package `packs/battery`:

- Heat of a cell: D. Bernardi, E. Pawlikowski and J. Newman, J. Electrochem. Soc. 132, 5 (1985), without the terms for mixing and phase changes.
- Wear: capacity falls with a power of the charge that passed, as in J. Wang et al., J. Power Sources 196, 3942 (2011), and with the square root of time by the growth of a layer, as in M. Broussely et al., J. Power Sources 97-98, 13 (2001). The numbers are our own typical values.
- Measured discharges: C.-H. Chen et al., J. Electrochem. Soc. 167, 080534 (2020), with the [data](https://doi.org/10.5281/zenodo.4032561) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). `cargo xtask battery-data DIRECTORY` fetches them and writes the shortened copy `packs/battery/data/lg_m50.csv`. The [tutorial about measurements](tutorial/measurement.md) uses a part of it, in `docs/tutorial/measurement/cell-2.csv`, `cell-3.csv` and `cell-4.csv`.

## Fits to measurements

- Differences that are not random: a bound for sums of independent signs from W. Hoeffding, J. Am. Stat. Assoc. 58, 13 (1963). The test itself is our own.
- An error that is larger in new data than by chance: the distribution of the ratio of two variances, by R. A. Fisher (1924), with the series 26.5.4 of M. Abramowitz and I. A. Stegun, Handbook of Mathematical Functions (1964).

## Fluids

Default values of the fluid domains:

- Water at 20 degC and 101325 Pa: density and bulk modulus from IAPWS R6-95(2018), viscosity from IAPWS R12-08. The three values agree with CoolProp 8.1.0.
- Dry air: gas constant and specific heat at 293.15 K from E. W. Lemmon et al., J. Phys. Chem. Ref. Data 29, 331 (2000); viscosity and conductivity at the same temperature and 101325 Pa from the equations of K. Kadoya et al., J. Phys. Chem. Ref. Data 14, 947 (1985).
- The enthalpy of the default gas is set to 293.4 kJ/kg at 293.15 K. This is a choice of its zero, close to that of the equation of state above. Only differences have a meaning.

Tables of water for the thermal liquid, made by the test `water` of the crate `rustscape` from these releases:

- [IAPWS R7-97(2012)](https://iapws.org/relguide/IF97-Rev.html): density, internal energy, heat capacity and vapour pressure.
- [IAPWS R12-08](https://iapws.org/relguide/visc.html) and [IAPWS R15-11](https://iapws.org/relguide/ThCond.html): viscosity and conductivity, both without the enhancement near the critical point.

Correlations for liquids in pipes and openings:

- Friction factor: S. E. Haaland, J. Fluids Eng. 105, 89 (1983), for turbulent flow; Hagen and Poiseuille's law for laminar flow.
- Heat transfer: V. Gnielinski, Int. Chem. Eng. 16, 359 (1976), for turbulent flow.
- Openings: H. E. Merritt, *Hydraulic Control Systems*, Wiley (1967).

Tables of gases, written by `cargo xtask gases update`:

- Dry air as a real gas and an ideal gas: Lemmon et al. (2000) and Kadoya et al. (1985), as above.
- Water vapour as an ideal gas: IAPWS R6-95(2018); its viscosity from IAPWS R12-08 and its conductivity from IAPWS R15-11.
- Saturated liquid water: W. Wagner and A. Pruss, J. Phys. Chem. Ref. Data 22, 783 (1993). Vapour pressure over supercooled water: D. M. Murphy and T. Koop, Q. J. R. Meteorol. Soc. 131, 1539 (2005), equation 10.
- Carbon dioxide: R. Span and W. Wagner, J. Phys. Chem. Ref. Data 25, 1509 (1996); A. Fenghour et al., J. Phys. Chem. Ref. Data 27, 31 (1998); M. L. Huber et al., J. Phys. Chem. Ref. Data 45, 013102 (2016).
- Diffusion of water vapour and carbon dioxide in air: W. J. Massman, Atmos. Environ. 32, 1111 (1998).

Flow and heat transfer of gases:

- Nozzles and choking: A. H. Shapiro, The Dynamics and Thermodynamics of Compressible Fluid Flow, vol. 1 (1953), chapter 4
- Condensation on walls: T. H. Chilton and A. P. Colburn, Ind. Eng. Chem. 26, 1183 (1934)
- Friction: S. E. Haaland, J. Fluids Eng. 105, 89 (1983). Heat transfer: V. Gnielinski, Int. Chem. Eng. 16, 359 (1976)

The tests compare these with CoolProp 8.1.0, which is not part of the product. Its model of humid air is that of ASHRAE research project 1485: S. Herrmann et al., HVAC&R Research 15, 961 (2009).

Two-phase fluids. The tables are made by `cargo xtask fluids update` from these equations, which CoolProp 8.1.0 confirms at the states that the tests check:

- Water: IAPWS R6-95(2018) for the thermodynamic properties, R12-08 for the viscosity and R15-11 for the conductivity, both without the critical enhancement.
- R134a: R. Tillner-Roth and H. D. Baehr, J. Phys. Chem. Ref. Data 23, 657 (1994); M. L. Huber et al., Ind. Eng. Chem. Res. 42, 3163 (2003); M. O. McLinden et al., Int. J. Refrig. 23, 43 (2000), without the critical enhancement.
- Friction: S. W. Churchill, Chemical Engineering 84(24), 91 (1977). Viscosity of mixtures: W. H. McAdams et al., Trans. ASME 64, 193 (1942).
- Heat transfer: V. Gnielinski, Int. Chem. Eng. 16, 359 (1976), for one phase; A. Cavallini and R. Zecchin, Proc. 5th Int. Heat Transfer Conf. 3, 309 (1974), for mixtures.

## Three-dimensional mechanics

Methods, in our own words and code:

- Spatial vectors, and the articulated-body, composite-body and Newton-Euler algorithms: R. Featherstone, *Rigid Body Dynamics Algorithms*, Springer (2008).
- Contact forces that grow with depth and with speed: K. H. Hunt and F. R. E. Crossley, J. Appl. Mech. 42, 440 (1975).
- Mass properties of a solid from its corners are compared with the example in F. Tonon, *Explicit exact formulas for the 3-D tetrahedron inertia tensor in terms of its vertex coordinates*, J. Math. Stat. 1, 8 (2004).
- Added mass of bodies in water, its equations for large turns and the values for a spheroid: G. Kirchhoff, J. reine angew. Math. 71, 237 (1870), and H. Lamb, *Hydrodynamics*, Cambridge University Press (1932), chapters V and VI. Memory of the water: W. E. Cummins, Schiffstechnik 9, 101 (1962).
- Beams with large motions: J. C. Simo, Comput. Methods Appl. Mech. Eng. 49, 55 (1985). Large turns: J. Argyris, ibid. 32, 85 (1982). Areas that carry shear: G. R. Cowper, J. Appl. Mech. 33, 335 (1966). Torsion of rectangles: S. P. Timoshenko and J. N. Goodier, *Theory of Elasticity*, McGraw-Hill.
- Beams are compared with K. Mattiasson, Int. J. Numer. Methods Eng. 17, 145 (1981), for large bending; with A. D. Wright and others, J. Appl. Mech. 49, 197 (1982), for beams that turn; and with J. C. Simo and L. Vu-Quoc, J. Appl. Mech. 53, 855 (1986), for one that is brought up to speed.
- [URDF](https://wiki.ros.org/urdf/XML) and [glTF 2.0](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html): the formats.

External programs, used for checks only:

| Program | Licence | Use here |
|---|---|---|
| [Pinocchio](https://github.com/stack-of-tasks/pinocchio) 4.1.0 | BSD-2-Clause | Torques and accelerations of trees and public robots |
| [glTF validator](https://github.com/KhronosGroup/glTF-Validator) 2.0.0-dev.3.10 | Apache-2.0 | Films |
| [three.js](https://threejs.org/) 0.188.0 | MIT | Plays films; positions are compared |
| [example-robot-data](https://github.com/Gepetto/example-robot-data) | BSD-3-Clause; each robot has its own | Public robots, fetched by `crates/rustscape-multibody/tests/urdf/fetch.sh`, never stored |

## Parts from CAD files

The names and values of the records of STEP, ISO 10303-21 and parts 42, 203, 214 and 242, are used as facts; the standard is sold and was not read for this. Methods, in our own words and code:

- Points and derivatives of B-splines: C. de Boor, *A Practical Guide to Splines*, Springer (1978), and L. Piegl and W. Tiller, *The NURBS Book*, Springer (1997).
- Volume integrals as integrals over the surface, from the theorem of Gauss, and those as integrals along edges, from that of Green.
- Triangles that keep given edges: L. P. Chew, Algorithmica 4, 97 (1989). The crate [spade](https://github.com/Stoeoef/spade) (MIT or Apache-2.0) makes them.

Public files, fetched by `crates/rustscape-step/tests/files/fetch.sh` and never stored. The files in that folder are our own.

| Source | Licence | Use |
|---|---|---|
| [Test models of NIST](https://www.nist.gov/ctl/smart-connected-systems-division/smart-connected-manufacturing-systems-group/mbe-pmi-0) | Public domain | Parts with all common surfaces as AP203 and AP242 |
| [STEPcode](https://github.com/stepcode/stepcode) | BSD-3-Clause; the samples name none | Samples from four CAD programs |
| [resources4truck](https://github.com/ricosjp/resources4truck) | None named | Parts of the ABC data set |

Compared once by hand, not by a test: 25 parts of the [library of FreeCAD](https://github.com/FreeCAD/FreeCAD-library), CC BY 3.0. The expected volumes, centres and moments come from [Open CASCADE](https://dev.opencascade.org) 8.0.1 through [cadquery-ocp](https://github.com/CadQuery/OCP), an external program used for checks only.

The crates [step-p21](https://crates.io/crates/step-p21) 0.1.1 and [monstertruck](https://github.com/virtualritz/monstertruck) were tried first. The former ends the whole program on lists nested 10 000 deep, and the latter failed on a plain ring and used over 2 GB for a ball. So the reader and the geometry are our own.

## Electrical pack

Data in the repository:

- IEEE 14 Bus Test Case, [Power Systems Test Case Archive](https://labs.ece.uw.edu/pstca/pf14/ieee14cdf.txt), copyright 1999 by Richard D. Christie, University of Washington, under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), as the [Power Grid Library](https://github.com/power-grid-lib/pglib-opf) v23.07 states for `pglib_opf_case14_ieee`. Used in `packs/electrical/examples/ieee_14_bus.scape` and `crates/rustscape/tests/pack_electrical/load_flow.rs`: impedances, ratios, loads and set points, and the published load flow. Changes: other nominal voltages, impedances in ohms, and values of our own for unequal phases.

Methods, from general knowledge and in our own words and code. These works describe them and were not read for this:

- Frame of the rotor and its transform: R. H. Park, Trans. AIEE 48, 716 (1929), in the scaling that keeps power the same.
- Windings from the reactances and time constants of a synchronous machine, and its short circuit: P. Kundur, *Power System Stability and Control*, McGraw-Hill (1994).
- Harmonics of pulses from a comparison with a carrier: D. G. Holmes and T. A. Lipo, *Pulse Width Modulation for Power Converters*, IEEE Press (2003).
- Full bridge with shifted phases, and the share of the shift that its leakage takes: J. A. Sabate, V. Vlatkovic, R. B. Ridley, F. C. Lee and B. H. Cho, *Design considerations for high-voltage high-power full-bridge zero-voltage-switched PWM converter*, IEEE Applied Power Electronics Conference, 275 (1990).
- Dual active bridge, its power and its soft edges: R. W. De Doncker, D. M. Divan and M. H. Kheraluwala, *A three-phase soft-switched high-power-density DC/DC converter for high-power applications*, IEEE Transactions on Industry Applications 27, 63 (1991). The averages with resistance are our own derivation.
- Resonant converters and the approximation by the fundamental: R. L. Steigerwald, *A comparison of half-bridge resonant converter topologies*, IEEE Transactions on Power Electronics 3, 174 (1988). Coils that empty in each period: R. W. Erickson and D. Maksimovic, *Fundamentals of Power Electronics*, Springer (2001).
- Thyristor bridges with six and twelve pulses, their mean voltage, the overlap of commutation, the margin of an inverter and the harmonics of the mains current: N. Mohan, T. M. Undeland and W. P. Robbins, *Power Electronics*, Wiley (2003). The way the bridge finds the angle of the mains, from the mean over one period of the voltage behind a known impedance, is our own combination of common methods.
- Modular multilevel converters: A. Lesnicar and R. Marquardt, *An innovative modular multilevel converter topology suitable for a wide power range*, IEEE Bologna Power Tech Conference (2003). Harmonics in their arms and the current that circulates: K. Ilves, A. Antonopoulos, S. Norrga and H.-P. Nee, *Steady-state analysis of interaction between harmonic components of arm and line quantities of modular multilevel converters*, IEEE Transactions on Power Electronics 27, 57 (2012). Sorting of the cells: Q. Tu, Z. Xu and L. Xu, *Reduced switching-frequency modulation and circulating current suppression for modular multilevel converters*, IEEE Transactions on Power Delivery 26, 2009 (2011).

The default values of devices, machines and network parts are round numbers of our own, typical of their class, and not from a datasheet.

## Small electronics

Used by the package `packs/electronics`. All of it is general knowledge of textbooks in our own words and code. These works describe the methods and were not read for this:

- Stepper motors, their static error and pull-out torque: T. Kenjo and A. Sugawara, *Stepping Motors and Their Microprocessor Controls*, Oxford University Press (1994), and P. Acarnley, *Stepping Motors: A Guide to Theory and Practice*, IET (2002).
- Brushless motors with trapezoidal voltage and six steps: R. Krishnan, *Permanent Magnet Synchronous and Brushless DC Motor Drives*, CRC Press (2010).
- Diodes that emit or take up light: the equation of W. Shockley, *The theory of p-n junctions in semiconductors and p-n junction transistors*, Bell System Technical Journal 28, 435 (1949).
- Normally distributed noise: G. E. P. Box and M. E. Muller, *A note on the generation of random normal deviates*, Annals of Mathematical Statistics 29, 610 (1958). The uniform numbers come from the generator of S. K. Park and K. W. Miller, *Random number generators: good ones are hard to find*, Communications of the ACM 31, 1192 (1988).
- Thermistors with one constant, varistors with a power law, bridges of strain gauges, accelerometers as a mass on a spring, and the speed of sound in proportion to the root of the temperature: textbooks of sensors and measurement, such as J. Fraden, *Handbook of Modern Sensors*, Springer (2016).
- Bipolar transistors: J. J. Ebers and J. L. Moll, *Large-signal behavior of junction transistors*, Proceedings of the IRE 42, 1761 (1954), and J. M. Early, *Effects of space-charge layer widening in junction transistors*, Proceedings of the IRE 40, 1401 (1952). Field-effect transistors: C.-T. Sah, *Characteristics of the metal-oxide-semiconductor transistors*, IEEE Transactions on Electron Devices 11, 324 (1964).
- Zener and Schottky diodes with their dependence on temperature: S. M. Sze and K. K. Ng, *Physics of Semiconductor Devices*, Wiley (2007). Thyristors and triacs with their latching and holding current: N. Mohan, T. M. Undeland and W. P. Robbins, *Power Electronics*, Wiley (2003). That the charge keeps a thyristor conducting for a fixed time is a simplification of our own. Piezo elements with linear equations: IEEE Standard on Piezoelectricity, ANSI/IEEE Std 176 (1987).
- Converters with coils, their averages and both ways of conduction: R. W. Erickson and D. Maksimovic, *Fundamentals of Power Electronics*, Springer (2001). Averages of a current that ends in each period: J. Sun, D. M. Mitchell, M. F. Greuel, P. T. Krein and R. M. Bass, *Averaged modeling of PWM converters operating in discontinuous conduction mode*, IEEE Transactions on Power Electronics 16, 482 (2001).
- Peltier elements with constant values for S, R and K: H. J. Goldsmid, *Introduction to Thermoelectricity*, Springer (2010). Loudspeakers from their small-signal parameters: R. H. Small, *Direct-radiator loudspeaker system analysis*, Journal of the Audio Engineering Society 20, 383 (1972). Crystals: the circuit of Butterworth and Van Dyke, in textbooks of oscillators. Logic, comparators, timers and converters between analog and digital: P. Horowitz and W. Hill, *The Art of Electronics*, Cambridge University Press (2015).
- Thermocouple of type K: the polynomials of ITS-90 in G. W. Burns et al., *Temperature-Electromotive Force Reference Functions and Tables for the Letter-Designated Thermocouple Types Based on the ITS-90*, NIST Monograph 175 (1993). The table of the part was computed from them and rounded to 1 uV; the coefficients were compared with the page of NIST.
- Fuses: a wire that warms up with one time constant, so that the melting integral and the smallest melting current fix the whole curve. This is a simplification of our own, and real fuses deviate from it.

The default values are round numbers of our own, typical of such parts, and belong to no product.

The tests in `published.rs` and `published_sensors.rs` below `crates/rustscape/tests/pack_electronics` compare parts with a few points from data sheets that anybody can read. The points are facts; no table, figure or text was taken over. The deviations are those of the model with parameters from the named points:

| Part | Source | Points | Deviation |
|---|---|---|---|
| Fuse | Littelfuse, *217 Series* of 2019, 2 A, with the gates of IEC 60127-2 | Melting integral and the time limits at 1.5, 2.1, 2.75, 4 and 10 times the current | Within all limits |
| Thermistor | Vishay, *NTCLE100E3*, 10 kOhm | Resistance at seven temperatures from -40 to 125 °C | Below 0.85 K from 0 to 100 °C, about 3 K at -40 °C, 1.4 K at 125 °C |
| Suppressor | STMicroelectronics, *SMBJ12A* | Clamping voltage of a pulse of 1 ms and of 20 us | None for the pulse that gave the parameters; +62 % and -16 % for the other one |
| Varistor | Bourns, *MOV-14D220K* | 1 mA, 10 A and four points read from the curve of the largest voltage | From two points -34 % at 140 A and -54 % at 900 A; within 25 % with a fitted resistance in series |
| Relay | Omron, *G5LE*, 5 V | Current of the coil, and voltages at which it must pull and release | None, because the parameters follow from them; no curve is published |
| Photodiode | Vishay, *BPW34* | Current of a short circuit and voltage without a load at 1 mW/cm^2 | -4 % and -12 % with the default values |
| Light-dependent resistor | RS Components, *232-3816* of 1997, NORP12 | Five points read from the curve of the resistance from 0.1 to 1076 lx, and the times at 1000 lx; the values at 10 lx and the resistances at 1000 lx and in the dark gave the parameters | -40 % at 0.1 lx, -22 % at 1.1 lx, within 14 % from 11 lx on; at 1000 lx it takes 6.7 times as long to become conducting and 2.4 times as long to lose it |
| Hall switch | Texas Instruments, *DRV5023*, type AJ | Bandwidth; the flux densities and the delay gave the parameters | +20 % with the typical delay and -6 % with the longest one, in a field of 50 mT |
| Current shunt | Texas Instruments, *INA240*, type A4 | Time to settle, steepest slope and ends of the output; gain, bandwidth and supply gave the parameters | -78 % for the time to 0.5 %; 2.5 times the slope for a step of 2 V; 50 mV too high and 1 mV too low at the ends |
| Strain gauge bridge | Micro-Measurements, *TN-507-1* | Three examples for one gauge and the error at 0.1, 1 and 10 % of strain | Below 0.01 % for the examples; within a tenth of the error for the rules of thumb |
| Load cell | RS PRO, *PC42*, 10 kg | Resistance between the wires of the supply; the resistance between the outputs, the load and the output gave the parameters | -15 % |
| Accelerometer | Analog Devices, *ADXL1001/ADXL1002*, Rev. 0 | Frequencies with 5 % and 3 dB more, and two points read from the curve; the resonance and its height gave the parameters | 5.1 % instead of 5 % at 4.7 kHz; 2.6 dB instead of 3 dB at 11 kHz; -0.2 dB at 10 kHz and +0.9 dB at 35 kHz |
| Gyroscope | InvenSense, *MPU-6000/MPU-6050*, data sheet Rev. 3.2 and register map Rev. 4.0 | Delay at six bandwidths, and density of the noise; the bandwidths and the noise at 98 Hz gave the parameters | Delay -37 % at 188 Hz, -18 % at 98 Hz, +12 % at 42 Hz and +142 % at 5 Hz; density -55 % with a reading each millisecond, -4 % with one each 4.6 ms |
| Ultrasonic sensor | SparkFun, *HC-SR04-33* | Length of the echo for each centimetre and inch; the range and the resolution gave the parameters | +0.5 % and below 0.1 % at 20 °C |

What these comparisons do not show:

- The bounces of the relay and the curve of its coil current are not published there, so they stay assumptions.
- The bridge is compared with what a maker of gauges calculates for the same circuit, and not with a measurement. The lengths of the echo are rules for the user of the sensor and not measurements either. That sheet does not say how long the sensor waits for an echo that does not come, and no comparison was made for it.
- The amplifier of the current shunt has no limit for its slope, and its output reaches both ends of the supply.
- The time constants of the light-dependent resistor are the same in weak and strong light. Take those for the light that matters.
- The noise of the accelerometer was not compared: its density only gives the parameter `noise`. The way of the load cell at its rated load is not published there.
- The thermocouple is compared with the standard ITS-90 in `transducers.rs`. The encoder and its decoder only count lines, for which no curve is published.

## States that repeat

The solver for [states that repeat](periodic.md) is that of Ohmic. The equations around it are our own; these works describe the methods and the closed forms of the tests:

- Harmonic balance: K. S. Kundert and A. Sangiovanni-Vincentelli, *Simulation of nonlinear circuits in the frequency domain*, IEEE Transactions on Computer-Aided Design 5, 521 (1986), and S. A. Maas, *Nonlinear Microwave and RF Circuits*, Artech House (2003).
- Holding back the voltage of a junction between iterations: L. W. Nagel, *SPICE2: A Computer Program to Simulate Semiconductor Circuits*, University of California, Berkeley, memorandum ERL-M520 (1975).
- The oscillator of the tests: B. van der Pol, *On relaxation-oscillations*, Philosophical Magazine 2, 978 (1926).
- Compression and intercept of an amplifier with a cubic curve: B. Razavi, *RF Microelectronics*, Prentice Hall (2011).

## Hydraulics and pneumatics

Used by the package `packs/fluid_power`. All of it is general knowledge of textbooks in our own words and code. These works describe the methods and were not read for this:

- Orifices, spools with overlap, valves and cylinders: H. E. Merritt, *Hydraulic Control Systems*, Wiley (1967).
- Losses of pumps and motors, with a laminar leak and a friction from viscosity and pressure: W. E. Wilson, *Positive-Displacement Pumps and Fluid Motors*, Pitman (1950).
- Gas in an accumulator that exchanges heat with one time constant: A. Pourmovahed and D. R. Otis, *An experimental thermal time-constant correlation for hydraulic accumulators*, Journal of Dynamic Systems, Measurement, and Control 112, 116 (1990).
- Flow through pneumatic valves, with sonic conductance and critical pressure ratio: ISO 6358-1:2013, and P. Beater, *Pneumatic Drives*, Springer (2007).
- Viscosity of oils over the temperature: the formula of C. Walther as in ASTM D341.
- Flow coefficients Kv and Cv: IEC 60534-2-1. The factor 1.156 between them follows from the definitions of the units.
- Force of a plunger as the change of its inductance: H. H. Woodson and J. R. Melcher, *Electromechanical Dynamics*, Wiley (1968).
- Friction with a maximum at low speed: R. Stribeck, Zeitschrift des Vereines deutscher Ingenieure 46 (1902).
- Vacuum ejectors as a straight line between the largest flow and the deepest vacuum, and cushions as an opening that a polynomial closes, are simplifications of our own.

The default values are round numbers of our own, typical of such parts, and belong to no product.

## Piping and heating

Used by the package `packs/piping`. All of it is general knowledge of textbooks and standards in our own words and code. Apart from the thesis on tees, these works describe the methods and were not read for this:

- Tees: the measurements of A. Gardel, published in the Bulletin Technique de la Suisse Romande in 1957. The formulas are those that the thesis of P. Vasava, *Fluid Flow in T-Junction of Pipes*, Lappeenranta University of Technology (2007), [prints](https://pdodds.w3.uvm.edu/files/papers/others/2007/vasava2007a.pdf). One term for the branch of a dividing flow stands there as 0.4 q (1 + a)/a. We use 0.4 q (1 - q) (1 + a)/a, without which the loss at q = 1 would be 2.1 and not the 1.3 of the usual tables. Flows between the branch and both ends of the run are not in Gardel's formulas; that part is our own, with one coefficient from the handbook of Idelchik.
- Bends, sudden changes and other fittings: I. E. Idelchik, *Handbook of Hydraulic Resistance*. A sudden widening: J.-C. Borda and L. Carnot.
- Partly open gate, ball and butterfly valves: the measurements of J. Weisbach, which many textbooks of hydraulics print. Some of the values were confirmed on the web, and the rest was written down from memory.
- Valves with Kv, choked flow of liquids and the inherent characteristics: IEC 60534-1 and IEC 60534-2-1. Safety valves: ISO 4126-1. Thermostatic valves: EN 215.
- Similarity laws and net positive suction head of pumps: textbooks of turbomachines. The hyperbolic tangent with which the head falls at a low suction head is our own; it has 3 % less at the NPSH.
- Jet pumps: J. E. Gosline and M. P. O'Brien, *The Water Jet Pump*, University of California Publications in Engineering 3 (1934).
- Pressure waves: E. B. Wylie and V. L. Streeter, *Fluid Transients in Systems*, Prentice Hall (1993), with the laws of N. Joukowsky and D. J. Korteweg.
- Flow over the rim of a tank: the formula of G. Poleni for weirs. Heat from a pipe in the ground: the shape factor of a cylinder below a plane, in all textbooks of heat transfer.
- Radiators: EN 442. Heated floors: the characteristic curve of the surface in EN 1264-2. Collectors: ISO 9806. Size of expansion vessels: EN 12828.
- Laminar flow in rectangular ducts: R. K. Shah and A. L. London, *Laminar Flow Forced Convection in Ducts*, Academic Press (1978).

The published numbers in the tests were written down from memory, and agree with the parts. The default values are round numbers of our own, typical of such parts, and belong to no product.

## Energy

Used by the package `packs/energy`. All of it is general knowledge of textbooks and papers in our own words and code. These works describe the methods and were not read for this:

- Solar cells with one diode, and how their values follow from a data sheet and change with light and temperature: W. De Soto, S. A. Klein and W. A. Beckman, *Improvement and validation of a model for photovoltaic array performance*, Solar Energy 80, 78 (2006). With two diodes: W. Shockley, Bell System Technical Journal 28, 435 (1949), and C.-T. Sah, R. N. Noyce and W. Shockley, Proceedings of the IRE 45, 1228 (1957).
- Position of the sun: J. J. Michalsky, *The Astronomical Almanac's algorithm for approximate solar position (1950-2050)*, Solar Energy 40, 227 (1988). The day number is a common formula for the Gregorian calendar. The tests compare it with I. Reda and A. Andreas, *Solar position algorithm for solar radiation applications*, Solar Energy 76, 577 (2004).
- Light of a clear sky: P. Ineichen and R. Perez, Solar Energy 73, 151 (2002), with the mass of air of F. Kasten and A. T. Young, Applied Optics 28, 4735 (1989). Clouds: F. Kasten and G. Czeplak, Solar Energy 24, 177 (1980). 1361 W/m^2 outside the atmosphere: G. Kopp and J. L. Lean, Geophysical Research Letters 38, L01706 (2011).
- Light on a tilted plane: B. Y. H. Liu and R. C. Jordan, Solar Energy 7, 53 (1963), with the reflection of the glass after A. F. Souka and H. H. Safwat, Solar Energy 10, 170 (1966).
- Search for the point of most power with a correction for light that changes: D. Sera et al., Proceedings of the IEEE International Symposium on Industrial Electronics, 1420 (2006).
- Fuel cells and electrolysers: J. Larminie and A. Dicks, *Fuel Cell Systems Explained*, Wiley (2003), and R. O'Hayre et al., *Fuel Cell Fundamentals*, Wiley (2016).
- Supercapacitors with two branches: L. Zubieta and R. Bonert, IEEE Transactions on Industry Applications 36, 199 (2000).
- Power coefficient of a wind rotor: J. G. Slootweg et al., IEEE Transactions on Power Systems 18, 144 (2003). Its limit is that of A. Betz, *Wind-Energie*, Vandenhoeck & Ruprecht (1926).

These external programs were run for comparison only. None of their code is part of rustscape:

| Program | Licence | Use |
|---|---|---|
| pvlib 0.15.2 | BSD-3-Clause | Expected values for the sun, its light and solar modules |
| CoolProp 8.1.0 | MIT | Properties of hydrogen and oxygen at 20 °C, whose rounded values `hydrogen_gas` and `oxygen_gas` have |

The default values of parts are round numbers of our own, typical of such parts, and belong to no product.

## Radio circuits

Used by the crate `rustscape-rf` and the package `packs/rf`. Methods, in our own words and code; these works describe them and were not read for this unless it is said:

- Waves at ports with complex references, and their change to other references: K. Kurokawa, *Power waves and the scattering matrix*, IEEE Transactions on Microwave Theory and Techniques 13, 194 (1965). Our S-parameters are these.
- Stability and the largest gain of amplifiers: J. M. Rollett, *Stability and power-gain invariants of linear twoports*, IRE Transactions on Circuit Theory 9, 29 (1962). One number for stability: M. L. Edwards and J. H. Sinsky, *A new criterion for linear 2-port stability using a single geometrically derived parameter*, IEEE Transactions on Microwave Theory and Techniques 40, 2303 (1992).
- Noise of passive networks from their losses: R. Q. Twiss, *Nyquist's and Thevenin's theorems generalized for nonreciprocal linear networks*, Journal of Applied Physics 26, 599 (1955), and H. Bosma, *On the theory of linear noisy systems*, Philips Research Reports Supplement 10 (1967).
- Noise figures of a chain of stages: H. T. Friis, *Noise figures of radio receivers*, Proceedings of the IRE 32, 419 (1944). Noise parameters of two-ports with correlated sources: H. Rothe and W. Dahlke, *Theory of noisy fourpoles*, Proceedings of the IRE 44, 811 (1956).
- Fractions for data over frequency: B. Gustavsen and A. Semlyen, *Rational approximation of frequency domain responses by vector fitting*, IEEE Transactions on Power Delivery 14, 1052 (1999); B. Gustavsen, *Improving the pole relocating properties of vector fitting*, the same 21, 1587 (2006); D. Deschrijver et al., IEEE Microwave and Wireless Components Letters 18, 383 (2008).
- Where a model gives out power, from the eigenvalues of a matrix: S. Boyd, V. Balakrishnan and P. Kabamba, *A bisection method for computing the H-infinity norm of a transfer matrix and related problems*, Mathematics of Control, Signals and Systems 2, 207 (1989), and N. A. Bruinsma and M. Steinbuch, Systems & Control Letters 14, 287 (1990). Small changes that make it passive: S. Grivet-Talocia, *Passivity enforcement via perturbation of Hamiltonian matrices*, IEEE Transactions on Circuits and Systems I 51, 1755 (2004).
- Losses of the skin effect: H. A. Wheeler, *Formulas for the skin effect*, Proceedings of the IRE 30, 412 (1942). A dielectric whose loss tangent hardly changes: A. R. Djordjevic, R. M. Biljic, V. D. Likar-Smiljanic and T. K. Sarkar, *Wideband frequency-domain characterization of FR-4 and time-domain causality*, IEEE Transactions on Electromagnetic Compatibility 43, 662 (2001).
- Lines over time by waves that arrive later: F. H. Branin, *Transient analysis of lossless transmission lines*, Proceedings of the IEEE 55, 2012 (1967). Taking the delay out of the data before a fit: A. Morched, B. Gustavsen and M. Tartibi, *A universal model for accurate calculation of electromagnetic transients on overhead lines and underground cables*, IEEE Transactions on Power Delivery 14, 1032 (1999). That fractions are found for what comes back and what arrives, and not for the wave impedance, is our own choice.
- Filters of coupled strips: S. B. Cohn, *Parallel-coupled transmission-line-resonator filters*, IRE Transactions on Microwave Theory and Techniques 6, 223 (1958).

Formulas for lines on boards. **We could not read the original papers.** The formulas, their ranges and their accuracy come from the open documents named below, which cite them:

- A strip above a plane: E. Hammerstad and O. Jensen, *Accurate models for microstrip computer-aided design*, IEEE MTT-S International Microwave Symposium Digest, 407 (1980).
- Its permittivity over frequency: M. Kirschning and R. H. Jansen, *Accurate model for effective dielectric constant of microstrip with validity up to millimetre-wave frequencies*, Electronics Letters 18, 272 (1982). Its impedance over frequency: R. H. Jansen and M. Kirschning, *Arguments and an accurate model for the power-current formulation of microstrip characteristic impedance*, Archiv für Elektronik und Übertragungstechnik 37, 108 (1983); this entry is cited by others, but we did not find it in the register of Crossref.
- Two strips: M. Kirschning and R. H. Jansen, *Accurate wide-range design equations for the frequency-dependent characteristic of parallel coupled microstrip lines*, IEEE Transactions on Microwave Theory and Techniques 32, 83 (1984), with corrections in 33, 288 (1985), which we could not read either. Their thickness: R. H. Jansen, *High-speed computation of single and coupled microstrip parameters including dispersion, high-order modes, loss and finite strip thickness*, the same 26, 75 (1978).
- An open end: M. Kirschning, R. H. Jansen and N. H. L. Koster, *Accurate model for open end effect of microstrip lines*, Electronics Letters 17, 123 (1981).
- Strips between planes: S. B. Cohn, *Characteristic impedance of the shielded-strip transmission line*, IRE Transactions on Microwave Theory and Techniques 2, 52 (1954), and *Shielded coupled-strip transmission line*, the same 3, 29 (1955); H. A. Wheeler, *Transmission-line properties of a strip line between parallel planes*, IEEE Transactions on Microwave Theory and Techniques 26, 866 (1978).
- Coplanar lines: G. Ghione and C. Naldi, *Analytical formulas for coplanar lines in hybrid and monolithic MICs*, Electronics Letters 20, 179 (1984).
- Read for all of this: S. Jahn et al., *Qucs Technical Papers*, chapters on microstrip and coplanar lines; M. Steer, *Microwave and RF Design II: Transmission Lines*, LibreTexts, with its table of impedances; the article on strip lines in Wikipedia, for the formula of Wheeler. No text of them is in this repository, and the source code of Qucs was not opened.
- Files: *Touchstone File Format Specification*, version 2.0, IBIS Open Forum (2009), read for this. No text of it is in this repository.

Used for comparison only, and not part of rustscape:

| Files or program | Licence | Use |
|---|---|---|
| Test and example data of scikit-rf, from its repository in December 2026 | BSD-3-Clause | 159 Touchstone files of many programs and devices, read by our reader; 148 of them were compared with a second reading in Python |
| scikit-rf, its module for microstrip lines | BSD-3-Clause | Impedance and permittivity of six strips over frequency, compared with ours |
| Ohmic 0.1.0 | MIT or Apache-2.0 | S-parameters and noise of a transistor stage, run by hand |

## Power from waves

Used by the package `packs/marine`. All of it is general knowledge in our own words and code. These works describe the methods and were not read for this:

- The most power that a body can take from a wave, the best damping, and resonance by control: J. Falnes, *Ocean Waves and Oscillating Systems*, Cambridge University Press (2002).
- A small body in resonance with the waves: K. Budal and J. Falnes, *A resonant point absorber of ocean-wave power*, Nature 256, 478 (1975).
- Holding a body for a part of each wave: A. Babarit and A. H. Clément, *Optimal latching control of a wave energy device in regular and irregular waves*, Applied Ocean Research 28, 77 (2006).
- Force of the waves on a round body from its damping: M. D. Haskind (1957), and J. N. Newman, Journal of Ship Research 6, 10 (1962).
- Spectrum of the sea: W. J. Pierson and L. Moskowitz, Journal of Geophysical Research 69, 5181 (1964).

The memory of the water in `round_float` is a simple curve of our own. The default values are round numbers of our own and belong to no product.

## Waves

Used by the crate `rustscape-waves`. Methods, in our own words and code; these works describe them and were not read for this unless it is said:

- Memory of the water as an integral over the past: W. E. Cummins, *The impulse response function and ship motions*, Schiffstechnik 9, 101 (1962). How it follows from added mass and damping: T. F. Ogilvie, Proceedings of the 5th Symposium on Naval Hydrodynamics, 3 (1964).
- Linear systems that give out no energy, from the pairing of their input and output: J. C. Willems, Archive for Rational Mechanics and Analysis 45, 321 (1972). The form with a diagonal of losses and the way of finding it are our own.
- Fits by least squares: K. Levenberg (1944) and D. W. Marquardt (1963).
- Spectra: W. J. Pierson and L. Moskowitz, Journal of Geophysical Research 69, 5181 (1964), and K. Hasselmann et al., *Measurements of wind-wave growth and swell decay during the Joint North Sea Wave Project (JONSWAP)* (1973). Both are scaled to the wanted significant height.
- Spreading over directions as a power of a cosine: H. Mitsuyasu et al., Journal of Physical Oceanography 5, 750 (1975).
- Spectrum from measured heights: P. D. Welch, IEEE Transactions on Audio and Electroacoustics 15, 70 (1967). Fourier transforms of any length: L. I. Bluestein, IEEE Transactions on Audio and Electroacoustics 18, 451 (1970).
- How sure a mean of a few values is: Student, *The probable error of a mean*, Biometrika 6, 1 (1908), and for a sum of several such means F. E. Satterthwaite, *An approximate distribution of estimates of variance components*, Biometrics Bulletin 2, 110 (1946).
- A first value for the dispersion relation: C. Eckart, *The propagation of gravity waves from deep to shallow water* (1952).
- Damping from the force of the waves, used by hand to check files: M. D. Haskind (1957), and J. N. Newman, *The exciting forces on fixed bodies in waves*, Journal of Ship Research 6, 10 (1962).
- Mean force of waves on a floating body from the momentum of the waves around it: H. Maruo, *The drift of a body floating on waves*, Journal of Ship Research 4, 1 (1960), and J. N. Newman, *The drift force and moment on ships in waves*, Journal of Ship Research 11, 51 (1967). Used by hand, with a check against the exact waves around a fixed cylinder: R. C. MacCamy and R. A. Fuchs, *Wave forces on piles* (1954).
- Fewer triangles for a surface, by the corner in each cell of a grid that is nearest to all planes there: P. Lindstrom, *Out-of-core simplification of large polygonal models*, SIGGRAPH (2000). The pressure of the undisturbed waves on the real surface of a body, also up to the moving surface of the water, is general knowledge; the integral over triangles that are partly wet is our own.
- Forces on slender parts from the speed and the acceleration of the water: J. R. Morison, M. P. O'Brien, J. W. Johnson and S. A. Schaaf, *The force exerted by surface waves on piles*, Petroleum Transactions 189, 149 (1950). Speeds and accelerations in linear waves and their sum over the depth are general knowledge.
- A chain or a rope at rest, which stretches and lies on the seabed in part: the elastic catenary is textbook knowledge, for example H. M. Irvine, *Cable Structures* (MIT Press, 1981). The equations with a part on the seabed and friction there are in J. M. Jonkman, *Dynamics Modeling and Loads Analysis of an Offshore Floating Wind Turbine*, NREL/TP-500-41958 (2007). The way to solve them here is our own. The matrix of the three lines of a platform for a check: J. Jonkman, *Definition of the Floating System for Phase IV of OC3*, NREL/TP-500-47535 (2010).
- Lines that move, as masses with elastic pieces between them, and the forces of the water and the seabed on them: M. Hall and A. Goupee, *Validation of a lumped-mass mooring line model with DeepCwind semisubmersible model test data*, Ocean Engineering 104, 590 (2015). The equations and the code here are our own, as is the search for the shape at rest.
- Slopes for a table that do not overshoot: F. N. Fritsch and J. Butland, *A method for constructing local monotone piecewise cubic interpolants*, SIAM Journal on Scientific and Statistical Computing 5, 300 (1984).
- Transposed matrices of the two ways to solve for the flow around a mesh are general knowledge about boundary elements.

The layouts of files are facts from their public descriptions: the [HDF5 file format](https://support.hdfgroup.org/documentation/hdf5/latest/_f_m_t3.html), the [NetCDF classic format](https://docs.unidata.ucar.edu/netcdf-c/current/file_format_specifications.html), and for the texts of NEMOH, WAMIT and Aqwa the readers and examples of WEC-Sim. The readers here are our own.

| Source | Licence | Use |
|---|---|---|
| [WEC-Sim](https://github.com/WEC-Sim/WEC-Sim) at commit 6a3ed0e3b58db70f9ef0f0571c824f2f125f81c4 | Apache-2.0 | `docs/examples/water/sphere` is its example `BEMIO/NEMOH/NEMOH_v2.3/Sphere`, shortened to heave and every second frequency; the licence lies beside it. `docs/tutorial/rm3/rm3.h5` is `examples/RM3/hydroData/rm3.h5`, shortened to every second frequency and six digits, also with the licence; moments of inertia on that page are from the same example, rounded. `crates/rustscape/tests/wec_sim` has parts of the tables of its examples RM3 and OSWEC and motions from six of its regression cases, also with the licence. Its other examples were read once by hand and are not stored. Its source was read to learn what its cases compute; no code is from it |
| [WEC-Sim_Applications](https://github.com/WEC-Sim/WEC-Sim_Applications) at commit d53d4d4c9eda2581f04204f5d394a6ef84bb099e | Apache-2.0 | The phases of the irregular seas in `crates/rustscape/tests/wec_sim`, from a stored run of its example `Passive_Yaw` |
| [Capytaine](https://github.com/capytaine/capytaine) 3.1.0 | Apache-2.0 | An external program that computed the bodies in `crates/rustscape-waves/tests/data`; the shapes are our own |
| [MoorDyn](https://github.com/FloatingArrayDesign/MoorDyn) 2.7.2 | BSD-3-Clause | An external program. A run of our own with it gave the numbers in one test of `crates/rustscape-multibody`; no text or code is from it |
| M. B. Kramer et al., *Highly accurate experimental heave decay tests with a floating sphere*, Energies 14, 269 (2021) | The licence of the data was not found | Compared by hand, with the linear theory and with the real shape. The data is not stored |
