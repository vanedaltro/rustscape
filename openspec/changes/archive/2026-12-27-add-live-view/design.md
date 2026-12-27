# Design

## Context

After a run, `--view` writes a page with the motion, and the editor shows it in its own window. Both read the recorded results. The simulator can already be advanced in pieces and paused.

## Goals / Non-Goals

**Goals:**

- Watching does not change the results.
- A view that is too slow leaves out pictures and does not slow the run.

**Non-Goals:**

- Runs with a guaranteed time for each step. Those are real-time runs.
- Watching from another computer.

## Decisions

- **One stream of places.** The engine gives the places of all bodies at chosen moments. The editor, the page and the bindings use the same stream.
- **The newest picture counts.** Between the run and the view there is room for one picture; a new one replaces it.
- **Pace is a choice.** Without it the run is as fast as it can be. With it, the run waits for the clock, and the view says if it cannot keep up.
- **The page of the command line comes from the program itself,** on this computer only: it listens to the local address, with a secret in the link, and ends with the run.
- **Changes while watching are recorded** with their times, so that the same run can be repeated without watching.

## Risks / Trade-offs

- A step can be rejected after it was shown. Only accepted steps are shown.
- A local server is an opening for other pages in the browser. The secret and a check of the origin close it, and a test tries to get in.
