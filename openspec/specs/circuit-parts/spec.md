# circuit-parts Specification

## Purpose
Offers parts for electronic circuits at the level of a circuit board, filled from data sheets.

## Requirements

### Requirement: Semiconductors
The package SHALL have transistors, diodes, thyristors and optocouplers from the numbers of a data sheet. Each part SHALL state its energy, what it neglects, and the source of its equations.

#### Scenario: Numbers of a data sheet
- **WHEN** a part is made from the points of a data sheet
- **THEN** a run at these points gives them within 2 percent

#### Scenario: Thyristor
- **WHEN** the current falls below the holding current
- **THEN** the thyristor stops conducting and stays so until it is fired again

### Requirement: Real passive parts
The package SHALL have capacitors, coils and converters between forms of energy with their losses and limits. Each part SHALL state its energy, what it neglects, and the source of its equations.

#### Scenario: Coil that saturates
- **WHEN** the current grows beyond the stated limit
- **THEN** the inductance falls as stated, and the energy closes

#### Scenario: Peltier element
- **WHEN** a current flows through a Peltier element
- **THEN** heat and electrical power agree with the closed form, and the first law holds

### Requirement: Analog and digital circuits
The package SHALL have amplifiers, comparators, timers, logic, converters and drivers with levels, delays and limits. Each part SHALL state its energy, what it neglects, and the source of its equations.

#### Scenario: Timer
- **WHEN** a timer oscillates with two resistors and a capacitor
- **THEN** period and duty agree with the closed form within 1 percent

#### Scenario: Supply that is missing
- **WHEN** a circuit has no supply
- **THEN** its outputs do not drive anything

### Requirement: Supplies and chargers
The package SHALL have regulators, converters and chargers in an averaged and a switching form. Each part SHALL state its energy, what it neglects, and the source of its equations.

#### Scenario: Two forms
- **WHEN** a converter runs in both forms at the same load
- **THEN** the mean output agrees within 2 percent

#### Scenario: Light load
- **WHEN** the current in the coil of a converter reaches zero
- **THEN** the output follows the relation for that case and not the one for a current that never ends
