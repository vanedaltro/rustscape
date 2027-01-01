# propulsion-pack Specification

## Purpose
Predicts thrust, flight time, losses and temperatures of electric drives for aircraft, from the battery to the propeller.

## Requirements

### Requirement: Motors with losses
Motors SHALL take the numbers of a data sheet, SHALL have losses in the winding, the iron and the bearings, and SHALL warm up. Their resistance SHALL rise with the temperature.

#### Scenario: Motor without load
- **WHEN** a motor filled from a data sheet runs without load at the voltage of the sheet
- **THEN** its speed and its current agree with the sheet within 1 percent

#### Scenario: Hot winding
- **WHEN** a motor gives a constant torque until its temperature is steady
- **THEN** the temperature agrees with the closed form for its losses and its path of heat within 1 percent

### Requirement: Speed controllers
Speed controllers SHALL follow a throttle, SHALL limit the current of the motor and the lowest voltage of the battery, and SHALL state their losses. They SHALL offer averages, commutation and pulses with the same ports and parameters.

#### Scenario: Limit of the current
- **WHEN** the throttle jumps from rest to its end
- **THEN** the average current of the motor over any 5 ms stays below the limit, and the controller says that it limits

#### Scenario: Three depths
- **WHEN** the same drive runs at a constant throttle in all three depths
- **THEN** thrust and power of the battery agree within the difference that the page states

### Requirement: Cells for high currents
The package SHALL offer lithium polymer cells whose voltage depends on charge, current and temperature, and packs of them in series and in parallel.

#### Scenario: End of a flight
- **WHEN** a drive asks for constant thrust until the battery is empty
- **THEN** the current rises while the voltage falls, and the controller reduces the power at the lowest voltage

### Requirement: Air at a height
Propellers SHALL use the density of the air at the height of the flight, by the International Standard Atmosphere or as an input.

#### Scenario: Thin air
- **WHEN** a propeller turns at the same speed and advance ratio at sea level and at 3000 m
- **THEN** the ratio of the thrusts is that of the densities in the published table within 0.1 percent

### Requirement: Flight from a table
A drive SHALL run a flight that is given as a table of time, thrust or throttle, air speed and height, and SHALL end with an account of the energy by each loss.

#### Scenario: Account of a flight
- **WHEN** a flight has ended
- **THEN** the work in the air and all losses add up to the energy from the battery within 0.1 percent

#### Scenario: Thrust that is not possible
- **WHEN** the table asks for more thrust than the drive can give
- **THEN** the run warns with the time and the thrust that is missing

### Requirement: Range of each part
Each part SHALL say what it neglects, and SHALL say if it was compared with a measurement.

#### Scenario: No measurement
- **WHEN** no public measurement of a whole drive was compared
- **THEN** the page of the package says so
