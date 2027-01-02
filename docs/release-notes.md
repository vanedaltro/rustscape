# Release notes

All crates, packages and programs of a release have the same version. What a later version may change is in [stability of the interface](api-stability.md).

## Not released yet

These are on the branch `main` and on the website, but not in 0.1.0. To use them, build rustscape from its source.

- [Electric drives](../packs/propulsion/docs/start.md) for quadcopters, electric aeroplanes and VTOL drones, from the battery to the propeller, with losses, temperatures and flight time, and a [tutorial](tutorial/quadcopter.md). No whole drive was compared with a measurement yet.
- [More converters](../packs/electrical/docs/choose-a-converter.md) in the package `electrical`: a full bridge with shifted phases and a dual active bridge with isolated outputs, a resonant LLC converter, thyristor bridges with six and twelve pulses, and a modular multilevel converter with any number of cells. They agree with closed forms. None was compared with a measurement, and their control is not included.
- Corrected: if a mode of a model says that the voltage of a coil is that of a capacitor, the voltage of the capacitor jumped when this mode began. The only sign was the warning `unbalanced-impulse`.
- Corrected: a model whose rates of change were large before an initial event and zero after it, such as that of coils whose source is switched off, could stop with `no-start` if its initial values had a low priority.

## 0.1.0, 2027-01-01

The first version. It has everything that is built so far, which is more than the [roadmap](../ROADMAP.md) planned for its first release. How well each part is tested differs, so the notes say it for each.

**Check results against measurements or a second method before a decision depends on them, above all where people could be hurt.**

### Known mistakes that can give a wrong result

Each of these can happen in a run that ends without an error. "Warns" says whether the run tells you.

