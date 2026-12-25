# driveline-pack Specification

## Purpose
Models mechanical power transmission and longitudinal vehicle behaviour.

## Requirements

### Requirement: Transmission elements
The pack SHALL provide clutches, brakes, simple and planetary gears, differentials and flexible shafts.

#### Scenario: Planetary set
- **WHEN** the ring gear is held and the sun is driven
- **THEN** carrier speed follows the tooth-count relation

### Requirement: Engagement
Clutches SHALL lock and slip without step-size stalls.

#### Scenario: Gear shift
- **WHEN** one clutch releases as another engages
- **THEN** the shift completes and energy lost equals clutch heat
