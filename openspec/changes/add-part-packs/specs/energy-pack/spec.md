# Spec Delta

## Purpose

Covers small and large supplies of energy.

## ADDED Requirements

### Requirement: Solar cells
The pack SHALL provide solar cells and arrays that depend on light and temperature.

#### Scenario: Data sheet
- **WHEN** an array is described by the numbers of a data sheet
- **THEN** open voltage, short current and the point of most power are met

### Requirement: Cells with hydrogen
The pack SHALL provide fuel cells and electrolysers with their use of gas and heat.

#### Scenario: Faraday
- **WHEN** a fuel cell gives a constant current
- **THEN** the hydrogen used agrees with the law of Faraday

### Requirement: Storage
The pack SHALL provide supercapacitors with leakage and slow charge.

#### Scenario: Rest
- **WHEN** a cell is charged and left alone
- **THEN** its voltage falls as charge moves to the slow branch, and then by leakage

### Requirement: Heating and cooling
The pack SHALL provide heat exchangers between different fluids, heat pumps and tanks with layers.

#### Scenario: Heat pump
- **WHEN** a heat pump runs steadily
- **THEN** the heat that it delivers equals the heat that it takes plus its work