| When | What is wrong | Warns | What to do |
|---|---|---|---|
| A signal has a peak that is shorter than a step of the solver, such as one of 1 ms in a run of 10 s | The run can step over it. An [event](language/events.md) that waits for it does not happen, and the results do not show it | no | Set the longest step (`--max-step`) below the length of the peak. Sources of the library with pulses name their edges, tables over time their points, and they are not concerned |
| [Phasors](phasors.md) with a synchronous machine in a network that is not balanced | Currents. In a test with a fault of one phase at the machine they were wrong by as much as their own size | mostly: `phasor-pulsation` | Simulate such cases without `--phasor` |
| Two solids that [touch](multibody.md#contact), neither of them a plane, with little `braking` | The energy after a bounce. Soft bodies gained up to 45 % or lost up to 35 % in 1.5 s | `little-braking` | Use a larger `braking`; from 0.2 for `braking` times the speed of the impact, none gained anything |
| Two solids of which one is a hull with many edges | A contact can begin too early, by up to 5 cm for solids of 1 m. This was so for 2 of 40,000 random pairs of hulls, up to 8 of 20,000 pairs of a block and a hull, and 3 of 6,000 pairs of a cylinder and a prism | no | Use simple shapes, or look at `gap` in the results |
| A [cable](multibody.md) that would hang loose | It pushes instead | no | Look for a `tension` below zero |
| A [mooring line](water.md#moorings) that is loose, with few pieces | Its tension, by 3 % at rest for one line of 20 pieces | no | Compare with twice as many pieces |
| A switch in your own equations joins a coil and a capacitor without `--conserve-impulses`, as in `u == -v` from some moment on | The voltage of the capacitor can jump, and everything after it is wrong. Circuits of switches, diodes, coils and capacitors of the library were right in the tests. Corrected after 0.1.0 | `unbalanced-impulse` | Set [`--conserve-impulses`](language/events.md) |
| Moving bodies are joined, or an input jumps across capacitors in series, without `--conserve-impulses` | Speeds and voltages after the jump, and the account of energy | `unbalanced-impulse` or a similar warning | Set [`--conserve-impulses`](language/events.md) |
| [Steps with a fixed cost](realtime.md) and generated C, for liquids and for fluids that boil or condense | The few iterations of a step may not be enough, and values are then far off | the status of each step | Check the status; use variable steps for such models |
| The same, in a [model that was split](realtime.md#splitting-a-model) and goes far away from its start | It can slowly become inaccurate | only for fast changes: `PARTS_DIFFER` | `compare` a run that is as long and goes as far as the real one |
| The same, with a constraint that limits positions, as in a pendulum | Forces in the first two steps after the start and after a jump | no | Leave these steps out |
| [Accounts of energy](language/reference.md#energy) of a component of your own with a state and signal inputs, or with several losses | The split between stored and lost | no | State both in the component, as the page describes |
| An imported [FMI unit](fmi.md) whose description leaves out what a value depends on | Whatever follows from that value | no | Compare with a run of the unit alone |
| An analysis of [noise](bindings.md#analyses) of a circuit with parts of the library or of a SPICE netlist | Their noise is missing, also that of resistors, and `kf`, `af` and `nlev` do nothing. Without other sources the result is zero. Only sources in Verilog-A and in compiled compact models count | no | Write the parts whose noise matters in Verilog-A, and look at the list of sources in the result. The [noise of radio circuits](radio.md#noise) has that of resistors and other passive parts |
| The mass of a [mesh](multibody.md) with a density, if its surface cuts through itself | Mass, centre and inertia | no | Repair the mesh, or give the mass as numbers |
| A network is split with a [coupler](large-networks.md) whose delay is too long | Everything near the coupler | the report has the largest error; the run ends only if the coupler has a `limit` | Set `limit`, or compare with a run in one piece |
| A [search for the best design](bindings.md#the-best-design) among more whole numbers and lists than it computes | A better design can exist. In a test with 5.8 million combinations the search missed the best one | the answer says that it only searched | Allow more combinations, or search again with fewer choices |
| Sensitivities after an event | They may be wrong | `uncertain-sensitivity` | Compare with two runs |

These differences are intended, but can surprise:

- **Names depend on the folder that you open.** The folder is the root of all names. A component in `models/parts/heater.scape` is `parts.heater` if you open `models`, and `heater` if you open `models/parts`; a model that uses `parts.heater` is found only in the first case, and is an error in the second. The same holds for `add_text` with a path such as `parts/heater.scape` in all languages, and for a model with several files that the editor saved. Always open the folder at the top.
- Contacts of a [mesh](multibody.md) use its convex hull, so a hole or a hook does not catch anything.
- Generated C calls functions such as `exp` of your system, whose last digits can differ from those of the engine. On macOS, 3 of 205 models differed by more than 1e-9, the worst by 2e-6. [The page](realtime.md) says how.
- An oscillation about as small as the tolerance can die out with the default method. Larger ones keep their amplitude. Use narrower tolerances if a tiny one matters.
- Where the public guides of the Simscape language leave a behaviour open, rustscape has a rule of its own. [Compatibility](compatibility.md) marks these places "unverified".
- [SPICE](spice.md#differences-from-ngspice) lists the points at which transistors differ from ngspice on purpose.

### What works, and how it is tested

"Conformance" means the [cases](../conformance/README.md) with references that rustscape did not produce: closed forms, documented rules and published solutions.

| Part | Tested against | Not tested, or missing |
|---|---|---|
| [Scape](language/reference.md) and the Simscape language | Conformance, for each feature of [the list](compatibility.md) | MathWorks products: no result was ever compared with theirs |
| Solver and events | Closed forms, and published stiff problems: Robertson, HIRES, a transistor amplifier and a ring modulator | |
| [Library](library/README.md): electrical, magnetic, mechanical, thermal, signals | Closed forms, and accounts of energy for the components | |
| Fluids: liquids, gas, moist air, fluids that boil | Closed forms, published equations of state, and accounts of mass and energy | Mixtures of gases, heat exchangers between different fluids |
| [Packages](packages.md) for electrical networks, drivelines, mechanics, batteries, electronics, energy, fluid power, piping, vehicles and power from waves | Theory, energy, and measured discharges of one battery cell. The electrical package also solves a published network of 14 buses | Resonant and thyristor converters, reluctance and single-phase machines, transformers with saturation, heat pumps, compressors from maps, heat exchangers between different fluids and mixtures of gases are still planned. Parts for mechanics, piping and circuits agree with closed forms and published values, but none was compared with a measurement. Parameters are examples, not those of products |
| [Mechanisms](multibody.md), beams, contact, [bodies in water](multibody.md#bodies-in-water), waves and drag | Closed forms, energy and momentum | Gears between crossing axes, tyres from measurements, plates |
| [Parts from STEP files](cad.md) | Closed forms, and volumes of public files from another program | Files of many CAD programs: only a few were tried |
| [Bodies in water waves](water.md), alone and in mechanisms | The exact linear answers for a sphere and for two bodies in all motions, public files of five programs for the same sphere, and [stored runs of WEC-Sim](water.md#compared-with-wec-sim) for the converter RM3 in heave and, for its slow waves, the flap OSWEC. Closed forms for the pressure on the [real shape](water.md#the-real-shape-of-a-body), and a measured drop of a sphere by hand. [Moorings](water.md#moorings): the elastic catenary, a swinging chain, and a run of MoorDyn with a moved line | The waves that a body makes and scatters in large motions, for which the theory is wrong and a run only warns; the [mean force of waves](water.md#drift) that lets a body drift; lines that bend stiffly or touch bodies; WAMIT and Aqwa in the tests of the repository |
| [Tests of models](model-tests.md) and the difference of two versions | Tests that must pass and tests that must fail; the note at the line of a wrong limit in a proposed change on GitHub; pictures by eye | Tests are written as text: neither the model editor nor other editors have forms for them. The report in a browser is compared with that of the command in the checks of the page |
| [Verilog-A](language/verilog-a.md) | Conformance for each clause. A diode, a bipolar transistor, PSP and BSIM4 agree with ngspice 47 within 0.1 percent, at 27 degrees Celsius and for one set of parameters each | Other parameters and temperatures of these large models |
| [SPICE netlists](spice.md) | ngspice 47, within 0.1 percent except for the listed differences | BSIM and other large models in netlists |
| [Digital Verilog](language/verilog.md) and [mixed signals](language/mixed-signal.md) | Programs whose results were worked out from the rules | Switches between nets and timing checks. The waveform files were not opened in GTKWave as a part of the tests |
| [Compiled compact models](osdi.md) | A library that the tests build, and by hand those of OpenVAF | A library that a compiler wrote in version 0.4 or 0.5. The comparison with the same models in Verilog-A is not finished |
| [FMI](fmi.md) | Export and import again in the tests; by hand, the reference units of the Modelica Association | See 0.6 below |
| [Analyses](bindings.md): operating points, linear models, sweeps, sensitivities, fits, noise | Closed forms | Noise of the parts of the library and of SPICE netlists, see above |
| [States that repeat](periodic.md) by harmonic balance: `rustscape periodic`, all bindings, and the crate `rustscape` with the feature `periodic` | Closed forms, runs over time, 21 circuits in Ohmic, and 1,600 circuits put together by chance | In the pages, only the model editor has it, for spectra. It refuses events that change equations, delays and digital parts |
| [Search for the best design](bindings.md#the-best-design) | Published problems whose best place is known, and closed forms; the same bits in all languages | |
| [Radio circuits](radio.md): S-parameters, noise, Touchstone files, and lines with losses | Closed forms, files of many programs, and a second simulator for a transistor stage. Lines on boards agree with a solution of the field without dispersion | Coupled strips on boards at high frequencies, for which there was nothing to compare with, and all lines on boards against measurements |
| [Fits to tables with measurements](command-line.md#parameters-from-measurements) | Closed forms, 100 random fits whose intervals must contain the truth, `fit` in Rust to the last bit, and a public measurement of battery cells | In a page, a fit takes up to 100,000 values and computes one run at a time. The files for the tests are made up in the form of usual programs, not written by them |
| [Why a run did what it did](why.md) | Closed forms for linear, nonlinear and switched models; the terms of every variable in the examples of the library and the packages add up to its value, and so do those of single parts on a bench; the same bits in all languages | 54 of 621 parts do not run alone on such a bench. Digital parts, runs in pieces and netlists have no answers |
| [Notebooks](bindings/python.md#in-a-notebook) | JupyterLab and Notebook 7 in Chromium and Firefox, and VS Code, on macOS. [Versions](bindings/python.md#which-notebooks-show-it) | Colab, Linux and Windows |
| [Large networks](large-networks.md), with threads and in pieces | The same results with 1 to 16 threads. Pieces are compared with the same network in one piece | There are no couplers for fluids other than isothermal liquids |
| [Fixed steps and C code](realtime.md) | The engine itself on all conformance cases that allow it, and [an ESP32](realtime-boards.md) | Other boards. Two of six models are too slow for real time there |
| [C, C++, Python and Lua](bindings.md) | One scenario that must give the same bits as in Rust | The build of Python without a global lock is not supported |
| [Language server](editors.md) | Tests of the protocol; an answer after 2.5 ms in a project of 1,000 files | Other editors than Visual Studio Code were not tried |
| [Model editor](model-editor.md) | Tests with a simulated mouse and keyboard, and the page in Chromium, Firefox and WebKit | Touch and screen readers. It is the youngest part |

### Conditions of the roadmap that are not met

The [roadmap](../ROADMAP.md#exit-criteria) has conditions for the releases 0.1 to 0.9. A release also needs its changes to be finished and archived. This version comes before all of that is so:

| Release | Condition | State |
|---|---|---|
| 0.1 | Closed forms on Linux, macOS and Windows; stiff test problems | Met. Linux and Windows are tested by the workflows, macOS by hand before each change |
| 0.2 | Energy audit of the library; a motor drive across four domains | Met |
| 0.3 | The same bits from all five languages on each platform; wheels install without a compiler | Met. The workflow of a release compares all languages with its own files on Linux and macOS, each with x86-64 and Arm, and on Windows, and installs the wheels there |
| 0.4 | Four compact models within 0.1 percent of ngspice | Met, for the parameters in [the table](language/verilog-a.md#comparison-with-ngspice) |
| 0.5 | C code agrees with the engine; step times for one board | Met |
| 0.6 | Exported units pass the FMI checker and run in two other tools | **Not shown.** The repository has no record of the tools and their versions, and no test repeats it. The work on compiled compact models is not finished either |
| 0.7 | A buck converter with a digital controller, and a converter with successive approximation | Both run in the tests. **Not finished:** waveform files in GTKWave |
| 0.8 | Mass and energy of four systems with fluids | Met in the tests. **Not finished:** the service for properties of fluids |
| 0.9 | Feedback under 100 ms in 1,000 files | Met. The workflow of a release tests the extension on the same five systems |

### What to know before you install it

- The programs have no signature, so macOS and Windows warn. [Installing](install.md) says what to do.
- On Linux, the model editor needs a newer system than the other programs, and it has no program for Macs with Intel processors.
- The package for LuaRocks builds the module with Rust. The finished modules are files of the release.
- Crates whose description says that they are internal can change in every release.
