# piping-pack Specification

## Purpose
Offers parts for the transport of liquids, gases and heat in buildings and plants.

## Requirements

### Requirement: Pumps and fans
The package SHALL have pumps and fans that follow curves and similarity laws, and jet pumps. Each part SHALL state its energy, what it neglects, and the source of its equations.

#### Scenario: Operating point
- **WHEN** a pump with a known curve works on a pipe with known losses
- **THEN** flow and pressure are where both curves meet, within 1 percent

#### Scenario: Two pumps
- **WHEN** two equal pumps run in series and in parallel
- **THEN** heads add in the one case and flows in the other

### Requirement: Valves
The package SHALL have valves with stated characteristics, for control, mixing, balancing, temperature and safety. Each part SHALL state its energy, what it neglects, and the source of its equations.

#### Scenario: Flow coefficient
- **WHEN** a valve is open and has the pressure difference of its coefficient
- **THEN** the flow is that of the definition within 1 percent

#### Scenario: Liquid that would boil
- **WHEN** the pressure in the valve falls below that of vapour
- **THEN** the flow stops growing, and the run says so

### Requirement: Pipes and ducts
The package SHALL have bends, branches, changes of area, insulated and buried pipes, and long pipes with pressure waves. Each part SHALL state its energy, what it neglects, and the source of its equations.

#### Scenario: Closing valve
- **WHEN** a valve at the end of a long pipe closes at once
- **THEN** the rise in pressure agrees with that of Joukowsky within 5 percent

#### Scenario: Insulated pipe
- **WHEN** warm water flows through a pipe in cold air
- **THEN** the temperature at its end agrees with the closed form within 1 percent

### Requirement: Tanks and heating
The package SHALL have tanks, expansion vessels, and parts that give and take heat. Each part SHALL state its energy, what it neglects, and the source of its equations.

#### Scenario: Heating circuit
- **WHEN** a boiler, a pump, valves and radiators run for a day
- **THEN** mass and energy close within the tolerance of the run

#### Scenario: Tank runs empty
- **WHEN** more water leaves a tank than it has
- **THEN** the flow ends without a negative level
