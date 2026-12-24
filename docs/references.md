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

## Related projects

| Project | Licence | Use here |
|---|---|---|
| [diffsol](https://github.com/martinjrobins/diffsol) | MIT | Test oracle. Documented for mass-matrix systems; fully implicit form not confirmed |
| [faer](https://codeberg.org/sarah-quinones/faer) | MIT | Linear algebra; sparse performance to be measured |
| [rumoca](https://github.com/CogniPilot/rumoca) | Apache-2.0 | Closest Rust relative (Modelica); worth studying, possible collaboration |
| [OpenVAF-Reloaded](https://github.com/OpenVAF/OpenVAF-Reloaded) | GPL-3.0 | Optional external program; never linked or copied |
| [ModelingToolkit](https://github.com/SciML/ModelingToolkit.jl) | MIT | Ideas on symbolic simplification |
| [OpenModelica](https://github.com/OpenModelica/OpenModelica) | OSMC-PL | Test oracle only |
| [FMI 3.0.2](https://fmi-standard.org/) | Open standard | Exchange format |

## Fluids

Default values of the fluid domains:

- Water at 20 degC and 101325 Pa: density and bulk modulus from IAPWS R6-95(2018), viscosity from IAPWS R12-08. The three values agree with CoolProp 8.1.0.
- Dry air: gas constant and specific heat at 293.15 K from E. W. Lemmon et al., J. Phys. Chem. Ref. Data 29, 331 (2000); viscosity and conductivity at the same temperature and 101325 Pa from the equations of K. Kadoya et al., J. Phys. Chem. Ref. Data 14, 947 (1985).

Two-phase fluids. The tables are made by `cargo xtask fluids update` from these equations, which CoolProp 8.1.0 confirms at the states that the tests check:

- Water: IAPWS R6-95(2018) for the thermodynamic properties, R12-08 for the viscosity and R15-11 for the conductivity, both without the critical enhancement.
- R134a: R. Tillner-Roth and H. D. Baehr, J. Phys. Chem. Ref. Data 23, 657 (1994); M. L. Huber et al., Ind. Eng. Chem. Res. 42, 3163 (2003); M. O. McLinden et al., Int. J. Refrig. 23, 43 (2000), without the critical enhancement.
- Friction: S. W. Churchill, Chemical Engineering 84(24), 91 (1977). Viscosity of mixtures: W. H. McAdams et al., Trans. ASME 64, 193 (1942).
- Heat transfer: V. Gnielinski, Int. Chem. Eng. 16, 359 (1976), for one phase; A. Cavallini and R. Zecchin, Proc. 5th Int. Heat Transfer Conf. 3, 309 (1974), for mixtures.
