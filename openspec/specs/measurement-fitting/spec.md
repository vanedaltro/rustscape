# measurement-fitting Specification

## Purpose
Compares runs of a model with measured tables and fits uncertain parameters to them, without a program.

## Requirements

### Requirement: Measured tables
The system SHALL read tables as text with a time column, and SHALL show how it understood separators, decimal signs, names and units before it uses them. It SHALL name the line of what it cannot read.

#### Scenario: Decimal commas
- **WHEN** a file separates columns by semicolons and has decimal commas
- **THEN** the preview shows the right numbers, and the user can change what was understood

#### Scenario: Gap in the data
- **WHEN** a value is missing in a row
- **THEN** the other values of the row are used, and the system says how many are missing

#### Scenario: Value with two meanings
- **WHEN** a value such as `1,234` can be read in two ways
- **THEN** the system asks which one is meant, and does not use the column before the answer

### Requirement: Columns and variables
The user SHALL match columns with variables or inputs of the model. The system SHALL convert units, and SHALL refuse units that do not fit. Names and units in a table SHALL only be proposals. A name of a table or column that has several meanings SHALL be refused.

#### Scenario: Measured input
- **WHEN** a column is matched with an input
- **THEN** the run gets the measured values of that input over time

#### Scenario: Two tables with one name
- **WHEN** a question names a table and two open tables in different folders could be meant
- **THEN** the system refuses the question with a message and takes neither of them

### Requirement: Fit without a program
The system SHALL fit the parameters that the user chooses, in the model editor and with a command, and both SHALL give the values that the same fit gives in Rust.

#### Scenario: Known parameters
- **WHEN** the measurement comes from the model with known parameters and noise with a known deviation
- **THEN** the intervals with 95 percent contain the true values in 90 to 99 of 100 such fits

#### Scenario: Repeat a fit
- **WHEN** a fit of the editor is saved and given to the command
- **THEN** its values are the same

### Requirement: Certainty
The system SHALL show how certain each parameter is, and SHALL name parameters that the measurement does not determine.

#### Scenario: Parameters that hide each other
- **WHEN** only the product of two parameters affects the measurement
- **THEN** the system names both and gives no interval for them

### Requirement: Check with other data
The system SHALL let the user keep trials or spans out of the fit, and SHALL state the error there separately.

#### Scenario: Model that only follows its own data
- **WHEN** the error in the data for checking is much larger than in the fitted data
- **THEN** the answer says so

### Requirement: Comparison in the editor
The model editor SHALL show measured and simulated curves together, and SHALL write the values into the text only when the user asks for it. The curve before a fit SHALL be that of the model as its text has it. The editor SHALL NOT send or keep measurements.

#### Scenario: Take the values
- **WHEN** the user accepts a fit
- **THEN** the text has the values in the units that it had before, and one step back restores it

#### Scenario: Something changed after the fit
- **WHEN** the text, the question or a table changes
- **THEN** the answer of the earlier fit is no longer shown
