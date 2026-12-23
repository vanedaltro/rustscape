# Tasks

## 1. Results

- [ ] 1.1 Implement column storage, hierarchical names, units and selection patterns and verify against a 1,000-variable model
- [ ] 1.2 Implement CSV, Parquet and Arrow export and verify files load in pandas with names and units
- [ ] 1.3 Implement energy accounting per component and verify totals close on the motor-drive model

## 2. Static analyses

- [ ] 2.1 Implement operating point and trimming and verify a trimmed vehicle model has zero acceleration
- [ ] 2.2 Implement grid, list and Monte Carlo sweeps and verify results do not depend on thread count

## 3. Linear analyses

- [ ] 3.1 Implement linearisation and verify matrices against finite differences and a closed-form motor
- [ ] 3.2 Implement frequency response, poles and zeros and verify RLC magnitude and phase

## 4. Sensitivity

- [ ] 4.1 Implement forward sensitivities, including through events, and verify against differenced simulations
- [ ] 4.2 Implement least-squares parameter fitting and verify recovery of known parameters from noisy data

## 5. Bindings

- [ ] 5.1 Expose every analysis in Rust, C, C++, Python and Lua and verify the shared scenario suite
