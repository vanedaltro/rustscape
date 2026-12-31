# model-tests Specification

## Purpose
States what must hold for a model in a file beside it, checks it on request and in services, and shows what changed between two versions of a model.

## Requirements

### Requirement: Tests beside a model
The system SHALL read tests from a file beside a model. A test SHALL state a limit for a measure of a run, a stored curve with a tolerance, or an error that must happen, and MAY have several cases with their own parameters and inputs.

#### Scenario: Limit in two cases
- **WHEN** a winding must stay below 80 degrees Celsius with a light and a heavy load, and it reaches 85 with the heavy one
- **THEN** the test fails, and the report names the case, the variable, 85 degrees and the time

#### Scenario: Misspelt variable
- **WHEN** a test names a variable that the model does not have
- **THEN** the test counts as one that could not run, with the line of the mistake and similar names

### Requirement: Run all tests
The system SHALL run all tests of a project with one command, in parallel, with the same report for every number of threads. Its exit code SHALL be 0 if all tests passed, 1 if one failed, 2 if it found no test or the command itself is wrong, and 3 if none failed but one could not run.

#### Scenario: One failure
- **WHEN** one of ten tests fails
- **THEN** the other nine are still run, and the command ends with an error code

### Requirement: Stored curves
The system SHALL compare a run with a stored curve within a tolerance for the value and one for the time. It SHALL change stored curves only when the user asks for it.

#### Scenario: Other step size
- **WHEN** the solver takes other steps and the curve is the same within the tolerance
- **THEN** the test passes

#### Scenario: First and largest difference
- **WHEN** a curve leaves the tolerance
- **THEN** the report has the first moment and the largest difference

### Requirement: Results for services
The system SHALL write results in a form that common services for testing read, and as notes at the lines of the tests in GitHub.

#### Scenario: Change on GitHub
- **WHEN** a proposed change breaks a test
- **THEN** the proposal shows the failed test with its reason

### Requirement: Changed diagrams
The system SHALL draw the difference between two versions of a model, and SHALL tell apart parts and connections that are new, removed, moved or have other values.

#### Scenario: Another resistor
- **WHEN** only the value of a resistor differs
- **THEN** the picture marks this resistor with the old and the new value, and nothing else

#### Scenario: Only the text was formatted
- **WHEN** two versions differ only in spaces and comments
- **THEN** the system says that the model is the same

### Requirement: Tests in the editor
The model editor SHALL show the tests of a project, run them with the report of the command, and show the curve and the limit of one that failed. A change of a model, a test or a stored curve SHALL end a run, and earlier results SHALL be marked as old.

#### Scenario: Look at a failure
- **WHEN** the user chooses a failed test
- **THEN** the editor shows the curve with the limit at the moment of the failure

#### Scenario: Replace a stored curve
- **WHEN** the user asks to replace stored curves
- **THEN** the editor first says which ones, and a button puts the old ones back until another model is opened or the editor is closed

### Requirement: Tests while writing
The language server SHALL show mistakes in files of tests while somebody types, and SHALL run tests on request without holding up other answers. A failed test SHALL be shown at the line of its limit until a file that it depends on changes.

#### Scenario: Correct a model
- **WHEN** a failed test is shown at its limit and the user changes the model
- **THEN** the note goes, and comes again only if a new run fails
