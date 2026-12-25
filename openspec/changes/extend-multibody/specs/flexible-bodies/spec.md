# Spec Delta

## Purpose

Covers arms, blades and shafts that bend noticeably.

## ADDED Requirements

### Requirement: Beams
The system SHALL model beams that stretch, bend and twist, with damping, joined like other bodies.

#### Scenario: Load at the end
- **WHEN** a beam held at one end carries a load
- **THEN** its bend agrees with beam theory for small loads and with a published solution for large ones

#### Scenario: Vibration
- **WHEN** a beam vibrates freely
- **THEN** its lowest frequencies agree with theory within 1 percent
