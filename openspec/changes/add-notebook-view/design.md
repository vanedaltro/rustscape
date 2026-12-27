# Design

## Context

The engine writes diagrams as SVG and motion as a page that needs no server. `Simulation.watch` gives pictures of a run while another thread advances it. Python objects have no rich form for notebooks yet.

## Goals / Non-Goals

**Goals:**

- The last line of a cell is enough to see something useful.
- A saved notebook still shows its pictures, without Python and without a network.

**Non-Goals:**

- Editing diagrams in a notebook. The model editor does that.
- A replacement for plotting packages.

## Decisions

- **Pictures without other packages.** Diagrams and curves are SVG that Python objects return to the notebook. Motion is the existing page in a frame of its own, so that it cannot disturb the notebook.
- **A text stays the answer elsewhere.** In a terminal, objects print as before.
- **Bounded output.** Curves keep the smallest and largest value of each column of the picture. Motion has a limit of size, and a note says what was left out.
- **`anywidget` for the live view,** which works in JupyterLab, Notebook and VS Code with one file of JavaScript that comes with the package.
- **The run stays in Python.** The view only gets pictures and sends wishes, as every other watch, so results do not depend on it.
- **Titles and names are text, never code.** A model from somebody else cannot put a script into the notebook.

## Risks / Trade-offs

- Notebooks differ in what they allow. Each named one is tested, and others get the pictures without the live part.
- Live output needs a kernel that is free. The run goes on in a thread, and the documentation says how a cell waits for it.
