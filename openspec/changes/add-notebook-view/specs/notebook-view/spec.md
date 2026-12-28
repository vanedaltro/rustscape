# Spec Delta

## Purpose

Shows models, results and runs of the Python package in the output of notebook cells.

## ADDED Requirements

### Requirement: Pictures in cells
The system SHALL show the diagram of a model, the curves of results and the motion of a mechanism as the output of a cell, with no other package than those that it needs anyway.

#### Scenario: Last line of a cell
- **WHEN** a cell ends with the results of a run
- **THEN** its output has curves with names, units and a time axis

#### Scenario: Outside of a notebook
- **WHEN** the same object is printed in a terminal
- **THEN** its text is as before

### Requirement: Saved notebooks
Pictures SHALL stay visible in a saved notebook that is opened without a network and without the package. If a page was loaded again during a run, the user SHALL be able to get the last picture by showing the view in a cell again.

#### Scenario: Notebook of somebody else
- **WHEN** a saved notebook with motion is opened on a computer without the package
- **THEN** its diagrams and curves are visible at once, and the motion can be played after the reader has trusted the notebook, or in an exported page

### Requirement: Bounded output
The system SHALL limit the size of what it puts into a notebook, and SHALL say in the output what it left out.

#### Scenario: Long run
- **WHEN** results have ten million values
- **THEN** the output of the cell has at most 2 MB and still shows the largest and smallest values

### Requirement: Safe output
Names and texts of a model SHALL never run as code in a notebook.

#### Scenario: Name with a script
- **WHEN** a model has a script in its title
- **THEN** the notebook shows it as text

### Requirement: Live view
The system SHALL offer an extra that shows a run while it goes on, and lets the user pause it, choose its pace and change its inputs. The system SHALL show the progress of fits and of searches for a design without that extra. While a cell waits for a run, the view SHALL say that controls answer after the cell.

#### Scenario: Same results
- **WHEN** a run is shown and nobody changes an input
- **THEN** its results are identical to those of a run without a view

#### Scenario: Stopped cell
- **WHEN** the user stops the cell of a run
- **THEN** the run ends and keeps its results up to then

#### Scenario: Stopped search
- **WHEN** the user stops the cell of a search for a design
- **THEN** the search ends, and the view keeps the best design so far
