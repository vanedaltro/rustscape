# live-view Specification

## Purpose
Shows mechanisms and curves while a model is simulated, and lets somebody steer the run.

## Requirements

### Requirement: Motion during a run
The system SHALL show the bodies of a mechanism and chosen variables while the run goes on.

#### Scenario: Same results
- **WHEN** a model runs once with a view and once without
- **THEN** all recorded values are identical

#### Scenario: Slow view
- **WHEN** the view needs longer for a picture than the run for the step
- **THEN** pictures are left out, and the run is not slower than without a view by more than 5 percent

### Requirement: Pace
The system SHALL run at a chosen ratio to the clock if asked, and SHALL say when it cannot keep it.

#### Scenario: Too slow
- **WHEN** a model needs more time than the clock gives
- **THEN** the view shows how far it is behind

### Requirement: Changes while watching
The system SHALL let inputs be changed during a run and SHALL record each change with its time. With simulation units, a change SHALL take effect at the end of the step in progress. Changes that would come at or after the end of a run SHALL be reported.

#### Scenario: Repeated run
- **WHEN** the recorded changes are given to a run without a view, and the first run did not go back to a snapshot
- **THEN** the results are identical

### Requirement: Private view
A view in a browser SHALL be readable only on the same computer and only with the link that the program gave.

#### Scenario: Other page
- **WHEN** another page in the browser or another computer asks for the stream
- **THEN** it gets nothing
