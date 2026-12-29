# Tasks

## 1. Trial

- [x] 1.1 Simulate a sphere in heave with the parts that exist, compare it with exact answers and a measurement, and write the result into the design
- [x] 1.2 Keep the sphere as an example with its sources and licences, checked by a test

## 2. Waves and coefficients

- [x] 2.1 Add regular waves and irregular seas from the spectra of Pierson-Moskowitz and JONSWAP, from tables and from measured heights, with direction, depth, a seed and a soft start, and verify height, period and spectrum
- [x] 2.2 Turn the memory of the water into passive ordinary equations with a stated error, and verify them against the convolution
- [x] 2.3 Read the files of WEC-Sim, Capytaine, NEMOH, WAMIT and Aqwa, report false values, and verify them with the public examples and with damaged files

## 3. Bodies in water

- [x] 3.1 Let bodies have an added mass of 6 by 6, also between bodies, and verify it with closed forms and the energy balance
- [x] 3.2 Add buoyancy, wave forces and memory to bodies of a mechanism, and verify free decay and regular waves
- [x] 3.3 Add linear and quadratic drag, Morison elements and currents, and verify them with closed forms
- [x] 3.4 Compare RM3 in heave with the regression cases of WEC-Sim, in regular and irregular waves
- [x] 3.5 Add buoyancy and wave pressure on the real shape, and verify them with the sphere that is dropped from half a diameter
- [x] 3.6 Warn when a body moves too far for the linear theory, with its size from its shape or from the user, and verify it with the sphere
- [x] 3.7 Keep the parts for water out of the engine that every visitor loads, before more of them are added
- [x] 3.8 Compare OSWEC with WEC-Sim curve by curve, as far as the phases of its waves are known
- [x] 3.9 Explain why RM3, free in all six motions, drifted 55 m in 100 s against the waves, and correct it or say what is missing

## 4. Converters

- [x] 4.1 Make the package `marine` with a hydraulic and a direct power take-off, and verify their energy balance
- [x] 4.2 Add passive, reactive and latching control, and verify the known best damping for a regular wave
- [x] 4.3 Give the component that `rustscape waves write` makes an account of its energy, and suggest a soft start for bodies that nothing holds

## 5. Moorings

- [x] 5.1 Add moorings as matrices and tables, and verify them with a catenary
- [x] 5.2 Add lines that move, with drag and contact with the seabed, and compare them with the original MoorDyn

## 6. Studies and use

- [x] 6.1 Compute the power for each sea state and the energy of a year, and search the best power take-off for a site
- [ ] 6.2 Show the surface of the sea in the view of motions, and verify it in all browsers
- [x] 6.3 Write a tutorial with RM3 from the wave to the grid, checked by a run
