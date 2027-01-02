# website Specification

## Purpose
Presents the project on a public site, where visitors read the documentation, see results and run models.

## Requirements

### Requirement: Models in the browser
The site SHALL let a visitor change a model in text, run it and see its curves, without installing anything and without sending the model anywhere.

#### Scenario: Same result
- **WHEN** an example runs in the browser and with the command line at the same tolerance
- **THEN** the recorded values agree within the tolerance

#### Scenario: Mistake in a model
- **WHEN** the text has a mistake
- **THEN** the page shows the message of the compiler with its line

#### Scenario: Endless run
- **WHEN** a model does not finish within the limit
- **THEN** the run stops, the page says why, and stays usable

### Requirement: Gallery
The site SHALL show machines of at least five fields, each with a picture made from its results, its model file and the command that repeats it.

#### Scenario: Results that no longer fit
- **WHEN** a change of the engine changes the results of a machine in the gallery beyond the tolerance
- **THEN** the build of the site shows the new results, or fails

### Requirement: Documentation on the site
The site SHALL have the tutorial, the guides, the language reference and the pages of the library, with search.

#### Scenario: Link inside the documentation
- **WHEN** the site is built with a link to a page or heading that does not exist
- **THEN** the build fails and names it

### Requirement: Languages
The site SHALL have its first page, the tour and the page that runs models in English, Brazilian Portuguese and Spanish, with a way from each to the others, and SHALL mark links in a text that lead to a page which is only in English.

#### Scenario: Text without a translation
- **WHEN** the site is built with a text on one of these pages that a language lacks
- **THEN** the build fails and names the text

#### Scenario: Words of a script
- **WHEN** a visitor runs a model on the Portuguese page
- **THEN** the state of the run and the names of its results are in Portuguese, and only messages of the compiler stay in English

### Requirement: Privacy and access
The site SHALL make no request to another host, SHALL work with a keyboard, in light and dark, and at a width of 360 pixels.

#### Scenario: No other host
- **WHEN** every page is opened in a browser that records requests
- **THEN** all of them go to the site itself
