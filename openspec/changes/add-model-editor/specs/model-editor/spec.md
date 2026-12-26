# Spec Delta

## Purpose

Lets people build, run and study models in text and as block diagrams, in a browser or on the desktop.

## ADDED Requirements

### Requirement: Text and diagram together
The editor SHALL show a model as text and as a block diagram, and a change in one SHALL appear in the other.

#### Scenario: From diagram to text
- **WHEN** a resistor is placed in the diagram and connected
- **THEN** the text has its declaration and connection

#### Scenario: Mistake in the text
- **WHEN** the text has a mistake
- **THEN** the message is at its line, and the last good diagram stays visible

#### Scenario: Only the mouse
- **WHEN** a circuit is built from an empty model with the mouse alone and run
- **THEN** its curve agrees with the closed form

### Requirement: The whole library
The palette SHALL offer every component of the library and of the packages of the project, found by name, domain and description, with its documentation.

#### Scenario: Nothing left out
- **WHEN** each component of the library and packages is placed in turn
- **THEN** each one appears with its ports, and its parameters can be set with units

### Requirement: Runs and results
The editor SHALL run the model and show its curves, messages and energy, let faults be chosen, and show the motion of a mechanism.

#### Scenario: Value still being typed
- **WHEN** a parameter is typed and the model is run without leaving the field
- **THEN** the run uses the new value, or says why it was refused

#### Scenario: Same result
- **WHEN** an example runs in the editor and with the command line at the same tolerance
- **THEN** the recorded values agree within the tolerance

#### Scenario: Long run
- **WHEN** a run takes long
- **THEN** the editor stays usable and the run can be stopped

### Requirement: Examples and files
The editor SHALL open examples from each field, open and save files of the visitor, keep the last work in the browser, and share a model as a link.

#### Scenario: Nothing leaves the computer
- **WHEN** a model is edited, run, saved and shared as a link in a browser that records requests
- **THEN** all requests go to the site itself, and none has the model in it

### Requirement: Browsers
The editor SHALL work in current Chrome, Firefox and Safari with WebGPU or WebGL 2, and SHALL offer the page with the text editor where neither exists.

#### Scenario: No graphics
- **WHEN** a browser has neither WebGPU nor WebGL 2
- **THEN** the page says so and links to the page with the text editor
