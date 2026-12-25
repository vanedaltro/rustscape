# battery-pack Specification

## Purpose
Predicts battery voltage, temperature and life at cell and pack level.

## Requirements

### Requirement: Cell behaviour
Cells SHALL model open-circuit voltage, resistance and dynamic response against charge and temperature.

#### Scenario: Constant-current discharge
- **WHEN** a cell is discharged at a constant rate
- **THEN** removed charge equals current times time within 1e-6 relative

### Requirement: Pack assembly
Users SHALL be able to define packs by series and parallel counts with cell-to-cell variation.

#### Scenario: Weak cell
- **WHEN** one cell has lower capacity
- **THEN** it reaches its voltage limit first

### Requirement: Ageing
Cells SHALL optionally lose capacity and gain resistance with cycling and time.

#### Scenario: Repeated cycles
- **WHEN** a cell with ageing on runs 100 cycles
- **THEN** capacity decreases steadily and never rises
