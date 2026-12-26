# Design

## Goals / Non-Goals

**Goals:**

- What a visitor sees is computed by rustscape, and can be repeated with the command that stands beside it.
- The page stays quick on a telephone; the engine is loaded only when it is needed.

**Non-Goals:**

- Accounts, storage of models on a server, statistics about visitors.
- Files, FMI units and compiled models in the browser.

## Decisions

- **The engine runs in a worker,** so that the page stays usable and a run can be stopped.
- **The site is built from the repository** by one command that also runs in the workflow. Built files, such as the compiled engine, are not committed.
- **No request leaves the site.** Fonts are served with it, with their licence.
- **The documentation is made from the files in `docs/`,** so that there is one source. Links between pages stay on the site.

## Risks / Trade-offs

- The compiled engine may be large. Its size is checked, and it is loaded on demand.
- A model can run without end or use much memory. The worker is stopped after a limit that the page names.
